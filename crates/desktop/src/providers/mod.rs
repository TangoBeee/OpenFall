//! Model providers for the built-in agent. All of them stream, so the engine
//! can run each step the moment its line is complete.
//!
//! - codex: the person's own Codex CLI (ChatGPT plan) via `codex app-server`,
//!   locked down: no shell, no MCP, no web, read-only, ephemeral thread.
//! - chatgpt: the person's ChatGPT plan, over OpenAI's own sign-in for other programs.
//! - claude: the person's own Claude Code, with one tool: this engine.
//! - anthropic: Messages API with the person's own key or `ant` sign-in.
//! - gemini: Google's API with the person's own key.
//! - openai: any OpenAI-compatible endpoint (OpenAI, OpenRouter, LM Studio, a server of one's own).
//! - ollama: models on this computer, over Ollama's own address.
//!
//! HTTP goes through the system curl (present on macOS, Windows 10+ and Linux)
//! with the request passed on stdin, so keys never appear in process lists and
//! Openfall ships no TLS stack of its own.
use crate::{
    engine::session::{Gate, Result},
    capture::shot::{base64, Shot},
};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

mod anthropic;
mod claude;
mod codex;
mod credentials;
pub(crate) mod failure;
mod local;
mod ollama;
mod openai;
#[cfg(test)]
mod stubs;
#[cfg(any(feature = "realtime", target_os = "android"))]
mod socket;
pub(crate) mod whose;
pub(crate) mod gemini;
pub(crate) mod models;
pub(crate) mod redact;
pub(crate) mod stuck;
pub(crate) mod usage;
pub(crate) mod limit;
pub(crate) mod plan;
#[cfg(any(feature = "realtime", target_os = "android"))]
pub(crate) mod chatgpt;
#[cfg(any(feature = "realtime", target_os = "android"))]
pub(crate) mod signin;

use anthropic::Anthropic;
use claude::Claude;
use codex::Codex;
use openai::OpenAi;

pub trait Model {
    fn label(&self) -> String;
    /// Send one user turn and stream the reply. `on_text` receives nonempty deltas. An empty chunk starts a replacement attempt.
    /// Return false from `on_text` to stop the reply early (e.g. after `done`).
    fn turn(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String>;
    fn turn_steps(&mut self, user: &str, gate: &dyn Gate, emit: &mut dyn FnMut(&str, Option<&mut dyn Model>) -> bool) -> Result<String> {
        self.turn(user, gate, &mut |chunk| emit(chunk, None))
    }
    /// Think a little before the next reply (after trouble, or when it is hard), or answer at once.
    fn careful(&mut self, _on: bool) {}
    /// It thinks before every reply by itself, so it need not be asked to think aloud.
    fn thinks(&self) -> bool { false }
    /// The next reply has to find something, such as the best move of a game: that takes more thought.
    fn ponder(&mut self, _on: bool) {}
    /// Whether the last reply was cut off by the output limit.
    fn truncated(&self) -> bool {
        false
    }
    /// Drop the conversation so far and keep the instructions: the next turn tells everything it
    /// needs. False when this model cannot.
    fn fresh(&mut self) -> Result<bool> { Ok(false) }
    /// How many bytes of messages it can take before it has to start fresh.
    fn holds(&self) -> usize { usize::MAX }
    fn settled(&mut self, _session: &mut crate::engine::session::Session, _gate: &dyn Gate) -> Result<()> { Ok(()) }
    /// Whether this model takes screenshots.
    fn sees(&self) -> bool {
        false
    }
    /// Send this screenshot with the next turn. False when the model takes no images.
    fn see(&mut self, _shot: &Shot) -> bool {
        false
    }
}

/// Replace image parts of earlier user messages with a short note, and shorten older long page snapshots.
fn strip_images(history: &mut [Value], kind: &str, note: Value) {
    shorten_old_pages(history);
    for m in history.iter_mut() {
        if let Some(parts) = m["content"].as_array_mut() {
            for p in parts.iter_mut() {
                if p["type"] == kind {
                    *p = note.clone();
                }
            }
        }
    }
}

/// Shorten older user page turns in the conversation so multi-page research does not blow up context.
pub(super) fn shorten_old_pages(history: &mut [Value]) {
    // Every cut makes the provider read the whole conversation again instead of from its cache, and
    // loses facts. So nothing is cut before it is really long, and then everything old at once.
    const LONG: usize = 160_000;
    const KEEP: usize = 3;
    const MAX_OLD_PAGE: usize = 1400;
    let size = |m: &Value| -> usize {
        m["content"].as_str().map_or(0, str::len)
            + ["content", "parts"].iter().filter_map(|k| m[*k].as_array()).flatten().filter_map(|p| p["text"].as_str()).map(str::len).sum::<usize>()
    };
    if history.iter().map(size).sum::<usize>() < LONG {
        return;
    }
    let user_indices: Vec<usize> = history
        .iter()
        .enumerate()
        .filter(|(_, m)| m["role"] == "user")
        .map(|(i, _)| i)
        .collect();
    // The first user message (the task) and the latest pages stay whole.
    if user_indices.len() <= KEEP + 1 {
        return;
    }
    let shorten = |s: &str| -> Option<String> {
        if s.len() <= MAX_OLD_PAGE {
            return None;
        }
        let looks_like_page = s.starts_with("App:") || s.contains("\nApp:") || s.contains("Elements:") || s.contains("\n[");
        if !looks_like_page {
            return None;
        }
        #[cfg(feature = "realtime")]
        { Some(crate::browser::background::shorten_page_text(s, MAX_OLD_PAGE)) }
        #[cfg(not(feature = "realtime"))]
        {
            let header = s.lines().next().unwrap_or_default();
            Some(format!("{header}\n[earlier page shortened]"))
        }
    };
    for &idx in &user_indices[1..user_indices.len() - KEEP] {
        let m = &mut history[idx];
        if let Some(text) = m["content"].as_str() {
            if let Some(short) = shorten(text) {
                m["content"] = Value::String(short);
            }
        } else if let Some(parts) = m["content"].as_array_mut() {
            for p in parts.iter_mut() {
                if let Some(text) = p["text"].as_str() {
                    if let Some(short) = shorten(text) {
                        p["text"] = Value::String(short);
                    }
                }
            }
        } else if let Some(parts) = m["parts"].as_array_mut() {
            for p in parts.iter_mut() {
                if let Some(text) = p["text"].as_str() {
                    if let Some(short) = shorten(text) {
                        p["text"] = Value::String(short);
                    }
                }
            }
        }
    }
}

/// How long a hosted model may be silent before its reply counts as lost. One that was asked to
/// think may take its time. One that was not begins at once: of 785 real turns none took longer than
/// 6.2 s. When that was too short the next try gets more, so a slow model is heard as well.
#[derive(Default)]
pub(crate) struct Patience { lost: usize, slowest: Duration, replies: usize }
pub(crate) static PATIENCE: std::sync::Mutex<Patience> = std::sync::Mutex::new(Patience { lost: 0, slowest: Duration::ZERO, replies: 0 });
impl Patience {
    pub(crate) fn with(&self, body: &Value) -> Duration {
        let long = Duration::from_secs(20);
        // One that has always been quick has lost it sooner. Little thought is heard as it is thought.
        let quick = self.replies >= 6 && self.slowest < Duration::from_millis(2600);
        if thinks(body) { return if quick && self.lost == 0 && body["reasoning"]["effort"] == "low" { Duration::from_secs(8) } else { long }; }
        let first = if quick { 4 } else { 8 };
        Duration::from_secs([first, 12, 20][self.lost.min(2)]).max(self.slowest * 3 / 2).min(long)
    }
    /// Something came after this much silence.
    pub(crate) fn heard(&mut self, after: Duration) { (self.lost, self.replies) = (0, self.replies + 1); self.slowest = self.slowest.max(after); }
    pub(crate) fn lost(&mut self) { self.lost += 1; }
}
fn thinks(body: &Value) -> bool { body["reasoning_effort"] != "none" && body["reasoning"]["effort"] != "none" }
#[test]
fn silence_is_given_up_early_only_where_it_means_something() {
    let (plain, open, thinks) = (json!({"reasoning_effort":"none"}), json!({"reasoning":{"effort":"none"}}), json!({"reasoning_effort":"low"}));
    let (mut p, s) = (Patience::default(), Duration::from_secs);
    assert_eq!((p.with(&plain), p.with(&open), p.with(&thinks), p.with(&json!({}))), (s(8), s(8), s(20), s(20)));
    let mut quick = Patience::default();
    for _ in 0..6 { quick.heard(Duration::from_millis(900)); }
    assert_eq!((quick.with(&plain), quick.with(&thinks)), (s(4), s(20)));
    let little = json!({"reasoning":{"effort":"low"}});
    assert_eq!((quick.with(&little), p.with(&little)), (s(8), s(20)));
    p.lost();
    assert_eq!(p.with(&plain), s(12));
    p.lost();
    p.lost();
    assert_eq!((p.with(&plain), p.with(&thinks)), (s(20), s(20)));
    // It was only slow: from now on it gets that time at once.
    p.heard(s(10));
    assert_eq!(p.with(&plain), s(15));
    p.heard(s(1));
    assert_eq!(p.with(&plain), s(15));
}

/// Internal marker: the caller asked to stop reading the reply.
pub(crate) const EARLY: &str = "\u{0}early";

/// Pictures for a server that does not say whether its model takes them.
fn asked_for_pictures() -> bool { env::var("OPENFALL_VISION").is_ok_and(|v| v == "1") }

// Only set on the dedicated, single-use check thread. Never change the process environment.
thread_local! { static BRIEF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

pub(crate) fn brief(provider: &str, model: &str, system: &str, gate: &dyn Gate) -> Result<Box<dyn Model + Send>> {
    BRIEF.set(true);
    connect(provider, model, system, gate)
}

fn requested_effort() -> Option<String> {
    if BRIEF.get() { Some("none".into()) } else { env::var("OPENFALL_EFFORT").ok() }
}

pub fn effort() -> String {
    requested_effort().filter(|e| ["none", "minimal", "low", "medium", "high"].contains(&e.as_str())).unwrap_or_else(|| "low".into())
}

/// Start a provider. Slow setup (process start, handshake) happens here, so
/// callers start this while the person is still typing.
pub fn connect(provider: &str, model: &str, system: &str, gate: &dyn Gate) -> Result<Box<dyn Model + Send>> {
    check_model_name(model)?;
    match provider {
        "codex" => Ok(Box::new(Codex::start(model, system, gate)?)),
        "claude" => Ok(Box::new(Claude::start(model, system)?)),
        #[cfg(any(feature = "realtime", target_os = "android"))]
        chatgpt::NAME => Ok(Box::new(chatgpt::ChatGpt::new(model, system)?)),
        #[cfg(feature = "live")]
        p if models::is_live(p) => Ok(Box::new(crate::voice::realtime::Realtime::start_provider(p, model, gate)?)),
        #[cfg(not(feature = "live"))]
        p if models::is_live(p) => Err("This build has no realtime support.".into()),
        "anthropic" => Ok(Box::new(Anthropic::new(model, system)?)),
        "openai" | "openrouter" => Ok(Box::new(OpenAi::new(provider, model, system)?)),
        plan::NAME => Ok(Box::new(plan::connect(system)?)),
        "ollama" => Ok(Box::new(ollama::Ollama::new(&local::ollama()?, model, system)?)),
        "lmstudio" => Ok(Box::new(OpenAi::lmstudio(local::LMSTUDIO, model, system)?)),
        "gemini" => Ok(Box::new(crate::providers::gemini::Gemini::new(model, system)?)),
        _ => {
            let server = crate::providers::models::Server::load(provider)?;
            let headers = server.headers()?;
            let model = if model.is_empty() { &server.model } else { model };
            Ok(Box::new(OpenAi::build(provider, &server.base, model, headers, system)))
        }
    }
}
pub(crate) fn check_model_name(model: &str) -> Result<()> {
    if model.len() > 120 || model.starts_with('-') || !model.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-:/@".contains(&b)) {
        return Err("Invalid model name".into());
    }
    Ok(())
}

// ---------------------------------------------------------------- keys

pub fn config_dir() -> Option<PathBuf> {
    if let Some(d) = env::var_os("OPENFALL_HOME") {
        return Some(PathBuf::from(d));
    }
    #[cfg(target_os = "macos")]
    return env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/Openfall"));
    #[cfg(windows)]
    return env::var_os("APPDATA").map(|h| PathBuf::from(h).join("Openfall"));
    #[cfg(all(unix, not(target_os = "macos")))]
    return env::var_os("XDG_CONFIG_HOME")
        .filter(|v| std::path::Path::new(v).is_absolute())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("openfall"));
}
/// macOS asks the person again every time the app's signature changes, so keys live
/// in a private file there instead of the Keychain. Other systems use their store.
const USE_STORE: bool = !cfg!(target_os = "macos");

fn key_file(provider: &str) -> Option<PathBuf> {
    config_dir().map(|d| d.join(format!("{provider}.key")))
}
/// Read the key from stdin so it never appears in the argument list.
pub fn save_key(provider: &str) -> Result<()> {
    let mut key = String::new();
    std::io::stdin().lock().take(4096).read_line(&mut key).map_err(|e| e.to_string())?;
    // Whose it is, said by the key itself.
    if provider == "auto" {
        let (id, said) = match whose::add(&key) { Ok((id, said)) => (Some(id), said), Err(e) => (None, e) };
        println!("{}", json!({"id":id,"said":said}));
        return Ok(());
    }
    println!("{}", keep_key(provider, &key)?);
    Ok(())
}
fn keep_key(provider: &str, key: &str) -> Result<String> {
    if !crate::providers::models::valid_name(provider) {
        return Err("Expected a valid key name".into());
    }
    let key = key.trim();
    if key.is_empty() {
        return Err("Paste your key first.".into());
    }
    if key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Remove spaces or line breaks from the key and paste it whole.".into());
    }
    if key.len() < 8 {
        return Err("That does not look like a key.".into());
    }
    if let Some(other) = whose::mismatch(provider, key) {
        return Err(format!("That is a key for {other}, not for {provider}."));
    }
    if USE_STORE && !cfg!(test) && credentials::save(provider, key) {
        return Ok(format!("Saved the {provider} key in the OS credential store."));
    }
    let path = key_file(provider).ok_or("No config folder")?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path).map_err(|e| e.to_string())?;
        // mode() only applies when creating a new file.
        f.set_permissions(fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        f.write_all(key.as_bytes()).map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    fs::write(&path, key).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path.parent().unwrap(), fs::Permissions::from_mode(0o700));
    }
    Ok(if USE_STORE { format!("OS credential store unavailable. Saved the {provider} key in a local file.") }
        else { format!("Saved the {provider} key in a private file only your account can read.") })
}

fn decode_key(bytes: &[u8]) -> Option<String> {
    let key = std::str::from_utf8(bytes).ok()?.trim();
    (!key.is_empty() && !key.chars().any(char::is_control)).then(|| key.to_owned())
}

fn resolve_key(stored: Option<String>, file: impl FnOnce() -> Option<Vec<u8>>) -> Option<String> {
    stored.or_else(|| decode_key(&file()?))
}

pub(crate) fn stored_key(provider: &str) -> Option<String> {
    // Read each key at most once per process: every credential-store read can cost the person a prompt.
    static CACHE: std::sync::Mutex<Vec<(String, Option<String>)>> = std::sync::Mutex::new(Vec::new());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, key)) = cache.iter().find(|(p, _)| p == provider) {
        return key.clone();
    }
    let stored = if cfg!(test) || !USE_STORE { None } else { credentials::read(provider) };
    let key = resolve_key(stored, || fs::read(key_file(provider)?).ok()).inspect(|k| crate::providers::redact::register(k));
    cache.push((provider.to_string(), key.clone()));
    key
}

/// Whether a key is saved, without reading the secret (so no credential prompt).
fn key_saved(provider: &str) -> bool {
    (USE_STORE && !cfg!(test) && credentials::exists(provider)) || key_file(provider).is_some_and(|f| f.exists())
}

#[test]
fn key_decoding() {
    assert_eq!(decode_key(b" sample-key\r\n").as_deref(), Some("sample-key"));
    for invalid in [b"  ".as_slice(), b"bad\nheader", b"bad\0key", b"\xff"] {
        assert_eq!(decode_key(invalid), None);
    }
}

#[test]
fn credential_precedence() {
    let key = resolve_key(Some("current".into()), || panic!("unexpected file read"));
    assert_eq!(key.as_deref(), Some("current"));
    assert_eq!(resolve_key(None, || Some(b"legacy\n".to_vec())).as_deref(), Some("legacy"));
    assert_eq!(resolve_key(None, || None), None);
}

pub fn has_key(provider: &str) -> bool {
    match provider {
        "gemini" => env::var("GEMINI_API_KEY").is_ok_and(|k| !k.trim().is_empty()) || key_saved("gemini"),
        "anthropic" => env::var_os("ANTHROPIC_API_KEY").is_some() || key_saved("anthropic"),
        "openai" => env::var_os("OPENAI_API_KEY").is_some() || key_saved("openai"),
        "openrouter" => env::var_os("OPENROUTER_API_KEY").is_some() || key_saved("openrouter"),
        plan::NAME => key_saved(plan::NAME),
        #[cfg(feature = "realtime")]
        chatgpt::NAME => chatgpt::signed_in(),
        _ => false,
    }
}

// ---------------------------------------------------------------- curl

/// Escape a value for a curl config file string.
fn cfg(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r"))
}

fn curl(url: &str) -> Command {
    let mut cmd = Command::new("curl");
    cmd.args(["-q", "--globoff", "--config", "-"]);
    // Plain HTTP is restricted to loopback and must never go to a proxy.
    if url.starts_with("http://") {
        cmd.args(["--noproxy", "*"]);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

pub(crate) fn get_models(url: &str, headers: &[String]) -> Result<Vec<u8>> {
    short(url, headers, None, "15").map_err(|_| "Models request failed. Check server address and credentials.".into())
}

/// A question with a short answer, within so many seconds. The error is the status it was refused
/// with, or None when nobody answered.
fn short(url: &str, headers: &[String], body: Option<&Value>, seconds: &str) -> std::result::Result<Vec<u8>, Option<u16>> {
    asked(None, url, headers, body, seconds)
}
fn asked(method: Option<&str>, url: &str, headers: &[String], body: Option<&Value>, seconds: &str) -> std::result::Result<Vec<u8>, Option<u16>> {
    let mut config = format!("url = {}\n", cfg(url));
    if let Some(m) = method { config.push_str(&format!("request = {}\n", cfg(m))); }
    if let Some(body) = body {
        config.push_str(&format!("header = \"content-type: application/json\"\ndata-binary = {}\n", cfg(&body.to_string())));
    }
    for h in headers {
        config.push_str(&format!("header = {}\n", cfg(h)));
    }
    // On this computer whoever listens takes the call at once.
    if url.starts_with("http://") { config.push_str("connect-timeout = 0.3\n"); }
    let mut child = curl(url)
        .args(["--silent", "--fail", "--max-time", seconds, "--max-filesize", "4194304", "--write-out", "%{http_code}"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|_| None)?;
    let sent = child.stdin.take().unwrap().write_all(config.as_bytes());
    let mut out = child.wait_with_output().map_err(|_| None)?;
    let end = out.stdout.len().saturating_sub(3);
    if sent.is_err() || !out.status.success() || &out.stdout[end..] != b"200" {
        return Err(String::from_utf8_lossy(&out.stdout[end..]).parse().ok().filter(|code| *code > 0));
    }
    out.stdout.truncate(end);
    Ok(out.stdout)
}

/// POST JSON and stream response lines to `on_line`. Returns Err with the API's
/// message on a non-2xx status.
pub(crate) fn post_stream(url: &str, headers: &[String], body: &Value, gate: &dyn Gate, on_line: &mut dyn FnMut(&str) -> Result<()>) -> Result<()> {
    failure::record(None);
    #[cfg(target_os = "android")]
    if url.starts_with("https://") {
        limit::task_check()?;
        return crate::platform::completion(url, headers, body, gate, on_line);
    }
    // A model on this computer may need many minutes to read a screen; Stop ends it at any time.
    let most = if BRIEF.get() { 6 } else if url.starts_with("http://") { 1800 } else { 300 };
    let mut config = format!("url = {}\nrequest = \"POST\"\nno-buffer\nsilent\nshow-error\nmax-time = {most}\nconnect-timeout = 10\n", cfg(url));
    config.push_str("header = \"content-type: application/json\"\n");
    if url.starts_with("https://") && failure::http2() {
        config.push_str("http2\n");
    }
    for h in headers {
        config.push_str(&format!("header = {}\n", cfg(h)));
    }
    config.push_str(&format!("write-out = {}\n", cfg("\n__OPENFALL_STATUS__%{http_code}\n__OPENFALL_RETRY__%header{retry-after}\n")));
    config.push_str(&format!("data-binary = {}\n", cfg(&body.to_string())));
    let mut child = curl(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "curl is not available. Install curl to use API keys.".to_string())?;
    {
        let mut input = child.stdin.take().ok_or("curl stdin")?;
        input.write_all(config.as_bytes()).map_err(|e| e.to_string())?;
    }
    let out = child.stdout.take().ok_or("curl stdout")?;
    let (tx, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(|l| l.ok()) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut status = None;
    let mut retry_after = None;
    let mut errors = String::new();
    let kill = |child: &mut Child| {
        let _ = child.kill();
        let _ = child.wait();
    };
    let mut heard = Instant::now();
    let limit = PATIENCE.lock().unwrap_or_else(|e| e.into_inner()).with(body);
    loop {
        if let Err(e) = gate.check() {
            kill(&mut child);
            return Err(e);
        }
        // A hosted model that says nothing for this long has lost the request; asking again is
        // quicker than waiting. Models on this computer may take their time.
        if url.starts_with("https://") && env::var_os("OPENFALL_EFFORT").is_none() && heard.elapsed() > limit {
            kill(&mut child);
            PATIENCE.lock().unwrap_or_else(|e| e.into_inner()).lost();
            failure::record(Some(failure::Failure { network: true, retry_after: Some(0), ..Default::default() }));
            return Err("The AI provider stopped answering. Check the connection and try again.".into());
        }
        match rx.recv_timeout(Duration::from_millis(30)) {
            Ok(line) => {
                if url.starts_with("https://") && line.starts_with("data:") && !thinks(body) { PATIENCE.lock().unwrap_or_else(|e| e.into_inner()).heard(heard.elapsed()); }
                heard = Instant::now();
                if let Some(secs) = line.strip_prefix("__OPENFALL_RETRY__") {
                    retry_after = secs.trim().parse::<u64>().ok();
                    continue;
                }
                if let Some(code) = line.strip_prefix("__OPENFALL_STATUS__") {
                    status = code.trim().parse::<u16>().ok();
                    continue;
                }
                if line.starts_with('{') || (!line.starts_with("data:") && !line.starts_with("event:") && !line.trim().is_empty()) {
                    errors.push_str(&line);
                }
                if let Err(e) = on_line(&line) {
                    kill(&mut child);
                    return Err(e);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let mut stderr = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut stderr);
    }
    let _ = child.wait();
    failure::record(None);
    match status {
        Some(200..=299) => Ok(()),
        Some(code) => {
            let msg = serde_json::from_str::<Value>(&errors)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(str::to_owned).or_else(|| v["error"].as_str().map(str::to_owned)))
                .unwrap_or_else(|| crate::providers::redact::scrub(&errors).chars().take(300).collect());
            let f = failure::of(url, code, &msg, &errors, retry_after);
            let hint = f.hint(url);
            failure::record(Some(f));
            let hint = if hint.is_empty() { String::new() } else { format!(" ({hint})") };
            Err(crate::providers::redact::scrub(match code {
                // Its own words are for the person already.
                401..=403 | 429 if plan::owns(url) => format!("{msg}{hint}"),
                401 | 403 => format!("The provider rejected the key ({code}). {msg}{hint}"),
                429 if failure::key_limit(&msg, url).is_some() => failure::key_limit(&msg, url).unwrap_or_default(),
                429 => format!("Rate limited or out of quota ({code}). {msg}{hint}"),
                _ => format!("Provider error {code}: {msg}{hint}"),
            }))
        }
        None => {
            let f = failure::Failure { network: true, ..Default::default() };
            let hint = f.hint(url);
            failure::record(Some(f));
            Err(crate::providers::redact::scrub(format!("Network error: {} ({hint})", stderr.trim())))
        }
    }
}

thread_local! { pub(crate) static EXTRA: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
fn extra() {
    EXTRA.set(EXTRA.get() + 1);
    crate::agent::trace(Instant::now(), "silent model extra request");
}

#[test]
fn old_pages_are_cut_only_when_the_conversation_is_very_long() {
    let page = |n: usize| format!("App: Chrome — Page {n}\n{}", "[1] link Laptop item\n".repeat(1900));
    let talk = |pages: usize| {
        let mut h = vec![json!({"role":"system","content":"rules"}), json!({"role":"user","content":"Compare laptops"})];
        for n in 0..pages {
            h.push(json!({"role":"assistant","content":"goto"}));
            h.push(json!({"role":"user","content":page(n)}));
        }
        h
    };
    let mut short = talk(3);
    let before = short.clone();
    shorten_old_pages(&mut short);
    assert_eq!(short, before, "an ordinary task keeps every word, and its cache");
    let mut long = talk(6);
    shorten_old_pages(&mut long);
    assert_eq!(long[1]["content"], "Compare laptops");
    let first = long[3]["content"].as_str().unwrap();
    assert!(first.len() <= 1400 && first.contains("Page 0") && first.contains("Laptop item") && first.ends_with("shortened]"));
    for n in 3..6 { assert_eq!(long[3 + 2 * n]["content"], page(n)); }
    let once = long.clone();
    shorten_old_pages(&mut long);
    assert_eq!(long, once, "cut once, then left alone");
}
