//! The runner with stand-ins for the engine and the agents: small scripts, nothing real is started.
#![cfg(unix)]
use std::{fs, io::Write, os::unix::fs::PermissionsExt, path::PathBuf, process::{Command, Output, Stdio}};

struct Stage(PathBuf);
impl Stage {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("openfall-runner-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn script(&self, name: &str, text: &str) -> &Self {
        let path = self.0.join(name);
        fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        self
    }
    fn run(&self, provider: &str) -> Output { self.told(provider, "say \"hi\"\n", "") }
    /// The same with these lines from the bar, and with or without the permission to act in apps.
    fn told(&self, provider: &str, lines: &str, needs: &str) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_openfall-runner"))
            .arg(self.0.join("engine")).args(["--desktop", "", provider])
            .env("PATH", format!("{}:/usr/bin:/bin", self.0.display())).env("OPENFALL_NEEDS_ACCESS", needs).env_remove("OPENFALL_BROWSER_PID")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // Kept open while it works: closing it means Stop.
        let mut input = c.stdin.take().unwrap();
        write!(input, "{lines}").unwrap();
        while c.try_wait().unwrap().is_none() { std::thread::sleep(std::time::Duration::from_millis(10)); }
        drop(input);
        c.wait_with_output().unwrap()
    }
}
impl Drop for Stage { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
fn text(b: &[u8]) -> String { String::from_utf8_lossy(b).into_owned() }

#[test]
fn every_model_and_saved_server_goes_to_the_engine() {
    let s = Stage::new("engine");
    s.script("engine", "read -r line; echo \"$* | $line\"");
    for provider in ["codex", "claude", "gemini", "openrouter", "ollama", "lmstudio", "local", "my-lab_2"] {
        let out = s.run(provider);
        assert_eq!(text(&out.stdout).trim(), format!("run --provider {provider} | say \"hi\""), "{}", text(&out.stderr));
    }
    assert!(!s.run("../lab").status.success() && !s.run("--demo").status.success());
}

/// Everything the bar says about the request comes through in its order, before it and after it: also that auto
/// mode is on or off. What cannot be done without a permission the engine decides, and the bar hears of it.
#[test]
fn marked_lines_and_the_wish_for_a_permission_pass_through() {
    let s = Stage::new("marks");
    s.script("engine", "read -r a; read -r b; read -r c; read -r d; printf '%s|' \"$a\" \"$b\" \"$c\" \"$d\" | tr '\\001' '^'");
    let out = s.told("codex", "\u{1}auto on\n\u{1}seen A > B\norder it\n\u{1}auto off\n", "");
    assert_eq!(text(&out.stdout).trim(), "^auto on|^seen A > B|order it|^auto off|", "{}", text(&out.stderr));
    s.script("engine", "read -r line; [ \"$OPENFALL_NEEDS_ACCESS\" = 1 ] || exit 3; case \"$line\" in what*) echo 441;; *) echo 'Enable it.' >&2; exit 77;; esac");
    let out = s.told("codex", "what is 18% of 2450\n", "1");
    assert_eq!((out.status.code(), text(&out.stdout).trim()), (Some(0), "441"));
    let out = s.told("codex", "click Save\n", "1");
    assert_eq!((out.status.code(), text(&out.stderr).trim()), (Some(77), "Enable it."));
}

#[test]
fn what_an_agent_says_about_its_own_trouble_is_shown() {
    let s = Stage::new("trouble");
    s.script("agy", "cat > /dev/null; echo 'Not signed in. Please sign in first' >&2; exit 1");
    let out = s.run("agy");
    assert!(!out.status.success() && text(&out.stderr).contains("Please sign in first"), "{}", text(&out.stderr));
    // Without a word of its own there is still a hint, and a key never gets out.
    s.script("agy", "cat > /dev/null; exit 1");
    assert!(text(&s.run("agy").stderr).contains("Check that your AI is signed in"));
    s.script("agy", "cat > /dev/null; echo 'Bad key sk-ant-api03-abc' >&2; exit 1");
    let said = text(&s.run("agy").stderr);
    assert!(said.contains("Bad key") && !said.contains("api03"), "{said}");
}

#[test]
fn agy_is_asked_on_stdin_and_answers_in_events() {
    let s = Stage::new("agy");
    // It repeats what it was asked, after more events than anybody wants to keep.
    s.script("agy", r#"read -r ask; case "$*" in *say*) exit 9;; esac
case "$ask" in '{"event":"user","message":{"content":"'*'say \"hi\"'*) ;; *) exit 8;; esac
i=0; while [ $i -lt 400 ]; do echo '{"event":"step_update","step_update":{"text_delta":"some words that are not the answer"}}'; i=$((i+1)); done
printf '%s\n' '{"event":"result","result":{"status":"SUCCESS","response":"Said hi.\n"}}'"#);
    let out = s.run("agy");
    assert_eq!((out.status.code(), text(&out.stdout).trim()), (Some(0), "Said hi."), "{}", text(&out.stderr));
    s.script("agy", "cat > /dev/null; echo '{\"event\":\"result\",\"result\":{\"status\":\"ERROR\",\"response\":\"\",\"error\":\"no such model\"}}'; exit 1");
    assert!(text(&s.run("agy").stderr).contains("no such model"));
    // It ends well although it was not allowed to do anything.
    s.script("agy", "cat > /dev/null; echo 'tool openfall/act was denied; add it to permissions.allow' >&2; echo '{\"event\":\"result\",\"result\":{\"status\":\"SUCCESS\",\"response\":\"I could not.\"}}'");
    let out = s.run("agy");
    assert!(!out.status.success() && text(&out.stderr).contains("mcp(openfall/*)"), "{}", text(&out.stderr));
}
