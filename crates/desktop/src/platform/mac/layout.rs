use super::*;

/// Character → key code for the person's current keyboard layout, so a chord
/// like cmd+a presses the key that types "a" (on AZERTY the US code for "a"
/// is "q", and cmd+q would quit the app). The input source API wants the main
/// thread, so the map is built there and reused elsewhere.
static LAYOUT: std::sync::Mutex<Option<std::collections::HashMap<char, u16>>> = std::sync::Mutex::new(None);

pub fn load_layout() {
    if unsafe { pthread_main_np() } != 1 {
        return;
    }
    if let Some(map) = layout_map() {
        *LAYOUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(map);
    }
}
pub(super) fn layout_map() -> Option<std::collections::HashMap<char, u16>> {
    let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource() };
    if source.is_null() {
        return None;
    }
    let map = map_for(source);
    unsafe { CFRelease(source) };
    map
}
/// The map for one input source (borrowed, not released here).
pub(super) fn map_for(source: *mut c_void) -> Option<std::collections::HashMap<char, u16>> {
    unsafe {
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let layout = if data.is_null() { ptr::null() } else { CFDataGetBytePtr(data) };
        let mut map = std::collections::HashMap::new();
        if !layout.is_null() {
            let kind = LMGetKbdType() as u32;
            // Keypad codes type digits too; the main keys win.
            const KEYPAD: [u16; 17] = [65, 67, 69, 71, 75, 76, 78, 81, 82, 83, 84, 85, 86, 87, 88, 89, 91];
            for code in (0u16..=50).chain(93..=94) {
                if KEYPAD.contains(&code) {
                    continue;
                }
                let (mut dead, mut len, mut out) = (0u32, 0usize, [0u16; 4]);
                // kUCKeyActionDisplay, no modifiers, no dead keys.
                let status = UCKeyTranslate(layout, code, 3, 0, kind, 1, &mut dead, out.len(), &mut len, out.as_mut_ptr());
                if status == 0 && len == 1 {
                    if let Some(c) = char::from_u32(out[0] as u32).map(|c| c.to_ascii_lowercase()) {
                        map.entry(c).or_insert(code);
                    }
                }
            }
        }
        (!map.is_empty()).then_some(map)
    }
}

pub(super) fn named_code(n: &str) -> u16 {
    match n {
        "enter" => 36,
        "tab" => 48,
        "space" => 49,
        "backspace" => 51,
        "escape" => 53,
        "delete" => 117,
        "home" => 115,
        "end" => 119,
        "pageup" => 116,
        "pagedown" => 121,
        "left" => 123,
        "right" => 124,
        "down" => 125,
        "up" => 126,
        "f1" => 122,
        "f2" => 120,
        "f3" => 99,
        "f4" => 118,
        "f5" => 96,
        "f6" => 97,
        "f7" => 98,
        "f8" => 100,
        "f9" => 101,
        "f10" => 109,
        "f11" => 103,
        _ => 111,
    }
}
pub(super) fn char_code(c: char) -> Option<u16> {
    if let Some(code) = LAYOUT.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.get(&c).copied())) {
        return Some(code);
    }
    us_code(c)
}
/// US layout codes: the fallback, and what non-Latin layouts use for shortcuts.
pub(super) fn us_code(c: char) -> Option<u16> {
    const MAP: &str = "asdfhgzxcv\0bqweryt123465=97-80]ou[ip\0lj'k;\\,/nm.";
    if c == '`' {
        return Some(50);
    }
    MAP.chars().position(|m| m == c && m != '\0').map(|p| p as u16)
}
