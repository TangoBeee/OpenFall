//! Running a program of the system for a short while: its output up to a size, for a time at most.
use std::{
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Default)]
pub struct Ran {
    pub out: Vec<u8>,
    pub err: Vec<u8>,
    /// None when it was stopped.
    pub code: Option<i32>,
    /// There was more than was kept.
    pub cut: bool,
    /// It was stopped because its time was over.
    pub late: bool,
}

/// All it says up to `most` bytes. The rest is read and dropped: a program that cannot write waits.
fn keep(from: Option<impl Read + Send + 'static>, most: usize) -> thread::JoinHandle<(Vec<u8>, bool)> {
    thread::spawn(move || {
        let (mut kept, mut more, mut part) = (vec![], false, [0u8; 8192]);
        let Some(mut from) = from else { return (kept, false) };
        while let Ok(n) = from.read(&mut part) {
            if n == 0 { break; }
            let room = most.saturating_sub(kept.len()).min(n);
            kept.extend_from_slice(&part[..room]);
            more |= room < n;
        }
        (kept, more)
    })
}
/// It and all that it started.
fn end(child: &mut Child) {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL); }
    let _ = child.kill();
    let _ = child.wait();
}

/// Run it to its end, for `time` at most and until `stop` says so, and keep `most` bytes of what it says.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn run(c: &mut Command, time: Duration, most: usize, stop: &dyn Fn() -> bool) -> io::Result<Ran> { run_on(c, b"", time, most, stop) }

/// The same with a few words for it to read. Who looks at the list of all programs does not see those.
pub fn run_on(c: &mut Command, input: &[u8], time: Duration, most: usize, stop: &dyn Fn() -> bool) -> io::Result<Ran> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    std::os::unix::process::CommandExt::process_group(c, 0);
    let mut child = c.stdin(if input.is_empty() { Stdio::null() } else { Stdio::piped() }).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Some(mut to) = child.stdin.take() { let _ = to.write_all(input); }
    let (out, err) = (keep(child.stdout.take(), most), keep(child.stderr.take(), most.min(4000)));
    let begun = Instant::now();
    let mut ran = Ran::default();
    loop {
        if let Some(status) = child.try_wait()? { ran.code = status.code(); break; }
        ran.late = begun.elapsed() > time;
        if ran.late || stop() { end(&mut child); break; }
        thread::sleep(Duration::from_millis(if begun.elapsed() < Duration::from_millis(100) { 2 } else { 15 }));
    }
    // A program that it started and that goes on may still hold the pipe.
    let done = Instant::now();
    while !(out.is_finished() && err.is_finished()) && done.elapsed() < Duration::from_millis(300) { thread::sleep(Duration::from_millis(2)); }
    if out.is_finished() { let (text, cut) = out.join().unwrap_or_default(); (ran.out, ran.cut) = (text, cut); }
    if err.is_finished() { ran.err = err.join().unwrap_or_default().0; }
    Ok(ran)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    fn sh(line: &str, time: u64, most: usize) -> Ran { run(Command::new("/bin/sh").args(["-c", line]), Duration::from_millis(time), most, &|| false).unwrap() }
    #[test]
    fn a_program_runs_for_a_while_and_says_so_much() {
        let ran = sh("echo one; echo two >&2; exit 3", 5000, 1000);
        assert_eq!((ran.out.as_slice(), ran.err.as_slice(), ran.code, ran.cut, ran.late), (&b"one\n"[..], &b"two\n"[..], Some(3), false, false));
        let ran = sh("yes | head -c 300000", 5000, 1000);
        assert_eq!((ran.out.len(), ran.cut, ran.code), (1000, true, Some(0)));
        let begun = Instant::now();
        let ran = sh("echo first; sleep 20", 200, 1000);
        assert!(ran.late && ran.code.is_none() && begun.elapsed() < Duration::from_secs(5));
        let ran = run(Command::new("/bin/sleep").arg("20"), Duration::from_secs(20), 10, &|| true).unwrap();
        assert!(!ran.late && ran.code.is_none() && begun.elapsed() < Duration::from_secs(5));
        let ran = run_on(&mut Command::new("/bin/cat"), b"read this", Duration::from_secs(5), 100, &|| false).unwrap();
        assert_eq!((ran.out.as_slice(), ran.code), (&b"read this"[..], Some(0)));
    }
}
