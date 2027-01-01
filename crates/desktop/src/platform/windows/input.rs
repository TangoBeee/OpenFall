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

/// What has the keyboard within a thread of an app.
#[repr(C)]
#[derive(Default)]
struct Threads { size: u32, flags: u32, active: isize, focus: isize, capture: isize, menu: isize, moving: isize, caret: isize, at: [i32; 4] }

/// The key that writes `c` on the keyboard layout of the app in front, and whether Shift belongs to it.
fn key_of(c: u16, layout: isize) -> Option<(u16, u16, bool)> {
    #[link(name = "user32")]
    extern "system" {
        fn VkKeyScanExW(c: u16, layout: isize) -> i16;
        fn MapVirtualKeyExW(code: u32, kind: u32, layout: isize) -> u32;
        fn ToUnicodeEx(vk: u32, scan: u32, keys: *const u8, out: *mut u16, room: i32, flags: u32, layout: isize) -> i32;
    }
    let found = unsafe { VkKeyScanExW(c, layout) };
    let (vk, shift) = ((found & 0xFF) as u16, found >> 8 == 1);
    if found == -1 || !matches!(found >> 8, 0 | 1) { return None; }
    let scan = unsafe { MapVirtualKeyExW(u32::from(vk), 0, layout) };
    // A key that waits for the next letter, as ^ does on many keyboards, writes nothing by itself.
    let (mut keys, mut out) = ([0u8; 256], [0u16; 8]);
    if shift { keys[0x10] = 0x80; }
    let wrote = unsafe { ToUnicodeEx(u32::from(vk), scan, keys.as_ptr(), out.as_mut_ptr(), 8, 4, layout) };
    (scan != 0 && wrote == 1 && out[0] == c).then_some((vk, scan as u16, shift))
}

/// Letters go in by their own keys, as from a keyboard. Those that have no key there go in as text: Windows allows that
/// for all, but some fields, that of its own Notepad among them, then write the newest letter for every one they had not
/// read yet, and "/" for a "?" at the end, because they look at Shift too late. Those get finished letters.
pub(super) fn letters(text: &str) -> Result<()> { letters_after(text, true) }
/// `keys`: real keys may still be on their way to the field. Waiting for them before every single letter would make a
/// short note take six seconds.
pub(super) fn letters_after(text: &str, keys: bool) -> Result<()> {
    #[link(name = "user32")]
    extern "system" {
        fn GetKeyState(key: i32) -> i16;
        fn GetKeyboardLayout(thread: u32) -> isize;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
        fn GetGUIThreadInfo(thread: u32, info: *mut Threads) -> i32;
        fn PostMessageW(window: isize, message: u32, w: usize, l: isize) -> i32;
        fn SendMessageTimeoutW(hwnd: isize, message: u32, w: usize, l: isize, flags: u32, ms: u32, out: *mut usize) -> isize;
    }
    let key = |vk, scan, flags| Input { kind: 1, data: InputData { keyboard: KeyboardInput { vk, scan, flags, time: 0, extra: 0 } } };
    let send = |keys: &[Input]| if unsafe { SendInput(keys.len() as u32, keys.as_ptr(), std::mem::size_of::<Input>() as i32) } as usize == keys.len() {
        Ok(())
    } else { Err("Windows refused keyboard input".into()) };
    let thread = unsafe { GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut()) };
    let layout = unsafe { GetKeyboardLayout(thread) };
    let capitals = unsafe { GetKeyState(0x14) } & 1 != 0;
    let own: Vec<_> = text.chars().map(|c| (c, u16::try_from(c as u32).ok().filter(|_| !capitals).and_then(|c| key_of(c, layout)))).collect();
    let mut focus = Threads { size: std::mem::size_of::<Threads>() as u32, ..Default::default() };
    if unsafe { GetGUIThreadInfo(thread, &mut focus) } != 0 && class(focus.focus).to_lowercase().starts_with("richedit") {
        // These overtake keys that are still on their way.
        if keys { std::thread::sleep(Duration::from_millis(40)); }
        for line in text.split_inclusive('\n') {
            let words = line.trim_end_matches(['\r', '\n']);
            // One after the other, each taken before the next is given: finished letters that only wait in a row can change places there.
            let put: Vec<u16> = words.encode_utf16().chain([0]).collect();
            if words.is_empty() || unsafe { SendMessageTimeoutW(focus.focus, 0xC2, 1, put.as_ptr() as isize, 2, 1000, &mut 0) } != 0 { // EM_REPLACESEL
                if line.ends_with('\n') {
                    send(&[key(0x0D, 0x1C, 0), key(0x0D, 0x1C, 2)])?;
                    std::thread::sleep(Duration::from_millis(40));
                }
                continue;
            }
            for unit in words.encode_utf16() {
                if unsafe { PostMessageW(focus.focus, 0x102, usize::from(unit), 1) } == 0 { return Err("Windows refused keyboard input".into()); }
            }
            if line.ends_with('\n') {
                std::thread::sleep(Duration::from_millis(40));
                send(&[key(0x0D, 0x1C, 0), key(0x0D, 0x1C, 2)])?;
                std::thread::sleep(Duration::from_millis(40));
            }
        }
        return Ok(());
    }
    let mut keys = vec![];
    for (c, own) in own {
        if let Some((vk, scan, shift)) = own {
            if shift { keys.push(key(0x10, 0x2A, 0)); }
            keys.extend([key(vk, scan, 0), key(vk, scan, 2)]);
            if shift { keys.push(key(0x10, 0x2A, 2)); }
        } else {
            // KEYEVENTF_UNICODE, and with KEYEVENTF_KEYUP.
            keys.extend(c.encode_utf16(&mut [0; 2]).iter().flat_map(|&unit| [key(0, unit, 4), key(0, unit, 4 | 2)]));
        }
    }
    send(&keys)
}

pub(super) fn click(el: &UIElement) -> Result<()> {
    // For files and folders "invoke" is the double click that opens them. One click chooses them.
    if matches!(el.get_control_type(), Ok(ControlType::ListItem | ControlType::DataItem)) && el.get_framework_id().is_ok_and(|f| matches!(f.as_str(), "DirectUI" | "Win32")) {
        if let Ok(p) = el.get_pattern::<UISelectionItemPattern>() {
            p.select().map_err(err)?;
            // The next key, such as F2, is for it.
            let _turn = crate::engine::acting_lock::focus(false)?;
            let _ = el.set_focus();
            return Ok(());
        }
    }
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
    /// Does this belong to the app that is worked in? What is inside the window of a Store app belongs to a second process.
    pub(super) fn ours(&self, el: &UIElement) -> bool {
        let Ok(pid) = el.get_process_id() else { return false };
        if pid == self.pid { return true; }
        if !self.shared { return false; }
        let name: Vec<u16> = "Windows.UI.Core.CoreWindow\0".encode_utf16().collect();
        let inner = unsafe { FindWindowExW(self.hwnd, 0, name.as_ptr(), std::ptr::null()) };
        let mut inside = 0;
        unsafe { GetWindowThreadProcessId(inner, &mut inside) };
        inner != 0 && inside == pid
    }

    pub(super) fn voice_field(&self) -> Option<usize> {
        let el = self.ui().ok()?.get_focused_element().ok()?;
        if !self.ours(&el) || is_password_or_unknown(el.is_password()) { return None; }
        Some(field_hash(&key(&el)?))
    }

    fn focused_editable(&self) -> Option<(UIElement, bool)> {
        let el = self.ui().ok()?.get_focused_element().ok()?;
        if !self.ours(&el) { return None; }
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

/// Fills one of those fields the way a paste does. A value that is merely set changes what stands there, but the field
/// does not report it: a window for saving then still takes the name it suggested itself. False when it is no such field.
pub(super) fn fill_old_field(el: &UIElement, text: &str) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn SendMessageTimeoutW(hwnd: isize, message: u32, w: usize, l: isize, flags: u32, ms: u32, out: *mut usize) -> isize;
    }
    let Ok(at) = (unsafe { el.as_ref().CurrentNativeWindowHandle() }) else { return false };
    let at = at.0 as isize;
    let edit: Vec<u16> = "Edit\0".encode_utf16().collect();
    let field = match at {
        0 => 0,
        _ if super::class(at) == "Edit" => at,
        _ if super::class(at).starts_with("ComboBox") => unsafe { FindWindowExW(at, 0, edit.as_ptr(), std::ptr::null()) },
        _ => 0,
    };
    if field == 0 { return false; }
    let text: Vec<u16> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    // SAFETY: Windows itself carries the text of EM_REPLACESEL over to the other app; it lives until the call is back.
    let tell = |message, w, l| unsafe { SendMessageTimeoutW(field, message, w, l, 2, 1000, &mut 0) } != 0;
    tell(0xb1, 0, -1) && tell(0xc2, 1, text.as_ptr() as isize)
}
