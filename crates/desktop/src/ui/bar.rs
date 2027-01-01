use eframe::egui::{self, Color32, ViewportCommand};
use crate::agent::telling::{end, End};
use super::tasks::{Confirm, TaskCmd, Tasks};
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
mod menu;
mod typing;
mod watch;
mod parts;
pub(super) use typing::typing_target;
const SHORTCUTS: [&str; 4] = ["Alt-Space", "Ctrl-Alt-Space", "Shift-Alt-Space", "Off"];

pub(super) fn shortcut(value: &str) -> &'static str {
    SHORTCUTS.into_iter().find(|s| *s == value).unwrap_or_else(usual_shortcut)
}

/// Alt-Space, or the next best where the desktop keeps that for itself.
fn usual_shortcut() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        static KEPT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !cfg!(test) && *KEPT.get_or_init(crate::platform::gnome::keeps_alt_space) { return SHORTCUTS[2]; }
    }
    SHORTCUTS[0]
}

fn save_shortcut(value: &str) -> io::Result<()> {
    let dir = crate::providers::config_dir().ok_or_else(|| io::Error::other("No settings directory"))?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("summon-shortcut"), value)
}

enum Event {
    /// Escape twice: whatever is at work ends.
    Halt,
    Tray(tray::Tray),
    TimersChanged,
    Preview(String),
    Detected((String, bool)),
    Progress(u8),
    Pulled(&'static str),
    Update(String),
    Updated(Result<(), String>),
    Key(Result<(&'static str, String), String>),
    Said(String),
    /// Signed out: what to say, and what is left to think with.
    #[cfg(feature = "realtime")]
    Left(String, serde_json::Value),
    WatchAutoStopped,
    WatchReady { json: String, preview: String, auto_stopped: bool },
}

fn preview() -> Result<String, String> {
    let mut session = crate::engine::session::Session::new(crate::cli::desktop(false), false);
    session.consent_per_app = true;
    let view = session.observe(None, &crate::mcp::Control::default())?;
    Ok(preview_text(&view))
}

fn preview_text(view: &serde_json::Value) -> String {
    let mut lines = vec![format!("App: {}", view["app"].as_str().unwrap_or("?"))];
    lines.extend(view["untrusted_elements"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)));
    if let Some(warning) = view["warning"].as_str() {
        lines.push(format!("WARNING: {warning}"));
    }
    lines.join("\n")
}

/// "Auto mode on", "please turn off auto mode": nothing but that. None for anything else with these words in it.
fn auto_wish(text: &str) -> Option<bool> {
    const POLITE: &str = " please now the a hey hi ok okay can could would will you just to into in your my openfall again thanks mode auto automode automatic i i'd want need like have let's lets it be put ";
    const ON: &str = " on turn switch enable start activate use go set begin chalu shuru karo kar do kardo karna ";
    const OFF: &str = " off disable stop exit end leave deactivate quit no not don't cancel without band bandh hatao ";
    let text = text.to_lowercase().replace('’', "'").replace('-', " ");
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
    let is = |list: &str, w: &str| list.contains(&format!(" {w} "));
    if words.len() > 12 || !words.contains(&"automode") && !words.windows(2).any(|w| matches!(w, ["auto" | "automatic", "mode"])) { return None; }
    let rest: Vec<&str> = words.into_iter().filter(|w| !is(POLITE, w)).collect();
    rest.iter().all(|w| is(ON, w) || is(OFF, w)).then(|| !rest.iter().any(|w| is(OFF, w)))
}

fn preference(name: &str, set: bool) -> io::Result<()> {
    let dir = crate::providers::config_dir().ok_or_else(|| io::Error::other("No settings directory"))?;
    std::fs::create_dir_all(&dir)?;
    if set { std::fs::write(dir.join(name), "") } else { std::fs::remove_file(dir.join(name)) }
}

/// What the bar has to say to a task that is under way.
enum Tell { Stop, Auto(bool), More(String), Perhaps(String), Hold, Go, Wire(String), Takeover(String), Giveback }

enum TaskEvent {
    Aim([f64; 2]),
    Plan(crate::agent::parts::Plan),
    Continuing(crate::agent::parts::Plan),
    Success,
    Asks,
    NeedsAi(bool),
    Status(String),
    Acted,
    Confirm(Confirm),
    Settled(usize),
    Watch(bool),
    LearnWatch(bool),
    Timer,
    Automatic,
    Bg(crate::ui::cards::CardEvent),
    Mini(String),
    Explain(String),
    Done(End, bool, Option<String>),
}

/// So many seconds ago. A computer that has only just started has no such moment yet: then it is now.
fn ago(secs: u64) -> Instant {
    let now = Instant::now();
    now.checked_sub(Duration::from_secs(secs)).unwrap_or(now)
}

/// Another process can summon the bar or set a timer. Check without waking the painter.
fn watch_signals(dir: PathBuf, send: mpsc::Sender<Event>, ctx: egui::Context) -> mpsc::Sender<()> {
    let (stop, rx) = mpsc::channel();
    let later = dir.join("later.json");
    let changed = move || later.metadata().and_then(|m| m.modified()).ok();
    let mut last = changed();
    thread::spawn(move || {
        while matches!(rx.recv_timeout(Duration::from_millis(500)), Err(mpsc::RecvTimeoutError::Timeout)) {
            let now = changed();
            if now != last || dir.join("summon.signal").exists() || dir.join("show.signal").exists() {
                if now != last { let _ = send.send(Event::TimersChanged); }
                last = now;
                ctx.request_repaint();
            }
        }
    });
    stop
}

struct TaskProc {
    began: Instant,
    tx: mpsc::Sender<Tell>,
    rx: mpsc::Receiver<TaskEvent>,
    dir: PathBuf,
}

struct Bar {
    linked: linked::Linked,
    events: mpsc::Receiver<Event>,
    send: mpsc::Sender<Event>,
    preview: Option<String>,
    preview_at: Option<Instant>,
    setup: String,
    servers: Option<(String, bool)>,
    pulling: bool,
    updates: bool,
    checks: bool,
    #[cfg(feature = "realtime")]
    ext: bool,
    #[cfg(feature = "realtime")]
    ext_seen: (Option<Instant>, crate::browser::bridge::Status),
    /// Auto mode: nothing is asked. Whether it is on, and whether the one question before it is open.
    auto: bool,
    offers: bool,
    /// Automatic tasks: saved tasks and events can start while the bar is open (off by default).
    automatic: bool,
    offers_automatic: bool,
    signals: crate::ui::later::Signals,
    later_probe: crate::ui::later::NativeProbe,
    last_later_poll: Instant,
    waiting_tasks: Vec<crate::agent::later::Task>,
    window_watches: HashMap<u64, WindowWatchProc>,
    window_watch_retries: HashMap<u64, u8>,
    window_hits: Vec<u64>,
    prompt: Option<reply::Prompt>,
    release: Option<String>,
    updating: bool,
    summon: super::summon::Shortcut,
    shortcut: &'static str,
    typing_key: super::summon::Shortcut,
    typing_launch: Option<(i64,u64)>,
    dictate: bool,
    tidy: bool,
    shortcut_mic: bool,
    keep_listening: bool,
    dictation: Option<typing::Dictation>,
    resident: bool,
    pending_summon: bool,
    summon_seen: String,
    show_seen: String,
    conflict_shown: bool,
    screen_locked: bool,
    repaint: egui::Context,
    last_frame: std::time::SystemTime,
    last_lock_poll: Instant,
    /// Asked beside the bar, for the answer may take its time.
    lock_seen: Option<mpsc::Receiver<bool>>,
    resume_after_lock: bool,
    focus_input: bool,
    _signals: Option<mpsc::Sender<()>>,
    _bar_lock: Option<std::fs::File>,
    save_failed: bool,
    agents: serde_json::Value,
    provider: String,
    model: String,
    request: Option<serde_json::Value>,
    expanded: bool,
    island: island::Island,
    flight: Option<(Option<Instant>, flight::Flight)>,
    cursor: cursor::Cursor,
    /// Something was at work in the last turn.
    cursor_works: bool,
    /// The person has hidden the island.
    away: bool,
    quit_timer: Option<mpsc::Sender<()>>,
    /// The field is open; and it has had the keyboard since.
    typing: bool,
    had_keyboard: bool,
    /// Nothing was asked yet: a few words of welcome stand under the field.
    welcome: bool,
    /// The step of the welcome that is open.
    tour: Option<usize>,
    icon: std::sync::Arc<egui::IconData>,
    /// Where the island hangs, and the size and place its window has got.
    home: Option<place::Hook>,
    hook: Option<place::Hook>,
    fitted: Option<(egui::Vec2, Option<place::Hook>)>,
    /// Since when these words are shown.
    said: Option<(String, Instant)>,
    /// The last thing a task has said. All else that is said comes from the bar itself, and stands under the island.
    replied: String,
    minute: bool,
    reply: reply::Reply,
    /// The size of the window itself, and where it hangs.
    roomy: Option<(egui::Vec2, Option<place::Hook>)>,
    #[cfg(target_os = "linux")]
    own_id: Option<u32>,
    /// When the keyboard was last given back to the window before.
    gave: Option<Instant>,
    keys: keys::Keys,
    started: Instant,
    draft: String,
    movie: movie::Movie,
    /// The pictures of the answer that is shown, and of the one that comes.
    picture: picture::Picture,
    drawn: Option<(String, String)>,
    result: String,
    /// Since when the tick is there that says it is done.
    ticked: Option<Instant>,
    tasks: Tasks,
    cards: crate::ui::cards::CardDeck,
    minis: mini::MiniWindows,
    /// The drawn preview of each card, with the picture it was made from.
    card_pictures: HashMap<String, (u64, eframe::egui::TextureHandle)>,
    procs: HashMap<String, TaskProc>,
    checking: Option<(mpsc::Receiver<TaskEvent>, mpsc::Sender<Tell>)>,
    warm: Option<Warm>,
    edit: Option<(Instant,String)>,
    live: Option<Live>,
    ear: crate::voice::ear::Listener,
    #[cfg(feature = "mic")]
    ear_worker: Option<crate::voice::ear::Worker>,
    window: window::Window,
    /// Asked once before everything is forgotten.
    forgets: bool,
    look: crate::ui::look::Look,
    instructions_draft: String,
    instructions_saved: String,
    memory_facts: Vec<String>,
    memory_phrases: Vec<String>,
    extras: menu::MenuExtras,
    watch: watch::WatchUi,
    #[cfg(feature = "mic")]
    voice_print: Option<crate::voice::print::Profile>,
    #[cfg(feature = "mic")]
    voice_enrollment: Option<Vec<crate::voice::print::Sample>>,
    #[cfg(feature = "mic")]
    voice_notice: Option<(&'static str, Instant)>,
    voice_download: Option<mpsc::Receiver<Result<(), String>>>,
    place_bar: bool,
}
enum LiveEvent {
    Text(String),
    Timer,
    Automatic,
    Done,
    Ended,
}
/// A live voice session: `openfall live --mic --events` with its events read here.
struct Live {
    child: Child,
    input: Option<ChildStdin>,
    events: mpsc::Receiver<LiveEvent>,
}
impl Live {
    fn start(provider: &str, model: &str, automatic: bool, can_offer: bool, cursor: cursor::Cursor, ctx: &egui::Context) -> io::Result<Live> {
        let mut cmd = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.args(["live", "--mic", "--events"]).env("OPENFALL_BAR_OVERLAY", "1");
        if provider != "realtime" {
            cmd.args(["--provider", provider]);
        }
        if !model.is_empty() {
            cmd.args(["--model", model]);
        }
        if automatic {
            cmd.env("OPENFALL_AUTOMATIC", "on");
        } else if can_offer {
            cmd.env("OPENFALL_AUTOMATIC", "ask");
        }
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let input = child.stdin.take();
        let (tx, events) = mpsc::channel();
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let errors = tx.clone();
        let hears = cursor.clone();
        let (wake, trouble) = (ctx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let Some(out) = out else { return };
            for line in io::BufReader::new(out).lines().map_while(|l| l.ok()) {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                let ev = v["ev"].as_str().unwrap_or_default();
                if ev == "timer" {
                    if tx.send(LiveEvent::Timer).is_err() { return; }
                    wake.request_repaint();
                    continue;
                }
                if ev == "automatic" {
                    if can_offer && tx.send(LiveEvent::Automatic).is_err() { return; }
                    wake.request_repaint();
                    continue;
                }
                if matches!(ev, "ready" | "listening") { hears.say(r#"{"ev":"state","state":"listening"}"#); }
                let text = v["text"].as_str().unwrap_or_default();
                let shown = match ev {
                    "ready" | "listening" => "Listening…".to_owned(),
                    "heard" => "Thinking…".to_owned(),
                    "status" | "step" => if text.is_empty() { "Thinking…".to_owned() } else { text.to_owned() },
                    "done" | "stopped" | "error" => text.to_owned(),
                    _ => continue,
                };
                if !shown.is_empty() && tx.send(LiveEvent::Text(shown)).is_err() {
                    return;
                }
                if ev == "done" && tx.send(LiveEvent::Done).is_err() {
                    return;
                }
                wake.request_repaint();
            }
            let _ = tx.send(LiveEvent::Ended);
            wake.request_repaint();
        });
        std::thread::spawn(move || {
            if let Some(err) = err {
                for line in io::BufReader::new(err).lines().map_while(|l| l.ok()).filter(|l| !l.trim().is_empty()) {
                    if let Some(v) = line.strip_prefix("\u{1}overlay ") { cursor.relay(v, ""); }
                    else if !line.starts_with('\u{1}') {
                        let _ = errors.send(LiveEvent::Text(line));
                        trouble.request_repaint();
                    }
                }
            }
        });
        Ok(Live { child, input, events })
    }
    /// Typed requests go into the same session.
    fn send(&mut self, text: &str) {
        if let Some(input) = self.input.as_mut() {
            let _ = writeln!(input, "{}", serde_json::json!({ "text": text }));
            let _ = input.flush();
        }
    }
    /// Closing input ends the session; it is stopped for good shortly after.
    fn stop(mut self) {
        self.input.take();
        std::thread::spawn(move || {
            let end = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < end {
                if matches!(self.child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if self.child.kill().is_ok() { let _ = self.child.wait(); }
        });
    }
}
/// The runner for the chosen agent, started while the person types so the
/// model connection is warm by the time they press Enter.
struct Warm {
    key: (String, String),
    early: mpsc::Sender<Option<String>>,
    worker: thread::JoinHandle<io::Result<(Child,ChildStdin)>>,
    dir: PathBuf,
    born: Instant,
}
impl Warm {
    fn send_early(&self, line: &str, begin: bool) {
        let tag = if begin { "\u{1}begin " } else { "\u{1}early " };
        let _ = self.early.send(Some(format!("{tag}{}", line.replace(['\r', '\n'], " "))));
    }
    fn claim(self) -> Option<(Child,ChildStdin)> {
        self.early.send(None).ok()?;
        self.worker.join().ok()?.ok()
    }
}
fn make_task_dir(id: &str, shared: bool) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("openfall-task-{}-{id}", std::process::id()));
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.recursive(true).create(&dir)?;
    if shared {
        std::fs::write(dir.join("shared"), b"")?;
    }
    Ok(dir)
}
/// One `openfall later watch <id>` process. Closing its stdin or dropping stops it at once.
struct WindowWatchProc {
    child: Child,
    _stdin: Option<ChildStdin>,
    done: mpsc::Receiver<Option<String>>,
}
impl WindowWatchProc {
    fn start(id: u64, provider: &str, model: &str) -> io::Result<Self> {
        let mut cmd = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.args(["later", "watch", &id.to_string(), "--provider", provider]);
        if !model.is_empty() {
            cmd.args(["--model", model]);
        }
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let _stdin = child.stdin.take();
        let out = child.stdout.take();
        let (tx, done) = mpsc::channel();
        thread::spawn(move || {
            let line = out.and_then(|o| {
                let mut buf = String::new();
                BufReader::new(o).read_line(&mut buf).ok()?;
                let s = buf.trim().to_owned();
                (!s.is_empty()).then_some(s)
            });
            let _ = tx.send(line);
        });
        Ok(Self { child, _stdin, done })
    }
}
impl Drop for WindowWatchProc {
    fn drop(&mut self) {
        self._stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn runner_spawn_error(err: io::Error, runner: &str) -> io::Error {
    if err.kind() == io::ErrorKind::NotFound {
        let exe = if cfg!(windows) { "openfall.exe" } else { "openfall" };
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{runner} is missing. Keep {exe} and {runner} in the same folder, or reinstall Openfall."),
        )
    } else {
        err
    }
}

fn spawn(provider: &str, model: &str, auto: bool, checks: bool, starts: bool, id: &str, dir: &Path) -> io::Result<(Child, ChildStdin)> {
    let bridge = std::env::current_exe()?;
    let runner = if cfg!(windows) { "openfall-runner.exe" } else { "openfall-runner" };
    let agent = bridge.with_file_name(runner);
    let mut cmd = Command::new(agent);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .arg(bridge)
        .arg("--desktop")
        .arg(model)
        .arg(provider)
        .env("OPENFALL_TASK", id)
        .env("OPENFALL_CLAIM", dir.join("claimed"))
        .env("OPENFALL_ASKS", "voice")
        .env("OPENFALL_BAR_STATUS", "1")
        // The pointer belongs to the bar.
        .env("OPENFALL_BAR_OVERLAY", "1")
        .env("OPENFALL_BESIDE", if checks { "1" } else { "0" })
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| runner_spawn_error(e, runner))?;
    let mut input = child.stdin.take().ok_or_else(|| io::Error::other("No runner input"))?;
    // The first thing it hears. It believes this only from the bar that started it.
    if starts { writeln!(input, "\u{1}starts")?; }
    if auto { writeln!(input, "\u{1}auto on")?; }
    Ok((child, input))
}
impl Bar {
    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Halt => if self.live.is_some() || !self.procs.is_empty() { self.press_knob(if self.live.is_some() { island::Knob::Hears(0.) } else { island::Knob::Stop }, ctx); },
                Event::Tray(tray::Tray::Show) => self.come_back(ctx),
                Event::Tray(tray::Tray::Settings) => self.open_window(window::Page::default()),
                Event::Tray(tray::Tray::Quit) => if self.quit_timer.is_none() { self.quit(ctx); },
                Event::TimersChanged => self.last_later_poll = ago(2),
                Event::Preview(text) => { if self.preview.is_some() { self.preview = Some(text); } }
                Event::Key(got) => {
                    let again = self.keys.done(&got);
                    if let Ok((id, _)) = got {
                        // One that stands ready has the old key.
                        self.drop_warm();
                        self.agents = crate::providers::models::catalog();
                        // Who has just added it wants to use it.
                        (self.provider, self.model) = (id.into(), String::new());
                    }
                    if let Some(text) = again { self.submit_text(text, false); }
                }
                #[cfg(feature = "realtime")]
                Event::Left(said, agents) => {
                    self.drop_warm();
                    self.agents = agents;
                    if self.provider == "chatgpt" { (self.provider, self.model) = (keys::first_that_thinks(&self.agents).unwrap_or_else(|| "local".into()), String::new()); }
                    self.keys.told(said);
                }
                Event::Said(text) => {
                    self.result = text.clone();
                    self.setup = text;
                    if self.extras.loaded { self.extras.refresh(); }
                    self.watch.refresh();
                }
                Event::WatchAutoStopped => self.watch.stop(true, &mut self.result, self.send.clone(), ctx.clone()),
                Event::WatchReady { json, preview, auto_stopped } => {
                    self.watch.pending = Some(watch::WatchPending { json, preview, name: String::new(), auto_stopped });
                    self.result.clear();
                    ctx.request_repaint();
                }
                Event::Detected(names) => self.servers = Some(names),
                Event::Progress(n) => self.setup = format!("Downloading · {n}%"),
                Event::Pulled(status) => {
                    self.pulling = false;
                    self.setup = match status {
                        "missing" => "Ollama is not installed.".into(),
                        "failed" => "Start Ollama and retry the download.".into(),
                        model => {
                            self.agents = crate::providers::models::catalog();
                            self.provider = "ollama".into();
                            self.model = model.into();
                            format!("Selected {model}")
                        }
                    };
                }
                Event::Update(url) if self.updates => self.release = Some(url),
                Event::Update(_) => {}
                Event::Updated(Ok(())) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Event::Updated(Err(why)) => { self.updating = false; self.result = why; if let Some(url) = &self.release { ctx.open_url(egui::OpenUrl::new_tab(url)); } }
            }
        }
    }

    fn monitor(&mut self, ctx: &egui::Context, selection: Option<&str>) {
        let Some(dir) = crate::providers::config_dir() else { return };
        if selection.is_some() && std::fs::create_dir_all(&dir).is_err() {
            self.setup = "Cannot save monitor choice".into();
            return;
        }
        #[cfg(target_os = "linux")]
        if super::kept_in_place() { return; }
        // The question of an agent from outside stands under the island.
        let low = if self.request.is_some() { 60. } else { 0. };
        match crate::ui::overlay::bar_monitor(&dir.join("bar-monitor"), selection) {
            Ok([x, y, w, h]) => {
                self.home = Some(place::Hook::top(under_panel([x, y, w, h]), ctx.pixels_per_point()).lower(low));
                self.hook = self.home;
            }
            Err(e) if selection.is_some() => self.setup = e,
            Err(_) => {
                // None was chosen: the first one there is.
                self.home = crate::platform::displays().first().map(|(_, r)| place::Hook::top(under_panel(*r), ctx.pixels_per_point()).lower(low));
                self.hook = self.home;
            }
        }
    }

    fn back_on_screen(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "linux")]
        if super::kept_in_place() { return; }
        let Some(r) = self.seen(ctx) else { return };
        let scale = ctx.pixels_per_point();
        let bar = [r.left(), r.top(), r.width(), r.height()].map(|n| f64::from(n * scale));
        let screens = crate::platform::displays();
        if super::overlay::stranded(bar, &screens).is_some() {
            self.home = screens.first().map(|(_, r)| place::Hook::top(under_panel(*r), scale));
            self.hook = self.home;
        }
    }

    /// An agent that comes from outside with tools of its own asks as ever, and knows none of the bar's lines.
    fn inside(&self) -> bool {
        !self.agents.as_array().into_iter().flatten().any(|a| a["id"] == self.provider.as_str() && a["route"] == "mcp")
    }
    /// Kept for the next start. The engine that waits for the next request began without it, so it goes.
    fn set_auto(&mut self, on: bool) {
        self.offers = false;
        if preference("auto-mode", on).is_err() { self.setup = "Could not save auto mode.".into(); }
        self.auto = on;
        // Every task that is under way hears of it too: its next step asks again, or no more.
        for proc in self.procs.values() { let _ = proc.tx.send(Tell::Auto(on)); }
        if let Some((_, tx)) = &self.checking { let _ = tx.send(Tell::Auto(on)); }
        self.drop_warm();
    }
    /// What a task ended with.
    fn says(&mut self, text: String) {
        self.minute = reply::asks(&text);
        self.replied.clone_from(&text);
        self.result = text;
    }
    fn drop_warm(&mut self) {
        self.warm = None;
    }
    fn set_automatic(&mut self, on: bool) {
        self.offers_automatic = false;
        if !self.procs.is_empty() || self.live.is_some() {
            self.result = "Finish the current task first.".into();
            return;
        }
        if on && !self.inside() {
            self.result = "Choose a built-in agent first.".into();
            return;
        }
        if preference("automatic-tasks", on).is_err() {
            self.setup = "Could not save automatic tasks setting.".into();
            return;
        }
        if on {
            let mut l = crate::agent::later::Later::load();
            if let Err(e) = l.resume(chrono::Local::now()) {
                self.setup = format!("Could not resume automatic tasks: {e}");
                return;
            }
        }
        if !on && matches!(self.prompt, Some(reply::Prompt::Late(..))) { self.prompt = None; }
        self.automatic = on;
        self.signals = crate::ui::later::Signals::default();
        self.drop_warm();
        self.refresh_waiting();
    }
    /// Turn on Automatic tasks after the person answered yes inside a running task or live session.
    /// Must only be called for our own engine process on a request this bar sent itself.
    fn enable_automatic_from_task(&mut self) {
        if self.automatic || !self.inside() { return; }
        self.offers_automatic = false;
        if preference("automatic-tasks", true).is_err() {
            self.setup = "Could not save automatic tasks setting.".into();
            return;
        }
        let mut l = crate::agent::later::Later::load();
        if let Err(e) = l.resume(chrono::Local::now()) {
            self.setup = format!("Could not resume automatic tasks: {e}");
            return;
        }
        self.automatic = true;
        self.signals = crate::ui::later::Signals::default();
        self.drop_warm();
        self.refresh_waiting();
        self.last_later_poll = ago(2);
    }
    fn automatic_mode(&mut self, ui: &mut egui::Ui) {
        if self.offers_automatic {
            controls::block(ui, |ui| {
                ui.label(egui::RichText::new("Turn on Automatic tasks?").font(letters::bold(13.)));
                ui.label("Saved tasks can start while Openfall is open. Openfall still asks before risky steps, even in auto mode.");
                ui.horizontal(|ui| {
                    if ui.button("Turn On").clicked() { self.set_automatic(true); }
                    if ui.button("Cancel").clicked() { self.offers_automatic = false; }
                });
            });
            return;
        }
        let mut on = self.automatic;
        if controls::switch(ui, &mut on, "Automatic tasks", "At a time, or when a file or message comes in. Try “every Monday at 9, open my report”.").changed() {
            if on { self.offers_automatic = true; } else { self.set_automatic(false); }
        }
    }
    fn refresh_waiting(&mut self) {
        let later = crate::agent::later::Later::load();
        self.waiting_tasks = if self.automatic {
            later.all().to_vec()
        } else {
            later.all().iter().filter(|t| t.timer() || t.spoken_window_watch()).cloned().collect()
        };
        if self.automatic {
            self.signals.sync(&self.waiting_tasks, &self.later_probe);
        }
        let active_ids: std::collections::HashSet<u64> = self.waiting_tasks.iter().filter(|t| !t.paused).map(|t| t.id).collect();
        self.window_hits.retain(|id| active_ids.contains(id));
        let running: std::collections::HashSet<u64> = self.window_watches.keys().copied().collect();
        let pending: std::collections::HashSet<u64> = self.window_hits.iter().copied().collect();
        let (start, stop) = crate::ui::later::window_watch_sync(
            &self.waiting_tasks,
            &running,
            &pending,
            crate::agent::later::MAX_WINDOWS,
        );
        for id in stop {
            self.window_watches.remove(&id);
            self.window_watch_retries.remove(&id);
        }
        for id in start {
            if let Ok(proc) = WindowWatchProc::start(id, &self.provider, &self.model) {
                self.window_watches.insert(id, proc);
            }
        }
    }
    fn poll_later(&mut self, ctx: &egui::Context) {
        let finished: Vec<(u64, Option<String>)> = self.window_watches
            .iter()
            .filter_map(|(&id, p)| p.done.try_recv().ok().map(|line| (id, line)))
            .collect();
        if !finished.is_empty() {
            let mut later = crate::agent::later::Later::load();
            for (id, line) in finished {
                self.window_watches.remove(&id);
                let retries = self.window_watch_retries.get(&id).copied().unwrap_or(0);
                match crate::ui::later::window_watch_outcome(line.as_deref(), retries) {
                    crate::ui::later::WindowWatchAction::Match => {
                        self.window_watch_retries.remove(&id);
                        if !self.window_hits.contains(&id) { self.window_hits.push(id); }
                    }
                    crate::ui::later::WindowWatchAction::Retry => {
                        self.window_watch_retries.insert(id, retries + 1);
                    }
                    crate::ui::later::WindowWatchAction::Cancel(msg) => {
                        self.window_watch_retries.remove(&id);
                        let _ = later.cancel(id);
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                        self.says(msg);
                        ctx.request_repaint();
                    }
                }
            }
            self.refresh_waiting();
        }
        if self.request.is_some() || self.last_later_poll.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_later_poll = Instant::now();
        self.refresh_waiting();
        let now = chrono::Local::now();
        let now_unix = now.timestamp();
        let now_mono = self.started.elapsed().as_secs_f64();
        let busy_automatic = self.tasks.running.iter().any(|w| w.automatic && !w.cancelled);
        if self.automatic {
            self.signals.poll(&self.later_probe, now_unix, now_mono, busy_automatic);
        }
        let idle = self.procs.is_empty()
            && self.live.is_none()
            && !self.is_listening()
            && !self.screen_locked
            && self.tasks.asking.is_none()
            && self.prompt.is_none()
            && self.draft.is_empty()
            && !super::shortcut::in_call();
        if !idle {
            return;
        }
        let mut later = crate::agent::later::Later::load();
        let mut file_id = None;
        let due = if let Some(wid) = (!self.window_hits.is_empty()).then(|| self.window_hits.remove(0)) {
            later.claim_due(now, Some(wid))
        } else if self.automatic {
            if let Some(hit) = self.signals.pop_valid(&self.later_probe) {
                file_id = (hit.file_id != 0).then_some(hit.file_id);
                later.claim_due(now, Some(hit.id))
            } else {
                later.take(now)
            }
        } else {
            later.take_timer(now)
        };
        let Some(due) = due else { return };
        if due.event.is_some() && !due.remind {
            self.signals.mark_fired(&due, now_mono);
        }
        let of_job = due.job;
        let when = due.label(now);
        let late = (now_unix - due.at).max(0);
        match crate::ui::later::begin_action(&due, &when, late, self.auto && self.inside(), self.inside(), file_id) {
            crate::ui::later::BeginAction::Remind(msg) => {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                self.says(msg);
                self.minute = true;
                ctx.request_repaint();
            }
            crate::ui::later::BeginAction::Refuse(msg) => {
                self.says(msg);
                ctx.request_repaint();
            }
            crate::ui::later::BeginAction::AskLate { text, question } => {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                self.prompt = Some(reply::Prompt::Late(text, question));
                ctx.request_repaint();
            }
            crate::ui::later::BeginAction::Run { text, place, file_event } => {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                let short: String = text.chars().take(120).collect();
                if !of_job { self.result = format!("⏰ {short}"); }
                if !self.start_due_with(text, place, file_event, of_job) {
                    self.result = "Could not start the scheduled task.".into();
                }
                ctx.request_repaint();
            }
        }
        self.refresh_waiting();
    }
    fn start_due(&mut self, text: String, place: Option<String>, file_event: Option<String>) -> bool {
        self.start_due_with(text, place, file_event, false)
    }
    fn start_due_with(&mut self, text: String, place: Option<String>, file_event: Option<String>, of_job: bool) -> bool {
        if !self.inside() || self.live.is_some() || !self.procs.is_empty() { return false; }
        let Some(id) = self.tasks.start_due(&text) else { return false };
        // The next piece of a job is what the person asked for, not something that starts by itself.
        if of_job { if let Some(w) = self.tasks.running.iter_mut().find(|w| w.id == id) { w.automatic = false; } }
        self.spawn_task_with(id, text, false, !of_job, place, file_event, None);
        true
    }
    /// One question before it is on, and none before it is off.
    fn auto_mode(&mut self, ui: &mut egui::Ui) {
        if self.offers {
            controls::block(ui, |ui| {
                ui.label(egui::RichText::new("Turn on auto mode?").font(letters::bold(13.)));
                ui.label("Openfall will not ask you anything any more. When you write “order it”, “pay the bill”, “send it” or “delete it”, it does that at once, and some of it cannot be undone.");
                ui.label("It still does only what you asked for. It never types passwords, card numbers or codes, and never pays twice for one request.");
                ui.horizontal(|ui| {
                    if ui.button("Turn On").clicked() { self.set_auto(true); }
                    if ui.button("Cancel").clicked() { self.offers = false; }
                });
            });
            return;
        }
        let mut on = self.auto;
        let why = if self.inside() { "Asks nothing, not even before it orders, pays or deletes what you asked for" } else { "Not with this agent: it asks as ever" };
        if ui.add_enabled_ui(self.inside() || on, |ui| controls::switch(ui, &mut on, "Auto mode", why)).inner.changed() {
            if on { self.offers = true; } else { self.set_auto(false); }
        }
    }

    /// Only where there is more than one screen.
    fn monitor_choice(&mut self, ui: &mut egui::Ui) {
        #[cfg(target_os = "linux")]
        if super::kept_in_place() { return; }
        let (id, now) = (egui::Id::new("the screens"), ui.input(|i| i.time));
        let screens = match ui.data(|d| d.get_temp::<(f64, Vec<(String, [f64; 4])>)>(id)) {
            Some((at, all)) if now - at < 3. => all,
            _ => { let all = crate::platform::displays(); ui.data_mut(|d| d.insert_temp(id, (now, all.clone()))); all }
        };
        if screens.len() < 2 { return; }
        window::part(ui, "", |ui| {
            let all: Vec<(String, String)> = screens.iter().map(|(id, [_, _, w, h])| (id.to_string(), format!("{id} · {w} × {h}"))).collect();
            let mut now = crate::providers::config_dir().and_then(|d| std::fs::read_to_string(d.join("bar-monitor")).ok()).map(|s| s.trim().to_owned())
                .filter(|s| all.iter().any(|(id, _)| id == s)).unwrap_or_else(|| all[0].0.clone());
            if controls::line(ui, "Show the bar on", "", |ui| controls::picker(ui, &mut now, &all)) { self.monitor(ui.ctx(), Some(&now)); }
        });
    }
    fn seeing(&mut self, ui: &mut egui::Ui) {
        let (shown, mut show, mut close) = (self.preview.is_some(), false, false);
        controls::line(ui, "What the agent sees", "Nothing is sent anywhere for this", |ui| {
            let got = ui.button(if shown { "Close" } else { "Show…" }).clicked();
            if shown { close = got } else { show = got }
        });
        if close { (self.preview, self.preview_at) = (None, None); }
        if show {
            self.preview = Some("Switch to the target window within 3 seconds…".into());
            self.preview_at = Some(Instant::now() + Duration::from_secs(3));
        }
        if let Some(text) = &self.preview {
            controls::block(ui, |ui| ui.monospace(text));
            if let Some(at) = self.preview_at {
                if Instant::now() >= at {
                    self.preview_at = None;
                    self.preview = Some("Waiting for observation…".into());
                    let tx = self.send.clone();
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(Event::Preview(preview().unwrap_or_else(|e| e)));
                        ctx.request_repaint();
                    });
                } else {
                    ui.ctx().request_repaint_after(at.saturating_duration_since(Instant::now()));
                }
            }
        }
        if controls::switch(ui, &mut self.checks, "Check uncertain actions with AI", "A second look when a click may have missed").changed() {
            if preference("checks-off", !self.checks).is_err() { self.checks = !self.checks; }
            self.drop_check();
            self.drop_warm();
        }
    }
    fn local_model(&mut self, ui: &mut egui::Ui) {
        let about = if self.pulling { self.setup.clone() } else { "Free and private, but slower".into() };
        if controls::line(ui, "Model on this computer", &about, |ui| ui.add_enabled(!self.pulling, egui::Button::new("Set up…")).clicked()) {
            self.setup.clear();
            let tx = self.send.clone();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(Event::Detected(crate::net::local_server::detect()));
                ctx.request_repaint();
            });
        }
        if self.pulling { return; }
        if let Some((names, installed)) = &self.servers {
            let found = format!("Found on this computer: {}", if names.is_empty() { "nothing yet" } else { names });
            let (installed, mut pull) = (*installed, false);
            controls::line(ui, &format!("{} with Ollama", crate::net::local_server::MODEL), &found, |ui| {
                if installed { pull = ui.button("Download").clicked(); }
                else if ui.button("Get Ollama…").clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab("https://ollama.com/download")); }
            });
            if pull {
                self.servers = None;
                self.pulling = true;
                self.setup = "Downloading…".into();
                let tx = self.send.clone();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let status = crate::net::local_server::pull(|n| {
                        let _ = tx.send(Event::Progress(n));
                        ctx.request_repaint();
                    });
                    let _ = tx.send(Event::Pulled(status));
                    ctx.request_repaint();
                });
            }
        }
        if !self.setup.is_empty() { controls::trouble(ui, &self.setup); }
    }
    #[cfg(feature = "realtime")]
    fn extension(&mut self, ui: &mut egui::Ui) {
        use crate::browser::bridge::{self, Status};
        // Asked anew once a second while the page is open, not for every picture.
        if self.ext_seen.0.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) {
            self.ext_seen = (Some(Instant::now()), bridge::state_dir().map_or(Status::Off, |d| bridge::status(&d)));
        }
        let about = match self.ext_seen.1 {
            Status::WaitingPair => "Waiting for the pairing code in your browser",
            Status::Paired { connected: true } => "Connected",
            Status::Paired { .. } => "Paired, but the browser is not open",
            Status::Off => "Works in your own browser, with your open pages",
        };
        if self.ext { ui.ctx().request_repaint_after(Duration::from_secs(1)); }
        if controls::switch(ui, &mut self.ext, "Use the extension", about).changed() {
            let targets = crate::browser::bridge::default_targets();
            let res = crate::browser::bridge::state_dir().and_then(|dir| {
                if self.ext {
                    let exe = std::env::current_exe().map_err(|_| "Cannot locate openfall".to_string())?;
                    let code = crate::browser::bridge::enable(&dir, &targets, &exe, &[])?;
                    self.result = format!("Extension enabled. One-time pairing code: {code}");
                    Ok(())
                } else {
                    crate::browser::bridge::disable(&dir, &targets)?;
                    self.result = "Browser extension is off.".into();
                    Ok(())
                }
            });
            if res.is_err() { self.ext = !self.ext; }
            self.ext_seen.0 = None;
        }
        if self.ext && controls::line(ui, "Pair again", "", |ui| ui.button("New code…").clicked()) {
            self.result = match bridge::state_dir().and_then(|d| bridge::new_pair_code(&d)) {
                Ok(code) => format!("One-time pairing code: {code}"),
                Err(_) => "Could not make a new pairing code.".into(),
            };
            self.ext_seen.0 = None;
        }
    }
    fn updates(&mut self, ui: &mut egui::Ui) {
        self.update_now(ui);
        if controls::switch(ui, &mut self.updates, "Look for updates daily", "").changed() {
            if preference("updates-off", !self.updates).is_err() {
                self.updates = !self.updates;
            } else if self.updates {
                check_update(self.send.clone(), ui.ctx().clone());
            } else {
                self.release = None;
            }
        }
    }
    fn update_now(&mut self, ui: &mut egui::Ui) {
        if self.updating { controls::line(ui, "Updating… Openfall opens again by itself", "", |_| {}); }
        else if let Some(url) = self.release.clone() {
            let tag = url.rsplit('/').next().unwrap_or_default().to_owned();
            // A running task is never cut off by it.
            let free = self.procs.is_empty() && self.live.is_none() && !self.movie.running() && !self.watch.is_recording() && !self.is_listening() && self.voice_download.is_none();
            let able = crate::net::upgrade::able();
            if !controls::line(ui, &format!("Version {} is here", tag.trim_start_matches('v')), "", |ui| ui.add_enabled(free || !able, egui::Button::new(if able { "Update" } else { "Open…" })).clicked()) { return; }
            if !able { ui.ctx().open_url(egui::OpenUrl::new_tab(url)); }
            else {
                self.updating = true;
                let (tx, ctx) = (self.send.clone(), ui.ctx().clone());
                std::thread::spawn(move || { let _ = tx.send(Event::Updated(crate::net::upgrade::install(&tag, std::process::id()))); ctx.request_repaint(); });
            }
        }
    }

    fn key(&self) -> (String, String) {
        (self.provider.clone(), self.model.clone())
    }
    fn is_listening(&self) -> bool {
        self.ear.active
    }
    fn prewarm(&mut self) {
        if !self.procs.is_empty() || self.draft.trim().is_empty() {
            return;
        }
        self.prewarm_now();
    }
    fn prewarm_now(&mut self) {
        if !self.procs.is_empty() {
            return;
        }
        let key = self.key();
        if self.warm.as_ref().is_some_and(|w| w.key == key && w.born.elapsed() < Duration::from_secs(110)) {
            return;
        }
        self.drop_warm();
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
        let Ok(dir) = make_task_dir(&format!("warm-{n}"), false) else { return };
        let inside = self.inside();
        let (auto,checks,starts) = (self.auto && inside,self.checks,self.automatic && inside);
        let (early,lines) = mpsc::channel::<Option<String>>();
        let (provider,model) = key.clone();
        let folder = dir.clone();
        let worker = thread::spawn(move || {
            let (mut child,mut input) = spawn(&provider,&model,auto,checks,starts,"warm",&folder)?;
            while let Ok(line) = lines.recv() {
                let Some(line) = line else { return Ok((child,input)); };
                let _ = writeln!(input,"{line}");
                let _ = input.flush();
            }
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(folder);
            Err(io::ErrorKind::Interrupted.into())
        });
        self.warm = Some(Warm { key, early, worker, dir, born: Instant::now() });
    }
    fn voice_context(&self) -> crate::voice::ear::BarVoiceContext {
        let active: Vec<&super::tasks::Work> = self.tasks.running.iter().filter(|w| !w.cancelled).collect();
        let single_running_id = (active.len() == 1).then(|| active[0].id.clone());
        let about = active.first().map(|w| w.last_text.clone()).unwrap_or_default();
        let stands = !active.is_empty() && active.iter().all(|w| w.watches);
        crate::voice::ear::BarVoiceContext {
            recording: self.movie.running(),
            running_count: active.len(),
            single_running_id,
            stands,
            asking: self.tasks.asking.as_ref().map(|a| (a.owner.clone(), a.confirm.n, a.confirm.question.clone())),
            typing: !self.draft.is_empty(),
            in_call: super::shortcut::in_call(),
            inside: self.inside(),
            about,
        }
    }
    fn start_listening(&mut self, ctx: &egui::Context) {
        if self.screen_locked || self.ear.active {
            return;
        }
        #[cfg(not(feature = "mic"))]
        {
            let _ = ctx;
            self.result = "Voice is not enabled in this build. Type your request.".into();
            return;
        }
        #[cfg(feature = "mic")]
        if !super::shortcut::mic_available() {
            self.result = "No microphone found. Plug one in or allow microphone access, then try again.".into();
            ctx.request_repaint();
            return;
        }
        #[cfg(feature = "mic")]
        match crate::voice::whisper::model_status() {
            crate::voice::whisper::ModelStatus::MissingCli => {
                self.result = "Local speech is not available for this system. Type your request instead.".into();
                ctx.request_repaint();
            }
            crate::voice::whisper::ModelStatus::NeedsConsent => {
                self.ask_download(ctx);
                ctx.request_repaint();
            }
            crate::voice::whisper::ModelStatus::Ready => {
                let (Some(cli), Some(model)) = (crate::voice::whisper::find_cli(), crate::voice::whisper::find_model()) else {
                    self.ask_download(ctx);
                    return;
                };
                let silero = crate::voice::whisper::find_silero_model();
                let wake_ctx = ctx.clone();
                let worker = crate::voice::ear::Worker::start(cli, model, silero,
                    self.voice_print, self.voice_enrollment.is_some(), move || {
                    wake_ctx.request_repaint();
                });
                if self.dictation.is_some() { worker.set_dictating(true); }
                self.ear_worker = Some(worker);
                let actions = self.ear.turn_on(self.started.elapsed().as_secs_f64());
                if self.voice_enrollment.is_none() && self.dictation.is_none() { self.apply_voice_actions(actions, ctx); }
            }
        }
    }
    fn stop_listening(&mut self) {
        if self.dictation.take().is_some_and(|m| m.launch.is_some()) { self.bind_typing(); }
        #[cfg(feature = "mic")]
        {
            self.ear_worker = None;
            self.voice_enrollment = None;
        }
        let actions = self.ear.turn_off();
        for action in actions {
            match action {
                crate::voice::ear::BarVoiceAction::DropWarm => self.drop_warm(),
                crate::voice::ear::BarVoiceAction::Go => {
                    for proc in self.procs.values() {
                        let _ = proc.tx.send(Tell::Go);
                    }
                }
                _ => {}
            }
        }
    }
    fn ask_download(&mut self, ctx: &egui::Context) {
        if self.prompt.is_some() || !self.draft.is_empty() || self.voice_download.is_some() || self.tasks.asking.is_some() { return; }
        self.prompt = Some(reply::Prompt::Speech);
        (self.typing, self.focus_input) = (true, true);
        ctx.request_repaint();
    }
    fn begin_model_download(&mut self, ctx: &egui::Context) {
        let Some(dir) = crate::providers::config_dir() else {
            self.result = "No settings directory for the local speech model.".into();
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.voice_download = Some(rx);
        let wake_ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = crate::voice::whisper::download_model_with_consent(&dir, true).map(|_| ());
            let _ = tx.send(res);
            wake_ctx.request_repaint();
        });
    }
    fn poll_ear(&mut self, ctx: &egui::Context) {
        if let Some(Ok(res)) = self.voice_download.as_ref().map(|rx| rx.try_recv()) {
            self.voice_download = None;
            match res {
                Ok(()) => self.start_listening(ctx),
                Err(e) => {
                    self.result = e;
                    ctx.request_repaint();
                }
            }
        }
        #[cfg(feature = "mic")]
        {
            let mut events = Vec::new();
            if let Some(worker) = &self.ear_worker {
                while let Ok(ev) = worker.events.try_recv() {
                    events.push(ev);
                }
            }
            for ev in events {
                use crate::voice::ear::EarEvent;
                if !self.is_listening() { break; }
                match ev {
                    EarEvent::VoiceSample(sample, frames) => {
                        let Some(samples) = &mut self.voice_enrollment else { continue };
                        if frames < 7 {
                            self.result = "Could not hear enough of that sentence. Try again.".into();
                            continue;
                        }
                        samples.push(sample);
                        if !crate::voice::print::consistent(samples) {
                            samples.clear();
                            self.result = crate::voice::print::RETRY.into();
                            continue;
                        }
                        self.result.clear();
                        if samples.len() < 3 { continue; }
                        let profile = [samples[0], samples[1], samples[2]];
                        self.stop_listening();
                        let saved = crate::providers::config_dir()
                            .is_some_and(|d| crate::voice::print::save(&d, &profile).is_ok());
                        if saved { self.voice_print = Some(profile); }
                        self.result = if saved { "Only my voice is on." } else { "Could not save your voice print." }.into();
                        continue;
                    }
                    EarEvent::VoiceNotice(msg) => {
                        self.voice_notice = Some((msg, Instant::now()));
                        ctx.request_repaint_after(Duration::from_secs(4));
                        continue;
                    }
                    _ => {}
                }
                if self.typing_event(&ev) { continue; }
                let vctx = self.voice_context();
                let now = self.started.elapsed().as_secs_f64();
                let actions = self.ear.on_event(ev, now, &vctx);
                self.apply_voice_actions(actions, ctx);
            }
        }
    }
    fn apply_voice_actions(&mut self, actions: Vec<crate::voice::ear::BarVoiceAction>, ctx: &egui::Context) {
        use crate::voice::ear::BarVoiceAction;
        for action in actions {
            match action {
                BarVoiceAction::Dictate => self.begin_typing(ctx,false,None),
                BarVoiceAction::Ignore => {}
                BarVoiceAction::Prewarm => self.prewarm_now(),
                BarVoiceAction::Early { line, begin } => {
                    if self.warm.is_none() {
                        self.prewarm_now();
                    }
                    if let Some(w) = self.warm.as_mut() {
                        w.send_early(&line, begin);
                    }
                }
                BarVoiceAction::DropWarm => self.drop_warm(),
                BarVoiceAction::Hold => {
                    if self.procs.len() == 1 {
                        if let Some(proc) = self.procs.values().next() {
                            let _ = proc.tx.send(Tell::Hold);
                        }
                    }
                }
                BarVoiceAction::Go => {
                    for proc in self.procs.values() {
                        let _ = proc.tx.send(Tell::Go);
                    }
                }
                BarVoiceAction::Submit { text, spoken, doubtful, doubtful_ago } => {
                    if !self.keep_listening && self.procs.is_empty() && self.tasks.asking.is_none() && self.prompt.is_none() {
                        self.stop_listening();
                        if !doubtful && self.draft.is_empty() {
                            (self.draft, self.typing, self.focus_input) = (text, true, true);
                            ctx.request_repaint();
                        }
                        continue;
                    }
                    let doubt = doubtful.then_some(doubtful_ago);
                    self.submit_text_with(text, spoken, doubt);
                    ctx.request_repaint();
                }
                BarVoiceAction::Steer { id, line, perhaps } => {
                    if !perhaps && self.movie_request(&line, true) { continue; }
                    if let Some(proc) = self.procs.get(&id) {
                        let msg = if perhaps { Tell::Perhaps(line) } else { Tell::More(line) };
                        let _ = proc.tx.send(msg);
                    }
                }
                BarVoiceAction::StopAll => {
                    let cmds = self.tasks.stop_all();
                    self.apply_cmds(cmds);
                }
                BarVoiceAction::Answer { id, n, answer } => {
                    if let (Some(proc), Some(wire)) = (self.procs.get(&id), answer.wire(n)) {
                        let _ = proc.tx.send(Tell::Wire(wire));
                        self.tasks.on_settled(&id, n);
                    }
                }
                BarVoiceAction::AskAgain(msg) => {
                    self.result = msg;
                    ctx.request_repaint();
                }
                BarVoiceAction::Status(_) => {}
                BarVoiceAction::Sleep => {
                    self.stop_listening();
                    self.result = "Stopped listening.".into();
                }
            }
        }
    }
    fn drop_check(&mut self) {
        if let Some((_, tx)) = self.checking.take() {
            let _ = tx.send(Tell::Stop);
        }
    }
    fn submit(&mut self) {
        let text = std::mem::take(&mut self.draft);
        if text.trim().is_empty() { return; }
        self.submit_text(text, false);
    }
    fn submit_text(&mut self, text: String, spoken: bool) {
        self.submit_text_with(text, spoken, None);
    }
    fn submit_text_with(&mut self, text: String, spoken: bool, doubtful: Option<Option<u64>>) {
        if text.trim().is_empty() {
            return;
        }
        // The card about the AI belonged to what was asked before. Without it the menu would stand there.
        if self.keys.wrong() { self.expanded = false; }
        // Said or typed, it answers what was asked.
        if let Some(prompt) = self.prompt.take_if(|_| doubtful.is_none()) {
            if let Some(yes) = prompt.answer(&text) {
                if !yes || self.tasks.asking.is_some() || self.screen_locked { return; }
                match prompt {
                    reply::Prompt::Speech => { let ctx = self.repaint.clone(); self.begin_model_download(&ctx); },
                    reply::Prompt::Late(task, _) => {
                        if !self.automatic || super::shortcut::in_call() || !self.start_due(task, None, None) {
                            self.result = "I couldn’t start that task now.".into();
                        }
                    }
                }
                return;
            }
        }
        if doubtful.is_none() && self.tasks.running.is_empty() && self.tasks.asking.is_none() && self.picture.of(&self.result) {
            let step = match text.trim().to_ascii_lowercase().as_str() {
                "next" | "next one" | "next picture" => 1,
                "back" | "go back" | "previous" | "previous one" | "previous picture" => -1,
                _ => 0,
            };
            if step != 0 && self.picture.turn(step) { self.repaint.request_repaint(); return; }
        }
        self.keys.settled();
        self.drop_check();
        self.stop_phone();
        if doubtful.is_none() && self.movie_request(&text, spoken) { return; }
        let text = if doubtful.is_none() && self.tasks.asking.is_none() { self.movie.followup(&text).unwrap_or(text) } else { text };
        if crate::link::words(&text).is_some() { self.linked.open = true; return; }
        if let Some(page) = window::wish(&text) { self.open_window(page); return; }
        if let Some(on) = auto_wish(&text) {
            if on && !self.auto { (self.offers, self.expanded) = (true, true); return; }
            if !on { self.set_auto(false); }
            self.result = format!("Auto mode is {}.", if on { "on" } else { "off" });
            return;
        }
        if let Some(change) = crate::ui::look::wish(&text) {
            self.look.apply(change);
            let _ = self.look.save();
            self.preview_look();
            self.result = change.reply();
            return;
        }
        if let Some(live) = self.live.as_mut() {
            live.send(&text);
            return;
        }
        let cmds = self.tasks.route(&text, spoken);
        self.cards.sync_waiting(&self.tasks);
        self.apply_cmds_with(cmds, doubtful);
    }
    fn apply_cmds(&mut self, cmds: Vec<TaskCmd>) {
        self.apply_cmds_with(cmds, None);
    }
    fn apply_cmds_with(&mut self, cmds: Vec<TaskCmd>, doubtful: Option<Option<u64>>) {
        for cmd in cmds {
            match cmd {
                TaskCmd::Share(id) => {
                    if let Some(proc) = self.procs.get(&id) {
                        let _ = std::fs::write(proc.dir.join("shared"), b"");
                    }
                }
                TaskCmd::Stop(id) => {
                    if let Some(proc) = self.procs.get(&id) {
                        let _ = proc.tx.send(Tell::Stop);
                    }
                }
                TaskCmd::More { id, line } => {
                    if let Some(proc) = self.procs.get(&id) {
                        let _ = proc.tx.send(Tell::More(line));
                    }
                }
                TaskCmd::Answer { id, n, answer } => {
                    if let (Some(proc), Some(wire)) = (self.procs.get(&id), answer.wire(n)) {
                        let _ = proc.tx.send(Tell::Wire(wire));
                    }
                }
                TaskCmd::Say(msg) => {
                    self.result = msg;
                }
                TaskCmd::Start { id, line, spoken: _, shared } => {
                    self.spawn_task_with(id, line, shared, false, None, None, doubtful);
                }
            }
        }
        self.colours();
    }
    fn spawn_task_with(
        &mut self,
        id: String,
        text: String,
        shared: bool,
        fired: bool,
        place: Option<String>,
        file_event: Option<String>,
        doubtful: Option<Option<u64>>,
    ) {
        let (tx, rx) = mpsc::channel();
        let (cancel, stop) = mpsc::channel();
        let repaint = self.repaint.clone();
        let key = self.key();
        let warm = (!shared && !fired && self.procs.is_empty())
            .then(|| self.warm.take().filter(|w| w.key == key && w.born.elapsed() < Duration::from_secs(110)))
            .flatten();
        let dir = match warm.as_ref() {
            Some(w) => w.dir.clone(),
            None => match make_task_dir(&id, shared) {
                Ok(d) => d,
                Err(e) => {
                    self.result = format!("Could not separate tasks: {e}");
                    if let Some(Some(answer)) = self.tasks.complete(&id,"") { self.says(answer); }
                    let next = self.tasks.on_finished(&id);
                    self.apply_cmds(next);
                    return;
                }
            },
        };
        let inside = self.inside();
        let checks = self.checks && inside && !shared && !fired;
        let edit = (!shared && !fired).then(|| self.edit.take().filter(|_| inside)).flatten();
        let auto = self.auto && inside && !fired;
        let starts = self.automatic && inside && !fired;
        let linked_req = self.linked.name(&id).is_some();
        let can_offer_starts = !self.automatic && inside && !fired && !shared && !linked_req;
        let learn_watch = self.watch.enabled && !shared && !fired;
        self.procs.insert(id.clone(), TaskProc { began: Instant::now(), tx: cancel, rx, dir: dir.clone() });
        let wire = self.tasks.running.iter().find(|w| w.id==id).and_then(|w| w.part_wire())
            .or_else(|| (inside && !fired && doubtful.is_none() && !linked_req).then(|| "\u{1}divide".into()));
        let run_id = id.clone();
        let cursor = self.cursor.clone();
        std::thread::spawn(move || {
            let exec = || -> io::Result<Option<(End, Option<String>)>> {
                let (mut child, mut input) = match warm.and_then(Warm::claim) {
                    Some(pair) => pair,
                    None => spawn(&key.0, &key.1, auto, checks, starts, &run_id, &dir)?,
                };
                if can_offer_starts { writeln!(input, "\u{1}starts-ask")?; }
                if let Some(wire) = wire { writeln!(input,"{wire}")?; }
                if fired {
                    if let Some(ev) = file_event {
                        writeln!(input, "\u{1}fired {ev}")?;
                    } else {
                        writeln!(input, "\u{1}fired")?;
                    }
                    if let Some(p) = place {
                        writeln!(input, "\u{1}place {p}")?;
                    }
                }
                if let Some((_, data)) = edit.filter(|(until, _)| *until > Instant::now()) {
                    writeln!(input, "\u{1}edit {data}")?;
                }
                if let Some(ago) = doubtful {
                    match ago {
                        Some(secs) => writeln!(input, "\u{1}heard {secs}")?,
                        None => writeln!(input, "\u{1}heard")?,
                    }
                }
                if learn_watch {
                    writeln!(input, "\u{1}watch")?;
                }
                writeln!(input, "{}", text.replace(['\r', '\n'], " "))?;
                input.flush()?;
                let events = {
                    let err = child.stderr.take().unwrap();
                    let updates = tx.clone();
                    let wake = repaint.clone();
                    let job = run_id.clone();
                    std::thread::spawn(move || {
                        let mut rest = String::new();
                        let mut proof = None;
                        let mut shown = false;
                        for line in io::BufReader::new(err).lines().map_while(Result::ok) {
                            // At once, not with the next picture of the bar: it is moved many times a second.
                            if let Some(v) = line.strip_prefix("\u{1}overlay ") { cursor.relay(v, &job); continue; }
                            let told = line.starts_with('\u{1}');
                            let words = |mark: &str| line.strip_prefix(mark).and_then(|v| serde_json::from_str::<String>(v).ok());
                            if let Some(data) = line.strip_prefix("\u{1}edit ") {
                                proof = Some(data.to_owned());
                            } else if let Some(plan) = line.strip_prefix("\u{1}continuing ").and_then(|s| serde_json::from_str(s).ok()) {
                                let _ = updates.send(TaskEvent::Continuing(plan));
                            } else if let Some(plan) = line.strip_prefix("\u{1}parts ").and_then(|s| serde_json::from_str(s).ok()) {
                                let _ = updates.send(TaskEvent::Plan(plan));
                            } else if let Some(ev) = crate::ui::cards::parse_wire(&line) {
                                let _ = updates.send(TaskEvent::Bg(ev));
                            } else if let Some(scene) = line.strip_prefix("\u{1}explain ") {
                                let _ = updates.send(TaskEvent::Explain(scene.to_owned()));
                            } else if line.starts_with("\u{1}mini ") {
                                let _ = updates.send(TaskEvent::Mini(line));
                            } else if let Some(point) = line.strip_prefix("\u{1}aim ").and_then(|p| serde_json::from_str(p).ok()) {
                                let _ = updates.send(TaskEvent::Aim(point));
                            } else if let Some(msg) = line.strip_prefix("\u{1}status ") {
                                let _ = updates.send(TaskEvent::Status(msg.to_owned()));
                            } else if line == "\u{1}asks" {
                                let _ = updates.send(TaskEvent::Asks);
                            } else if let Some(again) = line.strip_prefix("\u{1}needs-ai") {
                                let _ = updates.send(TaskEvent::NeedsAi(again == " again"));
                            } else if line == "\u{1}acted" {
                                let _ = updates.send(TaskEvent::Acted);
                            } else if line == "\u{1}awaits" {
                                let _ = updates.send(TaskEvent::Watch(true));
                            } else if line == "\u{1}awaits over" {
                                let _ = updates.send(TaskEvent::Watch(false));
                            } else if line == "\u{1}watch-start" {
                                let _ = updates.send(TaskEvent::LearnWatch(true));
                            } else if line == "\u{1}watch-stop" {
                                let _ = updates.send(TaskEvent::LearnWatch(false));
                            } else if line == "\u{1}timer" {
                                let _ = updates.send(TaskEvent::Timer);
                            } else if line == "\u{1}automatic on" {
                                if can_offer_starts {
                                    let _ = updates.send(TaskEvent::Automatic);
                                }
                            } else if let Some(json) = line.strip_prefix("\u{1}confirm ") {
                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(json) {
                                    if let (Some(n), Some(q)) = (v["n"].as_u64(), v["question"].as_str()) {
                                        let about = v["about"].as_str().unwrap_or_default().to_owned();
                                        let _ = updates.send(TaskEvent::Confirm(Confirm { n: n as usize, question: q.to_owned(), about }));
                                    }
                                }
                            } else if let Some(n) = line.strip_prefix("\u{1}settled ").and_then(|s| s.trim().parse::<usize>().ok()) {
                                let _ = updates.send(TaskEvent::Settled(n));
                            } else if let Some(message) = words("\u{1}beside ") {
                                shown = true;
                                let _ = updates.send(TaskEvent::Done(end(true, false, &message, &rest), true, proof.take()));
                            } else if let Some(message) = words("\u{1}corrected ").filter(|_| shown) {
                                let _ = updates.send(TaskEvent::Done(End::Words(message), false, None));
                            } else if !line.starts_with('\u{1}') || line == "\u{1}tick" || line.starts_with("\u{1}from ") || line == "\u{1}nothing" {
                                rest.push_str(&line);
                                rest.push('\n');
                            }
                            if told { wake.request_repaint(); }
                        }
                        (shown, rest, proof)
                    })
                };
                let waiter = std::thread::spawn(move || child.wait_with_output());
                let mut stopped = false;
                while !waiter.is_finished() {
                    match stop.recv_timeout(Duration::from_millis(60)) {
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Ok(Tell::Auto(on)) => if inside { let _ = writeln!(input, "\u{1}auto {}", if on { "on" } else { "off" }); let _ = input.flush(); },
                        Ok(Tell::More(more)) => { let _ = writeln!(input, "\u{1}more {}", more.replace(['\r', '\n'], " ")); let _ = input.flush(); }
                        Ok(Tell::Perhaps(more)) => { let _ = writeln!(input, "\u{1}perhaps {}", more.replace(['\r', '\n'], " ")); let _ = input.flush(); }
                        Ok(Tell::Hold) => { let _ = writeln!(input, "\u{1}hold"); let _ = input.flush(); }
                        Ok(Tell::Go) => { let _ = writeln!(input, "\u{1}go"); let _ = input.flush(); }
                        Ok(Tell::Wire(wire)) => { let _ = writeln!(input, "{wire}"); let _ = input.flush(); }
                        Ok(Tell::Takeover(url)) => { let _ = writeln!(input, "\u{1}takeover {}", url.replace(['\r', '\n'], " ")); let _ = input.flush(); }
                        Ok(Tell::Giveback) => { let _ = writeln!(input, "\u{1}giveback"); let _ = input.flush(); }
                        // A job waits then for “go on”. When the bar itself ends, it goes on later.
                        Ok(Tell::Stop) => { let _ = writeln!(input, "\u{1}stop"); let _ = input.flush(); stopped = true; break; }
                        _ => { stopped = true; break; }
                    }
                }
                // Closing the runner's input is the stop signal.
                drop(input);
                let output = waiter.join().map_err(|_| io::Error::other("Runner closed"))??;
                let (shown, err, proof) = events.join().map_err(|_| io::Error::other("Runner closed"))?;
                if shown { return Ok(None); }
                if output.status.success() && !stopped { let _ = tx.send(TaskEvent::Success); }
                let proof = proof.filter(|_| output.status.success() && !stopped);
                Ok(Some((end(output.status.success(), stopped, &String::from_utf8_lossy(&output.stdout), &err), proof)))
            };
            let done = exec().unwrap_or_else(|e| Some((End::Words(e.to_string()), None)));
            let _ = std::fs::remove_dir_all(&dir);
            if let Some((done, proof)) = done {
                let _ = tx.send(TaskEvent::Done(done, false, proof));
            }
            drop(tx);
            repaint.request_repaint();
        });
    }
    fn poll_tasks(&mut self, ctx: &egui::Context) -> bool {
        let mut changed = false;
        let ids: Vec<String> = self.procs.keys().cloned().collect();
        let mut finished = Vec::new();
        for id in ids {
            let mut events = Vec::new();
            let mut disconnected = false;
            if let Some(proc) = self.procs.get(&id) {
                loop {
                    match proc.rx.try_recv() {
                        Ok(ev) => events.push(ev),
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => { disconnected = true; break; }
                    }
                }
            }
            for ev in events {
                changed = true;
                if self.linked.progress(&id,&ev) { continue; }
                match ev {
                    TaskEvent::Continuing(plan) => {
                        let cmds = self.tasks.continuing(&id,plan);
                        self.apply_cmds(cmds);
                    }
                    TaskEvent::Plan(plan) => if let Some(w) = self.tasks.running.iter_mut().find(|w| w.id==id) { w.plan = Some(plan); },
                    TaskEvent::Asks => if let Some(w) = self.tasks.running.iter_mut().find(|w| w.id==id) { w.asks = true; },
                    TaskEvent::NeedsAi(again) => if let Some(w) = self.tasks.running.iter_mut().find(|w| w.id==id) { w.needs_ai = Some(again); },
                    TaskEvent::Success => if let Some(w) = self.tasks.running.iter_mut().find(|w| w.id==id) { w.success = true; },
                    TaskEvent::Aim(point) => {
                        if let Some(r) = self.seen(ctx) {
                            let bar = [r.left(),r.top(),r.width(),r.height()].map(f64::from);
                            if let Some([x,y]) = super::show::clear_point(bar,point,ctx.pixels_per_point().into(),crate::platform::displays) {
                                self.hook = Some(place::Hook::beside([x as f32, y as f32], r));
                            }
                        }
                    }
                    TaskEvent::Status(s) => {
                        if let Some(w) = self.tasks.running.iter_mut().find(|w| w.id == id) {
                            w.progress = s;
                        }
                    }
                    TaskEvent::Acted => self.tasks.on_acted(&id),
                    TaskEvent::Watch(on) => {
                        if let Some(w) = self.tasks.running.iter_mut().find(|w| w.id == id) {
                            w.watches = on;
                        }
                    }
                    TaskEvent::LearnWatch(true) => if !self.screen_locked { self.watch.start(&mut self.result, self.send.clone(), ctx.clone()); },
                    TaskEvent::LearnWatch(false) => self.watch.stop(false, &mut self.result, self.send.clone(), ctx.clone()),
                    TaskEvent::Confirm(c) => self.tasks.on_confirm(&id, c),
                    TaskEvent::Settled(n) => self.tasks.on_settled(&id, n),
                    TaskEvent::Timer => {
                        self.last_later_poll = ago(2);
                    }
                    TaskEvent::Automatic => {
                        self.enable_automatic_from_task();
                    }
                    TaskEvent::Bg(ev) => {
                        let now_ms = self.started.elapsed().as_millis() as u64;
                        self.cards.apply(ev, now_ms);
                    }
                    TaskEvent::Explain(scene) => self.drawn = Some((id.clone(), scene)),
                    TaskEvent::Mini(line) => {
                        if let Some(proc) = self.procs.get(&id) {
                            let tx = proc.tx.clone();
                            self.minis.wire(&line, &id, &tx, ctx);
                        }
                    }
                    TaskEvent::Done(done, checking, proof) => {
                        finished.push((id.clone(), done, checking, proof));
                    }
                }
            }
            if disconnected && !finished.iter().any(|(fid, ..)| fid == &id) {
                finished.push((id, End::Nothing, false, None));
            }
        }
        for (id, done, checking, proof) in finished {
            let needs_ai = self.tasks.running.iter().find(|w| w.id==id && !w.cancelled && self.linked.name(&id).is_none())
                .and_then(|w| w.needs_ai.map(|again| again.then(|| w.last_text.clone())));
            let asked = self.tasks.running.iter().any(|w| w.id == id && w.asks && !w.cancelled && (w.success || checking));
            if let Some(w) = self.tasks.running.iter().find(|w| w.id == id && !w.cancelled) {
                if let End::Words(words) = &done {
                    let ok = w.success || checking;
                    if !ok || !(w.asks || reply::asks(words)) {
                        self.island.flash(if ok { island::LEAF } else { island::EMBER }, ctx.input(|i| i.time));
                    }
                }
            }
            self.linked.finish(&id,&done);
            self.minis.end(&id);
            let proc = self.procs.remove(&id);
            self.cards.ended(&id);
            if self.tasks.running.len() == 1 {
                self.edit = proof.and_then(|data| {
                    let expires = data.split_once(' ')?.0.parse::<u64>().ok()?;
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?;
                    let remaining = Duration::from_millis(expires).checked_sub(now)?.min(Duration::from_secs(180));
                    ctx.request_repaint_after(remaining);
                    Some((Instant::now() + remaining, data))
                });
            }
            if checking {
                if let Some(p) = proc {
                    self.checking = Some((p.rx, p.tx));
                }
            }
            let group = self.tasks.complete(&id,match &done { End::Words(s)=>s, End::Tick=>"Done", End::Nothing=>"" });
            let resume = self.tasks.on_finished(&id);
            self.apply_cmds(resume);
            if self.ear.active {
                self.ear.note_exchange(self.started.elapsed().as_secs_f64());
            }
            if let Some(answer) = group {
                if let Some(text) = answer { self.says(text); }
                changed = true;
                continue;
            }
            self.ticked = (done == End::Tick && self.procs.is_empty()).then(Instant::now);
            if let End::Words(text) = done {
                // The place where that is set right opens, and what was asked goes on from there.
                if let Some(again) = needs_ai.filter(|_| self.procs.is_empty()) {
                    self.keys.trouble(again);
                    self.expanded = true;
                    ctx.request_repaint();
                }
                self.says(text);
                self.minute |= asked;
                self.picture.clear();
                if let Some((_, scene)) = self.drawn.take_if(|(from, _)| *from == id) { self.picture.set(&scene, &self.result); }
            } else if self.procs.is_empty() {
                self.result.clear();
            }
            changed = true;
        }
        while let Some((rx, _)) = &self.checking {
            match rx.try_recv() {
                Ok(TaskEvent::Done(done, _, _)) => {
                    self.checking = None;
                    if let End::Words(text) = done { self.says(text); }
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.checking = None,
                Err(mpsc::TryRecvError::Empty) => break,
                Ok(_) => {}
            }
        }
        changed
    }
    fn use_live_voice(&self) -> bool {
        #[cfg(feature = "mic")]
        { crate::providers::models::is_live(&self.provider) && self.voice_print.is_none() }
        #[cfg(not(feature = "mic"))]
        { false }
    }

    fn poll_lock(&mut self, ctx: &egui::Context) {
        let gap = self.last_frame.elapsed().unwrap_or_default();
        self.last_frame = std::time::SystemTime::now();
        let care = self.screen_locked || self.watch.is_recording() || self.voice_download.is_some() || self.dictation.is_some() || !self.procs.is_empty() || self.is_listening()
            || self.live.is_some() || self.movie.running() || self.automatic || !self.waiting_tasks.is_empty();
        if care {
            ctx.request_repaint_after(Duration::from_secs(1));
            if gap > Duration::from_secs(8) {
                self.lock_seen = None;
                self.locked(true, ctx);
                self.last_lock_poll = ago(2);
            }
        }
        if let Some(answer) = &self.lock_seen {
            let locked = match answer.try_recv() {
                Ok(locked) => locked,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => self.screen_locked,
            };
            self.lock_seen = None;
            self.locked(locked, ctx);
            return;
        }
        if !care || self.last_lock_poll.elapsed() < Duration::from_secs(2) { return; }
        self.last_lock_poll = Instant::now();
        let (tell, answer) = mpsc::channel();
        self.lock_seen = Some(answer);
        let wake = ctx.clone();
        std::thread::spawn(move || {
            if tell.send(screen_locked()).is_ok() { wake.request_repaint(); }
        });
    }

    fn locked(&mut self, locked: bool, ctx: &egui::Context) {
        if locked == self.screen_locked { return; }
        self.screen_locked = locked;
        if locked {
            self.prompt = None;
            self.drop_warm();
            if let Some(live) = self.live.take() { live.stop(); }
            if self.watch.is_recording() { self.watch.stop(true, &mut self.result, self.send.clone(), ctx.clone()); }
            if self.movie.running() { self.movie.stop(); }
            if self.is_listening() || self.dictation.is_some() {
                self.resume_after_lock = self.is_listening() && self.dictation.is_none();
                self.stop_listening();
            }
            for proc in self.procs.values() {
                let _ = proc.tx.send(Tell::Wire("\u{1}desk away".into()));
            }
        } else {
            for proc in self.procs.values() {
                let _ = proc.tx.send(Tell::Wire("\u{1}desk back".into()));
            }
            if std::mem::take(&mut self.resume_after_lock) {
                self.start_listening(ctx);
            }
        }
    }

    fn on_summon(&mut self, ctx: &egui::Context) {
        if self.screen_locked { return; }
        if self.tour.is_some() { return; }
        if self.typing && ctx.input(|i| i.focused && i.viewport().minimized != Some(true)) {
            #[cfg(windows)]
            if !self.movie.running() { self.go_away(ctx); }
            (self.typing, self.focus_input, self.expanded) = (false, false, false);
            self.welcomed();
            ctx.request_repaint();
            return;
        }
        self.linked.ready(ctx);
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        self.is_back(ctx);
        self.back_on_screen(ctx);
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        (self.typing, self.had_keyboard, self.focus_input) = (true, false, true);
        if self.ear.active || self.live.is_some() || self.prompt.is_some() || !self.shortcut_mic || !self.keep_listening || !self.draft.is_empty() || !self.procs.is_empty() { return; }
        let use_live = self.use_live_voice();
        if cfg!(feature = "mic") && !use_live && crate::voice::whisper::model_status() == crate::voice::whisper::ModelStatus::NeedsConsent
        {
            self.ask_download(ctx);
            ctx.request_repaint();
            return;
        }
        let voice_ready = use_live || super::shortcut::whisper_ready();
        match super::shortcut::summon_mode(
            cfg!(feature = "mic"),
            super::shortcut::mic_available(),
            super::shortcut::in_call(),
            voice_ready,
        ) {
            super::shortcut::SummonMode::Listen => {
                if use_live {
                    if self.live.is_none() {
                        let can_offer = !self.automatic && self.inside();
                        match Live::start(&self.provider, &self.model, self.automatic, can_offer, self.cursor.clone(), ctx) {
                            Ok(live) => {
                                self.live = Some(live);
                                self.result = "Listening…".into();
                                ctx.request_repaint();
                            }
                            Err(_) => {
                                self.focus_input = true;
                                self.result = "Could not start live voice.".into();
                                ctx.request_repaint();
                            }
                        }
                    }
                } else {
                    self.start_listening(ctx);
                }
            }
            super::shortcut::SummonMode::Type { reason } => {
                self.focus_input = true;
                self.result = reason.into();
                ctx.request_repaint();
            }
        }
    }
}
/// Linux desktops keep windows out from under the panel at the top of a screen. Asked for a place there they choose another,
/// and Openfall would not know where its island is.
fn under_panel([x, y, w, h]: [f64; 4]) -> [f64; 4] {
    #[cfg(target_os = "linux")]
    if let Some(top) = crate::platform::work_area().map(|a| a[1]).filter(|t| (y..y + h / 4.).contains(t)) { return [x, top, w, h + y - top]; }
    [x, y, w, h]
}
impl Drop for Bar {
    fn drop(&mut self) {
        self.quit_timer.take();
        self.movie.shutdown();
        self.stop_listening();
        self.drop_warm();
        self.minis.close_all();
        // Closing the channel ends each runner without sending `\u{1}stop`, so a job goes on after restart.
        self.procs.clear();
        if let Some(mut live) = self.live.take() {
            live.input.take();
            if live.child.kill().is_ok() { let _ = live.child.wait(); }
        }
        drop(self._bar_lock.take());
        if self.resident && !self.updating && (self.shortcut != "Off" || self.dictate) {
            super::shortcut::spawn_agent();
        }
    }
}

use letters::drawable;

mod view;
mod cursor;
mod tray;
mod island;
mod flight;
mod letters;
mod emoji;
mod demo;
mod reply;
mod controls;
mod tour;
mod place;
mod movie;
mod picture;
mod keys;
mod activity;
mod window;
mod linked;
pub(super) mod mini;

fn check_update(tx: mpsc::Sender<Event>, ctx: egui::Context) {
    if crate::net::update::REPOSITORY.is_empty() { return; }
    std::thread::spawn(move || {
        if let Some(url) = crate::providers::config_dir().and_then(|d| crate::net::update::check(&d)) {
            let _ = tx.send(Event::Update(url));
            ctx.request_repaint();
        }
    });
}

pub fn run(review: bool) -> Result<(), String> {
    run_with(review, false)
}

pub fn run_summoned() -> Result<(), String> {
    if super::shortcut::bar_running() {
        if let Some(dir) = crate::providers::config_dir() {
            let _ = super::shortcut::signal_summon(&dir);
        }
        return Ok(());
    }
    run_with(false, true)
}

fn run_with(review: bool, summoned: bool) -> Result<(), String> {
    let request = if review {
        Some(serde_json::from_reader(io::stdin().take(16384)).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let dir = crate::providers::config_dir();
    let mut bar_lock = if review { None } else { super::shortcut::try_lock("bar.lock") };
    if !review && dir.is_some() && bar_lock.is_none() {
        if let Some(d) = &dir {
            let _ = if summoned { super::shortcut::signal_summon(d) } else { super::shortcut::signal_show(d) };
        }
        // After an update the old one may still be closing.
        let end = Instant::now() + Duration::from_secs(3);
        while bar_lock.is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100));
            bar_lock = super::shortcut::try_lock("bar.lock");
        }
        // Where no such file can be made, nobody holds it either.
        let held = dir.as_ref().is_some_and(|d| std::fs::OpenOptions::new().read(true).write(true).open(d.join("bar.lock")).is_ok());
        if bar_lock.is_none() && held { return Ok(()); }
    }
    let first = !review && dir.as_ref().is_some_and(|d| !d.join("practiced").exists());
    let auto = !review && dir.as_ref().is_some_and(|d| d.join("auto-mode").exists());
    let automatic = !review && dir.as_ref().is_some_and(|d| d.join("automatic-tasks").exists());
    // As on the Mac: who has it installed finds the shortcut ready, and can switch that off.
    if let Some(d) = dir.as_ref().filter(|d| !review && !d.join("shortcut-offered").exists() && super::shortcut::installed()) {
        if preference("shortcut-offered", true).is_ok() && !d.join("shortcut-after-quit").exists() && preference("shortcut-after-quit", true).is_ok() {
            std::thread::spawn(|| { let _ = super::shortcut::set_autostart(true); });
        }
    }
    let resident = !review && dir.as_ref().is_some_and(|d| d.join("shortcut-after-quit").exists());
    let updates = !review && dir.as_ref().is_some_and(|d| !d.join("updates-off").exists());
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Openfall")
        .with_app_id("openfall")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        // Who has just started it wants to write.
        .with_active(!review)
        .with_always_on_top()
        .with_taskbar(false)
        .with_inner_size([island::WIDE + 2. * place::EDGE, island::HIGH + 2. * place::EDGE]);
    #[cfg(target_os = "linux")]
    if !review && !super::kept_in_place() { viewport = viewport.with_inner_size(place::ROOM); }
    if review { viewport = viewport.with_position([32., 110.]); }
    let icon = std::sync::Arc::new(eframe::icon_data::from_png_bytes(include_bytes!("bar/icon.png")).unwrap_or_default());
    viewport = viewport.with_icon(icon.clone());
    super::open(
        "Openfall",
        viewport,
        Box::new(move |cc| {
            letters::dress(&cc.egui_ctx, place::letters());
            #[cfg(target_os = "linux")]
            let own_id = {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                let id = cc.window_handle().ok().and_then(|h| match h.as_raw() { RawWindowHandle::Xlib(h) => Some(h.window as u32), RawWindowHandle::Xcb(h) => Some(h.window.get()), _ => None });
                id
            };
            #[cfg(target_os = "linux")]
            if let Some(id) = own_id { crate::platform::floats(id); }
            let (send, events) = mpsc::channel();
            if updates { check_update(send.clone(), cc.egui_ctx.clone()); }
            let agents = if review { serde_json::Value::Null } else { crate::providers::models::catalog() };
            let provider = agents
                .as_array()
                .and_then(|a| a.iter().find(|e| e["available"] == true && e["id"] != "local"))
                .and_then(|e| e["id"].as_str())
                .unwrap_or("local")
                .to_owned();
            let shortcut = crate::providers::config_dir()
                    .and_then(|dir| std::fs::read_to_string(dir.join("summon-shortcut")).ok())
                    .map_or_else(usual_shortcut, |value| shortcut(&value));
            if !review { tray::start(send.clone(), cc.egui_ctx.clone()); }
            let mut summon = super::summon::Shortcut::new(cc.egui_ctx.clone(), false);
            #[cfg(target_os = "linux")]
            if !review { std::thread::spawn(super::shortcut::into_the_menu); }
            if !review { summon.set(shortcut); }
            let dictate = !review && !dir.as_ref().is_some_and(|d| d.join("dictation-off").exists());
            let mut typing_key = super::summon::Shortcut::new(cc.egui_ctx.clone(), true);
            let typing_launch = if std::env::args().nth(1).as_deref() == Some("--dictation") {
                std::env::args().nth(2).and_then(|v| v.parse().ok()).zip(std::env::args().nth(3).and_then(|v| v.parse().ok()))
            } else { None };
            if dictate && typing_launch.is_none() && shortcut != "Ctrl-Alt-Space" { typing_key.set("Ctrl-Alt-Space"); }
            Ok(Box::new(Bar {
                typing_key, typing_launch, dictate, dictation: None,
                keep_listening: !review && dir.as_ref().is_none_or(|d| !d.join("keep-listening-off").exists()),
                shortcut_mic: !review && dir.as_ref().is_none_or(|d| !d.join("shortcut-mic-off").exists()),
                tidy: !review && typing::tidy_enabled(),
                shortcut, summon,
                resident,
                pending_summon: summoned && !review,
                summon_seen: String::new(),
                show_seen: String::new(),
                conflict_shown: false,
                screen_locked: false,
                repaint: cc.egui_ctx.clone(),
                last_frame: std::time::SystemTime::now(),
                last_lock_poll: ago(2),
                lock_seen: None,
                resume_after_lock: false,
                focus_input: !review,
                _signals: dir.clone().filter(|_| !review).map(|d| watch_signals(d, send.clone(), cc.egui_ctx.clone())),
                _bar_lock: bar_lock,
                save_failed: false,
                linked: { let mut linked = linked::Linked::default(); if !review { linked.ready(&cc.egui_ctx); } linked },
                keys: keys::Keys::default(),
                agents,
                provider,
                model: String::new(),
                request,
                expanded: false,
                island: Default::default(),
                flight: None,
                cursor: Default::default(),
                cursor_works: false,
                away: false,
                quit_timer: None,
                typing: !review && !summoned,
                had_keyboard: false,
                welcome: first,
                tour: first.then_some(0),
                icon,
                home: None,
                hook: None,
                fitted: None,
                said: None,
                replied: String::new(),
                minute: false,
                reply: Default::default(),
                roomy: None,
                #[cfg(target_os = "linux")]
                own_id,
                gave: None,
                send, events, updates, auto,
                offers: false,
                automatic,
                offers_automatic: false,
                signals: crate::ui::later::Signals::default(),
                later_probe: crate::ui::later::NativeProbe,
                last_later_poll: ago(2),
                waiting_tasks: Vec::new(),
                window_watches: HashMap::new(),
                window_watch_retries: HashMap::new(),
                window_hits: Vec::new(),
                prompt: None,
                preview: None,
                preview_at: None,
                setup: String::new(),
                servers: None,
                pulling: false,
                release: None,
                updating: false,
                started: Instant::now(),
                draft: String::new(),
                movie: Default::default(),
                picture: Default::default(),
                drawn: None,
                result: String::new(),
                ticked: None,
                tasks: Tasks::default(),
                cards: crate::ui::cards::CardDeck::default(),
                minis: mini::MiniWindows::default(),
                card_pictures: HashMap::new(),
                procs: HashMap::new(),
                checking: None,
                checks: !review && dir.as_ref().is_some_and(|d| !d.join("checks-off").exists()),
                #[cfg(feature = "realtime")]
                ext: crate::browser::bridge::state_dir().ok().is_some_and(|d| crate::browser::bridge::status(&d) != crate::browser::bridge::Status::Off),
                warm: None,
                edit: Default::default(),
                live: None,
                ear: crate::voice::ear::Listener::default(),
                #[cfg(feature = "mic")]
                ear_worker: None,
                window: window::Window::default(),
                forgets: false,
                look: if review { crate::ui::look::Look::default() } else { crate::ui::look::Look::load() },
                instructions_draft: String::new(),
                instructions_saved: String::new(),
                memory_facts: Vec::new(),
                memory_phrases: Vec::new(),
                #[cfg(feature = "realtime")]
                ext_seen: (None, crate::browser::bridge::Status::Off),
                extras: {
                    let mut e = menu::MenuExtras::default();
                    if !review { e.run_mode = crate::cli::memory::load_bar_mode(); }
                    e
                },
                watch: watch::WatchUi::load(!review && dir.as_ref().is_some_and(|d| d.join("learn-by-watching").exists())),
                #[cfg(feature = "mic")]
                voice_print: if review { None } else { dir.as_deref().and_then(crate::voice::print::load) },
                #[cfg(feature = "mic")]
                voice_enrollment: None,
                #[cfg(feature = "mic")]
                voice_notice: None,
                voice_download: None,
                place_bar: true,
            }))
        }),
    )
}

/// Whether the screen is currently locked or inactive. Returns false when unknown.
fn screen_locked() -> bool {
    #[cfg(windows)]
    { !crate::link::awake() }
    #[cfg(target_os = "linux")]
    {
        crate::link::login_state().is_some_and(|info| super::later::parse_linux_locked(&info))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    { false }
}

#[test]
fn summon_preference_accepts_only_menu_choices() {
    for key in SHORTCUTS {
        assert_eq!(shortcut(key), key);
    }
    assert_eq!(shortcut("unknown"), "Alt-Space");
}

#[test]
fn auto_mode_is_switched_by_these_words_and_no_others() {
    for on in ["auto mode on", "Turn on auto mode.", "Openfall, turn on auto mode", "switch to auto mode please", "enable automatic mode", "go into auto mode", "auto-mode on", "Auto mode", "can you turn on auto mode", "I want auto mode", "auto mode chalu karo"] { assert_eq!(auto_wish(on), Some(true), "{on}"); }
    for off in ["auto mode off", "Turn auto mode off.", "stop auto mode", "turn off auto mode now", "disable automatic mode", "exit auto mode", "don’t use auto mode", "I don't want auto mode", "no auto mode", "automode off", "auto mode band karo"] { assert_eq!(auto_wish(off), Some(false), "{off}"); }
    for other in ["", "auto", "mode on", "what is auto mode", "explain auto mode", "turn on dark mode", "open the auto mode settings", "set the car to auto mode in the game", "search for auto mode", "turn on auto mode and order it", "turn off the auto save mode"] { assert_eq!(auto_wish(other), None, "{other}"); }
}

#[test]
fn the_signs_are_in_the_font() {
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |_| {});
    assert!(ctx.fonts(|f| f.has_glyphs(&egui::FontId::default(), "✔☰■×🎤…·")));
    // An emoji is there in colour, or not at all, but never as a box.
    let shown = emoji::plain(&drawable(&ctx, "K2: 8,611 m \u{1f3d4}\u{fe0f} ₹45"));
    assert!(["K2: 8,611 m  ₹45", "K2: 8,611 m \u{1f3d4}\u{fe0f} ₹45"].contains(&shown.as_str()), "{shown}");
}

#[test]
fn preview_preserves_engine_rows() {
    let view = serde_json::json!({
        "app":"Practice Notes", "untrusted_elements":["#1 field  Hello!", "#2 button Save"],
        "warning":"Review"
    });
    assert_eq!(preview_text(&view), "App: Practice Notes\n#1 field  Hello!\n#2 button Save\nWARNING: Review");
}

#[test]
fn missing_runner_error_names_the_helper_and_fix() {
    let runner = if cfg!(windows) { "openfall-runner.exe" } else { "openfall-runner" };
    let msg = runner_spawn_error(io::Error::new(io::ErrorKind::NotFound, "missing"), runner).to_string();
    assert!(msg.contains(runner) && msg.contains("same folder"), "{msg}");
}
