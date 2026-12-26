use crate::engine::session;
use std::{env, process::Command, thread};

pub(crate) fn review(control: &dyn session::Gate, title: &str, detail: &str) -> session::Result<()> {
    use serde_json::json;
    use std::{
        io::Write,
        process::Stdio,
        time::{Duration, Instant},
    };
    const FAIL: &str = "Approval window unavailable. Nothing was sent.";
    if detail.chars().nth(session::REVIEW_LIMIT).is_some() {
        return Err("Approval text too long".into());
    }
    let exe = env::current_exe().map_err(|_| FAIL)?;
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new(exe.with_file_name("openfall-review"));
    #[cfg(not(target_os = "macos"))]
    let mut cmd = {
        let mut c = Command::new(exe);
        c.arg("--review");
        c
    };
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| FAIL)?;
    let payload = json!({"title":title,"detail":detail}).to_string();
    let sent = child.stdin.take().is_some_and(|mut s| s.write_all(payload.as_bytes()).is_ok());
    let start = Instant::now();
    let mut changed = false;
    while sent && start.elapsed() < Duration::from_secs(45) && control.check().is_ok() {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() && child.wait_with_output().is_ok_and(|o| o.stdout == b"allow\n") {
                    return Ok(());
                }
                return Err("Denied or expired. Nothing was sent.".into());
            }
            // They changed their mind in words: this step is off, and is not an approval.
            Ok(None) if control.waiting() => { changed = true; break }
            Ok(None) => thread::sleep(Duration::from_millis(15)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    if changed { return Err("Not sent: the person said something new.".into()); }
    Err("Expired or cancelled. Nothing was sent.".into())
}
