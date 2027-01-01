//! Signing in instead of pasting a key, only where the company offers it to other programs: ChatGPT and
//! OpenRouter. It happens in the person's own browser; no password is ever seen here. Claude Code and Codex
//! sign in by themselves, so those are only opened.
#![cfg_attr(target_os = "android", allow(dead_code))]
use super::*;
use std::net::{TcpListener, TcpStream};

/// How long somebody may take in the browser.
const PATIENT: Duration = Duration::from_secs(5 * 60);
const TOO_LATE: &str = "Nobody finished signing in, so nothing was changed. Try again when you are ready.";
pub(super) const NOT_ALLOWED: &str = "You did not allow it, so nothing was changed.";

pub(super) fn random(bytes: usize) -> Result<String> {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).map_err(|_| "This computer gave no random numbers.")?;
    Ok(url64(&b))
}
pub(super) fn url64(b: &[u8]) -> String { base64(b).trim_end_matches('=').replace('+', "-").replace('/', "_") }
/// What the service keeps of the secret that only this program knows.
pub(super) fn challenge(verifier: &str) -> String { url64(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()).as_ref()) }
pub(super) fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub(super) fn query(pairs: &[(&str, &str)]) -> String { pairs.iter().map(|(k, v)| format!("{k}={}", escape(v))).collect::<Vec<_>>().join("&") }
fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(n)) => { out.push(n); i += 3; }
            (b'+', _) => { out.push(b' '); i += 1; }
            (c, _) => { out.push(c); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What came back from the browser.
#[derive(Debug, Default)]
pub(super) struct Back(Vec<(String, String)>);
impl Back {
    pub(super) fn get(&self, name: &str) -> Option<&str> { self.0.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty()) }
}
/// Waits on this computer, and only there, for the browser to come back.
pub(super) struct Door { doors: Vec<TcpListener>, pub(super) port: u16, path: &'static str }
impl Door {
    pub(super) fn open(wish: u16, path: &'static str) -> Result<Self> {
        let first = TcpListener::bind(("127.0.0.1", wish)).or_else(|_| TcpListener::bind(("127.0.0.1", 0))).map_err(|_| "This computer did not let the browser come back to Openfall.")?;
        let port = first.local_addr().map_err(|e| e.to_string())?.port();
        // "localhost" is the other kind of address in some browsers.
        let doors: Vec<_> = std::iter::once(first).chain(TcpListener::bind(("::1", port))).collect();
        for d in &doors { d.set_nonblocking(true).map_err(|e| e.to_string())?; }
        Ok(Self { doors, port, path })
    }
    /// Only an answer to this very question counts: it carries `state` back. One service leaves that out of a no.
    pub(super) fn wait(&self, state: &str, long: Duration) -> Result<Back> {
        let begun = Instant::now();
        while begun.elapsed() < long {
            for door in &self.doors {
                let Ok((mut s, _)) = door.accept() else { continue };
                let Some(back) = self.read(&mut s) else { answer(&mut s, "404 Not Found", "There is nothing here."); continue };
                let ours = back.get("state") == Some(state);
                if back.get("error").is_some() && (ours || back.get("state").is_none()) {
                    answer(&mut s, "200 OK", "Nothing was changed. You can close this page.");
                    return Err(NOT_ALLOWED.into());
                }
                if !ours || back.get("code").is_none() { answer(&mut s, "400 Bad Request", "This page does not belong to a sign-in that is waiting."); continue }
                answer(&mut s, "200 OK", "Done. You can close this page and go back to Openfall.");
                return Ok(back);
            }
            thread::sleep(Duration::from_millis(40));
        }
        Err(TOO_LATE.into())
    }
    fn read(&self, s: &mut TcpStream) -> Option<Back> {
        s.set_nonblocking(false).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        let mut line = String::new();
        BufReader::new(s.try_clone().ok()?.take(16_384)).read_line(&mut line).ok()?;
        let (path, asked) = line.strip_prefix("GET ")?.split(' ').next()?.split_once('?')?;
        (path == self.path).then(|| Back(asked.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (unescape(k), unescape(v))).collect()))
    }
}
fn answer(s: &mut TcpStream, status: &str, words: &str) {
    let page = format!("<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Openfall</title><style>:root{{color-scheme:light dark}}body{{font:18px system-ui;display:grid;place-items:center;min-height:90vh;margin:0 24px;text-align:center}}</style><p>{words}");
    let _ = write!(s, "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\ncache-control: no-store\r\nreferrer-policy: no-referrer\r\nconnection: close\r\n\r\n{page}", page.len());
}

/// Shows the page of the service. In a test against this computer nothing is opened, the address is only told.
pub(super) fn browse(url: &str) -> Result<()> {
    #[cfg(debug_assertions)]
    if url.starts_with("http://127.0.0.1:") { eprintln!("SIGNIN {url}"); return Ok(()); }
    crate::platform::open_url_os(url, None)
}

/// A form sent to a service: the status and the answer, or None when nobody answered. What is in it goes
/// over stdin and never stands on a command line.
pub(super) fn form(url: &str, pairs: &[(&str, &str)]) -> Option<(u16, Value)> { send(url, "application/x-www-form-urlencoded", &query(pairs)) }
fn send(url: &str, kind: &str, body: &str) -> Option<(u16, Value)> {
    let config = format!("url = {}\nheader = \"content-type: {kind}\"\ndata-binary = {}\n", cfg(url), cfg(body));
    let mut child = curl(url).args(["--silent", "--max-time", "15", "--max-filesize", "1048576", "--write-out", "%{http_code}"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    child.stdin.take()?.write_all(config.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?.stdout;
    let (body, code) = out.split_at(out.len().checked_sub(3)?);
    let code = std::str::from_utf8(code).ok()?.parse().ok().filter(|c| *c > 0)?;
    Some((code, serde_json::from_slice(body).unwrap_or(Value::Null)))
}

/// Written whole or not at all, for this account only.
pub(super) fn keep(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    let wrong = |_| "The sign-in could not be saved on this computer.".to_string();
    let dir = path.parent().ok_or("No config folder")?;
    fs::create_dir_all(dir).map_err(wrong)?;
    let part = dir.join(format!(".signin-{}", random(8)?));
    let mut how = fs::OpenOptions::new();
    how.write(true).create_new(true);
    #[cfg(unix)]
    { use std::os::unix::fs::OpenOptionsExt; how.mode(0o600); }
    let done = how.open(&part).and_then(|mut f| { f.write_all(bytes)?; f.sync_all() }).and_then(|()| fs::rename(&part, path));
    if done.is_err() { let _ = fs::remove_file(&part); }
    done.map_err(wrong)
}

fn openrouter(site: &str) -> Result<String> {
    let (verifier, state) = (random(48)?, random(24)?);
    let door = Door::open(0, "/callback")?;
    let back = format!("http://localhost:{}/callback", door.port);
    browse(&format!("{site}/auth?{}", query(&[("callback_url", &back), ("code_challenge", &challenge(&verifier)), ("code_challenge_method", "S256"), ("key_label", "Openfall"), ("state", &state)])))?;
    let back = door.wait(&state, PATIENT)?;
    exchange(site, back.get("code").unwrap_or_default(), &verifier)
}
fn exchange(site: &str, code: &str, verifier: &str) -> Result<String> {
    let body = json!({"code":code,"code_verifier":verifier,"code_challenge_method":"S256"}).to_string();
    match send(&format!("{site}/api/v1/auth/keys"), "application/json", &body) {
        Some((200..=299, v)) => v["key"].as_str().filter(|k| k.len() >= 16).map(str::to_owned).ok_or("OpenRouter gave no key. Try again.".into()),
        Some((400..=499, _)) => Err("OpenRouter did not accept this sign-in. Try again.".into()),
        Some(_) => Err("OpenRouter has trouble just now. Try again in a minute.".into()),
        None => Err("I can’t reach OpenRouter. Check your internet, then try again.".into()),
    }
}

/// Another program's own sign-in, in a window where the person sees that it is that program.
fn theirs(name: &str, title: &str, words: &[&str], help: &str) -> String {
    let Some(at) = models::locate(name) else {
        return match crate::platform::open_url_os(help, None) {
            Ok(()) => format!("{title} is not on this computer yet. The page that opened shows how to install it. Then choose this again."),
            Err(e) => e,
        };
    };
    if window(&at, words) { format!("Finish signing in to {title} in the window that opened. Then try again here.") }
    else { format!("Open a terminal, type {name} {} and sign in there. Then try again here.", words.join(" ")) }
}
#[cfg(target_os = "macos")]
fn window(program: &std::path::Path, words: &[&str]) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Some(file) = config_dir().map(|d| d.join("sign-in.command")) else { return false };
    let script = format!("#!/bin/sh\nclear\nexec {} {}\n", quoted(&program.to_string_lossy()), words.join(" "));
    keep(&file, script.as_bytes()).is_ok() && fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).is_ok()
        && Command::new("/usr/bin/open").args(["-a", "Terminal"]).arg(&file).status().is_ok_and(|s| s.success())
}
#[cfg(any(target_os = "macos", test))]
fn quoted(s: &str) -> String { format!("'{}'", s.replace('\'', "'\\''")) }
#[cfg(windows)]
fn window(program: &std::path::Path, words: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    const NEW_CONSOLE: u32 = 0x10;
    Command::new(program).args(words).creation_flags(NEW_CONSOLE).spawn().is_ok()
}
#[cfg(all(unix, not(target_os = "macos")))]
fn window(program: &std::path::Path, words: &[&str]) -> bool {
    [("x-terminal-emulator", "-e"), ("gnome-terminal", "--"), ("konsole", "-e"), ("xfce4-terminal", "-x"), ("xterm", "-e")].into_iter()
        .any(|(terminal, run)| Command::new(terminal).arg(run).arg(program).args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok())
}

/// Which AI can be used now, and what to say about it. An error is what to say when none can yet.
pub(crate) fn run(what: &str) -> Result<(&'static str, String)> {
    match what {
        "chatgpt" => chatgpt::sign_in().map(|said| (chatgpt::NAME, said)),
        "openrouter" => {
            let key = openrouter("https://openrouter.ai")?;
            redact::register(&key);
            keep_key("openrouter", &key)?;
            Ok(("openrouter", "Signed in to OpenRouter. You can start.".into()))
        }
        "claude" => Err(theirs("claude", "Claude Code", &["auth", "login"], "https://code.claude.com/docs/en/setup")),
        "codex" => Err(theirs("codex", "Codex", &["login"], "https://developers.openai.com/codex/cli")),
        _ => Err("Choose chatgpt, openrouter, claude or codex.".into()),
    }
}
pub(crate) fn command(args: &[String]) {
    let what = args.get(1).map(String::as_str).unwrap_or_default();
    let (id, said) = match if args[0] == "signout" { chatgpt::sign_out(what).map(|said| (chatgpt::NAME, said)) } else { run(what) } { Ok((id, said)) => (Some(id), said), Err(e) => (None, e) };
    println!("{}", json!({"id":id,"said":said}));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn knock(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nhost: x\r\n\r\n").unwrap();
        let mut all = String::new();
        let _ = s.read_to_string(&mut all);
        all
    }
    #[test]
    fn the_secret_is_shown_only_as_its_fingerprint() {
        // The example of the standard itself, RFC 7636.
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(random(48).unwrap().len() == 64 && random(8).unwrap() != random(8).unwrap());
        assert_eq!((escape("http://a b/ü"), unescape("a%20b+c%2F%C3%BC%zz")), ("http%3A%2F%2Fa%20b%2F%C3%BC".into(), "a b c/ü%zz".into()));
    }
    #[test]
    fn only_the_answer_to_its_own_question_comes_in() {
        let door = Door::open(0, "/callback").unwrap();
        let port = door.port;
        let browser = thread::spawn(move || ["/favicon.ico", "/callback?code=evil", "/callback?code=evil&state=other", "/callback?error=no&state=other", "/callback?state=s-1", "/other?code=c&state=s-1", "/callback?code=c%2B1&state=s-1"].map(|p| knock(port, p)));
        let back = door.wait("s-1", Duration::from_secs(20)).unwrap();
        assert_eq!(back.get("code"), Some("c+1"));
        let got = browser.join().unwrap();
        assert!(got[..6].iter().all(|a| !a.contains("200 OK")) && got[6].contains("200 OK") && got[6].contains("close this page"), "{got:?}");
    }
    #[test]
    fn a_no_and_a_wait_without_end_change_nothing() {
        for no in ["/callback?error=access_denied&state=s", "/callback?error=access_denied"] {
            let door = Door::open(0, "/callback").unwrap();
            let port = door.port;
            let browser = thread::spawn(move || knock(port, no));
            assert_eq!(door.wait("s", Duration::from_secs(20)).unwrap_err(), NOT_ALLOWED);
            browser.join().unwrap();
        }
        assert_eq!(Door::open(0, "/x").unwrap().wait("s", Duration::from_millis(60)).unwrap_err(), TOO_LATE);
    }
    #[test]
    fn a_code_becomes_a_key() {
        let (site, seen) = stubs::stub(vec![(200, json!({"key":"sk-or-v1-made-up-key"}).to_string()), (403, "{}".into()), (500, "{}".into())]);
        assert_eq!(exchange(&site, "c\"1", "v").unwrap(), "sk-or-v1-made-up-key");
        assert!(exchange(&site, "c", "v").unwrap_err().contains("did not accept") && exchange(&site, "c", "v").unwrap_err().contains("trouble"));
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], ("/api/v1/auth/keys".into(), json!({"code":"c\"1","code_verifier":"v","code_challenge_method":"S256"})));
    }
    #[test]
    fn a_program_in_an_odd_folder_is_still_one_word() { assert_eq!(quoted("/a b/it's/claude"), r"'/a b/it'\''s/claude'"); }
}
