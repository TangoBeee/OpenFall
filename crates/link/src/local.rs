//! SQLite serializes writes across engine processes. Network sync never holds the write lock.
use super::*;
use relay::Endpoint;
use rusqlite::{params, Connection, OpenFlags};
use std::{fs::OpenOptions, path::Path};

const LOCAL: &str = "Cannot open linked memory.";
const CHANGED: &str = "Linked memory changed during sync. Your changes are still saved.";
#[derive(Serialize, Deserialize)]
struct Settings {
    me: Identity,
    vault: Vault,
    endpoint: Endpoint,
    #[serde(default)]
    share: Option<bool>,
}
pub struct Local {
    db: Connection,
    pub replica: Replica,
    pub endpoint: Endpoint,
    last: Option<String>,
    dirty: bool,
    share: Option<bool>,
}
impl Local {
    pub fn create(path: &Path, r: Replica, endpoint: Endpoint) -> Result<Self> {
        Self::create_with_sharing(path, r, endpoint, None)
    }
    pub fn create_with_sharing(path: &Path, r: Replica, endpoint: Endpoint, share: Option<bool>) -> Result<Self> {
        // A rejected snapshot must not reserve the database name.
        let data = r.snapshot()?;
        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        opts.open(path).map_err(|_| LOCAL)?;
        let db = Connection::open(path).map_err(|_| LOCAL)?;
        db.execute_batch("CREATE TABLE memory(id INTEGER PRIMARY KEY, settings BLOB, record BLOB, last TEXT, dirty INTEGER); BEGIN IMMEDIATE").map_err(|_|LOCAL)?;
        let mut local = Self { db, replica: r, endpoint, last: None, dirty: true, share };
        local.save_snapshot(&data)?;
        Ok(local)
    }
    pub fn load(path: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|_| LOCAL)?;
        db.busy_timeout(std::time::Duration::from_millis(300)).map_err(|_| LOCAL)?;
        db.execute_batch("BEGIN IMMEDIATE").map_err(|_| LOCAL)?;
        let (settings,data,last,dirty):(Vec<u8>,Vec<u8>,Option<String>,bool)=db.query_row(
            "SELECT settings,record,last,dirty FROM memory WHERE id=1 AND length(record)<=262144 AND length(settings)<32768",
            [],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(|_|LOCAL)?;
        let Settings { me, vault, endpoint, share } = serde_json::from_slice(&settings).map_err(|_| LOCAL)?;
        let mut replica = Replica::new(me, vault)?;
        replica.apply(&data)?;
        Ok(Self { db, replica, endpoint, last, dirty, share })
    }
    /// The shared facts and the number of devices, only to read: waits for nobody and holds nothing.
    pub fn peek(path: &Path) -> Result<(Vec<Vec<String>>, usize, Option<bool>)> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| LOCAL)?;
        db.busy_timeout(std::time::Duration::from_millis(20)).map_err(|_| LOCAL)?;
        let (settings, data): (Vec<u8>, Vec<u8>) = db
            .query_row("SELECT settings,record FROM memory WHERE id=1 AND length(record)<=262144 AND length(settings)<32768", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| LOCAL)?;
        let Settings { me, vault, share, .. } = serde_json::from_slice(&settings).map_err(|_| LOCAL)?;
        let mut replica = Replica::new(me, vault)?;
        replica.apply(&data)?;
        Ok((replica.facts().into_values().collect(), replica.vault().members().len(), share))
    }
    pub fn forget_all(&mut self) -> Result<()> {
        for id in self.replica.facts().into_keys() {
            self.replica.delete(&id)?;
        }
        self.last = None;
        self.dirty = true;
        self.save()
    }
    pub fn remember(&mut self, text: &str) -> Result<()> {
        let existing = self.replica.facts().into_iter().find(|(_, v)| v.len() == 1 && v[0] == text);
        self.last = Some(if let Some((id, _)) = existing { id } else { self.replica.add(text)? });
        self.dirty = true;
        self.save()
    }
    pub fn revise(&mut self, id: &str, text: &str, duplicates: &[&str]) -> Result<()> {
        self.replica.edit(id, text)?;
        for other in duplicates { self.replica.delete(other)?; }
        self.last = Some(id.into());
        self.dirty = true;
        self.save()
    }
    pub fn forget(&mut self, text: Option<&str>) -> Result<()> {
        let id = if let Some(t) = text {
            let matches: Vec<_> = self
                .replica
                .facts()
                .into_iter()
                .filter(|(_, v)| v.iter().any(|s| s.eq_ignore_ascii_case(t)))
                .collect();
            if matches.len() != 1 {
                return Err("I couldn't identify one shared fact.");
            }
            matches[0].0.clone()
        } else {
            self.last.clone().ok_or("No recent shared fact here.")?
        };
        self.replica.delete(&id)?;
        if self.last.as_ref() == Some(&id) {
            self.last = None
        }
        self.dirty = true;
        self.save()
    }
    pub fn set_sharing(&mut self, share: bool) -> Result<()> {
        self.share = Some(share);
        self.save()
    }
    pub fn sync(&mut self) -> Result<()> {
        self.exchange(false)
    }
    fn exchange(&mut self, pulling: bool) -> Result<()> {
        let before = self.version()?;
        self.db.execute_batch("COMMIT").map_err(|_| LOCAL)?;
        let mut copy = Replica::new(self.replica.me.clone(), self.replica.vault.clone())?;
        relay::carry(&mut copy, &self.replica)?;
        let result = if pulling { self.endpoint.pull(&mut copy) } else { self.endpoint.sync(&mut copy, self.dirty) };
        self.db.execute_batch("BEGIN IMMEDIATE").map_err(|_| LOCAL)?;
        if self.version()? != before {
            return Err(CHANGED);
        }
        result?;
        if self.dirty && !pulling || copy.vault.generation != self.replica.vault.generation
            || copy.doc.transact().snapshot() != self.replica.doc.transact().snapshot()
        {
            self.replica = copy;
            if !pulling { self.dirty = false; }
            self.save()?;
        }
        Ok(())
    }
    pub(crate) fn merge(&mut self, other: &Replica) -> Result<()> {
        relay::carry(&mut self.replica, other)?;
        self.save()
    }
    fn version(&self) -> Result<i64> {
        self.db.query_row("PRAGMA data_version", [], |r| r.get(0)).map_err(|_| LOCAL)
    }
    fn save(&mut self) -> Result<()> {
        self.save_snapshot(&self.replica.snapshot()?)
    }
    fn save_snapshot(&mut self, data: &[u8]) -> Result<()> {
        let settings = serde_json::to_vec(&Settings {
            me: self.replica.me.clone(),
            vault: self.replica.vault.clone(),
            endpoint: self.endpoint.clone(),
            share: self.share,
        })
        .map_err(|_| LOCAL)?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO memory VALUES(1,?1,?2,?3,?4)",
                params![settings, data, self.last, self.dirty],
            )
            .map_err(|_| LOCAL)?;
        let before = self.version()?;
        self.db.execute_batch("COMMIT; BEGIN IMMEDIATE").map_err(|_| LOCAL)?;
        if self.version()? != before {
            return Err("Linked memory changed. Please retry.");
        }
        Ok(())
    }
    pub fn remove(&mut self, sign: Key) -> Result<()> {
        // Never send queued changes under the old key after a removal request.
        // A concurrent writer must not be overwritten if the sync released the lock.
        if let Err(e) = self.exchange(true) {
            if e == CHANGED || e == LOCAL { return Err(e); }
        }
        self.replica.remove(sign)?;
        self.dirty = true;
        self.save()?;
        Ok(())
    }
    pub fn identity(&self) -> &Identity {
        &self.replica.me
    }
    pub fn invite(&mut self, ch: &mut relay::Channel) -> Result<()> {
        if self.replica.me.member.sign != self.replica.vault.admin {
            return Err(BAD);
        }
        self.sync()?;
        if !self.replica.vault.members.contains(&ch.peer) {
            self.replica.vault.add(&self.replica.me, ch.peer.clone())?;
            self.dirty = true;
            self.save()?;
            self.sync()?;
        }
        ch.send(&serde_json::to_vec(&self.replica.vault).map_err(|_| BAD)?)?;
        ch.send_snapshot(&self.replica)
    }
    pub fn join(path: &Path, me: Identity, endpoint: Endpoint, ch: &mut relay::Channel) -> Result<Self> {
        Self::join_with_sharing(path, me, endpoint, ch, None)
    }
    pub fn join_with_sharing(path: &Path, me: Identity, endpoint: Endpoint, ch: &mut relay::Channel, share: Option<bool>) -> Result<Self> {
        let vault: Vault = serde_json::from_slice(&ch.receive()?).map_err(|_| BAD)?;
        if vault.admin != ch.peer.sign || !vault.members.contains(&ch.peer) {
            return Err(BAD);
        }
        let mut r = Replica::new(me, vault)?;
        ch.read_snapshot(&mut r)?;
        if !endpoint.direct { endpoint.sync(&mut r, false)?; }
        let local = Self::create_with_sharing(path, r, endpoint, share)?;
        ch.send(b"received")?;
        Ok(local)
    }
    pub fn refresh(&mut self, ch: &mut relay::Channel) -> Result<()> {
        if ch.peer.sign != self.replica.vault.admin {
            return Err(BAD);
        }
        let vault: Vault = serde_json::from_slice(&ch.receive()?).map_err(|_| BAD)?;
        if vault.id != self.replica.vault.id || vault.admin != self.replica.vault.admin
            || vault.generation <= self.replica.vault.generation
        {
            return Err(BAD);
        }
        let mut copy = Replica::new(self.replica.me.clone(), vault)?;
        ch.receive_snapshot(&mut copy)?;
        relay::carry(&mut copy, &self.replica)?;
        self.replica = copy;
        self.dirty = true;
        self.save()?;
        self.sync()
    }
    pub fn is_admin(&self) -> bool {
        self.identity().member.sign == self.replica.vault.admin
    }
    pub fn is_host(&self) -> bool {
        self.endpoint.direct && self.is_admin()
    }
}
