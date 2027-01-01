//! The whole engine on a page in a headless test browser, over its debugging port: nothing appears on
//! the screen and nobody's mouse moves. For games, drawing and everyday tasks with a real model.
//! STAGE_BROWSER, STAGE_PAGE, STAGE_REQUEST, STAGE_SECS and STAGE_CHECK (JavaScript) say what to do.
//! With STAGE_EXACT its pictures lose nothing, as on a real screen: for paint that is slower, and right.
use super::*;
use crate::capture::shot::{Rgb, Shot};
use std::{io::{BufRead, Read, Write}, net::TcpStream};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

struct Page { ws: WebSocket<MaybeTlsStream<TcpStream>>, n: u64 }
impl Page {
    fn open(url: &str) -> Self { Self { ws: tungstenite::connect(url).unwrap().0, n: 0 } }
    fn send(&mut self, method: &str, params: Value) -> u64 {
        self.n += 1;
        self.ws.send(Message::text(json!({"id": self.n, "method": method, "params": params}).to_string())).unwrap();
        self.n
    }
    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params);
        loop {
            let Message::Text(t) = self.ws.read().unwrap() else { continue };
            // Answers come in order: a picture is not parsed twice.
            let mut v: Value = serde_json::from_str(&t).unwrap();
            if v["id"] == id { return v["result"].take(); }
        }
    }
    fn js(&mut self, code: &str) -> Value {
        let mut r = self.call("Runtime.evaluate", json!({"expression": code, "returnByValue": true, "awaitPromise": true}));
        if !r["exceptionDetails"].is_null() { eprintln!("JS: {}", r["exceptionDetails"]["exception"]["description"]); }
        r["result"]["value"].take()
    }
    fn picture(&mut self) -> (Vec<u8>, Rgb) {
        let mut take = |format: &str| unbase64(self.call("Page.captureScreenshot", json!({"format": format, "quality": 90, "optimizeForSpeed": true}))["data"].as_str().unwrap_or_default());
        let jpeg = take("jpeg");
        let rgb = decode(&if exact() { take("png") } else { jpeg.clone() });
        (jpeg, rgb)
    }
    fn mouse(&mut self, kind: &str, (x, y): Point, button: &str, buttons: u8, count: u8) {
        self.send("Input.dispatchMouseEvent", json!({"type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": count}));
    }
    /// The same, and wait until the browser has dealt with it. A thing that the page lets the browser drag is
    /// lost when the button goes up before the browser has taken it.
    fn mouse_done(&mut self, kind: &str, (x, y): Point, button: &str, buttons: u8, count: u8) {
        self.call("Input.dispatchMouseEvent", json!({"type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": count}));
    }
    fn key(&mut self, key: &str, down: bool, modifiers: u8) {
        let one = key.chars().next().unwrap_or(' ');
        let (name, code, number): (String, String, u32) = match key {
            "space" => (" ".into(), "Space".into(), 32), "enter" | "return" => ("Enter".into(), "Enter".into(), 13), "escape" => ("Escape".into(), "Escape".into(), 27),
            "tab" => ("Tab".into(), "Tab".into(), 9), "backspace" => ("Backspace".into(), "Backspace".into(), 8), "delete" => ("Delete".into(), "Delete".into(), 46),
            "left" => ("ArrowLeft".into(), "ArrowLeft".into(), 37), "up" => ("ArrowUp".into(), "ArrowUp".into(), 38), "right" => ("ArrowRight".into(), "ArrowRight".into(), 39), "down" => ("ArrowDown".into(), "ArrowDown".into(), 40),
            "home" => ("Home".into(), "Home".into(), 36), "end" => ("End".into(), "End".into(), 35), "pagedown" => ("PageDown".into(), "PageDown".into(), 34), "pageup" => ("PageUp".into(), "PageUp".into(), 33),
            "shift" => ("Shift".into(), "ShiftLeft".into(), 16), "ctrl" => ("Control".into(), "ControlLeft".into(), 17), "alt" => ("Alt".into(), "AltLeft".into(), 18), "cmd" => ("Meta".into(), "MetaLeft".into(), 91),
            _ if one.is_ascii_digit() => (key.into(), format!("Digit{key}"), one as u32),
            _ if one.is_ascii_alphabetic() => (key.into(), format!("Key{}", key.to_uppercase()), one.to_ascii_uppercase() as u32),
            // By their own numbers "(" would be an arrow and "." the delete key.
            _ => {
                let of = |k: &str, codes: &[u32]| k.chars().position(|c| c == one).map(|i| codes[i % codes.len()]);
                (key.into(), String::new(), of(";=,-./`[\\]':+<_>?~{|}\"", &[186, 187, 188, 189, 190, 191, 192, 219, 220, 221, 222]).or_else(|| of(")!@#$%^&*(", &[48, 49, 50, 51, 52, 53, 54, 55, 56, 57])).unwrap_or(0))
            }
        };
        let mut p = json!({"type": if down { "keyDown" } else { "keyUp" }, "key": name, "code": code, "windowsVirtualKeyCode": number, "modifiers": modifiers});
        if down && modifiers & 6 == 0 && (name.chars().count() == 1 || name == "Enter") { p["text"] = json!(if name == "Enter" { "\r" } else { &name }); }
        if down && modifiers & 6 != 0 { p["commands"] = match key { "a" => json!(["selectAll"]), "z" => json!(["undo"]), _ => json!([]) }; }
        self.send("Input.dispatchKeyEvent", p);
    }
}

fn exact() -> bool { std::env::var_os("STAGE_EXACT").is_some() }
fn unbase64(s: &str) -> Vec<u8> {
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for c in s.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => continue };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); }
    }
    out
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Pair(f64, f64);
#[repr(C)]
#[derive(Clone, Copy)]
struct Area { at: Pair, size: Pair }
use std::ffi::c_void;
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGDataProviderCreateWithData(info: *mut c_void, data: *const u8, size: usize, release: *const c_void) -> *mut c_void;
    fn CGImageCreateWithJPEGDataProvider(source: *mut c_void, decode: *const f64, smooth: bool, intent: i32) -> *mut c_void;
    fn CGImageCreateWithPNGDataProvider(source: *mut c_void, decode: *const f64, smooth: bool, intent: i32) -> *mut c_void;
    fn CGImageGetWidth(image: *const c_void) -> usize;
    fn CGImageGetHeight(image: *const c_void) -> usize;
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: *const c_void, info: u32) -> *mut c_void;
    fn CGContextDrawImage(ctx: *mut c_void, rect: Area, image: *const c_void);
    fn CFRelease(cf: *const c_void);
}
fn decode(jpeg: &[u8]) -> Rgb {
    unsafe {
        let source = CGDataProviderCreateWithData(std::ptr::null_mut(), jpeg.as_ptr(), jpeg.len(), std::ptr::null());
        let image = if jpeg.first() == Some(&0x89) { CGImageCreateWithPNGDataProvider(source, std::ptr::null(), false, 0) } else { CGImageCreateWithJPEGDataProvider(source, std::ptr::null(), false, 0) };
        CFRelease(source);
        if image.is_null() { return Rgb::default(); }
        let (w, h) = (CGImageGetWidth(image), CGImageGetHeight(image));
        let mut data = vec![0u8; w * h * 4];
        let space = CGColorSpaceCreateDeviceRGB();
        let ctx = CGBitmapContextCreate(data.as_mut_ptr().cast(), w, h, 8, w * 4, space, 5);
        CGContextDrawImage(ctx, Area { at: Pair(0., 0.), size: Pair(w as f64, h as f64) }, image);
        for o in [space, ctx, image] { CFRelease(o.cast_const()); }
        Rgb { w, h, px: data.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect() }
    }
}

/// The page read as an app would be: what can be used or read of it, with places. `ALL`: also what is out of view.
const READER: &str = r#"((ALL) => { const W = innerWidth, H = innerHeight, out = [], seen = new Set();
const say = s => (s || '').replace(/\s+/g, ' ').trim().slice(0, 300);
// An emoji that is a picture in a field reads as one sign that stands for anything, as in Firefox.
const pictures = e => { const c = e.cloneNode(true); c.querySelectorAll('img').forEach(i => i.replaceWith('\uFFFC')); return c.textContent; };
const controls = 'a[href],button,select,summary,[onclick],[role=button],[role=tab],[role=menuitem],[role=option],[role=checkbox],[role=radio],[role=slider],[draggable=true],input[type=checkbox],input[type=radio],input[type=button],input[type=submit],input[type=range],input[type=color],input[type=file],label.swatch';
const fields = 'textarea,[contenteditable=true],[contenteditable=""],input:not([type=checkbox]):not([type=radio]):not([type=button]):not([type=submit]):not([type=range]):not([type=color]):not([type=file])';
for (const e of document.querySelectorAll('body *')) {
  if (/^(SCRIPT|STYLE|OPTION|BR)$/.test(e.tagName)) continue;
  const r = e.getBoundingClientRect(), joined = r.width < 2 && r.height > 4 && !e.children.length && e.textContent.trim().length === 1; if (r.width < 2 && !joined || r.height < 2 || !ALL && (r.bottom <= 0 || r.right <= 0 || r.top >= H || r.left >= W)) continue;
  const cs = getComputedStyle(e); if (cs.visibility === 'hidden' || cs.display === 'none' || +cs.opacity === 0) continue;
  const edit = e.matches(fields), own = say([...e.childNodes].filter(n => n.nodeType === 3).map(n => n.data).join(' ')), canvas = e.tagName === 'CANVAS';
  const icon = !edit && !canvas && (e.title || e.getAttribute('aria-label')) && r.width >= 8 && r.width <= 240 && r.height >= 8 && r.height <= 120 && !say(e.innerText) && !e.querySelector(controls + ',' + fields) && !e.closest(controls);
  const click = icon || e.matches(controls);
  if (!click && !edit && !own && !canvas) continue;
  if (!click && !edit && e.closest('button,a[href],[role=button]')) continue;
  const mx = Math.min(W - 1, Math.max(0, r.left + r.width / 2)), my = Math.min(H - 1, Math.max(0, r.top + r.height / 2)), top = document.elementFromPoint(mx, my);
  if (!ALL && !joined && top && top !== e && !e.contains(top) && !top.contains(e) && !(e.labels && [...e.labels].some(l => l.contains(top)))) continue;
  const label = e.getAttribute('aria-label') || (e.getAttribute('aria-labelledby') && document.getElementById(e.getAttribute('aria-labelledby'))?.innerText) || (e.labels && e.labels[0] && e.labels[0].innerText) || e.getAttribute('placeholder') || (/^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName) || canvas ? '' : e.innerText) || e.title || e.value || '';
  const role = e.getAttribute('role') || ({ A: 'link', BUTTON: 'button', SELECT: 'combobox', TEXTAREA: 'textarea', CANVAS: 'image', SUMMARY: 'button', H1: 'heading', H2: 'heading', H3: 'heading' })[e.tagName] || (e.tagName === 'INPUT' ? ({ checkbox: 'checkbox', radio: 'radio', range: 'slider', button: 'button', submit: 'button', color: 'colorwell' })[e.type] || 'textfield' : click ? 'button' : 'text');
  const value = e.tagName === 'SELECT' ? e.selectedOptions[0]?.text : /^(checkbox|radio)$/.test(e.type) ? (e.checked ? 'on' : 'off') : e.getAttribute('aria-pressed') === 'true' || e.getAttribute('aria-selected') === 'true' || e.getAttribute('aria-checked') === 'true' ? 'on' : e.isContentEditable ? (e.querySelector('img') ? pictures(e) : e.innerText) : /^(INPUT|TEXTAREA)$/.test(e.tagName) ? e.value : '';
  e.__key ??= 'k' + (window.__keys = (window.__keys || 0) + 1);
  const modal = e.closest('dialog[open],[role=dialog],[aria-modal=true]');
  out.push({ key: e.__key, role, name: say(label) || own, value: edit ? (value || '').slice(0, 5000) : say(value), click, edit, focused: document.activeElement === e, selected: e.getAttribute("aria-selected") === "true" || e.selected === true, enabled: !e.disabled, rect: [r.left, r.top, r.width, r.height], dialog: !!modal });
} return { title: document.title, url: location.href, all: out, more: document.scrollingElement.scrollHeight - H - scrollY > 4 }; })(false)"#;

struct Stage { page: Page, url: String, title: String, nodes: Vec<Node>, view: [f64; 4], more: bool }
impl Stage {
    fn list(v: &Value) -> Vec<Node> {
        let text = |n: &Value, k: &str| n[k].as_str().unwrap_or_default().to_string();
        v["all"].as_array().map(|a| a.iter().map(|n| Node {
            click: n["click"] == true, edit: n["edit"] == true, focused: n["focused"] == true, selected: n["selected"] == true, enabled: n["enabled"] == true, layer: (n["dialog"] == true).then_some("dialog"),
            rect: Some([0, 1, 2, 3].map(|i| n["rect"][i].as_f64().unwrap_or(0.))),
            ..Node::new(text(n, "key"), &text(n, "role"), &text(n, "name"), &text(n, "value"))
        }).collect()).unwrap_or_default()
    }
    fn at(&self, i: usize) -> Point { let [x, y, w, h] = self.nodes[i].rect.unwrap(); (x + w / 2., y + h / 2.) }
    fn click(&mut self, at: Point, button: &str, count: u8) {
        self.page.mouse("mouseMoved", at, "none", 0, 0);
        for n in 1..=count {
            self.page.mouse("mousePressed", at, button, if button == "right" { 2 } else { 1 }, n);
            self.page.mouse("mouseReleased", at, button, 0, n);
        }
    }
    fn of(&mut self, i: usize, code: &str) -> Value {
        let key = self.nodes[i].key.clone();
        self.page.js(&format!("(() => {{ const e = [...document.querySelectorAll('*')].find(e => e.__key === {}); if (!e) return null; {code} }})()", json!(key)))
    }
}
impl Desktop for Stage {
    fn can_play(&self) -> bool { true }
    fn hands(&mut self) -> Result<Box<dyn Hands>> { Ok(Box::new(Reach { page: Page::open(&self.url), film: Film::of(&self.url), view: self.view, down: None })) }
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { format!("Google Chrome — {}", self.title) }
    fn view(&self) -> Option<[f64; 4]> { Some(self.view) }
    fn bounds(&mut self) -> Option<[f64; 4]> { Some(self.view) }
    fn truncation(&self) -> Truncation { Truncation { loading: Some(false), below: usize::from(self.more), ..Default::default() } }
    fn read(&mut self) -> Result<Vec<Node>> {
        let v = self.page.js(READER);
        (self.title, self.more) = (v["title"].as_str().unwrap_or_default().into(), v["more"] == true);
        self.nodes = Self::list(&v);
        Ok(self.nodes.clone())
    }
    fn bring(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        let v = self.page.js(&READER.replace("})(false)", "})(true)"));
        let Some(n) = Self::list(&v).into_iter().filter(|n| want(n)).nth(nth) else { return Ok(None) };
        let there = self.page.js(&format!("(() => {{ const e = [...document.querySelectorAll('*')].find(e => e.__key === {}); e?.scrollIntoView({{block: 'center'}}); return !!e }})()", json!(n.key)));
        Ok(Some(there == true))
    }
    fn every(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> {
        let v = self.page.js(&READER.replace("})(false)", "})(true)"));
        Ok((Self::list(&v).into_iter().filter(|n| want(n)).take(most).collect(), true))
    }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        match op {
            Op::Click => { let at = self.at(i.unwrap()); self.click(at, "left", 1) }
            Op::Focus => { self.of(i.unwrap(), "e.focus()"); }
            Op::Fill(t) => {
                let i = i.unwrap();
                let set = format!("if (e.tagName === 'SELECT') {{ const o = [...e.options].find(o => o.text.trim().toLowerCase() === {0}.toLowerCase() || o.value === {0}); if (o) {{ e.value = o.value; e.dispatchEvent(new Event('input', {{bubbles:true}})); e.dispatchEvent(new Event('change', {{bubbles:true}})); }} return true }} e.focus(); if (e.isContentEditable || !/^(date|time|number|month|color|range)$/.test(e.type)) {{ if (e.select) e.select(); else getSelection().selectAllChildren(e); return false }} Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, {0}); e.dispatchEvent(new Event('input', {{bubbles:true}})); e.dispatchEvent(new Event('change', {{bubbles:true}})); return true", json!(t));
                if self.of(i, &set) == false {
                    if t.is_empty() { self.page.key("backspace", true, 0); self.page.key("backspace", false, 0); } else { self.page.call("Input.insertText", json!({"text": t})); }
                }
            }
            Op::Type(t) => {
                if let Some(i) = i { self.of(i, "e.focus()"); }
                for (n, part) in t.split('\n').enumerate() {
                    if n > 0 { self.page.key("enter", true, 0); self.page.key("enter", false, 0); }
                    if !part.is_empty() { for c in part.chars() { self.page.key(&(if c == ' ' { "space".into() } else { c.to_string() }), true, 0); self.page.key(&(if c == ' ' { "space".into() } else { c.to_string() }), false, 0); } }
                }
            }
            Op::Key(k) => {
                let parts: Vec<String> = k.to_lowercase().split('+').map(|p| p.trim().to_string()).collect();
                let flag = |p: &str| match p { "alt" | "option" => 1, "ctrl" | "control" => 2, "cmd" | "meta" | "command" => 4, "shift" => 8, _ => 0 };
                let all = parts.iter().map(|p| flag(p)).sum();
                let last = parts.last().unwrap().clone();
                // This browser has no window: a closed tab is an empty one here.
                if all == 4 && last == "w" { eprintln!("CLOSED the tab"); self.page.js("location.href = 'about:blank'"); return Ok(()); }
                self.page.key(&last, true, all);
                self.page.key(&last, false, all);
            }
            Op::Scroll(n) => { let at = i.map_or((self.view[2] / 2., self.view[3] / 2.), |i| self.at(i)); self.page.call("Input.dispatchMouseEvent", json!({"type": "mouseWheel", "x": at.0, "y": at.1, "deltaX": 0, "deltaY": pages(*n) * self.view[3] * 0.8})); }
        }
        Ok(())
    }
    fn open(&mut self, name: &str) -> Result<()> { Err(format!("{name} is not on this computer")) }
    fn open_url(&mut self, _: &str, _: Option<&str>) -> Result<()> { Err("This test has no web".into()) }
    fn has_app(&self, _: &str) -> bool { false }
    fn pictured(&mut self) -> bool { true }
    fn capture(&mut self, _: bool) -> Result<Shot> {
        let (jpeg, img) = self.page.picture();
        Ok(Shot { size: (img.w as u32, img.h as u32), jpeg, rect: self.view, thumb: img.thumb(), taken: Some(Instant::now()), whole: Some(img.into()) })
    }
    fn capture_rgb(&mut self) -> Result<(Rgb, [f64; 4])> { Ok((self.page.picture().1, self.view)) }
    fn own_mouse(&self) -> Option<bool> { Some(true) }
    fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> { self.click((x, y), "left", 1); Ok(()) }
    fn gesture(&mut self, kind: Gesture, from: Point, to: Option<Point>, _: &dyn Gate) -> Result<()> {
        match kind {
            Gesture::DoubleClick => self.click(from, "left", 2),
            Gesture::RightClick => self.click(from, "right", 1),
            Gesture::Drag => {
                let to = to.unwrap();
                self.page.mouse_done("mouseMoved", from, "none", 0, 0);
                self.page.mouse_done("mousePressed", from, "left", 1, 1);
                for k in 1..=12 { let k = k as f64 / 12.; self.page.mouse_done("mouseMoved", (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k), "left", 1, 0); std::thread::sleep(Duration::from_millis(12)); }
                self.page.mouse_done("mouseReleased", to, "left", 0, 1);
            }
            _ => self.page.mouse("mouseMoved", from, "none", 0, 0),
        }
        Ok(())
    }
}

/// Pictures as they are drawn: the browser sends each new one by itself.
struct Film { last: std::sync::Arc<std::sync::Mutex<(u64, Rgb)>>, over: std::sync::Arc<std::sync::atomic::AtomicBool> }
impl Film {
    fn of(url: &str) -> Self {
        let (last, over) = (std::sync::Arc::new(std::sync::Mutex::new((0, Rgb::default()))), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let (to, end) = (last.clone(), over.clone());
        let mut page = Page::open(url);
        // The first one is asked for: nothing may be moving.
        to.lock().unwrap().1 = page.picture().1;
        page.send("Page.startScreencast", json!({"format": if exact() { "png" } else { "jpeg" }, "quality": 85, "everyNthFrame": 1}));
        if let MaybeTlsStream::Plain(s) = page.ws.get_mut() { s.set_read_timeout(Some(Duration::from_millis(300))).unwrap(); }
        std::thread::spawn(move || while !end.load(std::sync::atomic::Ordering::SeqCst) {
            let t = match page.ws.read() { Ok(Message::Text(t)) => t, Ok(_) => continue, Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue, Err(_) => return };
            let v: Value = serde_json::from_str(&t).unwrap();
            if v["method"] != "Page.screencastFrame" { continue; }
            page.send("Page.screencastFrameAck", json!({"sessionId": v["params"]["sessionId"]}));
            let img = decode(&unbase64(v["params"]["data"].as_str().unwrap_or_default()));
            let mut l = to.lock().unwrap();
            *l = (l.0 + 1, img);
        });
        Self { last, over }
    }
}
impl Drop for Film { fn drop(&mut self) { self.over.store(true, std::sync::atomic::Ordering::SeqCst); } }

/// The hands for live control, on a connection of their own.
struct Reach { page: Page, film: Film, view: [f64; 4], down: Option<bool> }
impl Hands for Reach {
    fn place(&self) -> [f64; 4] { self.view }
    fn frame(&mut self, most: usize) -> Result<Rgb> { Ok(self.film.last.lock().unwrap().1.clone().fit(most)) }
    fn key(&mut self, key: &str, down: bool) -> Result<()> { self.page.key(key, down, 0); Ok(()) }
    fn mouse(&mut self, what: crate::platform::Mouse, right: bool, at: Point) -> Result<()> {
        use crate::platform::Mouse::*;
        let (button, bits) = if right { ("right", 2) } else { ("left", 1) };
        match what {
            Move => self.page.mouse("mouseMoved", at, "none", 0, 0),
            Drag => self.page.mouse("mouseMoved", at, button, bits, 0),
            Down => { self.down = Some(right); self.page.mouse("mousePressed", at, button, bits, 1) }
            Up => { self.down = None; self.page.mouse("mouseReleased", at, button, 0, 1) }
        }
        Ok(())
    }
    fn turn(&mut self, dx: i32, dy: i32) -> Result<()> {
        self.page.send("Runtime.evaluate", json!({"expression": format!("(document.pointerLockElement || document.body).dispatchEvent(new MouseEvent('mousemove', {{bubbles: true, movementX: {dx}, movementY: {dy}}}))")}));
        Ok(())
    }
    fn wheel(&mut self, n: i32) -> Result<()> { self.page.send("Input.dispatchMouseEvent", json!({"type": "mouseWheel", "x": self.view[2] / 2., "y": self.view[3] / 2., "deltaX": 0, "deltaY": n * 100})); Ok(()) }
    fn free(&mut self) -> Result<()> { Ok(()) }
}

struct Browser { child: std::process::Child, port: String, profile: std::path::PathBuf }
impl Browser {
    fn start(size: (u32, u32)) -> Self {
        let profile = std::env::temp_dir().join(format!("openfall-stage-{}", std::process::id()));
        let mut child = std::process::Command::new(std::env::var("STAGE_BROWSER").expect("STAGE_BROWSER"))
            .args(["--remote-debugging-port=0", "--use-mock-keychain", "--password-store=basic", "--hide-scrollbars", "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--allow-file-access-from-files", "--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"])
            .arg(format!("--user-data-dir={}", profile.display())).arg(format!("--window-size={},{}", size.0, size.1)).arg("about:blank")
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        let mut lines = std::io::BufReader::new(child.stderr.take().unwrap()).lines();
        let port = loop { let l = lines.next().unwrap().unwrap(); if let Some((_, p)) = l.split_once("ws://127.0.0.1:") { break p.split('/').next().unwrap().to_string(); } };
        std::thread::spawn(move || lines.for_each(drop));
        Self { child, port, profile }
    }
    fn open(&self, url: &str) -> String {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", self.port)).unwrap();
        let url: String = url.bytes().map(|b| if b.is_ascii_alphanumeric() || b"/:.-_".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        write!(s, "PUT /json/new?{url} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", self.port).unwrap();
        // It keeps the line open after its answer: read as much as it says there is.
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut from = std::io::BufReader::new(s);
        let mut long = 0;
        loop {
            let mut line = String::new();
            from.read_line(&mut line).unwrap();
            if let Some(n) = line.to_lowercase().strip_prefix("content-length:") { long = n.trim().parse().unwrap(); }
            if line.trim().is_empty() { break; }
        }
        let mut body = vec![0; long];
        from.read_exact(&mut body).unwrap();
        let v: Value = serde_json::from_slice(&body).unwrap();
        v["webSocketDebuggerUrl"].as_str().unwrap().into()
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        std::thread::sleep(Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

/// Ends the task when its time is over. What had to be approved is noted, and allowed: the pages are ours.
/// A task that goes on, as "keep replying" does, ends when what is checked has held for some seconds.
/// What is said meanwhile comes from STAGE_SAYS: "25:close the game|30:thanks".
struct Until(Instant, std::cell::RefCell<Vec<String>>, Option<std::cell::RefCell<Holds>>, Instant, std::cell::RefCell<Vec<(f64, String)>>);
impl Until { fn due(&self) -> usize { let t = self.3.elapsed().as_secs_f64(); self.4.borrow().iter().take_while(|s| s.0 <= t).count() } }
struct Holds { page: Page, check: String, secs: f64, looked: Instant, since: Option<Instant> }
impl Gate for Until {
    fn check(&self) -> Result<()> {
        if Instant::now() > self.0 { return Err("Stopped: the time of the test is over".into()); }
        let Some(mut h) = self.2.as_ref().and_then(|h| h.try_borrow_mut().ok()).filter(|h| h.looked.elapsed() > Duration::from_millis(700)) else { return Ok(()) };
        h.looked = Instant::now();
        let code = h.check.clone();
        if h.page.js(&code) != true { h.since = None; return Ok(()); }
        if h.since.get_or_insert_with(Instant::now).elapsed().as_secs_f64() >= h.secs { Err("Stopped: what was checked came true and stayed so".into()) } else { Ok(()) }
    }
    fn ask(&self, title: &str, detail: &str) -> Result<()> { self.1.borrow_mut().push(format!("{title} {}", detail.replace('\n', " "))); Ok(()) }
    fn waiting(&self) -> bool { self.due() > 0 }
    fn murmur(&self) -> bool { self.due() > 0 }
    fn added(&self) -> Vec<String> { let n = self.due(); let all: Vec<String> = self.4.borrow_mut().drain(..n).map(|s| s.1).collect(); for s in &all { eprintln!("[{:.1} s] SAID: {s}", self.3.elapsed().as_secs_f64()); } all }
}

struct Turns<'a>(&'a mut dyn crate::providers::Model, usize, Vec<f64>);
impl crate::providers::Model for Turns<'_> {
    fn label(&self) -> String { self.0.label() }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        // STAGE_TURNS: after so many replies it is over, so that a test costs no more than that.
        if std::env::var("STAGE_TURNS").ok().and_then(|n| n.parse().ok()).is_some_and(|n: usize| self.1 >= n) { on("done \"enough\"\n"); return Ok("done \"enough\"".into()); }
        self.1 += 1;
        let t = Instant::now();
        let r = self.0.turn(user, gate, on);
        self.2.push(t.elapsed().as_secs_f64());
        if std::env::var("OPENFALL_TRACE").as_deref() == Ok("prompt") { eprintln!("REPLY {:.2} s:\n{}\n", self.2.last().unwrap(), r.as_deref().unwrap_or("error")); }
        r
    }
    fn careful(&mut self, on: bool) { self.0.careful(on) }
    fn ponder(&mut self, on: bool) { self.0.ponder(on) }
    fn thinks(&self) -> bool { std::env::var("STAGE_THINKS").map_or(self.0.thinks(), |v| v == "1") }
    fn truncated(&self) -> bool { self.0.truncated() }
    fn fresh(&mut self) -> Result<bool> { self.0.fresh() }
    fn holds(&self) -> usize { self.0.holds() }
    fn sees(&self) -> bool { self.0.sees() }
    fn see(&mut self, shot: &Shot) -> bool { self.0.see(shot) }
}

/// Instead of a model: the page itself says what a perfect player would do, after the time that a reply
/// takes. That shows what the hands can do, at no cost, from as many places as wanted.
struct Oracle { page: Page, code: String, takes: f64 }
impl crate::providers::Model for Oracle {
    fn label(&self) -> String { "oracle".into() }
    fn turn(&mut self, prompt: &str, gate: &dyn Gate, on: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        let says = self.page.js(&format!("(window.__onway = {}, {})", prompt.contains("(On the way."), self.code)).as_str().unwrap_or("wait 0.3").to_string();
        gate.sleep(Duration::from_secs_f64(self.takes))?;
        on(&says);
        Ok(says)
    }
    fn sees(&self) -> bool { true }
    fn see(&mut self, _: &Shot) -> bool { true }
}

/// A browser without a window never holds the pointer for a game. This says that it does.
const HOLDS_POINTER: &str = r#"(() => { let held = null;
  const tell = () => setTimeout(() => document.dispatchEvent(new Event('pointerlockchange')), 0);
  Object.defineProperty(Document.prototype, 'pointerLockElement', { get: () => held, configurable: true });
  Element.prototype.requestPointerLock = function () { held = this; tell(); return Promise.resolve(); };
  Document.prototype.exitPointerLock = () => { if (held) { held = null; tell(); } };
  addEventListener('keydown', e => { if (e.key === 'Escape') document.exitPointerLock(); }, true);
})()"#;

/// Replies that a model gave another time: how they are carried out is seen without asking it again.
struct Replay(Vec<String>);
impl crate::providers::Model for Replay {
    fn label(&self) -> String { "replay".into() }
    fn sees(&self) -> bool { true }
    fn see(&mut self, _: &crate::capture::shot::Shot) -> bool { true }
    fn turn(&mut self, _: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        let reply = if self.0.is_empty() { "done \"replayed\"\n".into() } else { self.0.remove(0) + "\n" };
        for line in reply.split_inclusive('\n') { if !on_text(line) { break; } }
        Ok(reply)
    }
}

#[test]
#[ignore = "talks to a real model, in a headless test browser"]
fn stage() {
    let var = |k: &str| std::env::var(k).ok();
    let browser = Browser::start(var("STAGE_SIZE").and_then(|s| { let (w, h) = s.split_once('x')?; Some((w.parse().ok()?, h.parse().ok()?)) }).unwrap_or((960, 700)));
    let url = browser.open("about:blank");
    let mut page = Page::open(&url);
    page.call("Page.enable", json!({}));
    page.call("Page.addScriptToEvaluateOnNewDocument", json!({"source": HOLDS_POINTER}));
    page.call("Page.navigate", json!({"url": var("STAGE_PAGE").expect("STAGE_PAGE")}));
    std::thread::sleep(Duration::from_millis(900));
    // A page from the web takes longer: until something is to be seen on it.
    let empty = |img: &Rgb| img.px.chunks_exact(3).step_by(37).filter(|p| p[..] != img.px[..3]).count() < 40;
    for _ in 0..40 {
        if page.js("document.readyState") == "complete" && !empty(&page.picture().1) { break; }
        std::thread::sleep(Duration::from_millis(200));
    }
    let size = page.js("[innerWidth, innerHeight]");
    let view = [0., 0., size[0].as_f64().unwrap(), size[1].as_f64().unwrap()];
    if var("STAGE_SPEED").is_some() {
        let t = Instant::now();
        for _ in 0..30 { page.picture(); }
        println!("STAGE a picture takes {:.1} ms", t.elapsed().as_secs_f64() / 0.03);
        if let Some(p) = var("STAGE_SHOT") { std::fs::write(p, page.picture().0).unwrap(); }
        let film = Film::of(&url);
        page.key("space", true, 0);
        page.key("space", false, 0);
        std::thread::sleep(Duration::from_secs(1));
        let n = film.last.lock().unwrap().0;
        std::thread::sleep(Duration::from_secs(3));
        println!("STAGE {:.1} pictures a second", (film.last.lock().unwrap().0 - n) as f64 / 3.);
        return;
    }
    let secs = var("STAGE_SECS").and_then(|s| s.parse().ok()).unwrap_or(60.);
    if let Some(source) = var("STAGE_PROGRAM") {
        // Without a model: only this program, to see what it does.
        let live = crate::engine::live::Live::start(Box::new(Reach { page: Page::open(&url), film: Film::of(&url), view, down: None }), vec![], true);
        live.writes(true);
        std::thread::sleep(Duration::from_millis(300));
        live.program("fixed", &source);
        std::thread::sleep(Duration::from_secs_f64(secs));
        let r = live.report();
        let state = page.js("JSON.stringify(window.__state ? window.__state() : null)");
        println!("STAGE {} pictures in {:.1} s, rounds {:?}, {:?}, {:?} {:?} {:?} | {}", r.frames, r.ran, r.rounds.iter().map(|r| (r * 10.).round() / 10.).collect::<Vec<_>>(), r.acts, r.fault, r.pilot, r.tells, clip(state.as_str().unwrap_or_default(), 300));
        if let Some(p) = var("STAGE_SHOT") { std::fs::write(p, page.picture().0).unwrap(); }
        if let Some(js) = var("STAGE_CHECK") { println!("JS: {}", page.js(&js)); }
        return;
    }
    let request = var("STAGE_REQUEST").unwrap_or("play this game".into());
    let mut s = Session::new(Box::new(Stage { page, url: url.clone(), title: String::new(), nodes: vec![], view, more: false }), false);
    s.user_request = request.clone();
    // STAGE_REPLAY: a file with replies, apart by lines of ----, instead of a model.
    let mut model: Box<dyn crate::providers::Model> = match var("STAGE_ORACLE") {
        _ if var("STAGE_REPLAY").is_some() => Box::new(Replay(std::fs::read_to_string(var("STAGE_REPLAY").unwrap()).unwrap().split("\n----\n").map(str::to_string).collect())),
        Some(code) => Box::new(Oracle { page: Page::open(&url), code, takes: var("STAGE_TAKES").and_then(|s| s.parse().ok()).unwrap_or(0.4) }),
        None => crate::providers::connect(&var("STAGE_MODEL").unwrap_or("openai".into()), &var("STAGE_NAME").unwrap_or_default(), &super::practice::rules(), &Allow).unwrap(),
    };
    let mut model = Turns(model.as_mut(), 0, vec![]);
    let holds = var("STAGE_UNTIL").and_then(|s| s.parse().ok()).zip(var("STAGE_CHECK")).map(|(secs, check)| std::cell::RefCell::new(Holds { page: Page::open(&url), check, secs, looked: Instant::now(), since: None }));
    let says = var("STAGE_SAYS").map(|s| s.split('|').filter_map(|p| p.split_once(':')).filter_map(|(at, what)| Some((at.trim().parse().ok()?, what.trim().to_string()))).collect::<Vec<(f64, String)>>()).unwrap_or_default();
    let gate = Until(Instant::now() + Duration::from_secs_f64(secs), Default::default(), holds, Instant::now(), says.into());
    let begun = Instant::now();
    let out = crate::agent::run(&mut s, &gate, &request, &mut model);
    let took = begun.elapsed().as_secs_f64();
    // What the last press set going has come to an end, as it will have for a person who looks.
    std::thread::sleep(Duration::from_millis(400));
    let mut end = Page::open(&url);
    let check = var("STAGE_CHECK").map(|c| end.js(&c));
    let state = end.js("JSON.stringify(window.__state ? window.__state() : null)");
    if let Some(p) = var("STAGE_SHOT") { std::fs::write(p, end.picture().0).unwrap(); }
    println!("STAGE {} {took:.1} s, {} turns of {:.2} s, {} approvals | {request} | {}{} | {}", match &check { Some(v) if *v == true => "RIGHT", Some(_) => "WRONG", None => "-" }, model.1,
        model.2.iter().sum::<f64>() / model.2.len().max(1) as f64, gate.1.borrow().len(), if s.tick { "(tick) " } else { "" }, out.map(|o| o.message).unwrap_or_else(|e| format!("ERR {e}")), clip(state.as_str().unwrap_or_default(), var("STAGE_LONG").map_or(400, |_| 4000)));
    for a in gate.1.borrow().iter() { println!("STAGE asked: {a}"); }
}
