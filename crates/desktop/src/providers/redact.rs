//! Only register credentials already resolved for use. Diagnostics never open key stores.
use std::sync::Mutex;

static KEYS: Mutex<Vec<String>> = Mutex::new(Vec::new());
const MASK: &str = "[redacted]";

pub fn register(key: &str) {
    let mut keys = KEYS.lock().unwrap_or_else(|e| e.into_inner());
    if !key.is_empty() && !keys.iter().any(|k| k == key) {
        keys.push(key.to_owned());
        keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
    }
}

pub fn scrub(message: impl AsRef<str>) -> String {
    for name in ["OPENAI_API_KEY", "ANTHROPIC_API_KEY", "OPENROUTER_API_KEY", "GEMINI_API_KEY"] {
        if let Ok(key) = std::env::var(name) {
            register(&key);
        }
    }
    let mut text = message.as_ref().to_owned();
    for key in KEYS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        text = text.replace(key, MASK);
    }
    text.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

/// Whether one of Openfall's own keys is in this text.
#[allow(dead_code)]
pub(crate) fn known(text: &str) -> bool {
    KEYS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|k| text.contains(k.as_str()))
}

/// "sk-…" where a word begins, and not in "disk-image" or "task-list".
fn starts_key(low: &str) -> bool {
    low.match_indices("sk-").any(|(i, _)| i == 0 || !low.as_bytes()[i - 1].is_ascii_alphanumeric())
}

/// A long name or path of plain words and numbers, as "Documents/trip-2026/hotel-and-train-tickets". In a
/// key, letters and digits stand mixed in long pieces.
fn spoken(word: &str) -> bool {
    let mut mixed = 0;
    let plain = word.split(['/', '-', '_', '=', '+']).filter(|p| !p.is_empty()).all(|p| {
        let (digits, letters) = (p.bytes().filter(u8::is_ascii_digit).count(), p.bytes().filter(u8::is_ascii_alphabetic).count());
        if digits > 0 && letters > 0 { mixed += 1; }
        // "aBcDeF" is no word: capitals stand in front, or everywhere.
        let bumps = p.as_bytes().windows(2).filter(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase()).count();
        p.len() <= if digits > 0 && letters > 0 { 8 } else { 16 } && bumps < 3
    });
    plain && mixed < 3
}

fn line(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    for (i, _) in lower.char_indices() {
        let tail = &lower[i..];
        if ["authorization", "x-api-key", "x-goog-api-key"].iter().any(|h| {
            tail.strip_prefix(h)
                .is_some_and(|v| v.trim_start_matches(['"', '\'', ' ', '\t']).starts_with([':', '=']))
        }) || tail.strip_prefix("bearer").is_some_and(|v| v.starts_with(char::is_whitespace))
        {
            return format!("{}{MASK}", line(s[..i].trim_end_matches(['"', '\''])));
        }
    }
    let token = |c: char| c.is_ascii_alphanumeric() || "-_+/=".contains(c);
    let mut out = String::new();
    for part in s.split_inclusive(|c| !token(c)) {
        let word = part.trim_end_matches(|c| !token(c));
        if word.len() >= 32 && !spoken(word) || starts_key(&word.to_ascii_lowercase()) {
            out.push_str(MASK);
            out.push_str(&part[word.len()..]);
        } else {
            out.push_str(part);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_names_are_no_keys() {
        for s in ["saved in Documents/openfall-test-30/trip2/archive", "a disk-image and a task-list", "aarch64-unknown-linux-musl-binaries", "GIT_CONFIG_GLOBAL_AND_ANOTHER_ONE_HERE"] { assert_eq!(scrub(s), s); }
        for s in ["1b9d6bcd-bbfd-4b2d-9b5d-ab8dfbbd4bed", "key=sk-abc", "ghp_16C7e42F292c6912E7710c838347Ae178B4a", "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"] { assert!(scrub(s).contains(MASK), "{s}"); }
    }
    #[test]
    fn credentials() {
        register("short.fake");
        for s in [
            "short.fake",
            "AUTHORIZATION: Basic xyz",
            "x-goog-api-key: xyz",
            "\"x-api-key\":\"xyz\"",
            "Bearer xyz",
            "sk-ant-test",
            "sk-test",
            "0123456789abcdef0123456789abcdef",
            "aBcD+/12aBcD+/12aBcD+/12aBcD+/12==",
        ] {
            assert_eq!(scrub(format!("bad {s}\nnext")), "bad [redacted]\nnext");
        }
    }
}
