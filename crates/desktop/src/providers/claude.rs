//! Claude Code, the person's own: the program as it is, signed in by them, running its own loop.
//! Openfall is the one tool it has. A call of that tool runs commands, and what the call returns is
//! what the engine tells every model: what came of them, and what is on the screen now. So all that
//! the engine does (certain steps first, live play, drawing, questions in words) is there for it too.
use super::*;
use crate::mcp::join::Door;
use std::{path::Path, sync::{Arc, Mutex}};

const FAIL: &str = "Claude Code failed. Check that it is installed and signed in: run claude once in a terminal.";
pub(super) const SIGN_IN: &str = "Claude Code is not signed in. Open a terminal, type claude and sign in there. Then try again.";
const MISSING: &str = "Claude Code not found. Install it and sign in, or pick another agent.";
const SILENT_NOW: &str = "Claude Code stopped answering. Try again, or pick another agent or model in the Openfall menu.";
/// What the instructions for every model leave open: how the commands get to the engine.
const HOW: &str = "\n\nYour commands go through the tool act: `commands` holds the lines, and what the call returns is what came of them and what is on the screen now. Every answer of yours is one single call of act and nothing else: no words before it, and never two calls at once. `done` and `ask` go through it as well.";
/// These models think before every reply unless they are told not to, also at the lowest effort, and the
/// first command waits for that. A plain screen needs no thought; the exceptions are where it helps.
pub(super) const AT_ONCE: &str = "\n\nReply immediately, without thinking first: on an ordinary screen even one line of thinking is too slow. Think only where prices, amounts or several conditions have to be compared, or when your last commands did not work.";
/// Takes the place of a reply that never came.
const AGAIN: &str = "(Your last reply did not arrive. Give it again now.)";
/// One that takes over in the middle of the work is told the beginning, and then what came last.
const TAKES_OVER: &str = "\n\n(You have been at work on this for a while already. This is what came of your last commands and what is there now:)\n";
/// So long it may think before that counts as silence.
const THINKS: Duration = Duration::from_secs(45);
/// The one that is quick enough for this, unless the person picks another.
const USUAL: &str = "haiku";

/// What comes in: a line of the program, or a call of our tool.
enum Event { Said(Value), Call { id: Value, commands: String }, Gone }

/// The text of `commands` while the call is still being written, as pieces of JSON.
#[derive(Default)]
struct Lines { raw: String, at: usize, inside: bool, over: bool }
impl Lines {
    fn feed(&mut self, more: &str) -> String {
        self.raw.push_str(more);
        if !self.inside {
            let Some(key) = self.raw.find("\"commands\"") else { return String::new() };
            let Some(quote) = self.raw[key + 10..].find('"') else { return String::new() };
            (self.inside, self.at) = (true, key + 11 + quote);
        }
        let mut out = String::new();
        while !self.over {
            let rest = &self.raw[self.at..];
            let Some(c) = rest.chars().next() else { break };
            if c == '"' { self.over = true; break; }
            // An escape that is not all there yet waits for the next piece.
            let len = match c {
                '\\' => match rest.as_bytes().get(1) {
                    None => break,
                    Some(b'u') if rest.len() < 6 => break,
                    // Half of a character: the other half comes right after it.
                    Some(b'u') if rest[2..].to_ascii_lowercase().starts_with(['d']) && matches!(rest.as_bytes()[3], b'8' | b'9' | b'a' | b'b' | b'A' | b'B') => if rest.len() < 12 { break } else { 12 },
                    Some(b'u') => 6,
                    Some(_) => 2,
                },
                c => c.len_utf8(),
            };
            let Some(piece) = rest.get(..len) else { break };
            if c == '\\' { out.push_str(&serde_json::from_str::<String>(&format!("\"{piece}\"")).unwrap_or_default()); } else { out.push(c); }
            self.at += len;
        }
        out
    }
}
#[test]
fn a_call_is_read_while_it_is_written() {
    let text = "click 3\nfill 4 \"blue pen\"\nsay \"ça va 🖊️ \\ / ok\"\ndone \"x\ty\"";
    let whole = json!({"commands": text}).to_string();
    // Also with everything beyond ASCII written as numbers.
    let plain: String = whole.chars().flat_map(|c| if c.is_ascii() { vec![c.to_string()] } else { c.encode_utf16(&mut [0; 2]).iter().map(|u| format!("\\u{u:04x}")).collect() }).collect();
    for json in [&whole, &plain] {
        for size in [1, 2, 3, 7, 1000] {
            let mut lines = Lines::default();
            let chars: Vec<char> = json.chars().collect();
            let got: String = chars.chunks(size).map(|c| lines.feed(&c.iter().collect::<String>())).collect();
            assert_eq!(got, text, "in pieces of {size}");
            assert!(lines.over);
        }
    }
}

/// It ends with the one who started it, and leaves nothing behind.
struct Alive(Child, PathBuf);
impl Drop for Alive {
    fn drop(&mut self) {
        let _ = self.0.kill().and_then(|()| self.0.wait());
        let _ = fs::remove_dir_all(&self.1);
    }
}
/// The program, and the way it calls us.
struct Program { _alive: Option<Alive>, to: Box<dyn Write + Send>, events: Receiver<Event>, back: Arc<Mutex<Option<std::net::TcpStream>>>,
    /// How many beginnings of a message stand before the first words that are news.
    overtook: u8 }
impl Program {
    fn start(exe: &Path, model: &str, system: &str) -> Result<Self> {
        let door = Door::open()?;
        let dir = private_folder()?;
        // In files: a command line can be read by others, and has its limits.
        let (config, rules) = (dir.join("tools.json"), dir.join("rules.txt"));
        let bridge = env::var_os("OPENFALL_BRIDGE").filter(|_| cfg!(test)).map(PathBuf::from).or_else(|| env::current_exe().ok()).ok_or(FAIL)?;
        let tools = json!({"mcpServers":{"openfall":{"command":bridge,"args":["mcp"],"env":{(crate::mcp::join::VAR):door.address()}}}});
        for (file, text) in [(&config, tools.to_string()), (&rules, format!("{system}{HOW}{AT_ONCE}"))] { fs::write(file, text).map_err(|e| e.to_string())?; }
        let mut cmd = Command::new(exe);
        cmd.args(["--print", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--no-session-persistence"]);
        // Nothing of the person's own setup for writing code: no tools, hooks, plugins or notes.
        cmd.args(["--tools", "", "--strict-mcp-config", "--setting-sources", "", "--disable-slash-commands", "--permission-mode", "dontAsk", "--allowedTools", "mcp__openfall__act"]);
        cmd.arg("--mcp-config").arg(&config).arg("--system-prompt-file").arg(&rules);
        cmd.args(["--model", model, "--effort", "low"]);
        let mut path: Vec<PathBuf> = [exe.parent().map(Path::to_path_buf), crate::providers::models::locate("node").and_then(|n| n.parent().map(Path::to_path_buf))].into_iter().flatten().collect();
        if let Some(p) = env::var_os("PATH") { path.extend(env::split_paths(&p)); }
        if let Ok(p) = env::join_paths(path) { cmd.env("PATH", p); }
        // It uses the person's own sign-in, and never sees a key that Openfall could have been given.
        for k in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "OPENAI_API_KEY", "OPENROUTER_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY", "CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"] { cmd.env_remove(k); }
        // A page can be long, and a question to the person can take a while.
        cmd.envs([("MAX_MCP_OUTPUT_TOKENS", "100000"), ("MCP_TOOL_TIMEOUT", "900000"), ("ENABLE_TOOL_SEARCH", "false"), ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"), ("DISABLE_AUTOUPDATER", "1")]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut process = cmd.current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| MISSING.to_string())?;
        let (to, from) = (process.stdin.take().ok_or(FAIL)?, process.stdout.take().ok_or(FAIL)?);
        Ok(Self { _alive: Some(Alive(process, dir)), ..Self::between(Box::new(to), from, door) })
    }
    /// What it says and the calls of our tool come in one row, in the order they happen.
    fn between(to: Box<dyn Write + Send>, from: impl Read + Send + 'static, door: Door) -> Self {
        let (tx, events) = mpsc::sync_channel(256);
        let (calls, back) = (tx.clone(), Arc::new(Mutex::new(None)));
        thread::spawn(move || {
            let mut from = BufReader::new(from);
            loop {
                let mut line = String::new();
                if !matches!(from.by_ref().take(33_554_432).read_line(&mut line), Ok(1..)) { break; }
                let Ok(v) = serde_json::from_str(&line) else { continue };
                if tx.send(Event::Said(v)).is_err() { return; }
            }
            let _ = tx.send(Event::Gone);
        });
        let writer = back.clone();
        thread::spawn(move || { if let Some(stream) = door.wait() { *writer.lock().unwrap() = stream.try_clone().ok(); serve(stream, &calls, &writer); } });
        Self { _alive: None, to, events, back, overtook: 0 }
    }
    fn write(&mut self, v: Value) -> Result<()> { writeln!(self.to, "{v}").map_err(|_| FAIL.to_string()) }
    /// Words of a call that has long been carried out.
    fn stale(&mut self, e: &Event) -> bool {
        let Event::Said(v) = e else { return false };
        if self.overtook > 0 && v["event"]["type"] == "message_start" { self.overtook -= 1; }
        self.overtook > 0 && matches!(v["type"].as_str(), Some("stream_event" | "assistant"))
    }
    fn result(&mut self, id: &Value, content: Vec<Value>) -> Result<()> { answer(&self.back, id, json!({"content": content})) }
}

fn answer(back: &Mutex<Option<std::net::TcpStream>>, id: &Value, result: Value) -> Result<()> {
    writeln!(back.lock().unwrap().as_mut().ok_or(FAIL)?, "{}", json!({"jsonrpc":"2.0","id":id,"result":result})).map_err(|_| FAIL.to_string())
}
/// The other end of our tool: calls go to the turn that waits for them, everything else is answered here.
fn serve(stream: std::net::TcpStream, calls: &mpsc::SyncSender<Event>, back: &Mutex<Option<std::net::TcpStream>>) {
    let mut from = BufReader::new(stream);
    loop {
        let mut line = String::new();
        if !matches!(from.by_ref().take(1_048_576).read_line(&mut line), Ok(1..)) { return; }
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        if msg["id"].is_null() { continue; }
        let result = match msg["method"].as_str() {
            Some("initialize") => json!({"protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-11-25"), "serverInfo":{"name":"openfall","version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}}),
            Some("tools/list") => json!({"tools":[{"name":"act","description":"Run commands on the person's computer, one per line, as the instructions describe them. Returns what came of them and what is on the screen now.",
                "inputSchema":{"type":"object","additionalProperties":false,"required":["commands"],"properties":{"commands":{"type":"string","description":"The commands, one per line."}}}}]}),
            Some("tools/call") => {
                let commands = msg["params"]["arguments"]["commands"].as_str().unwrap_or_default().to_owned();
                if calls.send(Event::Call { id: msg["id"].clone(), commands }).is_err() { return; }
                continue;
            }
            _ => json!({}),
        };
        if answer(back, &msg["id"], result).is_err() { return; }
    }
}

/// A new folder that only this account can look into. What one that was killed left behind goes.
fn private_folder() -> Result<PathBuf> {
    let place = env::temp_dir();
    for old in fs::read_dir(&place).into_iter().flatten().flatten() {
        let ours = old.file_name().to_str().and_then(|n| n.strip_prefix("openfall-")).is_some_and(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit()));
        if ours && old.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t > Duration::from_secs(86_400))) {
            for file in ["tools.json", "rules.txt"] { let _ = fs::remove_file(old.path().join(file)); }
            // Only when nothing else is in there.
            let _ = fs::remove_dir(old.path());
        }
    }
    let dir = place.join(format!("openfall-{}", crate::mcp::join::secret()));
    #[cfg_attr(windows, allow(unused_mut))]
    let mut make = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub struct Claude {
    careful: bool,
    ponder: bool,
    exe: PathBuf,
    system: String,
    model: String,
    program: Program,
    /// The call whose result is the next thing it is told.
    call: Option<Value>,
    /// Its call was read while it was written, and stopped being listened to: it still has to come.
    owed: bool,
    image: Option<String>,
    /// Pictures it was shown since it began, and the length of what it was told.
    shown: usize,
    told: usize,
    /// The first thing it was told: the task.
    first: String,
    /// The one that takes over when this one has heard too much. It is started before that.
    spare: Option<Program>,
    /// Seconds until its answers begin, lately.
    usual: f64,
    least: f64,
}
/// What became of one turn.
enum Heard { All(String), Nothing { begun: bool } }

impl Claude {
    pub fn start(model: &str, system: &str) -> Result<Self> {
        Self::run(&crate::providers::models::locate("claude").ok_or(MISSING)?, if model.is_empty() { USUAL } else { model }, system)
    }
    fn run(exe: &Path, model: &str, system: &str) -> Result<Self> {
        Ok(Self { careful: false, ponder: false, exe: exe.into(), system: system.into(), model: model.into(), program: Program::start(exe, model, system)?, call: None, owed: false, image: None, shown: 0, told: 0, first: String::new(), spare: None, usual: 2., least: 6. })
    }
    /// The next thing that comes in, or None when nothing has until then.
    fn next(&mut self, gate: &dyn Gate, end: Instant) -> Result<Option<Event>> {
        while Instant::now() < end {
            gate.check()?;
            match self.program.events.recv_timeout(Duration::from_millis(15)) {
                Ok(Event::Gone) | Err(RecvTimeoutError::Disconnected) => return Err(FAIL.into()),
                Ok(e) if self.program.stale(&e) => {}
                Ok(e) => {
                    if !super::BRIEF.get() && !crate::agent::is_private() && env::var_os("OPENFALL_DEBUG_CLAUDE").is_some() {
                        let told = match &e { Event::Said(v) => v.to_string(), Event::Call { commands, .. } => format!("CALL {commands}"), Event::Gone => String::new() };
                        eprintln!("CLAUDE< {}", crate::providers::redact::scrub(told).chars().take(300).collect::<String>());
                    }
                    return Ok(Some(e));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        Ok(None)
    }
    /// Nothing more of this turn is wanted. Whatever it still sends is not taken for the next one.
    fn interrupt(&mut self, gate: &dyn Gate) -> Result<()> {
        (self.call, self.owed) = (None, false);
        self.program.write(json!({"type":"control_request","request_id":crate::mcp::join::secret(),"request":{"subtype":"interrupt"}}))?;
        let end = Instant::now() + Duration::from_secs(3);
        while let Some(e) = self.next(gate, end)? {
            match e {
                Event::Said(v) if v["type"] == "result" => return Ok(()),
                // It was on its way already.
                Event::Call { id, .. } => { let _ = self.program.result(&id, vec![json!({"type":"text","text":"(not run)"})]); }
                _ => {}
            }
        }
        // It does not even hear that: a new one takes over.
        self.next_one()
    }
    fn next_one(&mut self) -> Result<()> {
        self.program = match self.spare.take() { Some(ready) => ready, None => Program::start(&self.exe, &self.model, &self.system)? };
        (self.call, self.owed, self.shown, self.told) = (None, false, 0, 0);
        Ok(())
    }
    // Only the winner reaches the stream parser. Dropping a program stops its child.
    fn first_event(&mut self, user: &str, image: Option<&str>, gate: &dyn Gate, sent: Instant, wait: Duration) -> Result<Option<Event>> {
        let early = Duration::from_secs_f64((self.usual * 2.).min(5.).max((self.least / 4.).min(1.5)));
        let mut end = sent + wait;
        let mut other = None::<Program>;
        let first = |e: &Event| match e {
            Event::Said(v) => matches!(v["type"].as_str(), Some("result" | "assistant" | "stream_event" | "error")) || v["type"] == "rate_limit_event" && v["rate_limit_info"]["status"] == "rejected",
            _ => true,
        };
        while Instant::now() < end {
            if self.spare.is_some() && Instant::now() >= sent + early {
                // A limit or reply may already have arrived during startup.
                if let Ok(e) = self.program.events.try_recv() {
                    if self.program.stale(&e) { continue; }
                    if matches!(e, Event::Gone) { return Err(FAIL.into()); }
                    if first(&e) { return Ok(Some(e)); }
                    continue;
                }
                let mut ready = self.spare.take().unwrap();
                let text = if user == self.first || user.starts_with(&self.first) { user.to_owned() } else { format!("{}{TAKES_OVER}{user}", self.first) };
                let picture = image.map(|data| json!({"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":data}}));
                let content: Vec<Value> = picture.into_iter().chain([json!({"type":"text","text":text})]).collect();
                if ready.write(json!({"type":"user","message":{"role":"user","content":content}})).is_ok() {
                    super::extra();
                    other = Some(ready);
                    end = Instant::now() + wait;
                }
            }
            if let Some(ready) = &other {
                if let Ok(e) = ready.events.try_recv() {
                    if first(&e) && !matches!(e, Event::Gone) {
                        self.program = other.take().unwrap();
                        (self.shown, self.told) = (usize::from(image.is_some()), self.first.len() + user.len());
                        return Ok(Some(e));
                    }
                }
            }
            let until = if other.is_some() { end.min(Instant::now() + Duration::from_millis(10)) } else if self.spare.is_some() { end.min(sent + early) } else { end };
            if let Some(e) = self.next(gate, until)? { if first(&e) { return Ok(Some(e)); } }
        }
        Ok(None)
    }
    /// Tell it something, and read what comes back for as long as there are signs of life.
    fn once(&mut self, user: &str, image: Option<&str>, wait: Duration, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<Heard> {
        // The call that was not listened to until its end comes first: what it is told now is its result.
        let soon = Instant::now() + Duration::from_millis(2500);
        while self.owed {
            match self.next(gate, soon)? {
                Some(Event::Call { id, .. }) => (self.call, self.owed) = (Some(id), false),
                Some(Event::Said(v)) if v["type"] == "result" => self.owed = false,
                Some(_) => {}
                None => self.interrupt(gate)?,
            }
        }
        let all = if self.told == 0 && !self.first.is_empty() { format!("{}{TAKES_OVER}{user}", self.first) } else { user.to_owned() };
        if self.first.is_empty() { self.first = user.to_owned(); }
        let user = all.as_str();
        self.shown += usize::from(image.is_some());
        self.told += user.len();
        match self.call.take() {
            Some(id) => {
                let picture = image.map(|data| json!({"type":"image","data":data,"mimeType":"image/jpeg"}));
                self.program.result(&id, picture.into_iter().chain([json!({"type":"text","text":user})]).collect())?;
            }
            None => {
                let picture = image.map(|data| json!({"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":data}}));
                let content: Vec<Value> = picture.into_iter().chain([json!({"type":"text","text":user})]).collect();
                self.program.write(json!({"type":"user","message":{"role":"user","content":content}}))?;
            }
        }
        let sent = Instant::now();
        if self.spare.is_none() && !super::BRIEF.get() && self.exe.is_file() {
            self.spare = Program::start(&self.exe, &self.model, &self.system).ok();
        }
        let mut first_event = if self.spare.is_some() && !super::BRIEF.get() { Some(self.first_event(user, image, gate, sent, wait)?) } else { None };
        let (mut heard, mut thinks, mut begun) = (sent, false, false);
        // While a step of ours runs nobody listens: that time is no silence of its own.
        let busy = std::cell::Cell::new(None::<Instant>);
        let on_text = &mut |t: &str| { let more = on_text(t); busy.set(Some(Instant::now())); more };
        let (mut lines, mut said, mut words) = (Lines::default(), String::new(), String::new());
        loop {
            if let Some(until) = busy.take() { heard = heard.max(until); }
            let Some(event) = (match first_event.take() { Some(e) => e, None => self.next(gate, heard + if thinks { THINKS } else { wait })? }) else {
                self.interrupt(gate)?;
                return Ok(Heard::Nothing { begun: !said.is_empty() });
            };
            heard = Instant::now();
            match event {
                Event::Call { id, commands } => {
                    // It came before its own words, over the other connection: those are not the next answer.
                    if !begun { self.program.overtook = 2; }
                    let Some(rest) = commands.strip_prefix(said.as_str()) else { return Err("Stopped: the call contradicts the steps it began with.".into()) };
                    self.call = Some(id);
                    if rest.is_empty() || on_text(rest) { on_text("\n"); }
                    return Ok(Heard::All(commands));
                }
                Event::Said(v) if v["type"] == "stream_event" => {
                    let e = &v["event"];
                    match (e["type"].as_str(), e["content_block"]["type"].as_str().or(e["delta"]["type"].as_str())) {
                        // It begins anew: what the connection broke off is said again.
                        (Some("message_start"), _) => { if !said.is_empty() { if !on_text("") { return Ok(Heard::All(said)); } said.clear(); } (lines, thinks, begun) = (Lines::default(), false, true); }
                        // The rest of the message before this one.
                        _ if !begun => {}
                        (Some("content_block_start"), Some(kind)) => {
                            thinks = kind == "thinking";
                            if kind == "tool_use" { self.usual = self.usual * 0.6 + sent.elapsed().as_secs_f64() * 0.4; }
                        }
                        (_, Some("text_delta")) => words.push_str(e["delta"]["text"].as_str().unwrap_or_default()),
                        (_, Some("input_json_delta")) => {
                            let more = lines.feed(e["delta"]["partial_json"].as_str().unwrap_or_default());
                            said.push_str(&more);
                            if !more.is_empty() && !on_text(&more) {
                                self.owed = true;
                                return Ok(Heard::All(said));
                            }
                        }
                        _ => {}
                    }
                }
                // It answered in words of its own, without a call. Or that is what stands in the way of
                // an answer, such as the limit of the plan.
                Event::Said(v) if v["type"] == "result" => {
                    let text = v["result"].as_str().filter(|t| !t.trim().is_empty()).unwrap_or(&words).trim().to_owned();
                    if v["is_error"] == true || text.is_empty() {
                        failure::record(failure::limited(&text));
                        let why = if text.is_empty() { FAIL.to_string() } else if text.contains("/login") { SIGN_IN.to_string() } else { format!("Claude Code: {}", text.chars().take(300).collect::<String>()) };
                        return Err(crate::providers::redact::scrub(why));
                    }
                    if on_text(&text) { on_text("\n"); }
                    return Ok(Heard::All(text));
                }
                _ => {}
            }
        }
    }
}
impl Model for Claude {
    fn careful(&mut self, on: bool) { self.careful = on; }
    fn ponder(&mut self, on: bool) { self.ponder = on; }
    fn label(&self) -> String { format!("Claude Code {}", self.model) }
    fn sees(&self) -> bool { true }
    fn see(&mut self, shot: &Shot) -> bool { self.image = Some(base64(&shot.jpeg)); true }
    fn thinks(&self) -> bool { true }
    /// A new program knows the instructions and nothing else. It takes a second or two to start, so
    /// one that was told next to nothing goes on.
    fn fresh(&mut self) -> Result<bool> {
        if self.shown == 0 && self.told < 12_000 { return Ok(false); }
        self.next_one()?;
        self.first.clear();
        Ok(true)
    }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        failure::record(None);
        let image = self.image.take();
        let hint = if self.ponder { "Check why the last attempt failed and work out another way before acting." }
            else if self.careful { "Think briefly through all parts before acting." } else { "" };
        let asked = if hint.is_empty() { None } else { Some(format!("{user}\n({hint})")) };
        let mut text = (asked.as_deref().unwrap_or(user), image.as_deref());
        let before = super::EXTRA.get();
        for asked in 0..2 {
            if asked > 0 { super::extra(); }
            let wait = Duration::from_secs_f64((self.usual * 3.).clamp(self.least, 12.) * if asked == 0 { 1. } else { 1.5 });
            // It has to start first.
            let wait = if self.shown == 0 && self.call.is_none() && !self.owed { wait.max(Duration::from_secs(20).min(wait * 4)) } else { wait };
            match self.once(text.0, text.1, wait, gate, on_text)? {
                Heard::All(said) => {
                    if self.spare.is_none() && (self.shown >= 10 || self.told > 50_000) && self.exe.is_file() { self.spare = Program::start(&self.exe, &self.model, &self.system).ok(); }
                    return Ok(said);
                }
                Heard::Nothing { begun } => {
                    crate::agent::trace(Instant::now(), if begun { "Claude Code fell silent in the middle of a reply" } else { "Claude Code gave no answer" });
                    // What it had begun to say may have been done already: the caller goes on from there.
                    if begun || super::BRIEF.get() || super::EXTRA.get() != before { break; }
                    // The one that took over knows nothing of it.
                    if self.told > 0 { text = (AGAIN, None); }
                }
            }
        }
        self.image = image;
        failure::record(Some(failure::Failure { network: true, retry_after: Some(0), ..Default::default() }));
        Err(SILENT_NOW.into())
    }
}

/// A stand-in for the program: it calls our tool over the same connection, or does something else.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{net::TcpStream, os::unix::net::UnixStream};
    struct Go;
    impl Gate for Go {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }
    /// Whatever it is told, it does the next of these: `call …` calls the tool with that, `late …` takes its time
    /// until the call itself, `half …` never gets there, `words …` answers without one, `error …` too, `mute`
    /// says nothing, `deaf` does not even hear that it should stop, and `gone` leaves. With it comes all that it was told.
    fn claude(turns: &'static [&'static str]) -> (Claude, Arc<Mutex<Vec<Value>>>) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let door = Door::open().unwrap();
        let address = door.address();
        let told = Arc::new(Mutex::new(vec![]));
        let program = Program::between(Box::new(ours.try_clone().unwrap()), ours, door);
        let log = told.clone();
        thread::spawn(move || {
            let (port, word) = address.split_once(' ').unwrap();
            let mut tool = TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
            writeln!(tool, "{word}\n{}", json!({"id":0,"method":"tools/list"})).unwrap();
            let (mut results, mut input) = (BufReader::new(tool.try_clone().unwrap()), BufReader::new(theirs.try_clone().unwrap()));
            let read = |from: &mut dyn BufRead| { let mut line = String::new(); from.read_line(&mut line).ok().filter(|n| *n > 0).and_then(|_| serde_json::from_str::<Value>(&line).ok()) };
            assert_eq!(read(&mut results).unwrap()["result"]["tools"][0]["name"], "act");
            let say = |v: Value| writeln!(&theirs, "{v}").unwrap();
            let mut called = false;
            for (n, turn) in turns.iter().enumerate() {
                loop {
                    let Some(line) = (if called { read(&mut results) } else { read(&mut input) }) else { return };
                    if line["request"]["subtype"] == "interrupt" { say(json!({"type":"result","is_error":true,"result":""})); continue; }
                    log.lock().unwrap().push(line);
                    break;
                }
                let (kind, what) = turn.split_once(' ').unwrap_or((turn, ""));
                called = matches!(kind, "call" | "late");
                match kind {
                    "call" | "late" | "half" => {
                        say(json!({"type":"stream_event","event":{"type":"message_start"}}));
                        say(json!({"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use"}}}));
                        for piece in json!({"commands": what}).to_string().as_bytes().chunks(5) {
                            say(json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":std::str::from_utf8(piece).unwrap()}}}));
                        }
                        if kind == "late" { thread::sleep(Duration::from_millis(150)); }
                        if kind != "half" { writeln!(tool, "{}", json!({"id":n + 1,"method":"tools/call","params":{"name":"act","arguments":{"commands":what}}})).unwrap(); }
                    }
                    "words" | "error" => say(json!({"type":"result","is_error":kind == "error","result":what})),
                    "gone" => return,
                    "deaf" => { thread::sleep(Duration::from_secs(9)); return }
                    _ => {}
                }
            }
            thread::sleep(Duration::from_secs(5));
        });
        (Claude { careful: false, ponder: false, exe: "/nowhere/claude".into(), system: String::new(), model: "x".into(), program, call: None, owed: false, image: None, shown: 1, told: 0, first: String::new(), spare: None, usual: 0.05, least: 0.8 }, told)
    }
    fn said(c: &mut Claude, what: &str, stop: bool) -> (Result<String>, String) {
        let mut all = String::new();
        let r = c.turn(what, &Go, &mut |t| { all.push_str(t); !stop });
        (r, all.trim().to_string())
    }
    #[test]
    fn what_it_is_told_is_the_result_of_its_last_call() {
        let (mut c, told) = claude(&["call click 1", "late click 2\nclick 3", "call done \"x\"", "words All good"]);
        c.see(&Shot { jpeg: vec![1, 2, 3], ..Default::default() });
        assert_eq!(said(&mut c, "first", false), (Ok("click 1".into()), "click 1".into()));
        c.see(&Shot { jpeg: vec![1, 2, 3], ..Default::default() });
        // Stopped at its first words: the call that belongs to them still comes, and is not taken for the next one.
        let (r, all) = said(&mut c, "second", true);
        assert!("click 2".starts_with(r.unwrap().as_str()) && !all.is_empty());
        assert_eq!(said(&mut c, "third", false).0.unwrap(), "done \"x\"");
        assert_eq!(said(&mut c, "fourth", false), (Ok("All good".into()), "All good".into()));
        let told = told.lock().unwrap();
        assert!(told[0]["message"]["content"][0]["source"]["data"] == "AQID" && told[0]["message"]["content"][1]["text"] == "first", "{told:?}");
        assert!(told[1]["id"] == 1 && told[1]["result"]["content"][0]["mimeType"] == "image/jpeg" && told[1]["result"]["content"][1]["text"] == "second", "{told:?}");
        assert!(told[2]["id"] == 2 && told[2]["result"]["content"][0]["text"] == "third" && told[3]["id"] == 3, "{told:?}");
    }
    #[test]
    fn another_one_takes_over_and_knows_the_task() {
        let text = |told: &Mutex<Vec<Value>>| told.lock().unwrap().last().unwrap()["message"]["content"][0]["text"].as_str().unwrap().to_string();
        let ((mut c, _), (next, told), (third, last)) = (claude(&["call click 1", "deaf"]), claude(&["call click 2"]), claude(&["call click 3"]));
        assert_eq!(said(&mut c, "the task", false).0.unwrap(), "click 1");
        // Little was said: that is no reason to begin again.
        c.shown = 0;
        assert!(!c.fresh().unwrap());
        c.spare = Some(next.program);
        assert_eq!(said(&mut c, "what came of it", false).0.unwrap(), "click 2");
        assert!(text(&told).starts_with("the task\n") && text(&told).ends_with("\nwhat came of it"), "{told:?}");
        // Much was said: the one that is ready begins with nothing.
        (c.told, c.spare) = (20_000, Some(third.program));
        assert!(c.fresh().unwrap() && c.spare.is_none());
        assert_eq!(said(&mut c, "a new task", false).0.unwrap(), "click 3");
        assert_eq!(text(&last), "a new task");
    }
    #[test]
    fn words_that_come_after_their_call_are_not_the_next_answer() {
        let (tx, events) = mpsc::channel();
        let program = Program { _alive: None, to: Box::new(Vec::<u8>::new()), events, back: Arc::new(Mutex::new(None)), overtook: 0 };
        let mut c = Claude { careful: false, ponder: false, exe: PathBuf::new(), system: String::new(), model: "x".into(), program,
            call: None, owed: false, image: None, shown: 1, told: 0, first: String::new(), spare: None, usual: 0.5, least: 2. };
        let words = |what: &str| for e in [json!({"type":"message_start"}), json!({"type":"content_block_start","content_block":{"type":"tool_use"}}),
            json!({"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":json!({"commands": what}).to_string()}})] {
            tx.send(Event::Said(json!({"type":"stream_event","event":e}))).unwrap();
        };
        tx.send(Event::Call { id: json!(1), commands: "click 1".into() }).unwrap();
        assert_eq!(said(&mut c, "first", false).0.unwrap(), "click 1");
        words("click 1");
        words("click 2");
        tx.send(Event::Call { id: json!(2), commands: "click 2".into() }).unwrap();
        c.call = None;
        let (r, all) = said(&mut c, "second", false);
        assert_eq!((r.unwrap(), all.trim()), ("click 2".into(), "click 2"));
    }
    #[test]
    fn standby_wins_once() {
        let program = || {
            let (tx, events) = mpsc::channel();
            (Program { _alive: None, to: Box::new(Vec::<u8>::new()), events, back: Arc::new(Mutex::new(None)), overtook: 0 }, tx)
        };
        let (primary, _quiet) = program();
        let (ready, reply) = program();
        let mut c = Claude { careful: false, ponder: false, exe: PathBuf::new(), system: String::new(), model: "x".into(), program: primary,
            call: None, owed: false, image: None, shown: 1, told: 0, first: String::new(), spare: Some(ready), usual: 0.02, least: 0.4 };
        reply.send(Event::Call { id: json!(1), commands: "click 2".into() }).unwrap();
        let (r, all) = said(&mut c, "task", false);
        assert_eq!((r.unwrap(), all.trim()), ("click 2".into(), "click 2"));
        assert_eq!(super::super::EXTRA.get(), 1);
    }
    #[test]
    fn silence_is_noticed_and_what_is_wrong_is_told() {
        let (mut c, told) = claude(&["mute", "call click 1", "half click 9", "call click 2", "mute", "mute", "call click 3", "error You've hit your limit", "error Not logged in · Please run /login", "gone"]);
        let begun = Instant::now();
        assert_eq!(said(&mut c, "first", false).0.unwrap(), "click 1");
        assert!(begun.elapsed() < Duration::from_secs(3) && told.lock().unwrap()[1]["message"]["content"][0]["text"].as_str().unwrap().contains("did not arrive"));
        // What it had begun to say was done already: that is not asked for again.
        let (r, all) = said(&mut c, "second", false);
        assert!(r.unwrap_err().contains("stopped answering") && all == "click 9" && failure::take().is_some_and(|f| f.transient() && f.wait() == 0));
        assert_eq!(said(&mut c, "third", false).0.unwrap(), "click 2");
        c.see(&Shot { jpeg: vec![1, 2, 3], ..Default::default() });
        assert!(said(&mut c, "fourth", false).0.is_err() && c.image.is_some(), "the picture is still there for whoever asks again");
        assert_eq!(said(&mut c, "fourth", false).0.unwrap(), "click 3");
        assert!(said(&mut c, "fifth", false).0.unwrap_err().contains("hit your limit"));
        assert!(said(&mut c, "sixth", false).0.unwrap_err().contains("not signed in"));
        assert!(said(&mut c, "seventh", false).0.unwrap_err().contains("installed and signed in"));
    }
}
