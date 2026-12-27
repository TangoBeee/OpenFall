use super::{command::Ran, files, Result};
use crate::engine::shell::Plan;
use std::{fs::{self, File}, io::{self, Read}, path::Path, time::Duration};

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Folder(String), Move(String, String), Rename(String, String), Copy(String, String), Find(String, String),
}

impl Action {
    pub fn parse(s: &str) -> Result<Self> {
        let action: Self = serde_json::from_str(s).map_err(|_| "Give one file operation and its paths.")?;
        let (a,b) = action.args();
        if [a,b.unwrap_or(a)].iter().any(|s| s.is_empty() || s.chars().any(char::is_control) || s.contains(['*','?','[','\\']) || s.starts_with("//")) {
            return Err("Give plain names without wildcards.".into());
        }
        Ok(action)
    }

    fn args(&self) -> (&str,Option<&str>) {
        match self {
            Self::Folder(a) => (a,None),
            Self::Move(a,b) | Self::Rename(a,b) | Self::Copy(a,b) | Self::Find(a,b) => (a,Some(b)),
        }
    }

    pub fn plan(&self) -> Plan {
        let (a,b) = self.args();
        let mut p = Plan::default();
        p.programs.push("files".into());
        p.places.push(a.into());
        p.moves = matches!(self, Self::Move(..) | Self::Rename(..));
        p.reads = p.moves || matches!(self, Self::Copy(..));
        if !matches!(self, Self::Find(..)) { p.targets.push(b.unwrap_or(a).into()); }
        p
    }

    fn apply(&self, home: &Path, stop: &dyn Fn() -> bool) -> io::Result<String> {
        let home = home.canonicalize()?;
        let path = |s: &str| {
            let p = if let Some(rest) = s.strip_prefix("~/") {
                if Path::new(rest).is_absolute() || rest.starts_with('/') || rest.contains(':') { return denied(); }
                home.join(rest)
            } else if s == "~" { home.clone() } else { home.join(s) };
            if p.components().any(|c| matches!(c, std::path::Component::ParentDir)) { return denied(); }
            if p.starts_with(&home) {
                for part in p.ancestors().take_while(|p| *p != home) {
                    if part.is_symlink() { return denied(); }
                }
            }
            Ok(p)
        };
        let (a,b) = self.args();
        let from = path(a)?;
        if let Self::Find(_,query) = self {
            let root = from.canonicalize()?;
            if root != home { allowed(&root,&home)?; }
            let want = files::want(query).ok_or(io::ErrorKind::InvalidInput)?;
            let all = files::walk_if(&[root], &want, 8, Duration::from_millis(1500), stop, &|p| !p.is_symlink() && allowed(p,&home).is_ok());
            let hits = files::rank(&want,all,&home,files::now()).into_iter().filter_map(|f| {
                let p = f.path.canonicalize().ok()?;
                allowed(&p,&home).ok()?;
                Some(p.display().to_string())
            }).take(20).collect::<Vec<_>>();
            return Ok(if hits.is_empty() { "No matches found in the search.".into() } else { hits.join("\n") });
        }
        let dest = path(b.unwrap_or(a))?;
        let parent = dest.parent().ok_or(io::ErrorKind::InvalidInput)?.canonicalize()?;
        let to = parent.join(dest.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        allowed(&to,&home)?;
        if to.try_exists()? || to.is_symlink() { return Err(io::ErrorKind::AlreadyExists.into()); }
        if stop() { return denied(); }
        if matches!(self,Self::Folder(_)) {
            fs::create_dir(&to)?;
        } else {
            if from.is_symlink() { return denied(); }
            let from = from.canonicalize()?;
            allowed(&from,&home)?;
            if matches!(self,Self::Rename(..)) && from.parent() != Some(&parent) { return denied(); }
            if matches!(self,Self::Copy(..)) { duplicate(&from,&to,false,stop)?; }
            else if let Err(e) = exclusive(&from,&to) {
                if e.kind() != io::ErrorKind::CrossesDevices { return Err(e); }
                duplicate(&from,&to,true,stop)?;
            }
        }
        Ok(to.display().to_string())
    }
}

fn denied<T>() -> io::Result<T> { Err(io::ErrorKind::PermissionDenied.into()) }

#[cfg(unix)]
fn external(path: &Path) -> Option<&Path> {
    use std::os::unix::fs::MetadataExt;
    let bases: &[&str] = if cfg!(target_os="macos") { &["/Volumes"] } else { &["/media","/run/media","/mnt"] };
    let base = bases.iter().map(Path::new).find(|b| path.starts_with(b))?;
    path.parent()?.ancestors().take_while(|p| *p != base).find(|p| {
        p.metadata().is_ok_and(|m| p.parent().is_some_and(|up| up.metadata().is_ok_and(|u| u.dev() != m.dev())))
    })
}

#[cfg(windows)]
fn external(path: &Path) -> Option<&Path> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" { fn GetDriveTypeW(root: *const u16) -> u32; }
    let root = path.ancestors().last()?;
    let wide: Vec<_> = root.as_os_str().encode_wide().chain([0]).collect();
    (unsafe { GetDriveTypeW(wide.as_ptr()) } == 2).then_some(root)
}

fn allowed(path: &Path, home: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if path.ancestors().take_while(|p| *p != home).any(|p| p.symlink_metadata().is_ok_and(|m| m.file_attributes() & (2|4|1024) != 0)) { return denied(); }
    }
    let Some(root) = path.starts_with(home).then_some(home).or_else(|| external(path)) else { return denied() };
    let rest = path.strip_prefix(root).unwrap();
    if path == root || files::hidden(rest) { return denied(); }
    for c in rest.components() {
        let name = c.as_os_str().to_string_lossy().to_lowercase();
        if name.contains(':') || name.ends_with([' ','.']) || name.starts_with('$') ||
            matches!(name.as_str(),"library"|"appdata"|"applications"|"system"|"windows"|"program files"|"program files (x86)"|"programdata"|"system volume information"|"etc"|"bin"|"usr"|"var"|"private"|"sbin"|"boot"|"dev"|"proc"|"sys"|"ntuser.dat") { return denied(); }
    }
    Ok(())
}

// Never fall back to rename() on Unix. A new arrival must win even after our check.
#[cfg(unix)]
fn exclusive(from: &Path,to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let (a,b) = (CString::new(from.as_os_str().as_bytes())?,CString::new(to.as_os_str().as_bytes())?);
    #[cfg(target_os="macos")]
    let rc = unsafe { libc::renamex_np(a.as_ptr(),b.as_ptr(),libc::RENAME_EXCL) };
    #[cfg(target_os="linux")]
    let rc = {
        extern "C" { fn renameat2(fd: i32,a: *const std::ffi::c_char, other: i32,b: *const std::ffi::c_char, flags: u32) -> i32; }
        unsafe { renameat2(-100,a.as_ptr(),-100,b.as_ptr(),1) }
    };
    if rc == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(windows)]
fn exclusive(from: &Path,to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" { fn MoveFileExW(a: *const u16,b: *const u16, flags: u32) -> i32; }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    if unsafe { MoveFileExW(wide(from).as_ptr(),wide(to).as_ptr(),0) } != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

fn duplicate(from: &Path,to: &Path,take: bool,stop: &dyn Fn() -> bool) -> io::Result<()> {
    if !from.is_file() { return denied(); }
    let mut src = File::open(from)?;
    let mut options = File::options();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options,0o600);
    let mut dest = options.write(true).create_new(true).open(to)?;
    let mut buf = [0;65536];
    loop {
        if stop() { return denied(); }
        let n = src.read(&mut buf)?;
        if n == 0 { break; }
        io::Write::write_all(&mut dest,&buf[..n])?;
    }
    dest.sync_all()?;
    let changed = (src.metadata()?.modified()?,dest.metadata()?.modified()?);
    let (mut a,mut b) = (File::open(from)?,File::open(to)?);
    let mut other = [0;65536];
    loop {
        if stop() { return denied(); }
        let n = a.read(&mut buf)?;
        if n == 0 { break; }
        b.read_exact(&mut other[..n])?;
        if buf[..n] != other[..n] { return denied(); }
    }
    if b.read(&mut other)? != 0 || stop() { return denied(); }
    if !same_file(&src,from)? || !same_file(&dest,to)? || changed != (src.metadata()?.modified()?,dest.metadata()?.modified()?) { return denied(); }
    if take {
        fs::remove_file(from)?;
    }
    Ok(())
}

pub fn run(line: &str, home: &Path, stop: &dyn Fn() -> bool) -> Result<Ran> {
    let action = Action::parse(line.strip_prefix("files ").ok_or("Unsupported command.")?)?;
    let out = action.apply(home,stop).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => "That name already exists. Nothing was overwritten.",
        io::ErrorKind::NotFound => "The file or its folder is missing.",
        _ => "Could not safely finish that file operation. Check the destination before retrying.",
    })?;
    Ok(Ran { out:out.into_bytes(),code:Some(0),..Default::default() })
}

#[cfg(unix)]
fn same_file(open: &File,path: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let (a,b) = (open.metadata()?,path.symlink_metadata()?);
    Ok((a.dev(),a.ino()) == (b.dev(),b.ino()))
}

#[cfg(windows)]
fn same_file(open: &File,path: &Path) -> io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    extern "system" { fn GetFileInformationByHandle(h: *mut std::ffi::c_void, info: *mut u32) -> i32; }
    let id = |f: &File| {
        let mut info = [0u32;13];
        if unsafe { GetFileInformationByHandle(f.as_raw_handle(), info.as_mut_ptr()) } == 0 { return Err(io::Error::last_os_error()); }
        Ok((info[7],info[11],info[12]))
    };
    Ok(!path.is_symlink() && id(open)? == id(&File::open(path)?)?)
}

#[test]
fn typed_files_stay_inside_and_never_replace() {
    let tmp = std::env::temp_dir().join(format!("file-steps-{}",std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let home = tmp.join("home");
    fs::create_dir(&home).unwrap();
    let step = |s: &str| run(&format!("files {s}"), &home, &|| false);
    step(r#"{"folder":"~/Notes"}"#).unwrap();
    fs::write(home.join("draft.txt"),"one").unwrap();
    step(r#"{"copy":["draft.txt","Notes/report.txt"]}"#).unwrap();
    step(r#"{"rename":["draft.txt","final.txt"]}"#).unwrap();
    step(r#"{"move":["final.txt","Notes/final.txt"]}"#).unwrap();
    assert!(String::from_utf8(step(r#"{"find":["~","report.txt"]}"#).unwrap().out).unwrap().contains("report.txt"));
    fs::write(home.join("Notes/report.txt"),"two").unwrap();
    for op in [r#"{"copy":["Notes/final.txt","Notes/report.txt"]}"#,r#"{"move":["Notes/final.txt","Notes/report.txt"]}"#,r#"{"folder":"../bad"}"#,r#"{"folder":"~/.config"}"#,r#"{"folder":"~/Library"}"#,r#"{"delete":"Notes"}"#] { assert!(step(op).is_err()); }
    assert_eq!(fs::read(home.join("Notes/report.txt")).unwrap(),b"two");
    #[cfg(unix)] {
        std::os::unix::fs::symlink(&tmp,home.join("alias")).unwrap();
        assert!(step(r#"{"folder":"alias/bad"}"#).is_err());
        assert!(!tmp.join("bad").exists());
    }
    let from = home.join("Notes/final.txt");
    let to = home.join("other.txt");
    let tamper = || { if to.metadata().is_ok_and(|m| m.len() > 0) { fs::write(&to,"bad").unwrap(); } false };
    assert!(duplicate(&from,&to,true,&tamper).is_err());
    assert_eq!(fs::read(&from).unwrap(),b"one");
    duplicate(&from,&home.join("saved.txt"),true,&|| false).unwrap();
    assert!(!from.exists());
    assert_eq!(fs::read(home.join("saved.txt")).unwrap(),b"one");
    fs::remove_dir_all(tmp).unwrap();
}
