//! One listener and database per vault. Expose the loopback socket through a secure tunnel.
use super::*;
use rusqlite::{params, Connection};
use std::{
    collections::HashMap,
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::{
        mpsc::{self, SyncSender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tungstenite::{protocol::WebSocketConfig, Message, WebSocket};

type Socket = WebSocket<TcpStream>;
const DOWN: &str = "Linked memory is unavailable.";
const TIME: Duration = Duration::from_secs(3);
fn config() -> WebSocketConfig {
    WebSocketConfig::default().max_message_size(Some(LIMIT + 33)).max_frame_size(Some(LIMIT + 33))
}
fn socket(s: TcpStream) -> Result<TcpStream> {
    s.set_read_timeout(Some(TIME)).map_err(|_| DOWN)?;
    s.set_write_timeout(Some(TIME)).map_err(|_| DOWN)?;
    s.set_nodelay(true).map_err(|_| DOWN)?;
    Ok(s)
}
fn send(ws: &mut Socket, b: Vec<u8>) -> Result<()> {
    ws.send(Message::Binary(b.into())).map_err(|_| DOWN)
}
fn read(ws: &mut Socket) -> Result<Vec<u8>> {
    match ws.read().map_err(|_| DOWN)? {
        Message::Binary(b) => Ok(b.to_vec()),
        _ => Err(BAD),
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Endpoint {
    pub address: SocketAddr,
    pub access: Key,
}
impl Endpoint {
    fn connect(&self, kind: u8) -> Result<Socket> {
        if !self.address.ip().is_loopback() {
            return Err(DOWN);
        }
        let tcp = socket(TcpStream::connect_timeout(&self.address, TIME).map_err(|_| DOWN)?)?;
        let (mut ws, _) =
            tungstenite::client::client_with_config(format!("ws://{}/", self.address), tcp, Some(config()))
                .map_err(|_| DOWN)?;
        send(&mut ws, [&[kind][..], &self.access].concat())?;
        Ok(ws)
    }
    // Merge in a disposable document. A partial reply never replaces local state.
    pub fn sync(&self, r: &mut Replica, publish: bool) -> Result<()> {
        self.exchange(r, publish, true)
    }
    pub(crate) fn pull(&self, r: &mut Replica) -> Result<()> {
        self.exchange(r, false, false)
    }
    fn exchange(&self, r: &mut Replica, publish: bool, repair: bool) -> Result<()> {
        let mut copy = Replica::new(r.me.clone(), r.vault.clone())?;
        let mut ws = self.connect(1)?;
        let mut previous = [0; 32];
        let mut seen = Vec::new();
        loop {
            let data = read(&mut ws)?;
            if data.is_empty() {
                break;
            }
            if seen.len() >= 5 || data.len() < 244 || seen.contains(&data[44..76].to_vec()) {
                return Err(BAD);
            }
            check(&data)?;
            if data[4..36] == r.vault.id && data[36..44] < r.vault.generation.to_be_bytes()[..] {
                if r.me.member.sign != r.vault.admin || !publish {
                    return Err(BAD);
                }
                seen.push(data[44..76].to_vec());
                continue;
            }
            copy.apply(&data)?;
            seen.push(data[44..76].to_vec());
            if data[44..76] == r.me.member.sign {
                previous = Sha256::digest(&data).into()
            }
        }
        // Yrs snapshots compare both state vectors and deletion sets. Repair a
        // rolled-back relay from the local copy even on a read.
        let remote = copy.doc.transact().snapshot();
        copy.apply(&r.snapshot()?)?;
        if publish || repair && remote != copy.doc.transact().snapshot() {
            let record = copy.snapshot()?;
            send(&mut ws, [previous.as_slice(), &record].concat())?;
            if read(&mut ws)? != Sha256::digest(&record).as_slice() {
                return Err(DOWN);
            }
        } else {
            send(&mut ws, vec![])?
        }
        *r = copy;
        Ok(())
    }
}

struct Rate {
    since: Instant,
    count: usize,
}
impl Rate {
    fn new() -> Self {
        Self { since: Instant::now(), count: 0 }
    }
    fn take(&mut self, max: usize) -> Result<()> {
        if self.since.elapsed() >= Duration::from_secs(1) {
            *self = Self::new()
        }
        self.count += 1;
        if self.count > max {
            Err(DOWN)
        } else {
            Ok(())
        }
    }
}
type Pipe = SyncSender<Vec<u8>>;
struct Relay {
    access: Key,
    db: Mutex<Connection>,
    waiting: Mutex<HashMap<Key, (Pipe, SyncSender<Pipe>)>>,
}
impl Relay {
    fn new(db: Connection, access: Key) -> Result<Self> {
        db.execute_batch("CREATE TABLE IF NOT EXISTS records(writer BLOB PRIMARY KEY,body BLOB NOT NULL)")
            .map_err(|_| DOWN)?;
        Ok(Self { db: Mutex::new(db), access, waiting: Mutex::new(HashMap::new()) })
    }
    fn handle(&self, s: TcpStream) -> Result<()> {
        let mut ws = tungstenite::accept_with_config(socket(s)?, Some(config())).map_err(|_| DOWN)?;
        let hello = read(&mut ws)?;
        if hello.len() != 33 || Sha256::digest(&hello[1..]) != Sha256::digest(self.access) {
            return Err(DOWN);
        }
        match hello[0] {
            1 => self.records(&mut ws),
            2 => self.live(&mut ws),
            _ => Err(BAD),
        }
    }
    // One complete Yrs update per writer. Compare and swap protects a restored or
    // racing writer from overwriting a snapshot it hasn't merged.
    fn records(&self, ws: &mut Socket) -> Result<()> {
        let rows = {
            let db = self.db.lock().map_err(|_| DOWN)?;
            let mut q = db.prepare("SELECT body FROM records LIMIT 6").map_err(|_| DOWN)?;
            let rows = q
                .query_map([], |r| r.get::<_, Vec<u8>>(0))
                .map_err(|_| DOWN)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| DOWN)?;
            rows
        };
        for row in rows {
            send(ws, row)?
        }
        send(ws, vec![])?;
        let msg = read(ws)?;
        if msg.is_empty() {
            return Ok(());
        }
        let record = msg.get(32..).ok_or(BAD)?;
        let writer = check(record)?;
        {
            use rusqlite::OptionalExtension;
            let mut db = self.db.lock().map_err(|_| DOWN)?;
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|_| DOWN)?;
            let first: Option<Vec<u8>> =
                tx.query_row("SELECT body FROM records LIMIT 1", [], |r| r.get(0)).optional().map_err(|_| DOWN)?;
            if let Some(old) = first {
                if old.len() < 244 || old[4..36] != record[4..36] || old[36..44] > record[36..44] {
                    return Err(BAD);
                }
                // Each writer carries the admin's signed grant for this generation.
                if old[36..44] < record[36..44] {
                    tx.execute("DELETE FROM records", []).map_err(|_| DOWN)?;
                }
            }
            Self::prior(&tx, &writer, &msg[..32])?;
            tx.execute("INSERT OR REPLACE INTO records VALUES(?1,?2)", params![writer.as_slice(), record])
                .map_err(|_| DOWN)?;
            if tx.query_row("SELECT count(*) FROM records", [], |r| r.get::<_, i64>(0)).map_err(|_| DOWN)? > 5 {
                return Err(BAD);
            }
            tx.commit().map_err(|_| DOWN)?;
        }
        send(ws, Sha256::digest(record).to_vec())
    }
    fn prior(db: &Connection, writer: &Key, digest: &[u8]) -> Result<()> {
        use rusqlite::OptionalExtension;
        let old: Option<Vec<u8>> = db
            .query_row("SELECT body FROM records WHERE writer=?1", [writer.as_slice()], |r| r.get(0))
            .optional()
            .map_err(|_| DOWN)?;
        match old {
            Some(b) if Sha256::digest(&b).as_slice() == digest => Ok(()),
            None if digest == [0; 32] => Ok(()),
            _ => Err(DOWN),
        }
    }
    fn live(&self, ws: &mut Socket) -> Result<()> {
        let room: Key = read(ws)?.try_into().map_err(|_| BAD)?;
        let (tx, rx) = mpsc::sync_channel(8);
        let (offer, answer) = mpsc::sync_channel(1);
        let other = {
            let mut rooms = self.waiting.lock().map_err(|_| DOWN)?;
            let peer = rooms.remove(&room);
            if peer.is_none() {
                rooms.insert(room, (tx.clone(), offer));
            }
            peer
        };
        let target = if let Some((target, peer)) = other {
            peer.send(tx.clone()).map_err(|_| DOWN)?;
            target
        } else {
            match answer.recv_timeout(Duration::from_secs(90)) {
                Ok(p) => p,
                Err(_) => {
                    self.waiting.lock().map_err(|_| DOWN)?.remove(&room);
                    return Err(DOWN);
                }
            }
        };
        drop(tx);
        ws.get_mut().set_read_timeout(Some(Duration::from_millis(25))).map_err(|_| DOWN)?;
        let mut rate = Rate::new();
        loop {
            loop {
                match rx.try_recv() {
                    Ok(b) => send(ws, b)?,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(_) => return Ok(()),
                }
            }
            match ws.read() {
                Ok(Message::Binary(b)) if (16..=65535).contains(&b.len()) => {
                    rate.take(64)?;
                    target.try_send(b.to_vec()).map_err(|_| DOWN)?
                }
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
                {
                    ()
                }
                _ => return Err(DOWN),
            }
        }
    }
}
pub fn serve(listener: TcpListener, path: &Path, access: Key) -> Result<()> {
    if !listener.local_addr().map_err(|_| DOWN)?.ip().is_loopback() {
        return Err(DOWN);
    }
    let relay = Arc::new(Relay::new(Connection::open(path).map_err(|_| DOWN)?, access)?);
    let mut rate = Rate::new();
    for stream in listener.incoming().flatten() {
        if Arc::strong_count(&relay) > 16 || rate.take(12).is_err() {
            continue;
        }
        let relay = relay.clone();
        std::thread::Builder::new()
            .spawn(move || {
                let _ = relay.handle(stream);
            })
            .map_err(|_| DOWN)?;
    }
    Err(DOWN)
}

pub struct Channel {
    ws: Socket,
    state: snow::TransportState,
    pub peer: Member,
}
impl Channel {
    pub(crate) fn send_snapshot(&mut self, r: &Replica) -> Result<()> {
        let data = r.snapshot()?;
        self.send(&(data.len() as u32).to_be_bytes())?;
        for piece in data.chunks(60000) {
            self.send(piece)?
        }
        if self.receive()? != b"received" {
            return Err(BAD);
        }
        Ok(())
    }
    pub(crate) fn receive_snapshot(&mut self, r: &mut Replica) -> Result<()> {
        let n = u32::from_be_bytes(self.receive()?.try_into().map_err(|_| BAD)?) as usize;
        if n > LIMIT {
            return Err(BAD);
        }
        let mut data = Vec::with_capacity(n);
        while data.len() < n {
            let piece = self.receive()?;
            if piece.len() != (n - data.len()).min(60000) {
                return Err(BAD);
            }
            data.extend(piece);
        }
        r.apply(&data)?;
        self.send(b"received")
    }
    pub fn send(&mut self, bytes: &[u8]) -> Result<()> {
        if bytes.len() > 65519 {
            return Err(BAD);
        }
        let mut buf = vec![0; bytes.len() + 16];
        self.state.write_message(bytes, &mut buf).map_err(|_| BAD)?;
        send(&mut self.ws, buf)
    }
    pub fn receive(&mut self) -> Result<Vec<u8>> {
        let msg = read(&mut self.ws)?;
        if msg.len() > 65535 {
            return Err(BAD);
        }
        let mut buf = vec![0; msg.len()];
        let n = self.state.read_message(&msg, &mut buf).map_err(|_| BAD)?;
        buf.truncate(n);
        Ok(buf)
    }
}
pub fn room() -> Result<Key> {
    random()
}
pub fn qr(room: &Key) -> Result<String> {
    Ok(qrcode::QrCode::new(hex(room)).map_err(|_| BAD)?.render::<qrcode::render::unicode::Dense1x2>().build())
}
impl Endpoint {
    // New peers compare the transcript on both screens. Returning peers must
    // match the whole pinned identity before any application bytes are sent.
    pub fn channel(
        &self,
        me: &Identity,
        room: Key,
        initiator: bool,
        pin: Option<&Member>,
        confirm: impl FnOnce(&Member, &str) -> bool,
    ) -> Result<Channel> {
        let mut ws = self.connect(2)?;
        ws.get_mut().set_read_timeout(Some(Duration::from_secs(90))).map_err(|_| DOWN)?;
        send(&mut ws, room.to_vec())?;
        let builder = noise()?.local_private_key(&me.private).map_err(|_| BAD)?;
        let mut hs = if initiator { builder.build_initiator() } else { builder.build_responder() }.map_err(|_| BAD)?;
        let mut buf = [0; 2048];
        let mut remote = vec![];
        let local = serde_json::to_vec(&me.member).map_err(|_| BAD)?;
        for i in 0..3 {
            if (i % 2 == 0) == initiator {
                let n = hs.write_message(if i == 0 { &[] } else { &local }, &mut buf).map_err(|_| BAD)?;
                send(&mut ws, buf[..n].to_vec())?;
            } else {
                let msg = read(&mut ws)?;
                if msg.len() > buf.len() {
                    return Err(BAD);
                }
                let n = hs.read_message(&msg, &mut buf).map_err(|_| BAD)?;
                remote = buf[..n].to_vec();
            }
        }
        let peer: Member = serde_json::from_slice(&remote).map_err(|_| BAD)?;
        if hs.get_remote_static() != Some(peer.transport.as_slice())
            || peer.name.len() > 64
            || peer.name.chars().any(char::is_control)
        {
            return Err(BAD);
        }
        match pin {
            Some(expected) if expected != &peer => return Err(BAD),
            None if !confirm(&peer, &hex(&hs.get_handshake_hash()[..5])) => return Err(BAD),
            _ => (),
        }
        let mut ch = Channel { ws, state: hs.into_transport_mode().map_err(|_| BAD)?, peer };
        ch.send(b"confirmed")?;
        if ch.receive()? != b"confirmed" {
            return Err(BAD);
        }
        Ok(ch)
    }
}

#[cfg(test)]
pub(crate) fn test_server(n: usize) -> (Endpoint, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ep = Endpoint { address: listener.local_addr().unwrap(), access: random().unwrap() };
    let access = ep.access;
    (
        ep,
        std::thread::spawn(move || {
            let server = Arc::new(Relay::new(Connection::open_in_memory().unwrap(), access).unwrap());
            let jobs: Vec<_> = listener
                .incoming()
                .take(n)
                .map(|s| {
                    let srv = server.clone();
                    std::thread::spawn(move || {
                        let _ = srv.handle(s.unwrap());
                    })
                })
                .collect();
            for j in jobs {
                j.join().unwrap()
            }
        }),
    )
}
