mod menu;
pub(crate) mod arrange;
pub(crate) mod portable;
use crate::engine::session::{Desktop, Node, Op, Result};
mod appmatch;
#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod screenshot;
pub(crate) mod setting;
pub(crate) mod install;
pub(crate) mod file_step;
pub(crate) mod command;
pub(crate) mod files;
#[cfg(not(target_os = "macos"))]
mod index;
pub(crate) mod pages;
pub(crate) mod rhythm;
#[cfg(any(windows, target_os = "linux", test))]
mod reading;
#[cfg(any(windows, target_os = "linux", target_os = "android", test))]
pub(crate) mod resume;
pub use appmatch::{exactly, folder_path, home_folder, is_browser, names_browser, no_app, pick_error, rank, the_browser, Pick};
#[cfg(not(windows))]
pub use appmatch::titled;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
// The rules of the other systems need none of their machines: they are tested on every one.
#[cfg(all(test, not(windows)))]
#[path = "windows/rules.rs"]
mod windows_rules;
#[cfg(all(test, not(target_os = "linux")))]
#[path = "linux/rules.rs"]
mod linux_rules;

/// Was this started by the bar of this very copy of the program, by way of its runner?
#[cfg(target_os = "android")]
pub(crate) fn from_the_bar() -> bool {
    android::from_app()
}

/// Was this started directly by the bar of this very copy of the program (live voice)?
#[cfg(target_os = "android")]
pub(crate) fn from_the_bar_direct() -> bool {
    android::from_app()
}

/// Was this started by the bar of this very copy of the program, by way of its runner?
#[cfg(not(target_os = "android"))]
pub(crate) fn from_the_bar() -> bool {
    let Ok(own) = std::env::current_exe().and_then(|p| p.canonicalize()) else { return false };
    let beside = |name: &str| own.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    // On the Mac the bar is a program of its own.
    let bar = if cfg!(target_os = "macos") { beside("OpenfallUI") } else { own.clone() };
    let mut child = std::process::id();
    [beside("openfall-runner"), bar].iter().all(|program| {
        let Some((parent, born, _)) = running(child) else { return false };
        let up = running(parent).filter(|(_, since, path)| *since <= born && path.canonicalize().is_ok_and(|p| p == *program));
        child = parent;
        up.is_some()
    })
}

/// Was this started directly by the bar of this very copy of the program (live voice)?
#[cfg(not(target_os = "android"))]
#[cfg_attr(not(feature = "live"), allow(dead_code))]
pub(crate) fn from_the_bar_direct() -> bool {
    let Ok(own) = std::env::current_exe().and_then(|p| p.canonicalize()) else { return false };
    let bar = if cfg!(target_os = "macos") {
        own.with_file_name(format!("OpenfallUI{}", std::env::consts::EXE_SUFFIX))
    } else {
        own
    };
    let Some((parent, born, _)) = running(std::process::id()) else { return false };
    running(parent).is_some_and(|(_, since, path)| since <= born && path.canonicalize().is_ok_and(|p| p == bar))
}
#[test]
fn a_test_was_not_started_by_the_bar() {
    let (parent, born, path) = running(std::process::id()).unwrap();
    assert_eq!(path.canonicalize().unwrap(), std::env::current_exe().unwrap().canonicalize().unwrap());
    let (_, since, _) = running(parent).unwrap();
    assert!(parent > 1 && since <= born && !from_the_bar() && !from_the_bar_direct());
}

/// What a box, a switch, a choice or a tab holds, in a word: a small model reads "on" right, and a
/// bare 1 not always. None for anything else.
pub(crate) fn held(role: &str, value: &str) -> Option<&'static str> {
    Some(match (role, value) {
        ("checkbox" | "switch", "1") => "on",
        ("checkbox" | "switch", "0") => "off",
        ("checkbox" | "switch", "2") => "partly on",
        ("radio" | "tab", "1") => "selected",
        ("radio" | "tab", "0") => "",
        ("disclosure", "1") => "open",
        ("disclosure", "0") => "closed",
        _ => return None,
    })
}
#[test]
fn a_switch_says_in_a_word_how_it_stands() {
    let says = |role, value: &str| held(role, value).map_or(value.to_string(), String::from);
    assert_eq!([says("switch", "1"), says("checkbox", "0"), says("checkbox", "2"), says("tab", "1"), says("radio", "0")], ["on", "off", "partly on", "selected", ""]);
    // Anything else keeps what it says itself.
    assert_eq!([says("slider", "1"), says("textfield", "0"), says("switch", "Ein"), says("popup", "2")], ["1", "0", "Ein", "2"]);
}

/// Normalize a browser document URL or address-bar string for keep-out checks.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn clean_page_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 4096 || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    if let Some((scheme, rest)) = s.split_once("://") {
        if !scheme.is_empty() && !rest.is_empty()
            && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            return Some(s.to_owned());
        }
        return None;
    }
    if s.starts_with("about:") || s.starts_with("file:") {
        return Some(s.to_owned());
    }
    let authority = s.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default();
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return None;
    }
    if host.eq_ignore_ascii_case("localhost") {
        return Some(format!("https://{s}"));
    }
    let ipv4 = host.split('.').count() == 4 && host.split('.').all(|p| !p.is_empty() && p.parse::<u8>().is_ok());
    let domain = host.contains('.')
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        && host.rsplit('.').next().is_some_and(|tld| tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic()));
    (ipv4 || domain).then(|| format!("https://{s}"))
}

/// An address field is only trusted when it does not have keyboard focus.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn address_bar_url(raw: &str, focused: bool) -> Option<String> {
    if focused { return None; }
    clean_page_url(raw)
}

#[test]
fn clean_page_url_accepts_urls_and_rejects_plain_text() {
    assert_eq!(clean_page_url("https://en.wikipedia.org/wiki/Rust").as_deref(), Some("https://en.wikipedia.org/wiki/Rust"));
    assert_eq!(clean_page_url("en.wikipedia.org/wiki/Rust").as_deref(), Some("https://en.wikipedia.org/wiki/Rust"));
    assert_eq!(clean_page_url("bank.com").as_deref(), Some("https://bank.com"));
    assert_eq!(clean_page_url("localhost:3000/app").as_deref(), Some("https://localhost:3000/app"));
    assert_eq!(clean_page_url("127.0.0.1:8080/test").as_deref(), Some("https://127.0.0.1:8080/test"));
    assert_eq!(clean_page_url("file:///tmp/page.html").as_deref(), Some("file:///tmp/page.html"));
    assert_eq!(clean_page_url("about:blank").as_deref(), Some("about:blank"));
    for bad in ["", "   ", "Search or type web address", "NewTab", "v1.2", "foo..bar.com", ".example.com", "example.com."] {
        assert_eq!(clean_page_url(bad), None, "{bad:?}");
    }
    // Keep-out integration: readable URL lets non-blocked sites through and blocks listed sites.
    let rules = crate::keep_out::Rules::parse("bank.com");
    assert!(rules.document("Chrome", clean_page_url("en.wikipedia.org/wiki/Rust")).is_ok());
    assert!(rules.document("Chrome", clean_page_url("bank.com/login")).is_err());
    assert!(rules.document("Chrome", clean_page_url("Search or type web address")).is_err());
    // Focused address field is never trusted while being typed into; unfocused is accepted.
    assert_eq!(address_bar_url("public.example/page", true), None);
    assert!(rules.document("Chrome", address_bar_url("public.example/page", true)).is_err());
    assert_eq!(address_bar_url("public.example/page", false).as_deref(), Some("https://public.example/page"));
    assert!(rules.document("Chrome", address_bar_url("public.example/page", false)).is_ok());
}

/// In-memory practice app for demos, tests and trying an agent safely.
#[derive(Default)]
pub struct Notes {
    pub note: String,
    pub saved: bool,
    pub deleted: bool,
    pub focus: usize,
    pub banner: Option<String>,
}
impl Desktop for Notes {
    fn attach(&mut self, _: Option<&str>) -> Result<()> {
        Ok(())
    }
    fn app(&self) -> String {
        "Practice Notes — Untitled".into()
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut field = Node::new("note", "textfield", "Note", &self.note);
        field.edit = true;
        field.focused = self.focus == 0;
        field.rect = Some([100., 100., 300., 24.]);
        let mut save = Node::new("save", "button", "Save", "");
        save.click = true;
        save.rect = Some([100., 140., 80., 24.]);
        let mut delete = Node::new("delete", "button", "Delete note", "");
        delete.click = true;
        let status = Node::new(
            "status",
            "text",
            if self.deleted { "Deleted" } else if self.saved { "Saved" } else { "Draft" },
            "",
        );
        let mut out = vec![field, save, delete, status];
        if let Some(b) = &self.banner {
            out.push(Node::new("banner", "text", b, ""));
        }
        Ok(out)
    }
    fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        match (index, op) {
            (Some(0), Op::Fill(t)) => {
                self.note = t.clone();
                self.saved = false;
            }
            (Some(0), Op::Focus) => self.focus = 0,
            (i, Op::Type(t)) if i.is_none() || i == Some(0) => {
                self.focus = 0;
                self.note.push_str(t);
                self.saved = false;
            }
            (Some(1), Op::Click) => self.saved = true,
            (Some(2), Op::Click) => self.deleted = true,
            (_, Op::Key(k)) if k == "cmd+s" || k == "ctrl+s" => self.saved = true,
            (_, Op::Key(_)) | (_, Op::Scroll(_)) => {}
            _ => return Err("Unsupported in practice".into()),
        }
        Ok(())
    }
    fn open(&mut self, name: &str) -> Result<()> {
        Err(format!("Practice mode cannot open {name}"))
    }
}

use crate::{engine::risk::Gesture, engine::session::Gate};
use std::time::Duration;

/// Does a box above the view reach into it with what hangs out of it? Shops float their products,
/// which leaves the box around them as high as its heading, and many pages are one screen high with
/// all the rest running over. `next` is where the thing after it begins, `top` where the view does:
/// when both are not up there, something in the box fills what is seen in between.
fn runs_over(next: f64, top: f64) -> bool { next > top + 40. }

pub type Point = (f64, f64);
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouse {
    Move,
    Down,
    Drag,
    Up,
}

#[cfg(any(test, windows, target_os = "linux"))]
fn covered(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    if name.trim().is_empty() { "Another window covers that point".into() }
    else { format!("Another window covers that point: one of {name}") }
}

#[cfg(any(test, windows, target_os = "linux"))]
fn check_pointer(what: Mouse, cover: impl Fn() -> Option<String>, raise: impl FnOnce()) -> Result<()> {
    if !matches!(what, Mouse::Down | Mouse::Drag) { return Ok(()); }
    let Some(name) = cover() else { return Ok(()) };
    if what == Mouse::Down {
        raise();
        return cover().map_or(Ok(()), |name| Err(covered(&name)));
    }
    Err(covered(&name))
}

#[test]
fn only_a_press_raises_a_covered_window() {
    use std::cell::Cell;
    let raised = Cell::new(0);
    let cover = || (raised.get() == 0).then(|| "Oak".to_owned());
    let raise = || raised.set(raised.get() + 1);
    for event in [Mouse::Move, Mouse::Up] {
        assert!(check_pointer(event, || panic!("Move and release never check coverage"), raise).is_ok());
    }
    assert_eq!(check_pointer(Mouse::Drag, cover, raise).unwrap_err(), "Another window covers that point: one of Oak");
    assert_eq!(raised.get(), 0);
    assert!(check_pointer(Mouse::Down, cover, raise).is_ok());
    assert_eq!(raised.get(), 1);
    assert_eq!(check_pointer(Mouse::Down, || Some("Elm\n".into()), raise).unwrap_err(), "Another window covers that point: one of Elm");
    assert_eq!(raised.get(), 2);
    assert_eq!(covered("\n"), "Another window covers that point");
}

// Keep the last attempted position so a failed move or stop still releases there.
struct Held<'a> {
    send: &'a dyn Fn(Mouse, Point, i64) -> Result<()>,
    at: Point,
    count: i64,
    held: bool,
}
impl Drop for Held<'_> {
    fn drop(&mut self) {
        if self.held {
            let _ = (self.send)(Mouse::Up, self.at, self.count);
        }
    }
}

/// How long a dragged thing rests over its place, each time, before it is let go.
const REST: Duration = Duration::from_millis(25);
pub fn pointer(
    kind: Gesture, from: Point, to: Option<Point>, gate: &dyn Gate,
    exposed: impl Fn(Point) -> Result<()>,
    send: impl Fn(Mouse, Point, i64) -> Result<()>,
    restore: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if (kind == Gesture::Drag) != to.is_some() || to == Some(from) {
        return Err("A drag needs a distinct destination".into());
    }
    exposed(from)?;
    if let Some(end) = to {
        exposed(end)?;
    }
    // What is dragged goes where the pointer goes, and both are seen.
    let send = |event: Mouse, at: Point, count: i64| {
        let held = matches!(event, Mouse::Down | Mouse::Drag);
        send(event, at, count).inspect(|()| if kind == Gesture::Drag { crate::ui::show::along(at, held) })
    };
    let run = || {
        gate.check()?;
        send(Mouse::Move, from, 0)?;
        if kind == Gesture::Hover {
            return gate.sleep(Duration::from_millis(600));
        }
        for count in 1..=if kind == Gesture::DoubleClick { 2 } else { 1 } {
            gate.sleep(Duration::from_millis(35))?;
            exposed(from)?;
            let mut button = Held { send: &send, at: from, count, held: true };
            send(Mouse::Down, from, count)?;
            gate.sleep(Duration::from_millis(35))?;
            if let Some(end) = to {
                for i in 1..=16 {
                    let t = i as f64 / 16.;
                    let p = (from.0 + (end.0 - from.0) * t, from.1 + (end.1 - from.1) * t);
                    exposed(p)?;
                    button.at = p;
                    send(Mouse::Drag, p, count)?;
                    gate.sleep(Duration::from_millis(12))?;
                }
                exposed(end)?;
                // Where it would be dropped, a program is asked whether it takes it, and its answer is needed
                // before the button goes up. A hand rests there for a moment, too.
                for _ in 0..2 {
                    gate.sleep(REST)?;
                    send(Mouse::Drag, end, count)?;
                }
                gate.sleep(REST)?;
            }
            send(Mouse::Up, button.at, count)?;
            button.held = false;
        }
        gate.sleep(Duration::from_millis(20))
    };
    run().and(restore())
}

/// Who the attached window belongs to: the process (never allowed to change)
/// and the window (may change when the same process shows a new window).
#[derive(Clone, Default, Hash, PartialEq, Eq)]
pub struct Identity {
    pid: u32,
    started: u64,
    pub(crate) executable: std::path::PathBuf,
    window: String,
}

impl Identity {
    // AX hashes are local to the engine process. The window server number survives it.
    pub(crate) fn place_id(&self) -> (u32, u64, &str) {
        let mut window = self.window.as_str();
        if cfg!(target_os = "macos") {
            if let Some((number, _)) = window.split_once(':') { window = number; }
        }
        (self.pid, self.started, window)
    }
    pub(crate) fn pid(&self) -> u32 { self.pid }
    pub(crate) fn new(pid: u32, started: u64, executable: std::path::PathBuf, window: String) -> Self {
        Self { pid, started, executable, window }
    }
    pub fn same_process(&self, o: &Self) -> bool {
        self.pid == o.pid && self.started == o.started && self.executable == o.executable
    }
    /// Same process, different window: a new window, sheet or popup took focus.
    pub fn window_moved(&self, live: &Self) -> bool {
        self.same_process(live) && self.window != live.window
    }
    fn verify(&self, live: &Self) -> Result<()> {
        if self != live {
            return Err("The attached app or window changed. Attach again.".into());
        }
        Ok(())
    }
}

impl Native {
    fn bind(&mut self) -> Result<()> {
        self.bound = None;
        self.bound = Some(self.identity()?);
        Ok(())
    }

    pub fn confirm_identity(&self) -> Result<()> {
        self.bound.as_ref().ok_or("Attach first")?.verify(&self.identity()?)
    }

    /// Follow a new window of the same process. A different process stays an error.
    pub fn rebind_window(&mut self) -> Result<()> {
        let live = self.identity()?;
        let bound = self.bound.as_mut().ok_or("Attach first")?;
        if !bound.same_process(&live) {
            return Err("The attached app or window changed. Attach again.".into());
        }
        *bound = live;
        Ok(())
    }
}

#[test]
fn rejects_replacement_instances() {
    let a = Identity::new(5, 10, "/app".into(), "1".into());
    assert!(a.verify(&a).is_ok());
    for b in [
        Identity { pid: 6, ..a.clone() },
        Identity { started: 11, ..a.clone() },
        Identity { executable: "/other/app".into(), ..a.clone() },
        Identity { window: "2".into(), ..a.clone() },
    ] {
        assert!(a.verify(&b).is_err());
    }
}

#[test]
fn only_the_window_part_may_move() {
    let a = Identity::new(5, 10, "/app".into(), "1".into());
    assert!(a.window_moved(&Identity { window: "2".into(), ..a.clone() }));
    assert!(!a.window_moved(&a));
    for b in [
        Identity { pid: 6, window: "2".into(), ..a.clone() },
        Identity { started: 11, window: "2".into(), ..a.clone() },
        Identity { executable: "/x".into(), window: "2".into(), ..a.clone() },
    ] {
        assert!(!a.window_moved(&b));
    }
}

pub(crate) mod keys;

/// Live control on a real desktop. The window in front gets a click in its middle and the letter "a":
/// an empty text window will do. Hands off the keyboard and mouse meanwhile.
/// cargo test -p openfall live_hands_here -- --ignored --nocapture
#[cfg(all(test, any(windows, target_os = "linux")))]
#[test]
#[ignore]
fn live_hands_here() {
    use std::time::Instant;
    let mut desk = Native::default();
    desk.attach(None).unwrap();
    desk.read().unwrap();
    let mut hands = desk.hands().unwrap();
    let [x, y, w, h] = hands.place();
    let begun = Instant::now();
    for _ in 0..60 {
        let img = hands.frame(960).unwrap();
        assert!(img.w.max(img.h) <= 960 && (img.w as f64 / img.h as f64 - w / h).abs() < 0.05, "{}x{} of {w}x{h}", img.w, img.h);
        hands.free().unwrap();
    }
    eprintln!("{} at {:?}: {:.1} ms a picture", desk.app(), [x, y, w, h], begun.elapsed().as_secs_f64() * 1000. / 60.);
    let (left, middle) = (x + w * 0.3, (x + w / 2., y + h / 2.));
    for i in 0..60 {
        hands.mouse(Mouse::Move, false, (left + (middle.0 - left) * f64::from(i) / 59., middle.1)).unwrap();
        std::thread::sleep(Duration::from_millis(16));
        hands.free().expect("our own moves are not the person's");
    }
    for (down, what) in [(true, Mouse::Down), (false, Mouse::Up)] {
        hands.mouse(what, false, middle).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        hands.key("a", down).unwrap();
        std::thread::sleep(Duration::from_millis(90));
        hands.free().expect("our own presses are not the person's");
    }
    std::thread::sleep(Duration::from_millis(400));
    hands.free().expect("nor is what was let go of");
    assert!(hands.mouse(Mouse::Move, false, (x + w + 5000., y)).is_err(), "nothing outside of the window");
}

pub(crate) mod facts;
pub(crate) fn layout_requested(said: &str) -> bool {
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    return arrange::recognizes(said);
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    { let _ = said; false }
}

/// Two apps to stand side by side, open or not.
pub(crate) fn side_by_side(said: &str) -> Option<(&str, &str)> {
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    return arrange::side_by_side(said);
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    { let _ = said; None }
}

/// Who is to stand on the left half and who on the right, and whether that is all they ask.
pub(crate) fn halves(said: &str) -> Option<((&str, &str), bool)> {
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    return arrange::halves(said);
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    { let _ = said; None }
}

#[cfg(any(test, target_os = "android"))]
pub(crate) mod android;
#[cfg(target_os = "android")]
pub use android::*;
