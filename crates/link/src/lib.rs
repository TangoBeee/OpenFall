//! A vault contains only explicitly shared facts. Wall time never orders edits.
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305,
};
use curve25519_dalek::edwards::CompressedEdwardsY;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use yrs::{updates::decoder::Decode, Doc, Map, MapPrelim, Out, ReadTxn, StateVector, Transact, Update};

pub type Result<T> = std::result::Result<T, &'static str>;
pub type Key = [u8; 32];
const BAD: &str = "Invalid or outdated linked memory.";
const LIMIT: usize = 256 * 1024;
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|_| "Randomness unavailable.")?;
    Ok(b)
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|v| format!("{v:02x}")).collect()
}
pub fn key(s: &str) -> Result<Key> {
    if s.len() != 64 || !s.is_ascii() {
        return Err(BAD);
    }
    let mut k = [0; 32];
    for (i, v) in k.iter_mut().enumerate() {
        *v = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| BAD)?
    }
    Ok(k)
}
fn signing_key(seed: &Key) -> Result<Ed25519KeyPair> {
    Ed25519KeyPair::from_seed_unchecked(seed).map_err(|_| BAD)
}
fn verify(id: &Key, msg: &[u8], sig: &[u8]) -> Result<()> {
    // Keep strict verification for both the public key and the signature point.
    if sig.len() != 64 {
        return Err(BAD);
    }
    for bytes in [*id, sig[..32].try_into().map_err(|_| BAD)?] {
        let point = CompressedEdwardsY(bytes).decompress().ok_or(BAD)?;
        if point.is_small_order() || point.compress().to_bytes() != bytes {
            return Err(BAD);
        }
    }
    UnparsedPublicKey::new(&ED25519, id).verify(msg, sig).map_err(|_| BAD)
}
fn seal(k: &Key, header: &[u8], msg: &[u8]) -> Result<Vec<u8>> {
    let nonce = random::<24>()?;
    let body =
        XChaCha20Poly1305::new(k.into()).encrypt((&nonce).into(), Payload { msg, aad: header }).map_err(|_| BAD)?;
    Ok([header, &nonce, &body].concat())
}
fn open(k: &Key, data: &[u8], n: usize) -> Result<Vec<u8>> {
    if data.len() < n + 40 {
        return Err(BAD);
    }
    let nonce: [u8; 24] = data[n..n + 24].try_into().unwrap();
    XChaCha20Poly1305::new(k.into())
        .decrypt((&nonce).into(), Payload { msg: &data[n + 24..], aad: &data[..n] })
        .map_err(|_| BAD)
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub sign: Key,
    pub transport: Key,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Identity {
    member: Member,
    seed: Key,
    private: Key,
}
impl Identity {
    pub fn new(name: &str) -> Result<Self> {
        if name.trim().is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
            return Err(BAD);
        }
        let seed = random()?;
        let pair = noise()?.generate_keypair().map_err(|_| BAD)?;
        Ok(Self {
            member: Member {
                name: name.into(),
                sign: signing_key(&seed)?.public_key().as_ref().try_into().map_err(|_| BAD)?,
                transport: pair.public.try_into().map_err(|_| BAD)?,
            },
            seed,
            private: pair.private.try_into().map_err(|_| BAD)?,
        })
    }
    pub fn member(&self) -> Member {
        self.member.clone()
    }
}
fn noise() -> Result<snow::Builder<'static>> {
    Ok(snow::Builder::new("Noise_XX_25519_ChaChaPoly_SHA256".parse().map_err(|_| BAD)?))
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Vault {
    id: Key,
    admin: Key,
    key: Key,
    generation: u64,
    members: Vec<Member>,
    grants: Vec<Vec<u8>>,
    signature: Vec<u8>,
}
impl Vault {
    pub fn new(me: &Identity) -> Result<Self> {
        let mut v = Self {
            id: me.member.sign,
            admin: me.member.sign,
            key: random()?,
            generation: 0,
            members: vec![],
            grants: vec![],
            signature: vec![],
        };
        v.add(me, me.member())?;
        Ok(v)
    }
    fn header(&self, m: &Member) -> Vec<u8> {
        [b"OFL1".as_slice(), &self.id, &self.generation.to_be_bytes(), &m.sign].concat()
    }
    pub fn members(&self) -> &[Member] {
        &self.members
    }
    fn message(&self) -> Vec<u8> {
        serde_json::to_vec(&(
            "openfall-roster-1",
            self.id,
            self.admin,
            self.generation,
            &self.members,
            Sha256::digest(self.key).as_slice(),
        ))
        .unwrap()
    }
    fn advance(&mut self, me: &Identity) -> Result<()> {
        let signer = signing_key(&me.seed)?;
        self.generation = self.generation.checked_add(1).ok_or(BAD)?;
        self.grants = self.members.iter().map(|m| signer.sign(&self.header(m)).as_ref().to_vec()).collect();
        self.signature = signer.sign(&self.message()).as_ref().to_vec();
        Ok(())
    }
    pub fn add(&mut self, me: &Identity, m: Member) -> Result<()> {
        if me.member.sign != self.admin
            || self.members.len() >= 5
            || self.members.iter().any(|x| x.sign == m.sign || x.transport == m.transport)
        {
            return Err(BAD);
        }
        self.members.push(m);
        self.advance(me)
    }
}

pub struct Replica {
    me: Identity,
    vault: Vault,
    doc: Doc,
}
impl Replica {
    pub fn new(me: Identity, vault: Vault) -> Result<Self> {
        verify(&vault.admin, &vault.message(), &vault.signature)?;
        if vault.id != vault.admin
            || vault.grants.len() != vault.members.len()
            || !vault.members.contains(&me.member)
            || signing_key(&me.seed)?.public_key().as_ref() != me.member.sign
        {
            return Err(BAD);
        }
        let doc = Doc::new();
        doc.get_or_insert_map("facts");
        Ok(Self { me, vault, doc })
    }
    pub fn live(&self, endpoint: &relay::Endpoint, room: Key, peer: Key, initiator: bool) -> Result<relay::Channel> {
        let pin = self.vault.members.iter().find(|m| m.sign == peer && peer != self.me.member.sign).ok_or(BAD)?;
        endpoint.channel(&self.me, room, initiator, Some(pin), |_, _| false)
    }
    pub fn vault(&self) -> &Vault {
        &self.vault
    }
    pub fn install(&mut self, v: Vault) -> Result<()> {
        if v.id != self.vault.id || v.admin != self.vault.admin || v.generation <= self.vault.generation {
            return Err(BAD);
        }
        *self = Self::new(self.me.clone(), v)?;
        Ok(())
    }
    pub fn remove(&mut self, id: Key) -> Result<()> {
        let v = &mut self.vault;
        if v.admin != self.me.member.sign || id == v.admin || !v.members.iter().any(|m| m.sign == id) {
            return Err(BAD);
        }
        v.key = random()?;
        v.members.retain(|m| m.sign != id);
        v.advance(&self.me)
    }
    pub fn facts(&self) -> BTreeMap<String, Vec<String>> {
        let t = self.doc.transact();
        let mut out = BTreeMap::new();
        for (id, value) in t.get_map("facts").unwrap().iter(&t) {
            if let Out::YMap(versions) = value {
                let mut texts: Vec<_> = versions.iter(&t).map(|(_, v)| v.to_string(&t)).collect();
                texts.sort();
                texts.dedup();
                out.insert(id.into(), texts);
            }
        }
        out
    }
    pub fn add(&mut self, text: &str) -> Result<String> {
        let id = hex(&random::<16>()?);
        self.write(&id, text, true)?;
        Ok(id)
    }
    // Removing only observed entries leaves simultaneous replacements side by side.
    fn write(&mut self, id: &str, text: &str, new: bool) -> Result<()> {
        if text.trim().is_empty() || text.chars().count() > 200 || text.chars().any(char::is_control) {
            return Err(BAD);
        }
        let version = hex(&random::<16>()?);
        let mut t = self.doc.transact_mut();
        let root = t.get_map("facts").unwrap();
        let versions = match root.get(&t, id) {
            None if new => root.insert(&mut t, id.to_owned(), MapPrelim::default()),
            Some(Out::YMap(m)) if !new => m,
            _ => return Err(BAD),
        };
        versions.clear(&mut t);
        versions.insert(&mut t, version, text.to_owned());
        Ok(())
    }
    pub fn edit(&mut self, id: &str, text: &str) -> Result<()> {
        self.write(id, text, false)
    }
    pub fn delete(&mut self, id: &str) -> Result<()> {
        let mut t = self.doc.transact_mut();
        t.get_map("facts").unwrap().remove(&mut t, id).ok_or(BAD)?;
        Ok(())
    }
    pub fn vector(&self) -> StateVector {
        self.doc.transact().state_vector()
    }
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.update(&StateVector::default())
    }
    pub fn update(&self, since: &StateVector) -> Result<Vec<u8>> {
        let msg = self.doc.transact().encode_state_as_update_v1(since);
        let mut header = self.vault.header(&self.me.member);
        let pos = self.vault.members.iter().position(|m| m == &self.me.member).ok_or(BAD)?;
        header.extend(&self.vault.grants[pos]);
        let mut data = seal(&self.vault.key, &header, &msg)?;
        if data.len() + 64 > LIMIT {
            return Err("Shared memory is full.");
        }
        data.extend_from_slice(signing_key(&self.me.seed)?.sign(&data).as_ref());
        Ok(data)
    }
    pub fn apply(&mut self, data: &[u8]) -> Result<()> {
        let writer = check(data)?;
        if data[4..36] != self.vault.id
            || data[36..44] != self.vault.generation.to_be_bytes()
            || !self.vault.members.iter().any(|m| m.sign == writer)
        {
            return Err(BAD);
        }
        let plain = open(&self.vault.key, &data[..data.len() - 64], 140)?;
        let update = Update::decode_v1(&plain).map_err(|_| BAD)?;
        self.doc.transact_mut().apply_update(update).map_err(|_| BAD)
    }
    pub fn backup(&self) -> Result<(String, Vec<u8>)> {
        if self.me.member.sign != self.vault.admin {
            return Err(BAD);
        }
        let secret = random()?;
        let code = hex(&secret) + &hex(&Sha256::digest(secret)[..4]);
        let meta = serde_json::to_vec(&self.vault).map_err(|_| BAD)?;
        let package =
            seal(&secret, b"OFK1", &[&(meta.len() as u32).to_be_bytes()[..], &meta, &self.snapshot()?].concat())?;
        Ok((code, package))
    }
    pub fn restore(name: &str, code: &str, package: &[u8]) -> Result<Self> {
        if code.len() != 72 || !code.is_ascii() || !package.starts_with(b"OFK1") || package.len() > LIMIT + 16384 {
            return Err(BAD);
        }
        let secret = key(&code[..64])?;
        if code[64..] != hex(&Sha256::digest(secret)[..4]) {
            return Err(BAD);
        }
        let raw = open(&secret, package, 4)?;
        let n = u32::from_be_bytes(raw.get(..4).ok_or(BAD)?.try_into().unwrap()) as usize;
        let end = 4usize.checked_add(n).ok_or(BAD)?;
        let vault: Vault = serde_json::from_slice(raw.get(4..end).ok_or(BAD)?).map_err(|_| BAD)?;
        verify(&vault.admin, &vault.message(), &vault.signature)?;
        let me = Identity::new(name)?;
        let fresh = Vault::new(&me)?;
        let mut r = Self::new(me, fresh.clone())?;
        r.vault = vault;
        r.apply(&raw[end..])?;
        r.vault = fresh;
        Ok(r)
    }
}
fn check(data: &[u8]) -> Result<Key> {
    if !(244..=LIMIT).contains(&data.len()) || !data.starts_with(b"OFL1") {
        return Err(BAD);
    }
    verify(&data[4..36].try_into().unwrap(), &data[..76], &data[76..140])?;
    let id = data[44..76].try_into().unwrap();
    let (msg, sig) = data.split_at(data.len() - 64);
    verify(&id, msg, sig)?;
    Ok(id)
}
pub mod local;
pub mod relay;
#[cfg(test)]
mod tests;
