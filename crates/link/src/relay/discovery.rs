use super::*;
use std::net::{Ipv4Addr, UdpSocket};

const PORT: u16 = 47839;
const ASK: &[u8] = b"openfall-find-1";
const REPLY: &[u8] = b"openfall-found-1";

#[cfg(test)]
thread_local! { pub(super) static TEST_DESTINATION: std::cell::Cell<Option<SocketAddr>> = const { std::cell::Cell::new(None) }; }

// A one-way Noise message hides even the sender's public key.
fn packet(me: &Identity, peer: &Member, purpose: &[u8], body: &[u8]) -> Result<Vec<u8>> {
    let mut hs = roster_noise()?.prologue(purpose).map_err(|_| BAD)?
        .local_private_key(&me.private).map_err(|_| BAD)?
        .remote_public_key(&peer.transport).map_err(|_| BAD)?.build_initiator().map_err(|_| BAD)?;
    let mut out = vec![0; 160];
    let n = hs.write_message(body, &mut out).map_err(|_| BAD)?;
    out.truncate(n);
    Ok(out)
}

fn decode(me: &Identity, purpose: &[u8], bytes: &[u8]) -> Result<(Key, Vec<u8>)> {
    if !(96..=160).contains(&bytes.len()) { return Err(BAD); }
    let mut hs = roster_noise()?.prologue(purpose).map_err(|_| BAD)?
        .local_private_key(&me.private).map_err(|_| BAD)?.build_responder().map_err(|_| BAD)?;
    let mut out = vec![0; 160];
    let n = hs.read_message(bytes, &mut out).map_err(|_| BAD)?;
    out.truncate(n);
    Ok((hs.get_remote_static().ok_or(BAD)?.try_into().map_err(|_| BAD)?, out))
}

pub(super) fn answer(udp: &UdpSocket, path: &Path, port: u16, me: &Identity, rate: &mut Rate) -> Result<()> {
    let mut buf = [0; 161];
    let (n, from) = udp.recv_from(&mut buf).map_err(|_| DOWN)?;
    Endpoint::direct(from)?;
    rate.take(12).map_err(|_| BAD)?;
    let (key, mut challenge) = decode(me, ASK, &buf[..n])?;
    if challenge.len() != 32 || key == me.member.transport { return Err(BAD); }
    let local = local::Local::load(path)?;
    if !local.is_host() || local.identity().member != me.member { return Err(BAD); }
    let peer = local.replica.vault.members.iter().find(|m| m.transport == key).ok_or(BAD)?;
    challenge.extend(port.to_be_bytes());
    let reply = packet(me, peer, REPLY, &challenge)?;
    drop(local);
    udp.send_to(&reply, from).map_err(|_| BAD)?;
    Ok(())
}

pub(super) fn listen(path: &Path, address: SocketAddr) {
    if !address.ip().is_unspecified() || !address.is_ipv4() { return; }
    let Ok(udp) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT)) else { return };
    let Ok(local) = local::Local::load(path) else { return };
    let me = local.identity().clone();
    drop(local);
    let path = path.to_owned();
    let _ = std::thread::Builder::new().spawn(move || {
        let mut rate = Rate::new();
        while answer(&udp, &path, address.port(), &me, &mut rate) != Err(DOWN) {}
    });
}

pub(super) fn request(r: &Replica, challenge: &Key) -> Result<Vec<u8>> {
    let admin = r.vault.members.iter().find(|m| m.sign == r.vault.admin).ok_or(BAD)?;
    packet(&r.me, admin, ASK, challenge)
}

pub(super) fn find(r: &Replica) -> Result<Endpoint> {
    let admin = r.vault.members.iter().find(|m| m.sign == r.vault.admin).ok_or(BAD)?;
    #[cfg(test)]
    let dest = TEST_DESTINATION.get().ok_or(DOWN)?;
    #[cfg(not(test))]
    let dest = SocketAddr::from((Ipv4Addr::BROADCAST, PORT));
    let bind = if dest.ip().is_loopback() { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED };
    let udp = UdpSocket::bind((bind, 0)).map_err(|_| DOWN)?;
    udp.set_broadcast(true).map_err(|_| DOWN)?;
    let challenge = random::<32>()?;
    let request = request(r, &challenge)?;
    for _ in 0..2 {
        udp.send_to(&request, dest).map_err(|_| DOWN)?;
        let until = Instant::now() + Duration::from_millis(450);
        let mut buf = [0; 161];
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            udp.set_read_timeout(Some(left)).map_err(|_| DOWN)?;
            let Ok((n, from)) = udp.recv_from(&mut buf) else { break };
            let Ok((key, body)) = decode(&r.me, REPLY, &buf[..n]) else { continue };
            if key == admin.transport && body.len() == 34 && body[..32] == challenge {
                return Endpoint::direct((from.ip(), u16::from_be_bytes([body[32], body[33]])).into());
            }
        }
    }
    Err(DOWN)
}
