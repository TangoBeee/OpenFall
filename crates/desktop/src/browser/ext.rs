//! Extension-backed browser tab: works in one tab in the background while the person
//! uses another, in their own browser and sign-ins.
//!
//! Uses the same `Node`, `Op`, `Shot`, and `keep_out` rules as the rest of Openfall.
//! If the tab is closed, taken back by the person, or the extension disconnects,
//! this session stops and never acts in another tab.
use super::bridge::{self, PROTO_VERSION};
#[cfg(test)]
use super::bridge::BridgeCore;
use crate::capture::shot::{base64, jpeg_size, Shot, Thumb};
use crate::engine::session::{Node, Op, Result};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};
#[cfg(test)]
use std::sync::Arc;

/// Max raw file size sent over native messaging (base64 stays well under 1 MiB).
const MAX_UPLOAD_BYTES: usize = 512 * 1024;

enum Transport {
    Ipc(PathBuf),
    #[cfg(test)]
    Direct(Arc<BridgeCore>),
}

impl Transport {
    fn alive(&self) -> bool {
        match self {
            Transport::Ipc(dir) => bridge::is_connected(dir),
            #[cfg(test)]
            Transport::Direct(core) => core.alive(),
        }
    }
    fn request(&self, body: Value) -> Result<Value> {
        match self {
            Transport::Ipc(dir) => bridge::ipc_request(dir, body),
            #[cfg(test)]
            Transport::Direct(core) => Ok(core.handle_request(&body, false)),
        }
    }
}

pub struct Ext {
    transport: Transport,
    seq: u64,
    pub name: String,
    tab: Option<u64>,
    own_tabs: HashSet<u64>,
    title: String,
    url: String,
    ids: Vec<u64>,
    lost: Option<String>,
    pub allow_private: bool,
}

impl Ext {
    /// Connect to an already-running native messaging bridge in `state_dir`.
    /// Returns `None` when the extension is off or not connected (fast, no blocking).
    pub fn connect_in(state_dir: PathBuf) -> Option<Self> {
        if !bridge::is_connected(&state_dir) {
            return None;
        }
        let info = bridge::ipc_request(&state_dir, json!({"meta":"info"})).ok()?;
        if info["ok"] != true || info["alive"] != true {
            return None;
        }
        let name = info["browser"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Browser")
            .to_string();
        Some(Self {
            transport: Transport::Ipc(state_dir),
            seq: 0,
            name,
            tab: None,
            own_tabs: HashSet::new(),
            title: String::new(),
            url: String::new(),
            ids: Vec::new(),
            lost: None,
            allow_private: false,
        })
    }

    #[cfg(test)]
    pub(crate) fn from_core(core: Arc<BridgeCore>) -> Option<Self> {
        let info = core.info();
        if info["ok"] != true || info["alive"] != true {
            return None;
        }
        let name = info["browser"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Browser")
            .to_string();
        Some(Self {
            transport: Transport::Direct(core),
            seq: 0,
            name,
            tab: None,
            own_tabs: HashSet::new(),
            title: String::new(),
            url: String::new(),
            ids: Vec::new(),
            lost: None,
            allow_private: false,
        })
    }

    pub fn connect() -> Option<Self> {
        let dir = bridge::state_dir().ok()?;
        Self::connect_in(dir)
    }

    pub fn alive(&self) -> bool {
        self.lost.is_none() && self.transport.alive()
    }

    pub fn lost_reason(&self) -> Option<&str> {
        self.lost.as_deref()
    }

    pub fn app(&self) -> String {
        if self.title.is_empty() {
            self.name.clone()
        } else {
            format!("{} — {}", self.name, self.title)
        }
    }

    pub fn url(&self) -> Option<String> {
        (!self.url.is_empty()).then(|| self.url.clone())
    }

    pub fn matches_browser(&self, requested: &str) -> bool {
        let a = self.name.trim().to_lowercase();
        let b = requested.trim().to_lowercase();
        let b = b.split(" — ").next().unwrap_or(&b);
        a == b || a.contains(b) || b.contains(&a)
    }

    fn require_tab(&self) -> Result<u64> {
        if let Some(reason) = &self.lost {
            return Err(reason.clone());
        }
        self.tab
            .ok_or_else(|| "No browser extension tab is open.".into())
    }

    fn handle_events(&mut self, events: Option<&Value>) -> Result<()> {
        let Some(arr) = events.and_then(Value::as_array) else {
            return Ok(());
        };
        for ev in arr {
            let ev_tab = ev["tab"].as_u64();
            let ours = self.tab.is_some() && (ev_tab.is_none() || ev_tab == self.tab);
            if !ours {
                continue;
            }
            match ev["event"].as_str() {
                Some("taken_back") => {
                    self.tab = None;
                    let msg = "The browser tab was taken back by the person. Stopped acting in that tab.".to_string();
                    self.lost = Some(msg.clone());
                    return Err(msg);
                }
                Some("tab_closed" | "window_closed") => {
                    if let Some(t) = ev_tab {
                        self.own_tabs.remove(&t);
                    }
                    self.tab = None;
                    let msg = "The browser tab was closed. Stopped acting in that tab.".to_string();
                    self.lost = Some(msg.clone());
                    return Err(msg);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn call(&mut self, op: &str, mut params: Value) -> Result<Value> {
        if let Some(reason) = &self.lost {
            return Err(reason.clone());
        }
        self.seq += 1;
        params["v"] = json!(PROTO_VERSION);
        params["id"] = json!(self.seq);
        params["op"] = json!(op);
        let resp = match self.transport.request(json!({"cmd": params})) {
            Ok(v) => v,
            Err(e) => {
                self.tab = None;
                let msg = format!("{e}. Continuing the normal way.");
                self.lost = Some(msg.clone());
                return Err(msg);
            }
        };
        self.handle_events(resp.get("events"))?;
        if let Some(err) = resp["error"].as_str() {
            let low = err.to_ascii_lowercase();
            if low.contains("disconnected") || low.contains("closed") || low.contains("taken back") || low.contains("no tab") {
                self.tab = None;
                self.lost = Some(err.to_string());
            }
            return Err(err.to_string());
        }
        Ok(resp["data"].clone())
    }

    /// Open `url` in a background tab (or navigate our current tab to it).
    pub fn open_url(&mut self, url: &str) -> Result<()> {
        crate::keep_out::rules().app(&self.name)?;
        bridge::safe_page_url(url)?;
        if let Some(tab) = self.tab {
            let data = self.call(
                "navigate",
                json!({"tab": tab, "url": url, "allow_private": self.allow_private}),
            )?;
            self.url = data["url"].as_str().unwrap_or(url).to_string();
            self.title = data["title"].as_str().unwrap_or_default().to_string();
        } else {
            let data = self.call(
                "open_tab",
                json!({"url": url, "background": true, "allow_private": self.allow_private}),
            )?;
            let tab = data["tab"]
                .as_u64()
                .ok_or("Browser extension did not return a tab id")?;
            self.tab = Some(tab);
            self.own_tabs.insert(tab);
            self.url = data["url"].as_str().unwrap_or(url).to_string();
            self.title = data["title"].as_str().unwrap_or_default().to_string();
        }
        let _ = self.call("wait", json!({"tab": self.tab, "ms": 1500}));
        Ok(())
    }

    /// Close the current tab ONLY if Openfall opened it itself.
    pub fn close_own_tab(&mut self) -> Result<()> {
        let tab = self.require_tab()?;
        if !self.own_tabs.contains(&tab) {
            return Err("Refusing to close a tab that Openfall did not open.".into());
        }
        self.call("close_tab", json!({"tab": tab}))?;
        self.own_tabs.remove(&tab);
        self.tab = None;
        self.title.clear();
        self.url.clear();
        self.ids.clear();
        Ok(())
    }

    fn id_at(&self, index: Option<usize>) -> Result<Option<u64>> {
        index
            .map(|i| {
                self.ids
                    .get(i)
                    .copied()
                    .ok_or_else(|| "Look at the page again".to_string())
            })
            .transpose()
    }

    pub fn read(&mut self) -> Result<Vec<Node>> {
        crate::keep_out::rules().app(&self.name)?;
        let tab = self.require_tab()?;
        let snap = self.call(
            "snap",
            json!({"tab": tab, "limit": 150, "allow_private": self.allow_private}),
        )?;
        let url = snap["url"].as_str().unwrap_or(&self.url).to_string();
        if !url.is_empty() {
            bridge::safe_page_url(&url)?;
            self.url = url;
        }
        self.title = snap["title"].as_str().unwrap_or_default().to_string();
        let mut nodes = Vec::new();
        self.ids.clear();
        for r in snap["rows"].as_array().into_iter().flatten() {
            let id = r["id"].as_u64().unwrap_or(0);
            let role = r["role"].as_str().unwrap_or("button");
            let secure = role == "securefield";
            let val = if secure { "" } else { r["value"].as_str().unwrap_or("") };
            let mut n = Node::new(
                format!("e{id}"),
                role,
                r["name"].as_str().unwrap_or(""),
                val,
            );
            n.edit = !secure && r["edit"] == true;
            n.click = !secure && role != "text";
            n.focused = r["focused"] == true;
            n.selected = r["selected"] == true;
            n.enabled = !secure && r["disabled"] != true;
            n.layer = (r["layer"] == "dialog").then_some("dialog");
            n.rect = r["rect"].as_array().and_then(|a| {
                let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
            });
            nodes.push(n);
            self.ids.push(id);
        }
        if snap["more"] == true {
            nodes.push(Node::new(
                "emore",
                "text",
                "More of the page is below (scroll down to see it)",
                "",
            ));
            self.ids.push(0);
        }
        Ok(nodes)
    }

    pub fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        crate::keep_out::rules().app(&self.name)?;
        if !self.url.is_empty() {
            bridge::safe_page_url(&self.url)?;
        }
        let tab = self.require_tab()?;
        let id = self.id_at(index)?.filter(|i| *i != 0);
        // The site last read goes along: if the tab has moved to another site since, the extension refuses.
        let at = self.url.clone();
        match op {
            Op::Click => {
                let el = id.ok_or("Click needs a target")?;
                self.call("click", json!({"tab": tab, "el": el, "at": at}))?;
            }
            Op::Focus => {
                let el = id.ok_or("Focus needs a target")?;
                self.call("click", json!({"tab": tab, "el": el, "focus_only": true, "at": at}))?;
            }
            Op::Fill(text) => {
                let el = id.ok_or("Fill needs a target")?;
                self.call("fill", json!({"tab": tab, "el": el, "text": text, "at": at}))?;
            }
            Op::Type(text) => {
                self.call("type", json!({"tab": tab, "el": id, "text": text, "at": at}))?;
            }
            Op::Key(combo) => {
                self.call("key", json!({"tab": tab, "keys": combo, "at": at}))?;
            }
            Op::Scroll(pages) => {
                self.call(
                    "scroll",
                    json!({"tab": tab, "el": id, "pages": crate::engine::session::pages(*pages), "at": at}),
                )?;
            }
        }
        let _ = self.call("wait", json!({"tab": tab, "ms": 1200}));
        Ok(())
    }

    pub fn find(&mut self, text: &str) -> Result<Vec<Node>> {
        let tab = self.require_tab()?;
        let hits = self.call("find", json!({"tab": tab, "text": text, "at": self.url}))?;
        Ok(hits
            .as_array()
            .into_iter()
            .flatten()
            .map(|h| {
                let mut n = Node::new(
                    format!("e{}", h["id"].as_u64().unwrap_or(0)),
                    "text",
                    h["name"].as_str().unwrap_or(""),
                    "",
                );
                n.rect = h["rect"].as_array().and_then(|a| {
                    let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                    (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
                });
                n
            })
            .collect())
    }

    /// Upload a file that has ALREADY passed `engine/session/upload.rs` validation.
    pub fn upload(&mut self, index: usize, path: &Path) -> Result<()> {
        let tab = self.require_tab()?;
        let id = self
            .id_at(Some(index))?
            .filter(|i| *i != 0)
            .ok_or("Upload needs a file control")?;
        let meta = fs::metadata(path).map_err(|_| "Cannot read file for upload")?;
        if meta.len() as usize > MAX_UPLOAD_BYTES {
            return Err("File is too large for the browser extension bridge (max 512 KB)".into());
        }
        let bytes = fs::read(path).map_err(|_| "Cannot read file for upload")?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .ok_or("Invalid file name")?;
        self.call(
            "upload",
            json!({"tab": tab, "el": id, "at": self.url, "name": name, "data": base64(&bytes)}),
        )?;
        Ok(())
    }

    /// Take a picture of the controlled tab.
    pub fn capture(&mut self) -> Result<Shot> {
        let tab = self.require_tab()?;
        let data = self.call("screenshot", json!({"tab": tab}))?;
        let b64 = data["jpeg"]
            .as_str()
            .ok_or("Extension did not return a JPEG screenshot")?;
        let jpeg = super::decode(b64)?;
        let size = jpeg_size(&jpeg).ok_or("Invalid JPEG from browser extension")?;
        let rect = data["rect"]
            .as_array()
            .and_then(|a| {
                let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
            })
            .unwrap_or([0.0, 0.0, size.0 as f64, size.1 as f64]);
        Ok(Shot {
            jpeg,
            size,
            rect,
            thumb: Thumb::default(),
            whole: None,
            taken: Some(Instant::now()),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::browser::bridge::{
        enable, read_native, write_native, BridgeCore, BrowserTarget, FIREFOX_ID, MAX_MSG_BYTES,
    };
    use std::io::{self, Read, Write};
    use std::sync::mpsc;
    use std::thread;

    /// Cross-platform in-memory byte pipe so tests speak the real 4-byte native messaging wire format.
    struct ChanRead {
        rx: mpsc::Receiver<Vec<u8>>,
        buf: Vec<u8>,
        pos: usize,
    }
    impl Read for ChanRead {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            while self.pos >= self.buf.len() {
                match self.rx.recv() {
                    Ok(chunk) => {
                        self.buf = chunk;
                        self.pos = 0;
                    }
                    Err(_) => return Ok(0),
                }
            }
            let n = (self.buf.len() - self.pos).min(out.len());
            out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }
    pub(crate) struct ChanWrite(mpsc::Sender<Vec<u8>>);
    impl Write for ChanWrite {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0
                .send(buf.to_vec())
                .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "closed"))?;
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn pipe() -> (ChanRead, ChanWrite) {
        let (tx, rx) = mpsc::channel();
        (
            ChanRead {
                rx,
                buf: Vec::new(),
                pos: 0,
            },
            ChanWrite(tx),
        )
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .canonicalize()
            .unwrap();
        let d = base.join(format!("x{tag}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn fake_bridge<F>(state: &Path, handler: F) -> (Arc<BridgeCore>, thread::JoinHandle<()>)
    where
        F: FnMut(Value, &mut ChanWrite) -> Option<Value> + Send + 'static,
    {
        start_fake_extension(state, handler)
    }

    fn start_fake_extension<F>(state: &Path, handler: F) -> (Arc<BridgeCore>, thread::JoinHandle<()>)
    where
        F: FnMut(Value, &mut ChanWrite) -> Option<Value> + Send + 'static,
    {
        let code = enable(state, &[] as &[BrowserTarget], Path::new("/usr/bin/openfall"), &[]).unwrap();
        let (host_in, mut ext_out) = pipe();
        let (mut ext_in, host_out) = pipe();

        let mut handler = handler;
        let handle = thread::spawn(move || {
            // Pair over real wire format.
            write_native(
                &mut ext_out,
                &json!({"v":1,"type":"pair","code":code,"ext_id":FIREFOX_ID,"browser":"Firefox"}),
            )
            .unwrap();
            let paired = read_native(&mut ext_in, MAX_MSG_BYTES).unwrap().unwrap();
            assert_eq!(paired["type"], "paired");

            while let Ok(Some(cmd)) = read_native(&mut ext_in, MAX_MSG_BYTES) {
                let id = cmd["id"].as_u64().unwrap();
                match handler(cmd, &mut ext_out) {
                    Some(mut reply) => {
                        reply["v"] = json!(1);
                        reply["type"] = json!("reply");
                        reply["id"] = json!(id);
                        write_native(&mut ext_out, &reply).unwrap();
                    }
                    None => break,
                }
            }
        });

        let core = BridgeCore::start(state, host_in, host_out).expect("handshake");
        (core, handle)
    }

    #[test]
    fn end_to_end_tab_actions_upload_screenshot_and_close() {
        let dir = temp_dir("1");
        let state = dir.join("s");
        let sample_file = dir.join("note.txt");
        fs::write(&sample_file, b"hello extension").unwrap();
        // Minimal valid JPEG via jpeg_encoder so jpeg_size() verifies it.
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 80)
            .encode(&[0u8; 4 * 4 * 3], 4, 4, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        let jpeg_b64 = base64(&jpeg);

        let (core, handle) = start_fake_extension(&state, move |cmd, _| {
            let op = cmd["op"].as_str().unwrap();
            let data = match op {
                "open_tab" => {
                    assert_eq!(cmd["background"], true);
                    json!({"tab": 42, "url": cmd["url"], "title": "Shop"})
                }
                "wait" => json!({"ok": true}),
                "snap" => json!({
                    "title": "Shop",
                    "url": "https://shop.example/item",
                    "more": true,
                    "rows": [
                        {"id": 1, "role": "button", "name": "Add to cart", "value": "", "edit": false},
                        {"id": 2, "role": "textfield", "name": "City", "value": "", "edit": true},
                        {"id": 3, "role": "securefield", "name": "Password", "value": "secret123", "edit": true},
                        {"id": 4, "role": "file", "name": "Attach receipt", "value": "", "edit": false}
                    ]
                }),
                "click" => {
                    assert_eq!(cmd["tab"], 42);
                    assert_eq!(cmd["el"], 1);
                    assert_eq!(cmd["at"], "https://shop.example/item");
                    json!({"ok": true})
                }
                "fill" => {
                    assert_eq!(cmd["el"], 2);
                    assert_eq!(cmd["text"], "Pune");
                    assert_eq!(cmd["at"], "https://shop.example/item");
                    json!({"ok": true})
                }
                "scroll" => {
                    assert_eq!(cmd["pages"], 1.0);
                    json!({"ok": true})
                }
                "find" => json!([{"id": 9, "name": "Total ₹99", "rect": [0, 0, 100, 20]}]),
                "upload" => {
                    assert_eq!(cmd["at"], "https://shop.example/item");
                    assert_eq!(cmd["el"], 4);
                    assert_eq!(cmd["name"], "note.txt");
                    assert_eq!(cmd["data"], base64(b"hello extension"));
                    json!({"ok": true})
                }
                "screenshot" => json!({"jpeg": jpeg_b64, "rect": [0, 0, 4, 4]}),
                "close_tab" => {
                    assert_eq!(cmd["tab"], 42);
                    return Some(json!({"ok": true, "data": {"closed": true}}));
                }
                _ => return Some(json!({"error": format!("unexpected op {op}")})),
            };
            Some(json!({"ok": true, "data": data}))
        });

        let mut ext = Ext::from_core(core.clone()).expect("connected");
        assert_eq!(ext.name, "Firefox");
        ext.open_url("https://shop.example/item").unwrap();
        let nodes = ext.read().unwrap();
        assert_eq!(ext.app(), "Firefox — Shop");
        assert_eq!(ext.url().as_deref(), Some("https://shop.example/item"));
        assert_eq!(nodes.len(), 5);
        // Password field is masked and non-editable/non-clickable even if extension sent a value.
        assert_eq!(nodes[2].role, "securefield");
        assert_eq!(nodes[2].value, "");
        assert!(!nodes[2].edit && !nodes[2].click && !nodes[2].enabled);

        ext.perform(Some(0), &Op::Click).unwrap();
        ext.perform(Some(1), &Op::Fill("Pune".into())).unwrap();
        ext.perform(None, &Op::Scroll(1)).unwrap();
        let hits = ext.find("Total").unwrap();
        assert_eq!(hits[0].name, "Total ₹99");
        ext.upload(3, &sample_file).unwrap();
        let shot = ext.capture().unwrap();
        assert_eq!(shot.size, (4, 4));
        ext.close_own_tab().unwrap();

        // Refuses browser settings pages.
        assert!(ext.open_url("chrome://settings").is_err());

        drop(ext);
        core.stop();
        let _ = bridge::disable(&state, &[]);
        drop(handle);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn disabled_bridge_rejects_live_session() {
        let dir = temp_dir("disable");
        let (core, handle) = start_fake_extension(&dir, |_, _| Some(json!({"ok":true})));
        assert!(core.alive());
        bridge::disable(&dir, &[]).unwrap();
        assert!(!core.alive());
        drop(core);
        handle.join().unwrap();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn taken_back_stops_immediately_and_never_acts_in_another_tab() {
        let dir = temp_dir("2");
        let state = dir.join("s");

        let (core, _handle) = start_fake_extension(&state, |cmd, out| {
            let op = cmd["op"].as_str().unwrap();
            match op {
                "open_tab" => Some(json!({"ok": true, "data": {"tab": 7, "url": cmd["url"], "title": "Doc"}})),
                "wait" => Some(json!({"ok": true, "data": {}})),
                "snap" => {
                    // Person clicks "Take back" right as Openfall tries to read.
                    write_native(out, &json!({"v":1,"type":"event","event":"taken_back","tab":7})).unwrap();
                    Some(json!({"ok": true, "data": {"title": "Doc", "url": "https://example.org", "rows": []}}))
                }
                _ => panic!("extension must never receive another op after take-back: {op}"),
            }
        });

        let mut ext = Ext::from_core(core.clone()).unwrap();
        ext.open_url("https://example.org").unwrap();
        let err = ext.read().unwrap_err();
        assert!(err.contains("taken back"), "{err}");
        assert!(!ext.alive());
        // Any subsequent action fails locally without touching any tab.
        assert!(ext.perform(Some(0), &Op::Click).is_err());
        core.stop();
        let _ = bridge::disable(&state, &[]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extension_manifest_and_scripts_enforce_invariants() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(root.join("extension/manifest.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["manifest_version"], 3);
        assert!(manifest.get("externally_connectable").is_none());
        assert!(manifest.get("host_permissions").is_none());
        assert_eq!(
            manifest["browser_specific_settings"]["gecko"]["id"],
            FIREFOX_ID
        );
        let perms: Vec<&str> = manifest["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        for forbidden in ["cookies", "history", "tabs", "webRequest", "<all_urls>"] {
            assert!(!perms.contains(&forbidden), "forbidden perm {forbidden}");
        }
        assert!(perms.contains(&"nativeMessaging"));

        let bg = fs::read_to_string(root.join("extension/background.js")).unwrap();
        let page = fs::read_to_string(root.join("extension/page.js")).unwrap();
        for src in [&bg, &page] {
            for forbidden in ["fetch(", "XMLHttpRequest", "WebSocket", "eval(", "new Function"] {
                assert!(!src.contains(forbidden), "forbidden call {forbidden}");
            }
        }
        assert!(!page.contains("postMessage"));
        assert!(!page.contains("addEventListener('message'"));
        assert!(bg.contains("sender.id !== api.runtime.id"));
        assert!(bg.contains("sameSite(tab.url, cmd.at)"), "acts only on the site last read");
        assert!(page.contains("Openfall is using this tab"));
        assert!(page.contains("Take back"));
        assert!(page.contains("Password fields are never accessed"));
    }
}
