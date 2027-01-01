use super::*;

fn group() -> (Replica, Replica, Replica) {
    let (a, b, c) = (Identity::new("Desk").unwrap(), Identity::new("Slate").unwrap(), Identity::new("Pocket").unwrap());
    let mut roster = Vault::new(&a).unwrap();
    roster.add(&a, b.member()).unwrap();
    roster.add(&a, c.member()).unwrap();
    (
        Replica::new(a, roster.clone()).unwrap(),
        Replica::new(b, roster.clone()).unwrap(),
        Replica::new(c, roster).unwrap(),
    )
}

#[test]
fn link_concurrent_edits_and_stale_backup() {
    let (mut a, mut b, mut c) = group();
    let id = a.add("ocean").unwrap();
    let old = a.snapshot().unwrap();
    b.apply(&old).unwrap();
    c.apply(&old).unwrap();
    a.edit(&id, "sky").unwrap();
    b.edit(&id, "lake").unwrap();
    let left = a.snapshot().unwrap();
    let right = b.snapshot().unwrap();
    for r in [&mut a, &mut b, &mut c] {
        for msg in [&right, &left, &old, &right] {
            r.apply(msg).unwrap();
        }
        assert_eq!(r.facts()[&id], ["lake", "sky"]);
    }
    c.edit(&id, "blue").unwrap();
    a.apply(&c.snapshot().unwrap()).unwrap();
    assert_eq!(a.facts()[&id], ["blue"]);
    b.delete(&id).unwrap();
    let gone = b.snapshot().unwrap();
    for r in [&mut a, &mut c] {
        for msg in [&gone, &old, &left, &right] {
            r.apply(msg).unwrap();
        }
        assert!(r.facts().is_empty());
        assert!(r.edit(&id, "again").is_err());
    }
}

#[test]
fn link_hostile_relay_rotation_and_restore() {
    let (mut a, mut b, mut c) = group();
    a.add("orchid").unwrap();
    let old = a.snapshot().unwrap();
    assert!(!old.windows(6).any(|s| s == b"orchid"));
    for pos in [0, 10, 50, 100, old.len() - 1] {
        let mut bad = old.clone();
        bad[pos] ^= 1;
        assert!(b.apply(&bad).is_err());
        assert!(b.facts().is_empty());
    }
    let stale = a.vault.clone();
    a.remove(c.me.member().sign).unwrap();
    assert!(a.apply(&old).is_err());
    assert!(c.apply(&a.snapshot().unwrap()).is_err());
    assert!(c.install(a.vault.clone()).is_err());
    b.install(a.vault.clone()).unwrap();
    assert!(b.install(stale).is_err());
    b.apply(&a.snapshot().unwrap()).unwrap();
    assert_eq!(a.facts(), b.facts());
    let (code, package) = a.backup().unwrap();
    assert!(Replica::restore("New", &"0".repeat(72), &package).is_err());
    let restored = Replica::restore("New", &code, &package).unwrap();
    assert_eq!(restored.facts(), a.facts());
    assert_ne!(restored.vault.key, a.vault.key);
    assert_eq!(restored.vault.members.len(), 1);
}

#[test]
fn link_loopback_restore_and_wrong_access() {
    let (mut a, mut b, _) = group();
    let (ep, server) = relay::test_server(5);
    let id = a.add("violet").unwrap();
    let stale = a.snapshot().unwrap();
    ep.sync(&mut a, true).unwrap();
    ep.sync(&mut b, false).unwrap();
    b.delete(&id).unwrap();
    ep.sync(&mut b, true).unwrap();
    let mut restored = Replica::new(a.me.clone(), a.vault.clone()).unwrap();
    restored.apply(&stale).unwrap();
    ep.sync(&mut restored, true).unwrap();
    assert!(restored.facts().is_empty());
    let mut wrong = ep.clone();
    wrong.access = [0; 32];
    assert!(wrong.sync(&mut a, true).is_err());
    server.join().unwrap();
}

#[test]
fn link_live_noise() {
    let (a, b, _) = group();
    let (ep, server) = relay::test_server(2);
    let room = relay::room().unwrap();
    assert!(!relay::qr(&room).unwrap().is_empty());
    let client = ep.clone();
    let pin = b.me.member();
    let job = std::thread::spawn(move || {
        let mut channel = a.live(&client, room, pin.sign, true).unwrap();
        channel.send(b"one").unwrap();
        assert_eq!(channel.receive().unwrap(), b"two");
    });
    let mut channel = ep.channel(&b.me, room, false, None, |p, s| p.name == "Desk" && s.len() == 10).unwrap();
    assert_eq!(channel.receive().unwrap(), b"one");
    channel.send(b"two").unwrap();
    job.join().unwrap();
    drop(channel);
    server.join().unwrap();
}

#[test]
fn link_lost_shuffled_deltas_and_late_delete() {
    let (mut a, mut b, mut c) = group();
    let id = a.add("first").unwrap();
    let first = a.snapshot().unwrap();
    let vector = a.vector();
    a.edit(&id, "second").unwrap();
    let second = a.update(&vector).unwrap();
    let vector = a.vector();
    a.delete(&id).unwrap();
    let deletion = a.update(&vector).unwrap();
    for data in [&deletion, &second, &second, &first, &first] {
        b.apply(data).unwrap()
    }
    assert_eq!(b.facts(), a.facts());
    c.apply(&first).unwrap();
    c.apply(&a.update(&c.vector()).unwrap()).unwrap();
    assert_eq!(c.facts(), a.facts());
}
#[test]
fn link_removed_writer_and_stale_generation() {
    let (mut a, mut b, mut c) = group();
    let (ep, server) = relay::test_server(5);
    a.add("dusk").unwrap();
    ep.sync(&mut a, true).unwrap();
    ep.sync(&mut c, true).unwrap();
    a.remove(c.me.member.sign).unwrap();
    a.add("night").unwrap();
    ep.sync(&mut a, true).unwrap();
    assert!(ep.sync(&mut c, true).is_err());
    assert_eq!(c.facts().len(), 1);
    b.install(a.vault.clone()).unwrap();
    ep.sync(&mut b, false).unwrap();
    assert_eq!(b.facts(), a.facts());
    server.join().unwrap();
}

#[test]
fn link_pair_and_reopen() {
    use local::Local;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let temp = tempfile::tempdir_in(root).unwrap();
    let dir = temp.path();
    let (ep, server) = relay::test_server(6);
    let room = relay::room().unwrap();
    let first = dir.join("first");
    let second = dir.join("second");
    let client = ep.clone();
    let path = first.clone();
    let job = std::thread::spawn(move || {
        let me = Identity::new("Desk").unwrap();
        let mut ch = client.channel(&me, room, true, None, |_, _| true).unwrap();
        let mut vault = Vault::new(&me).unwrap();
        vault.add(&me, ch.peer.clone()).unwrap();
        let mut local = Local::create(&path, Replica::new(me, vault).unwrap(), client).unwrap();
        local.remember("peacock").unwrap();
        local.invite(&mut ch).unwrap();
    });
    let me = Identity::new("Slate").unwrap();
    let mut ch = ep.channel(&me, room, false, None, |_, _| true).unwrap();
    let mut local = Local::join(&second, me, ep, &mut ch).unwrap();
    drop(ch);
    job.join().unwrap();
    assert_eq!(local.replica.facts().len(), 1);
    local.forget(Some("peacock")).unwrap();
    local.sync().unwrap();
    drop(local);
    let mut local = Local::load(&first).unwrap();
    local.sync().unwrap();
    assert!(local.replica.facts().is_empty());
    drop(local);
    server.join().unwrap();
    for path in [first, second] {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert!(!std::fs::read(&path).unwrap().windows(7).any(|s| s == b"peacock"));
        std::fs::remove_file(path).unwrap();
    }
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
    temp.close().unwrap();
}

#[test]
fn link_rolled_back_relay_repairs_deleted_fact() {
    let (mut a, mut b, mut c) = group();
    let id = a.add("twilight").unwrap();
    b.apply(&a.snapshot().unwrap()).unwrap();
    b.delete(&id).unwrap();
    // A restored relay and an old writer have only the creation.
    let (ep, server) = relay::test_server(3);
    ep.sync(&mut a, true).unwrap();
    ep.sync(&mut b, false).unwrap();
    ep.sync(&mut c, false).unwrap();
    assert!(c.facts().is_empty());
    server.join().unwrap();
}

#[test]
fn link_rejects_cross_vault_and_unpinned_peer() {
    let (a, b, mut c) = group();
    let mut stranger = group().0;
    stranger.add("foreign").unwrap();
    assert!(c.apply(&stranger.snapshot().unwrap()).is_err());
    assert!(c.apply(&vec![0; LIMIT + 1]).is_err());
    let (ep, server) = relay::test_server(2);
    let room = relay::room().unwrap();
    let client = ep.clone();
    let wrong = c.me.member();
    let job = std::thread::spawn(move || client.channel(&a.me, room, true, Some(&wrong), |_, _| true).is_err());
    assert!(ep.channel(&b.me, room, false, None, |_, _| true).is_err());
    assert!(job.join().unwrap());
    server.join().unwrap();
}

#[test]
fn link_signature_format() {
    // RFC 8032, section 7.1, first test vector.
    let seed = key("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60").unwrap();
    let id = key("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a").unwrap();
    let signer = signing_key(&seed).unwrap();
    assert_eq!(signer.public_key().as_ref(), id);
    let sig = signer.sign(b"");
    assert_eq!(hex(sig.as_ref()), concat!(
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155",
        "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    ));
    verify(&id, b"", sig.as_ref()).unwrap();
    assert!(verify(&id, b"x", sig.as_ref()).is_err());
    assert!(verify(&id, b"", &[]).is_err());
    assert!(verify(&[0; 32], b"", &[0; 64]).is_err());
}

#[test]
fn link_full_snapshot_leaves_room_to_retry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("linked.db");
    let ep = relay::Endpoint { address: ([127, 0, 0, 1], 1).into(), access: [7; 32], url: None, direct: false };
    let (mut full, small, other) = group();
    let text = "星".repeat(200);
    for _ in 0..450 {
        full.add(&text).unwrap();
    }
    assert_eq!(local::Local::create(&path, full, ep.clone()).err(), Some("Shared memory is full."));
    assert!(!path.exists());
    let member = small.me.member();
    drop(local::Local::create(&path, small, ep.clone()).unwrap());
    assert!(local::Local::create(&path, other, ep).is_err());
    assert!(local::Local::load(&path).unwrap().identity().member() == member);
}

#[test]
fn link_remaining_device_rekeys_offline_changes() {
    let (mut a, mut b, mut removed) = group();
    let (ep, server) = relay::test_server(7);
    let id = a.add("first choice").unwrap();
    ep.sync(&mut a, true).unwrap();
    ep.sync(&mut b, false).unwrap();
    ep.sync(&mut removed, false).unwrap();
    b.delete(&id).unwrap();
    let queued = b.add("offline choice").unwrap();
    a.remove(removed.me.member.sign).unwrap();
    let next = a.add("new choice").unwrap();
    ep.sync(&mut a, true).unwrap();
    assert!(ep.sync(&mut removed, true).is_err());
    ep.sync(&mut b, true).unwrap();
    assert_eq!(b.vault.generation, a.vault.generation);
    ep.sync(&mut a, false).unwrap();
    assert_eq!(a.facts(), b.facts());
    assert!(!a.facts().contains_key(&id));
    assert_eq!(a.facts()[&queued], ["offline choice"]);
    assert_eq!(a.facts()[&next], ["new choice"]);
    assert!(!removed.facts().contains_key(&next));
    server.join().unwrap();
}

#[test]
fn link_rolled_back_relay_generation_repairs_on_admin_sync_and_rejects_broken_restore() {
    let (mut a, mut b, c) = group();
    let (ep, server) = relay::test_server(3);
    a.add("before removal").unwrap();
    ep.sync(&mut a, true).unwrap();
    // Admin rotates locally (removing c) while the relay still holds the older generation.
    a.remove(c.me.member.sign).unwrap();
    // A read-only admin sync must repair the rolled-back relay instead of failing.
    ep.sync(&mut a, false).unwrap();
    // A remaining device now upgrades to the new generation from the repaired relay.
    ep.sync(&mut b, false).unwrap();
    assert_eq!(b.vault.generation, a.vault.generation);
    assert_eq!(b.vault.members.len(), 2);
    server.join().unwrap();
    // A crafted backup with u32::MAX length prefix must fail cleanly without panicking.
    let secret = random::<32>().unwrap();
    let code = hex(&secret) + &hex(&Sha256::digest(secret)[..4]);
    let bad = seal(&secret, b"OFK1", &u32::MAX.to_be_bytes()).unwrap();
    assert!(Replica::restore("Desk", &code, &bad).is_err());
}
