//! An agent with a program of its own starts its tools itself. When the engine that waits for them
//! runs already, the tool's process only passes lines on between the two: over this computer's own
//! address, to one connection, which has to know the word that was made for it.
use std::{
    env,
    hash::{BuildHasher, Hasher},
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

/// Where the engine waits, and the word: "port word".
pub const VAR: &str = "OPENFALL_JOIN";

/// 128 bits that nobody can guess. The standard library takes the keys of a hasher from the system.
pub fn secret() -> String { (0..2).map(|_| format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish())).collect() }

/// The engine's side: open until the one who knows the word has come.
pub struct Door { listener: TcpListener, word: String, port: u16 }
impl Door {
    pub fn open() -> Result<Self, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        Ok(Self { listener, word: secret(), port })
    }
    pub fn address(&self) -> String { format!("{} {}", self.port, self.word) }
    /// Whoever does not say the word at once is sent away.
    pub fn wait(self) -> Option<TcpStream> {
        let (end, word) = (Instant::now() + Duration::from_secs(600), self.word.as_bytes());
        self.listener.set_nonblocking(true).ok()?;
        while Instant::now() < end {
            let Ok((mut stream, _)) = self.listener.accept() else { thread::sleep(Duration::from_millis(10)); continue };
            let mut said = vec![0; word.len() + 1];
            let ready = stream.set_nonblocking(false).and_then(|()| stream.set_read_timeout(Some(Duration::from_secs(2)))).and_then(|()| stream.read_exact(&mut said));
            if ready.is_err() || said.pop() != Some(b'\n') || said.iter().zip(word).fold(0, |d, (a, b)| d | (a ^ b)) != 0 { continue; }
            let _ = stream.set_nodelay(true);
            return stream.set_read_timeout(None).is_ok().then_some(stream);
        }
        None
    }
}

/// The tool's side. False when no engine waits for it: then it is the tool itself.
pub fn relay() -> bool {
    let Some(address) = env::var(VAR).ok() else { return false };
    let joined = || -> io::Result<()> {
        let (port, word) = address.split_once(' ').ok_or(io::ErrorKind::InvalidInput)?;
        let mut to = TcpStream::connect((Ipv4Addr::LOCALHOST, port.parse().map_err(|_| io::ErrorKind::InvalidInput)?))?;
        to.set_nodelay(true)?;
        to.write_all(format!("{word}\n").as_bytes())?;
        let from = to.try_clone()?;
        // Either end may leave: then this process has nothing left to do.
        thread::spawn(move || { let _ = pass(io::stdin().lock(), &mut to); let _ = to.shutdown(std::net::Shutdown::Both); });
        pass(BufReader::new(from), &mut io::stdout().lock())
    };
    let _ = joined();
    true
}
/// Line by line, and at once.
fn pass(mut from: impl BufRead, to: &mut impl Write) -> io::Result<()> {
    let mut line = Vec::new();
    while { line.clear(); from.read_until(b'\n', &mut line)? > 0 } { to.write_all(&line)?; to.flush()?; }
    Ok(())
}

#[test]
fn only_who_knows_the_word_comes_in() {
    let door = Door::open().unwrap();
    let address = door.address();
    let (port, word) = address.split_once(' ').unwrap();
    let port: u16 = port.parse().unwrap();
    assert!(word.len() == 32 && secret() != secret());
    let waits = thread::spawn(move || door.wait());
    for wrong in ["", "\n", "0123456789abcdef0123456789abcdef\n", &format!("{}\n", &word[..31])] {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        let _ = s.write_all(wrong.as_bytes());
        let _ = s.shutdown(std::net::Shutdown::Write);
        assert_eq!(s.read(&mut [0; 8]).unwrap_or(0), 0, "nothing is said to {wrong:?}");
    }
    let mut right = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    right.write_all(format!("{word}\nhello\n").as_bytes()).unwrap();
    let mut got = String::new();
    BufReader::new(waits.join().unwrap().unwrap()).read_line(&mut got).unwrap();
    assert_eq!(got, "hello\n");
}
