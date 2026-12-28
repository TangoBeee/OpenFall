//! Native messaging bridge for the optional Openfall browser extension.
//!
//! Off by default. Enabling writes the browser NativeMessagingHosts manifest(s)
//! and a one-time pairing code; disabling removes them and all bridge secrets.
//! The browser spawns `openfall extension bridge` over stdin/stdout (4-byte
//! native-endian length prefix + UTF-8 JSON). Only allowed extension IDs and
//! paired tokens are accepted; every message is checked for size and shape.
use crate::engine::session::Result;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

pub const HOST_NAME: &str = "org.openfall.bridge";
pub const FIREFOX_ID: &str = "openfall@openfall.org";
pub const PROTO_VERSION: u64 = 1;
/// Chromium caps host->extension messages at 1 MiB. We cap both directions.
pub const MAX_MSG_BYTES: usize = 1024 * 1024;
pub const MAX_CONTROL_BYTES: usize = 64 * 1024;

const PAIR_FILE: &str = "bridge.pair";
const SECRET_FILE: &str = "bridge.secret";
const IDS_FILE: &str = "bridge.ids";
const IPC_TOKEN_FILE: &str = "bridge.ipc";
#[cfg(unix)]
const SOCK_FILE: &str = "bridge.sock";
#[cfg(windows)]
const PORT_FILE: &str = "bridge.port";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserKind {
    Chromium,
    Firefox,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserTarget {
    pub kind: BrowserKind,
    /// Browser config root that must already exist before we install a manifest under it.
    pub browser_root: PathBuf,
    pub manifest_path: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    WaitingPair,
    Paired { connected: bool },
}

/// Chromium unpacked/packed extension IDs are 32 lowercase letters in 'a'..='p'.
pub fn valid_chromium_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

pub fn valid_ext_id(id: &str) -> bool {
    id == FIREFOX_ID || valid_chromium_id(id)
}

pub fn state_dir() -> Result<PathBuf> {
    if let Some(d) = std::env::var_os("OPENFALL_EXT_DIR") {
        return Ok(PathBuf::from(d));
    }
    Ok(crate::providers::config_dir()
        .ok_or("No config folder")?
        .join("extension"))
}

fn ensure_private_dir(dir: &Path) -> Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir).map_err(|_| "Cannot create extension folder")?;
    Ok(())
}

fn write_private(path: &Path, data: &[u8], exec: bool) -> Result<()> {
    #[cfg(not(unix))]
    let _ = exec;
    if path.is_symlink() {
        return Err("Refusing to write through a symlink".into());
    }
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, if exec { 0o700 } else { 0o600 });
    let mut f = opts.open(path).map_err(|_| "Cannot write bridge file")?;
    f.write_all(data).map_err(|_| "Cannot write bridge file")?;
    Ok(())
}

fn random_hex(n: usize) -> Result<String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).map_err(|_| "Cannot generate random bytes")?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn eq_const(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Only ordinary http/https web pages are allowed; never browser settings, extensions,
/// local files, script URLs, or browser extension stores.
pub fn safe_page_url(url: &str) -> Result<()> {
    let u = url.trim();
    if u.is_empty() || u.len() > 4096 || u.chars().any(char::is_control) {
        return Err("Invalid URL".into());
    }
    let low = u.to_ascii_lowercase();
    let rest = low
        .strip_prefix("https://")
        .or_else(|| low.strip_prefix("http://"))
        .ok_or("Only http and https web pages are allowed")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default();
    if host.is_empty()
        || host == "chromewebstore.google.com"
        || host == "addons.mozilla.org"
        || (host == "chrome.google.com" && rest.contains("/webstore"))
    {
        return Err("Browser settings and extension stores are never accessed".into());
    }
    crate::keep_out::rules().url(u)?;
    Ok(())
}

/// Default per-OS NativeMessagingHosts locations for installed Chromium browsers and Firefox.
pub fn default_targets() -> Vec<BrowserTarget> {
    let mut out = Vec::new();
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let sup = home.join("Library/Application Support");
        for rel in [
            "Google/Chrome",
            "Google/Chrome for Testing",
            "Chromium",
            "Microsoft Edge",
            "BraveSoftware/Brave-Browser",
        ] {
            let root = sup.join(rel);
            out.push(BrowserTarget {
                kind: BrowserKind::Chromium,
                manifest_path: root.join("NativeMessagingHosts").join(format!("{HOST_NAME}.json")),
                browser_root: root,
            });
        }
        let moz = sup.join("Mozilla");
        out.push(BrowserTarget {
            kind: BrowserKind::Firefox,
            manifest_path: moz.join("NativeMessagingHosts").join(format!("{HOST_NAME}.json")),
            browser_root: moz,
        });
    }
    #[cfg(target_os = "linux")]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let cfg = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        for rel in [
            "google-chrome",
            "chromium",
            "microsoft-edge",
            "BraveSoftware/Brave-Browser",
        ] {
            let root = cfg.join(rel);
            out.push(BrowserTarget {
                kind: BrowserKind::Chromium,
                manifest_path: root.join("NativeMessagingHosts").join(format!("{HOST_NAME}.json")),
                browser_root: root,
            });
        }
        let moz = home.join(".mozilla");
        out.push(BrowserTarget {
            kind: BrowserKind::Firefox,
            manifest_path: moz.join("native-messaging-hosts").join(format!("{HOST_NAME}.json")),
            browser_root: moz,
        });
    }
    #[cfg(windows)]
    if let Ok(dir) = state_dir() {
        out.push(BrowserTarget {
            kind: BrowserKind::Chromium,
            manifest_path: dir.join(format!("{HOST_NAME}.chromium.json")),
            browser_root: dir.clone(),
        });
        out.push(BrowserTarget {
            kind: BrowserKind::Firefox,
            manifest_path: dir.join(format!("{HOST_NAME}.firefox.json")),
            browser_root: dir,
        });
    }
    out
}

fn wrapper_path(state_dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        state_dir.join("openfall-bridge.cmd")
    }
    #[cfg(not(windows))]
    {
        state_dir.join("openfall-bridge")
    }
}

fn write_wrapper(state_dir: &Path, exe: &Path) -> Result<PathBuf> {
    let path = wrapper_path(state_dir);
    let exe_str = exe
        .to_str()
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .ok_or("Invalid executable path")?;
    #[cfg(windows)]
    let script = format!("@echo off\r\n\"{exe_str}\" extension bridge\r\n");
    #[cfg(not(windows))]
    let script = {
        let quoted = exe_str.replace('\'', "'\\''");
        format!("#!/bin/sh\nexec '{quoted}' extension bridge\n")
    };
    write_private(&path, script.as_bytes(), true)?;
    Ok(path)
}

fn manifest_json(kind: BrowserKind, host_path: &Path, chromium_ids: &[String]) -> Value {
    let mut v = json!({
        "name": HOST_NAME,
        "description": "Openfall local browser extension bridge",
        "path": host_path.to_string_lossy(),
        "type": "stdio",
    });
    match kind {
        BrowserKind::Chromium => {
            let origins: Vec<String> = chromium_ids
                .iter()
                .map(|id| format!("chrome-extension://{id}/"))
                .collect();
            v["allowed_origins"] = json!(origins);
        }
        BrowserKind::Firefox => {
            v["allowed_extensions"] = json!([FIREFOX_ID]);
        }
    }
    v
}

#[cfg(windows)]
fn register_windows(manifest: &Path, kind: BrowserKind) {
    let keys: &[&str] = match kind {
        BrowserKind::Chromium => &[
            r"HKCU\Software\Google\Chrome\NativeMessagingHosts\org.openfall.bridge",
            r"HKCU\Software\Chromium\NativeMessagingHosts\org.openfall.bridge",
            r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\org.openfall.bridge",
            r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\org.openfall.bridge",
        ],
        BrowserKind::Firefox => &[
            r"HKCU\Software\Mozilla\NativeMessagingHosts\org.openfall.bridge",
        ],
    };
    for key in keys {
        let _ = std::process::Command::new("reg")
            .args(["add", key, "/ve", "/t", "REG_SZ", "/d"])
            .arg(manifest)
            .arg("/f")
            .status();
    }
}

#[cfg(windows)]
fn unregister_windows() {
    for key in [
        r"HKCU\Software\Google\Chrome\NativeMessagingHosts\org.openfall.bridge",
        r"HKCU\Software\Chromium\NativeMessagingHosts\org.openfall.bridge",
        r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\org.openfall.bridge",
        r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\org.openfall.bridge",
        r"HKCU\Software\Mozilla\NativeMessagingHosts\org.openfall.bridge",
    ] {
        let _ = std::process::Command::new("reg")
            .args(["delete", key, "/f"])
            .status();
    }
}

/// Enable the native messaging bridge: write manifests for installed browsers,
/// save allowed extension IDs, and return a fresh one-time pairing code.
pub fn enable(
    state_dir: &Path,
    targets: &[BrowserTarget],
    exe: &Path,
    chromium_ids: &[String],
) -> Result<String> {
    for id in chromium_ids {
        if !valid_chromium_id(id) {
            return Err(format!("Invalid Chromium extension id: {id:?}"));
        }
    }
    ensure_private_dir(state_dir)?;
    let host_path = write_wrapper(state_dir, exe)?;

    let mut ids = vec![FIREFOX_ID.to_string()];
    ids.extend(chromium_ids.iter().cloned());
    write_private(&state_dir.join(IDS_FILE), ids.join("\n").as_bytes(), false)?;

    let pair_code = random_hex(16)?;
    write_private(&state_dir.join(PAIR_FILE), pair_code.as_bytes(), false)?;
    let _ = fs::remove_file(state_dir.join(SECRET_FILE));

    for t in targets {
        if t.kind == BrowserKind::Chromium && chromium_ids.is_empty() {
            continue;
        }
        if !t.browser_root.is_dir() {
            continue;
        }
        if let Some(parent) = t.manifest_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = serde_json::to_vec_pretty(&manifest_json(t.kind, &host_path, chromium_ids))
            .map_err(|_| "Cannot encode manifest")?;
        if t.manifest_path.is_symlink() {
            continue;
        }
        let _ = fs::write(&t.manifest_path, body);
        #[cfg(windows)]
        if !cfg!(test) {
            register_windows(&t.manifest_path, t.kind);
        }
    }
    Ok(pair_code)
}

/// Disable the native messaging bridge: remove all host manifests, wrapper,
/// pairing code, session secret, and local socket.
pub fn disable(state_dir: &Path, targets: &[BrowserTarget]) -> Result<()> {
    for t in targets {
        let _ = fs::remove_file(&t.manifest_path);
    }
    #[cfg(windows)]
    if !cfg!(test) {
        unregister_windows();
    }
    for name in [PAIR_FILE, SECRET_FILE, IDS_FILE, IPC_TOKEN_FILE] {
        let _ = fs::remove_file(state_dir.join(name));
    }
    #[cfg(unix)]
    let _ = fs::remove_file(state_dir.join(SOCK_FILE));
    #[cfg(windows)]
    let _ = fs::remove_file(state_dir.join(PORT_FILE));
    let _ = fs::remove_file(wrapper_path(state_dir));
    Ok(())
}

/// Generate a fresh one-time pairing code when already enabled.
pub fn new_pair_code(state_dir: &Path) -> Result<String> {
    if !state_dir.join(IDS_FILE).is_file() {
        return Err("Browser extension is off. Enable it first.".into());
    }
    let code = random_hex(16)?;
    write_private(&state_dir.join(PAIR_FILE), code.as_bytes(), false)?;
    let _ = fs::remove_file(state_dir.join(SECRET_FILE));
    Ok(code)
}

pub fn status(state_dir: &Path) -> Status {
    if !state_dir.join(IDS_FILE).is_file() {
        return Status::Off;
    }
    if state_dir.join(SECRET_FILE).is_file() {
        let connected = is_connected(state_dir);
        Status::Paired { connected }
    } else {
        Status::WaitingPair
    }
}

pub fn is_connected(state_dir: &Path) -> bool {
    if !state_dir.join(IPC_TOKEN_FILE).is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        std::os::unix::net::UnixStream::connect(state_dir.join(SOCK_FILE)).is_ok()
    }
    #[cfg(windows)]
    {
        fs::read_to_string(state_dir.join(PORT_FILE))
            .ok()
            .and_then(|s| s.trim().parse::<u16>().ok())
            .is_some_and(|p| {
                std::net::TcpStream::connect_timeout(
                    &([127, 0, 0, 1], p).into(),
                    Duration::from_millis(150),
                )
                .is_ok()
            })
    }
}

// ---- Native messaging wire framing ----

/// Read one 4-byte length-prefixed JSON message, enforcing `limit` before allocation.
pub fn read_native<R: Read>(r: &mut R, limit: usize) -> Result<Option<Value>> {
    let mut len_buf = [0u8; 4];
    let mut got = 0;
    while got < 4 {
        match r.read(&mut len_buf[got..]) {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => return Err("Truncated native message header".into()),
            Ok(n) => got += n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err("Native message read failed".into()),
        }
    }
    let len = u32::from_ne_bytes(len_buf) as usize;
    if len == 0 || len > limit {
        return Err(format!("Native message size {len} outside allowed bounds"));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)
        .map_err(|_| "Truncated native message body")?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| "Invalid JSON in native message")?;
    if !v.is_object() {
        return Err("Native message must be a JSON object".into());
    }
    Ok(Some(v))
}

/// Write one 4-byte length-prefixed JSON message, enforcing `MAX_MSG_BYTES`.
pub fn write_native<W: Write>(w: &mut W, msg: &Value) -> Result<()> {
    let body = serde_json::to_vec(msg).map_err(|_| "Cannot encode native message")?;
    if body.is_empty() || body.len() > MAX_MSG_BYTES {
        return Err("Outgoing native message exceeds size limit".into());
    }
    let len = (body.len() as u32).to_ne_bytes();
    w.write_all(&len).map_err(|_| "Native message write failed")?;
    w.write_all(&body).map_err(|_| "Native message write failed")?;
    w.flush().map_err(|_| "Native message flush failed")?;
    Ok(())
}

// ---- Message shape validation ----

pub fn validate_from_ext(msg: &Value) -> Result<&str> {
    if msg["v"].as_u64() != Some(PROTO_VERSION) {
        return Err("Unsupported protocol version".into());
    }
    let ty = msg["type"].as_str().ok_or("Missing message type")?;
    match ty {
        "pair" => {
            let code = msg["code"].as_str().ok_or("Missing pairing code")?;
            let ext_id = msg["ext_id"].as_str().ok_or("Missing extension id")?;
            if code.is_empty() || code.len() > 128 || !valid_ext_id(ext_id) {
                return Err("Invalid pairing message".into());
            }
            if let Some(b) = msg.get("browser") {
                if !b.is_string() || b.as_str().unwrap_or("").len() > 64 {
                    return Err("Invalid browser name".into());
                }
            }
        }
        "hello" => {
            let tok = msg["token"].as_str().ok_or("Missing session token")?;
            let ext_id = msg["ext_id"].as_str().ok_or("Missing extension id")?;
            if tok.is_empty() || tok.len() > 128 || !valid_ext_id(ext_id) {
                return Err("Invalid hello message".into());
            }
            if let Some(b) = msg.get("browser") {
                if !b.is_string() || b.as_str().unwrap_or("").len() > 64 {
                    return Err("Invalid browser name".into());
                }
            }
        }
        "reply" => {
            if msg["id"].as_u64().is_none() {
                return Err("Reply missing numeric id".into());
            }
            let has_ok = msg.get("ok").and_then(Value::as_bool) == Some(true);
            let has_err = msg
                .get("error")
                .and_then(Value::as_str)
                .is_some_and(|e| e.len() <= 512);
            if has_ok == has_err {
                return Err("Reply must have either ok:true or an error string".into());
            }
        }
        "event" => {
            let ev = msg["event"].as_str().ok_or("Event missing name")?;
            if !matches!(ev, "taken_back" | "tab_closed" | "window_closed" | "navigated") {
                return Err("Unknown event type".into());
            }
        }
        _ => return Err("Unknown message type".into()),
    }
    Ok(ty)
}

pub fn validate_to_ext(msg: &Value) -> Result<()> {
    if msg["v"].as_u64() != Some(PROTO_VERSION) {
        return Err("Unsupported protocol version".into());
    }
    if msg["id"].as_u64().is_none() {
        return Err("Command missing numeric id".into());
    }
    let op = msg["op"].as_str().ok_or("Command missing op")?;
    if !matches!(
        op,
        "open_tab"
            | "close_tab"
            | "navigate"
            | "snap"
            | "click"
            | "fill"
            | "type"
            | "choose"
            | "key"
            | "scroll"
            | "wait"
            | "find"
            | "upload"
            | "screenshot"
            | "detach"
            | "ping"
    ) {
        return Err("Unknown command op".into());
    }
    if let Some(url) = msg.get("url").and_then(Value::as_str) {
        safe_page_url(url)?;
    }
    Ok(())
}

// ---- Handshake & native host server ----

pub struct AuthState {
    pub state_dir: PathBuf,
    pub allowed_ids: Vec<String>,
}

impl AuthState {
    pub fn load(state_dir: &Path) -> Result<Self> {
        let raw = fs::read_to_string(state_dir.join(IDS_FILE))
            .map_err(|_| "Browser extension is not enabled")?;
        let allowed_ids: Vec<String> = raw
            .lines()
            .map(str::trim)
            .filter(|l| valid_ext_id(l))
            .map(str::to_owned)
            .collect();
        if allowed_ids.is_empty() {
            return Err("No allowed extension ids configured".into());
        }
        Ok(Self {
            state_dir: state_dir.to_path_buf(),
            allowed_ids,
        })
    }

    pub fn handshake<R: Read, W: Write>(&self, r: &mut R, w: &mut W) -> Result<String> {
        let msg = read_native(r, MAX_CONTROL_BYTES)?
            .ok_or("Extension disconnected before handshake")?;
        let ty = validate_from_ext(&msg)?;
        let ext_id = msg["ext_id"].as_str().unwrap_or("");
        if !self.allowed_ids.iter().any(|a| a == ext_id) {
            let _ = write_native(w, &json!({"v":PROTO_VERSION,"type":"error","error":"Extension id not allowed"}));
            return Err("Extension id not allowed".into());
        }
        let browser = msg["browser"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Browser")
            .to_string();
        match ty {
            "pair" => {
                let code = msg["code"].as_str().unwrap_or("");
                let expected = fs::read_to_string(self.state_dir.join(PAIR_FILE))
                    .map_err(|_| "No active one-time pairing code")?;
                if !eq_const(code.as_bytes(), expected.trim().as_bytes()) {
                    let _ = write_native(w, &json!({"v":PROTO_VERSION,"type":"error","error":"Invalid pairing code"}));
                    return Err("Invalid pairing code".into());
                }
                // One-time: remove immediately so the code can never be reused.
                let _ = fs::remove_file(self.state_dir.join(PAIR_FILE));
                let token = random_hex(32)?;
                write_private(&self.state_dir.join(SECRET_FILE), token.as_bytes(), false)?;
                write_native(w, &json!({"v":PROTO_VERSION,"type":"paired","token":token}))?;
                Ok(browser)
            }
            "hello" => {
                let tok = msg["token"].as_str().unwrap_or("");
                let expected = fs::read_to_string(self.state_dir.join(SECRET_FILE))
                    .map_err(|_| "Extension is not paired")?;
                if !eq_const(tok.as_bytes(), expected.trim().as_bytes()) {
                    let _ = write_native(w, &json!({"v":PROTO_VERSION,"type":"error","error":"Invalid session token"}));
                    return Err("Invalid session token".into());
                }
                write_native(w, &json!({"v":PROTO_VERSION,"type":"ready"}))?;
                Ok(browser)
            }
            _ => Err("Expected pair or hello handshake".into()),
        }
    }
}

struct Shared {
    pending: Mutex<HashMap<u64, mpsc::Sender<Value>>>,
    events: Mutex<Vec<Value>>,
    alive: AtomicBool,
    browser: String,
    ipc_token: String,
}

/// Live native-messaging session: handshake completed, reader thread demultiplexing
/// replies and async events, validated commands sent over the 4-byte wire format.
pub struct BridgeCore {
    shared: Arc<Shared>,
    writer: Mutex<Box<dyn Write + Send>>,
    session_file: PathBuf,
}

impl BridgeCore {
    pub fn start<R: Read + Send + 'static, W: Write + Send + 'static>(
        state_dir: &Path,
        mut reader: R,
        mut writer: W,
    ) -> Result<Arc<Self>> {
        let auth = AuthState::load(state_dir)?;
        let browser = auth.handshake(&mut reader, &mut writer)?;
        let ipc_token = random_hex(32)?;

        let shared = Arc::new(Shared {
            pending: Mutex::new(HashMap::new()),
            events: Mutex::new(Vec::new()),
            alive: AtomicBool::new(true),
            browser,
            ipc_token,
        });

        let s_read = shared.clone();
        thread::spawn(move || {
            loop {
                match read_native(&mut reader, MAX_MSG_BYTES) {
                    Ok(Some(msg)) => match validate_from_ext(&msg) {
                        Ok("reply") => {
                            if let Some(id) = msg["id"].as_u64() {
                                if let Some(tx) = s_read.pending.lock().unwrap().remove(&id) {
                                    let _ = tx.send(msg);
                                }
                            }
                        }
                        Ok("event") => {
                            let mut evs = s_read.events.lock().unwrap();
                            if evs.len() < 64 {
                                evs.push(msg);
                            }
                        }
                        _ => {}
                    },
                    Ok(None) | Err(_) => {
                        s_read.alive.store(false, Ordering::SeqCst);
                        s_read.pending.lock().unwrap().clear();
                        break;
                    }
                }
            }
        });

        Ok(Arc::new(Self {
            shared,
            writer: Mutex::new(Box::new(writer)),
            session_file: state_dir.join(SECRET_FILE),
        }))
    }

    pub fn alive(&self) -> bool {
        self.shared.alive.load(Ordering::SeqCst) && self.session_file.is_file()
    }

    pub fn info(&self) -> Value {
        let events: Vec<Value> = self.shared.events.lock().unwrap().drain(..).collect();
        json!({
            "ok": true,
            "browser": self.shared.browser,
            "alive": self.alive(),
            "events": events,
        })
    }

    pub fn send_cmd(&self, cmd: &Value) -> Value {
        if let Err(e) = validate_to_ext(cmd) {
            return json!({"error": e});
        }
        if !self.alive() {
            return json!({"error": "Extension disconnected"});
        }
        let id = cmd["id"].as_u64().unwrap();
        let (tx, rx) = mpsc::channel();
        self.shared.pending.lock().unwrap().insert(id, tx);
        {
            let mut w = self.writer.lock().unwrap();
            if write_native(&mut *w, cmd).is_err() {
                self.shared.alive.store(false, Ordering::SeqCst);
                self.shared.pending.lock().unwrap().remove(&id);
                return json!({"error": "Extension disconnected"});
            }
        }
        match rx.recv_timeout(Duration::from_secs(12)) {
            Ok(mut r) => {
                let events: Vec<Value> = self.shared.events.lock().unwrap().drain(..).collect();
                if !events.is_empty() {
                    r["events"] = json!(events);
                }
                r
            }
            Err(_) => {
                self.shared.pending.lock().unwrap().remove(&id);
                let msg = if self.alive() {
                    "Browser extension did not answer"
                } else {
                    "Extension disconnected"
                };
                json!({"error": msg})
            }
        }
    }

    pub fn handle_request(&self, req: &Value, check_token: bool) -> Value {
        if check_token {
            let tok = req["ipc_token"].as_str().unwrap_or("");
            if !eq_const(tok.as_bytes(), self.shared.ipc_token.as_bytes()) {
                return json!({"error": "Unauthorized"});
            }
        }
        if req["meta"] == "info" {
            return self.info();
        }
        let Some(cmd) = req.get("cmd") else {
            return json!({"error": "Missing cmd"});
        };
        self.send_cmd(cmd)
    }

    pub fn stop(&self) {
        self.shared.alive.store(false, Ordering::SeqCst);
        self.shared.pending.lock().unwrap().clear();
    }
}

/// Run the native messaging host on `stdin`/`stdout`.
pub fn serve_stdio() -> Result<()> {
    let dir = state_dir()?;
    serve_io(&dir, std::io::stdin(), std::io::stdout())
}

/// Run the native messaging host over arbitrary streams.
pub fn serve_io<R: Read + Send + 'static, W: Write + Send + 'static>(
    state_dir: &Path,
    reader: R,
    writer: W,
) -> Result<()> {
    let core = BridgeCore::start(state_dir, reader, writer)?;
    write_private(
        &state_dir.join(IPC_TOKEN_FILE),
        core.shared.ipc_token.as_bytes(),
        false,
    )?;

    let res = run_ipc_listener(state_dir, core.clone());
    core.stop();
    // A replacement host may already own these files. Never wait for blocked browser stdin on disable.
    let token = state_dir.join(IPC_TOKEN_FILE);
    if fs::read_to_string(&token).ok().as_ref() == Some(&core.shared.ipc_token) {
        let _ = fs::remove_file(token);
        #[cfg(unix)]
        let _ = fs::remove_file(state_dir.join(SOCK_FILE));
        #[cfg(windows)]
        let _ = fs::remove_file(state_dir.join(PORT_FILE));
    }
    res
}

fn handle_ipc_client<S: Read + Write>(stream: S, core: &BridgeCore) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let Ok(n) = reader.by_ref().take(MAX_MSG_BYTES as u64).read_line(&mut line) else {
        return;
    };
    if n == 0 || line.len() >= MAX_MSG_BYTES {
        return;
    }
    let mut stream = reader.into_inner();
    let Ok(req) = serde_json::from_str::<Value>(&line) else {
        return;
    };
    let reply = core.handle_request(&req, true);
    let _ = writeln!(stream, "{reply}");
}

#[cfg(unix)]
fn run_ipc_listener(state_dir: &Path, core: Arc<BridgeCore>) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    let sock = state_dir.join(SOCK_FILE);
    let _ = fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).map_err(|_| "Cannot bind bridge socket")?;
    let _ = fs::set_permissions(&sock, fs::Permissions::from_mode(0o600));
    listener
        .set_nonblocking(true)
        .map_err(|_| "Cannot configure bridge socket")?;

    while core.alive() {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                handle_ipc_client(stream, &core);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => break,
        }
    }
    Ok(())
}

#[cfg(windows)]
fn run_ipc_listener(state_dir: &Path, core: Arc<BridgeCore>) -> Result<()> {
    use std::net::TcpListener;

    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "Cannot bind bridge port")?;
    let port = listener
        .local_addr()
        .map_err(|_| "Cannot read bridge port")?
        .port();
    write_private(
        &state_dir.join(PORT_FILE),
        port.to_string().as_bytes(),
        false,
    )?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Cannot configure bridge listener")?;

    while core.alive() {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                handle_ipc_client(stream, &core);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => break,
        }
    }
    Ok(())
}

// ---- Local IPC client (used by `ext.rs`) ----

pub fn ipc_request(state_dir: &Path, body: Value) -> Result<Value> {
    let token = fs::read_to_string(state_dir.join(IPC_TOKEN_FILE))
        .map_err(|_| "Browser extension is not connected")?;
    let mut req = body;
    req["ipc_token"] = json!(token.trim());
    let line = format!("{req}\n");

    #[cfg(unix)]
    let mut stream = std::os::unix::net::UnixStream::connect(state_dir.join(SOCK_FILE))
        .map_err(|_| "Browser extension is not connected")?;
    #[cfg(windows)]
    let mut stream = {
        let port: u16 = fs::read_to_string(state_dir.join(PORT_FILE))
            .map_err(|_| "Browser extension is not connected")?
            .trim()
            .parse()
            .map_err(|_| "Browser extension is not connected")?;
        std::net::TcpStream::connect_timeout(
            &([127, 0, 0, 1], port).into(),
            Duration::from_millis(500),
        )
        .map_err(|_| "Browser extension is not connected")?
    };

    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    stream
        .write_all(line.as_bytes())
        .map_err(|_| "Browser extension disconnected")?;
    stream.flush().map_err(|_| "Browser extension disconnected")?;

    let mut resp = String::new();
    let start = Instant::now();
    let mut reader = BufReader::new(stream);
    let n = reader
        .by_ref()
        .take(MAX_MSG_BYTES as u64)
        .read_line(&mut resp)
        .map_err(|_| {
            if start.elapsed() >= Duration::from_secs(14) {
                "Browser extension did not answer"
            } else {
                "Browser extension disconnected"
            }
        })?;
    if n == 0 {
        return Err("Browser extension disconnected".into());
    }
    serde_json::from_str(&resp).map_err(|_| "Invalid response from browser extension".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../target/ext-bridge-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn wire_framing_and_bounds() {
        let mut buf = Vec::new();
        let msg = json!({"v":1,"type":"hello","token":"abc","ext_id":FIREFOX_ID});
        write_native(&mut buf, &msg).unwrap();
        assert_eq!(read_native(&mut Cursor::new(&buf), MAX_MSG_BYTES).unwrap(), Some(msg));
        assert_eq!(read_native(&mut Cursor::new(&[]), MAX_MSG_BYTES).unwrap(), None);

        // Oversized header rejected before allocation.
        let huge = (u32::MAX).to_ne_bytes();
        assert!(read_native(&mut Cursor::new(&huge), MAX_CONTROL_BYTES).is_err());

        // Zero-length header rejected.
        let zero = 0u32.to_ne_bytes();
        assert!(read_native(&mut Cursor::new(&zero), MAX_CONTROL_BYTES).is_err());

        // Non-object JSON rejected.
        let mut arr = Vec::new();
        let raw = b"[1,2,3]";
        arr.extend_from_slice(&(raw.len() as u32).to_ne_bytes());
        arr.extend_from_slice(raw);
        assert!(read_native(&mut Cursor::new(&arr), MAX_CONTROL_BYTES).is_err());
    }

    #[test]
    fn shape_and_url_validation() {
        assert!(validate_from_ext(&json!({"v":2,"type":"hello","token":"a","ext_id":FIREFOX_ID})).is_err());
        assert!(validate_from_ext(&json!({"v":1,"type":"hello","token":"a","ext_id":"bad-id"})).is_err());
        assert!(validate_from_ext(&json!({"v":1,"type":"reply","id":1,"ok":true,"error":"both"})).is_err());
        assert!(validate_from_ext(&json!({"v":1,"type":"event","event":"unknown"})).is_err());
        assert_eq!(
            validate_from_ext(&json!({"v":1,"type":"event","event":"taken_back","tab":3})).unwrap(),
            "event"
        );

        assert!(safe_page_url("https://example.org/app").is_ok());
        assert!(safe_page_url("http://localhost:3000/").is_ok());
        for bad in [
            "chrome://settings",
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop/popup.html",
            "about:config",
            "edge://settings",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://chromewebstore.google.com/detail/foo",
            "https://addons.mozilla.org/en-US/firefox/",
        ] {
            assert!(safe_page_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn manifest_lifecycle_and_one_time_pairing() {
        let root = temp_dir("lifecycle");
        let state = root.join("state");
        let chrome_root = root.join("Chrome");
        let ff_root = root.join("Mozilla");
        let missing_root = root.join("NotInstalled");
        fs::create_dir_all(&chrome_root).unwrap();
        fs::create_dir_all(&ff_root).unwrap();

        let targets = vec![
            BrowserTarget {
                kind: BrowserKind::Chromium,
                manifest_path: chrome_root.join("NativeMessagingHosts/org.openfall.bridge.json"),
                browser_root: chrome_root.clone(),
            },
            BrowserTarget {
                kind: BrowserKind::Firefox,
                manifest_path: ff_root.join("NativeMessagingHosts/org.openfall.bridge.json"),
                browser_root: ff_root.clone(),
            },
            BrowserTarget {
                kind: BrowserKind::Chromium,
                manifest_path: missing_root.join("NativeMessagingHosts/org.openfall.bridge.json"),
                browser_root: missing_root.clone(),
            },
        ];

        assert_eq!(status(&state), Status::Off);
        let chrome_id = "abcdefghijklmnopabcdefghijklmnop".to_string();
        assert!(enable(&state, &targets, Path::new("/usr/bin/openfall"), &["bad".into()]).is_err());

        let code = enable(&state, &targets, Path::new("/usr/bin/openfall"), &[chrome_id.clone()]).unwrap();
        assert_eq!(status(&state), Status::WaitingPair);
        assert!(targets[0].manifest_path.is_file());
        assert!(targets[1].manifest_path.is_file());
        assert!(!targets[2].manifest_path.exists());

        let cm: Value = serde_json::from_slice(&fs::read(&targets[0].manifest_path).unwrap()).unwrap();
        assert_eq!(cm["allowed_origins"], json!([format!("chrome-extension://{chrome_id}/")]));
        assert!(cm.get("allowed_extensions").is_none());

        let fm: Value = serde_json::from_slice(&fs::read(&targets[1].manifest_path).unwrap()).unwrap();
        assert_eq!(fm["allowed_extensions"], json!([FIREFOX_ID]));
        assert!(fm.get("allowed_origins").is_none());

        // Unknown extension ID is rejected even with the right pairing code.
        let auth = AuthState::load(&state).unwrap();
        let mut bad_in = Vec::new();
        write_native(
            &mut bad_in,
            &json!({"v":1,"type":"pair","code":code,"ext_id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}),
        )
        .unwrap();
        let mut bad_out = Vec::new();
        assert!(auth.handshake(&mut Cursor::new(&bad_in), &mut bad_out).is_err());

        // Valid one-time pairing succeeds and returns a session token.
        let mut pair_in = Vec::new();
        write_native(
            &mut pair_in,
            &json!({"v":1,"type":"pair","code":code,"ext_id":chrome_id,"browser":"Google Chrome"}),
        )
        .unwrap();
        let mut pair_out = Vec::new();
        assert_eq!(
            auth.handshake(&mut Cursor::new(&pair_in), &mut pair_out).unwrap(),
            "Google Chrome"
        );
        let reply = read_native(&mut Cursor::new(&pair_out), MAX_CONTROL_BYTES)
            .unwrap()
            .unwrap();
        assert_eq!(reply["type"], "paired");
        let token = reply["token"].as_str().unwrap().to_string();

        // Reusing the same pairing code fails (one-time).
        let mut reuse_out = Vec::new();
        assert!(auth.handshake(&mut Cursor::new(&pair_in), &mut reuse_out).is_err());

        // Subsequent hello with the issued token succeeds; wrong token fails.
        let mut hello_in = Vec::new();
        write_native(
            &mut hello_in,
            &json!({"v":1,"type":"hello","token":token,"ext_id":chrome_id,"browser":"Google Chrome"}),
        )
        .unwrap();
        let mut hello_out = Vec::new();
        assert_eq!(
            auth.handshake(&mut Cursor::new(&hello_in), &mut hello_out).unwrap(),
            "Google Chrome"
        );
        let mut bad_tok = Vec::new();
        write_native(
            &mut bad_tok,
            &json!({"v":1,"type":"hello","token":"wrong","ext_id":chrome_id}),
        )
        .unwrap();
        assert!(auth.handshake(&mut Cursor::new(&bad_tok), &mut Vec::new()).is_err());

        // Disabling removes all manifests and secrets.
        disable(&state, &targets).unwrap();
        assert_eq!(status(&state), Status::Off);
        assert!(!targets[0].manifest_path.exists());
        assert!(!targets[1].manifest_path.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
