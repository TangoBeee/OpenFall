use super::*;

pub(super) fn mouse(flags: u32) -> Result<()> { mouse_by(flags, (0, 0), 0) }
/// The mouse itself, moved by so much (flag 1), or its wheel (flag 0x800, 120 for each notch).
pub(super) fn mouse_by(flags: u32, (dx, dy): (i32, i32), wheel: i32) -> Result<()> {
    let input = Input {
        kind: 0,
        data: InputData { mouse: MouseInput { dx, dy, data: wheel as u32, flags, time: 0, extra: 0 } },
    };
    if unsafe { SendInput(1, &input, std::mem::size_of::<Input>() as i32) } == 0 {
        return Err("Windows refused mouse input".into());
    }
    Ok(())
}

/// One key by its numbers: the one that apps go by, and the one that games do.
pub(super) fn one_key(vk: u16, scan: u16, flags: u32) -> Result<()> {
    let input = Input { kind: 1, data: InputData { keyboard: KeyboardInput { vk, scan, flags, time: 0, extra: 0 } } };
    if unsafe { SendInput(1, &input, std::mem::size_of::<Input>() as i32) } != 1 {
        return Err("Windows refused keyboard input".into());
    }
    Ok(())
}

/// Text goes in as text, and not as keys: which key makes a letter depends on the keyboard layout of
/// the app in front, and many letters have no key there at all.
pub(super) fn letters(text: &str) -> Result<()> {
    let key = |scan, flags| Input { kind: 1, data: InputData { keyboard: KeyboardInput { vk: 0, scan, flags, time: 0, extra: 0 } } };
    // KEYEVENTF_UNICODE, and with KEYEVENTF_KEYUP.
    let keys: Vec<Input> = text.encode_utf16().flat_map(|unit| [key(unit, 4), key(unit, 4 | 2)]).collect();
    if unsafe { SendInput(keys.len() as u32, keys.as_ptr(), std::mem::size_of::<Input>() as i32) } as usize != keys.len() {
        return Err("Windows refused keyboard input".into());
    }
    Ok(())
}

pub(super) fn click(el: &UIElement) -> Result<()> {
    if let Ok(p) = el.get_pattern::<UIInvokePattern>() {
        return p.invoke().map_err(err);
    }
    if let Ok(p) = el.get_pattern::<UITogglePattern>() {
        return p.toggle().map_err(err);
    }
    if let Ok(p) = el.get_pattern::<UISelectionItemPattern>() {
        return p.select().map_err(err);
    }
    if let Ok(p) = el.get_pattern::<UIExpandCollapsePattern>() {
        // A click on an open list closes it. Something with nothing in it does neither.
        match p.get_state() {
            Ok(ExpandCollapseState::Expanded) => return p.collapse().map_err(err),
            Ok(ExpandCollapseState::LeafNode) => {}
            _ => return p.expand().map_err(err),
        }
    }
    if matches!(el.get_control_type(), Ok(ControlType::Edit | ControlType::Document)) {
        return el.set_focus().map_err(err);
    }
    // Every element has this pattern, and without an action of its own it does nothing and says yes.
    if let Some(p) = el.get_pattern::<UILegacyIAccessiblePattern>().ok().filter(|p| p.get_default_action().is_ok_and(|a| !a.is_empty())) {
        return p.do_default_action().map_err(err);
    }
    Err("This element has no click action in UI Automation".into())
}

impl Native {
    pub(super) fn voice_field(&self) -> Option<usize> {
        let el = self.ui().ok()?.get_focused_element().ok()?;
        if el.get_process_id().ok()? != self.pid || is_password_or_unknown(el.is_password()) { return None; }
        Some(field_hash(&key(&el)?))
    }

    fn focused_editable(&self) -> Option<(UIElement, bool)> {
        let el = self.ui().ok()?.get_focused_element().ok()?;
        if el.get_process_id().ok() != Some(self.pid) { return None; }
        if is_password_or_unknown(el.is_password()) { return Some((el, true)); }
        let kind = el.get_control_type().ok()?;
        if !matches!(kind, ControlType::Edit | ControlType::Document | ControlType::ComboBox) { return None; }
        if el.get_pattern::<UIValuePattern>().is_ok_and(|p| p.is_readonly().ok() == Some(true)) { return None; }
        Some((el, false))
    }

    pub(super) fn focused_text_state(&self) -> Option<crate::engine::session::FocusedText> {
        use uiautomation::types::{TextAttribute, TextPatternRangeEndpoint};
        let (el, secure) = self.focused_editable()?;
        if secure {
            return Some(crate::engine::session::FocusedText {
                field: 0, text: String::new(), range: 0..0, secure: true, plain_edit: false,
            });
        }
        let pat = el.get_pattern::<UITextPattern>().ok()?;
        let doc = pat.get_document_range().ok()?;
        if doc.get_attribute_value(TextAttribute::IsReadOnly).ok().and_then(|v| -> Option<bool> { v.try_into().ok() }) == Some(true) {
            return None;
        }
        let text = doc.get_text(200_000).ok()?;
        let sels = pat.get_selection().ok()?;
        if sels.len() != 1 { return None; }
        let sel = &sels[0];
        let prefix = pat.get_document_range().ok()?;
        prefix.move_endpoint_by_range(TextPatternRangeEndpoint::End, sel, TextPatternRangeEndpoint::Start).ok()?;
        let start = prefix.get_text(200_000).ok()?.len();
        let selected = sel.get_text(200_000).ok()?;
        let end = start.checked_add(selected.len())?;
        if end > text.len() || !text.is_char_boundary(start) || !text.is_char_boundary(end) || &text[start..end] != selected {
            return None;
        }
        let field = field_hash(&key(&el)?);
        Some(crate::engine::session::FocusedText { field, text, range: start..end, secure: false, plain_edit: false })
    }

    fn text_range_of(&self, el: &UIElement, text: &str, range: std::ops::Range<usize>) -> Result<uiautomation::patterns::UITextRange> {
        use uiautomation::types::{TextPatternRangeEndpoint, TextUnit};
        let pat = el.get_pattern::<UITextPattern>().map_err(err)?;
        let doc = pat.get_document_range().map_err(err)?;
        let r = pat.get_document_range().map_err(err)?;
        r.move_endpoint_by_range(TextPatternRangeEndpoint::End, &doc, TextPatternRangeEndpoint::Start).map_err(err)?;
        let end_chars = byte_to_char(text, range.end).ok_or("Text range out of bounds")? as i32;
        let start_chars = byte_to_char(text, range.start).ok_or("Text range out of bounds")? as i32;
        if end_chars > 0 {
            r.move_endpoint_by_unit(TextPatternRangeEndpoint::End, TextUnit::Character, end_chars).map_err(err)?;
        }
        if start_chars > 0 {
            r.move_endpoint_by_unit(TextPatternRangeEndpoint::Start, TextUnit::Character, start_chars).map_err(err)?;
        }
        Ok(r)
    }

    pub(super) fn select_range(&self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> {
        let (el, secure) = self.focused_editable().ok_or("No focused text field")?;
        if secure { return Err("Never edit password fields".into()); }
        let now = self.focused_text_state().ok_or("No readable text")?;
        if now != *before { return Err("Focused text changed".into()); }
        if range.start > range.end || range.end > before.text.len()
            || !before.text.is_char_boundary(range.start) || !before.text.is_char_boundary(range.end) {
            return Err("Text range out of bounds".into());
        }
        let target = self.text_range_of(&el, &before.text, range.clone())?;
        target.select().map_err(err)?;
        let began = Instant::now();
        loop {
            if self.focused_text_state().is_some_and(|ft| !ft.secure && ft.field == before.field && ft.text == before.text && ft.range == range) {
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
        use uiautomation::types::TextAttribute;
        if self.focused_text_state().as_ref() != Some(field) { return Err("Focus moved.".into()); }
        let (el, secure) = self.focused_editable().ok_or("Focus moved.")?;
        if secure { return Err("Never edit password fields".into()); }
        let sample = sample_range(&field.text, range).ok_or("No text run.")?;
        let first_end = sample.start + field.text[sample.start..].chars().next().ok_or("No text run.")?.len_utf8();
        let whole = self.text_range_of(&el, &field.text, sample.clone())?;
        let first = if first_end < sample.end { Some(self.text_range_of(&el, &field.text, sample.start..first_end)?) } else { None };
        let read_attr = |r: &uiautomation::patterns::UITextRange, attr: TextAttribute| -> Option<String> {
            let v = r.get_attribute_value(attr).ok()?;
            match attr {
                TextAttribute::FontName => v.get_string().ok(),
                TextAttribute::FontSize => { let n: f64 = v.try_into().ok()?; Some(format!("{n:.2}")) }
                TextAttribute::IsItalic => { let b: bool = v.try_into().ok()?; Some(b.to_string()) }
                _ => { let n: i32 = v.try_into().ok()?; Some(n.to_string()) }
            }
        };
        let attrs = [
            TextAttribute::FontName,
            TextAttribute::FontSize,
            TextAttribute::FontWeight,
            TextAttribute::IsItalic,
            TextAttribute::UnderlineStyle,
            TextAttribute::ForegroundColor,
        ];
        let mut style = Vec::new();
        for attr in attrs {
            let base = first.as_ref().map_or_else(|| read_attr(&whole, attr), |f| read_attr(f, attr));
            let Some(val) = base else { continue };
            if first.is_some() && read_attr(&whole, attr).as_deref() != Some(val.as_str()) {
                return Err("Selection has mixed formatting.".into());
            }
            style.push(format!("{attr:?}={val}"));
        }
        if style.is_empty() { Ok(TextFormat::Unavailable) } else { Ok(TextFormat::Style(style.join(";"))) }
    }
}

/// The text fields that Windows has had from the start take a message for "select everything", and most of
/// them no key. The one with the cursor in this window is told, never one for a password.
pub(super) fn select_old_field(window: isize) -> bool {
    #[repr(C)]
    #[derive(Default)]
    struct Threads { size: u32, flags: u32, active: isize, focus: isize, capture: isize, menu: isize, moving: isize, caret: isize, at: [i32; 4] }
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn GetGUIThreadInfo(thread: u32, info: *mut Threads) -> i32;
        fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        fn SendMessageTimeoutW(hwnd: isize, message: u32, w: usize, l: isize, flags: u32, ms: u32, out: *mut usize) -> isize;
    }
    let mut info = Threads { size: std::mem::size_of::<Threads>() as u32, ..Default::default() };
    // SAFETY: the structure has the size that it names, and none of the messages carries a pointer.
    unsafe {
        let thread = GetWindowThreadProcessId(window, std::ptr::null_mut());
        if thread == 0 || GetGUIThreadInfo(thread, &mut info) == 0 || info.focus == 0 { return false; }
        let field = info.focus;
        const PASSWORD: i32 = 0x20;
        if !super::class(field).to_lowercase().contains("edit") || GetWindowLongW(field, -16) & PASSWORD != 0 { return false; }
        // An app that hangs does not hold up everything else.
        let tell = |message, w, l| { let mut out = 0; (SendMessageTimeoutW(field, message, w, l, 2, 500, &mut out) != 0).then_some(out) };
        let (length_of, selected, select) = (0x0e, 0xb0, 0xb1);
        let Some(length) = tell(length_of, 0, 0).filter(|n| *n > 0) else { return false };
        if tell(select, 0, -1).is_none() { return false; }
        let Some(now) = tell(selected, 0, 0) else { return false };
        // Both ends in one number. It has no room for a long text, and then says so.
        now as u32 == u32::MAX || now & 0xffff == 0 && (now >> 16) & 0xffff >= length
    }
}
