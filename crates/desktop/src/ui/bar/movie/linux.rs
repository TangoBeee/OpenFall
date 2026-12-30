use super::*;
use std::{
    collections::VecDeque,
    os::{
        fd::AsRawFd,
        unix::{net::UnixStream, process::CommandExt},
    },
};

use crate::record_pipeline::{pipeline, INSTALL};

pub(super) fn capture(req: Request) -> Result<PathBuf, String> {
    let available = |tool: &str, argument: &str| {
        crate::platform::command::run(Command::new(tool).arg(argument), Duration::from_secs(5), 0, &|| req.stopped())
            .is_ok_and(|r| r.code == Some(0))
    };
    if !available("gst-launch-1.0", "--version") {
        return Err(INSTALL.into());
    }
    let installed = |element: &str| available("gst-inspect-1.0", element);
    let (mut reader, output) = UnixStream::pair().map_err(|e| e.to_string())?;
    let fd = output.as_raw_fd();
    let (ext, args) = pipeline(req.microphone, fd, installed)?;
    let mut source =
        crate::platform::recording_source(req.window, installed("pipewiresrc"), installed("ximagesrc"), &|| req.stopped())?;
    let mut privacy = crate::platform::RecordingPrivacy::default();
    if req.stopped() {
        return Err("Stopped.".into());
    }
    if !privacy.allowed(source.xid) {
        return Err("Can’t verify that all visible windows are safe to record.".into());
    }
    let mut start = Command::new("gst-launch-1.0");
    start
        .args(["-q", "-e"])
        .args(&source.source)
        .args(args)
        .stdin(source.pipe.take().map_or_else(Stdio::null, Stdio::from))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let parent = std::process::id();
    // Only this child inherits the media socket. On a bar crash ask it for EOS too.
    unsafe {
        start.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) < 0
                || libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGINT) < 0
                || libc::getppid() as u32 != parent
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let (path, mut file) = reserve(ext)?;
    let reserved = Reserved::new(path);
    let mut child = start.spawn().map_err(|_| INSTALL)?;
    drop(output);
    drop(start);
    let (tx, rx) = mpsc::sync_channel(64);
    thread::spawn(move || loop {
        let mut data = vec![0; 65536];
        match reader.read(&mut data) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                data.truncate(n);
                if tx.send(data).is_err() {
                    break;
                }
            }
        }
    });
    let start = Instant::now();
    let mut last = start;
    let mut ready = false;
    let mut stopping = None;
    let mut held = VecDeque::new();
    let mut bytes = 0u64;
    let mut problem = None;
    let mut fragments = crate::record_pipeline::Fragments::default();
    loop {
        let data = rx.recv_timeout(Duration::from_millis(50));
        let eof = matches!(data, Err(mpsc::RecvTimeoutError::Disconnected));
        if let Ok(data) = data {
            if !ready {
                req.started();
                ready = true;
            }
            bytes += data.len() as u64;
            if bytes > LIMIT {
                problem = Some("Recording reached 1 GB.");
            }
            if problem.is_none() {
                held.push_back((Instant::now(), data));
            }
        }
        if last.elapsed() >= Duration::from_millis(300) || eof {
            if !privacy.allowed(source.xid) {
                problem = Some("Stopped to protect a window.");
            }
            last = Instant::now();
            while problem.is_none() && held.front().is_some_and(|(t, _)| eof || t.elapsed() >= Duration::from_secs(2)) {
                let (_, chunk) = held.pop_front().unwrap();
                let result = if ext == "mp4" { fragments.append(&chunk, &mut file) } else { file.write_all(&chunk) };
                if result.is_err() {
                    problem = Some("Couldn’t save the recording.");
                }
            }
        }
        if eof {
            break;
        }
        if let Some(at) = stopping {
            if Instant::now() >= at {
                let _ = child.kill();
                break;
            }
        } else if req.stopped()
            || start.elapsed() >= req.seconds
            || bytes >= 980_000_000
            || problem.is_some()
            || !ready && start.elapsed() > Duration::from_secs(12)
        {
            unsafe {
                libc::kill(child.id() as i32, libc::SIGINT);
            }
            stopping = Some(Instant::now() + Duration::from_secs(5));
        }
    }
    // Closing the media socket can precede a stuck plugin shutdown.
    let end = stopping.unwrap_or_else(|| Instant::now() + Duration::from_secs(5));
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(20)),
            _ => {
                if child.kill().is_ok() { let _ = child.wait(); }
                break false;
            }
        }
    };
    let saved = file.metadata().is_ok_and(|m| m.len() > 0);
    drop(file);
    if !saved {
        return Err(problem.unwrap_or(if success { "No video was saved." } else { INSTALL }).into());
    }
    if let Some(msg) = problem {
        req.notice(msg);
    }
    Ok(reserved.keep())
}
