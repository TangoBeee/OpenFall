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
