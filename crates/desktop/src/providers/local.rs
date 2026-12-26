//! Model servers on this computer: where they listen, which models they have, how much those hold.
use super::{check_model_name, models::base_url, short};
use crate::engine::session::Result;
use serde_json::Value;
use std::{env, thread};

pub(super) const LMSTUDIO: &str = "http://127.0.0.1:1234";
/// Seconds for a list in a menu: nobody waits for a server that is not there.
pub(super) const SOON: &str = "1";

/// Where Ollama listens. `OLLAMA_HOST` is written for the server: often without a scheme, and
/// 0.0.0.0 there means all addresses of this computer, which is no address to ask.
pub(super) fn ollama() -> Result<String> { ollama_at(&env::var("OLLAMA_HOST").unwrap_or_default()) }
pub(super) fn ollama_at(host: &str) -> Result<String> {
    let host = host.trim().trim_end_matches('/');
    let (scheme, rest) = host.split_once("://").unwrap_or(("http", host));
    let (name, port) = match rest.rsplit_once(':') {
        Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) && !h.ends_with(':') => (h, format!(":{p}")),
        _ => (rest, if host.contains("://") { "" } else { ":11434" }.into()),
    };
    let name = if matches!(name, "" | "0.0.0.0" | "[::]") { "127.0.0.1" } else { name };
    let base = base_url(&format!("{scheme}://{name}{port}"))?;
    Ok(base.strip_suffix("/v1").map_or(base.clone(), str::to_owned))
}

fn list(url: &str, seconds: &str, key: &str) -> Vec<Value> {
    let data = short(url, &[], None, seconds).unwrap_or_default();
    serde_json::from_slice::<Value>(&data).ok().and_then(|v| v[key].as_array().cloned()).unwrap_or_default()
}
/// A model that answers in words, by a name that can be passed on.
fn talks(name: &str) -> bool { !name.is_empty() && !name.contains("embed") && check_model_name(name).is_ok() }

/// What Ollama has here, the newest first. Models it runs on another computer are left out.
pub(super) fn ollama_models(root: &str, seconds: &str) -> Vec<String> {
    let mut rows = list(&format!("{root}/api/tags"), seconds, "models");
    rows.retain(|m| m["remote_host"].as_str().unwrap_or_default().is_empty() && !m["details"]["family"].as_str().unwrap_or_default().contains("bert"));
    rows.sort_by(|a, b| b["modified_at"].as_str().cmp(&a["modified_at"].as_str()));
    rows.iter().filter_map(|m| m["name"].as_str()).filter(|n| talks(n))
        // A name without a tag means the latest.
        .map(|n| if n.rsplit('/').next().unwrap_or(n).contains(':') { n.to_owned() } else { format!("{n}:latest") })
        .take(20).collect()
}
pub(super) fn lmstudio_models(root: &str, seconds: &str) -> Vec<String> {
    list(&format!("{root}/v1/models"), seconds, "data").iter().filter_map(|m| m["id"].as_str()).filter(|n| talks(n)).map(str::to_owned).take(20).collect()
}
/// Both lists for the menu, asked at the same time and never beyond this computer.
pub(super) fn found() -> (Vec<String>, Vec<String>) {
    thread::scope(|s| {
        let other = s.spawn(|| lmstudio_models(LMSTUDIO, SOON));
        let here = ollama().ok().filter(|root| root.starts_with("http://"));
        (here.map(|root| ollama_models(&root, SOON)).unwrap_or_default(), other.join().unwrap_or_default())
    })
}
/// What LM Studio says about one model: pictures, and the tokens it was loaded with.
pub(super) fn lmstudio_about(root: &str, model: &str) -> (Option<bool>, Option<u64>) {
    let rows = list(&format!("{root}/api/v1/models"), "5", "models");
    let Some(m) = rows.iter().find(|m| m["key"] == model) else { return (None, None) };
    (m["capabilities"]["vision"].as_bool(), m["loaded_instances"][0]["config"]["context_length"].as_u64())
}

/// How many bytes of messages fit beside the instructions, a reply and a picture. Three bytes a
/// token is on the safe side for lists of controls.
pub(super) fn room(context: u64, reply: u64, system: &str, sees: bool) -> usize {
    let taken = reply + system.len() as u64 / 3 + if sees { 2000 } else { 0 };
    context.saturating_sub(taken) as usize * 3
}
/// What is left of that room once the replies so far are counted.
pub(super) fn left(room: usize, history: &[Value]) -> usize {
    let said: usize = history.iter().filter(|m| m["role"] == "assistant").filter_map(|m| m["content"].as_str()).map(str::len).sum();
    room.saturating_sub(said)
}
