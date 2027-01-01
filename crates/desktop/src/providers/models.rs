//! Local Codex discovery only. No token or account files.
use serde_json::{json, Value};
use std::{env, fs, path::PathBuf};
pub fn list() -> Vec<String> { cached().map(|b| parse(&b)).unwrap_or_default() }
/// The first one offered whose description says this.
fn said_of(what: &str) -> Option<String> { described(&cached()?, what) }
/// The one that is taken when the person picks none: the quick one for everyday work. Asked in turn with the one
/// that is described as made for computers, it was done two to four times sooner on most jobs, just as right, and it
/// reads pictures as well.
pub fn usual() -> Option<String> { said_of("everyday work").or_else(|| said_of("computer use")) }
/// The same for a list that came from somewhere else: what to offer, and which one is usual.
#[cfg(any(feature = "realtime", target_os = "android"))]
pub(crate) fn choice(bytes: &[u8]) -> (Vec<String>, Option<String>) {
    let usual = described(bytes, "everyday work").or_else(|| described(bytes, "computer use")).or_else(|| parse(bytes).into_iter().next());
    first(major(parse(bytes)), usual)
}
/// How much thinking this one offers.
#[cfg(any(feature = "realtime", target_os = "android"))]
pub(crate) fn levels(bytes: &[u8], model: &str) -> Option<Vec<String>> {
    let data: Value = serde_json::from_slice(bytes).ok()?;
    let row = data["models"].as_array()?.iter().find(|row| row["slug"] == model)?;
    Some(row["supported_reasoning_levels"].as_array()?.iter().filter_map(|l| l["effort"].as_str().map(str::to_owned)).collect())
}
fn described(bytes: &[u8], what: &str) -> Option<String> {
    let offered = parse(bytes);
    let data: Value = serde_json::from_slice(bytes).ok()?;
    let row = data["models"].as_array()?.iter().find(|row| row["description"].as_str().is_some_and(|d| d.to_lowercase().contains(what)) && row["slug"].as_str().is_some_and(|s| offered.iter().any(|o| o == s)))?;
    row["slug"].as_str().map(str::to_owned)
}
#[test]
fn one_that_is_made_for_it() {
    let all = br#"{"models":[{"visibility":"list","slug":"big","description":"Our most capable model."},{"visibility":"hide","slug":"old","description":"Good at computer use."},{"visibility":"list","slug":"quick","description":"Efficient model that excels at visual understanding and Computer Use."}]}"#;
    assert_eq!(described(all, "computer use").as_deref(), Some("quick"));
    assert_eq!((described(all, "poetry"), described(b"no", "x")), (None, None));
}
/// The least thinking this one offers, or None where Codex does not say.
pub fn least_effort(model: &str) -> Option<String> { least(&cached()?, model) }
fn least(bytes: &[u8], model: &str) -> Option<String> {
    let data: Value = serde_json::from_slice(bytes).ok()?;
    let row = data["models"].as_array()?.iter().find(|row| row["slug"] == model)?;
    let offered: Vec<&str> = row["supported_reasoning_levels"].as_array()?.iter().filter_map(|l| l["effort"].as_str()).collect();
    ["none", "minimal", "low"].into_iter().find(|l| offered.contains(l)).map(str::to_owned)
}
#[test]
fn as_little_thinking_as_it_offers() {
    let all = br#"{"models":[{"slug":"a","supported_reasoning_levels":[{"effort":"low"},{"effort":"high"}]},{"slug":"b","supported_reasoning_levels":[{"effort":"low"},{"effort":"none"}]},{"slug":"c"}]}"#;
    assert_eq!((least(all, "a").as_deref(), least(all, "b").as_deref(), least(all, "c"), least(all, "d")), (Some("low"), Some("none"), None, None));
}
fn cached() -> Option<Vec<u8>> {
    let Some(home) = env::var_os("CODEX_HOME").map(PathBuf::from).or_else(|| {
        env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(|p| PathBuf::from(p).join(".codex"))
    }) else {
        return None;
    };
    fs::read(home.join("models_cache.json")).ok()
}
fn parse(bytes: &[u8]) -> Vec<String> {
    let Ok(data) = serde_json::from_slice::<Value>(bytes) else {
        return vec![];
    };
    data["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["slug"].as_str()?;
            (row["visibility"] == "list"
                && row["supported_in_api"] != false
                && !id.is_empty()
                && id.len() <= 100
                && !id.starts_with('-')
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
            .then(|| id.to_owned())
        })
        .collect()
}
#[test]
fn only_visible_models() {
    assert_eq!(parse(br#"{"models":[{"visibility":"list","slug":"one"},{"visibility":"hide","slug":"two"},{"visibility":"list","slug":"--bad"}]}"#),vec!["one"]);
}

// Return one representative per model family in catalog order.
fn major(ids: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    ids.into_iter()
        .filter(|id| seen.insert(id.rsplit('-').next().unwrap().to_owned()))
        .take(3)
        .collect()
}

fn executable(exe: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        exe.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        exe.is_file()
    }
}

/// Find a CLI on PATH, then in the usual install folders. Apps started from
/// the Dock or Start menu do not get the shell's PATH, so look there too.
pub fn locate(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    let mut dirs: Vec<PathBuf> = env::var_os("PATH").map(|p| env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(home) = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from) {
        for d in [".local/bin", ".volta/bin", ".bun/bin", ".npm-global/bin", ".cargo/bin", "bin", "AppData/Roaming/npm"] {
            dirs.push(home.join(d));
        }
        // Every installed Node version under nvm, newest last.
        if let Ok(rd) = fs::read_dir(home.join(".nvm/versions/node")) {
            let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path().join("bin")).collect();
            v.sort();
            dirs.extend(v.into_iter().rev());
        }
    }
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/snap/bin"] {
        dirs.push(PathBuf::from(d));
    }
    if name == "codex" {
        dirs.push(PathBuf::from("/Applications/Codex.app/Contents/Resources"));
    }
    dirs.into_iter().filter(|d| d.is_absolute()).map(|d| d.join(&file)).find(|p| executable(p))
}
/// Its sign-in leaves a folder. Another well-known program, for building Java, is called ant too.
fn signed_in_with_ant() -> bool {
    [("HOME", ".config/anthropic"), ("USERPROFILE", ".config/anthropic"), ("XDG_CONFIG_HOME", "anthropic"), ("APPDATA", "anthropic")]
        .iter().any(|(root, dir)| env::var_os(root).is_some_and(|r| PathBuf::from(r).join(dir).is_dir()))
}
fn installed(name: &str) -> bool {
    locate(name).is_some()
}
pub fn catalog() -> Value {
    let (ollama, lmstudio) = crate::providers::local::found();
    let own = crate::providers::config_dir().map(|d| saved(&d.join("servers"))).unwrap_or_default();
    entries(first(major(list()), usual()), ollama, lmstudio, own)
}
/// The one that is taken when the person picks none stands first.
fn first(mut models: Vec<String>, usual: Option<String>) -> (Vec<String>, Option<String>) {
    if let Some(m) = &usual { models.retain(|o| o != m); models.insert(0, m.clone()); }
    (models, usual)
}
#[test]
fn everyone_can_see_what_default_means() {
    let all = entries(first(vec!["big".into(), "quick".into()], Some("quick".into())), vec!["own:8b".into()], vec![], vec![]);
    let usual = |id: &str| all.as_array().unwrap().iter().find(|a| a["id"] == id).unwrap()["usual"].clone();
    assert_eq!(all.as_array().unwrap().iter().find(|a| a["id"] == "codex").unwrap()["models"], json!(["quick", "big"]));
    assert_eq!((usual("codex"), usual("claude"), usual("openai"), usual("ollama")), (json!("quick"), json!("haiku"), json!("gpt-6-luna"), json!("own:8b")));
    // Codex picks one itself then, and does not say which.
    let all = entries(first(vec!["big".into()], None), vec![], vec![], vec![]);
    assert!(all.as_array().unwrap().iter().find(|a| a["id"] == "codex").unwrap()["usual"].is_null());
}
fn entries((codex, made): (Vec<String>, Option<String>), ollama: Vec<String>, lmstudio: Vec<String>, own: Vec<(String, Server)>) -> Value {
    let ant = crate::providers::has_key("anthropic") || installed("ant") && signed_in_with_ant();
    let mut all = vec![];
    // First: who has a licence pays for it already.
    if crate::providers::plan::address().is_some() {
        all.push(json!({"id":"openfall","name":"Openfall plan","route":"builtin","available":crate::providers::has_key("openfall"),"models":[],
            "hint":"The AI is included. Needs your Openfall licence."}));
    }
    #[cfg(feature = "realtime")]
    all.push(json!({"id":"chatgpt","name":"ChatGPT","route":"builtin","available":crate::providers::has_key("chatgpt"),"models":crate::providers::chatgpt::models().0,
        "hint":"Your own ChatGPT plan. Sign in once in your browser; what is done here counts towards the limits of that plan."}));
    all.extend([
        json!({"id":"realtime","name":"OpenAI Realtime","route":"builtin","available":crate::providers::has_key("openai") && cfg!(feature = "realtime"),"models":["gpt-realtime-2.1-mini","gpt-realtime-2.1"],
         "hint":"Fastest: one live session, first step in about a second. Needs an OpenAI API key."}),
        json!({"id":"gemini-live","name":"Gemini Live","route":"builtin","available":crate::providers::has_key("gemini") && cfg!(feature = "realtime"),"models":["gemini-live-1"],
         "hint":"Live voice with your Gemini API key: one live session."}),
        json!({"id":"codex","name":"Codex","route":"builtin","available":installed("codex"),"models":codex,
         "hint":"Your own Codex with your ChatGPT sign-in. The default is its model for using a computer; a bigger one thinks better and is slower."}),
        json!({"id":"claude","name":"Claude Code","route":"builtin","available":installed("claude"),"models":["haiku","sonnet","opus"],
         "hint":"Your own Claude Code with your sign-in, and Openfall as its tool. Haiku, the default, is the fastest."}),
        json!({"id":"anthropic","name":"Claude API","route":"builtin","available":ant,"models":["claude-haiku-5-5","claude-sonnet-5-6","claude-opus-5-6","claude-sonnet-5-5","claude-opus-5-5"],
         "hint":"Your Anthropic API key or `ant auth login`. Haiku is fastest."}),
        json!({"id":"gemini","name":"Gemini","route":"builtin","available":crate::providers::has_key("gemini"),"models":[crate::providers::gemini::DEFAULT],"hint":"Use openfall key gemini."}),
        json!({"id":"openai","name":"OpenAI API","route":"builtin","available":crate::providers::has_key("openai"),"models":["gpt-6-luna","gpt-6-sol","gpt-6-astra"],
         "hint":"Your OpenAI key, or any compatible server via OPENAI_BASE_URL."}),
        json!({"id":"openrouter","name":"OpenRouter","route":"builtin","available":crate::providers::has_key("openrouter"),"models":[ROUTER_DEFAULT,"anthropic/claude-haiku-5.5","google/gemini-3.1-flash-lite","openai/gpt-6-luna"],
         "hint":"Your OpenRouter key."}),
        json!({"id":"ollama","name":"Ollama","route":"builtin","available":!ollama.is_empty(),"models":ollama,
         "hint":"Local models, nothing leaves this computer. Listed while Ollama runs. Needs a capable model (8B+ recommended)."}),
        json!({"id":"lmstudio","name":"LM Studio","route":"builtin","available":!lmstudio.is_empty(),"models":lmstudio,
         "hint":"Local models, nothing leaves this computer. Listed while its server runs."}),
    ]);
    all.extend(own.into_iter().map(|(name, server)| json!({"id":name,"name":name,"route":"builtin","available":true,"models":[server.model],
        "hint":format!("Your own server at {}.", server.base)})));
    all.extend([
        json!({"id":"agy","name":"Antigravity","route":"mcp","available":installed("agy"),"models":[],
         "hint":"Register once with `openfall setup antigravity`."}),
        json!({"id":"local","name":"Direct commands only","route":"local","available":true,"models":[],
         "hint":"No AI. Open apps, click, type, keys and scrolling by name."}),
    ]);
    for a in &mut all { a["usual"] = if a["id"] == "codex" { json!(made) } else { a["models"][0].clone() }; }
    Value::Array(all)
}
#[test]
fn concise_catalog() {
    assert_eq!(
        major(
            [
                "gpt-6-astra",
                "gpt-5-astra",
                "gpt-6-sol",
                "gpt-6-luna",
                "another"
            ]
            .map(str::to_owned)
            .to_vec()
        ),
        ["gpt-6-astra", "gpt-6-sol", "gpt-6-luna"]
    );
}

use crate::engine::session::Result;


/// True for every live voice service (OpenAI Realtime, Gemini Live).
pub fn is_live(provider: &str) -> bool {
    matches!(provider, "realtime" | "gemini-live")
}

pub fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && !name.starts_with('-')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

const INVALID: &str = "Use an HTTPS base URL (HTTP only on loopback), without credentials, query or fragment.";

pub(crate) fn base_url(url: &str) -> Result<String> {
    let (scheme, rest) = url.trim_end_matches('/').split_once("://").ok_or(INVALID)?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = if authority.ends_with(']') {
        (authority, None)
    } else {
        authority.rsplit_once(':').map_or((authority, None), |(h,p)| (h,Some(p)))
    };
    let ipv6 = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).and_then(|h| h.parse::<std::net::Ipv6Addr>().ok());
    let local = host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback())
        || ipv6.is_some_and(|a| a.is_loopback());
    if !(scheme == "https" || scheme == "http" && local)
        || port.is_some_and(|p| !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u16>().unwrap_or(0) == 0)
        || (ipv6.is_none() && host.split('.').any(|s| s.is_empty() || s.starts_with('-') || s.ends_with('-')
            || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')))
        || !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._~-".contains(&b))
        || path.split('/').any(|s| matches!(s,"."|".."))
    {
        return Err(INVALID.into());
    }
    Ok(format!("{scheme}://{authority}/{}", if path.is_empty() { "v1" } else { path }))
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Server {
    pub base: String,
    pub model: String,
    pub(crate) key: Option<String>,
}

pub(crate) fn file(name: &str) -> Result<PathBuf> {
    if !valid_name(name) || matches!(name,"auto"|"openai"|"anthropic"|"gemini"|"gemini-live"|"openrouter"|"realtime"|"local"|"lmstudio"|"ollama"|"codex"|"chatgpt"|"claude"|"agy"|"openfall") {
        return Err("Invalid or reserved server name".into());
    }
    Ok(crate::providers::config_dir().ok_or("No config folder")?.join("servers").join(format!("server-{name}.json")))
}

impl Server {
    pub(crate) fn validate(mut self) -> Result<Self> {
        self.base = base_url(&self.base)?;
        crate::providers::check_model_name(&self.model)?;
        if self.model.is_empty() || self.key.as_ref().is_some_and(|k| !valid_name(k)) {
            return Err("Invalid model or key name".into());
        }
        Ok(self)
    }

    pub fn load(name: &str) -> Result<Self> { Self::read(&file(name)?) }
    fn read(path: &std::path::Path) -> Result<Self> {
        let data = fs::read(path).map_err(|_| "Unknown provider or unreadable server configuration")?;
        serde_json::from_slice::<Self>(&data).map_err(|_| "Invalid server configuration")?.validate()
    }

    pub fn headers(&self) -> Result<Vec<String>> {
        let Some(name) = &self.key else { return Ok(vec![]) };
        let key = crate::providers::stored_key(name).ok_or("Missing stored server key")?;
        Ok(vec![format!("authorization: Bearer {key}")])
    }
}

/// The servers in this folder that can be used, by name.
fn saved(dir: &std::path::Path) -> Vec<(String, Server)> {
    let mut all: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| {
        let name = f.file_name().to_str()?.strip_prefix("server-")?.strip_suffix(".json")?.to_owned();
        file(&name).ok()?;
        Some((name, Server::read(&f.path()).ok()?))
    }).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

pub(crate) fn ids(data: &[u8]) -> Result<Vec<String>> {
    let v: Value = serde_json::from_slice(data).map_err(|_| "Invalid models response")?;
    let rows = v["data"].as_array().ok_or("Missing models list")?;
    rows.iter().map(|row| {
        let id = row["id"].as_str().ok_or("Missing model id")?;
        crate::providers::check_model_name(id)?;
        Ok(crate::providers::redact::scrub(id))
    }).collect()
}

#[test]
fn server_addresses() {
    assert_eq!(base_url("http://localhost:1234/").unwrap(),"http://localhost:1234/v1");
    for url in ["http://[::1]/v1","http://127.0.0.1/v1","https://host/openai/v1"] {
        assert_eq!(base_url(url).unwrap(),url);
    }
    for url in ["file:///a","http://localhost.evil","http://127.0.0.1@evil","https://user:pass@host","https://a/?key=x","https://a#x","https://a:99999","https://a\n","http://[::2]","https://a/../b"] {
        assert!(base_url(url).is_err());
    }
    assert!(!valid_name("../key"));
    assert_eq!(ids(br#"{"data":[{"id":"one"},{"id":"sk-hidden"}]}"#).unwrap(),["one","[redacted]"]);
    assert!(ids(br#"{"error":"oops"}"#).is_err());
}

#[test]
fn named_server_config() {
    let server = Server {
        base: "https://example.org/openai/v1/".into(),
        model: "team/model:latest".into(),
        key: None,
    }.validate().unwrap();
    assert_eq!(server.base, "https://example.org/openai/v1");
    assert!(server.headers().unwrap().is_empty());
    assert!(Server { key: Some("../other".into()), ..server }.validate().is_err());
    assert!(file("openai").is_err() && file("auto").is_err());
    assert!(file("../other").is_err());
}

#[test]
fn saved_servers_are_offered() {
    let dir = std::env::temp_dir().join(format!("openfall-servers-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (name, text) in [
        ("server-lab.json", r#"{"base":"http://localhost:8000/v1","model":"qwen3","key":null}"#),
        ("server-den.json", r#"{"base":"https://example.org/v1","model":"m","key":"den"}"#),
        // Broken, not safe, or pretending to be a service.
        ("server-half.json", "{"), ("server-far.json", r#"{"base":"http://example.org/v1","model":"m","key":null}"#),
        ("server-openai.json", r#"{"base":"https://example.org/v1","model":"m","key":null}"#), ("notes.txt", ""),
    ] { fs::write(dir.join(name), text).unwrap(); }
    let got: Vec<_> = saved(&dir).into_iter().map(|(name, s)| (name, s.model)).collect();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(got, [("den".to_string(), "m".to_string()), ("lab".to_string(), "qwen3".to_string())]);
}

#[test]
fn the_menu_starts_with_the_small_model() {
    let lab = Server { base: "http://localhost:8000/v1".into(), model: "qwen3".into(), key: None };
    let all = entries((vec![], None), vec!["qwen3:8b".into()], vec![], vec![("lab".into(), lab)]);
    let all = all.as_array().unwrap();
    let ids: Vec<_> = all.iter().map(|a| a["id"].as_str().unwrap()).collect();
    assert_eq!(ids[ids.len() - 5..], ["ollama", "lmstudio", "lab", "agy", "local"]);
    let on: Vec<_> = all[all.len() - 5..].iter().map(|a| a["available"] == true).collect();
    assert_eq!((on[0], on[1], on[2]), (true, false, true), "what is not running cannot be picked");
    let of = |id: &str| all.iter().find(|a| a["id"] == id).unwrap()["models"][0].clone();
    assert_eq!((of("anthropic"), of("openai")), (json!("claude-haiku-5-5"), json!("gpt-6-luna")));
}

pub(super) const ROUTER_DEFAULT: &str = "deepseek/deepseek-v4.1-flash-1214";
