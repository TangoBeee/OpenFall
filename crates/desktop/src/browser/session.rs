use crate::engine::session::Result;
use serde_json::{json, Value};
use std::{
    fs,
    io::ErrorKind,
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tungstenite::{client, Message, WebSocket};

pub(crate) fn installed() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let paths = [
        PathBuf::from("/Applications"),
        PathBuf::from(std::env::var_os("HOME")?).join("Applications"),
    ]
    .into_iter()
    .flat_map(|dir| {
        ["Google Chrome", "Chromium", "Microsoft Edge"]
            .map(|name| dir.join(format!("{name}.app/Contents/MacOS/{name}")))
    });
    #[cfg(windows)]
    let paths = ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .flat_map(|dir| {
            [
                "Google/Chrome/Application/chrome.exe",
                "Chromium/Application/chrome.exe",
                "Microsoft/Edge/Application/msedge.exe",
            ]
            .map(|name| PathBuf::from(&dir).join(name))
        });
    #[cfg(target_os = "linux")]
    let paths = ["/usr/bin", "/usr/local/bin", "/snap/bin"]
        .into_iter()
        .flat_map(|dir| {
            [
                "google-chrome",
                "google-chrome-stable",
                "chromium",
                "chromium-browser",
                "microsoft-edge",
                "microsoft-edge-stable",
            ]
            .map(|name| PathBuf::from(dir).join(name))
        });
    paths.into_iter().find(|p| p.is_absolute() && p.is_file())
}

pub struct Browser {
    pub dir: PathBuf,
    child: Option<Child>,
}

impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn endpoint(file: &str) -> Option<(u16, &str)> {
    let mut lines = file.lines();
    let port = lines.next()?.parse().ok()?;
    let path = lines.next()?;
    let id = path.strip_prefix("/devtools/browser/")?;
    (port != 0 && !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
        .then_some((port, path))
}

const FAILED: &str = "Isolated browser unavailable";
impl Browser {
    pub fn launch() -> Result<(Self, Cdp)> {
        let exe = installed().ok_or("Chrome, Chromium or Edge required")?;
        let root = crate::providers::config_dir().ok_or(FAILED)?;
        fs::create_dir_all(&root).map_err(|_| FAILED)?;
        let root = root.canonicalize().map_err(|_| FAILED)?;
        let dir = root.join(format!(
            "browser-{:016x}",
            getrandom::u64().map_err(|_| FAILED)?
        ));
        let builder = &mut fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(builder, 0o700);
        builder.create(&dir).map_err(|_| FAILED)?;
        let mut browser = Self { dir, child: None };
        let mut profile = std::ffi::OsString::from("--user-data-dir=");
        profile.push(&browser.dir);
        browser.child = Some(
            Command::new(exe)
                .arg(profile)
                .args([
                    "--remote-debugging-address=127.0.0.1",
                    "--remote-debugging-port=0",
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--disable-extensions",
                    "--disable-sync",
                    "--deny-permission-prompts",
                    "--block-new-web-contents",
                    "about:blank",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| FAILED)?,
        );
        for _ in 0..150 {
            thread::sleep(Duration::from_millis(100));
            let Ok(file) = fs::read_to_string(browser.dir.join("DevToolsActivePort")) else {
                continue;
            };
            let Some((port, path)) = endpoint(&file) else {
                continue;
            };
            let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) else {
                continue;
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .map_err(|_| FAILED)?;
            stream
                .set_write_timeout(Some(Duration::from_secs(5)))
                .map_err(|_| FAILED)?;
            let (socket, _) =
                client(format!("ws://127.0.0.1:{port}{path}"), stream).map_err(|_| FAILED)?;
            socket
                .get_ref()
                .set_read_timeout(Some(Duration::from_millis(100)))
                .map_err(|_| FAILED)?;
            return Ok((
                browser,
                Cdp {
                    socket,
                    seq: 0,
                    session: None,
                    origin: String::new(),
                    frame: String::new(),
                    world: None,
                    loaded: false,
                },
            ));
        }
        Err(FAILED.into())
    }
}

pub struct Cdp {
    socket: WebSocket<TcpStream>,
    seq: u64,
    session: Option<String>,
    pub origin: String,
    frame: String,
    world: Option<u64>,
    loaded: bool,
}

fn request(id: u64, session: Option<&str>, method: &str, params: Value) -> Value {
    let mut msg = json!({"id":id,"method":method,"params":params});
    if let Some(s) = session {
        msg["sessionId"] = json!(s)
    }
    msg
}
fn response(msg: &Value, id: u64) -> Result<Option<Value>> {
    if msg["id"] != id {
        return Ok(None);
    }
    msg.get("result")
        .cloned()
        .map(Some)
        .ok_or_else(|| "Browser rejected operation".into())
}
pub fn string(value: &Value) -> Result<&str> {
    value
        .as_str()
        .ok_or_else(|| "Invalid browser response".into())
}

fn allowed_document(params: &Value, frame: &str, origin: &str) -> bool {
    params["frameId"] == frame
        && params["request"]["url"]
            .as_str()
            .is_some_and(|url| url.starts_with(&format!("{origin}/")))
}

impl Cdp {
    fn send(&mut self, method: &str, params: Value) -> Result<u64> {
        self.seq += 1;
        let msg = request(self.seq, self.session.as_deref(), method, params);
        self.socket
            .send(Message::Text(msg.to_string().into()))
            .map_err(|_| FAILED)?;
        Ok(self.seq)
    }
    pub fn poll(&mut self) -> Result<Value> {
        let msg = match self.socket.read() {
            Ok(Message::Text(t)) => serde_json::from_str::<Value>(&t).map_err(|_| FAILED)?,
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) =>
            {
                return Ok(Value::Null)
            }
            Ok(Message::Ping(_) | Message::Pong(_)) => return Ok(Value::Null),
            _ => return Err(FAILED.into()),
        };
        let p = &msg["params"];
        match msg["method"].as_str() {
            Some("Fetch.requestPaused") => {
                let allowed = allowed_document(p, &self.frame, &self.origin);
                let mut args = json!({"requestId":p["requestId"]});
                if allowed {
                    self.send("Fetch.continueRequest", args)?;
                } else {
                    args["errorReason"] = json!("BlockedByClient");
                    self.send("Fetch.failRequest", args)?;
                }
            }
            Some("Page.frameNavigated") => {
                if p["frame"]["id"] != self.frame
                    || !string(&p["frame"]["url"])?.starts_with(&format!("{}/", self.origin))
                {
                    self.socket
                        .get_ref()
                        .shutdown(std::net::Shutdown::Both)
                        .ok();
                    return Err("Unexpected browser navigation".into());
                }
                self.world = None;
            }
            Some("Page.loadEventFired") => self.loaded = true,
            Some("Target.detachedFromTarget" | "Page.windowOpen" | "Inspector.detached") => {
                self.socket
                    .get_ref()
                    .shutdown(std::net::Shutdown::Both)
                    .ok();
                return Err("Browser target changed".into());
            }
            _ => (),
        }
        Ok(msg)
    }
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.send(method, params)?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            if let Some(result) = response(&self.poll()?, id)? {
                return Ok(result);
            }
        }
        Err("Browser timed out".into())
    }
    pub fn open(&mut self, url: &str, origin: String) -> Result<()> {
        self.origin = origin;
        self.call("Browser.setDownloadBehavior", json!({"behavior":"deny"}))?;
        self.call("Browser.grantPermissions", json!({"permissions":[]}))?;
        let targets = self.call("Target.getTargets", json!({}))?;
        let page = targets["targetInfos"]
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|t| t["type"] == "page" && t["url"] == "about:blank")
            })
            .ok_or(FAILED)?;
        let attached = self.call(
            "Target.attachToTarget",
            json!({"targetId":page["targetId"],"flatten":true}),
        )?;
        self.session = Some(string(&attached["sessionId"])?.into());
        self.call("Page.enable", json!({}))?;
        self.frame =
            string(&self.call("Page.getFrameTree", json!({}))?["frameTree"]["frame"]["id"])?.into();
        self.call("Network.setBypassServiceWorker", json!({"bypass":true}))?;
        self.call(
            "Fetch.enable",
            json!({"patterns":[{"resourceType":"Document"}]}),
        )?;
        self.loaded = false;
        let nav = self.call("Page.navigate", json!({"url":url}))?;
        if !nav["errorText"].is_null() {
            return Err("Navigation refused".into());
        }
        let start = Instant::now();
        while !self.loaded && start.elapsed() < Duration::from_secs(20) {
            self.poll()?;
        }
        if !self.loaded {
            return Err("Browser load timed out".into());
        }
        Ok(())
    }
    pub fn evaluate(&mut self, args: Value) -> Result<Value> {
        if self.world.is_none() {
            let world = self.call(
                "Page.createIsolatedWorld",
                json!({"frameId":self.frame,"worldName":"Openfall"}),
            )?;
            self.world = Some(world["executionContextId"].as_u64().ok_or(FAILED)?);
        }
        let expression = format!(
            "({})({}, {})",
            include_str!("controls.js"),
            json!(self.origin),
            args
        );
        let reply = self.call(
            "Runtime.evaluate",
            json!({"contextId":self.world,"expression":expression,"returnByValue":true}),
        )?;
        reply["result"]
            .get("value")
            .filter(|v| !v.is_null())
            .cloned()
            .ok_or_else(|| "Control unavailable or changed".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn document_scope() {
        let allowed = |id: &str, url: &str| {
            allowed_document(
                &json!({"frameId":id,"request":{"url":url}}),
                "main",
                "https://example.org",
            )
        };
        assert!(allowed("main", "https://example.org/path"));
        assert!(!allowed("sub", "https://example.org/path"));
        assert!(!allowed("main", "https://example.org.evil.org/path"));
        assert!(!allowed("main", "https://example.org@evil.org/path"));
    }
    #[test]
    fn protocol() {
        assert_eq!(
            endpoint("4321\n/devtools/browser/ab-cd"),
            Some((4321, "/devtools/browser/ab-cd"))
        );
        assert!(endpoint("12\nws://example.org").is_none());
        assert_eq!(
            request(2, Some("s"), "Page.enable", json!({})),
            json!({"id":2,"sessionId":"s","method":"Page.enable","params":{}})
        );
        assert_eq!(
            response(&json!({"method":"Page.loadEventFired"}), 2),
            Ok(None)
        );
        assert_eq!(
            response(&json!({"id":2,"result":{"x":1}}), 2),
            Ok(Some(json!({"x":1})))
        );
        assert!(response(&json!({"id":2,"error":{}}), 2).is_err());
    }
    #[test]
    #[ignore]
    fn launch_blank() {
        if installed().is_some() {
            let (_browser, mut cdp) = Browser::launch().unwrap();
            cdp.call("Browser.getVersion", json!({})).unwrap();
        }
    }
}
