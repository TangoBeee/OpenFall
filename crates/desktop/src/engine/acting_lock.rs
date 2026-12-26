//! Keep the file open for the run. Never unlink a live lock's path.
use std::{
    fs::{File, OpenOptions},
    io,
    path::PathBuf,
};

#[cfg(unix)]
fn directory() -> io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    extern "C" {
        fn geteuid() -> u32;
    }
    let uid = unsafe { geteuid() };
    let dir = PathBuf::from(format!("/tmp/openfall-{uid}"));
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

#[cfg(windows)]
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

fn acquire_named(name: &str) -> io::Result<File> {
    let mut options = OpenOptions::new();
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 3);
    let file = options
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory()?.join(name))?;
    lock(&file)?;
    Ok(file)
}

pub fn acquire() -> Result<File, String> {
    // Tests act on made-up screens: a real run on this computer must not stop them.
    #[cfg(test)]
    static NTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    #[cfg(test)]
    let name = format!("test-{}-{}.lock", std::process::id(), NTH.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    #[cfg(test)]
    let name = name.as_str();
    #[cfg(not(test))]
    let name = "openfall-acting.lock";
    let mut got = acquire_named(name);
    // Windows frees a lock only some time after its file was closed: the run before this one may be over already.
    let from = std::time::Instant::now();
    while cfg!(windows) && from.elapsed().as_millis() < 500 && got.as_ref().is_err_and(|e| e.raw_os_error() == Some(33)) {
        std::thread::sleep(std::time::Duration::from_millis(5));
        got = acquire_named(name);
    }
    let file = got.map_err(|e| {
        if e.kind() == io::ErrorKind::WouldBlock || (cfg!(windows) && e.raw_os_error() == Some(33))
        {
            "Blocked: another Openfall run is acting".into()
        } else {
            format!("Blocked: cannot acquire acting lock ({e})")
        }
    })?;
    #[cfg(all(test, unix))]
    let _ = directory().map(|d| std::fs::remove_file(d.join(name)));
    Ok(file)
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
