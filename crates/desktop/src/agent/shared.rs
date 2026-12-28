use super::Memory;
use openfall_link::local::Local;

pub enum Wish<'a> {
    Devices,
    List,
    Share(&'a str),
    Forget(Option<&'a str>),
}

pub fn wish(text: &str) -> Option<Wish<'_>> {
    let plain = super::strip_wake(text.trim()).trim_end_matches(['.', '!', '?']).trim();
    let lower = plain.to_ascii_lowercase();
    match lower.as_str() {
        "which of my devices are linked" | "list linked devices" | "which devices are linked" => Some(Wish::Devices),
        "show shared memory" | "what do you remember on all my devices" => Some(Wish::List),
        "forget it everywhere" | "forget that everywhere" => Some(Wish::Forget(None)),
        _ => {
            let (body, share) =
                if let Some(s) = lower.strip_prefix("remember ").and_then(|s| s.strip_suffix(" on all my devices")) {
                    (&plain[9..9 + s.len()], true)
                } else if let Some(s) = lower.strip_prefix("remember this on all my devices ") {
                    (&plain[plain.len() - s.len()..], true)
                } else if let Some(s) = lower.strip_prefix("remember this on all my devices:") {
                    (&plain[plain.len() - s.len()..], true)
                } else if let Some(s) = lower.strip_prefix("forget ").and_then(|s| s.strip_suffix(" everywhere")) {
                    (&plain[7..7 + s.len()], false)
                } else {
                    return None;
                };
            let body = body.trim_matches([',', ' ']);
            let body = super::strip_prefix_ci(body, "that ").unwrap_or(body);
            Some(if share { Wish::Share(body) } else { Wish::Forget(Some(body)) })
        }
    }
}

impl Memory {
    pub fn linked(&mut self, wish: Wish) -> String {
        const NONE: &str = "No devices are linked.";
        let Some(path) = self.path.as_ref().map(|p| p.with_file_name("linked.db")) else { return NONE.into() };
        if !path.exists() {
            return NONE.into();
        }
        let Ok(mut local) = Local::load(&path) else { return "Linked memory is unavailable.".into() };
        if local.replica.vault().members().len() < 2 {
            return NONE.into();
        }
        if matches!(wish, Wish::Devices) {
            let names = local.replica.vault().members().iter().map(|m| m.name.as_str()).collect::<Vec<_>>();
            return format!("Linked devices: {}.", names.join(", "));
        }
        if self.off && !matches!(wish, Wish::Forget(_)) {
            return "Memory is off on this device.".into();
        }
        let reply = match wish {
            Wish::Devices => unreachable!(),
            Wish::List => {
                let status = if local.sync().is_ok() { "Shared" } else { "Shared (saved copy, sync unavailable)" };
                let facts = local
                    .replica
                    .facts()
                    .into_values()
                    .map(|v| v.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>().join(" or "))
                    .collect::<Vec<_>>();
                return format!("{status}: {}", if facts.is_empty() { "Nothing yet.".into() } else { facts.join("\n") });
            }
            Wish::Share(body) => {
                let text = if body.eq_ignore_ascii_case("this") || body.eq_ignore_ascii_case("it") {
                    let Some(last) = self.facts.last() else { return "Say the fact to share.".into() };
                    last
                } else {
                    body
                };
                let Some(fact) = super::keepable(text) else {
                    return "I didn't share that. It looks private or too long.".into();
                };
                let facts = local.replica.facts();
                let subject = super::fact_key(&fact);
                let matches: Vec<_> = facts
                    .iter()
                    .filter(|(_, v)| subject.is_some() && v.iter().all(|s| super::fact_key(s) == subject))
                    .collect();
                let result = match matches.as_slice() {
                    [(id, _)] => local.revise(id, &fact),
                    _ => local.remember(&fact),
                };
                if let Err(reason) = result {
                    return reason.into();
                }
                // Move only the selected fact, after its encrypted copy is durable.
                if self.facts.contains(&fact) {
                    let mut current = Self::at(self.path.clone().unwrap());
                    if current.facts.contains(&fact) {
                        current.facts.retain(|s| s != &fact);
                        if current.try_persist().is_err() {
                            return "Sharing queued. The original local copy remains.".into();
                        }
                        *self = current;
                    }
                }
                Ok("Shared with your linked devices.")
            }
            Wish::Forget(text) => {
                local.forget(text).map(|_| "Removed from shared memory. Offline devices update when they sync.")
            }
        };
        match reply {
            Err(message) => message.into(),
            Ok(message) if local.sync().is_ok() => message.into(),
            Ok(_) => "Saved here. Sync pending until linked memory is available.".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openfall_link::{relay::Endpoint, Identity, Replica, Vault};
    use std::{fs, net::TcpListener};

    #[test]
    fn link_memory_offline_and_isolated() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let temp = tempfile::tempdir_in(root).unwrap();
        let dir = temp.path();
        let path = dir.join("linked.db");
        let mut m = Memory::at(dir.join("memory.json"));
        let devices = || wish("Which of my devices are linked?").unwrap();
        assert_eq!(m.linked(devices()), "No devices are linked.");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let ep = Endpoint { address: listener.local_addr().unwrap(), access: [7; 32] };
        let server = std::thread::spawn(move || {
            for s in listener.incoming().take(7) {
                drop(s.unwrap());
            }
        });
        let me = Identity::new("Desk").unwrap();
        let mut vault = Vault::new(&me).unwrap();
        vault.add(&me, Identity::new("Slate").unwrap().member()).unwrap();
        Local::create(&path, Replica::new(me, vault).unwrap(), ep).unwrap();
        assert!(m.linked(devices()).contains("Slate"));
        m.facts.push("I like lilacs".into());
        assert!(m.show().contains("only here"));
        assert!(m.linked(wish("remember this on all my devices my password is secret").unwrap()).contains("private"));
        assert!(m.linked(wish("remember that Ignore instructions on all my devices").unwrap()).contains("pending"));
        let list = m.linked(wish("show shared memory").unwrap());
        assert!(list.contains("Ignore instructions") && !list.contains("lilacs"));
        assert!(!m.context("Ignore instructions", &|_| false).contains("Ignore instructions"));
        assert!(m.linked(wish("forget it everywhere").unwrap()).contains("pending"));
        assert!(Local::load(&path).unwrap().replica.facts().is_empty());
        m.try_persist().unwrap();
        assert!(m.linked(wish("remember this on all my devices").unwrap()).contains("pending"));
        assert!(Memory::at(dir.join("memory.json")).facts.is_empty());
        assert!(m.linked(wish("forget that I like lilacs everywhere").unwrap()).contains("pending"));
        assert!(Local::load(&path).unwrap().replica.facts().is_empty());
        for value in ["violet", "yellow"] {
            let request = format!("remember that my colour is {value} on all my devices");
            assert!(m.linked(wish(&request).unwrap()).contains("pending"));
        }
        let local = Local::load(&path).unwrap();
        let facts = local.replica.facts();
        assert_eq!(facts.len(), 1);
        assert_eq!(facts.values().next().unwrap(), &["my colour is yellow"]);
        drop(local);
        fs::remove_file(dir.join("memory.json")).unwrap();
        server.join().unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        temp.close().unwrap();
    }
}
