//! A pasted key: whose it is, and whether it works, before it is kept. Nobody has to know a name
//! or a command for it.
use super::*;

/// Most keys begin with a sign of the company they belong to.
fn of(key: &str, plan: bool) -> Option<&'static str> {
    let begins = [("sk-or-", "openrouter"), ("sk-ant-", "anthropic"), ("AIza", "gemini"), ("of-", plan::NAME), ("sk-", "openai")];
    begins.iter().find(|(b, id)| key.starts_with(b) && (plan || *id != plan::NAME)).map(|(_, id)| *id)
        // A licence comes from the shop and has no sign of ours.
        .or_else(|| (plan && key.len() >= 16 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(plan::NAME))
}
pub(super) fn title(id: &str) -> &'static str {
    match id { "openrouter" => "OpenRouter", "anthropic" => "Anthropic", "gemini" => "Gemini", "openai" => "OpenAI", _ => "Openfall" }
}
/// An address that answers only to a good key and costs nothing.
fn probe(id: &str, key: &str) -> Option<(String, Vec<String>)> {
    let bearer = vec![format!("authorization: Bearer {key}")];
    Some(match id {
        "openrouter" => ("https://openrouter.ai/api/v1/key".into(), bearer),
        "openai" => ("https://api.openai.com/v1/models".into(), bearer),
        "anthropic" => ("https://api.anthropic.com/v1/models?limit=1".into(), vec![format!("x-api-key: {key}"), "anthropic-version: 2023-06-01".into()]),
        "gemini" => ("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1".into(), vec![format!("x-goog-api-key: {key}")]),
        _ => (format!("{}/account", plan::address()?), bearer),
    })
}
/// A key for one of the known providers that shows by its beginning that it is another one's. Somebody's own
/// server can have keys that begin like any of them.
pub(super) fn mismatch(provider: &str, key: &str) -> Option<&'static str> {
    if !["openai", "anthropic", "gemini", "openrouter", "realtime", "gemini-live"].contains(&provider) { return None; }
    let found = of(key, false)?;
    if found == provider || (provider == "realtime" && found == "openai") || (provider == "gemini-live" && found == "gemini") {
        None
    } else {
        Some(title(found))
    }
}
/// Only a clear no keeps a key out. Without a network it is kept and shows itself later.
fn judged(id: &str, got: std::result::Result<(), Option<u16>>) -> Result<String> {
    match got {
        Err(Some(400 | 401 | 403)) => Err(format!("{} refused this key. Copy it again and paste it whole.", title(id))),
        Ok(()) => Ok(format!("{} works. You can start.", title(id))),
        Err(None) => Ok(format!("Saved the {} key, but there is no internet connection to check it yet.", title(id))),
        Err(_) => Ok(format!("Saved the {} key. It could not be checked right now.", title(id))),
    }
}
/// Its service and what to say about it.
pub(crate) fn add(key: &str) -> Result<(&'static str, String)> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Paste your key first.".into());
    }
    if key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Remove spaces or line breaks from the key and paste it whole.".into());
    }
    let with = plan::address().is_some();
    let id = of(key, with).filter(|_| key.len() >= 16)
        .ok_or(if with { "That does not look like a licence or a key from OpenAI, Anthropic, Gemini or OpenRouter." } else { "That does not look like a key from OpenAI, Anthropic, Gemini or OpenRouter." })?;
    let (url, headers) = probe(id, key).ok_or("This build has no hosted service.")?;
    let said = judged(id, short(&url, &headers, None, "6").map(|_| ()))?;
    keep_key(id, key)?;
    Ok((id, said))
}

#[test]
fn a_key_shows_whose_it_is() {
    for (key, id) in [("sk-or-v1-abc", "openrouter"), ("sk-ant-api03-x", "anthropic"), ("sk-proj-x", "openai"), ("AIzaSyx", "gemini")] {
        for plan in [false, true] { assert_eq!(of(key, plan), Some(id), "{key}"); }
    }
    assert_eq!((of("9F2A-77C1-LICENCE-01", true), of("9F2A-77C1-LICENCE-01", false), of("of-1234567890", false)), (Some(plan::NAME), None, None));
    assert_eq!((of("hello there my key", true), of("short", true)), (None, None));
    assert_eq!(add("").unwrap_err(), "Paste your key first.");
    assert!(add("sk-or- broken by a space").unwrap_err().contains("spaces or line breaks"));
    assert!(add("sk-ant-line1\nline2").unwrap_err().contains("spaces or line breaks"));
    assert_eq!(mismatch("openai", "sk-ant-api03-1234567890"), Some("Anthropic"));
    assert_eq!(mismatch("openai", "sk-proj-1234567890"), None);
    assert_eq!(mismatch("my-server", "sk-1234567890"), None);
}
#[test]
fn only_a_clear_no_keeps_a_key_out() {
    for code in [400, 401, 403] { assert!(judged("openai", Err(Some(code))).unwrap_err().starts_with("OpenAI refused")); }
    assert!(judged("gemini", Err(None)).unwrap().contains("no internet connection"));
    for code in [Some(429), Some(500)] { assert!(judged("gemini", Err(code)).unwrap().contains("could not be checked")); }
    assert_eq!(judged("openrouter", Ok(())).unwrap(), "OpenRouter works. You can start.");
}
