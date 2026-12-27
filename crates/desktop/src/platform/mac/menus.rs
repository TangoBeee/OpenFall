//! The commands of an app's own menu bar, read from outside while nobody waits for them, and chosen
//! without opening a menu, moving the pointer or bringing the app to the front.
use super::*;
use crate::platform::menu::whose;
use crate::engine::session::Command as Choice;
use std::sync::mpsc;

/// What was read of one app: its menus as they were then.
pub(super) struct Menus {
    pid: i32,
    coming: Option<mpsc::Receiver<Vec<Choice>>>,
    read: Option<Vec<Choice>>,
}
impl Menus {
    /// Start to read them. It takes 50 to 400 ms, which passes while the window itself is looked at.
    pub(super) fn begin(pid: i32) -> Self {
        let (send, coming) = mpsc::channel();
        thread::spawn(move || { let _ = send.send(read(pid)); });
        Self { pid, coming: Some(coming), read: None }
    }
    /// As far as they are there after this time.
    fn get(&mut self, wait: Duration) -> Option<&[Choice]> {
        if let Some(coming) = &self.coming {
            match coming.recv_timeout(wait) {
                Ok(all) => (self.read, self.coming) = (Some(all), None),
                Err(mpsc::RecvTimeoutError::Disconnected) => self.coming = None,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
        self.read.as_deref()
    }
}

const ROLE: usize = 0;
const TITLE: usize = 1;
const ENABLED: usize = 2;
const CHILDREN: usize = 3;
const MARK: usize = 4;
const LETTER: usize = 5;
const MODIFIERS: usize = 6;
const KEY: usize = 7;
const NAME: usize = 8;
const KEYS: [&str; 9] = ["AXRole", "AXTitle", "AXEnabled", "AXChildren", "AXMenuItemMarkChar", "AXMenuItemCmdChar", "AXMenuItemCmdModifiers", "AXMenuItemCmdVirtualKey", "AXIdentifier"];

fn inside(all: &[Option<CFType>]) -> Vec<Element> {
    all.get(CHILDREN).and_then(Option::as_ref).and_then(|v| v.downcast::<CFArray>())
        .map(|a| a.iter().filter(|v| !(**v).is_null()).filter_map(|v| Element::from(unsafe { CFType::wrap_under_get_rule(*v) })).collect()).unwrap_or_default()
}

/// Every command, menu by menu. The first menu is the system's own and no part of the app; what the
/// system adds under "Services" belongs to other apps.
fn read(pid: i32) -> Vec<Choice> {
    let Some(app) = Element::app(pid) else { return vec![] };
    unsafe { AXUIElementSetMessagingTimeout(app.raw(), 0.5) };
    let Some(bar) = app.get("AXMenuBar").and_then(Element::from) else { return vec![] };
    let keys = CFArray::from_CFTypes(&KEYS.map(CFString::from_static_string));
    let (mut out, begun) = (vec![], Instant::now());
    for menu in bar.children().iter().skip(1) { walk(menu, &keys, &[], &mut out, begun); }
    out
}

fn walk(el: &Element, keys: &CFArray<CFString>, above: &[String], out: &mut Vec<Choice>, begun: Instant) {
    // An app that is busy answers slowly: what there is by then has to do.
    if above.len() > 6 || out.len() > 1500 || begun.elapsed() > Duration::from_millis(1500) { return; }
    let all = el.many(keys, KEYS.len());
    let role = text(&all[ROLE]).unwrap_or_default();
    let mut path = above.to_vec();
    if matches!(role.as_str(), "AXMenuItem" | "AXMenuBarItem") {
        let title = text(&all[TITLE]).unwrap_or_default();
        // A line between two groups.
        if title.trim().is_empty() { return; }
        path.push(title.trim().to_string());
    }
    let within = inside(&all);
    if role == "AXMenuItem" {
        let of_others = text(&all[NAME]).is_some_and(|n| n == "_processRequest:" || n == "_configureServicesMenu:");
        if of_others { return; }
        out.push(Choice {
            own: whose(&path),
            path: path.clone(),
            keys: shortcut(text(&all[LETTER]).as_deref(), text(&all[MODIFIERS]).and_then(|m| m.parse().ok()), text(&all[KEY]).and_then(|k| k.parse().ok())),
            enabled: all[ENABLED].is_none() || truth(&all[ENABLED]),
            on: text(&all[MARK]).is_some_and(|m| !m.trim().is_empty()),
            opens: !within.is_empty(),
        });
    }
    for child in &within { walk(child, keys, &path, out, begun); }
}



/// The shortcut of a command as the engine writes one: "cmd+shift+s".
fn shortcut(letter: Option<&str>, modifiers: Option<i64>, code: Option<i64>) -> String {
    let named = match code {
        Some(51) => Some("backspace"), Some(117) => Some("delete"), Some(36 | 76) => Some("enter"), Some(53) => Some("escape"), Some(48) => Some("tab"), Some(49) => Some("space"),
        Some(123) => Some("left"), Some(124) => Some("right"), Some(125) => Some("down"), Some(126) => Some("up"),
        Some(115) => Some("home"), Some(119) => Some("end"), Some(116) => Some("pageup"), Some(121) => Some("pagedown"),
        _ => None,
    };
    let key = match (named, letter.map(str::trim).filter(|l| l.chars().count() == 1 && !l.chars().all(char::is_control))) {
        (Some(k), _) => k.to_string(),
        (None, Some(l)) => l.to_lowercase(),
        _ => return String::new(),
    };
    // Bit by bit: shift, option, control, "without command", and the globe key, which nothing here presses.
    let m = modifiers.unwrap_or(0);
    if m & 16 != 0 || !key.is_ascii() { return String::new(); }
    let mut out = String::new();
    for (on, name) in [(m & 8 == 0, "cmd+"), (m & 4 != 0, "ctrl+"), (m & 2 != 0, "alt+"), (m & 1 != 0, "shift+")] { if on { out.push_str(name); } }
    out + &key
}

/// The command at the end of this path, as it is at this moment.
fn at(app: &Element, path: &[String]) -> Option<Element> {
    let mut el = app.get("AXMenuBar").and_then(Element::from)?;
    for (i, title) in path.iter().enumerate() {
        // Between a title and what it opens stands the menu itself.
        let below = if i == 0 { el.children().into_iter().skip(1).collect() } else { el.children().iter().flat_map(Element::children).collect::<Vec<_>>() };
        let mut hits = below.into_iter().filter(|c| c.string("AXTitle").is_some_and(|t| t.trim() == title));
        el = hits.next()?;
        if hits.next().is_some() { return None; }
    }
    Some(el)
}

fn reveal(len: usize, mut show: impl FnMut(usize) -> Option<()>) -> Option<()> {
    for depth in 2..len { show(depth)?; }
    Some(())
}

impl Native {
    pub(super) fn choices(&mut self, fresh: bool) -> Option<Vec<Choice>> {
        if self.pid == 0 { return None; }
        if fresh || self.menus.as_ref().is_none_or(|m| m.pid != self.pid) { self.menus = Some(Menus::begin(self.pid)); }
        self.menus.as_mut()?.get(Duration::from_millis(if fresh { 1800 } else { 0 })).filter(|all| !all.is_empty()).map(<[_]>::to_vec)
    }
    // Only a menu bar title can be pressed. Never press a menu entry, even one with children.
    pub(super) fn reveal_title(&mut self, path: &[String]) -> Option<[f64; 4]> {
        if path.len() < 2 || frontmost() != Some(self.pid) { return None; }
        let _turn = self.guard(input::Input::Keyboard).ok()?;
        let app = self.app.as_ref()?;
        let title = at(app, &path[..1])?;
        let menu = |el: &Element| el.children().into_iter().find(|c| c.string("AXRole").as_deref() == Some("AXMenu"));
        let root = menu(&title)?;
        if title.string("AXRole")? != "AXMenuBarItem" || title.act("AXPress") != 0 { return None; }
        let shown = reveal(path.len(), |depth| {
            if frontmost() != Some(self.pid) { return None; }
            let item = at(app, &path[..depth])?;
            if item.string("AXRole")? != "AXMenuItem" { return None; }
            menu(&item)?;
            if item.act("AXShowMenu") != 0 { return None; }
            Some(())
        }).and_then(|_| {
            for _ in 0..8 {
                if frontmost() != Some(self.pid) { break; }
                if let Some(r) = at(app,path).filter(|el| el.string("AXRole").as_deref() == Some("AXMenuItem")).and_then(|el| el.rect()).filter(|r| r[1] > 0. && r[2] > 0. && r[3] > 0.) { return Some(r); }
                std::thread::sleep(Duration::from_millis(15));
            }
            None
        });
        if shown.is_none() { root.act("AXCancel"); }
        shown
    }
    /// Choose it. False where it is greyed out, and so nothing was done.
    pub(super) fn choose(&mut self, path: &[String]) -> Result<bool> {
        let _turn = self.guard(input::Input::Target)?;
        let app = self.app.as_ref().filter(|a| a.pid() == Some(self.pid)).ok_or("The app quit")?;
        let item = at(app, path).ok_or("That command is not in the menus any more")?;
        // An app looks at whether a command makes sense now when it is asked for that, and again when
        // it is chosen: one that is greyed out does nothing.
        let grey = || item.get("AXEnabled").is_some_and(|v| !truth(&Some(v)));
        let _borrow = if grey() {
            if frontmost() == Some(self.pid) { return Ok(false); }
            // Behind another app nearly all of them are grey: they are for the window in front. Someone who
            // is busy there is not interrupted for that.
            let still = [1, 3, 5, 10].into_iter().map(|kind| unsafe { CGEventSourceSecondsSinceLastEventType(1, kind) }).fold(f64::MAX, f64::min) > 2.;
            if !still || self.elsewhere() { return Err(format!("That command is greyed out while {0} is behind another app. Bring it to the front with open {0:?} first, or do it by hand", self.name)); }
            let borrowed = if crate::engine::acting_lock::shared() {
                Some(self.guard(input::Input::Borrow)?)
            } else {
                self.raise_bound()?;
                activate_pid(self.pid);
                None
            };
            let end = Instant::now() + Duration::from_millis(600);
            while (frontmost() != Some(self.pid) || grey()) && Instant::now() < end { thread::sleep(Duration::from_millis(15)); }
            if grey() { return Ok(false); }
            borrowed
        } else {
            self.keyboard_here()?;
            None
        };
        // No answer in time: a window that the command opened holds the app up.
        let answer = item.act("AXPress");
        if answer == 0 || answer == kAXErrorCannotComplete { Ok(true) } else { Err("The app refused that command".into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_as_the_engine_writes_them() {
        for (letter, m, code, want) in [(Some("S"), Some(0), None, "cmd+s"), (Some("S"), Some(1), None, "cmd+shift+s"), (Some("M"), Some(2), None, "cmd+alt+m"), (Some("F"), Some(4), None, "cmd+ctrl+f"),
            (Some("\u{8}"), Some(0), Some(51), "cmd+backspace"), (None, Some(8), Some(117), "delete"), (Some("+"), Some(0), None, "cmd++"), (Some(","), None, None, "cmd+,"), (None, Some(0), None, ""), (Some(""), Some(0), None, ""), (Some("E"), Some(24), None, ""), (Some("🎤"), Some(8), None, "")] {
            assert_eq!(shortcut(letter, m, code), want);
        }
    }
    #[test]
    fn what_belongs_to_the_person_is_no_command() {
        let own = |p: &[&str]| whose(&p.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(own(&["History", "Some page"]) && own(&["File", "Open Recent", "letter.txt"]) && own(&["Window", "project — main.rs"]));
        assert!(!own(&["History", "Clear Recent History…"]) && !own(&["File", "Export as PDF…"]) && !own(&["Window", "Minimise"]));
    }
}

/// Against a running app, in the background and by its process id: what its menus hold, and one
/// command of them. MENU_PID=… MENU="Edit > Count Up" cargo test real_menus -- --ignored --nocapture
#[test]
#[ignore]
fn real_menus() {
    let pid: i32 = std::env::var("MENU_PID").unwrap().parse().unwrap();
    let begun = Instant::now();
    let all = read(pid);
    println!("{} commands in {} ms, {} of the person's own, {} with a shortcut", all.len(), begun.elapsed().as_millis(), all.iter().filter(|c| c.own).count(), all.iter().filter(|c| !c.keys.is_empty()).count());
    if std::env::var("MENU_LIST").is_ok() { for c in all.iter().filter(|c| !c.own) { println!("  {}{}{} [{}]", if c.enabled { "" } else { "-" }, if c.on { "+" } else { "" }, c.path.join(" > "), c.keys); } }
    let Ok(want) = std::env::var("MENU") else { return };
    let mut desk = Native::default();
    let begun = Instant::now();
    desk.attach_pid(pid, String::new()).unwrap();
    let there = begun.elapsed();
    for name in want.split(';') {
        let begun = Instant::now();
        let path: Vec<String> = name.split(" > ").map(|s| s.trim().to_string()).collect();
        println!("{name}: {:?} in {:.1} ms (attached in {} ms)", desk.choose(&path), begun.elapsed().as_secs_f64() * 1000., there.as_millis());
    }
}


#[test]
fn only_submenus_are_shown_never_the_command() {
    let mut shown = vec![];
    reveal(4, |n| { shown.push(n); Some(()) }).unwrap();
    assert_eq!(shown, [2,3]);
    assert!(reveal(4, |n| { assert_eq!(n,2); None }).is_none());
    reveal(2, |_| panic!("no submenu")).unwrap();
}
