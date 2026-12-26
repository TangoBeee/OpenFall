use super::*;

/// "ctrl+shift+t" → "{ctrl}{shift}(t)" in uiautomation's key syntax.
pub(super) fn chord(text: &str) -> Result<String> {
    let c = keys::parse(text)?;
    let mut s = String::new();
    for (on, name) in [(c.mods.ctrl, "ctrl"), (c.mods.alt, "alt"), (c.mods.shift, "shift"), (c.mods.cmd, "win")] {
        if on {
            s.push_str(&format!("{{{name}}}"));
        }
    }
    let key = match c.key {
        Key::Named(n) => format!("{{{}}}", n.to_uppercase()),
        Key::Char(ch) if "{}()".contains(ch) => format!("{{{ch}}}"),
        Key::Char(ch) => ch.to_string(),
    };
    if s.is_empty() {
        Ok(key)
    } else {
        Ok(format!("{s}({key})"))
    }
}
