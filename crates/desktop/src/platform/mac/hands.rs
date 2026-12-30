//! Eyes and hands for what moves by itself. They belong to one window and work from a thread of
//! their own: every event is addressed to that app alone, so nothing can end up in another one.
use super::*;
use crate::engine::session::Hands;

// A retained AXUIElement for read-only AXValue queries on the controls thread.
// Only the AX proxy travels, never arbitrary CFType values or an AX observer.
struct Tab(Element);
unsafe impl Send for Tab {}

pub(super) struct Quick {
    pid: i32,
    number: u32,
    bound: super::super::Identity,
    tab: Option<Tab>,
    win: [f64; 4],
    /// The page in a browser, the whole window elsewhere.
    part: [f64; 4],
    /// Password fields, never in a picture.
    hidden: Vec<[f64; 4]>,
    flags: u64,
    /// A button that is down: Some(true) is the right one.
    button: Option<bool>,
    since: Instant,
    checked: Option<Instant>,
    /// The person's own pointer is in use: where it was, and where it was put last.
    lent: Option<(Point, Point)>,
    /// When we last pressed the button of the person's own mouse: the system counts that as theirs.
    ours: Option<Instant>,
    /// The event by which it takes our own pointer, see `arrives`.
    arrives: u32,
}
impl Drop for Quick {
    fn drop(&mut self) { let _ = self.lend(false); }
}

impl Native {
    pub(super) fn quick(&mut self) -> Result<Quick> {
        self.allowed_to_capture()?;
        if frontmost() != Some(self.pid) {
            let _turn = crate::engine::acting_lock::focus(true)?;
            activate_pid(self.pid);
            let begun = Instant::now();
            while frontmost() != Some(self.pid) {
                if begun.elapsed() > Duration::from_millis(1500) { return Err(format!("{} did not come to the front.", self.name)); }
                thread::sleep(Duration::from_millis(30));
            }
        }
        let win = self.still_window().ok_or("The app has no window on screen")?;
        self.confirm_identity()?;
        let page = self.page.map(|[a, b, c, d]| [a, b, c - a, d - b]).filter(|p| p[2] > 80. && p[3] > 80.);
        // Fields it cannot place are a reason to look at nothing, as with any other picture.
        let hidden = if self.secure.rects(win.rect).is_err() { self.read_tree()?; self.secure.rects(win.rect)?.to_vec() } else { self.secure.rects(win.rect)?.to_vec() };
        load_layout();
        Ok(Quick { bound: self.bound.clone().ok_or("Attach first")?, tab: self.active_tab.clone().map(Tab), pid: self.pid, number: win.number, win: win.rect, part: page.unwrap_or(win.rect), hidden, flags: 0, button: None, since: Instant::now(), checked: None, lent: None, ours: None, arrives: self.arrives() })
    }
}

/// The key code of one key by its name, and the flag it sets while it is down if it is a modifier.
fn code(key: &str) -> Result<(u16, u64)> {
    Ok(match key {
        "shift" => (56, 0x20000), "ctrl" | "control" => (59, 0x40000), "alt" | "option" => (58, 0x80000), "cmd" | "command" => (55, 0x100000),
        _ => match keys::parse(key)?.key {
            Key::Named(n) => (named_code(n), 0),
            Key::Char(c) => (char_code(c.to_ascii_lowercase()).ok_or_else(|| format!("No key for {c:?}"))?, 0),
        },
    })
}

impl Hands for Quick {
    fn place(&self) -> [f64; 4] { self.part }
    fn frame(&mut self, most: usize) -> Result<Rgb> {
        let [x, y, w, h] = self.win;
        let part = [(self.part[0] - x) / w, (self.part[1] - y) / h, self.part[2] / w, self.part[3] / h];
        let mut img = window_part(self.number, false, part, most).ok_or("The window cannot be seen")?;
        mask(&mut img, self.part, &self.hidden);
        Ok(img)
    }
    fn key(&mut self, key: &str, down: bool) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        if down { self.target()?; }
        let (code, flag) = code(key)?;
        if down { self.flags |= flag } else { self.flags &= !flag }
        unsafe {
            let ev = CGEventCreateKeyboardEvent(ptr::null(), code, down);
            if ev.is_null() { return Err("Could not create a key press".into()); }
            CGEventSetFlags(ev, self.flags);
            CGEventPostToPid(self.pid, ev);
            CFRelease(ev);
        }
        Ok(())
    }
    /// By its sign, whatever the keyboard: one with Hindi keys has none for "w".
    fn letter(&mut self, c: char) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        self.target()?;
        for unit in c.encode_utf16(&mut [0; 2]) {
            for down in [true, false] {
                unsafe {
                    let ev = CGEventCreateKeyboardEvent(ptr::null(), 0, down);
                    if ev.is_null() { return Err("Could not create a key press".into()); }
                    CGEventSetFlags(ev, 0);
                    CGEventKeyboardSetUnicodeString(ev, 1, unit);
                    CGEventPostToPid(self.pid, ev);
                    CFRelease(ev);
                }
            }
        }
        Ok(())
    }
    fn mouse(&mut self, what: Mouse, right: bool, at: Point) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        if what != Mouse::Up { self.target()?; }
        // Outside of its own window there is nothing for it.
        if !contains(&self.win, at.0, at.1) { return Err("That point is outside the window".into()); }
        match what { Mouse::Down => self.button = Some(right), Mouse::Up => self.button = None, _ => {} }
        let kind = match (what, right) { (Mouse::Move, _) => if self.lent.is_some() { 5 } else { self.arrives }, (Mouse::Down, false) => 1, (Mouse::Up, false) => 2, (Mouse::Drag, false) => 6,
            (Mouse::Down, true) => 3, (Mouse::Up, true) => 4, (Mouse::Drag, true) => 7 };
        let to = CGPoint { x: at.0, y: at.1 };
        let Some((_, last)) = &mut self.lent else { return self.post(kind, to, (0, 0)) };
        // What lies on top there would get it. The button always goes up again.
        // On the way there it presses nothing, so nothing is in its way.
        if matches!(what, Mouse::Down | Mouse::Drag) {
            if let Some(name) = covered_by(self.pid, self.number, at) {
                // A window that came up over it since: its own is brought up once more, but never in the middle of a line.
                if what == Mouse::Down {
                    if let Some(w) = Element::app(self.pid).and_then(|a| a.elements("AXWindows").into_iter().find(|w| self.bound.window.split_once(':').is_some_and(|(_, k)| unsafe { CFHash(w.0.as_CFTypeRef()) }.to_string() == k))) {
                        w.act("AXRaise");
                        thread::sleep(Duration::from_millis(150));
                    }
                }
                if what == Mouse::Drag || !on_top_of(self.pid, self.number, at) { return Err(covered(&name)); }
            }
        }
        *last = at;
        unsafe {
            let ev = CGEventCreateMouseEvent(ptr::null(), kind, to, matches!(kind, 3 | 4 | 7) as u32);
            if ev.is_null() { return Err("Could not create a mouse event".into()); }
            CGEventSetFlags(ev, self.flags);
            if matches!(kind, 1..=4) { CGEventSetIntegerValueField(ev, 1, 1); }
            CGEventPost(0, ev);
            CFRelease(ev);
        }
        if matches!(what, Mouse::Down) { self.ours = Some(Instant::now()); }
        Ok(())
    }
    fn lend(&mut self, real: bool) -> Result<bool> {
        if real && self.lent.is_none() {
            glide::wait_free()?;
            let here = glide::here();
            self.lent = Some((here, here));
        } else if !real {
            if let Some((home, _)) = self.lent.take() { glide::put(home); }
        }
        Ok(real)
    }
    fn turn(&mut self, dx: i32, dy: i32) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        self.target()?;
        // Most read how far it moved. Some measure from the middle of the window, where they hold it.
        let [x, y, w, h] = self.win;
        let kind = match self.button { None => 5, Some(false) => 6, Some(true) => 7 };
        self.post(kind, CGPoint { x: x + w / 2. + dx as f64, y: y + h / 2. + dy as f64 }, (dx, dy))
    }
    fn wheel(&mut self, lines: i32) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        self.target()?;
        let [x, y, w, h] = self.part;
        let at = CGPoint { x: x + w / 2., y: y + h / 2. };
        unsafe {
            let ev = CGEventCreateScrollWheelEvent(ptr::null(), 1, 1, -lines);
            if ev.is_null() { return Err("Scroll failed".into()); }
            CGEventSetLocation(ev, at);
            CGEventSetFlags(ev, self.flags);
            let sent = input::post_to_window(self.pid, self.number, self.win, ev, at);
            CFRelease(ev);
            sent
        }
    }
    fn free(&mut self) -> Result<()> {
        if crate::ui::show::stopped() { return Err("Stopped".into()); }
        if self.checked.is_some_and(|c| c.elapsed() < Duration::from_millis(60)) { return Ok(()); }
        self.checked = Some(Instant::now());
        // Their hand is on the mouse that draws.
        if let Some((_, last)) = self.lent {
            let at = glide::here();
            if last != self.lent.unwrap().0 && (at.0 - last.0).hypot(at.1 - last.1) > 60. { return Err("You took over the mouse, so I let go of it".into()); }
        }
        // A key or a button of the real keyboard and mouse, not one of ours.
        let ago = |k| unsafe { CGEventSourceSecondsSinceLastEventType(1, k) };
        let press = ago(1).min(ago(3));
        let press = if self.ours.is_some_and(|o| !later_than(press, o.elapsed().as_secs_f64())) { f64::MAX } else { press };
        let theirs = press.min(ago(10));
        if theirs < self.since.elapsed().as_secs_f64() { return Err("You took over, so I let go of the controls".into()); }
        if frontmost() != Some(self.pid) {
            if !crate::engine::acting_lock::shared() { return Err("The window is not in front any more".into()); }
            let _turn = crate::engine::acting_lock::focus(true)?;
            self.target()?;
        }
        match windows_of(1 | 16).into_iter().find(|w| w.number == self.number) {
            Some(w) if w.rect == self.win => Ok(()),
            Some(_) => Err("The window moved".into()),
            None => Err("The window is gone".into()),
        }
    }
}
/// Was there a press after our own one? Both are told as seconds ago.
fn later_than(press: f64, ours: f64) -> bool { press + 0.05 < ours }
#[test]
fn our_own_press_is_not_the_persons() {
    assert!(!later_than(0.30, 0.30) && !later_than(0.27, 0.30) && !later_than(4., 0.3) && later_than(0.1, 0.3));
}

impl Quick {
    // A game never takes focus back from the person. If a sibling borrowed focus, Borrow::drop
    // restores it before releasing the acting lock; otherwise the person moved on and we pause.
    fn target(&self) -> Result<()> {
        if !crate::engine::acting_lock::shared() { return Ok(()); }
        let here = frontmost() == Some(self.pid) && window_list().iter()
            .find(|w| w.pid == self.pid && w.layer == 0 && w.rect[2] > 1. && w.rect[3] > 1.)
            .is_some_and(|w| w.number == self.number && w.rect == self.win);
        if !here { return Err("The window is not in front any more".into()); }
        let focused = Element::app(self.pid).and_then(|a| a.get("AXFocusedWindow")).ok_or("Missing window")?;
        let key = unsafe { CFHash(focused.as_CFTypeRef()) };
        if self.bound.window.split_once(':').and_then(|(_, k)| k.parse().ok()) != Some(key) {
            return Err("The focused window changed".into());
        }
        if let Some(Tab(tab)) = &self.tab {
            if text(&tab.get("AXValue")).as_deref() != Some("1") { return Err("The selected tab changed.".into()); }
        }
        Ok(())
    }
    fn post(&self, kind: u32, at: CGPoint, by: (i32, i32)) -> Result<()> {
        unsafe {
            let ev = CGEventCreateMouseEvent(ptr::null(), kind, at, matches!(kind, 3 | 4 | 7) as u32);
            if ev.is_null() { return Err("Could not create a mouse event".into()); }
            CGEventSetFlags(ev, self.flags);
            if matches!(kind, 1..=4) { CGEventSetIntegerValueField(ev, 1, 1); }
            CGEventSetIntegerValueField(ev, 4, by.0 as i64);
            CGEventSetIntegerValueField(ev, 5, by.1 as i64);
            let sent = input::post_to_window(self.pid, self.number, self.win, ev, at);
            CFRelease(ev);
            sent
        }
    }
}

#[test]
fn every_key_a_game_uses_has_a_code() {
    for k in ["w", "a", "s", "d", "e", "q", "1", "9", "space", "enter", "escape", "up", "down", "left", "right", "f5", "tab"] { assert_eq!(code(k).unwrap().1, 0, "{k}"); }
    assert_eq!(code("shift"), Ok((56, 0x20000)));
    assert_eq!((code("w").unwrap().0, code("space").unwrap().0), (us_code('w').unwrap(), 49), "on a US keyboard");
    assert!(code("hyper").is_err());
}

#[test]
fn game_never_steals_focus_when_away() {
    // Quick::target never raises or activates; away means pause.
    let src = include_str!("hands.rs");
    let body = src.split("fn target(&self)").nth(1).unwrap().split("fn post(&self)").next().unwrap();
    assert!(!body.contains("activate_pid") && !body.contains("raise_window"));
}
