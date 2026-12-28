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
        if word.len() >= 32 || word.to_ascii_lowercase().contains("sk-") {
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
