pub const MODEL: &str = "qwen3-vl:2b-instruct";

fn percent(line: &[u8]) -> Option<u8> {
    let end = line.iter().position(|&c| c == b'%')?;
    let start = line[..end]
        .iter()
        .rposition(|c| !c.is_ascii_digit())
        .map_or(0, |i| i + 1);
    std::str::from_utf8(&line[start..end])
        .ok()?
        .parse::<u8>()
        .ok()
        .filter(|n| *n <= 100)
}

#[cfg(any(not(test), not(target_os = "macos")))]
fn ollama() -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| {
            dir.join(if cfg!(windows) {
                "ollama.exe"
            } else {
                "ollama"
            })
        })
        .find(|file| file.is_file())
}

#[cfg(any(not(test), not(target_os = "macos")))]
pub fn detect() -> (String, bool) {
    use std::{
        net::{SocketAddr, TcpStream},
        time::Duration,
    };
    let servers = [(11434, "Ollama"), (1234, "LM Studio")]
        .into_iter()
        .filter_map(|(port, name)| {
            TcpStream::connect_timeout(
                &SocketAddr::from(([127, 0, 0, 1], port)),
                Duration::from_millis(250),
            )
            .ok()
            .map(|_| name)
        })
        .collect::<Vec<_>>()
        .join(", ");
    (servers, ollama().is_some())
}

#[cfg(any(not(test), not(target_os = "macos")))]
pub fn pull(mut progress: impl FnMut(u8)) -> &'static str {
    use std::{
        io::{BufReader, Read},
        process::{Command, Stdio},
    };
    let Some(path) = ollama() else {
        return "missing";
    };
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = match cmd
        .args(["pull", MODEL])
        .env("OLLAMA_HOST", "127.0.0.1:11434")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(p) => p,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return "missing",
        Err(_) => return "failed",
    };
    let mut line = Vec::new();
    let mut last = None;
    for byte in BufReader::new(child.stderr.take().unwrap())
        .bytes()
        .map_while(Result::ok)
    {
        if matches!(byte, b'\r' | b'\n' | b'%') {
            line.push(byte);
            if let Some(n) = percent(&line) {
                if last != Some(n) {
                    progress(n);
                    last = Some(n);
                }
            }
            line.clear();
        } else if line.len() < 4096 {
            line.push(byte);
        }
    }
    if child.wait().is_ok_and(|s| s.success()) {
        MODEL
    } else {
        "failed"
    }
}

// The native menu uses this same code as a small bundled executable.
#[cfg(all(target_os = "macos", not(test)))]
mod update;
#[cfg(all(target_os = "macos", not(test)))]
fn main() {
    let mut args = std::env::args_os().skip(1);
    match args.next().as_deref().and_then(|s| s.to_str()) {
        Some("detect") => {
            let (servers, installed) = detect();
            println!("{}{}", if installed { "" } else { "missing:" }, servers);
        }
        Some("pull") => println!("{}", pull(|n| println!("{n}%"))),
        Some("update") => {
            if let Some(url) = args
                .next()
                .and_then(|p| update::check(std::path::Path::new(&p)))
            {
                println!("{url}");
            }
        }
        _ => {}
    }
}

#[test]
fn progress_excludes_terminal_output() {
    assert_eq!(percent(b"\x1b[2Kpulling layer  43%"), Some(43));
    assert_eq!(percent(b"101%"), None);
    assert_eq!(percent(b"error"), None);
    assert_eq!(MODEL, "qwen3-vl:2b-instruct");
}
