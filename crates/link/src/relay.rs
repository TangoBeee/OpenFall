//! Opaque relay storage and authenticated links.
use super::*;
mod discovery;
use rusqlite::{params, Connection};
use std::{
    collections::HashMap,
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    path::Path,
    sync::{
        mpsc::{self, SyncSender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tungstenite::{client::IntoClientRequest, protocol::WebSocketConfig, stream::MaybeTlsStream, Message, WebSocket};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;
const DOWN: &str = "Linked memory is unavailable.";
const ROSTER_LIMIT: usize = 32 * 1024;
const TIME: Duration = Duration::from_secs(3);
fn config() -> WebSocketConfig {
    WebSocketConfig::default().max_message_size(Some(LIMIT + ROSTER_LIMIT + 36)).max_frame_size(Some(LIMIT + ROSTER_LIMIT + 36))
}
fn socket(s: TcpStream) -> Result<TcpStream> {
    s.set_read_timeout(Some(TIME)).map_err(|_| DOWN)?;
    s.set_write_timeout(Some(TIME)).map_err(|_| DOWN)?;
    s.set_nodelay(true).map_err(|_| DOWN)?;
    Ok(s)
}
fn tcp_mut(ws: &mut Socket) -> &mut TcpStream {
    match ws.get_mut() {
        MaybeTlsStream::Plain(tcp) => tcp,
        MaybeTlsStream::Rustls(tls) => &mut tls.sock,
        _ => unreachable!(),
    }
}
fn client_tls() -> Result<Arc<rustls::ClientConfig>> {
    use std::sync::OnceLock;
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if let Some(config) = CONFIG.get() { return Ok(config.clone()); }
    let mut roots = rustls::RootCertStore::empty();
    #[cfg(not(target_os = "android"))]
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    #[cfg(target_os = "android")]
    {
        use rustls::pki_types::{pem::PemObject, CertificateDer};
        let apex = Path::new("/apex/com.android.conscrypt/cacerts");
        let system = if apex.is_dir() { apex } else { Path::new("/system/etc/security/cacerts") };
        for entry in std::fs::read_dir(system).map_err(|_| DOWN)?.flatten() {
            if let Ok(certs) = CertificateDer::pem_file_iter(entry.path()) {
                roots.add_parsable_certificates(certs.flatten());
            }
        }
    }
    if roots.is_empty() { return Err("No system certificates are available for the relay."); }
    #[allow(deprecated)] // ring is the TLS provider already used by the engine.
    let cfg = Arc::new(rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions().map_err(|_| DOWN)?
        .with_root_certificates(roots).with_no_client_auth());
    Ok(CONFIG.get_or_init(|| cfg).clone())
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub direct: bool,
}
/// Only while developing: a relay on this computer, without TLS.
fn trial(url: &str) -> bool { cfg!(debug_assertions) && url.starts_with("ws://127.0.0.1:") }
impl Endpoint {
    pub fn relay(url: &str, access: Key) -> Result<Self> {
        let req = url.into_client_request().map_err(|_| DOWN)?;
        if req.uri().scheme_str() != Some("wss") && !trial(url) || req.uri().host().is_none()
            || url.len() > 1024 || req.uri().authority().is_some_and(|a| a.as_str().contains('@'))
        {
            return Err("Enter a wss:// relay address.");
        }
        Ok(Self { address: ([127, 0, 0, 1], 0).into(), access, url: Some(url.into()), direct: false })
    }
    pub fn direct(address: SocketAddr) -> Result<Self> {
        let lan = match address.ip() {
            std::net::IpAddr::V4(ip) => ip.is_private() || ip.is_link_local() || ip.is_loopback(),
            std::net::IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local() || ip.is_loopback(),
        };
        if address.port() == 0 || !lan {
            return Err("Enter the computer’s local network address and port.");
        }
        Ok(Self { address, access: [0; 32], url: None, direct: true })
    }
    fn websocket(&self) -> Result<Socket> { self.open_socket("") }
    fn open_socket(&self, route: &str) -> Result<Socket> {
        if let Some(url) = &self.url {
            let req = url.as_str().into_client_request().map_err(|_| DOWN)?;
            if trial(url) {
                let at = req.uri().authority().and_then(|a| a.as_str().parse::<SocketAddr>().ok()).ok_or(DOWN)?;
                let tcp = socket(TcpStream::connect_timeout(&at, TIME).map_err(|_| DOWN)?)?;
                return tungstenite::client::client_with_config(req, MaybeTlsStream::Plain(tcp), Some(config())).map(|(ws, _)| ws).map_err(|_| DOWN);
            }
            if req.uri().scheme_str() != Some("wss") { return Err(DOWN); }
            let host = req.uri().host().ok_or(DOWN)?.trim_matches(['[', ']']);
            let addresses = (host, req.uri().port_u16().unwrap_or(443)).to_socket_addrs().map_err(|_| DOWN)?;
            let tcp = addresses.take(4).find_map(|a| TcpStream::connect_timeout(&a, TIME).ok()).ok_or(DOWN)?;
            let tls = tungstenite::Connector::Rustls(client_tls()?);
            return tungstenite::client_tls_with_config(req, socket(tcp)?, Some(config()), Some(tls))
                .map(|(ws, _)| ws).map_err(|_| DOWN);
        }
        if !self.direct && !self.address.ip().is_loopback() { return Err(DOWN); }
        let tcp = socket(TcpStream::connect_timeout(&self.address, TIME).map_err(|_| DOWN)?)?;
        tungstenite::client::client_with_config(
            format!("ws://{}/{route}", self.address), MaybeTlsStream::Plain(tcp), Some(config()),
        ).map(|(ws, _)| ws).map_err(|_| DOWN)
    }
    fn connect(&self, kind: u8) -> Result<Socket> {
        let mut ws = self.websocket()?;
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
        if self.direct { return sync_home(self, r).map(|_| ()); }
        let mut ws = self.connect(1)?;
        let roster = read(&mut ws)?;
        let mut records = Vec::new();
        loop {
            let data = read(&mut ws)?;
            if data.is_empty() { break; }
            let writer = check(&data)?;
            if records.len() >= 5 || data[4..36] != r.vault.id
                || records.iter().any(|(id, _)| id == &writer)
            {
                return Err(BAD);
            }
            records.push((writer, data));
        }
        let generation = r.vault.generation.to_be_bytes();
        let new = records.iter().find(|(_, data)| data[36..44] > generation[..]);
        let vault = if let Some((_, data)) = new {
            let v = unpack_roster(r, &roster)?;
            if data[36..44] != v.generation.to_be_bytes() { return Err(BAD); }
            v
        } else { r.vault.clone() };
        let mut copy = Replica::new(r.me.clone(), vault)?;
        let mut previous = [0; 32];
        let mut stale = false;
        for (writer, data) in records {
            if data[36..44] < generation[..] && r.me.member.sign == r.vault.admin && (publish || repair) {
                stale = true;
                continue;
            }
            copy.apply(&data)?;
            if writer == r.me.member.sign { previous = Sha256::digest(&data).into(); }
        }
        let remote = copy.doc.transact().snapshot();
        carry(&mut copy, r)?;
        if publish || repair && (stale || remote != copy.doc.transact().snapshot()) {
            let record = copy.snapshot()?;
            let roster = if copy.me.member.sign == copy.vault.admin { pack_roster(&copy)? } else { vec![] };
            send(&mut ws, [previous.as_slice(), &(roster.len() as u32).to_be_bytes(), &roster, &record].concat())?;
            if read(&mut ws)? != Sha256::digest(&record).as_slice() { return Err(DOWN); }
        } else {
            send(&mut ws, vec![])?;
        }
        *r = copy;
        Ok(())
    }
}

pub(crate) fn carry(to: &mut Replica, from: &Replica) -> Result<()> {
    let data = from.doc.transact().encode_state_as_update_v1(&StateVector::default());
    to.doc.transact_mut().apply_update(Update::decode_v1(&data).map_err(|_| BAD)?).map_err(|_| BAD)
}

fn roster_noise() -> Result<snow::Builder<'static>> {
    Ok(snow::Builder::new("Noise_X_25519_ChaChaPoly_SHA256".parse().map_err(|_| BAD)?))
}

fn pack_roster(r: &Replica) -> Result<Vec<u8>> {
    let data = serde_json::to_vec(&r.vault).map_err(|_| BAD)?;
    let mut packets = Vec::new();
    let mut out = vec![0; data.len() + 128];
    for member in &r.vault.members {
        let mut hs = roster_noise()?.local_private_key(&r.me.private).map_err(|_| BAD)?
            .remote_public_key(&member.transport).map_err(|_| BAD)?.build_initiator().map_err(|_| BAD)?;
        let len = hs.write_message(&data, &mut out).map_err(|_| BAD)?;
        packets.extend_from_slice(&(len as u16).to_be_bytes());
        packets.extend_from_slice(&out[..len]);
    }
    if packets.len() > ROSTER_LIMIT { return Err(BAD); }
    Ok(packets)
}

fn unpack_roster(r: &Replica, mut packets: &[u8]) -> Result<Vault> {
    if packets.len() > ROSTER_LIMIT { return Err(BAD); }
    let admin = r.vault.members.iter().find(|m| m.sign == r.vault.admin).ok_or(BAD)?;
    for _ in 0..5 {
        let n = u16::from_be_bytes(packets.get(..2).ok_or(BAD)?.try_into().map_err(|_| BAD)?) as usize;
        let packet = packets.get(2..2 + n).ok_or(BAD)?;
        packets = &packets[2 + n..];
        let mut hs = roster_noise()?.local_private_key(&r.me.private).map_err(|_| BAD)?.build_responder().map_err(|_| BAD)?;
        let mut plain = vec![0; n];
        if let Ok(size) = hs.read_message(packet, &mut plain) {
            if hs.get_remote_static() != Some(admin.transport.as_slice()) { return Err(BAD); }
            let v: Vault = serde_json::from_slice(&plain[..size]).map_err(|_| BAD)?;
            if v.admin != r.vault.admin || v.id != r.vault.id || v.generation <= r.vault.generation { return Err(BAD); }
            return Ok(v);
        }
    }
    Err(BAD)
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
type Rooms = HashMap<(Key, Key), (Pipe, SyncSender<Pipe>)>;
struct Relay {
    db: Mutex<Connection>,
    waiting: Mutex<Rooms>,
    active: Mutex<HashMap<Key, usize>>,
}
fn schema(db: &Connection) -> Result<()> {
    db.busy_timeout(TIME).map_err(|_| DOWN)?;
    db.execute_batch("PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS vaults (id BLOB PRIMARY KEY, roster BLOB NOT NULL DEFAULT x'');
        CREATE TABLE IF NOT EXISTS snapshots (vault BLOB REFERENCES vaults(id) ON DELETE CASCADE,
            writer BLOB, body BLOB NOT NULL, PRIMARY KEY(vault,writer));").map_err(|_| DOWN)
}
/// What a relay may know of the secret: enough to recognise it, not to use it.
pub fn access_id(access: &Key) -> Key {
    Sha256::digest(access).into()
}
pub fn provision(path: &Path, access: Key, enabled: bool) -> Result<()> {
    let db = Connection::open(path).map_err(|_| DOWN)?;
    schema(&db)?;
    if enabled {
        db.execute("INSERT OR IGNORE INTO vaults(id) VALUES(?1)", [access_id(&access).as_slice()])
    } else {
        db.execute_batch("PRAGMA secure_delete=ON").map_err(|_| DOWN)?;
        db.execute("DELETE FROM vaults WHERE id=?1", [access_id(&access).as_slice()])
    }.map_err(|_| DOWN)?;
    Ok(())
}
impl Relay {
    fn new(mut db: Connection, legacy: Option<Key>) -> Result<Self> {
        schema(&db)?;
        if let Some(access) = legacy {
            let tx = db.transaction().map_err(|_| DOWN)?;
            let id = access_id(&access);
            tx.execute("INSERT OR IGNORE INTO vaults(id) VALUES(?1)", [id.as_slice()]).map_err(|_| DOWN)?;
            if tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='records')", [], |r| r.get(0)).map_err(|_| DOWN)? {
                tx.execute("INSERT OR IGNORE INTO snapshots SELECT ?1,writer,body FROM records", [id.as_slice()]).map_err(|_| DOWN)?;
                tx.execute("DROP TABLE records", []).map_err(|_| DOWN)?;
            }
            tx.commit().map_err(|_| DOWN)?;
        }
        Ok(Self { db: Mutex::new(db), waiting: Mutex::new(HashMap::new()), active: Mutex::new(HashMap::new()) })
    }
    fn roster(db: &Connection, vault: &Key) -> Result<Vec<u8>> {
        db.query_row("SELECT roster FROM vaults WHERE id=?1", [vault.as_slice()], |r| r.get(0)).map_err(|_| DOWN)
    }
    fn handle(&self, s: TcpStream) -> Result<()> {
        let mut ws = tungstenite::accept_with_config(MaybeTlsStream::Plain(socket(s)?), Some(config())).map_err(|_| DOWN)?;
        let hello = read(&mut ws)?;
        let access: Key = hello.get(1..).ok_or(DOWN)?.try_into().map_err(|_| DOWN)?;
        let vault = access_id(&access);
        {
            let db = self.db.lock().map_err(|_| DOWN)?;
            Self::roster(&db, &vault)?;
        }
        {
            let mut active = self.active.lock().map_err(|_| DOWN)?;
            let count = active.entry(vault).or_default();
            if *count >= 8 { return Err(DOWN); }
            *count += 1;
        }
        let result = match hello[0] {
            1 => self.records(&mut ws, &vault),
            2..=4 => self.live(&mut ws, &vault, hello[0]),
            _ => Err(BAD),
        };
        let mut active = self.active.lock().map_err(|_| DOWN)?;
        if let Some(count) = active.get_mut(&vault) {
            *count -= 1;
            if *count == 0 { active.remove(&vault); }
        }
        result
    }
    // One complete Yrs update per writer. Compare and swap protects a restored or
    // racing writer from overwriting a snapshot it hasn't merged.
    fn records(&self, ws: &mut Socket, vault: &Key) -> Result<()> {
        let (roster, rows) = {
            let db = self.db.lock().map_err(|_| DOWN)?;
            let mut q = db.prepare("SELECT body FROM snapshots WHERE vault=?1 LIMIT 6").map_err(|_| DOWN)?;
            let rows = q
                .query_map([vault.as_slice()], |r| r.get::<_, Vec<u8>>(0))
                .map_err(|_| DOWN)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| DOWN)?;
            (Self::roster(&db, vault)?, rows)
        };
        send(ws, roster)?;
        for row in rows {
            send(ws, row)?
        }
        send(ws, vec![])?;
        let msg = read(ws)?;
        if msg.is_empty() {
            return Ok(());
        }
        let n = u32::from_be_bytes(msg.get(32..36).ok_or(BAD)?.try_into().map_err(|_| BAD)?) as usize;
        if n > ROSTER_LIMIT { return Err(BAD); }
        let roster = msg.get(36..36 + n).ok_or(BAD)?;
        let record = msg.get(36 + n..).ok_or(BAD)?;
        let writer = check(record)?;
        {
            use rusqlite::OptionalExtension;
            let mut db = self.db.lock().map_err(|_| DOWN)?;
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|_| DOWN)?;
            let first: Option<Vec<u8>> =
                tx.query_row("SELECT body FROM snapshots WHERE vault=?1 LIMIT 1", [vault.as_slice()], |r| r.get(0)).optional().map_err(|_| DOWN)?;
            if let Some(old) = first {
                if old.len() < 244 || old[4..36] != record[4..36] || old[36..44] > record[36..44] {
                    return Err(BAD);
                }
                // Each writer carries the admin's signed grant for this generation.
                if old[36..44] < record[36..44] {
                    if n == 0 { return Err(BAD); }
                    tx.execute("DELETE FROM snapshots WHERE vault=?1", [vault.as_slice()]).map_err(|_| DOWN)?;
                }
            }
            Self::prior(&tx, vault, &writer, &msg[..32])?;
            if n != 0 {
                if writer.as_slice() != &record[4..36] { return Err(BAD); }
                if tx.execute("UPDATE vaults SET roster=?1 WHERE id=?2", params![roster, vault.as_slice()]).map_err(|_| DOWN)? != 1 {
                    return Err(DOWN);
                }
            }
            tx.execute("INSERT OR REPLACE INTO snapshots VALUES(?1,?2,?3)", params![vault.as_slice(), writer.as_slice(), record])
                .map_err(|_| DOWN)?;
            if tx.query_row("SELECT count(*) FROM snapshots WHERE vault=?1", [vault.as_slice()], |r| r.get::<_, i64>(0)).map_err(|_| DOWN)? > 5 {
                return Err(BAD);
            }
            tx.commit().map_err(|_| DOWN)?;
        }
        send(ws, Sha256::digest(record).to_vec())
    }
    fn prior(db: &Connection, vault: &Key, writer: &Key, digest: &[u8]) -> Result<()> {
        use rusqlite::OptionalExtension;
        let old: Option<Vec<u8>> = db
            .query_row("SELECT body FROM snapshots WHERE vault=?1 AND writer=?2", params![vault.as_slice(),writer.as_slice()], |r| r.get(0))
            .optional()
            .map_err(|_| DOWN)?;
        match old {
            Some(b) if Sha256::digest(&b).as_slice() == digest => Ok(()),
            None if digest == [0; 32] => Ok(()),
            _ => Err(DOWN),
        }
    }
    // Kind 2: the first of two waits 90 seconds for the other. Kind 3: a computer that waits
    // for calls without end; a newer one takes its place. Kind 4: calls it, and waits for nobody.
    fn live(&self, ws: &mut Socket, vault: &Key, kind: u8) -> Result<()> {
        let room: Key = read(ws)?.try_into().map_err(|_| BAD)?;
        let room = (*vault, room);
        let (tx, rx) = mpsc::sync_channel(8);
        let (offer, answer) = mpsc::sync_channel(1);
        let other = {
            let mut rooms = self.waiting.lock().map_err(|_| DOWN)?;
            let peer = rooms.remove(&room).filter(|_| kind != 3);
            if peer.is_none() {
                if kind == 4 { return Err(DOWN); }
                rooms.insert(room, (tx.clone(), offer));
            }
            peer
        };
        let target = if let Some((target, peer)) = other {
            peer.send(tx.clone()).map_err(|_| DOWN)?;
            target
        } else if kind == 3 {
            match self.wait(ws, vault, &answer) {
                Ok(p) => p,
                Err(e) => {
                    let mut rooms = self.waiting.lock().map_err(|_| DOWN)?;
                    // Not when a newer one has taken the place.
                    if matches!(answer.try_recv(), Err(mpsc::TryRecvError::Empty)) { rooms.remove(&room); }
                    return Err(e);
                }
            }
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
        tcp_mut(ws).set_read_timeout(Some(Duration::from_millis(25))).map_err(|_| DOWN)?;
        let mut rate = Rate::new();
        let mut checked = Instant::now();
        loop {
            if checked.elapsed() >= Duration::from_secs(1) {
                let db = self.db.lock().map_err(|_| DOWN)?;
                Self::roster(&db, vault)?;
                checked = Instant::now();
            }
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
                Err(e) if quiet(&e) => {}
                _ => return Err(DOWN),
            }
        }
    }
}
impl Relay {
    fn wait(&self, ws: &mut Socket, vault: &Key, answer: &mpsc::Receiver<Pipe>) -> Result<Pipe> {
        tcp_mut(ws).set_read_timeout(Some(Duration::from_millis(100))).map_err(|_| DOWN)?;
        let (mut heard, mut checked) = (Instant::now(), Instant::now());
        loop {
            match answer.try_recv() {
                Ok(p) => return Ok(p),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(_) => return Err(DOWN),
            }
            match ws.read() {
                Ok(Message::Ping(_)) => heard = Instant::now(),
                Err(e) if quiet(&e) => {}
                _ => return Err(DOWN),
            }
            if heard.elapsed() > PING * 3 { return Err(DOWN); }
            if checked.elapsed() >= Duration::from_secs(1) {
                Self::roster(&*self.db.lock().map_err(|_| DOWN)?, vault)?;
                checked = Instant::now();
            }
        }
    }
}
fn quiet(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut))
}
pub fn serve(listener: TcpListener, path: &Path, access: Option<Key>) -> Result<()> {
    if !listener.local_addr().map_err(|_| DOWN)?.ip().is_loopback() {
        return Err(DOWN);
    }
    let relay = Arc::new(Relay::new(Connection::open(path).map_err(|_| DOWN)?, access)?);
    let mut rate = Rate::new();
    for stream in listener.incoming().flatten() {
        if Arc::strong_count(&relay) > 128 || rate.take(120).is_err() {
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
        self.read_snapshot(r)?;
        self.send(b"received")
    }
    pub(crate) fn read_snapshot(&mut self, r: &mut Replica) -> Result<()> {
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
        r.apply(&data)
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
        if self.direct {
            if initiator { return Err("Start the invitation on the listening computer."); }
            let mut ws = self.websocket()?;
            tcp_mut(&mut ws).set_read_timeout(Some(Duration::from_secs(90))).map_err(|_| DOWN)?;
            return handshake(ws, me, false, &room, |peer, code| pin.map_or_else(|| confirm(peer, code), |m| m == peer));
        }
        let mut ws = self.connect(2)?;
        tcp_mut(&mut ws).set_read_timeout(Some(Duration::from_secs(90))).map_err(|_| DOWN)?;
        send(&mut ws, room.to_vec())?;
        handshake(ws, me, initiator, &[], |peer, code| pin.map_or_else(|| confirm(peer, code), |m| m == peer))
    }

    pub fn accept_invite(
        &self, listener: &TcpListener, me: &Identity, room: Key,
        mut confirm: impl FnMut(&Member, &str) -> bool,
    ) -> Result<Channel> {
        if !self.direct { return Err(BAD); }
        let until = Instant::now() + Duration::from_secs(90);
        listener.set_nonblocking(true).map_err(|_| DOWN)?;
        let result = (|| {
            loop {
                let stream = match listener.accept() {
                    Ok((s, _)) => s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < until => {
                        std::thread::sleep(Duration::from_millis(40));
                        continue;
                    }
                    Err(_) => return Err(DOWN),
                };
                let Ok(ws) = accept_direct(stream) else { continue };
                let mut asked = false;
                let result = handshake(ws, me, true, &room, |peer, code| {
                    asked = true;
                    confirm(peer, code)
                });
                if asked || Instant::now() >= until { return result; }
            }
        })();
        listener.set_nonblocking(false).map_err(|_| DOWN)?;
        result
    }
}

fn accept_direct(s: TcpStream) -> Result<Socket> {
    s.set_nonblocking(false).map_err(|_| DOWN)?;
    tungstenite::accept_with_config(MaybeTlsStream::Plain(socket(s)?), Some(config())).map_err(|_| DOWN)
}

fn handshake(mut ws: Socket, me: &Identity, initiator: bool, prologue: &[u8], confirm: impl FnOnce(&Member, &str) -> bool) -> Result<Channel> {
        let builder = noise()?.prologue(prologue).map_err(|_| BAD)?.local_private_key(&me.private).map_err(|_| BAD)?;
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
        if !prologue.is_empty() && prologue != TASK {
            tcp_mut(&mut ws).set_read_timeout(Some(Duration::from_secs(90))).map_err(|_| DOWN)?;
        }
        if !confirm(&peer, &hex(&hs.get_handshake_hash()[..5])) { return Err(BAD); }
        let mut ch = Channel { ws, state: hs.into_transport_mode().map_err(|_| BAD)?, peer };
        ch.send(b"confirmed")?;
        if ch.receive()? != b"confirmed" {
            return Err(BAD);
        }
        Ok(ch)
}

pub(crate) fn sync_home(ep: &Endpoint, r: &mut Replica) -> Result<SocketAddr> {
    match direct_sync(ep, r) {
        Ok(()) => Ok(ep.address),
        Err(e) if ep.address.is_ipv4() => {
            let found = discovery::find(r).map_err(|_| e)?;
            direct_sync(&found, r)?;
            Ok(found.address)
        }
        Err(e) => Err(e),
    }
}

fn direct_sync(ep: &Endpoint, r: &mut Replica) -> Result<()> {
    if r.me.member.sign == r.vault.admin { return Ok(()); }
    let admin = r.vault.members.iter().find(|m| m.sign == r.vault.admin).ok_or(BAD)?;
    let ws = ep.websocket()?;
    let mut ch = handshake(ws, &r.me, false, &[], |m, _| m == admin)?;
    let vault: Vault = serde_json::from_slice(&ch.receive()?).map_err(|_| BAD)?;
    if vault.id != r.vault.id || vault.admin != r.vault.admin || vault.generation < r.vault.generation {
        return Err(BAD);
    }
    let mut copy = Replica::new(r.me.clone(), vault)?;
    ch.receive_snapshot(&mut copy)?;
    carry(&mut copy, r)?;
    ch.send_snapshot(&copy)?;
    *r = copy;
    Ok(())
}

const TASK: &[u8] = b"openfall-task-1";
pub type Handler = Arc<dyn Fn(Channel) -> Result<()> + Send + Sync>;

const KNOCK: &[u8] = b"openfall-knock-1";
const PING: Duration = Duration::from_secs(30);
// Through a relay a reply can take longer than in the same house.
const FAR: Duration = Duration::from_secs(10);

// Where the computer waits. A removed device does not know the new key, so it cannot find or take the place.
fn task_room(ep: &Endpoint, vault: &Vault) -> Key {
    Sha256::digest([TASK, &ep.access, &vault.key].concat()).into()
}

fn call(ep: &Endpoint, r: &Replica) -> Result<Channel> {
    let mut ws = ep.connect(4)?;
    tcp_mut(&mut ws).set_read_timeout(Some(FAR)).map_err(|_| DOWN)?;
    send(&mut ws, task_room(ep, &r.vault).to_vec())?;
    send(&mut ws, KNOCK.to_vec())?;
    handshake(ws, &r.me, false, TASK, |peer, _| peer.sign == r.vault.admin && r.vault.members.contains(peer))
}

pub fn task_channel(path: &Path) -> Result<Channel> {
    let (ep, r) = {
        let local = local::Local::load(path)?;
        if local.is_admin() { return Err("Choose a linked home computer."); }
        (local.endpoint,local.replica)
    };
    if !ep.direct {
        if let Ok(ch) = call(&ep, &r) { return Ok(ch); }
        // The computer may be answering another device just now, or the devices changed meanwhile.
        std::thread::sleep(Duration::from_millis(400));
        let mut local = local::Local::load(path)?;
        let _ = local.sync();
        let (ep, r) = (local.endpoint, local.replica);
        return call(&ep, &r);
    }
    let admin = r.vault.members.iter().find(|m| m.sign == r.vault.admin).ok_or(BAD)?;
    let connect = |addr: &Endpoint| handshake(addr.open_socket("task")?, &r.me, false, TASK, |peer, _| peer == admin);
    let mut ch = match connect(&ep) {
        Ok(ch) => ch,
        Err(_) => {
            let found = discovery::find(&r)?;
            let ch = connect(&found)?;
            let mut current = local::Local::load(path)?;
            if current.identity().member != r.me.member || current.computer() != Some(admin) { return Err(BAD); }
            if current.endpoint.address == ep.address { current.remember_home(found.address)?; }
            ch
        }
    };
    tcp_mut(&mut ch.ws).set_read_timeout(Some(TIME)).map_err(|_| DOWN)?;
    Ok(ch)
}

#[cfg(test)]
fn direct_client(stream: TcpStream, path: &Path) -> Result<()> {
    home_client(stream, path, None)
}

fn home_client(stream: TcpStream, path: &Path, handler: Option<Handler>) -> Result<()> {
    let here = Endpoint::direct(stream.local_addr().map_err(|_| DOWN)?)?;
    Endpoint::direct(stream.peer_addr().map_err(|_| DOWN)?)?;
    let mut task = false;
    let ws = tungstenite::accept_hdr_with_config(MaybeTlsStream::Plain(socket(stream)?),
        |request: &tungstenite::handshake::server::Request, response| {
            task = request.uri().path() == "/task";
            Ok(response)
        }, Some(config())).map_err(|_| DOWN)?;
    let (me, vault) = {
        let local = local::Local::load(path)?;
        (local.replica.me.clone(), local.replica.vault.clone())
    };
    if me.member.sign != vault.admin { return Err(BAD); }
    if task {
        return run_tasks(ws, path, &me, handler, Some(here.address));
    }
    let mut ch = handshake(ws, &me, true, &[], |m, _| m.sign != vault.admin && vault.members.contains(m))?;
    let mut copy = {
        let mut local = local::Local::load(path)?;
        if !local.replica.vault.members.contains(&ch.peer) || local.replica.me.member != me.member { return Err(BAD); }
        local.move_host(here.address)?;
        local.replica
    };
    ch.send(&serde_json::to_vec(&copy.vault).map_err(|_| BAD)?)?;
    ch.send_snapshot(&copy)?;
    ch.read_snapshot(&mut copy)?;
    let mut local = local::Local::load(path)?;
    if local.replica.vault.generation != copy.vault.generation { return Err(BAD); }
    local.merge(&copy)?;
    ch.send(b"received")
}

fn run_tasks(ws: Socket, path: &Path, me: &Identity, handler: Option<Handler>, home: Option<SocketAddr>) -> Result<()> {
    let (now_me, vault, _) = local::Local::home(path).ok_or(BAD)?;
    if now_me.member != me.member { return Err(BAD); }
    let mut ch = handshake(ws, me, true, TASK, |m, _| m.sign != vault.admin && vault.members.contains(m))?;
    tcp_mut(&mut ch.ws).set_read_timeout(Some(if home.is_some() { TIME } else { FAR })).map_err(|_| DOWN)?;
    let Some(handle) = handler else {
        return ch.send(br#"{"done":"This device cannot run phone tasks."}"#);
    };
    if !local::Local::load(path)?.permits(&ch.peer) {
        return ch.send(br#"{"done":"Turn on tasks for this device on the computer."}"#);
    }
    {
        let mut local = local::Local::load(path)?;
        if local.identity().member != me.member || !local.permits(&ch.peer) { return Err(BAD); }
        if let Some(address) = home { local.move_host(address)?; }
    }
    handle(ch)
}

/// Waits at the relay for a linked device to call, wherever that is. Nothing here can be reached
/// from outside: the computer itself holds the connection. None: the devices changed.
fn next_call(path: &Path) -> Result<Option<(Socket, Identity, Vault)>> {
    use std::time::SystemTime;
    let (me, vault, ep) = local::Local::home(path).ok_or(BAD)?;
    let room = task_room(&ep, &vault);
    let mut ws = ep.connect(3)?;
    send(&mut ws, room.to_vec())?;
    tcp_mut(&mut ws).set_read_timeout(Some(Duration::from_secs(5))).map_err(|_| DOWN)?;
    // The wall clock goes on while the computer sleeps, so a dead connection is noticed on waking.
    let (mut heard, mut asked) = (SystemTime::now(), false);
    loop {
        match ws.read() {
            Ok(Message::Binary(b)) if b.as_ref() == KNOCK => return Ok(Some((ws, me, vault))),
            Ok(Message::Pong(_)) => (heard, asked) = (SystemTime::now(), false),
            Ok(Message::Ping(_)) => {}
            Err(e) if quiet(&e) => {}
            _ => return Err(DOWN),
        }
        let silent = heard.elapsed().unwrap_or(PING * 2);
        if silent > PING + FAR { return Err(DOWN); }
        if silent > PING && !asked {
            ws.send(Message::Ping(Vec::new().into())).map_err(|_| DOWN)?;
            asked = true;
        }
        if local::Local::home(path).is_none_or(|(_, v, e)| v.generation != vault.generation || task_room(&e, &v) != room) { return Ok(None); }
    }
}

pub fn serve_relay(path: &Path, handler: Handler) -> Result<()> {
    let path = Arc::new(path.to_path_buf());
    let mut pause = 1;
    while local::Local::home(&path).is_some() {
        let began = Instant::now();
        match next_call(&path) {
            Ok(Some((mut ws, me, _))) => {
                pause = 1;
                if Arc::strong_count(&path) > 4 { continue; }
                let (path, handle) = (path.clone(), handler.clone());
                let _ = std::thread::Builder::new().spawn(move || {
                    let _ = tcp_mut(&mut ws).set_read_timeout(Some(FAR));
                    let _ = run_tasks(ws, &path, &me, Some(handle), None);
                });
            }
            Ok(None) => {}
            Err(_) => {
                if began.elapsed() > PING { pause = 1; }
                std::thread::sleep(Duration::from_secs(pause));
                pause = (pause * 2).min(60);
            }
        }
    }
    Ok(())
}

pub fn serve_direct(listener: TcpListener, path: &Path) -> Result<()> {
    serve_home(listener, path, None)
}

pub fn serve_home(listener: TcpListener, path: &Path, handler: Option<Handler>) -> Result<()> {
    discovery::listen(path, listener.local_addr().map_err(|_| DOWN)?);
    let path = Arc::new(path.to_path_buf());
    let mut rate = Rate::new();
    for stream in listener.incoming().flatten() {
        if Arc::strong_count(&path) > 8 || rate.take(12).is_err() { continue; }
        let path = path.clone();
        let handle = handler.clone();
        let _ = std::thread::Builder::new().spawn(move || { let _ = home_client(stream, &path, handle); });
    }
    Err(DOWN)
}


#[cfg(test)]
pub(crate) fn test_server(n: usize) -> (Endpoint, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ep = Endpoint { address: listener.local_addr().unwrap(), access: random().unwrap(), url: None, direct: false };
    let access = ep.access;
    (
        ep,
        std::thread::spawn(move || {
            let server = Arc::new(Relay::new(Connection::open_in_memory().unwrap(), Some(access)).unwrap());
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

#[cfg(test)]
#[test]
fn link_direct_accepts_only_paired_devices() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let dir = tempfile::tempdir_in(root).unwrap();
    let path = dir.path().join("linked.db");
    let other = dir.path().join("other.db");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ep = Endpoint::direct(listener.local_addr().unwrap()).unwrap();
    let host = Identity::new("Desk").unwrap();
    let phone = Identity::new("Pocket").unwrap();
    let removed = Identity::new("Slate").unwrap();
    let mut vault = Vault::new(&host).unwrap();
    vault.add(&host, removed.member()).unwrap();
    let invite = room().unwrap();
    let server_ep = ep.clone();
    let client_path = path.clone();
    let job = std::thread::spawn(move || {
        let mut ch = server_ep.accept_invite(&listener, &host, invite, |peer, code| peer.name == "Pocket" && code.len() == 10).unwrap();
        vault.add(&host, ch.peer.clone()).unwrap();
        let mut local = local::Local::create(&client_path, Replica::new(host, vault).unwrap(), server_ep).unwrap();
        local.remember("first").unwrap();
        local.invite(&mut ch).unwrap();
        local.remove(removed.member.sign).unwrap();
        drop(local);
        for allowed in [false, true] {
            assert_eq!(direct_client(listener.accept().unwrap().0, &client_path).is_ok(), allowed);
        }
    });
    let mut ch = ep.channel(&phone, invite, false, None, |peer, code| peer.name == "Desk" && code.len() == 10).unwrap();
    let mut local = local::Local::join(&other, phone, ep.clone(), &mut ch).unwrap();
    drop(ch);
    let stranger = Identity::new("Stranger").unwrap();
    let ws = ep.websocket().unwrap();
    assert!(handshake(ws, &stranger, false, &[], |_, _| true).is_err());
    local.remember("queued").unwrap();
    local.sync().unwrap();
    assert_eq!(local.replica.vault.members.len(), 2);
    job.join().unwrap();
    assert!(local::Local::peek(&path).unwrap().0.into_iter().flatten().any(|f| f == "queued"));
}

#[cfg(test)]
#[test]
fn link_relay_isolates_and_removes_vaults() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let dir = tempfile::tempdir_in(root).unwrap();
    let path = dir.path().join("relay.db");
    let access_a = room().unwrap();
    let access_b = room().unwrap();
    provision(&path, access_a, true).unwrap();
    provision(&path, access_b, true).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let a = Endpoint { address: listener.local_addr().unwrap(), access: access_a, url: None, direct: false };
    let b = Endpoint { access: access_b, ..a.clone() };
    let server_path = path.clone();
    let worker = std::thread::spawn(move || {
        let relay = Relay::new(Connection::open(server_path).unwrap(), None).unwrap();
        for _ in 0..4 { let _ = relay.handle(listener.accept().unwrap().0); }
    });
    let left = Identity::new("Desk").unwrap();
    let right = Identity::new("Slate").unwrap();
    let mut left = Replica::new(left.clone(), Vault::new(&left).unwrap()).unwrap();
    let mut right = Replica::new(right.clone(), Vault::new(&right).unwrap()).unwrap();
    left.add("one vault").unwrap();
    right.add("another vault").unwrap();
    a.sync(&mut left, true).unwrap();
    b.sync(&mut right, true).unwrap();
    provision(&path, access_a, false).unwrap();
    assert!(a.sync(&mut left, true).is_err());
    b.sync(&mut right, false).unwrap();
    assert_eq!(right.facts().into_values().flatten().collect::<Vec<_>>(), ["another vault"]);
    worker.join().unwrap();
    let db = Connection::open(path).unwrap();
    assert_eq!(db.query_row("SELECT count(*) FROM snapshots", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
}

#[cfg(test)]
#[test]
fn link_move_keeps_the_verified_address() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let dir = tempfile::tempdir_in(root).unwrap();
    let path = dir.path().join("host.db");
    let other = dir.path().join("phone.db");
    let old = TcpListener::bind("127.0.0.1:0").unwrap();
    let stale = Endpoint::direct(old.local_addr().unwrap()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let present = Endpoint::direct(listener.local_addr().unwrap()).unwrap();
    drop(old);
    let host = Identity::new("Desk").unwrap();
    let phone = Identity::new("Pocket").unwrap();
    let mut vault = Vault::new(&host).unwrap();
    vault.add(&host, phone.member()).unwrap();
    let mut client = local::Local::create(&other, Replica::new(phone, vault.clone()).unwrap(), stale).unwrap();
    drop(local::Local::create(&path, Replica::new(host, vault).unwrap(), present.clone()).unwrap());
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let destination = udp.local_addr().unwrap();
    let job = std::thread::spawn(move || {
        let me = local::Local::load(&path).unwrap().identity().clone();
        discovery::answer(&udp, &path, listener.local_addr().unwrap().port(), &me, &mut Rate::new()).unwrap();
        direct_client(listener.accept().unwrap().0, &path).unwrap();
    });
    discovery::TEST_DESTINATION.set(Some(destination));
    client.sync().unwrap();
    drop(client);
    job.join().unwrap();
    assert_eq!(local::Local::load(&other).unwrap().endpoint.address, present.address);
}

pub fn invitation_qr(link: &str) -> Result<String> {
    let qr = qrcode::QrCode::new(link).map_err(|_| BAD)?;
    Ok(qr.to_colors().chunks(qr.width()).map(|row| row.iter().map(|c|
        if *c == qrcode::Color::Dark { '1' } else { '0' }).collect::<String>()).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
#[test]
fn link_task_requires_a_separate_grant_and_removal_revokes_it() {
    let dir = tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target")).unwrap();
    let path = dir.path().join("host.db");
    let other = dir.path().join("phone.db");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ep = Endpoint::direct(listener.local_addr().unwrap()).unwrap();
    let host = Identity::new("Desk").unwrap();
    let phone = Identity::new("Pocket").unwrap();
    let peer = phone.member();
    let mut vault = Vault::new(&host).unwrap();
    vault.add(&host, peer.clone()).unwrap();
    drop(local::Local::create(&other, Replica::new(phone, vault.clone()).unwrap(), ep.clone()).unwrap());
    drop(local::Local::create(&path, Replica::new(host, vault).unwrap(), ep).unwrap());
    let host_path = path.clone();
    let job = std::thread::spawn(move || {
        let handle: Handler = Arc::new(|mut ch| ch.send(b"ready"));
        for _ in 0..3 {
            home_client(listener.accept().unwrap().0, &host_path, Some(handle.clone())).unwrap();
        }
    });
    assert_ne!(task_channel(&other).unwrap().receive().unwrap(), b"ready");
    local::Local::load(&path).unwrap().allow_tasks(peer.sign,true).unwrap();
    assert!(local::Local::may_run(&path,&peer));
    assert_eq!(task_channel(&other).unwrap().receive().unwrap(), b"ready");
    local::Local::load(&path).unwrap().allow_tasks(peer.sign,false).unwrap();
    assert_ne!(task_channel(&other).unwrap().receive().unwrap(), b"ready");
    job.join().unwrap();
    let mut host = local::Local::load(&path).unwrap();
    host.allow_tasks(peer.sign,true).unwrap();
    host.remove(peer.sign).unwrap();
    assert!(!host.permits(&peer));
    assert!(!local::Local::may_run(&path,&peer));
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let sender = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let client = local::Local::load(&other).unwrap();
    let request = discovery::request(&client.replica, &[1;32]).unwrap();
    let me = host.identity().clone();
    drop(host);
    sender.send_to(&request, udp.local_addr().unwrap()).unwrap();
    assert!(discovery::answer(&udp,&path,12345,&me,&mut Rate::new()).is_err());
}

#[cfg(test)]
#[test]
fn link_task_reaches_the_computer_through_a_relay() {
    let dir = tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target")).unwrap();
    let (path, other, third) = (dir.path().join("host.db"), dir.path().join("phone.db"), dir.path().join("slate.db"));
    let store = dir.path().join("relay.db");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ep = Endpoint { address: listener.local_addr().unwrap(), access: random().unwrap(), url: None, direct: false };
    let access = ep.access;
    std::thread::spawn(move || serve(listener, &store, Some(access)));
    let (host, phone, slate) = (Identity::new("Desk").unwrap(), Identity::new("Pocket").unwrap(), Identity::new("Slate").unwrap());
    let (peer, gone) = (phone.member(), slate.member());
    let mut vault = Vault::new(&host).unwrap();
    vault.add(&host, peer.clone()).unwrap();
    vault.add(&host, gone.clone()).unwrap();
    drop(local::Local::create(&other, Replica::new(phone, vault.clone()).unwrap(), ep.clone()).unwrap());
    drop(local::Local::create(&third, Replica::new(slate, vault.clone()).unwrap(), ep.clone()).unwrap());
    let mut desk = local::Local::create(&path, Replica::new(host, vault).unwrap(), ep.clone()).unwrap();
    desk.sync().unwrap();
    drop(desk);
    // Nobody waits there yet.
    assert!(task_channel(&other).is_err());
    let host_path = path.clone();
    std::thread::spawn(move || serve_relay(&host_path, Arc::new(|mut ch| { ch.send(b"ready")?; let said = ch.receive()?; ch.send(&said) })));
    let reach = |path: &Path| (0..40).find_map(|_| task_channel(path).ok().or_else(|| { std::thread::sleep(Duration::from_millis(100)); None }));
    let hello = |path: &Path| reach(path).unwrap().receive().unwrap();
    assert_ne!(hello(&other), b"ready");
    for sign in [peer.sign, gone.sign] { local::Local::load(&path).unwrap().allow_tasks(sign, true).unwrap(); }
    // Two at the same time, and each hears only its own words.
    let (mut a, mut b) = (reach(&other).unwrap(), reach(&third).unwrap());
    for (ch, text) in [(&mut a, "from the phone"), (&mut b, "from the tablet")] {
        assert_eq!(ch.receive().unwrap(), b"ready");
        ch.send(text.as_bytes()).unwrap();
        assert_eq!(ch.receive().unwrap(), text.as_bytes());
    }
    // A newer wait of the same computer takes the place, and the older one comes back for the next call.
    assert!(next_call_taken_over(&ep, &path));
    // A removed device finds nobody any more; the one that stays does, after it has heard of the change.
    local::Local::load(&path).unwrap().remove(gone.sign).unwrap();
    local::Local::load(&path).unwrap().sync().unwrap();
    std::thread::sleep(Duration::from_secs(6));
    assert_eq!(hello(&other), b"ready");
    assert!(task_channel(&third).is_err());
    assert!(!local::Local::may_run(&path, &gone));
}

#[cfg(test)]
fn next_call_taken_over(ep: &Endpoint, path: &Path) -> bool {
    let (_, vault, _) = local::Local::home(path).unwrap();
    let mut ws = ep.connect(3).unwrap();
    send(&mut ws, task_room(ep, &vault).to_vec()).unwrap();
    tcp_mut(&mut ws).set_read_timeout(Some(Duration::from_secs(8))).unwrap();
    // The real host lost its place, waits a second and takes it again: this one is let go.
    matches!(ws.read(), Ok(Message::Close(_)) | Err(_))
}

#[cfg(test)]
#[test]
fn link_relay_accepts_newly_added_device_without_restart() {
    let dir = tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target")).unwrap();
    let (path, first, added) = (dir.path().join("host.db"), dir.path().join("first.db"), dir.path().join("added.db"));
    let store = dir.path().join("relay.db");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ep = Endpoint { address: listener.local_addr().unwrap(), access: random().unwrap(), url: None, direct: false };
    let access = ep.access;
    std::thread::spawn(move || serve(listener, &store, Some(access)));
    let (host, phone1, phone2) = (Identity::new("Desk").unwrap(), Identity::new("Pocket").unwrap(), Identity::new("Slate").unwrap());
    let mut vault = Vault::new(&host).unwrap();
    vault.add(&host, phone1.member()).unwrap();
    drop(local::Local::create(&first, Replica::new(phone1, vault.clone()).unwrap(), ep.clone()).unwrap());
    let mut desk = local::Local::create(&path, Replica::new(host.clone(), vault).unwrap(), ep.clone()).unwrap();
    desk.sync().unwrap();
    drop(desk);
    let host_path = path.clone();
    std::thread::spawn(move || serve_relay(&host_path, Arc::new(|mut ch| ch.send(b"ready"))));
    let reach = |p: &Path| (0..40).find_map(|_| task_channel(p).ok().or_else(|| { std::thread::sleep(Duration::from_millis(100)); None }));
    // Confirm the host is already waiting on the old vault generation.
    assert_ne!(reach(&first).unwrap().receive().unwrap(), b"ready");
    // Pair a second device while serve_relay is already waiting.
    let mut desk = local::Local::load(&path).unwrap();
    desk.replica.vault.add(&host, phone2.member()).unwrap();
    desk.allow_tasks(phone2.member().sign, true).unwrap();
    let updated = desk.replica.vault.clone();
    drop(desk);
    drop(local::Local::create(&added, Replica::new(phone2, updated).unwrap(), ep).unwrap());
    assert_eq!(reach(&added).unwrap().receive().unwrap(), b"ready");
}

#[cfg(test)]
#[test]
fn link_discovery_rejects_stranger_and_finds_moved_task_host() {
    let dir = tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target")).unwrap();
    let (path, other) = (dir.path().join("host.db"), dir.path().join("phone.db"));
    let old = TcpListener::bind("127.0.0.1:0").unwrap();
    let stale = Endpoint::direct(old.local_addr().unwrap()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let present = Endpoint::direct(listener.local_addr().unwrap()).unwrap();
    drop(old);
    let (host, phone, stranger) = (Identity::new("Desk").unwrap(), Identity::new("Pocket").unwrap(), Identity::new("Stranger").unwrap());
    let mut vault = Vault::new(&host).unwrap();
    vault.add(&host, phone.member()).unwrap();
    drop(local::Local::create(&other, Replica::new(phone.clone(), vault.clone()).unwrap(), stale).unwrap());
    let mut desk = local::Local::create(&path, Replica::new(host.clone(), vault).unwrap(), present.clone()).unwrap();
    desk.allow_tasks(phone.member().sign, true).unwrap();
    drop(desk);
    // Stranger probes UDP discovery: must get Err and zero reply bytes.
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    probe.set_read_timeout(Some(Duration::from_millis(80))).unwrap();
    probe.send_to(b"openfall-find-1", udp.local_addr().unwrap()).unwrap();
    assert!(discovery::answer(&udp, &path, present.address.port(), &host, &mut Rate::new()).is_err());
    assert!(probe.recv_from(&mut [0; 161]).is_err());
    let mut fake_vault = Vault::new(&stranger).unwrap();
    let fake_replica = Replica::new(stranger, fake_vault.clone()).unwrap();
    let fake_req = discovery::request(&fake_replica, &[2; 32]).unwrap();
    probe.send_to(&fake_req, udp.local_addr().unwrap()).unwrap();
    assert!(discovery::answer(&udp, &path, present.address.port(), &host, &mut Rate::new()).is_err());
    assert!(probe.recv_from(&mut [0; 161]).is_err());
    // Paired phone finds the moved host for task_channel and persists the new address.
    let dest = udp.local_addr().unwrap();
    let host_path = path.clone();
    let job = std::thread::spawn(move || {
        discovery::answer(&udp, &host_path, present.address.port(), &host, &mut Rate::new()).unwrap();
        let handle: Handler = Arc::new(|mut ch| ch.send(b"ready"));
        home_client(listener.accept().unwrap().0, &host_path, Some(handle)).unwrap();
    });
    discovery::TEST_DESTINATION.set(Some(dest));
    let mut ch = task_channel(&other).unwrap();
    assert_eq!(ch.receive().unwrap(), b"ready");
    job.join().unwrap();
    assert_eq!(local::Local::load(&other).unwrap().endpoint.address, present.address);
    let _ = &mut fake_vault;
}
