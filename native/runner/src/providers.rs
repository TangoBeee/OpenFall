//! One process per external task. No shell expansion and no implicit provider fallback.
use serde_json::{json, Value};
use std::{
    env,
    io::{self, BufRead, Read},
    path::Path,
    process::{Command, Stdio},
};

pub fn command(
    provider: &str,
    bridge: &Path,
    demo: bool,
    image: bool,
    model: &str,
) -> io::Result<Command> {
    if provider == "codex" {
        return super::agent(bridge, demo, image, model);
    }
    if !bridge.is_absolute() || image {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut cmd = match provider {
        "agy" => {
            // The user registers Openfall once via 'openfall setup antigravity'.
            // A globally registered bridge cannot carry a per-request browser pin.
            if !model.is_empty() || demo || env::var_os("OPENFALL_BROWSER_PID").is_some() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let mut c = Command::new("agy");
            c.args([
                "--sandbox",
                "--disable-slash-commands",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
            ]);
            c
        }
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok(cmd)
}

/// The request in the form this agent reads on its input.
pub fn request(provider: &str, prompt: String) -> String {
    if provider != "agy" {
        return prompt;
    }
    format!("{}\n", json!({"event":"user","message":{"content":prompt}}))
}

/// The answer, or what went wrong, in a stream of events. Only the last result counts.
pub fn result(stream: impl Read) -> io::Result<(String, String)> {
    let mut last = Default::default();
    for line in io::BufReader::new(stream).split(b'\n') {
        let event: Value = serde_json::from_slice(&line?).unwrap_or_default();
        if event["event"] == "result" {
            let part = |k: &str| event["result"][k].as_str().unwrap_or_default().to_owned();
            last = (part("response"), part("error"));
        }
    }
    Ok(last)
}

/// It asks before it uses a tool. Started from here it cannot ask, does nothing, and ends well.
pub fn refused(notes: &str) -> bool {
    notes.to_lowercase().lines().any(|l| l.contains("openfall") && ["denied", "permission", "allow"].iter().any(|w| l.contains(w)))
}
pub const ALLOW: &str = "agy may not use Openfall's tools yet. Add \"mcp(openfall/*)\" to permissions.allow in ~/.gemini/antigravity-cli/settings.json, then try again.";
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_is_explicit() {
        let path = env::current_exe().unwrap();
        assert_eq!(command("agy", &path, false, false, "").unwrap().get_program(), "agy");
        assert!(command("agy", &path, false, true, "").is_err() && command("agy", &path, false, false, "--flag").is_err());
        for other in ["claude", "unknown"] { assert!(command(other, &path, false, false, "").is_err(), "{other}"); }
    }
}
