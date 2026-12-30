use super::*;

/// Fields of a mouse event that name the window it is for: the event's own window, the one
/// under the pointer, and the one that takes it.
const WINDOW_FIELDS: [u32; 3] = [51, 91, 92];
const COMMAND: u64 = 0x100000;
/// So many milliseconds a field of a browser in the background needs until what is typed goes there: one like
/// Chrome, and one like Firefox. Measured; neither says when that is.
const BEHIND: [u64; 2] = [30, 10];
/// Between two keys of a text that goes to a browser in the background, in microseconds. It takes them that fast.
const UNIT: u64 = 500;

fn wait_for_focus(began: Instant, mut focused: impl FnMut() -> Option<CFType>, sleep: impl Fn(Duration)) {
    loop {
        let there = focused();
        // One that does not say gets a short moment, as does one that hands it to a part of it.
        let most = if there.is_some() { 500 } else { 30 };
        if truth(&there) || began.elapsed() >= Duration::from_millis(most) { return; }
        sleep(Duration::from_millis(10));
    }
}

#[test]
fn focus_can_already_be_there() {
    let waits = std::cell::Cell::new(0);
    for delayed in [false, true] {
        wait_for_focus(Instant::now(), || Some(if delayed && waits.get() == 0 {
            CFBoolean::false_value().as_CFType()
        } else { CFBoolean::true_value().as_CFType() }), |_| waits.set(waits.get() + 1));
        assert_eq!(waits.get(), i32::from(delayed));
    }
}

/// Name the window in the event, and the spot inside it, and give it to that app alone.
pub(super) unsafe fn post_to_window(pid: i32, number: u32, rect: [f64; 4], ev: *mut c_void, at: CGPoint) -> Result<()> {
    type SetSpot = unsafe extern "C" fn(*mut c_void, CGPoint);
    static FIND: std::sync::OnceLock<Option<SetSpot>> = std::sync::OnceLock::new();
    let spot = (*FIND.get_or_init(|| unsafe {
        let f = dlsym(-2isize as *mut c_void, c"CGEventSetWindowLocation".as_ptr());
        (!f.is_null()).then(|| std::mem::transmute::<*mut c_void, SetSpot>(f))
    })).ok_or(NO_BACKGROUND)?;
    for f in WINDOW_FIELDS { CGEventSetIntegerValueField(ev, f, number as i64); }
    spot(ev, CGPoint { x: at.x - rect[0], y: at.y - rect[1] });
    CGEventPostToPid(pid, ev);
    Ok(())
}

/// A button that no mouse has. Pages of browsers built like Chrome hear nothing of it. Firefox takes it for the
/// middle one, and with a click count of none nothing opens by it.
const SPARE: u32 = 7;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Input {
    Target,
    Keyboard,
    Borrow,
    Release,
}

#[allow(dead_code)]
pub(super) enum InputTurn {
    Turn(crate::engine::acting_lock::Turn),
    Borrow(Borrow),
}

// Give focus back only if the person has not moved on while we borrowed it.
pub(super) struct Borrow {
    _lock: crate::engine::acting_lock::Turn,
    target: i32,
    previous: Option<(i32, u64)>,
    sibling: Option<Element>,
    raised: Option<Element>,
}
impl Drop for Borrow {
    fn drop(&mut self) {
        if let (Some(previous), Some(raised)) = (&self.sibling, &self.raised) {
            let still = Element::app(self.target).and_then(|a| a.get("AXFocusedWindow"));
            if frontmost() == Some(self.target) && still.as_ref() == Some(&raised.0) {
                previous.act("AXRaise");
                previous.set("AXMain", &CFBoolean::true_value().as_CFType());
            }
        }
        if let Some((pid, started)) = self.previous {
            if frontmost() == Some(self.target) && proc_info(pid).is_ok_and(|(t, _)| t == started) {
                activate_pid(pid);
                let from = Instant::now();
                while frontmost() == Some(self.target) && from.elapsed() < Duration::from_millis(100) {
                    thread::sleep(Duration::from_millis(4));
                }
            }
        }
    }
}

impl Native {
    /// One guarded entry for every Mac input: acting turn + window/tab/focus checks.
    pub(super) fn guard(&self, kind: Input) -> Result<InputTurn> {
        match kind {
            Input::Borrow => self.borrow_focus().map(InputTurn::Borrow),
            Input::Release => crate::engine::acting_lock::focus(false).map(InputTurn::Turn),
            Input::Target => {
                let turn = crate::engine::acting_lock::focus(false)?;
                self.input_here()?;
                Ok(InputTurn::Turn(turn))
            }
            Input::Keyboard => {
                let turn = crate::engine::acting_lock::focus(false)?;
                self.input_here()?;
                self.keyboard_here()?;
                Ok(InputTurn::Turn(turn))
            }
        }
    }

    fn focused_is_bound(&self) -> bool {
        let Some(focused) = self.app.as_ref().and_then(|a| a.get("AXFocusedWindow")) else { return false };
        let key = unsafe { CFHash(focused.as_CFTypeRef()) };
        self.bound.as_ref().and_then(|id| id.window.split_once(':')).and_then(|(_, k)| k.parse().ok()) == Some(key)
    }

    pub(super) fn borrow_focus(&self) -> Result<Borrow> {
        let mut turn = Borrow { _lock: crate::engine::acting_lock::focus(false)?, target: self.pid, previous: None, sibling: None, raised: None };
        if crate::engine::acting_lock::shared() {
            let pid = frontmost().ok_or("Cannot identify the foreground app")?;
            if pid == self.pid { turn.sibling = self.window(); }
            else { turn.previous = Some((pid, proc_info(pid)?.0)); }
            self.raise_bound()?;
            if pid != self.pid { activate_pid(self.pid); }
            let from = Instant::now();
            while (pid != self.pid && frontmost() != Some(self.pid)) || !self.focused_is_bound() {
                if from.elapsed() > Duration::from_millis(300) { return Err("Could not borrow focus".into()); }
                thread::sleep(Duration::from_millis(5));
            }
        }
        self.input_here()?;
        if let Some(previous) = &turn.sibling {
            turn.raised = self.window().filter(|w| w.0 != previous.0);
        }
        Ok(turn)
    }

    pub(super) fn keyboard_here(&self) -> Result<()> {
        if !crate::engine::acting_lock::shared() { return Ok(()); }
        self.input_here()?;
        let focused = self.app.as_ref().and_then(|a| a.get("AXFocusedWindow")).ok_or("No focused window")?;
        let key = unsafe { CFHash(focused.as_CFTypeRef()) };
        if self.bound.as_ref().and_then(|id| id.window.split_once(':')).and_then(|(_, k)| k.parse().ok()) != Some(key) {
            return Err("The focused window changed".into());
        }
        Ok(())
    }

    pub(super) fn input_here(&self) -> Result<()> {
        self.confirm_identity()?;
        if crate::engine::acting_lock::shared() {
            if let Some(tab) = &self.active_tab {
                if text(&tab.get("AXValue")).as_deref() != Some("1") { return Err("The selected tab changed.".into()); }
            }
        }
        Ok(())
    }
    /// Openfall's own mouse. The event names its window and the spot inside it and goes to that
    /// app alone, so the person's pointer stays where it is, and the window may be covered, on
    /// another desktop or behind the app the person is working in.
    ///
    /// An app in the background spends a plain press on coming forward. With Command down it
    /// takes the press as it is and stays where it is. The release comes without Command, and
    /// that is what a page goes by: a link opens as with any click, not in a new tab.
    pub(super) fn own_mouse_event(&self, kind: u32, at: CGPoint, win: &Win, front: bool, count: i64) -> Result<()> {
        unsafe {
            let button = match kind { 3 | 4 | 7 => 1, 25..=27 => SPARE, _ => 0 };
            let ev = CGEventCreateMouseEvent(ptr::null(), kind, at, button);
            if ev.is_null() { return Err("Could not create a click".into()); }
            let up = matches!(kind, 2 | 4 | 26);
            CGEventSetFlags(ev, self.modifiers | if front || up { 0 } else { COMMAND });
            CGEventSetIntegerValueField(ev, 1, count);
            if button == SPARE { CGEventSetIntegerValueField(ev, 3, i64::from(SPARE)); }
            let sent = self.to_window(ev, at, win);
            CFRelease(ev);
            sent
        }
    }
    /// The event that says that our own pointer is here now. Browsers take one that only moved from the
    /// person's own mouse alone. One that drags, with no button down, is pointing to them.
    pub(super) fn arrives(&self) -> u32 { if self.takes_own_mouse { 6 } else { 5 } }
    /// Our own pointer is here now, and stays. A window hands an event that drags only to what last took a press
    /// of that same button, and nobody knows which one that was: so it comes for each of them. Sent
    /// all at once the system makes one of them, and Chrome then hears nothing.
    pub(super) fn own_point(&self, at: CGPoint, win: &Win, front: bool) -> Result<()> {
        if !self.takes_own_mouse { return self.own_mouse_event(5, at, win, front, 0); }
        for (i, kind) in [27, 6, 7].into_iter().enumerate() {
            if i > 0 { thread::sleep(Duration::from_millis(8)); }
            self.own_mouse_event(kind, at, win, front, 0)?;
        }
        Ok(())
    }
    /// Address an event to a window and post it. Takes nothing over: the caller releases it.
    pub(super) unsafe fn to_window(&self, ev: *mut c_void, at: CGPoint, win: &Win) -> Result<()> {
        if crate::engine::acting_lock::shared() { self.input_here()?; }
        post_to_window(self.pid, win.number, win.rect, ev, at)
    }
    /// Mark all that a field holds, or put the cursor at its end, without a key. In the background some
    /// editors take no text before that, and arrow keys do something else there than one thinks: in an
    /// empty chat box they open the last message to change it.
    pub(super) fn mark(&self, el: &Element, all: bool) -> bool {
        let long = el.string("AXValue").map_or(0, |v| v.encode_utf16().count()) as isize;
        let range: [isize; 2] = if all { [0, long] } else { [long, 0] };
        unsafe {
            let v = AXValueCreate(4, range.as_ptr().cast());
            !v.is_null() && el.set("AXSelectedTextRange", &CFType::wrap_under_create_rule(v as CFTypeRef)) == 0
        }
    }
    /// Built like Chrome, and another app is in front.
    fn chrome_behind(&self) -> bool { self.takes_own_mouse && !self.gecko && frontmost() != Some(self.pid) }
    /// Select everything in the focused field. Command-A is a menu shortcut, and an app in the
    /// background may not run those.
    pub(super) fn select_all(&self) -> Result<()> {
        if frontmost() == Some(self.pid) { return self.press_chord("cmd+a"); }
        match self.cursor_in() { Some(el) => self.select_text(&el), None => self.select_by_keys() }
    }
    fn select_by_keys(&self) -> Result<()> {
        self.press_chord("cmd+down")?;
        self.press_chord("cmd+shift+up")
    }
    /// Put the cursor in a field and wait until it is there. A page that is still loading takes a
    /// third of a second for that, and keys sent earlier go to the page instead.
    pub(super) fn focus(&self, el: &Element) {
        el.set("AXFocused", &CFBoolean::true_value().as_CFType());
        let began = Instant::now();
        // A browser in the background never says that a field has it.
        if self.takes_own_mouse && frontmost() != Some(self.pid) {
            while began.elapsed() < Duration::from_millis(BEHIND[usize::from(self.gecko)]) && !truth(&el.get("AXFocused")) { thread::sleep(Duration::from_millis(5)); }
            return;
        }
        wait_for_focus(began, || el.get("AXFocused"), thread::sleep);
    }
    /// The text field that has the cursor now.
    pub(super) fn cursor_in(&self) -> Option<Element> {
        self.app.as_ref().and_then(|a| a.get("AXFocusedUIElement")).and_then(Element::from).filter(Element::writes)
    }
    fn is_secure(el: &Element) -> bool {
        el.string("AXRole").as_deref() == Some("AXSecureTextField")
            || el.string("AXSubrole").as_deref() == Some("AXSecureTextField")
    }
    fn utf16_to_byte(text: &str, u16_off: usize) -> Option<usize> {
        let mut units = 0usize;
        for (byte_idx, ch) in text.char_indices() {
            if units == u16_off { return Some(byte_idx); }
            units += ch.len_utf16();
        }
        (units == u16_off).then_some(text.len())
    }
    pub(super) fn focused_text_state(&self) -> Option<crate::engine::session::FocusedText> {
        let el = self.app.as_ref().and_then(|a| a.get("AXFocusedUIElement")).and_then(Element::from)?;
        if Self::is_secure(&el) {
            return Some(crate::engine::session::FocusedText { field: 0, text: String::new(), range: 0..0, secure: true, plain_edit: false });
        }
        if !el.writes() { return None; }
        let text = el.string("AXValue")?;
        let [loc, len]: [isize; 2] = axvalue(&el.get("AXSelectedTextRange"), 4)?;
        if loc < 0 || len < 0 { return None; }
        let start = Self::utf16_to_byte(&text, loc as usize)?;
        let end = Self::utf16_to_byte(&text, loc.checked_add(len)? as usize)?;
        let plain_edit = el.plain_text_field();
        Some(crate::engine::session::FocusedText { field: unsafe { CFHash(el.0.as_CFTypeRef()) }, text, range: start..end, secure: false, plain_edit })
    }
    pub(super) fn select_range(&self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: Option<&str>) -> Result<()> {
        let el = self.app.as_ref().and_then(|a| a.get("AXFocusedUIElement")).and_then(Element::from)
            .ok_or("No focused text field")?;
        if Self::is_secure(&el) { return Err("Never edit password fields".into()); }
        if !el.writes() { return Err("Focused control is not editable".into()); }
        let text = el.string("AXValue").ok_or("No readable text")?;
        if unsafe { CFHash(el.0.as_CFTypeRef()) } != before.field || text != before.text { return Err("Focused text changed".into()); }
        if with.is_some() && (!before.plain_edit || !el.plain_text_field()) { return Err("Cannot replace just the selection".into()); }
        let before_loc = text.get(..before.range.start).ok_or("Text range out of bounds")?.encode_utf16().count() as isize;
        let before_len = text.get(before.range.clone()).ok_or("Text range out of bounds")?.encode_utf16().count() as isize;
        if axvalue::<[isize; 2]>(&el.get("AXSelectedTextRange"), 4) != Some([before_loc, before_len]) {
            return Err("Selection changed".into());
        }
        if range.start > range.end || range.end > text.len()
            || !text.is_char_boundary(range.start) || !text.is_char_boundary(range.end) {
            return Err("Text range out of bounds".into());
        }
        let loc = text[..range.start].encode_utf16().count() as isize;
        let len = text[range.start..range.end].encode_utf16().count() as isize;
        let raw: [isize; 2] = [loc, len];
        let set = unsafe {
            let v = AXValueCreate(4, raw.as_ptr().cast());
            !v.is_null() && el.set("AXSelectedTextRange", &CFType::wrap_under_create_rule(v as CFTypeRef)) == 0
        };
        if !set { return Err("Could not set text selection range".into()); }
        let began = Instant::now();
        loop {
            if axvalue::<[isize; 2]>(&el.get("AXSelectedTextRange"), 4) == Some(raw) { break; }
            if began.elapsed() >= Duration::from_millis(60) { return Err("Text selection did not take effect".into()); }
            thread::sleep(Duration::from_millis(6));
        }
        if let Some(with) = with {
            let focused = self.cursor_in().ok_or("Focus moved")?;
            if focused.0 != el.0 || Self::is_secure(&el) || el.string("AXValue").as_ref() != Some(&text)
                || axvalue::<[isize; 2]>(&el.get("AXSelectedTextRange"), 4) != Some(raw) {
                return Err("Selection changed".into());
            }
            if el.set("AXSelectedText", &CFString::new(with).as_CFType()) != 0 { return Err("Could not replace selection".into()); }
        }
        Ok(())
    }
    /// After a press on a text field: the cursor is there, or in the field that the press opened, or it
    /// is put there now. One that `had` it before the press, such as the browser's own address bar,
    /// says nothing about that press.
    pub(super) fn cursor_into(&self, el: &Element, had: Option<Element>) {
        let within = |f: &Element| f.rect().zip(el.rect()).is_some_and(|([x, y, w, h], [a, b, c, d])| x >= a - 1. && y >= b - 1. && x + w <= a + c + 1. && y + h <= b + d + 1.);
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(60) {
            if truth(&el.get("AXFocused")) || self.cursor_in().is_some_and(|f| had.as_ref().is_none_or(|h| h.0 != f.0) || within(&f)) { return; }
            thread::sleep(Duration::from_millis(10));
        }
        self.focus(el);
    }
    /// Select all a field holds and wait until it is. Browsers do it a moment later, and what is
    /// typed before that is lost, or ends up in front of the old text.
    pub(super) fn select_text(&self, el: &Element) -> Result<()> {
        let front = frontmost() == Some(self.pid);
        // Its hint often reads as if it stood in it. Nothing is ever marked in such a field.
        let named = |v: &str| ["AXTitle", "AXDescription", "AXPlaceholderValue"].iter().any(|k| el.string(k).is_some_and(|n| crate::engine::session::hint(&n, v)));
        let empty = el.string("AXValue").is_none_or(|v| v.trim().is_empty() || named(&v));
        let there = |most: u64| {
            let began = Instant::now();
            loop {
                thread::sleep(Duration::from_millis(6));
                let range: Option<[isize; 2]> = axvalue(&el.get("AXSelectedTextRange"), 4);
                let holds = el.string("AXValue").map_or(0, |v| v.trim_end().encode_utf16().count()) as isize;
                match range {
                    Some([at, long]) if at == 0 && long >= holds => return true,
                    None if began.elapsed() >= Duration::from_millis(70) => return true,
                    _ if began.elapsed() >= Duration::from_millis(most) => return false,
                    _ => {}
                }
            }
        };
        let marked = self.mark(el, true);
        if !front {
            // One like Chrome says yes, and marks nothing where the text has several paragraphs. By keys it does.
            return if marked && (empty || !self.chrome_behind() || there(90)) { Ok(()) } else { self.select_by_keys() };
        }
        if marked && there(if empty { 20 } else { 60 }) { return Ok(()); }
        // Command-A only where that did not do.
        for most in if empty { &[30][..] } else { &[250, 400] } {
            self.press_chord("cmd+a")?;
            if there(*most) { break; }
        }
        Ok(())
    }
    /// The window to choose a file belongs to another program of the system, which hears nothing of keys that go to
    /// the app alone. So these go where a keyboard's go, and only while the app is in front.
    pub(super) fn give_path(&mut self, path: &str, had: &std::collections::HashSet<String>, gate: &dyn Gate) -> Result<()> { self.tell_path(path, Some(had), gate) }
    /// The window to save a file in goes to this folder.
    pub(super) fn go_to_folder(&mut self, folder: &str, gate: &dyn Gate) -> Result<()> { self.tell_path(folder, None, gate) }
    /// That sheet is a window of its own, and slides in: the same app, taken hold of anew before each key.
    /// Which field has the cursor is looked at each time besides.
    fn keys_follow(&mut self) -> Result<InputTurn> {
        let began = Instant::now();
        loop {
            match self.rebind_window().and_then(|_| self.guard(Input::Keyboard)) {
                Err(_) if began.elapsed() < Duration::from_millis(600) => thread::sleep(Duration::from_millis(20)),
                other => return other,
            }
        }
    }
    /// Does this stand in the last column of a file window, the one about the chosen file? The names to choose from lie in lists.
    fn previewed(&self, i: usize) -> bool {
        let up = |e: &Element| e.get("AXParent").and_then(Element::from);
        let mut at = self.handles.get(i).and_then(|(e, _)| up(e));
        for _ in 0..4 {
            let Some(e) = at else { return false };
            match e.string("AXRole").as_deref() {
                Some("AXBrowser") => return true,
                Some("AXScrollArea" | "AXGroup") if !truth(&e.get("AXSelected")) => at = up(&e),
                _ => return false,
            }
        }
        false
    }
    fn tell_path(&mut self, path: &str, had: Option<&std::collections::HashSet<String>>, gate: &dyn Gate) -> Result<()> {
        load_layout();
        // Presses that go this way count like a keyboard's: any beyond our own are the person's.
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" { fn CGEventSourceCounterForEventType(state: i32, kind: u32) -> u32; }
        let pressed = || unsafe { CGEventSourceCounterForEventType(1, 10) };
        let (before, ours) = (pressed(), std::cell::Cell::new(0u32));
        let press = |desk: &Self, code: u16, flags: u64, text: &[u16]| -> Result<()> {
            if frontmost() != Some(desk.pid) { return Err("Another app came to the front, so the file was not chosen.".into()); }
            gate.check()?;
            if gate.waiting() || crate::ui::show::stopped() { return Err("Stopped".into()); }
            if pressed().wrapping_sub(before) > ours.get() && frontmost() == Some(desk.pid) {
                return Err("You typed at the same time, so the rest was not typed".into());
            }
            ours.set(ours.get() + 1);
            for down in [true, false] {
                unsafe {
                    let ev = CGEventCreateKeyboardEvent(ptr::null(), code, down);
                    if ev.is_null() { return Err("Could not create a key press".into()); }
                    CGEventSetFlags(ev, flags);
                    if !text.is_empty() { CGEventKeyboardSetUnicodeString(ev, text.len(), text.as_ptr()); }
                    CGEventPost(0, ev);
                    CFRelease(ev);
                }
            }
            thread::sleep(Duration::from_millis(4));
            Ok(())
        };
        // "Go to the folder", the path, and Return: once for the path and once for the file.
        use crate::engine::session::{picker_selected, picker_wait};
        let old = self.read()?.into_iter().filter(|n| n.edit && n.focused).map(|n| n.key).collect::<Vec<_>>();
        {
            let _turn = self.guard(Input::Keyboard)?;
            press(self, char_code('g').ok_or("No key for g")?, 0x100000 | 0x20000, &[])?;
        }
        // The system names that field itself, in every language. In a browser it does not look like part of the page.
        let began = Instant::now();
        let key = loop {
            let (i, key) = picker_wait(self, gate, |nodes| nodes.iter().enumerate().find(|(_, n)| n.focused && n.edit && n.enabled && !old.contains(&n.key)
                && !crate::engine::risk::secret(n)).map(|(i, n)| (i, n.key.clone())))?;
            if self.file_field(i, true) { break key; }
            if began.elapsed() > Duration::from_secs(3) { return Err("The field for the folder did not come up.".into()); }
            gate.sleep(Duration::from_millis(35))?;
        };
        let mut chars = path.chars().peekable();
        let mut first = true;
        while first || chars.peek().is_some() {
            let _turn = self.keys_follow()?;
            if !self.read()?.iter().any(|n| n.key == key && n.focused && n.edit && n.enabled) {
                return Err("File path field lost focus.".into());
            }
            if first {
                press(self, char_code('a').ok_or("No key for a")?, 0x100000, &[])?;
                press(self, 51, 0, &[])?;
                first = false;
            }
            for c in chars.by_ref().take(16) {
                let mut b = [0; 2];
                press(self, 0, 0, c.encode_utf16(&mut b))?;
            }
        }
        let entered = |nodes: &[Node]| nodes.iter().any(|n| n.key == key && n.focused && n.value == path);
        picker_wait(self, gate, |nodes| entered(nodes).then_some(()))?;
        {
            let _turn = self.keys_follow()?;
            if crate::engine::acting_lock::shared() && !entered(&self.read()?) { return Err("File path changed.".into()); }
            press(self, 36, 0, &[])?;
        }
        let Some(had) = had else {
            picker_wait(self, gate, |nodes| (!nodes.iter().any(|n| n.key == key)).then_some(()))?;
            return self.rebind_window();
        };
        let file = std::path::Path::new(path).file_name().and_then(|f| f.to_str()).ok_or("Missing filename")?;
        let began = Instant::now();
        loop {
            // In columns, the last one shows the file that is chosen and nothing else.
            let there = picker_wait(self, gate, |nodes| if picker_selected(nodes, &key, file, had) { Some(None) } else {
                nodes.iter().position(|n| n.role == "text" && n.name == file && !had.contains(&n.key)).filter(|_| !nodes.iter().any(|n| n.key == key)).map(Some)
            })?;
            if there.is_none_or(|i| self.previewed(i)) { break; }
            if began.elapsed() > Duration::from_secs(3) { return Err("Could not verify the file selection.".into()); }
            gate.sleep(Duration::from_millis(35))?;
        }
        let _turn = self.keys_follow()?;
        if crate::engine::acting_lock::shared() {
            let nodes = self.read()?;
            if !picker_selected(&nodes, &key, file, had) && !nodes.iter().enumerate().any(|(i, n)| n.role == "text" && n.name == file && self.previewed(i)) {
                return Err("File selection changed.".into());
            }
        }
        press(self, 36, 0, &[])
    }
    /// The person's own pointer.
    pub(super) fn mouse(&self, kind: u32, at: CGPoint, count: i64) -> Result<()> {
        if matches!(kind, 1 | 3) {
            if crate::engine::acting_lock::shared() { self.input_here()?; }
            if !self.on_top((at.x, at.y)) { return Err("Another window covers that point".into()); }
        }
        unsafe {
            let ev = CGEventCreateMouseEvent(ptr::null(), kind, at, matches!(kind, 3 | 4) as u32);
            if ev.is_null() {
                return Err("Could not create a click".into());
            }
            // Always say which modifiers are down. Otherwise the ones the person is holding count:
            // a click with Control down is a right-click.
            CGEventSetFlags(ev, self.modifiers);
            CGEventSetIntegerValueField(ev, 1, count);
            CGEventPost(0, ev);
            CFRelease(ev);
        }
        Ok(())
    }
    pub(super) fn post_key(&self, code: u16, flags: u64) -> Result<()> {
        self.keyboard_here()?;
        self.post_key_raw(code, flags);
        Ok(())
    }
    fn post_key_raw(&self, code: u16, flags: u64) {
        unsafe {
            for down in [true, false] {
                let ev = CGEventCreateKeyboardEvent(ptr::null(), code, down);
                if ev.is_null() {
                    continue;
                }
                CGEventSetFlags(ev, flags | self.modifiers);
                CGEventPostToPid(self.pid, ev);
                CFRelease(ev);
            }
        }
        thread::sleep(Duration::from_millis(4));
    }
    /// Return. Where that sends a message, a break inside the text is written as people do it, with Shift, and in
    /// the Mac's own Messages with Option. The `last` one, with nothing behind it, is meant to send.
    fn line_break(&self, last: bool) -> Result<()> {
        self.post_key(36, if !self.soft || last { 0 } else if self.name == "Messages" { 0x80000 } else { 0x20000 })
    }
    /// Type one key at a time, at a quick person's pace. Stops at once when asked to, or when
    /// the person starts typing in the same app.
    pub(super) fn type_text(&self, text: &str) -> Result<()> {
        let began = Instant::now();
        if self.chrome_behind() { return self.type_units(text, began); }
        let (all, mut breaks) = (text.matches('\n').count(), 0);
        for (key, gap) in crate::platform::rhythm::beats(text) {
            self.may_type(began)?;
            match key.as_str() {
                "\n" => { breaks += 1; self.line_break(breaks == all && text.ends_with('\n'))? }
                "\t" => self.post_key(48, 0)?,
                _ => {
                    let units: Vec<u16> = key.encode_utf16().collect();
                    let held = gap.mul_f64(0.4);
                    for down in [true, false] {
                        unsafe {
                            let ev = CGEventCreateKeyboardEvent(ptr::null(), 0, down);
                            if ev.is_null() { return Err("Could not create a key press".into()); }
                            CGEventSetFlags(ev, self.modifiers);
                            CGEventKeyboardSetUnicodeString(ev, units.len(), units.as_ptr());
                            CGEventPostToPid(self.pid, ev);
                            CFRelease(ev);
                        }
                        if down { thread::sleep(held); }
                    }
                    thread::sleep(gap.saturating_sub(held).max(Duration::from_millis(3)));
                    continue;
                }
            }
            thread::sleep(gap);
        }
        Ok(())
    }
    /// One like Chrome that is in the background drops every key that writes more than one unit, such as 👍 or स्ते,
    /// or two letters at once: to it those come from an input method, and only the window in front has one. So here
    /// each unit is a key of its own. They are joined again as they arrive.
    fn type_units(&self, text: &str, began: Instant) -> Result<()> {
        let (all, mut breaks) = (text.matches('\n').count(), 0);
        for c in text.chars() {
            self.may_type(began)?;
            match c { '\n' => { breaks += 1; self.line_break(breaks == all && text.ends_with('\n'))?; continue; } '\t' => { self.post_key(48, 0)?; continue; } _ => {} }
            for unit in c.encode_utf16(&mut [0; 2]) {
                for down in [true, false] {
                    unsafe {
                        let ev = CGEventCreateKeyboardEvent(ptr::null(), 0, down);
                        if ev.is_null() { return Err("Could not create a key press".into()); }
                        CGEventSetFlags(ev, self.modifiers);
                        CGEventKeyboardSetUnicodeString(ev, 1, unit);
                        CGEventPostToPid(self.pid, ev);
                        CFRelease(ev);
                    }
                }
                thread::sleep(Duration::from_micros(UNIT));
            }
        }
        Ok(())
    }
    pub(super) fn may_type(&self, began: Instant) -> Result<()> {
        self.keyboard_here()?;
        if crate::ui::show::stopped() { return Err("Stopped".into()); }
        // 10 is key-down, from the real keyboard only.
        let theirs = unsafe { CGEventSourceSecondsSinceLastEventType(1, 10) };
        if theirs < began.elapsed().as_secs_f64() && frontmost() == Some(self.pid) {
            return Err("You typed at the same time, so the rest was not typed".into());
        }
        Ok(())
    }
    pub(super) fn chord(&self, keys: &str) -> Result<()> {
        if keys.eq_ignore_ascii_case("cmd+a") { return self.select_all(); }
        self.press_chord(keys)
    }
    fn parse_chord(keys: &str) -> Result<(u16, u64)> {
        let c = keys::parse(keys)?;
        // The person may have switched layouts since the last chord.
        load_layout();
        let mut flags = 0u64;
        if c.mods.cmd {
            flags |= 0x100000
        }
        if c.mods.shift {
            flags |= 0x20000
        }
        if c.mods.alt {
            flags |= 0x80000
        }
        if c.mods.ctrl {
            flags |= 0x40000
        }
        let code = match c.key {
            Key::Named(n) => named_code(n),
            Key::Char(ch) => {
                if ch.is_ascii_uppercase() {
                    flags |= 0x20000
                }
                char_code(ch.to_ascii_lowercase()).ok_or_else(|| format!("No key for {ch:?}"))?
            }
        };
        Ok((code, flags))
    }
    fn press_chord(&self, keys: &str) -> Result<()> {
        let (code, flags) = Self::parse_chord(keys)?;
        self.post_key(code, flags)
    }
    /// Only when the caller already verified process/foreground state with no open window.
    pub(super) fn press_chord_raw(&self, keys: &str) -> Result<()> {
        let (code, flags) = Self::parse_chord(keys)?;
        self.post_key_raw(code, flags);
        Ok(())
    }
}

#[test]
fn selection_offsets_skip_surrogate_halves() {
    assert_eq!(Native::utf16_to_byte("a🍎b", 2), None);
    assert_eq!(Native::utf16_to_byte("a🍎b", 3), Some(5));
}
