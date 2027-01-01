//! Hold the file only across input that needs the foreground. Never unlink a live lock's path.
use std::{
    fs::{File, OpenOptions},
    io,
    path::PathBuf,
};

// Keep the same inode for every contender until the test process exits.
#[cfg(test)]
static TEST_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(test)]
fn directory() -> io::Result<PathBuf> {
    extern "C" fn cleanup() {
        if let Some(dir) = TEST_DIR.get() { let _ = std::fs::remove_dir_all(dir); }
    }
    extern "C" { fn atexit(callback: extern "C" fn()) -> i32; }
    Ok(TEST_DIR.get_or_init(|| {
        let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("openfall-locks-{}-{stamp}", std::process::id()));
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700).create(&dir).unwrap();
        #[cfg(windows)]
        std::fs::create_dir(&dir).unwrap();
        assert_eq!(unsafe { atexit(cleanup) }, 0);
        dir
    }).clone())
}

#[cfg(all(unix, not(test)))]
fn directory() -> io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    extern "C" {
        fn geteuid() -> u32;
    }
    let uid = unsafe { geteuid() };
    #[cfg(not(target_os = "android"))]
    let dir = PathBuf::from(format!("/tmp/openfall-{uid}"));
    #[cfg(target_os = "android")]
    let dir = std::env::temp_dir().join(format!("openfall-{uid}"));
    match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err(io::Error::other("Unsafe acting lock directory"));
    }
    Ok(dir)
}

#[cfg(all(windows, not(test)))]
fn directory() -> io::Result<PathBuf> {
    Ok(std::env::temp_dir())
}

#[cfg(unix)]
fn lock(file: &File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    extern "C" {
        fn flock(fd: i32, operation: i32) -> i32;
    }
    // LOCK_EX | LOCK_NB
    if unsafe { flock(file.as_raw_fd(), 2 | 4) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn lock(file: &File) -> io::Result<()> {
    use std::{ffi::c_void, os::windows::io::AsRawHandle};
    #[repr(C)]
    #[derive(Default)]
    struct Overlapped {
        internal: [usize; 2],
        offset: [u32; 2],
        event: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LockFileEx(
            file: *mut c_void,
            flags: u32,
            reserved: u32,
            low: u32,
            high: u32,
            state: *mut Overlapped,
        ) -> i32;
    }
    // LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY
    if unsafe {
        LockFileEx(
            file.as_raw_handle(),
            2 | 1,
            0,
            1,
            0,
            &mut Overlapped::default(),
        )
    } != 0
    {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn open_lock(name: &str) -> io::Result<File> { open_file(name,true) }

fn open_file(name:&str,create:bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 3);
    let file = options
        .read(true)
        .write(true)
        .create(create)
        .truncate(false)
        .open(directory()?.join(name))?;
    Ok(file)
}

pub(crate) fn acquire_named(name: &str) -> io::Result<File> {
    let file = open_lock(name)?;
    lock(&file)?;
    Ok(file)
}

pub(crate) fn mini_apps() -> Result<File, String> {
    acquire_named("mini-apps.lock").map_err(|_| "Another mini app is being opened or changed.".into())
}

// A reservation names just one destination. It never holds the keyboard.
pub(crate) const BUSY: &str = "I can't take over this window or tab. Another task may be using it.";

pub(crate) fn reserve(destination: u64) -> Result<File, String> {
    acquire_named(&format!("place-{destination:x}.lock")).map_err(|_| BUSY.into())
}

use std::time::{Duration, Instant, SystemTime};

// Fast controls refresh the timestamp. Ordinary input waits for a gap, then is let in at the
// next turn even if the controls never pause: it says that it waits by holding a second lock,
// and they leave room for whoever holds that. A crash leaves no owner.
fn turn(name: &str, urgent: bool, patience: Duration) -> io::Result<File> {
    let file = open_lock(name)?;
    let next = format!("{name}.next");
    // Let go of when this returns: by then the turn is theirs.
    let waits = std::cell::RefCell::new(None);
    if urgent {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(40) && acquire_named(&next).is_err() { std::thread::sleep(Duration::from_millis(2)); }
    } else {
        let start = Instant::now();
        while start.elapsed() < patience {
            if crate::ui::show::stopped() { return Err(io::Error::other("Stopped")); }
            let meta = file.metadata()?;
            if meta.len() == 0 || meta.modified()?.elapsed().unwrap_or_default() >= Duration::from_millis(80) { break; }
            if start.elapsed() > Duration::from_millis(250) && std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
                static SAID: std::sync::Once = std::sync::Once::new();
                SAID.call_once(|| eprintln!("\u{1}status Taking turns during pauses"));
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    wait_for(&file, Duration::from_secs(3), || {
        if !urgent && waits.borrow().is_none() { *waits.borrow_mut() = acquire_named(&next).ok(); }
        crate::ui::show::stopped()
    })?;
    if urgent {
        if file.metadata()?.len() == 0 { file.set_len(1)?; }
        file.set_modified(SystemTime::now())?;
    }
    Ok(file)
}

// The bar marks each private request directory before starting a sibling.
// A process stays pinned even after the sibling exits.
pub(crate) fn shared() -> bool {
    #[cfg(test)]
    if let Some(forced) = TEST_SHARED.with(|c| c.get()) { return forced; }
    static MARK: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    static PINNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    static CHECKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    use std::sync::atomic::Ordering::Relaxed;
    if PINNED.load(Relaxed) { return true; }
    let Some(path) = MARK.get_or_init(|| std::env::var_os("OPENFALL_CLAIM").map(|p| PathBuf::from(p).with_file_name("shared"))) else {
        return false;
    };
    let now = EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1;
    let last = CHECKED.load(Relaxed);
    if last != 0 && now.saturating_sub(last) < 20 { return false; }
    CHECKED.store(now, Relaxed);
    let shared = path.try_exists().unwrap_or(true);
    if shared { PINNED.store(true, Relaxed); }
    shared
}

#[cfg(test)]
thread_local! { static TEST_SHARED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) }; }

#[cfg(test)]
pub(crate) fn with_shared<T>(on: bool, f: impl FnOnce() -> T) -> T {
    struct Reset(Option<bool>);
    impl Drop for Reset { fn drop(&mut self) { TEST_SHARED.with(|c| c.set(self.0)); } }
    let prev = TEST_SHARED.with(|c| c.replace(Some(on)));
    let _reset = Reset(prev);
    f()
}

fn wait_for(file: &File, limit: Duration, stopped: impl Fn() -> bool) -> io::Result<()> {
    let start = Instant::now();
    loop {
        if stopped() { return Err(io::Error::other("Stopped")); }
        match lock(file) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock || cfg!(windows) && e.raw_os_error() == Some(33) => (),
            result => return result,
        }
        if start.elapsed() >= limit { return Err(io::ErrorKind::TimedOut.into()); }
        std::thread::sleep(Duration::from_millis(5));
    }
}

// A late reader must fail closed, never recreate an ended group's balance.
pub(crate) fn balance_file(name:&str,create:bool) -> io::Result<File> {
    let file = open_file(name,create)?;
    wait_for(&file,Duration::from_secs(5),||false)?;
    if !directory()?.join(name).try_exists()? { return Err(io::ErrorKind::NotFound.into()); }
    Ok(file)
}

pub(crate) fn remove_balance(id:&str,stale:bool) {
    if id.is_empty() || id.len()>50 || !id.bytes().all(|b|b.is_ascii_digit()) { return; }
    let Ok(dir) = directory() else { return };
    let name = format!("parts-{id}.lock");
    let Ok(file) = open_file(&name,false) else { return };
    // A program that is just being started may hold it for a moment.
    if wait_for(&file,Duration::from_millis(100),||false).is_err() { return; }
    if stale && !file.metadata().and_then(|m|m.modified()).ok().and_then(|t|t.elapsed().ok()).is_some_and(|age|age.as_secs()>86400) { return; }
    #[cfg(windows)]
    drop(file); // Concurrent readers deny deletion on Windows.
    let _ = std::fs::remove_file(dir.join(name));
}

pub(crate) fn sweep_balances() {
    let Ok(entries) = directory().and_then(std::fs::read_dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if let Some(id) = name.to_str().and_then(|n|n.strip_prefix("parts-")?.strip_suffix(".lock")) {
            remove_balance(id,true);
        }
    }
}

#[test]
fn balance_cleanup_respects_reader() {
    let name="parts-4242.lock";
    let file=balance_file(name,true).unwrap();
    file.set_modified(SystemTime::now()-Duration::from_secs(86401)).unwrap();
    sweep_balances();
    assert!(directory().unwrap().join(name).exists());
    drop(file);
    sweep_balances();
    assert!(balance_file(name,false).is_err());
    drop(balance_file(name,true).unwrap());
    sweep_balances();
    assert!(balance_file(name,false).is_ok());
    remove_balance("4242",false);
    assert!(balance_file(name,false).is_err());
}

pub(crate) fn transaction(name: &str) -> Result<File, String> {
    let file = open_lock(name).map_err(|e| e.to_string())?;
    wait_for(&file, Duration::from_secs(5), || false).map_err(|e| e.to_string())?;
    Ok(file)
}

// Nested calls on the input thread (including key-up) share the same turn.
// Solo tasks open no lock file.
#[allow(dead_code)]
pub(crate) struct Turn(Option<std::sync::Arc<File>>);

pub(crate) fn focus(urgent: bool) -> Result<Turn, String> {
    if !shared() { return Ok(Turn(None)); }
    focus_locked(urgent)
}

fn focus_locked(urgent: bool) -> Result<Turn, String> {
    thread_local! { static CURRENT: std::cell::RefCell<std::sync::Weak<File>> = const { std::cell::RefCell::new(std::sync::Weak::new()) }; }
    if let Some(turn) = CURRENT.with(|slot| slot.borrow().upgrade()) { return Ok(Turn(Some(turn))); }
    #[cfg(not(test))]
    let name = "openfall-acting.lock";
    #[cfg(test)]
    let name = &format!("focus-{}.lock", std::process::id());
    let guard = std::sync::Arc::new(turn(name, urgent, Duration::from_secs(2)).map_err(|e| format!("Blocked: cannot acquire acting lock ({e})"))?);
    CURRENT.with(|slot| *slot.borrow_mut() = std::sync::Arc::downgrade(&guard));
    Ok(Turn(Some(guard)))
}

#[test]
fn reserve_only_one_destination() {
    let id = (std::process::id() as u64) << 32;
    let left = reserve(id).unwrap();
    let right = reserve(id + 1).unwrap();
    assert!(reserve(id).is_err());
    drop(left);
    // A program that another test starts just now holds a copy of it for a moment.
    let from = std::time::Instant::now();
    while reserve(id).is_err() { assert!(from.elapsed().as_secs() < 3); std::thread::sleep(Duration::from_millis(5)); }
    drop(right);
    let _ = std::fs::remove_file(directory().unwrap().join(format!("place-{id:x}.lock")));
    let _ = std::fs::remove_file(directory().unwrap().join(format!("place-{:x}.lock", id + 1)));
}

#[test]
fn exclusive_until_closed() {
    let name = format!("test-{}.lock", std::process::id());
    let first = acquire_named(&name).unwrap();
    let err = acquire_named(&name).unwrap_err();
    assert!(
        err.kind() == io::ErrorKind::WouldBlock
            || (cfg!(windows) && err.raw_os_error() == Some(33))
    );
    drop(first);
    // A program that another test starts just now holds a copy of it for a moment.
    let from = std::time::Instant::now();
    while acquire_named(&name).is_err() { assert!(from.elapsed().as_secs() < 3); std::thread::sleep(std::time::Duration::from_millis(5)); }
    std::fs::remove_file(directory().unwrap().join(name)).unwrap();
}

#[test]
fn crash_releases_turn() {
    const CHILD: &str = "OPENFALL_TEST_LOCK_CHILD";
    if let Some(parent) = std::env::var(CHILD).ok().and_then(|v| v.parse::<u32>().ok()) {
        TEST_DIR.set(std::env::var_os("OPENFALL_TEST_LOCK_DIR").unwrap().into()).unwrap();
        let _turn = turn(&format!("crash-{parent}"), false, Duration::ZERO).unwrap();
        std::process::exit(42);
    }
    let pid = std::process::id();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "engine::acting_lock::crash_releases_turn"])
        .env(CHILD, pid.to_string()).env("OPENFALL_TEST_LOCK_DIR", directory().unwrap()).status().unwrap();
    assert_eq!(status.code(), Some(42));
    let name = format!("crash-{pid}");
    assert!(directory().unwrap().join(&name).is_file());
    drop(acquire_named(&name).unwrap());
    std::fs::remove_file(directory().unwrap().join(name)).unwrap();
}

#[test]
fn continuous_input_yields() {
    let name = format!("fair-{}", std::process::id());
    let patience = Duration::from_millis(80);
    let (started, ready) = std::sync::mpsc::channel();
    let done = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering::Relaxed;
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for i in 0..1000 {
                if done.load(Relaxed) { break; }
                let _guard = turn(&name, true, patience).unwrap();
                if i == 0 { started.send(()).unwrap(); }
                std::thread::sleep(Duration::from_millis(12));
            }
        });
        ready.recv().unwrap();
        let mut took = vec![];
        for _ in 0..8 {
            let start = Instant::now();
            drop(turn(&name, false, patience));
            took.push(start.elapsed());
        }
        done.store(true, Relaxed);
        assert!(took.iter().all(|t| *t >= patience && *t < Duration::from_millis(400)), "{took:?}");
    });
    let _ = std::fs::remove_file(directory().unwrap().join(format!("{name}.next")));
    std::fs::remove_file(directory().unwrap().join(name)).unwrap();
}

#[test]
fn cancelled_or_timed_out() {
    let name = format!("busy-{}", std::process::id());
    let _held = acquire_named(&name).unwrap();
    let other = open_lock(&name).unwrap();
    assert_eq!(wait_for(&other, Duration::ZERO, || false).unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert_eq!(wait_for(&other, Duration::from_secs(1), || true).unwrap_err().to_string(), "Stopped");
}

#[test]
fn solo_opens_no_lock_file() {
    with_shared(false, || {
        let turn = focus(false).unwrap();
        assert!(turn.0.is_none());
    });
}

#[test]
fn modifier_and_nested_keys_share_turn() {
    let held = focus_locked(false).unwrap();
    let typed = focus_locked(false).unwrap();
    assert!(std::sync::Arc::ptr_eq(held.0.as_ref().unwrap(), typed.0.as_ref().unwrap()));
    drop(typed);
    assert!(acquire_named(&format!("focus-{}.lock", std::process::id())).is_err());
}

#[test]
fn whole_dialog_excludes_another_writer() {
    let held = focus_locked(false).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let other = std::thread::spawn(move || {
        let _turn = focus_locked(false).unwrap();
        tx.send(()).unwrap();
    });
    for _ in 0..4 {
        let _key = focus_locked(false).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(5)).is_err());
    }
    drop(held);
    other.join().unwrap();
    rx.recv().unwrap();
}

#[test]
fn test_locks_leave_no_files() {
    const CHILD: &str = "OPENFALL_TEST_LOCK_CLEANUP";
    if std::env::var_os(CHILD).is_some() {
        let _place = reserve(7).unwrap();
        let _focus = focus_locked(false).unwrap();
        let _write = transaction("later.lock").unwrap();
        return;
    }
    let root = std::env::temp_dir().join(format!("lock-check-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "engine::acting_lock::test_locks_leave_no_files"])
        .env(CHILD, "1")
        .env("TMPDIR", &root).env("TMP", &root).env("TEMP", &root).output().unwrap().status;
    assert!(status.success());
    std::fs::remove_dir(root).unwrap();
}
