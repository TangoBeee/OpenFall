//! Key chords like "cmd+shift+t", "enter", "ctrl+l", "pagedown".
//! On Windows and Linux "cmd" means Ctrl, so one prompt works everywhere.
use crate::engine::session::Result;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Mods {
    pub cmd: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Char(char),
    Named(&'static str),
}
#[derive(Debug, Clone, PartialEq)]
pub struct Chord {
    pub mods: Mods,
    pub key: Key,
}

pub const NAMED: &[&str] = &[
    "enter", "tab", "space", "backspace", "delete", "escape", "up", "down", "left", "right",
    "home", "end", "pageup", "pagedown", "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9",
    "f10", "f11", "f12",
];

/// A key that shows nothing when it works: selecting, copying and moving the cursor. Not
/// seeing a change after it says nothing about whether it worked.
pub fn quiet(text: &str) -> bool {
    let Ok(c) = parse(text) else { return false };
    match c.key {
        Key::Named(k) => !c.mods.cmd && matches!(k, "home" | "end" | "left" | "right" | "up" | "down"),
        Key::Char(k) => (c.mods.cmd || c.mods.ctrl) && !c.mods.alt && !c.mods.shift && matches!(k, 'a' | 'c'),
    }
}

#[test]
fn keys_that_show_nothing() {
    for k in ["cmd+a", "ctrl+a", "cmd+c", "home", "end", "shift+end", "left"] { assert!(quiet(k), "{k}"); }
    for k in ["enter", "cmd+v", "cmd+t", "a", "escape", "tab", "delete"] { assert!(!quiet(k), "{k}"); }
}

pub fn parse(text: &str) -> Result<Chord> {
    let t = text.trim().to_lowercase();
    if t.is_empty() || t.len() > 40 {
        return Err("Give keys like cmd+t, enter or shift+tab".into());
    }
    let parts: Vec<&str> = t.split('+').map(str::trim).collect();
    let (last, mods_part) = parts.split_last().ok_or("Empty key")?;
    let mut mods = Mods::default();
    for m in mods_part {
        match *m {
            "cmd" | "command" | "meta" | "super" | "win" => mods.cmd = true,
            "ctrl" | "control" => mods.ctrl = true,
            "alt" | "option" | "opt" => mods.alt = true,
            "shift" => mods.shift = true,
            other => return Err(format!("Unknown modifier {other:?}")),
        }
    }
    let alias = match *last {
        "return" => "enter",
        "esc" => "escape",
        "del" => "delete",
        "pgup" => "pageup",
        "pgdn" => "pagedown",
        "arrowup" => "up",
        "arrowdown" => "down",
        "arrowleft" => "left",
        "arrowright" => "right",
        other => other,
    };
    let key = if let Some(n) = NAMED.iter().find(|n| **n == alias) {
        Key::Named(n)
    } else {
        let mut chars = alias.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if c.is_ascii_graphic() => Key::Char(c),
            _ => return Err(format!("Unknown key {last:?}")),
        }
    };
    if cfg!(not(target_os = "macos")) && mods.cmd {
        mods.cmd = false;
        mods.ctrl = true;
    }
    Ok(Chord { mods, key })
}

pub(crate) fn valid_action(text: &str) -> Result<()> {
    #[cfg(target_os = "android")]
    {
        let key = text.to_ascii_lowercase();
        if super::android::system_key(&key).is_some() || super::android::touch_key(&key) {
            return Ok(());
        }
    }
    parse(text).map(drop)
}

#[cfg(test)]
#[test]
fn chords() {
    let c = parse("Cmd+Shift+T").unwrap();
    assert_eq!(c.key, Key::Char('t'));
    assert!(c.mods.shift);
    assert_eq!(parse("return").unwrap().key, Key::Named("enter"));
    assert!(parse("hyper+x").is_err());
    assert!(parse("abc").is_err());
}
