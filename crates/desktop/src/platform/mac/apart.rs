//! A program that answers for itself: macOS counts what a program does as done by the app that started it, unless
//! that app says otherwise when it starts it.
use std::{ffi::{CString, OsString, c_char, c_int}, io, os::unix::ffi::OsStrExt, path::Path, ptr};

type Disclaim = unsafe extern "C" fn(*mut libc::posix_spawnattr_t, c_int) -> c_int;

pub fn start_apart(exe: &Path, args: &[OsString]) -> io::Result<i32> {
    let plain = |s: &std::ffi::OsStr| CString::new(s.as_bytes()).map_err(io::Error::other);
    let path = plain(exe.as_os_str())?;
    let args = args.iter().map(|a| plain(a)).collect::<io::Result<Vec<_>>>()?;
    let mut argv: Vec<*mut c_char> = std::iter::once(&path).chain(&args).map(|a| a.as_ptr().cast_mut()).collect();
    argv.push(ptr::null_mut());
    let (mut attr, mut files, mut pid) = (ptr::null_mut(), ptr::null_mut(), 0);
    let ok = |code: c_int| if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code)) };
    unsafe {
        ok(libc::posix_spawnattr_init(&mut attr))?;
        ok(libc::posix_spawn_file_actions_init(&mut files))?;
        // A process group of its own, and none of our files but these three.
        let mut begun = ok(libc::posix_spawnattr_setflags(&mut attr, (libc::POSIX_SPAWN_SETPGROUP | libc::POSIX_SPAWN_CLOEXEC_DEFAULT) as _))
            .and_then(|()| ok(libc::posix_spawnattr_setpgroup(&mut attr, 0)));
        for (fd, how) in [(0, libc::O_RDONLY), (1, libc::O_WRONLY), (2, libc::O_WRONLY)] {
            begun = begun.and_then(|()| ok(libc::posix_spawn_file_actions_addopen(&mut files, fd, c"/dev/null".as_ptr(), how, 0)));
        }
        let own = libc::dlsym(libc::RTLD_DEFAULT, c"responsibility_spawnattrs_setdisclaim".as_ptr());
        if !own.is_null() { std::mem::transmute::<*mut libc::c_void, Disclaim>(own)(&mut attr, 1); }
        begun = begun.and_then(|()| ok(libc::posix_spawn(&mut pid, path.as_ptr(), &files, &attr, argv.as_ptr(), *libc::_NSGetEnviron())));
        libc::posix_spawn_file_actions_destroy(&mut files);
        libc::posix_spawnattr_destroy(&mut attr);
        begun?;
    }
    Ok(pid)
}

#[test]
fn it_starts_on_its_own() {
    let out = std::env::temp_dir().join(format!("openfall-test-apart-{}", std::process::id()));
    let pid = start_apart(Path::new("/bin/sh"), &["-c".into(), format!("ps -o pgid= -p $$ > '{}'", out.display()).into()]).unwrap();
    let mut code = 0;
    assert_eq!(unsafe { libc::waitpid(pid, &mut code, 0) }, pid);
    assert_eq!((code, std::fs::read_to_string(&out).unwrap().trim().parse::<i32>().unwrap()), (0, pid));
    std::fs::remove_file(out).unwrap();
    assert!(start_apart(Path::new("/no/such/program"), &[]).is_err());
}
