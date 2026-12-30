//! macOS: Accessibility (AX) for reading and acting, CGEventPostToPid for keys,
//! text and scrolling. Pointer gestures require an exposed window.
use super::{pointer, Mouse, Point};
use crate::{
    engine::risk::Gesture, engine::session::Gate,
    platform::keys::{self, Key},
    engine::session::{Desktop, Node, Op, Result, Truncation, NO_BACKGROUND},
    capture::shot::{jpeg_size, mask, Rgb, SecureFields, Shot, Thumb},
};
use accessibility_sys::*;
use core_foundation::{
    array::CFArray,
    base::{CFHash, CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::CFDictionary,
    number::CFNumber,
    string::CFString,
};
use std::{
    ffi::c_void,
    process::Command,
    ptr,
    thread,
    time::{Duration, Instant},
};

/// May this program see the screen? Asking this shows nothing.
pub(crate) fn screen_allowed() -> bool { unsafe { CGPreflightScreenCaptureAccess() } }
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventKeyboardSetUnicodeString(event: *mut c_void, len: usize, chars: *const u16);
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventPostToPid(pid: i32, event: *mut c_void);
    fn CGEventCreateScrollWheelEvent(source: *const c_void, units: u32, count: u32, wheel1: i32, ...) -> *mut c_void;
    fn CGEventSetLocation(event: *mut c_void, point: CGPoint);
    fn CGEventSourceSecondsSinceLastEventType(state: u32, kind: u32) -> f64;
    fn CGEventSourceButtonState(state: u32, button: u32) -> bool;
    fn CGWindowListCopyWindowInfo(option: u32, relative: u32) -> CFTypeRef;
    fn CGEventCreateMouseEvent(source: *const c_void, kind: u32, point: CGPoint, button: u32) -> *mut c_void;
    fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: *mut c_void);
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *mut c_void) -> CGPoint;
    fn CGWarpMouseCursorPosition(point: CGPoint) -> i32;
    fn CGAssociateMouseAndMouseCursorPosition(connected: bool) -> i32;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGImageGetWidth(image: *const c_void) -> usize;
    fn CGImageGetHeight(image: *const c_void) -> usize;
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: *const c_void, info: u32) -> *mut c_void;
    fn CGContextDrawImage(ctx: *mut c_void, rect: CGRect, image: *const c_void);
    fn CGContextSetInterpolationQuality(ctx: *mut c_void, quality: i32);
    fn CFRelease(cf: *const c_void);
}
#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, key: *const c_void) -> *const c_void;
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        code: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        max: usize,
        len: *mut usize,
        out: *mut u16,
    ) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
}
extern "C" {
    fn dlsym(handle: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
    fn pthread_main_np() -> i32;
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

pub fn doctor() -> Result<String> {
    if unsafe { AXIsProcessTrusted() } {
        Ok("Accessibility: allowed".into())
    } else {
        Err("Accessibility is off for the app that launched Openfall. Allow it in System Settings → Privacy & Security → Accessibility, then restart.".into())
    }
}

/// On-screen windows front to back: (pid, owner name).
struct Win {
    pid: i32,
    name: String,
    /// Only told where Openfall may record the screen.
    title: String,
    layer: i64,
    number: u32,
    /// Global top-left points: x, y, w, h.
    rect: [f64; 4],
}
/// On-screen windows front to back, every layer.
fn window_list() -> Vec<Win> { windows_of(1 | 16) }
fn windows_of(option: u32) -> Vec<Win> {
    let raw = unsafe { CGWindowListCopyWindowInfo(option, 0) };
    if raw.is_null() {
        return vec![];
    }
    let list: CFArray<CFType> = unsafe { CFArray::wrap_under_create_rule(raw as _) };
    let k_pid = CFString::from_static_string("kCGWindowOwnerPID");
    let k_layer = CFString::from_static_string("kCGWindowLayer");
    let k_name = CFString::from_static_string("kCGWindowOwnerName");
    let k_title = CFString::from_static_string("kCGWindowName");
    let k_number = CFString::from_static_string("kCGWindowNumber");
    let k_bounds = CFString::from_static_string("kCGWindowBounds");
    let mut out = vec![];
    for item in list.iter() {
        let Some(dict) = item.downcast::<CFDictionary>() else { continue };
        let dict: CFDictionary<CFString, CFType> = unsafe { CFDictionary::wrap_under_get_rule(dict.as_concrete_TypeRef()) };
        let num = |d: &CFDictionary<CFString, CFType>, k: &CFString| d.find(k).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_f64());
        let Some(pid) = num(&dict, &k_pid) else { continue };
        let words = |k: &CFString| dict.find(k).and_then(|v| v.downcast::<CFString>()).map(|s| s.to_string()).unwrap_or_default();
        let (name, title) = (words(&k_name), words(&k_title));
        let rect = dict
            .find(&k_bounds)
            .and_then(|v| v.downcast::<CFDictionary>())
            .map(|b| {
                let b: CFDictionary<CFString, CFType> = unsafe { CFDictionary::wrap_under_get_rule(b.as_concrete_TypeRef()) };
                ["X", "Y", "Width", "Height"].map(|k| num(&b, &CFString::from_static_string(k)).unwrap_or(0.))
            })
            .unwrap_or_default();
        out.push(Win {
            pid: pid as i32,
            name,
            title,
            layer: num(&dict, &k_layer).unwrap_or(0.) as i64,
            number: num(&dict, &k_number).unwrap_or(0.) as u32,
            rect,
        });
    }
    out
}
type RecordingEntry = (u32, i32, String, String, [f64; 4], bool, bool);

#[derive(Default)]
struct RecordingRules {
    rules: crate::keep_out::Rules,
    cache: std::collections::HashMap<(u32, i32, String, String, bool, bool), &'static str>,
}

impl RecordingRules {
    fn inspect(&mut self, parent: i32, rules: crate::keep_out::Rules, entries: Vec<RecordingEntry>,
               browser: impl Fn(&str) -> bool, site: impl Fn(i32, [f64; 4], &str) -> Option<String>) -> Vec<(u32, &'static str, i32)> {
        let mut previous = std::mem::take(&mut self.cache);
        if rules != self.rules { previous.clear(); }
        self.rules = rules;
        entries.into_iter().map(|(id, pid, name, title, rect, shared, normal)| {
            let key = (id, pid, name, title, shared, normal);
            let decision = previous.remove(&key).unwrap_or_else(|| {
                if pid == parent || self.rules.app(&key.2).is_err() || !shared || crate::engine::session::place::private_words(&key.3) {
                    "blocked"
                } else if normal && self.rules.sites() && browser(&key.2) {
                    match site(pid, rect, &key.3) {
                        Some(url) if self.rules.url(&url).is_ok() => "allowed",
                        Some(_) => "blocked",
                        None => "unavailable",
                    }
                } else { "allowed" }
            });
            if decision != "unavailable" { self.cache.insert(key, decision); }
            (id, decision, pid)
        }).collect()
    }
}

/// Each line includes apps without windows so the filter covers their first window too.
pub(crate) fn recording_windows() -> std::result::Result<(), String> {
    use std::io::Write;
    let parent = unsafe { libc::getppid() };
    let mut policy = RecordingRules::default();
    for line in std::io::stdin().lines() {
        let entries = serde_json::from_str(&line.map_err(|_| "Recording ended")?).map_err(|_| "Invalid window list")?;
        let decisions = policy.inspect(parent, crate::keep_out::current(), entries, super::is_browser, tree::recording_site);
        let mut out = std::io::stdout().lock();
        if serde_json::to_writer(&mut out, &decisions).is_err() || writeln!(out).and_then(|()| out.flush()).is_err() { break; }
    }
    Ok(())
}

#[test]
fn recording_rechecks_changed_tabs_and_retries_unknowns() {
    let mut policy = RecordingRules::default();
    let calls = std::cell::Cell::new(0);
    let mut check = |rules: &str, title: &str, url: Option<&str>| {
        let entries = vec![(1, 2, "Leaf".into(), title.into(), [0.; 4], true, true)];
        policy.inspect(3, crate::keep_out::Rules::parse(rules), entries, |_| true, |_, _, _| {
            calls.set(calls.get()+1);
            url.map(str::to_owned)
        })[0].1
    };
    assert_eq!(check("", "First", None), "allowed");
    assert_eq!(check("Leaf", "First", None), "blocked");
    assert_eq!(check("vault.example", "Private window", None), "blocked");
    assert_eq!(calls.get(), 0);
    assert_eq!(check("vault.example", "First", None), "unavailable");
    assert_eq!(check("vault.example", "First", Some("https://paper.example")), "allowed");
    assert_eq!(check("vault.example", "First", None), "allowed");
    assert_eq!(calls.get(), 2);
    assert_eq!(check("vault.example", "Next", Some("https://vault.example")), "blocked");
}

/// On-screen app windows front to back: (pid, owner name).
fn windows() -> Vec<(i32, String)> {
    window_list().into_iter().filter(|w| w.layer == 0).map(|w| (w.pid, w.name)).collect()
}
/// Bring the app with this process id to the front.
pub fn activate_pid(pid: i32) {
    if let Some(app) = Element::app(pid) {
        app.set("AXFrontmost", &core_foundation::boolean::CFBoolean::true_value().as_CFType());
    }
}
/// Whether the app named `name` has a normal window on screen.
pub fn has_window(name: &str) -> bool {
    let want = name.trim().to_lowercase();
    window_list().into_iter().any(|w| w.layer == 0 && w.rect[2] > 1. && w.rect[3] > 1. && w.name.to_lowercase() == want)
}
fn contains(r: &[f64; 4], x: f64, y: f64) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}
fn everywhere() -> Option<Element> {
    let raw = unsafe { AXUIElementCreateSystemWide() };
    (!raw.is_null()).then(|| Element(unsafe { CFType::wrap_under_create_rule(raw.cast()) }))
}
fn frontmost() -> Option<i32> {
    Element::from(everywhere()?.get("AXFocusedApplication")?)?.pid()
}
/// Windows a real click goes through: Openfall's own, and the Dock's invisible
/// full-screen layer (the Dock bar itself is a small window and still counts).
fn passes_clicks(w: &Win) -> bool {
    // The pointer and its drawings let clicks through; the bar and its windows take them.
    (is_openfall(&w.name) && w.layer >= 1000) || (w.name == "Dock" && w.rect[0] <= 0. && w.rect[1] <= 0. && w.rect[2] >= 800. && w.rect[3] >= 600.)
}
#[test]
fn what_flies_over_the_screen_takes_no_click_and_the_island_does() {
    let shown = |name: &str, layer, rect| passes_clicks(&Win { pid: 1, name: name.into(), title: String::new(), layer, number: 1, rect });
    // The bird on its way and the pointer, high above; the island, its replies and its window.
    assert!(shown("Openfall", 1000, [300., 0., 700., 200.]) && shown("openfall-overlay", 1000, [0., 0., 1512., 982.]));
    assert!(!shown("Openfall", 25, [716., 6., 80., 36.]) && !shown("Openfall", 0, [486., 190., 540., 600.]));
    assert!(shown("Dock", 20, [0., 0., 1512., 982.]) && !shown("Dock", 20, [400., 900., 700., 80.]) && !shown("Notes", 1000, [0., 0., 900., 700.]));
}
/// Would a click of the real pointer at this point go to this app?
fn on_top_of(pid: i32, number: u32, at: Point) -> bool {
    covered_by(pid, number, at).is_none()
}
/// The app whose window would get that click instead, by its name.
fn covered_by(pid: i32, number: u32, at: Point) -> Option<String> {
    let shared = crate::engine::acting_lock::shared();
    let all = window_list();
    let over = all.iter().find(|w| in_the_way(w) && contains(&w.rect, at.0, at.1)).map(|w| (w.name.clone(), w.layer, is_openfall(&w.name)));
    if reaches(all, pid, number, at, shared) { return None; }
    let (name, layer, own) = over.unwrap_or_default();
    // Notifications and the like have windows far larger than what they show: the empty part takes no click. The
    // system says what a click there would meet.
    if layer > 0 && !own && everywhere().and_then(|e| e.under(at.0, at.1)).and_then(|e| e.pid()) == Some(pid)
        && reaches(window_list().into_iter().filter(|w| w.layer <= 0 || is_openfall(&w.name)).collect(), pid, number, at, shared) { return None; }
    Some(name)
}
fn covered(name: &str) -> String {
    if name.is_empty() { "Another window covers that point".into() } else { format!("Another window covers that point: one of {}", name.chars().filter(|c| !c.is_control()).take(40).collect::<String>()) }
}
fn in_the_way(w: &Win) -> bool { w.layer >= 0 && (w.layer < 25 || is_openfall(&w.name)) && !passes_clicks(w) && w.rect[2] > 1. }
fn reaches(windows: Vec<Win>, pid: i32, number: u32, (x, y): Point, shared: bool) -> bool {
    windows.into_iter()
        .filter(in_the_way)
        .find(|w| contains(&w.rect, x, y))
        .is_some_and(|w| w.pid == pid && (!shared || w.number == number))
}
fn is_openfall(name: &str) -> bool {
    name.to_lowercase().starts_with("openfall")
}

#[derive(Default)]
pub struct Native {
    changes: Option<changes::Changes>,
    modifiers: u64,
    pub(super) bound: Option<super::Identity>,
    secure: SecureFields,
    app: Option<Element>,
    pid: i32,
    name: String,
    window: String,
    handles: Vec<(Element, bool)>,
    active_tab: Option<Element>,
    /// Apps whose web accessibility this session switched on.
    flipped: Vec<i32>,
    web_wait: Option<Instant>,
    trunc: Truncation,
    /// What of the window its page was seen through: left, top, right, bottom.
    page: Option<[f64; 4]>,
    /// Built on an engine known to take Openfall's own mouse.
    takes_own_mouse: bool,
    /// One of those like Firefox. All others are like Chrome.
    gecko: bool,
    /// The windows, and the pages in them, that were given a press so that they take our pointer.
    knocked: Vec<(u32, String)>,
    /// Use the person's pointer for the next gesture.
    lent: bool,
    /// See `Desktop::soft_breaks`.
    soft: bool,
    held_at: Option<Point>,
    /// A window that always sits this far from where its app says (see `still_window`).
    odd: std::cell::Cell<Option<(u32, [i64; 2])>>,
    menus: Option<menus::Menus>,
}

/// Process start time (microseconds) and executable path.
pub(super) fn proc_info(pid: i32) -> Result<(u64, std::path::PathBuf)> { process(pid).map(|(_, started, path)| (started, path)) }
/// Who started a process, when, and the program file it runs.
pub(super) fn running(pid: u32) -> Option<(u32, u64, std::path::PathBuf)> { process(pid as i32).ok() }
fn process(pid: i32) -> Result<(u32, u64, std::path::PathBuf)> {
    use std::os::unix::ffi::OsStrExt;
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let len = std::mem::size_of_val(&info) as i32;
    let mut path = [0u8; 4096];
    let n = unsafe {
        if libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, std::ptr::addr_of_mut!(info).cast(), len) != len {
            return Err("Cannot verify process start time".into());
        }
        libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32)
    };
    if n <= 0 {
        return Err("Cannot verify app path".into());
    }
    Ok((info.pbi_ppid, info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec, std::ffi::OsStr::from_bytes(&path[..n as usize]).into()))
}

impl Native {
    pub fn identity(&self) -> Result<super::Identity> {
        let win = self.front_window().filter(|w| w.number != 0).ok_or("No attached window")?;
        let ax = self.window().ok_or("No accessible window")?;
        let key = unsafe { CFHash(ax.0.as_CFTypeRef()) };
        let (started, executable) = proc_info(self.pid)?;
        crate::ui::show::track(win.rect);
        Ok(super::Identity::new(self.pid as u32, started, executable, format!("{}:{key}", win.number)))
    }

    fn attach_pid(&mut self, pid: i32, name: String) -> Result<()> { self.bind_pid(pid, name, true) }
    fn bind_pid(&mut self, pid: i32, name: String, restore: bool) -> Result<()> {
        let list = crate::keep_out::rules();
        if !name.is_empty() { list.app(&name)?; }
        // Its settings and its questions are for the person alone.
        if proc_info(pid).is_ok_and(|(_, path)| path.file_name().is_some_and(|f| is_openfall(&f.to_string_lossy()))) { return Err("Openfall does not operate its own windows. The person does that.".into()); }
        let app = Element::app(pid).ok_or("Cannot reach that app")?;
        unsafe { AXUIElementSetMessagingTimeout(app.raw(), 0.5) };
        web::restore_stale();
        if self.pid != pid {
            self.release_web();
        }
        let owner = app.string("AXTitle").filter(|s| !s.is_empty()).unwrap_or(name);
        list.app(&owner)?;
        self.name = owner;
        self.pid = pid;
        self.app = Some(app);
        self.secure = SecureFields::default();
        self.handles.clear();
        self.active_tab = None;
        self.trunc = Truncation::default();
        self.page = None;
        if list.sites() { list.document(&self.name, self.document_url())?; }
        self.enable_web();
        self.takes_own_mouse = web::own_mouse(pid);
        self.gecko = self.takes_own_mouse && web::gecko(pid);
        self.menus = Some(menus::Menus::begin(pid));
        if self.bind().is_ok() {
            // Whoever waits for another page looks at the title, long before anything is read.
            self.window = self.window().and_then(|w| w.string("AXTitle")).unwrap_or_default();
            return Ok(());
        }
        // Only window minimized: bring it back before giving up.
        if restore && self.unminimize() {
            let end = Instant::now() + Duration::from_millis(1200);
            while Instant::now() < end {
                thread::sleep(Duration::from_millis(80));
                if self.bind().is_ok() {
                    return Ok(());
                }
            }
        }
        self.bind()
    }
    /// The app the person is in, or the one right behind Openfall's own windows.
    fn in_use() -> Option<(i32, String)> {
        // Who started this program does not change while it runs, and to ask costs a program each.
        static OWN: std::sync::OnceLock<Vec<i32>> = std::sync::OnceLock::new();
        let (skip, wins) = (OWN.get_or_init(excluded), windows());
        let ok = |pid: i32| !skip.contains(&pid) && !wins.iter().any(|(p, n)| *p == pid && is_openfall(n));
        if let Some(pid) = frontmost().filter(|p| ok(*p)) {
            return Some((pid, wins.iter().find(|(p, _)| *p == pid).map(|w| w.1.clone()).unwrap_or_default()));
        }
        wins.iter().find(|(pid, n)| ok(*pid) && !n.is_empty() && n != "Window Server" && n != "Dock").cloned()
    }
    /// To the front with a program that is running, and on in it.
    fn go_to(&mut self, pid: i32, name: String) -> Result<()> {
        crate::keep_out::rules().app(&name)?;
        if crate::engine::acting_lock::shared() { return self.bind_pid(pid, name, false); }
        activate_pid(pid);
        let end = Instant::now() + Duration::from_millis(1500);
        while frontmost() != Some(pid) && Instant::now() < end {
            thread::sleep(Duration::from_millis(15));
        }
        self.attach_pid(pid, name)
    }
    fn find_app(name: &str) -> Option<(i32, String)> {
        let want = name.trim().to_lowercase();
        let all = windows();
        all.iter()
            .find(|(_, n)| n.to_lowercase() == want)
            .or_else(|| all.iter().find(|(_, n)| n.to_lowercase().contains(&want)))
            .cloned()
            // On another desktop: by its exact name only.
            .or_else(|| windows_of(16).into_iter().find(|w| w.layer == 0 && w.rect[2] > 1. && w.name.to_lowercase() == want).map(|w| (w.pid, w.name)))
    }
    fn window(&self) -> Option<Element> {
        let app = self.app.as_ref()?;
        ["AXFocusedWindow", "AXMainWindow"]
            .iter()
            .find_map(|k| app.get(k).and_then(Element::from))
            .or_else(|| {
                app.get("AXWindows")
                    .and_then(|v| v.downcast_into::<CFArray>())
                    .and_then(|a| a.iter().next().and_then(|v| Element::from(unsafe { CFType::wrap_under_get_rule(*v) })))
            })
    }
    fn on_top(&self, at: Point) -> bool {
        self.bound.as_ref().and_then(|id| id.place_id().2.parse().ok())
            .is_some_and(|number| on_top_of(self.pid, number, at))
    }

    fn uncovered(&self, at: Point) -> Result<()> {
        let number = self.bound.as_ref().and_then(|id| id.place_id().2.parse().ok()).ok_or("Attach first")?;
        covered_by(self.pid, number, at).map_or(Ok(()), |name| Err(covered(&name)))
    }

    fn raise_bound(&self) -> Result<()> {
        let id = self.bound.as_ref().ok_or("Attach first")?;
        Self::raise_window(self.pid, self.app.as_ref().ok_or("Missing app")?, id)
    }

    fn raise_window(pid: i32, app: &Element, id: &super::Identity) -> Result<()> {
        if proc_info(pid)?.0 != id.started { return Err("The app changed".into()); }
        let (_, key) = id.window.split_once(':').ok_or("Missing window identity")?;
        let window = app.elements("AXWindows").into_iter()
            .find(|w| unsafe { CFHash(w.0.as_CFTypeRef()) }.to_string() == key)
            .ok_or("The bound window is gone")?;
        window.act("AXRaise");
        window.set("AXMain", &CFBoolean::true_value().as_CFType());
        Ok(())
    }
    /// The attached app's front window as the window server knows it.
    fn front_window(&self) -> Option<Win> {
        let of_app = |all: Vec<Win>| -> Vec<Win> {
            all.into_iter().filter(|w| w.pid == self.pid && w.layer == 0 && w.rect[2] > 1. && w.rect[3] > 1.).collect()
        };
        let mut mine = of_app(window_list());
        let away = mine.is_empty();
        // The person went to another desktop or full-screen app: the window is still there.
        if away { mine = of_app(windows_of(16)); }
        // In full screen an app has several: a strip for its toolbar and the page itself.
        // The one meant is the one being read.
        // A minimized or hidden window is not one to work in; attaching brings it back first.
        if away && self.app.as_ref().is_some_and(|a| truth(&a.get("AXHidden"))) { return None; }
        let read = (away || mine.len() > 1).then(|| self.window()).flatten().and_then(|w| {
            if away && truth(&w.get("AXMinimized")) { return None; }
            w.rect()
        });
        if away && read.is_none() { return None; }
        let at = read.and_then(|r| closest(&mine.iter().map(|w| w.rect).collect::<Vec<_>>(), r)).unwrap_or(0);
        mine.into_iter().nth(at)
    }
    /// The front window once it holds still. While desktops change, or a window opens, it slides
    /// on screen but its controls are already reported at their final places: a point measured
    /// against the moving window would land beside its target.
    fn still_window(&self) -> Option<Win> {
        let home = self.window().and_then(|w| axvalue::<CGPoint>(&w.get("AXPosition"), kAXValueTypeCGPoint));
        let begun = Instant::now();
        let mut win = self.front_window()?;
        let mut held = Instant::now();
        loop {
            let Some(off) = home.as_ref().map(|h| [(win.rect[0] - h.x).round() as i64, (win.rect[1] - h.y).round() as i64]) else { return Some(win) };
            if at_home(off) || self.odd.get() == Some((win.number, off)) || begun.elapsed() > Duration::from_millis(1500) { return Some(win); }
            // Not moving, only drawn somewhat apart from where the app says: so it is every time.
            if held.elapsed() > Duration::from_millis(150) {
                self.odd.set(Some((win.number, off)));
                return Some(win);
            }
            thread::sleep(Duration::from_millis(12));
            let now = self.front_window()?;
            if now.rect != win.rect || now.number != win.number { held = Instant::now(); }
            win = now;
        }
    }
}
fn at_home([x, y]: [i64; 2]) -> bool { x.abs() <= 1 && y.abs() <= 1 }
/// Which rect covers most nearly the same area as `want`; the first one on a tie.
fn closest(rects: &[[f64; 4]], want: [f64; 4]) -> Option<usize> {
    let shared = |r: &[f64; 4]| {
        let w = (r[0] + r[2]).min(want[0] + want[2]) - r[0].max(want[0]);
        let h = (r[1] + r[3]).min(want[1] + want[3]) - r[1].max(want[1]);
        let both = w.max(0.) * h.max(0.);
        both / (r[2] * r[3] + want[2] * want[3] - both).max(1.)
    };
    let mut best = (0., None);
    for (i, r) in rects.iter().enumerate() {
        let s = shared(r);
        if s > best.0 { best = (s, Some(i)); }
    }
    best.1
}
#[cfg(test)]
mod tests {
    // Concurrent keyboard input source lookups can abort the test process.
    static LAYOUT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_full_screen_toolbar_strip_is_not_the_window() {
        let (strip, page) = ([0., 33., 1512., 68.], [0., 33., 1512., 949.]);
        assert_eq!(super::closest(&[strip, page], [0., 33., 1512., 949.]), Some(1));
        assert_eq!(super::closest(&[page, strip], [0., 33., 1512., 949.]), Some(0));
        assert_eq!(super::closest(&[page, page], page), Some(0), "the front one of two alike");
        assert_eq!(super::closest(&[strip], [0., 500., 10., 10.]), None);
    }

    #[test]
    fn short_app_names() {
        let apps = ["Google Chrome", "Chrome Remote Desktop Host", "Firefox", "Visual Studio Code"].map(String::from);
        assert_eq!(super::best_app("chrome", &apps).as_deref(), Some("Google Chrome"));
        assert_eq!(super::best_app("studio code", &apps).as_deref(), Some("Visual Studio Code"));
        assert_eq!(super::best_app("chro", &apps), None);
    }

    #[test]
    fn key_codes() {
        assert_eq!(super::us_code('a'), Some(0));
        assert_eq!(super::us_code('t'), Some(17));
        assert_eq!(super::us_code('l'), Some(37));
        assert_eq!(super::us_code('/'), Some(44));
        assert_eq!(super::us_code('\0'), None);
    }

    /// Letters come from the person's layout; on US layouts they match the table.
    #[test]
    fn layout_map_covers_letters() {
        let _guard = LAYOUT_LOCK.lock().unwrap();
        let Some(map) = super::layout_map() else { return };
        for c in 'a'..='z' {
            assert!(map.contains_key(&c), "{c} missing from the layout map");
        }
        let us = map.iter().all(|(c, code)| super::us_code(*c).is_none_or(|u| u == *code) || !c.is_ascii_alphanumeric());
        eprintln!("layout map: {} keys, US-like: {us}, a={:?} q={:?}", map.len(), map.get(&'a'), map.get(&'q'));
    }

    /// On AZERTY, "a" sits where US has "q": cmd+a must not become cmd+q.
    #[test]
    fn azerty_select_all_is_not_quit() {
        let _guard = LAYOUT_LOCK.lock().unwrap();
        #[link(name = "Carbon", kind = "framework")]
        extern "C" {
            fn TISCreateInputSourceList(properties: *const c_void, all: bool) -> *const c_void;
            static kTISPropertyInputSourceID: *const c_void;
        }
        use core_foundation::{array::CFArray, base::TCFType, dictionary::CFDictionary, string::CFString};
        use std::ffi::c_void;
        let key = unsafe { CFString::wrap_under_get_rule(kTISPropertyInputSourceID as _) };
        let filter = CFDictionary::from_CFType_pairs(&[(key, CFString::new("com.apple.keylayout.French"))]);
        let raw = unsafe { TISCreateInputSourceList(filter.as_concrete_TypeRef() as _, true) };
        if raw.is_null() {
            return;
        }
        let list: CFArray = unsafe { CFArray::wrap_under_create_rule(raw as _) };
        let Some(first) = list.get(0) else { return };
        let map = super::map_for(*first as *mut c_void).unwrap();
        assert_eq!(map.get(&'a'), Some(&12), "a is on the US q key");
        assert_eq!(map.get(&'q'), Some(&0));
        assert_eq!(map.get(&'z'), Some(&13));
        assert_ne!(map.get(&'a'), super::us_code('a').as_ref());
        eprintln!("AZERTY checked: a={:?}", map.get(&'a'));
    }

    /// The system converter turns a capture into what the engine needs.
    #[test]
    fn converts_a_capture_for_the_model_and_for_change_checks() {
        let dir = std::env::temp_dir().join(format!("openfall-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("in.png");
        let src = "/System/Library/Desktop Pictures/Mac Blue.heic";
        if !std::path::Path::new(src).exists() {
            return;
        }
        assert!(super::quiet("/usr/bin/sips", &["-s", "format", "png", "-Z", "1600", src, "--out", &png.to_string_lossy()]));
        let started = std::time::Instant::now();
        let shot = super::masked_capture(&png, [0., 0., 100., 100.], &[[0., 0., 100., 100.]]).unwrap();
        assert_eq!(super::jpeg_size(&shot.jpeg), Some(shot.size));
        assert!(shot.thumb.px.iter().all(|&v| v == 0));
        let (thumb, jpeg) = super::convert(&png, true).unwrap();
        let ms = started.elapsed().as_millis();
        let jpeg = jpeg.unwrap();
        let (w, h) = super::jpeg_size(&jpeg).unwrap();
        assert!(w.max(h) == 1280, "{w}x{h}");
        assert!(thumb.w.max(thumb.h) == 400 && thumb.px.len() == thumb.w * thumb.h);
        assert_eq!(thumb.diff(&thumb, None), 0.);
        assert!(!dir.join("in.bmp").exists() && !dir.join("in.jpg").exists(), "temporary files removed");
        eprintln!("convert: {ms} ms, jpeg {} KB", jpeg.len() / 1024);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod ax;
use ax::*;

mod rules;
mod tree;
mod web;
pub(crate) use web::release_for as release_apps;
mod focus;

pub(super) mod arrange;
mod layout;
pub use layout::*;

mod input;
mod menus;

mod capture;
mod changes;
mod hands;
mod glide;
use capture::*;

mod apps;
pub(super) mod files;
mod install;
mod resume;
mod settings;
mod shell;
#[cfg(test)]
pub(crate) use shell::run as run_line;
pub use apps::*;

mod apart;
pub use apart::start_apart;
mod landmarks;
mod desktop;

pub(crate) fn front_app() -> Option<String> {
    Native::in_use().map(|(_, name)| name)
}

#[test]
fn same_pid_cover_blocks_click() {
    let windows = || vec![2,1].into_iter().map(|number| Win { pid: 7, number, name: "Desk".into(), title: String::new(), layer: 0, rect: [0.,0.,90.,90.] }).collect();
    assert!(!reaches(windows(), 7, 1, (20.,20.), true));
    assert!(reaches(windows(), 7, 2, (20.,20.), true));
    assert!(reaches(windows(), 7, 1, (20.,20.), false));
}
