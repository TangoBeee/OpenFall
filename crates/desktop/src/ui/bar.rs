use eframe::egui::{self, Color32, ViewportCommand};
use crate::agent::telling::{end, End};
use std::{
    io::{self, BufRead, Read, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};
const SHORTCUTS: [&str; 4] = ["Alt-Space", "Ctrl-Alt-Space", "Shift-Alt-Space", "Off"];

fn shortcut(value: &str) -> &'static str {
    SHORTCUTS.into_iter().find(|s| *s == value).unwrap_or(SHORTCUTS[0])
}

fn save_shortcut(value: &str) -> io::Result<()> {
    let dir = crate::providers::config_dir().ok_or_else(|| io::Error::other("No settings directory"))?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("summon-shortcut"), value)
}

enum Event {
    Preview(String),
    Detected((String, bool)),
    Progress(u8),
    Pulled(&'static str),
    Update(String),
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
enum Tell { Stop, Auto(bool) }
struct Bar {
    events: mpsc::Receiver<Event>,
    send: mpsc::Sender<Event>,
    practice: Option<usize>,
    preview: Option<String>,
    preview_at: Option<Instant>,
    setup: String,
    servers: Option<(String, bool)>,
    pulling: bool,
    updates: bool,
    checks: bool,
    #[cfg(feature = "realtime")]
    ext: bool,
    /// Auto mode: nothing is asked. Whether it is on, and whether the one question before it is open.
    auto: bool,
    offers: bool,
    release: Option<String>,
    summon: super::summon::Shortcut,
    shortcut: &'static str,
    save_failed: bool,
    agents: serde_json::Value,
    provider: String,
    model: String,
    request: Option<serde_json::Value>,
    expanded: bool,
    started: Instant,
    draft: String,
    result: String,
    /// Since when the tick is there that says it is done.
    ticked: Option<Instant>,
    task: Option<mpsc::Receiver<(End, bool, Option<String>)>>,
    checking: Option<mpsc::Receiver<(End, bool, Option<String>)>>,
    stop: Option<mpsc::Sender<Tell>>,
    warm: Option<Warm>,
    edit: Option<(Instant,String)>,
    live: Option<Live>,
    listening: Option<mpsc::Receiver<Result<String, String>>>,
    place_bar: bool,
}
/// A live voice session: `openfall live --mic --events` with its events read here.
struct Live {
    child: Child,
    input: Option<ChildStdin>,
    events: mpsc::Receiver<String>,
}
impl Live {
    fn start(model: &str) -> io::Result<Live> {
        let mut cmd = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.args(["live", "--mic", "--events"]);
        if !model.is_empty() {
            cmd.args(["--model", model]);
        }
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let input = child.stdin.take();
        let (tx, events) = mpsc::channel();
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let errors = tx.clone();
        std::thread::spawn(move || {
            let Some(out) = out else { return };
            for line in io::BufReader::new(out).lines().map_while(|l| l.ok()) {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                let text = v["text"].as_str().unwrap_or_default();
                let shown = match v["ev"].as_str().unwrap_or_default() {
                    "ready" | "listening" => "Listening…".to_owned(),
                    "heard" => "Thinking…".to_owned(),
                    "status" | "step" => if text.is_empty() { "Thinking…".to_owned() } else { text.to_owned() },
                    "done" | "stopped" | "error" => text.to_owned(),
                    _ => continue,
                };
                if !shown.is_empty() && tx.send(shown).is_err() {
                    return;
                }
            }
            let _ = tx.send("\u{0}".into());
        });
        std::thread::spawn(move || {
            if let Some(err) = err {
                for line in io::BufReader::new(err).lines().map_while(|l| l.ok()).filter(|l| !l.trim().is_empty()) {
                    let _ = errors.send(line);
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
            let _ = self.child.kill();
        });
    }
}
/// The runner for the chosen agent, started while the person types so the
/// model connection is warm by the time they press Enter.
struct Warm {
    key: (String, String),
    child: Child,
    input: ChildStdin,
    born: Instant,
}
fn spawn(provider: &str, model: &str, auto: bool, checks: bool) -> io::Result<(Child, ChildStdin)> {
    let bridge = std::env::current_exe()?;
    let agent = bridge.with_file_name(if cfg!(windows) { "openfall-runner.exe" } else { "openfall-runner" });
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
        .env("OPENFALL_BAR_STATUS", "1")
        .env("OPENFALL_BESIDE", if checks { "1" } else { "0" })
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().ok_or_else(|| io::Error::other("No runner input"))?;
    // The first thing it hears. It believes this only from the bar that started it.
    if auto { writeln!(input, "\u{1}auto on")?; }
    Ok((child, input))
}
impl Bar {
    fn poll(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Preview(text) => { if self.preview.is_some() { self.preview = Some(text); } }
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
            }
        }
    }

    fn monitor(&mut self, ctx: &egui::Context, selection: Option<&str>) {
        let Some(dir) = crate::providers::config_dir() else { return };
        if selection.is_some() && std::fs::create_dir_all(&dir).is_err() {
            self.setup = "Cannot save monitor choice".into();
            return;
        }
        match crate::ui::overlay::bar_monitor(&dir.join("bar-monitor"), selection) {
            Ok([x,y,_,_]) => {
                let scale = ctx.pixels_per_point();
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(x as f32 / scale + 32., y as f32 / scale + 36.)));
            }
            Err(e) if selection.is_some() => self.setup = e,
            Err(_) => (),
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
        // A task that is under way hears of it too: its next step asks again, or no more.
        if let Some(task) = &self.stop { let _ = task.send(Tell::Auto(on)); }
        if let Some(mut w) = self.warm.take() { let _ = w.child.kill(); }
    }
    /// One question before it is on, and none before it is off.
    fn auto_mode(&mut self, ui: &mut egui::Ui) {
        if self.offers {
            ui.heading("Turn on auto mode?");
            ui.label("Openfall will not ask you anything any more. When you write “order it”, “pay the bill”, “send it” or “delete it”, it does that at once, and some of it cannot be undone.");
            ui.label("It still does only what you asked for. It never types passwords, card numbers or codes, and never pays twice for one request.");
            ui.horizontal(|ui| {
                if ui.button("Turn On").clicked() { self.set_auto(true); }
                if ui.button("Cancel").clicked() { self.offers = false; }
            });
            return;
        }
        let mut on = self.auto;
        if ui.checkbox(&mut on, "Auto mode: never ask").changed() {
            if on { self.offers = true; } else { self.set_auto(false); }
        }
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Bar monitor", |ui| {
            for (id, [_,_,w,h]) in crate::platform::displays() {
                if ui.button(format!("{id} · {w} × {h}")).clicked() {
                    self.monitor(ui.ctx(), Some(&id));
                    ui.close_menu();
                }
            }
        });
        if let Some(step) = self.practice {
            ui.heading("Practice Notes");
            ui.small("Local simulation · No files are changed.");
            let notes = ["Try a request", "Empty draft", "Hello!", "Delete this note? · Hello!", "Denied · Hello!", "Allowed once · Note deleted"];
            ui.label(notes[step]);
            if step == 3 {
                if ui.button("Deny").clicked() { self.practice = Some(4); }
                if ui.button("Allow once").clicked() { self.practice = Some(5); }
            } else if step < 3 && ui.button(["Open Practice Notes", "Type “Hello!”", "Delete practice note…"][step]).clicked() {
                self.practice = Some(step+1);
            }
            if ui.button(if step >= 4 { "Finish" } else { "Skip practice" }).clicked() {
                self.practice = None;
                if preference("practiced", true).is_err() { ui.label("Could not save preference."); }
            }
            return;
        }
        if let Some(text) = &self.preview {
            let close = ui.button("Close local preview").clicked();
            ui.monospace(text);
            if close {
                self.preview = None;
                self.preview_at = None;
            } else if let Some(at) = self.preview_at {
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
            return;
        }
        if self.pulling {
            ui.label(&self.setup);
            return;
        }
        if ui.button("Show what the agent sees").clicked() {
            self.preview = Some("Switch to the target window within 3 seconds…".into());
            self.preview_at = Some(Instant::now() + Duration::from_secs(3));
        }
        if ui.button("Practice").clicked() { self.practice = Some(0); }
        if ui.button("Set up a local model").clicked() {
            self.setup.clear();
            let tx = self.send.clone();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(Event::Detected(crate::net::local_server::detect()));
                ctx.request_repaint();
            });
        }
        if let Some((names, installed)) = &self.servers {
            ui.label(format!("Local ports detected: {}", if names.is_empty() { "none" } else { names }));
            if !installed {
                ui.hyperlink_to("Download Ollama", "https://ollama.com/download");
            } else if ui.button(format!("Download and select {} via Ollama", crate::net::local_server::MODEL)).clicked() {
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
        if !self.setup.is_empty() { ui.label(&self.setup); }
        if self.setup == "Ollama is not installed." {
            ui.hyperlink_to("Download Ollama", "https://ollama.com/download");
        }
        if ui.checkbox(&mut self.checks, "Check uncertain actions with AI").changed() {
            if preference("checks-off", !self.checks).is_err() { self.checks = !self.checks; }
            self.drop_check();
            if let Some(mut w) = self.warm.take() { let _ = w.child.kill(); }
        }
        #[cfg(feature = "realtime")]
        if ui.checkbox(&mut self.ext, "Browser extension (optional)").changed() {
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
        }
        if ui.checkbox(&mut self.updates, "Check for updates daily").changed() {
            if preference("updates-off", !self.updates).is_err() {
                self.updates = !self.updates;
            } else if self.updates {
                check_update(self.send.clone(), ui.ctx().clone());
            } else {
                self.release = None;
            }
        }
        if let Some(url) = &self.release { ui.hyperlink_to("Update available", url); }
        ui.separator();
    }

    fn key(&self) -> (String, String) {
        (self.provider.clone(), self.model.clone())
    }
    fn prewarm(&mut self) {
        if self.task.is_some() || self.draft.trim().is_empty() {
            return;
        }
        let key = self.key();
        if self.warm.as_ref().is_some_and(|w| w.key == key && w.born.elapsed() < Duration::from_secs(110)) {
            return;
        }
        self.warm = spawn(&key.0, &key.1, self.auto && self.inside(), self.checks).ok().map(|(child, input)| Warm { key, child, input, born: Instant::now() });
    }
    fn drop_check(&mut self) {
        if self.checking.take().is_some() { self.stop = None; }
    }
    fn submit(&mut self) {
        if self.task.is_some() || self.draft.trim().is_empty() {
            return;
        }
        self.drop_check();
        if let Some(on) = auto_wish(&self.draft) {
            self.draft.clear();
            if on && !self.auto { (self.offers, self.expanded) = (true, true); return; }
            if !on { self.set_auto(false); }
            self.result = format!("Auto mode is {}.", if on { "on" } else { "off" });
            return;
        }
        if let Some(live) = self.live.as_mut() {
            live.send(&std::mem::take(&mut self.draft));
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (cancel, stop) = mpsc::channel();
        self.task = Some(rx);
        self.stop = Some(cancel);
        let key = self.key();
        let warm = self.warm.take().filter(|w| w.key == key && w.born.elapsed() < Duration::from_secs(110));
        let inside = self.inside();
        let checks = self.checks && inside;
        let edit = self.edit.take().filter(|_| inside);
        let (text, auto) = (std::mem::take(&mut self.draft), self.auto && inside);
        std::thread::spawn(move || {
            let exec = || -> io::Result<Option<(End,Option<String>)>> {
                let (mut child, mut input) = match warm {
                    Some(w) => (w.child, w.input),
                    None => spawn(&key.0, &key.1, auto, checks)?,
                };
                if let Some((_,data)) = edit.filter(|(until,_)| *until > Instant::now()) {
                    writeln!(input, "\u{1}edit {data}")?;
                }
                writeln!(input, "{}", text.replace(['\r', '\n'], " "))?;
                input.flush()?;
                let events = {
                    let err = child.stderr.take().unwrap();
                    let updates = tx.clone();
                    std::thread::spawn(move || {
                        let mut rest = String::new();
                        let mut proof = None;
                        let mut shown = false;
                        for line in io::BufReader::new(err).lines().map_while(Result::ok) {
                            let words = |mark: &str| line.strip_prefix(mark).and_then(|v| serde_json::from_str::<String>(v).ok());
                            if let Some(data) = line.strip_prefix("\u{1}edit ") {
                                proof = Some(data.to_owned());
                            } else if let Some(message) = words("\u{1}beside ") {
                                shown = true;
                                let _ = updates.send((end(true, false, &message, &rest), true, proof.take()));
                            } else if let Some(message) = words("\u{1}corrected ").filter(|_| shown) {
                                let _ = updates.send((End::Words(message), false, None));
                            } else if !line.starts_with('\u{1}') || line == "\u{1}tick" || line.starts_with("\u{1}from ") || line == "\u{1}nothing" {
                                rest.push_str(&line);
                                rest.push('\n');
                            }
                        }
                        (shown, rest, proof)
                    })
                };
                let waiter = std::thread::spawn(move || child.wait_with_output());
                let mut stopped = false;
                while !waiter.is_finished() {
                    match stop.recv_timeout(Duration::from_millis(60)) {
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Ok(Tell::Auto(on)) => if inside { let _ = writeln!(input, "\u{1}auto {}", if on { "on" } else { "off" }); },
                        _ => { stopped = true; break; }
                    }
                }
                // Closing the runner's input is the stop signal.
                drop(input);
                let output = waiter.join().map_err(|_| io::Error::other("Runner closed"))??;
                let (shown, err, proof) = events.join().map_err(|_| io::Error::other("Runner closed"))?;
                if shown { return Ok(None); }
                let proof = proof.filter(|_| output.status.success() && !stopped);
                Ok(Some((end(output.status.success(), stopped, &String::from_utf8_lossy(&output.stdout), &err), proof)))
            };
            if let Some((done,proof)) = exec().unwrap_or_else(|e| Some((End::Words(e.to_string()),None))) { let _ = tx.send((done, false, proof)); }
        });
    }
}
impl Drop for Bar {
    fn drop(&mut self) {
        if let Some(mut w) = self.warm.take() {
            let _ = w.child.kill();
        }
        if let Some(live) = self.live.take() {
            live.stop();
        }
    }
}

/// Without the signs that are not in the font and would be drawn as a box. Letters stay, whatever they are.
fn drawable(ctx: &egui::Context, text: &str) -> String {
    ctx.fonts(|f| text.chars().filter(|&c| c.is_ascii() || c.is_alphanumeric() || c.is_whitespace() || f.has_glyph(&egui::FontId::default(), c)).collect())
}

mod view;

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
    let request = if review {
        Some(serde_json::from_reader(io::stdin().take(16384)).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let dir = crate::providers::config_dir();
    let first = !review && dir.as_ref().is_some_and(|d| !d.join("practiced").exists());
    let auto = !review && dir.as_ref().is_some_and(|d| d.join("auto-mode").exists());
    let updates = !review && dir.as_ref().is_some_and(|d| !d.join("updates-off").exists());
    let viewport = egui::ViewportBuilder::default()
        .with_title("Openfall")
        .with_decorations(false)
        .with_active(false)
        .with_always_on_top()
        .with_position([32., if review { 110. } else { 36. }])
        .with_inner_size([if review { 220. } else { 350. }, if first { 260. } else { 46. }]);
    eframe::run_native(
        "Openfall",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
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
                    .map_or(SHORTCUTS[0], |value| shortcut(&value));
            let mut summon = super::summon::Shortcut::new(cc.egui_ctx.clone());
            if !review { summon.set(shortcut); }
            Ok(Box::new(Bar {
                shortcut, summon,
                save_failed: false,
                agents,
                provider,
                model: String::new(),
                request,
                expanded: first,
                practice: first.then_some(0),
                send, events, updates, auto,
                offers: false,
                preview: None,
                preview_at: None,
                setup: String::new(),
                servers: None,
                pulling: false,
                release: None,
                started: Instant::now(),
                draft: String::new(),
                result: String::new(),
                ticked: None,
                task: None,
                checking: None,
                checks: !review && dir.is_some_and(|d| !d.join("checks-off").exists()),
                #[cfg(feature = "realtime")]
                ext: crate::browser::bridge::state_dir().ok().is_some_and(|d| crate::browser::bridge::status(&d) != crate::browser::bridge::Status::Off),
                stop: None,
                warm: None,
                edit: Default::default(),
                live: None,
                listening: None,
                place_bar: !review,
            }))
        }),
    )
    .map_err(|e| e.to_string())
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
    assert_eq!(drawable(&ctx, "K2: 8,611 m \u{1f3d4}\u{fe0f} ₹45 ☀\u{fe0f}"), "K2: 8,611 m  ₹45 ☀");
}

#[test]
fn preview_preserves_engine_rows() {
    let view = serde_json::json!({
        "app":"Practice Notes", "untrusted_elements":["#1 field  Hello!", "#2 button Save"],
        "warning":"Review"
    });
    assert_eq!(preview_text(&view), "App: Practice Notes\n#1 field  Hello!\n#2 button Save\nWARNING: Review");
}
