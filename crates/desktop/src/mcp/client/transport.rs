//! MCP JSON-RPC 2.0 transports: local stdio process and remote HTTPS endpoint.
//! Both enforce strict time limits, size limits, immediate cancellation via `Gate`,
//! secret redaction, and clean shutdown.
use super::config::{resolve_https_headers, resolve_stdio_env, validate_https_url, ServerConfig, NO_SIGNIN_MSG};
use crate::{engine::session::{Gate, Result}, platform::command, providers::redact};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

/// Maximum bytes accepted in a single JSON-RPC wire message.
pub const MAX_WIRE_BYTES: usize = 256 * 1024;
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Abstract JSON-RPC 2.0 transport for an MCP server.
pub trait Transport: Send {
    fn request(&mut self, method: &str, params: Value, timeout: Duration, gate: &dyn Gate) -> Result<Value>;
    fn notify(&mut self, method: &str, params: Value) -> Result<()>;
    fn close(&mut self);
}

enum WireMsg {
    Line(String),
    TooLarge,
    Eof,
}

/// Local MCP server over stdio. Spawned in its own process group so stop/Drop kills it cleanly.
pub struct StdioTransport {
    server: String,
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<WireMsg>,
    next_id: u64,
    dead: bool,
}

/// Kill the child and its entire process group, then reap it.
fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Read lines up to `max_bytes` each; oversized lines are drained and reported as `TooLarge` without OOM.
fn spawn_reader(stdout: std::process::ChildStdout, max_bytes: usize) -> Receiver<WireMsg> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut buf = Vec::new();
            let mut oversized = false;
            loop {
                let avail = match reader.fill_buf() {
                    Ok([]) => {
                        if !buf.is_empty() && !oversized {
                            let _ = tx.send(WireMsg::Line(String::from_utf8_lossy(&buf).into_owned()));
                        } else if oversized {
                            let _ = tx.send(WireMsg::TooLarge);
                        }
                        let _ = tx.send(WireMsg::Eof);
                        return;
                    }
                    Ok(b) => b,
                    Err(_) => {
                        let _ = tx.send(WireMsg::Eof);
                        return;
                    }
                };
                let (take, done) = match avail.iter().position(|&b| b == b'\n') {
                    Some(pos) => (pos + 1, true),
                    None => (avail.len(), false),
                };
                if !oversized {
                    if buf.len() + take > max_bytes {
                        oversized = true;
                        buf.clear();
                    } else {
                        buf.extend_from_slice(&avail[..take]);
                    }
                }
                reader.consume(take);
                if done {
                    break;
                }
            }
            let msg = if oversized {
                WireMsg::TooLarge
            } else {
                WireMsg::Line(String::from_utf8_lossy(&buf).into_owned())
            };
            if tx.send(msg).is_err() {
                return;
            }
        }
    });
    rx
}

impl StdioTransport {
    pub fn spawn(cfg: &ServerConfig) -> Result<Self> {
        let cmd_str = cfg.command.as_deref().ok_or("Missing command for stdio tool server")?;
        let extra_env = resolve_stdio_env(cfg)?;
        let mut cmd = Command::new(cmd_str);
        cmd.args(&cfg.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // Keep the runtime environment small. Other variables require explicit forwarding.
        cmd.env_clear();
        for key in ["PATH", "HOME", "USERPROFILE", "SystemRoot", "COMSPEC", "PATHEXT", "TMPDIR", "TEMP", "TMP", "LANG", "LC_ALL"] {
            if let Some(value) = std::env::var_os(key) { cmd.env(key, value); }
        }
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x08000000);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start tool server {:?}: {}", cfg.name, redact::scrub(e.to_string())))?;
        let stdin = child.stdin.take().ok_or("Tool server stdin unavailable")?;
        let stdout = child.stdout.take().ok_or("Tool server stdout unavailable")?;
        let rx = spawn_reader(stdout, MAX_WIRE_BYTES);
        Ok(Self {
            server: cfg.name.clone(),
            child,
            stdin: Some(stdin),
            rx,
            next_id: 0,
            dead: false,
        })
    }

    fn send_json(&mut self, msg: &Value) -> Result<()> {
        let stdin = self.stdin.as_mut().ok_or_else(|| format!("Tool server {:?} is closed.", self.server))?;
        writeln!(stdin, "{msg}")
            .and_then(|()| stdin.flush())
            .map_err(|_| format!("Tool server {:?} stopped unexpectedly.", self.server))
    }

    fn terminate(&mut self) {
        self.dead = true;
        self.stdin.take();
        kill_tree(&mut self.child);
    }
}

impl Transport for StdioTransport {
    fn request(&mut self, method: &str, params: Value, timeout: Duration, gate: &dyn Gate) -> Result<Value> {
        if self.dead {
            return Err(format!("Tool server {:?} is no longer running.", self.server));
        }
        gate.check()?;
        self.next_id += 1;
        let id = self.next_id;
        self.send_json(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        let started = Instant::now();
        loop {
            if let Err(e) = gate.check() {
                self.terminate();
                return Err(e);
            }
            if started.elapsed() > timeout {
                self.terminate();
                return Err(format!(
                    "Tool server {:?} timed out after {:.1}s and was stopped.",
                    self.server,
                    timeout.as_secs_f64()
                ));
            }
            match self.rx.recv_timeout(Duration::from_millis(15)) {
                Ok(WireMsg::TooLarge) => {
                    self.terminate();
                    return Err(format!(
                        "Tool server {:?} returned a response larger than the {} KiB limit.",
                        self.server,
                        MAX_WIRE_BYTES / 1024
                    ));
                }
                Ok(WireMsg::Eof) => {
                    let code = self.child.try_wait().ok().flatten().and_then(|s| s.code());
                    self.terminate();
                    return Err(match code {
                        Some(c) => format!("Tool server {:?} exited unexpectedly (code {c}).", self.server),
                        None => format!("Tool server {:?} closed its connection unexpectedly.", self.server),
                    });
                }
                Ok(WireMsg::Line(line)) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                        continue;
                    };
                    // Ignore server notifications or unrelated ids.
                    if val.get("id").and_then(Value::as_u64) != Some(id) {
                        continue;
                    }
                    if let Some(err) = val.get("error") {
                        let msg = err["message"].as_str().unwrap_or("Tool error");
                        return Err(redact::scrub(format!("Tool server {:?} error: {msg}", self.server)));
                    }
                    return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.terminate();
                    return Err(format!("Tool server {:?} stopped unexpectedly.", self.server));
                }
            }
        }
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<()> {
        if self.dead {
            return Ok(());
        }
        self.send_json(&json!({"jsonrpc":"2.0","method":method,"params":params}))
    }

    fn close(&mut self) {
        if self.dead {
            return;
        }
        self.dead = true;
        // Close stdin first to give the server a brief chance to exit cleanly.
        self.stdin.take();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(50) {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        kill_tree(&mut self.child);
    }
}

impl Drop for StdioTransport {
    fn drop(&mut self) {
        self.close();
    }
}

/// Remote MCP server over HTTPS (JSON-RPC 2.0 POST via system `curl`, secrets on stdin only).
pub struct HttpsTransport {
    server: String,
    url: String,
    headers: Vec<(String, String)>,
    session_id: Option<String>,
    next_id: u64,
}

fn curl_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

impl HttpsTransport {
    pub fn new(cfg: &ServerConfig) -> Result<Self> {
        let url = validate_https_url(cfg.url.as_deref().ok_or("Missing url for HTTPS tool server")?)?;
        let headers = resolve_https_headers(cfg)?;
        Ok(Self {
            server: cfg.name.clone(),
            url,
            headers,
            session_id: None,
            next_id: 0,
        })
    }

    pub(super) fn build_curl_config(&self, body: &str, timeout: Duration) -> String {
        let mut out = format!(
            "url = {}\nsilent\nshow-error\nproto = \"=https\"\nproto-redir = \"=https\"\nconnect-timeout = 5\nmax-time = {:.1}\nrequest = \"POST\"\nheader = \"Content-Type: application/json\"\nheader = \"Accept: application/json, text/event-stream\"\n",
            curl_quote(&self.url),
            timeout.as_secs_f64()
        );
        if let Some(ref sid) = self.session_id {
            out.push_str(&format!("header = {}\n", curl_quote(&format!("Mcp-Session-Id: {sid}"))));
        }
        for (k, v) in &self.headers {
            out.push_str(&format!("header = {}\n", curl_quote(&format!("{k}: {v}"))));
        }
        out.push_str(&format!("data-raw = {}\n", curl_quote(body)));
        out.push_str("write-out = \"%{stderr}\\n__OPENFALL_HTTP__ %{http_code}\"\n");
        out
    }

    pub(super) fn parse_response(&self, body: &str, expected_id: u64) -> Result<Value> {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Err(format!("Tool server {:?} returned an empty response.", self.server));
        }
        // Direct JSON response.
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            if let Some(err) = val.get("error") {
                let msg = err["message"].as_str().unwrap_or("Tool error");
                return Err(redact::scrub(format!("Tool server {:?} error: {msg}", self.server)));
            }
            return Ok(val.get("result").cloned().unwrap_or(Value::Null));
        }
        // Streamable HTTP SSE response: look for `data: {...}` matching id.
        for line in trimmed.lines() {
            if let Some(data) = line.strip_prefix("data:").map(str::trim) {
                if let Ok(val) = serde_json::from_str::<Value>(data) {
                    if val.get("id").and_then(Value::as_u64) == Some(expected_id) {
                        if let Some(err) = val.get("error") {
                            let msg = err["message"].as_str().unwrap_or("Tool error");
                            return Err(redact::scrub(format!("Tool server {:?} error: {msg}", self.server)));
                        }
                        return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                    }
                }
            }
        }
        Err(format!("Tool server {:?} returned an invalid JSON-RPC response.", self.server))
    }
}

impl Transport for HttpsTransport {
    fn request(&mut self, method: &str, params: Value, timeout: Duration, gate: &dyn Gate) -> Result<Value> {
        gate.check()?;
        self.next_id += 1;
        let id = self.next_id;
        let payload = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}).to_string();
        let cfg = self.build_curl_config(&payload, timeout);
        let mut cmd = Command::new("curl");
        cmd.args(["-q", "--globoff", "--config", "-"]);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x08000000);

        let ran = command::run_on(&mut cmd, cfg.as_bytes(), timeout + Duration::from_millis(300), MAX_WIRE_BYTES, &|| {
            gate.check().is_err()
        })
        .map_err(|_| "curl is not available on this computer".to_string())?;

        gate.check()?;
        if ran.late {
            return Err(format!(
                "Tool server {:?} timed out after {:.1}s.",
                self.server,
                timeout.as_secs_f64()
            ));
        }
        if ran.cut {
            return Err(format!(
                "Tool server {:?} returned a response larger than the {} KiB limit.",
                self.server,
                MAX_WIRE_BYTES / 1024
            ));
        }
        let err_text = String::from_utf8_lossy(&ran.err);
        let status = err_text
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix("__OPENFALL_HTTP__ ").and_then(|c| c.trim().parse::<u16>().ok()));
        match status {
            Some(401 | 403) => Err(format!("Tool server {:?} rejected credentials ({}). {NO_SIGNIN_MSG}", self.server, status.unwrap())),
            Some(200..=299) => self.parse_response(&String::from_utf8_lossy(&ran.out), id),
            Some(code) => Err(redact::scrub(format!("Tool server {:?} returned HTTP {code}.", self.server))),
            None => Err(redact::scrub(format!("Could not reach tool server {:?}.", self.server))),
        }
    }

    fn notify(&mut self, _method: &str, _params: Value) -> Result<()> {
        Ok(())
    }

    fn close(&mut self) {}
}

pub fn connect_transport(cfg: &ServerConfig) -> Result<Box<dyn Transport>> {
    if cfg.is_https() {
        Ok(Box::new(HttpsTransport::new(cfg)?))
    } else {
        Ok(Box::new(StdioTransport::spawn(cfg)?))
    }
}
