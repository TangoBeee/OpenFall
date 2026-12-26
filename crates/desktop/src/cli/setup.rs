use std::{env, process::Command};

pub(crate) fn setup(args: &[String]) -> Result<(), String> {
    let demo = args.iter().any(|s| s == "--demo");
    let mut cmd = match args.get(1).map(String::as_str) {
        Some("codex") => {
            let mut c = Command::new("codex");
            c.args(["mcp", "add"]);
            c
        }
        Some("antigravity") => {
            let mut c = Command::new("agy");
            c.args(["mcp", "add"]);
            c
        }
        Some("claude-code") => {
            let mut c = Command::new("claude");
            c.args(["mcp", "add", "--scope", "user"]);
            c
        }
        _ => return Err("Choose codex, claude-code or antigravity".into()),
    };
    let name = if demo { "openfall-demo" } else { "openfall" };
    cmd.arg(name)
        .arg("--")
        .arg(env::current_exe().map_err(|e| e.to_string())?)
        .arg("mcp");
    if demo {
        cmd.arg("--demo");
    }
    if !cmd.status().map_err(|e| e.to_string())?.success() {
        return Err("Agent registration failed".into());
    }
    println!("Registered. {}", next(&args[1], name));
    Ok(())
}

/// What is left to do. The settings of another program are the person's to change, so this only
/// says what to add.
fn next(agent: &str, name: &str) -> String {
    if agent != "antigravity" { return "Restart the agent, then ask it to use Openfall.".into(); }
    format!("One more step: it asks before it uses a tool, and cannot ask when the Openfall bar starts it.
Add this rule to ~/.gemini/antigravity-cli/settings.json (Openfall does not change that file):

  {{\"permissions\": {{\"allow\": [\"mcp({name}/*)\"]}}}}

Openfall still asks you before risky steps.")
}

#[test]
fn the_rule_to_add_is_printed() {
    assert!(next("antigravity", "openfall").contains(r#"{"permissions": {"allow": ["mcp(openfall/*)"]}}"#));
    assert!(next("antigravity", "openfall-demo").contains("mcp(openfall-demo/*)"));
    assert!(!next("codex", "openfall").contains("settings.json"));
}
