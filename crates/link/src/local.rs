//! Open only for an explicit linked-memory request. SQLite serializes writers
//! across engine processes. No daemon or connection is needed between requests.
use super::*;
use relay::Endpoint;
use rusqlite::{params, Connection, OpenFlags};
use std::{fs::OpenOptions, path::Path};

const LOCAL: &str = "Cannot open linked memory.";
#[derive(Serialize, Deserialize)]
struct Settings {
    me: Identity,
    vault: Vault,
    endpoint: Endpoint,
}
pub struct Local {
    db: Connection,
    pub replica: Replica,
    pub endpoint: Endpoint,
    last: Option<String>,
    dirty: bool,
}
impl Local {
    pub fn create(path: &Path, r: Replica, endpoint: Endpoint) -> Result<Self> {
        // A rejected snapshot must not reserve the database name.
        let data = r.snapshot()?;
        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        opts.open(path).map_err(|_| LOCAL)?;
        let db = Connection::open(path).map_err(|_| LOCAL)?;
        db.execute_batch("CREATE TABLE memory(id INTEGER PRIMARY KEY, settings BLOB, record BLOB, last TEXT, dirty INTEGER); BEGIN IMMEDIATE").map_err(|_|LOCAL)?;
        let mut local = Self { db, replica: r, endpoint, last: None, dirty: true };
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
        let Settings { me, vault, endpoint } = serde_json::from_slice(&settings).map_err(|_| LOCAL)?;
        let mut replica = Replica::new(me, vault)?;
        replica.apply(&data)?;
        Ok(Self { db, replica, endpoint, last, dirty })
    }
    /// The shared facts and the number of devices, only to read: waits for nobody and holds nothing.
    pub fn peek(path: &Path) -> Result<(Vec<Vec<String>>, usize)> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| LOCAL)?;
        db.busy_timeout(std::time::Duration::from_millis(20)).map_err(|_| LOCAL)?;
        let (settings, data): (Vec<u8>, Vec<u8>) = db
            .query_row("SELECT settings,record FROM memory WHERE id=1 AND length(record)<=262144 AND length(settings)<32768", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| LOCAL)?;
        let Settings { me, vault, .. } = serde_json::from_slice(&settings).map_err(|_| LOCAL)?;
        let mut replica = Replica::new(me, vault)?;
        replica.apply(&data)?;
        Ok((replica.facts().into_values().collect(), replica.vault().members().len()))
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
    pub fn revise(&mut self, id: &str, text: &str) -> Result<()> {
        self.replica.edit(id, text)?;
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
    pub fn sync(&mut self) -> Result<()> {
        self.endpoint.sync(&mut self.replica, self.dirty)?;
        self.dirty = false;
        self.save()
    }
    fn save(&mut self) -> Result<()> {
        self.save_snapshot(&self.replica.snapshot()?)
    }
    fn save_snapshot(&mut self, data: &[u8]) -> Result<()> {
        let settings = serde_json::to_vec(&Settings {
            me: self.replica.me.clone(),
            vault: self.replica.vault.clone(),
            endpoint: self.endpoint.clone(),
        })
        .map_err(|_| LOCAL)?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO memory VALUES(1,?1,?2,?3,?4)",
                params![settings, data, self.last, self.dirty],
            )
            .map_err(|_| LOCAL)?;
        let version = || self.db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0)).map_err(|_| LOCAL);
        let before = version()?;
        self.db.execute_batch("COMMIT; BEGIN IMMEDIATE").map_err(|_| LOCAL)?;
        if version()? != before {
            return Err("Linked memory changed. Please retry.");
        }
        Ok(())
    }
    pub fn remove(&mut self, sign: Key) -> Result<()> {
        // Never send queued changes under the old key after a removal request.
        let _ = self.endpoint.pull(&mut self.replica);
        self.replica.remove(sign)?;
        self.dirty = true;
        self.save()?;
        self.sync().map_err(|_| "Removed here. Run link sync to finish rotation.")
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
        let vault: Vault = serde_json::from_slice(&ch.receive()?).map_err(|_| BAD)?;
        if vault.admin != ch.peer.sign || !vault.members.contains(&ch.peer) {
            return Err(BAD);
        }
        let mut r = Replica::new(me, vault)?;
        ch.receive_snapshot(&mut r)?;
        endpoint.sync(&mut r, false)?;
        Self::create(path, r, endpoint)
    }
    pub fn refresh(&mut self, ch: &mut relay::Channel) -> Result<()> {
        if ch.peer.sign != self.replica.vault.admin {
            return Err(BAD);
        }
        let vault: Vault = serde_json::from_slice(&ch.receive()?).map_err(|_| BAD)?;
        if self.dirty {
            self.db
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS quarantine AS SELECT * FROM memory WHERE 0;
                INSERT INTO quarantine SELECT * FROM memory",
                )
                .map_err(|_| LOCAL)?;
        }
        self.replica.install(vault)?;
        ch.receive_snapshot(&mut self.replica)?;
        self.endpoint.sync(&mut self.replica, false)?;
        self.dirty = false;
        self.save()
    }
}
