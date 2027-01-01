//! One child per listening worker. Prove it serves our empty folder on the same
//! connection before sending any speech (another process could win the port).
#![cfg_attr(test,allow(dead_code))]
use super::{clean_transcript,wav_bytes};
use std::{io::{self,BufRead,BufReader,Read,Write}, net::{TcpListener,TcpStream,SocketAddr},
    path::Path, process::Command, time::{Duration,Instant}, sync::atomic::{AtomicBool,Ordering}};

#[cfg(not(windows))]
use std::process::{Child,Stdio};
#[cfg(windows)]
mod windows_child;
#[cfg(windows)]
use windows_child::Child;

pub struct Server {
    child: Child,
    addr: SocketAddr,
    proof: String,
    _root: tempfile::TempDir,
    tongue: Tongue,
}

#[cfg(not(windows))]
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    pub fn start(cli: &Path, model: &Path, silero: Option<&Path>) -> Option<Self> {
        let bin = cli.with_file_name(format!("whisper-server{}",std::env::consts::EXE_SUFFIX));
        if !bin.is_file() { return None; }
        let root = tempfile::tempdir().ok()?;
        let proof = format!("{:016x}{:016x}",getrandom::u64().ok()?,getrandom::u64().ok()?);
        std::fs::write(root.path().join("ready.txt"),&proof).ok()?;
        let addr = TcpListener::bind(("127.0.0.1",0)).ok()?.local_addr().ok()?;
        let mut cmd = Command::new(bin);
        configure(&mut cmd,addr,root.path(),model,silero);
        #[cfg(target_os="linux")]
        {
            use std::os::unix::process::CommandExt;
            let parent = std::process::id();
            // The transcription worker owns this child for its entire life.
            unsafe { cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG,libc::SIGKILL) != 0 { return Err(io::Error::last_os_error()); }
                if libc::getppid() as u32 != parent { return Err(io::ErrorKind::Interrupted.into()); }
                Ok(())
            }); }
        }
        #[cfg(windows)]
        let child = Child::start(&cmd)?;
        #[cfg(not(windows))]
        let child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
        Some(Self {child,addr,proof,_root:root,tongue:Tongue::kept(crate::providers::config_dir().as_deref())})
    }

    pub fn hear(&mut self, samples: &[i16], stop: &AtomicBool) -> Option<String> {
        let tongue = self.tongue.now().map(str::to_owned);
        self.ask(samples,stop,tongue.as_deref(),false).map(|v| v["text"].as_str().map(clean_transcript).filter(|s| !super::echo(s)).unwrap_or_default())
    }

    /// After a sentence, while nobody waits: which language was it? The next one is understood faster for that.
    pub fn learn(&mut self, samples: &[i16], stop: &AtomicBool) {
        if samples.len() < 16_000 || !self.tongue.due(Instant::now()) { return; }
        if let Some(name) = self.ask(samples,stop,None,true).and_then(|v| v["language"].as_str().map(str::to_owned)) {
            self.tongue.heard(&name,Instant::now());
            if let Some(dir) = crate::providers::config_dir() { self.tongue.keep(&dir); }
        }
    }

    fn ask(&mut self, samples: &[i16], stop: &AtomicBool, tongue: Option<&str>, about: bool) -> Option<serde_json::Value> {
        if samples.len() < 1600 { return Some(serde_json::Value::Null); }
        let start = Instant::now();
        while !stop.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(15) {
            #[cfg(windows)]
            if !self.child.running() { break; }
            #[cfg(not(windows))]
            if self.child.try_wait().ok()?.is_some() { break; }
            if let Ok(stream) = TcpStream::connect_timeout(&self.addr,Duration::from_millis(100)) {
                return infer(stream,&self.proof,samples,tongue,self.tongue.hint(crate::net::navigation::english()),about).ok();
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        None
    }
}

/// The language somebody speaks. To find it out takes as long as the words themselves, so it is not asked for each sentence.
#[derive(Default)]
struct Tongue { name: Option<String>, mixed: bool, asked: Option<Instant> }
impl Tongue {
    fn now(&self) -> Option<&str> { self.name.as_deref().filter(|_| !self.mixed) }
    /// The words people ask for things with are hinted only to who speaks English: another language would be turned into it.
    fn hint(&self, english: bool) -> &'static str {
        if !self.mixed && self.name.as_deref().map_or(english, |name| matches!(name,"english" | "en")) { super::WORDS } else { super::NAME }
    }
    fn due(&self, now: Instant) -> bool { !self.mixed && self.asked.is_none_or(|at| now.duration_since(at) >= Duration::from_secs(60)) }
    /// The first sentence after a start is understood as fast as the others. Two languages are not kept: one may have been a mistake.
    fn kept(dir: Option<&Path>) -> Self {
        let name = dir.and_then(|d| std::fs::read_to_string(d.join("spoken-language")).ok()).map(|s| s.trim().to_owned());
        Self { name: name.filter(|s| (2..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase())), ..Self::default() }
    }
    fn keep(&self, dir: &Path) {
        let file = dir.join("spoken-language");
        let _ = match self.now() { Some(name) => std::fs::write(file,name), None => std::fs::remove_file(file) };
    }
    /// Who has spoken two languages may do so again: from then on each sentence is asked.
    fn heard(&mut self, name: &str, now: Instant) {
        self.asked = Some(now);
        if name.is_empty() { return; }
        self.mixed |= self.name.as_deref().is_some_and(|old| old != name);
        self.name = Some(name.to_owned());
    }
}

#[test]
fn a_language_is_kept_until_another_one_is_heard() {
    let (mut t, now) = (Tongue::default(), Instant::now());
    assert!(t.now().is_none() && t.due(now));
    t.heard("english",now);
    assert_eq!(t.now(),Some("english"));
    assert!(!t.due(now + Duration::from_secs(59)) && t.due(now + Duration::from_secs(60)));
    assert!(t.hint(false) == super::WORDS);
    t.heard("hindi",now);
    assert!(t.hint(true) == super::NAME);
    assert!(t.now().is_none() && !t.due(now + Duration::from_secs(600)));
}

#[test]
fn the_language_is_still_known_after_a_start() {
    let dir = tempfile::tempdir().unwrap();
    let now = Instant::now();
    assert!(Tongue::kept(Some(dir.path())).now().is_none());
    let mut t = Tongue::default();
    t.heard("german",now);
    t.keep(dir.path());
    let mut t = Tongue::kept(Some(dir.path()));
    assert!(t.now() == Some("german") && t.due(now));
    t.heard("english",now);
    t.keep(dir.path());
    assert!(Tongue::kept(Some(dir.path())).now().is_none());
    std::fs::write(dir.path().join("spoken-language"),"en\r\nx: y").unwrap();
    assert!(Tongue::kept(Some(dir.path())).now().is_none());
}

/// How much sound the model looks at, in 50ths of a second. By itself it takes half a minute each time, however short the words.
/// Too little makes it repeat itself: some room stays, and never less than ten seconds.
fn room(samples: usize) -> usize { (samples.div_ceil(320) + 256).clamp(512,1500) }

#[test]
fn short_words_take_little_room_and_long_ones_all_of_it() {
    assert_eq!([16_000,16_000 * 5,16_000 * 11,16_000 * 25].map(room),[512,512,806,1500]);
}

fn response(wire: &mut BufReader<TcpStream>) -> io::Result<String> {
    let mut lines = wire.by_ref().take(8192).lines();
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    if !lines.next().ok_or_else(invalid)??.starts_with("HTTP/1.1 200 ") { return Err(invalid()); }
    let mut len = None;
    loop {
        let line = lines.next().ok_or_else(invalid)??;
        if line.is_empty() { break; }
        if let Some((name,value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("Content-Length") { len = value.trim().parse::<usize>().ok(); }
        }
    }
    let mut buf = vec![0;len.filter(|n| *n <= 65536).ok_or_else(invalid)?];
    wire.read_exact(&mut buf)?;
    String::from_utf8(buf).map_err(|_| invalid())
}

fn infer(stream: TcpStream, proof: &str, samples: &[i16], tongue: Option<&str>, hint: &str, about: bool) -> io::Result<serde_json::Value> {
    let addr = stream.peer_addr()?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut wire = BufReader::new(stream);
    write!(wire.get_mut(),"GET /ready.txt HTTP/1.1\r\nHost: {addr}\r\n\r\n")?;
    if response(&mut wire)? != proof { return Err(io::ErrorKind::PermissionDenied.into()); }
    wire.get_mut().set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut body = b"--speech\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\nContent-Type: audio/wav\r\n\r\n".to_vec();
    body.extend(wav_bytes(samples));
    let mut fields = vec![("audio_ctx",room(samples.len()).to_string()),("language",tongue.unwrap_or("auto").to_owned()),("prompt",hint.to_owned())];
    if about { fields.push(("response_format","verbose_json".into())); }
    for (name,value) in fields { body.extend(format!("\r\n--speech\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}").bytes()); }
    body.extend(b"\r\n--speech--\r\n");
    write!(wire.get_mut(),"POST /inference HTTP/1.1\r\nHost: {addr}\r\nContent-Type: multipart/form-data; boundary=speech\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len())?;
    wire.get_mut().write_all(&body)?;
    let value: serde_json::Value = serde_json::from_str(&response(&mut wire)?)?;
    if value["text"].is_string() { Ok(value) } else { Err(io::ErrorKind::InvalidData.into()) }
}

#[test]
fn portable_regression_only_our_listener_receives_audio() {
    let listener = TcpListener::bind(("127.0.0.1",0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let peer = std::thread::spawn(move || {
        for proof in ["other","right","right"] {
            let mut wire = BufReader::new(listener.accept().unwrap().0);
            wire.get_ref().set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let headers = |w: &mut BufReader<TcpStream>| w.lines().map(Result::unwrap).take_while(|s| !s.is_empty()).collect::<Vec<_>>();
            assert!(headers(&mut wire)[0].starts_with("GET /ready.txt "));
            write!(wire.get_mut(),"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n{proof}").unwrap();
            if proof == "other" { assert!(headers(&mut wire).is_empty()); continue; }
            let post = headers(&mut wire);
            assert!(post[0].starts_with("POST /inference "));
            let mut body = vec![0;post.iter().find_map(|s| s.strip_prefix("Content-Length: ")).unwrap().parse().unwrap()];
            wire.read_exact(&mut body).unwrap();
            assert!(body.windows(4).any(|s| s == b"RIFF"));
            assert!(String::from_utf8_lossy(&body).contains("name=\"audio_ctx\"\r\n\r\n512\r\n--speech"));
            let reply = r#"{"text":"[Silence] hello"}"#;
            write!(wire.get_mut(),"HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{reply}",reply.len()).unwrap();
        }
    });
    let hear = || infer(TcpStream::connect(addr).unwrap(),"right",&[1;1600],None,"Openfall",false).map(|v| clean_transcript(v["text"].as_str().unwrap()));
    assert!(hear().is_err());
    for _ in 0..2 { assert_eq!(hear().unwrap(),"hello"); }
    peer.join().unwrap();
}

/// Half of what the computer has: the person and the task work on it too.
fn threads(all: usize) -> usize { (all / 2).clamp(4,6).min(all.max(1)) }

fn configure(cmd: &mut Command, addr: SocketAddr, root: &Path, model: &Path, silero: Option<&Path>) {
    cmd.args(["--host","127.0.0.1","--port",&addr.port().to_string(),"--public"])
        .arg(root).arg("-m").arg(model).args(["-l","auto","-nlp","--prompt",super::NAME,"-t",&threads(std::thread::available_parallelism().map_or(4,|n| n.get())).to_string()]);
    if let Some(vad) = silero { cmd.arg("--vad").arg("--vad-model").arg(vad); }
}

#[test]
fn portable_regression_public_folder() {
    let mut cmd = Command::new("whisper-server");
    configure(&mut cmd,"127.0.0.1:1234".parse().unwrap(),Path::new("proof"),Path::new("model"),None);
    assert!(cmd.get_args().collect::<Vec<_>>().windows(2).any(|w| w == ["--public","proof"]));
}

pub(crate) fn retry(failed: Instant, now: Instant) -> bool {
    now.duration_since(failed) >= Duration::from_secs(60)
}

#[test]
fn portable_regression_server_retry() {
    let failed = Instant::now();
    assert!(!retry(failed,failed + Duration::from_secs(59)));
    assert!(retry(failed,failed + Duration::from_secs(60)));
}

/// With OPENFALL_HEAR=<folder>: the real speech program there understands real sentences, and soon enough.
#[test]
fn real_sentences_are_understood_at_once() {
    let Some(dir) = std::env::var_os("OPENFALL_HEAR").map(std::path::PathBuf::from) else { return };
    let stop = AtomicBool::new(false);
    let cli = dir.join("Release").join(format!("whisper-cli{}",std::env::consts::EXE_SUFFIX));
    let mut server = Server::start(&cli,&dir.join("ggml-base.bin"),None).unwrap();
    let mut worst = Duration::ZERO;
    for round in 0..2 {
        for (file,words) in [("0","stop"),("1","open the calculator"),("2","capital of france"),("3","calculator and add"),("4","three laptops")] {
            let wav = std::fs::read(dir.join(format!("{file}.wav"))).unwrap();
            let at = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
            let samples: Vec<i16> = wav[at..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0],b[1]])).collect();
            let start = Instant::now();
            let text = server.hear(&samples,&stop).unwrap();
            let took = start.elapsed();
            println!("{:.2} s for {:.1} s of speech: {text}",took.as_secs_f32(),samples.len() as f32 / 16_000.);
            assert!(text.to_lowercase().contains(words),"{text}");
            server.learn(&samples,&stop);
            if round > 0 { worst = worst.max(took); }
        }
        assert_eq!(server.tongue.now(),Some("english"));
    }
    assert!(worst < Duration::from_millis(1200),"{worst:?}");
}
