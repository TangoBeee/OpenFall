use super::*;

impl Native {
    pub(super) fn remote(&mut self, rect: [f64; 4]) -> Result<&portal::Remote> {
        if self.remote.is_none() {
            let app = self.app.clone();
            let mut remote = portal::Remote::start(&app)?;
            if !remote.matches(rect) {
                // The one remembered for this app was another window of it.
                portal::forget(&app);
                remote = portal::Remote::start(&app)?;
            }
            // The chooser authorizes a window but does not give us an AT-SPI
            // id. Reject known ambiguity before applying this window's masks.
            let bus = self.bus()?;
            let target = self.win.as_ref().ok_or("Attach first")?;
            for (app, _) in apps(bus)? {
                for id in children(&proxy(bus, &app, ACCESS)?) {
                    if id != *target && bounds(bus, &id, Place::Screen).is_some_and(|r| remote.matches(r)) {
                        return Err("Another window has the same size. Resize the attached window and try again.".into());
                    }
                }
            }
            self.confirm_identity()?;
            self.remote = Some(remote);
        }
        let win = self.win.as_ref().ok_or("Attach first")?;
        if !self.remote.as_ref().is_some_and(|s| s.matches(rect)) || self.extents()? != rect
            || state(&proxy(self.bus()?, win, ACCESS)?) & ACTIVE == 0
        {
            self.remote = None;
            return Err("Select the attached window in the Wayland portal and keep it active".into());
        }
        if crate::ui::show::stopped() {
            return Err("Stopped".into());
        }
        self.remote.as_ref().ok_or_else(|| "Wayland session ended".into())
    }
    /// One key on Wayland, for the window that has the keyboard. The caller has made sure that it is the attached one.
    pub(super) fn key(&mut self, mods: u32, sym: i32) -> Result<()> {
        if self.keys.is_none() {
            self.keys = Some(portal::Keys::start()?);
            // The question of the desktop had the keyboard. It goes back to the window a moment later.
            for _ in 0..50 {
                if self.keyboard_target().is_ok() { break; }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        if crate::ui::show::stopped() { return Err("Stopped".into()); }
        self.keyboard_target()?;
        self.keys.as_ref().ok_or("Wayland session ended")?.press(mods, sym)
    }
    /// Bring the window to the front, where keys go. Only an X11 desktop lets one app ask for that.
    pub(super) fn front(&self) -> Result<()> {
        if wayland() || self.keyboard_target().is_ok() { return Ok(()); }
        x11::raise(self.pid()?, &self.title);
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(20));
            if self.keyboard_target().is_ok() { return Ok(()); }
        }
        self.keyboard_target()
    }
    /// A browser moves the focus a moment after it has said yes. Keys before that go elsewhere.
    pub(super) fn wait_for_focus(&self, id: &Id) -> Result<()> {
        for _ in 0..40 {
            if state(&proxy(self.bus()?, id, ACCESS)?) & FOCUSED != 0 { return Ok(()); }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err("The app would not take focus".into())
    }
    pub(super) fn keyboard_target(&self) -> Result<()> {
        self.confirm_identity()?;
        let win = self.win.as_ref().ok_or("Attach first")?;
        if state(&proxy(self.bus()?, win, ACCESS)?) & ACTIVE == 0 {
            return Err("Focus the attached window before typing".into());
        }
        Ok(())
    }

    pub(super) fn type_text(&mut self, text: &str) -> Result<()> {
        if wayland() {
            let (all, mut breaks) = (text.matches('\n').count(), 0);
            for (key, gap) in crate::platform::rhythm::beats(text) {
                for ch in key.chars() {
                breaks += usize::from(ch == '\n');
                let shift = ch == '\n' && self.soft && !(breaks == all && text.ends_with('\n'));
                let sym = match ch {
                    '\n' => 0xff0d,
                    '\t' => 0xff09,
                    c if c.is_control() => return Err("Unsupported control character".into()),
                    c if c as u32 <= 255 => c as i32,
                    c => 0x01000000 | c as i32,
                };
                self.keyboard_target()?;
                self.key(u32::from(shift), sym)?;
                }
                std::thread::sleep(gap);
            }
            return Ok(());
        }
        self.front()?;
        let all = text.matches('\n').count();
        for (n, line) in text.split('\n').enumerate() {
            if n > 0 {
                self.press(if self.soft && !(n == all && line.is_empty()) { "shift+enter" } else { "enter" })?;
            }
            if !line.is_empty() {
                for (key, gap) in crate::platform::rhythm::beats(line) {
                    if crate::ui::show::stopped() { return Err("Stopped".into()); }
                    self.keyboard_target()?;
                    self.dec()?.call::<_, _, ()>("GenerateKeyboardEvent", &(0i32, key.as_str(), 4u32)).map_err(e)?; // KEY_STRING
                    std::thread::sleep(gap);
                }
            }
        }
        Ok(())
    }

    pub(super) fn focused_editable(&self) -> Option<(Id, bool, Vec<String>)> {
        self.focused_field_for(false)
    }

    pub(super) fn voice_field(&self) -> Option<usize> {
        let (id, secure, _) = self.focused_field_for(true)?;
        (!secure).then(|| field_hash(&format!("{}{}",id.0,id.1.as_str())))
    }

    fn focused_field_for(&self, keyboard: bool) -> Option<(Id, bool, Vec<String>)> {
        let bus = self.bus().ok()?;
        let check = |id: &Id| -> FocusCheck<Vec<String>> {
            let Ok(p) = proxy(bus, id, ACCESS) else { return FocusCheck::NotFocused };
            let bits = states(&p)[0];
            if bits & FOCUSED == 0 { return FocusCheck::NotFocused; }
            let role = role(&p);
            if role.contains("password") || role.is_empty() { return FocusCheck::Password; }
            if keyboard { return FocusCheck::Editable(Vec::new()); }
            if bits & EDITABLE == 0 { return FocusCheck::NotFocused; }
            let ifaces: Vec<String> = p.call("GetInterfaces", &()).unwrap_or_default();
            if ifaces.iter().any(|s| s == TEXT) { FocusCheck::Editable(ifaces) } else { FocusCheck::NotFocused }
        };
        let focused_handles: Vec<Id> = self.handles.iter().filter(|h| h.focused).map(|h| h.id.clone()).collect();
        let other_handles: Vec<Id> = self.handles.iter().filter(|h| !h.focused).map(|h| h.id.clone()).collect();
        let win = self.win.as_ref()?.clone();
        let found = find_focused(
            &mut self.focused_field.borrow_mut(),
            &focused_handles,
            &other_handles,
            check,
            |probe| {
                let start = Instant::now();
                let mut stack = vec![win];
                let mut visited = 0usize;
                while let Some(id) = stack.pop() {
                    visited += 1;
                    if visited > 4000 || start.elapsed() > Duration::from_millis(400) { break; }
                    match probe(&id) {
                        FocusCheck::Editable(ifaces) => return Some((id, false, Some(ifaces))),
                        FocusCheck::Password => return Some((id, true, None)),
                        FocusCheck::NotFocused => {}
                    }
                    let Ok(p) = proxy(bus, &id, ACCESS) else { continue };
                    stack.extend(children(&p).into_iter().take(200).rev());
                }
                None
            },
        )?;
        Some((found.0, found.1, found.2.unwrap_or_default()))
    }

    /// Read text and selection from a known field Id, verifying it is still focused and not a password field.
    pub(super) fn read_text_of(&self, id: &Id) -> Option<crate::engine::session::FocusedText> {
        let bus = self.bus().ok()?;
        let p = proxy(bus, id, ACCESS).ok()?;
        let bits = states(&p)[0];
        if bits & FOCUSED == 0 { return None; }
        if role(&p).contains("password") {
            return Some(crate::engine::session::FocusedText {
                field: 0, text: String::new(), range: 0..0, secure: true, plain_edit: false,
            });
        }
        let t = proxy(bus, id, TEXT).ok()?;
        let count = t.get_property::<i32>("CharacterCount").ok()?;
        if !(0..=200_000).contains(&count) { return None; }
        let text: String = t.call("GetText", &(0i32, count)).ok()?;
        let n_sel: i32 = t.call("GetNSelections", &()).unwrap_or(0);
        if n_sel > 1 { return None; }
        let (s_off, e_off) = if n_sel == 1 {
            let (a, b): (i32, i32) = t.call("GetSelection", &(0i32,)).ok()?;
            (a.min(b), a.max(b))
        } else {
            let c: i32 = t.get_property("CaretOffset").ok()?;
            (c, c)
        };
        if s_off < 0 || e_off < s_off { return None; }
        let start = char_to_byte(&text, s_off as usize)?;
        let end = char_to_byte(&text, e_off as usize)?;
        let field = field_hash(&format!("{}{}", id.0, id.1.as_str()));
        Some(crate::engine::session::FocusedText { field, text, range: start..end, secure: false, plain_edit: false })
    }

    pub(super) fn focused_text_state(&self) -> Option<crate::engine::session::FocusedText> {
        let (id, secure, _) = self.focused_editable()?;
        if secure {
            return Some(crate::engine::session::FocusedText {
                field: 0, text: String::new(), range: 0..0, secure: true, plain_edit: false,
            });
        }
        self.read_text_of(&id)
    }

    pub(super) fn select_range(&self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> {
        let bus = self.bus()?;
        let (id, secure, _) = self.focused_editable().ok_or("No focused text field")?;
        if secure { return Err("Never edit password fields".into()); }
        let now = self.read_text_of(&id).ok_or("No readable text")?;
        if now != *before { return Err("Focused text changed".into()); }
        if range.start > range.end || range.end > before.text.len()
            || !before.text.is_char_boundary(range.start) || !before.text.is_char_boundary(range.end) {
            return Err("Text range out of bounds".into());
        }
        let s_off = byte_to_char(&before.text, range.start).ok_or("Text range out of bounds")? as i32;
        let e_off = byte_to_char(&before.text, range.end).ok_or("Text range out of bounds")? as i32;
        let t = proxy(bus, &id, TEXT)?;
        let n_sel: i32 = t.call("GetNSelections", &()).unwrap_or(0);
        let ok = if s_off == e_off {
            for _ in 0..n_sel.max(0) { let _ = t.call::<_, _, bool>("RemoveSelection", &(0i32,)); }
            t.call::<_, _, bool>("SetCaretOffset", &(s_off,)).unwrap_or(false)
        } else if n_sel > 0 {
            t.call::<_, _, bool>("SetSelection", &(0i32, s_off, e_off)).unwrap_or(false)
        } else {
            t.call::<_, _, bool>("AddSelection", &(s_off, e_off)).unwrap_or(false)
        };
        if !ok { return Err("Could not set text selection range".into()); }
        let began = Instant::now();
        loop {
            if self.read_text_of(&id).is_some_and(|ft| !ft.secure && ft.field == before.field && ft.text == before.text && ft.range == range) {
                return Ok(());
            }
            if began.elapsed() >= Duration::from_millis(250) {
                return Err("Text selection did not take effect".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub(super) fn format_at(&self, field: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<crate::engine::session::TextFormat> {
        use crate::engine::session::TextFormat;
        if self.focused_text_state().as_ref() != Some(field) { return Err("Focus moved.".into()); }
        let (id, secure, _) = self.focused_editable().ok_or("Focus moved.")?;
        if secure { return Err("Never edit password fields".into()); }
        let sample = sample_range(&field.text, range).ok_or("No text run.")?;
        let s_off = byte_to_char(&field.text, sample.start).ok_or("Text range out of bounds")? as i32;
        let e_off = byte_to_char(&field.text, sample.end).ok_or("Text range out of bounds")? as i32;
        let t = proxy(self.bus()?, &id, TEXT)?;
        let Ok((attrs, run_start, run_end)) = t.call::<_, _, (std::collections::HashMap<String, String>, i32, i32)>("GetAttributes", &(s_off,)) else {
            return Ok(TextFormat::Unavailable);
        };
        if run_start > s_off || run_end < e_off {
            return Err("Selection has mixed formatting.".into());
        }
        let mut pairs: Vec<(String, String)> = attrs.into_iter().collect();
        pairs.sort();
        Ok(TextFormat::Style(pairs.into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(";")))
    }
}

/// Lightweight AT-SPI + X11 probe for Learn by watching on Linux.
/// Never walks the whole window like `desk.read()` does: asks only for the focused control
/// and (on X11 clicks) the single control at `(x, y)` via `GetAccessibleAtPoint`.
pub(crate) struct WatchProbe {
    bus: Option<Connection>,
    pointer: Option<x11::PointerWatch>,
    last_focused: Option<Id>,
    last_win: Option<Id>,
    last_doc: Option<(Id, Id)>,
}

impl WatchProbe {
    pub(crate) fn new() -> Self {
        let pointer = (!wayland()).then(x11::PointerWatch::open).flatten();
        Self { bus: connect().ok(), pointer, last_focused: None, last_win: None, last_doc: None }
    }

    pub(crate) fn has_x11_pointer(&self) -> bool {
        self.pointer.is_some()
    }

    pub(crate) fn poll_x11(&mut self) -> x11::WatchPoll {
        self.pointer.as_mut().map_or_else(Default::default, x11::PointerWatch::poll)
    }

    /// Return `(app_name, window_title, win_id)` of the active window without reading its controls.
    pub(crate) fn active_window(&mut self) -> Option<(String, String, Id)> {
        if self.bus.is_none() {
            self.bus = connect().ok();
        }
        let bus = self.bus.as_ref()?;
        let found = window(bus, |_, _, s| s & ACTIVE != 0).ok()??;
        let app = known_as(&found.name).unwrap_or(found.name);
        if self.last_win.as_ref() != Some(&found.win) {
            self.last_win = Some(found.win.clone());
            self.last_focused = None;
            self.last_doc = None;
        }
        Some((app, found.title, found.win))
    }

    /// Read the active browser page URL via AT-SPI Document/address bar, the same way `Native::document_url` does.
    pub(crate) fn document_url(&mut self, app: &str, win: &Id) -> Option<String> {
        let bus = self.bus.as_ref()?;
        desktop::read_document_url(bus, app, win, &mut self.last_doc)
    }

    /// Ask AT-SPI for the single control at screen point `(x, y)` without reading its value.
    pub(crate) fn control_at_point(&self, win: &Id, x: i32, y: i32) -> Option<(String, String, bool)> {
        let bus = self.bus.as_ref()?;
        let id: Id = proxy(bus, win, COMPONENT).ok()?.call("GetAccessibleAtPoint", &(x, y, 0u32)).ok()?;
        let p = proxy(bus, &id, ACCESS).ok()?;
        let raw_role = role(&p);
        let secure = raw_role.contains("password");
        let simple = simple_role(&raw_role);
        let label = name(&p);
        Some((if simple.is_empty() { raw_role } else { simple.to_owned() }, label, secure))
    }

    /// Ask AT-SPI only for the focused control (checking the cached focused node first).
    /// Never reads the text value of a password or sensitive field.
    pub(crate) fn focused_control(&mut self, win: &Id) -> Option<(String, String, bool, Option<String>)> {
        let bus = self.bus.as_ref()?;
        let is_focused = |id: &Id| -> Option<(String, String, bool)> {
            let p = proxy(bus, id, ACCESS).ok()?;
            if states(&p)[0] & FOCUSED == 0 {
                return None;
            }
            let raw_role = role(&p);
            let secure = raw_role.contains("password");
            let simple = simple_role(&raw_role);
            let label = name(&p);
            Some((if simple.is_empty() { raw_role } else { simple.to_owned() }, label, secure))
        };
        let (id, r, label, secure) = if let Some(cached) = self.last_focused.clone() {
            if let Some((r, l, s)) = is_focused(&cached) {
                (cached, r, l, s)
            } else {
                self.last_focused = None;
                self.find_focused_in(win, &is_focused)?
            }
        } else {
            self.find_focused_in(win, &is_focused)?
        };
        self.last_focused = Some(id.clone());
        let cref = crate::agent::watch::ControlRef {
            role: r.clone(),
            label: label.clone(),
            place: Default::default(),
            secure,
        };
        if crate::agent::watch::record::is_sensitive_control(&cref) {
            return Some((r, label, true, None));
        }
        let text = if matches!(r.as_str(), "textfield" | "textarea" | "combobox" | "edit" | "document" | "text" | "entry" | "search") {
            proxy(bus, &id, TEXT).ok().and_then(|t| {
                let count = t.get_property::<i32>("CharacterCount").ok()?;
                if !(0..=200_000).contains(&count) { return None; }
                let s: String = t.call("GetText", &(0i32, count)).ok()?;
                (!s.is_empty()).then_some(s)
            })
        } else {
            None
        };
        Some((r, label, false, text))
    }

    fn find_focused_in(
        &self,
        win: &Id,
        check: &dyn Fn(&Id) -> Option<(String, String, bool)>,
    ) -> Option<(Id, String, String, bool)> {
        let bus = self.bus.as_ref()?;
        let start = Instant::now();
        let mut stack = vec![win.clone()];
        let mut visited = 0usize;
        while let Some(id) = stack.pop() {
            visited += 1;
            if visited > 1500 || start.elapsed() > Duration::from_millis(120) {
                break;
            }
            if let Some((r, l, s)) = check(&id) {
                return Some((id, r, l, s));
            }
            let Ok(p) = proxy(bus, &id, ACCESS) else { continue };
            stack.extend(children(&p).into_iter().take(120).rev());
        }
        None
    }
}
