//! Openfall's own browser window, driven over the DevTools protocol.
//!
//! Chromium browsers (Chrome, Chrome for Testing, Edge, Brave, Chromium) are started with
//! Openfall's own profile under the config folder, so logins and saved addresses made
//! there persist between runs, and the person's everyday profile is never touched (current
//! Chrome refuses remote debugging on the default profile anyway). The window outlives
//! Openfall; the next run reconnects through the profile's DevToolsActivePort file.
//!
//! The page is read by `page.js` in an isolated world and acted on with the protocol's
//! own input events: trusted clicks and typing that need no real pointer, cannot be
//! blocked by another window on top, and work while the window is in the background.
use crate::engine::session::{FocusedText, Node, Op, Result, TextFormat};
use serde_json::{json, Value};
use std::{
    fs,
    io::ErrorKind,
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tungstenite::{client, Message, WebSocket};

const PAGE_JS: &str = include_str!("page.js");
const LOST: &str = "Openfall's browser window was closed. Open the site again.";

/// Chromium-family browsers the web lane can drive.
pub fn chromium(name: &str) -> bool {
    let n = name.to_lowercase();
    ["chrome", "chromium", "edge", "brave"].iter().any(|k| n.contains(k)) && !n.contains("extension")
}

/// The executable of an installed Chromium browser with this app name.
pub fn executable(name: &str) -> Option<PathBuf> {
    if !chromium(name) {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let dirs = [Some(PathBuf::from("/Applications")), home.map(|h| h.join("Applications"))];
        dirs.into_iter().flatten()
            .map(|d| d.join(format!("{name}.app/Contents/MacOS/{name}")))
            .find(|p| p.is_file())
    }
    #[cfg(not(target_os = "macos"))]
    {
        super::session::installed()
    }
}

/// The browser to use when the request names none: the system's default browser when it
/// is a Chromium one. Any other default (Safari, Firefox) is left to the system, so the
/// site opens where the person expects it.
pub fn default_browser() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        let plist = home.join("Library/Preferences/com.apple.LaunchServices/com.apple.launchservices.secure.plist");
        let out = Command::new("/usr/bin/plutil").args(["-convert", "json", "-o", "-"]).arg(&plist)
            .stderr(Stdio::null()).output().ok()?;
        let v: Value = serde_json::from_slice(&out.stdout).ok()?;
        let id = v["LSHandlers"].as_array()?.iter()
            .find(|h| h["LSHandlerURLScheme"] == "https")?["LSHandlerRoleAll"].as_str()?.to_lowercase();
        let name = match id.as_str() {
            "com.google.chrome" => "Google Chrome",
            "com.google.chrome.for.testing" => "Google Chrome for Testing",
            "com.microsoft.edgemac" => "Microsoft Edge",
            "com.brave.browser" => "Brave Browser",
            "org.chromium.chromium" => "Chromium",
            _ => return None,
        };
        executable(name).map(|_| name.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        ["Google Chrome", "Microsoft Edge", "Chromium"].iter().find(|n| executable(n).is_some()).map(|n| n.to_string())
    }
}

/// Any installed Chromium browser (tests).
#[cfg(test)]
fn any_chromium() -> Option<String> {
    ["Google Chrome", "Google Chrome for Testing", "Microsoft Edge", "Brave Browser", "Chromium"]
        .iter().find(|n| executable(n).is_some()).map(|n| n.to_string())
}

fn profile(name: &str) -> Result<PathBuf> {
    let slug: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    // OPENFALL_WEB_DIR puts the profiles elsewhere (tests, or a separate set of logins).
    let root = match std::env::var_os("OPENFALL_WEB_DIR") {
        Some(d) => PathBuf::from(d),
        None => crate::providers::config_dir().ok_or("No config folder")?.join("web"),
    };
    let dir = root.join(slug);
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&dir).map_err(|_| "Cannot create the browser profile")?;
    Ok(dir)
}

fn endpoint(dir: &Path) -> Option<(u16, String)> {
    let file = fs::read_to_string(dir.join("DevToolsActivePort")).ok()?;
    let mut lines = file.lines();
    let port: u16 = lines.next()?.trim().parse().ok()?;
    let path = lines.next()?.trim().to_string();
    let id = path.strip_prefix("/devtools/browser/")?;
    (port != 0 && !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')).then_some((port, path))
}

fn socket(port: u16, path: &str) -> Option<WebSocket<TcpStream>> {
    let stream = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(400)).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let (ws, _) = client(format!("ws://127.0.0.1:{port}{path}"), stream).ok()?;
    ws.get_ref().set_read_timeout(Some(Duration::from_millis(30))).ok()?;
    Some(ws)
}

pub struct Web {
    ws: WebSocket<TcpStream>,
    seq: u64,
    session: String,
    target: String,
    frame: String,
    world: Option<u64>,
    loading: bool,
    navigated: bool,
    new_tab: Option<String>,
    closed: bool,
    dialog: Option<String>,
    /// Page ids of the last read, in order: index → id.
    ids: Vec<u64>,
    title: String,
    /// App name, as the system lists it ("Google Chrome for Testing").
    pub name: String,
    pub pid: Option<i32>,
    /// See `Desktop::soft_breaks`.
    pub soft: bool,
}

fn checks_site(method: &str) -> bool {
    method.starts_with("Runtime.") || method.starts_with("Input.") || matches!(method, "Page.navigate" | "Page.createIsolatedWorld")
}

#[test]
fn keep_out_before_isolated_world() {
    assert!(checks_site("Page.createIsolatedWorld"));
}

impl Web {
    /// Reconnect to Openfall's window of this browser, or start it (on `url`).
    pub fn open(name: &str, url: &str) -> Result<Self> {
        crate::keep_out::rules().app(name)?;
        crate::keep_out::rules().url(url)?;
        let exe = executable(name).ok_or_else(|| format!("{name} is not installed"))?;
        let dir = profile(name)?;
        if let Some(mut w) = endpoint(&dir).and_then(|(p, path)| socket(p, &path)).and_then(|ws| Self::start(ws, name).ok()) {
            w.navigate(url)?;
            return Ok(w);
        }
        let _ = fs::remove_file(dir.join("DevToolsActivePort"));
        let mut arg = std::ffi::OsString::from("--user-data-dir=");
        arg.push(&dir);
        let mut cmd = Command::new(&exe);
        cmd.arg(arg)
            .args(["--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check"])
            .args(std::env::var_os("OPENFALL_WEB_HEADLESS").map(|_| "--headless=new"))
            .arg(url)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // Its own process group: the window stays when Openfall exits or is stopped.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let child = cmd.spawn().map_err(|_| format!("{name} did not start"))?;
        let pid = child.id() as i32;
        drop(child);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            thread::sleep(Duration::from_millis(50));
            if let Some(ws) = endpoint(&dir).and_then(|(p, path)| socket(p, &path)) {
                let mut w = Self::start(ws, name)?;
                w.pid = w.pid.or(Some(pid));
                w.wait_load(Duration::from_secs(10));
                return Ok(w);
            }
        }
        Err(format!("{name} started but did not answer"))
    }

    fn start(ws: WebSocket<TcpStream>, name: &str) -> Result<Self> {
        let mut w = Self {
            ws, seq: 0, session: String::new(), target: String::new(), frame: String::new(), world: None,
            loading: false, navigated: false, new_tab: None, closed: false, dialog: None, ids: vec![],
            title: String::new(), name: name.to_string(), pid: None, soft: false,
        };
        w.call_browser("Target.setDiscoverTargets", json!({"discover":true}))?;
        let info = w.call_browser("SystemInfo.getProcessInfo", json!({})).ok();
        w.pid = info.and_then(|i| i["processInfo"].as_array()?.iter()
            .find(|p| p["type"] == "browser")?["id"].as_i64()).map(|p| p as i32);
        let targets = w.call_browser("Target.getTargets", json!({}))?;
        let page = targets["targetInfos"].as_array().into_iter().flatten()
            .filter(|t| t["type"] == "page" && !t["url"].as_str().unwrap_or("").starts_with("devtools:"))
            .map(|t| t["targetId"].as_str().unwrap_or_default().to_string())
            .next();
        let page = match page {
            Some(p) => p,
            None => w.call_browser("Target.createTarget", json!({"url":"about:blank"}))?["targetId"]
                .as_str().ok_or(LOST)?.to_string(),
        };
        w.attach(&page)?;
        Ok(w)
    }

    fn allowed(&mut self, target: &str) -> Result<()> {
        let list = crate::keep_out::rules();
        if list.sites() {
            let info = self.call_browser("Target.getTargetInfo", json!({"targetId":target}))?;
            list.url(info["targetInfo"]["url"].as_str().unwrap_or_default())?;
        }
        Ok(())
    }

    fn attach(&mut self, target: &str) -> Result<()> {
        self.allowed(target)?;
        let a = self.call_browser("Target.attachToTarget", json!({"targetId":target,"flatten":true}))?;
        self.session = a["sessionId"].as_str().ok_or(LOST)?.to_string();
        self.target = target.to_string();
        self.world = None;
        self.call("Page.enable", json!({}))?;
        self.frame = self.call("Page.getFrameTree", json!({}))?["frameTree"]["frame"]["id"]
            .as_str().unwrap_or_default().to_string();
        let _ = self.call_browser("Target.activateTarget", json!({"targetId":target}));
        Ok(())
    }

    pub fn alive(&mut self) -> bool {
        !self.closed && self.call_browser("Browser.getVersion", json!({})).is_ok()
    }

    /// Bring this window to the front.
    pub fn front(&mut self) {
        if crate::keep_out::rules().sites() && self.allowed(&self.target.clone()).is_err() { return; }
        let _ = self.call_browser("Target.activateTarget", json!({"targetId":self.target}));
        if let Some(pid) = self.pid {
            crate::platform::activate_pid(pid);
        }
    }

    pub fn navigate(&mut self, url: &str) -> Result<()> {
        crate::keep_out::rules().url(url)?;
        self.follow()?;
        self.loading = true;
        let r = self.call("Page.navigate", json!({"url":url}))?;
        // An error status still shows the site's own page (404, blocked): the agent reads it.
        if let Some(e) = r["errorText"].as_str().filter(|e| !e.is_empty() && *e != "net::ERR_HTTP_RESPONSE_CODE_FAILURE") {
            return Err(format!("The page did not open ({e})"));
        }
        self.world = None;
        self.front();
        self.wait_load(Duration::from_secs(10));
        Ok(())
    }

    fn wait_load(&mut self, cap: Duration) {
        let start = Instant::now();
        // The first paint of a page is enough: the snapshot reads what is there, and the
        // settle loop waits for the rest.
        while start.elapsed() < cap {
            let _ = self.pump();
            if !self.loading && start.elapsed() > Duration::from_millis(100) {
                break;
            }
            if self.eval(json!({"op":"quiet"})).ok().is_some_and(|q| q["ready"] != "loading" && start.elapsed() > Duration::from_millis(300)) {
                break;
            }
        }
        self.quiet(Duration::from_millis(1500));
    }

    /// Wait until the page has answered and stopped changing. A page that has not changed
    /// yet gets up to 450 ms to start (a click that fetches before it redraws); once it
    /// changes, it is done after 120 ms without a change and with nothing loading.
    fn quiet(&mut self, cap: Duration) {
        let start = Instant::now();
        let mut cap = cap;
        while start.elapsed() < cap {
            let _ = self.pump();
            if self.navigated {
                self.navigated = false;
                cap = cap.max(start.elapsed() + Duration::from_secs(4));
            }
            let Ok(q) = self.eval(json!({"op":"quiet"})) else {
                thread::sleep(Duration::from_millis(40));
                continue;
            };
            let idle = Duration::from_secs_f64(q["idle"].as_f64().unwrap_or(0.).max(0.) / 1000.);
            let changed = idle < start.elapsed();
            let calm = !self.loading && q["ready"] != "loading";
            if calm && changed && idle >= Duration::from_millis(120) {
                return;
            }
            if calm && !changed && start.elapsed() >= Duration::from_millis(450) {
                return;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }

    /// Switch to a tab the page just opened (target=_blank links, popups).
    fn follow(&mut self) -> Result<()> {
        let _ = self.pump();
        if let Some(t) = self.new_tab.take() {
            self.attach(&t)?;
            self.wait_load(Duration::from_secs(8));
        }
        if self.closed {
            return Err(LOST.into());
        }
        Ok(())
    }

    // ---- protocol plumbing ----

    fn send(&mut self, method: &str, params: Value, scoped: bool) -> Result<u64> {
        self.seq += 1;
        let mut msg = json!({"id":self.seq,"method":method,"params":params});
        if scoped {
            msg["sessionId"] = json!(self.session);
        }
        self.ws.send(Message::Text(msg.to_string().into())).map_err(|_| { self.closed = true; LOST })?;
        Ok(self.seq)
    }

    /// Read one message (30 ms at most) and note the events that matter.
    fn read_one(&mut self) -> Result<Option<Value>> {
        let msg = match self.ws.read() {
            Ok(Message::Text(t)) => serde_json::from_str::<Value>(&t).map_err(|_| LOST)?,
            Ok(_) => return Ok(None),
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => return Ok(None),
            Err(_) => {
                self.closed = true;
                return Err(LOST.into());
            }
        };
        let p = &msg["params"];
        let ours = msg["sessionId"] == self.session.as_str();
        match msg["method"].as_str() {
            Some("Page.frameStartedLoading") if ours && p["frameId"] == self.frame.as_str() => {
                self.loading = true;
                self.navigated = true;
            }
            Some("Page.frameStoppedLoading" | "Page.loadEventFired") if ours => {
                if p.get("frameId").is_none() || p["frameId"] == self.frame.as_str() {
                    self.loading = false;
                }
            }
            Some("Page.frameNavigated") if ours && p["frame"].get("parentId").is_none() => {
                self.frame = p["frame"]["id"].as_str().unwrap_or_default().to_string();
                self.world = None;
            }
            Some("Page.javascriptDialogOpening") if ours => {
                crate::keep_out::rules().url(p["url"].as_str().unwrap_or_default())?;
                // Alerts are acknowledged; a confirm or prompt is declined, never accepted.
                let kind = p["type"].as_str().unwrap_or("");
                self.dialog = Some(format!("{} ({})", p["message"].as_str().unwrap_or(""), if kind == "alert" { "closed" } else { "declined" }));
                let accept = kind == "alert" || kind == "beforeunload";
                self.send("Page.handleJavaScriptDialog", json!({"accept":accept}), true)?;
            }
            Some("Target.targetCreated") => {
                let t = &p["targetInfo"];
                if t["type"] == "page" && t["openerId"] == self.target.as_str() {
                    self.new_tab = t["targetId"].as_str().map(str::to_owned);
                }
            }
            Some("Target.targetDestroyed") if p["targetId"] == self.target.as_str() => self.closed = true,
            Some("Target.detachedFromTarget") if p["sessionId"] == self.session.as_str() => self.closed = true,
            _ => {}
        }
        Ok(Some(msg))
    }

    fn pump(&mut self) -> Result<()> {
        while self.read_one()?.is_some() {}
        Ok(())
    }

    fn wait_reply(&mut self, id: u64) -> Result<Value> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(12) {
            if let Some(m) = self.read_one()? {
                if m["id"] == id {
                    return m.get("result").cloned().ok_or_else(|| {
                        m["error"]["message"].as_str().unwrap_or("The browser refused that").to_string()
                    });
                }
            }
        }
        Err("The browser did not answer".into())
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        if crate::keep_out::rules().sites() && checks_site(method) {
            self.allowed(&self.target.clone())?;
        }
        let id = self.send(method, params, true)?;
        self.wait_reply(id)
    }
    fn call_browser(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.send(method, params, false)?;
        self.wait_reply(id)
    }

    /// Run `__openfall(args)` in Openfall's isolated world, installing it when needed.
    fn eval(&mut self, args: Value) -> Result<Value> {
        for _ in 0..2 {
            if self.world.is_none() {
                let w = self.call("Page.createIsolatedWorld", json!({"frameId":self.frame,"worldName":"openfall"}))?;
                let ctx = w["executionContextId"].as_u64().ok_or("No page context")?;
                let r = self.call("Runtime.evaluate", json!({"contextId":ctx,"expression":PAGE_JS}))?;
                if r.get("exceptionDetails").is_some() {
                    return Err("The page reader failed to start".into());
                }
                self.world = Some(ctx);
            }
            let r = self.call("Runtime.evaluate", json!({
                "contextId": self.world, "returnByValue": true,
                "expression": format!("__openfall({args})"),
            }));
            match r {
                Ok(r) if r.get("exceptionDetails").is_none() => return Ok(r["result"]["value"].clone()),
                Err(e) if e == crate::keep_out::BLOCKED => return Err(e),
                // The document changed under us: install again in the new one.
                _ => self.world = None,
            }
        }
        Err("The page changed while reading it".into())
    }

    // ---- input ----

    fn click_point(&mut self, x: f64, y: f64) -> Result<()> {
        self.call("Input.dispatchMouseEvent", json!({"type":"mouseMoved","x":x,"y":y}))?;
        self.call("Input.dispatchMouseEvent", json!({"type":"mousePressed","x":x,"y":y,"button":"left","buttons":1,"clickCount":1}))?;
        self.call("Input.dispatchMouseEvent", json!({"type":"mouseReleased","x":x,"y":y,"button":"left","buttons":0,"clickCount":1}))?;
        Ok(())
    }

    fn click_id(&mut self, id: u64) -> Result<()> {
        let p = self.eval(json!({"op":"point","id":id}))?;
        if p["gone"] == true {
            return Err("That element is gone. Look again.".into());
        }
        match (p["x"].as_f64(), p["y"].as_f64()) {
            (Some(x), Some(y)) => self.click_point(x, y),
            _ => Err(format!("Something covers it ({}). Close that first.", p["cover"].as_str().unwrap_or("an overlay"))),
        }
    }

    fn keys(&mut self, combo: &str) -> Result<()> {
        use crate::platform::keys::{parse, Key};
        let c = parse(combo)?;
        let mac = cfg!(target_os = "macos");
        let mut mods = 0;
        if c.mods.alt { mods |= 1 }
        if c.mods.ctrl || (c.mods.cmd && !mac) { mods |= 2 }
        if c.mods.cmd && mac { mods |= 4 }
        if c.mods.shift { mods |= 8 }
        let (key, code, vk, text): (String, String, i64, String) = match &c.key {
            Key::Named(n) => {
                let (k, code, vk, t) = match *n {
                    "enter" => ("Enter", "Enter", 13, "\r"), "tab" => ("Tab", "Tab", 9, ""),
                    "space" => (" ", "Space", 32, " "), "backspace" => ("Backspace", "Backspace", 8, ""),
                    "delete" => ("Delete", "Delete", 46, ""), "escape" => ("Escape", "Escape", 27, ""),
                    "up" => ("ArrowUp", "ArrowUp", 38, ""), "down" => ("ArrowDown", "ArrowDown", 40, ""),
                    "left" => ("ArrowLeft", "ArrowLeft", 37, ""), "right" => ("ArrowRight", "ArrowRight", 39, ""),
                    "home" => ("Home", "Home", 36, ""), "end" => ("End", "End", 35, ""),
                    "pageup" => ("PageUp", "PageUp", 33, ""), "pagedown" => ("PageDown", "PageDown", 34, ""),
                    f => {
                        let n: i64 = f.trim_start_matches('f').parse().unwrap_or(1);
                        let name = f.to_uppercase();
                        return self.key_event(&name, &name, 111 + n, "", mods, None);
                    }
                };
                (k.into(), code.into(), vk, t.into())
            }
            Key::Char(ch) => {
                let up = ch.to_ascii_uppercase();
                let code = if ch.is_ascii_alphabetic() { format!("Key{up}") } else if ch.is_ascii_digit() { format!("Digit{ch}") } else { String::new() };
                let k = if c.mods.shift { up.to_string() } else { ch.to_string() };
                (k.clone(), code, up as i64, k)
            }
        };
        // macOS text fields take editing shortcuts as commands, not as key codes.
        let command = if mac && c.mods.cmd {
            match (&c.key, c.mods.shift) {
                (Key::Char('a'), false) => Some("selectAll"), (Key::Char('c'), false) => Some("copy"),
                (Key::Char('v'), false) => Some("paste"), (Key::Char('x'), false) => Some("cut"),
                (Key::Char('z'), false) => Some("undo"), (Key::Char('z'), true) => Some("redo"),
                _ => None,
            }
        } else { None };
        let text = if mods & 6 != 0 { String::new() } else { text };
        self.key_event(&key, &code, vk, &text, mods, command)
    }

    fn key_event(&mut self, key: &str, code: &str, vk: i64, text: &str, mods: i64, command: Option<&str>) -> Result<()> {
        let mut down = json!({"type": if text.is_empty() { "rawKeyDown" } else { "keyDown" }, "key":key, "code":code,
            "windowsVirtualKeyCode":vk, "nativeVirtualKeyCode":vk, "modifiers":mods});
        if !text.is_empty() {
            down["text"] = json!(text);
            down["unmodifiedText"] = json!(text);
        }
        if let Some(c) = command {
            down["commands"] = json!([c]);
        }
        self.call("Input.dispatchKeyEvent", down)?;
        self.call("Input.dispatchKeyEvent", json!({"type":"keyUp","key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":mods}))?;
        Ok(())
    }

    fn range_state(&mut self, args: Value) -> Option<(FocusedText,TextFormat)> {
        let state = self.eval(args).ok()?;
        let id = state["id"].as_u64()?;
        let text = state["text"].as_str()?;
        let at = |key: &str| {
            let mut units = state[key].as_u64()? as usize;
            for (i,c) in text.char_indices() {
                if units == 0 { return Some(i); }
                units = units.checked_sub(c.len_utf16())?;
            }
            (units == 0).then_some(text.len())
        };
        let range = at("start")?..at("end")?;
        let field = ((self.world? << 32) | id) as usize;
        let style = state["style"].as_str()?;
        let format = if style.is_empty() { TextFormat::Unavailable } else { TextFormat::Style(style.into()) };
        Some((FocusedText { field, text: text.into(), range, plain_edit: false, secure: false }, format))
    }
    pub fn focused_range(&mut self) -> Option<(FocusedText,TextFormat)> {
        self.range_state(json!({"op":"range"}))
    }
    pub fn select_range(&mut self, before: &FocusedText, range: std::ops::Range<usize>) -> Result<()> {
        if self.focused_range().as_ref().map(|s| &s.0) != Some(before) { return Err("Page selection changed.".into()); }
        let offsets = [range.start,range.end].map(|i| before.text[..i].encode_utf16().count());
        let selected = self.range_state(json!({"op":"range","id":before.field as u32,"select":offsets}));
        if !selected.is_some_and(|(f,_)| f.field == before.field && f.text == before.text && f.range == range) {
            return Err("Page selection changed.".into());
        }
        Ok(())
    }
    pub fn insert_selection(&mut self, before: &FocusedText, with: &str) -> Result<bool> {
        if self.focused_range().as_ref().map(|s| &s.0) != Some(before) { return Err("Page selection changed.".into()); }
        self.call("Input.insertText", json!({"text":with}))?;
        Ok(true)
    }

    fn insert(&mut self, text: &str) -> Result<()> {
        // Line breaks as Enter so forms and chat boxes see them; the rest as one input.
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                let last = i == text.matches('\n').count() && part.is_empty();
                self.keys(if self.soft && !last { "shift+enter" } else { "enter" })?;
            }
            if !part.is_empty() {
                self.call("Input.insertText", json!({"text":part}))?;
            }
        }
        Ok(())
    }

    /// After clicking something to type into: wait (1.5 s at most) until a text field has
    /// the focus. Search boxes drawn as blocks often open a page or overlay with the field.
    fn wait_field(&mut self) -> Result<()> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1500) {
            let _ = self.pump();
            if self.eval(json!({"op":"edit"})).is_ok_and(|r| r["edit"] == true) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(30));
        }
        Err("Clicking it did not open a text field to type in".into())
    }

    fn id_at(&self, index: Option<usize>) -> Result<Option<u64>> {
        index.map(|i| self.ids.get(i).copied().ok_or("Look at the page again".into())).transpose()
    }

    // ---- the desktop interface ----

    pub fn app(&self) -> String {
        if self.title.is_empty() { self.name.clone() } else { format!("{} — {}", self.name, self.title) }
    }

    pub fn read(&mut self) -> Result<Vec<Node>> {
        self.follow()?;
        let snap = self.eval(json!({"op":"snap","limit":150}))?;
        self.title = snap["title"].as_str().unwrap_or_default().to_string();
        let mut nodes = vec![];
        self.ids.clear();
        for r in snap["rows"].as_array().into_iter().flatten() {
            let id = r["id"].as_u64().unwrap_or(0);
            let role = r["role"].as_str().unwrap_or("button");
            let mut n = Node::new(format!("w{id}"), role, r["name"].as_str().unwrap_or(""), r["value"].as_str().unwrap_or(""));
            n.edit = r["edit"] == true;
            n.click = role != "text";
            n.focused = r["focused"] == true;
            n.selected = r["selected"] == true;
            n.enabled = r["disabled"] != true;
            n.layer = (r["layer"] == "dialog").then_some("dialog");
            n.rect = r["rect"].as_array().and_then(|a| {
                let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
            });
            nodes.push(n);
            self.ids.push(id);
        }
        if let Some(d) = &self.dialog {
            nodes.push(Node::new("wdialog", "text", &format!("Page message: {d}"), ""));
            self.ids.push(0);
        }
        if snap["more"] == true {
            nodes.push(Node::new("wmore", "text", "More of the page is below (scroll down to see it)", ""));
            self.ids.push(0);
        }
        Ok(nodes)
    }

    pub fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        self.follow()?;
        let id = self.id_at(index)?.filter(|i| *i != 0);
        match op {
            Op::Click => self.click_id(id.ok_or("Click needs a target")?)?,
            Op::Focus => {
                let r = self.eval(json!({"op":"focus","id":id.ok_or("Focus needs a target")?}))?;
                if r["gone"] == true { return Err("That element is gone. Look again.".into()); }
            }
            Op::Fill(text) => {
                let id = id.ok_or("Fill needs a target")?;
                let picked = self.eval(json!({"op":"option","id":id,"text":text}))?;
                if picked["ok"] == true {
                    // A native drop-down: chosen directly.
                } else if let Some(opts) = picked["options"].as_array() {
                    let list: Vec<&str> = opts.iter().filter_map(Value::as_str).collect();
                    return Err(format!("No option {text:?}. Options: {}", list.join(", ")));
                } else {
                    // Click like a person (opens search overlays), select what is there, type.
                    self.click_id(id)?;
                    self.wait_field()?;
                    self.eval(json!({"op":"selectall"}))?;
                    if text.is_empty() {
                        self.keys("delete")?;
                    } else {
                        self.insert(text)?;
                    }
                }
            }
            Op::Type(text) => {
                if let Some(id) = id {
                    self.click_id(id)?;
                    self.wait_field()?;
                }
                self.insert(text)?;
            }
            Op::Key(combo) => self.keys(combo)?,
            Op::Scroll(pages) => {
                let o = self.eval(json!({"op":"origin"}))?;
                let (w, h) = (o["w"].as_f64().unwrap_or(800.), o["h"].as_f64().unwrap_or(600.));
                let (mut x, mut y) = (w / 2., h / 2.);
                if let Some(id) = id {
                    if let (Some(px), Some(py)) = {
                        let p = self.eval(json!({"op":"point","id":id}))?;
                        (p["x"].as_f64(), p["y"].as_f64())
                    } { x = px; y = py; }
                }
                self.call("Input.dispatchMouseEvent", json!({"type":"mouseWheel","x":x,"y":y,"deltaX":0,"deltaY":crate::engine::session::pages(*pages) * h * 0.8}))?;
            }
        }
        self.quiet(Duration::from_millis(1500));
        Ok(())
    }

    /// Click at a global screen point (from a node's rectangle or a screenshot).
    pub fn click_at(&mut self, x: f64, y: f64) -> Result<()> {
        let o = self.eval(json!({"op":"origin"}))?;
        let (vx, vy) = (x - o["x"].as_f64().unwrap_or(0.), y - o["y"].as_f64().unwrap_or(0.));
        if vx < 0. || vy < 0. || vx >= o["w"].as_f64().unwrap_or(0.) || vy >= o["h"].as_f64().unwrap_or(0.) {
            return Err("That point is outside the page".into());
        }
        self.click_point(vx, vy)?;
        self.quiet(Duration::from_millis(1500));
        Ok(())
    }

    pub fn find(&mut self, text: &str) -> Result<Vec<Node>> {
        self.follow()?;
        let hits = self.eval(json!({"op":"find","text":text}))?;
        Ok(hits.as_array().into_iter().flatten().map(|h| {
            let mut n = Node::new(format!("w{}", h["id"].as_u64().unwrap_or(0)), "text", h["name"].as_str().unwrap_or(""), "");
            n.rect = h["rect"].as_array().and_then(|a| {
                let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
            });
            n
        }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chromium_names() {
        for n in ["Google Chrome", "Google Chrome for Testing", "Microsoft Edge", "Brave Browser", "Chromium"] {
            assert!(chromium(n), "{n}");
        }
        for n in ["Safari", "Firefox", "TextEdit"] {
            assert!(!chromium(n), "{n}");
        }
    }
    /// Headless (never on screen) run of the reader and the actions on a page built like
    /// the sites that defeat accessibility-only agents. Needs a Chromium browser:
    /// cargo test -p openfall web_fixture -- --ignored --nocapture
    #[test]
    #[ignore]
    fn web_fixture() {
        let Some(name) = any_chromium() else { return };
        let exe = executable(&name).unwrap();
        let dir = std::env::temp_dir().join(format!("of-web-fixture-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let page = dir.join("page.html");
        fs::write(&page, r#"<!doctype html><meta charset=utf-8><title>Fixture</title>
<style>.card{cursor:pointer;border:1px solid #ccc;margin:8px;padding:8px;width:400px}
.add{background:#fff;border:1px solid green;padding:4px 12px;display:inline-block}</style>
<input id=q placeholder="Search for dishes">
<div id=fake style="cursor:pointer;border:1px solid #999;width:300px;height:30px">Search for restaurant and food</div>
<div aria-hidden=true>
 <div class=card><div>Bestseller</div><div>Rasam (350 ml)</div><div>₹99</div><div class=add id=a1>ADD</div></div>
 <div class=card><div>Pappu (350 ml)</div><div>₹159</div><div class=add id=a2>ADD</div></div>
</div>
<div id=cart role=status>Cart: empty</div>
<select id=s><option>Small</option><option>Large</option></select>
<button style="position:fixed;top:400px;left:0">Under overlay</button>
<div style="position:fixed;top:390px;left:0;width:300px;height:60px;background:#000"></div>
<script>
for (const [id, dish] of [['a1','Rasam'],['a2','Pappu']])
  document.getElementById(id).addEventListener('click', () => setTimeout(() => { document.getElementById('cart').textContent = 'Cart: ' + dish }, 150));
document.getElementById('fake').addEventListener('click', e => {
  const i = document.createElement('input'); i.id = 'real'; i.placeholder = 'Type a dish';
  e.target.replaceWith(i); i.focus();
});
</script>"#).unwrap();
        let mut arg = std::ffi::OsString::from("--user-data-dir=");
        arg.push(dir.join("profile"));
        let mut child = Command::new(&exe)
            .arg(arg).args(["--headless=new", "--remote-debugging-port=0", "--no-first-run", "about:blank"])
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let ws = (0..200).find_map(|_| {
            thread::sleep(Duration::from_millis(50));
            endpoint(&dir.join("profile")).and_then(|(p, path)| socket(p, &path))
        }).expect("browser answered");
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut w = Web::start(ws, "Fixture").unwrap();
            w.navigate(&format!("file://{}", page.display())).unwrap();
            let t = Instant::now();
            let nodes = w.read().unwrap();
            eprintln!("snapshot: {} rows in {:?}", nodes.len(), t.elapsed());
            for n in &nodes { eprintln!("  {} {:?} {:?}", n.role, n.name, n.value) }
            let pos = |nodes: &[Node], f: &dyn Fn(&Node) -> bool| nodes.iter().position(|n| f(n));
            let rasam = pos(&nodes, &|n| n.name.starts_with("ADD — ") && n.name.contains("Rasam") && n.name.contains("₹99")).expect("ADD for Rasam with its card");
            assert!(pos(&nodes, &|n| n.name.starts_with("ADD — ") && n.name.contains("Pappu")).is_some());
            assert!(pos(&nodes, &|n| n.name.contains("Under overlay")).is_none(), "covered button is hidden");
            let t = Instant::now();
            w.perform(Some(rasam), &Op::Click).unwrap();
            eprintln!("click + settle: {:?}", t.elapsed());
            let nodes = w.read().unwrap();
            assert!(nodes.iter().any(|n| n.name == "Cart: Rasam"), "the click added Rasam");
            let q = pos(&nodes, &|n| n.name == "Search for dishes").unwrap();
            w.perform(Some(q), &Op::Fill("dal".into())).unwrap();
            let listed = w.read().unwrap();
            let fake = pos(&listed, &|n| n.name == "Search for restaurant and food").expect("fake search box listed");
            assert!(listed[fake].edit && listed[fake].role == "textfield", "a drawn search box is a field");
            let t = Instant::now();
            w.perform(Some(fake), &Op::Fill("biryani".into())).unwrap();
            eprintln!("fake box fill: {:?}", t.elapsed());
            let nodes = w.read().unwrap();
            assert!(nodes.iter().any(|n| n.value == "dal"), "real field filled");
            assert!(nodes.iter().any(|n| n.name == "Type a dish" && n.value == "biryani" && n.focused), "fake box became a field and got the text");
            let s = pos(&nodes, &|n| n.role == "popup").unwrap();
            w.perform(Some(s), &Op::Fill("Large".into())).unwrap();
            assert!(w.read().unwrap().iter().any(|n| n.role == "popup" && n.value == "Large"));
            w.perform(None, &Op::Key("cmd+a".into())).unwrap();
        }));
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_dir_all(&dir);
        if let Err(e) = result { std::panic::resume_unwind(e) }
    }
    #[test]
    fn port_file() {
        let d = std::env::temp_dir().join(format!("of-web-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("DevToolsActivePort"), "4321\n/devtools/browser/ab-12\n").unwrap();
        assert_eq!(endpoint(&d), Some((4321, "/devtools/browser/ab-12".into())));
        fs::write(d.join("DevToolsActivePort"), "4321\nws://evil\n").unwrap();
        assert_eq!(endpoint(&d), None);
        let _ = fs::remove_dir_all(d);
    }
}
