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
        Some(Self {child,addr,proof,_root:root})
    }

    pub fn hear(&mut self, samples: &[i16], stop: &AtomicBool) -> Option<String> {
        if samples.len() < 1600 { return Some(String::new()); }
        let start = Instant::now();
        while !stop.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(15) {
            #[cfg(windows)]
            if !self.child.running() { break; }
            #[cfg(not(windows))]
            if self.child.try_wait().ok()?.is_some() { break; }
            if let Ok(stream) = TcpStream::connect_timeout(&self.addr,Duration::from_millis(100)) {
                return infer(stream,&self.proof,samples).ok();
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        None
    }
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

fn infer(stream: TcpStream, proof: &str, samples: &[i16]) -> io::Result<String> {
    let addr = stream.peer_addr()?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut wire = BufReader::new(stream);
    write!(wire.get_mut(),"GET /ready.txt HTTP/1.1\r\nHost: {addr}\r\n\r\n")?;
    if response(&mut wire)? != proof { return Err(io::ErrorKind::PermissionDenied.into()); }
    wire.get_mut().set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut body = b"--speech\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\nContent-Type: audio/wav\r\n\r\n".to_vec();
    body.extend(wav_bytes(samples));
    body.extend(b"\r\n--speech--\r\n");
    write!(wire.get_mut(),"POST /inference HTTP/1.1\r\nHost: {addr}\r\nContent-Type: multipart/form-data; boundary=speech\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len())?;
    wire.get_mut().write_all(&body)?;
    let value: serde_json::Value = serde_json::from_str(&response(&mut wire)?)?;
    value["text"].as_str().map(clean_transcript).ok_or(io::ErrorKind::InvalidData.into())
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
            let reply = r#"{"text":"[Silence] hello"}"#;
            write!(wire.get_mut(),"HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{reply}",reply.len()).unwrap();
        }
    });
    let hear = || infer(TcpStream::connect(addr).unwrap(),"right",&[1;1600]);
    assert!(hear().is_err());
    for _ in 0..2 { assert_eq!(hear().unwrap(),"hello"); }
    peer.join().unwrap();
}

fn configure(cmd: &mut Command, addr: SocketAddr, root: &Path, model: &Path, silero: Option<&Path>) {
    cmd.args(["--host","127.0.0.1","--port",&addr.port().to_string(),"--public"])
        .arg(root).arg("-m").arg(model).args(["-l","auto","--prompt","Openfall"]);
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
