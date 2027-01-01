pub(crate) mod undo;
use super::{command::Ran, files, Result};
use crate::engine::shell::Plan;
use std::{fs::{self, File}, io::{self, Read}, path::{Path,PathBuf}, time::Duration};

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Folder(String), Move(String, String), Rename(String, String), Copy(String, String), Trash(String), Find(Search),
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
pub enum Search {
    Plain(String, String),
    Ordered { folder: String, query: String, kind: String, order: String, limit: usize },
}

/// "C:\\Users\\sam\\Notes" the way that all systems write it here: "~/Notes".
fn short(path: &str, home: &str) -> String {
    let (path, home) = (path.replace('\\', "/"), home.replace('\\', "/"));
    match path.get(..home.len()) {
        Some(start) if !home.is_empty() && start.eq_ignore_ascii_case(&home) && matches!(path.as_bytes().get(home.len()), None | Some(b'/')) => format!("~{}", &path[home.len()..]),
        _ => path,
    }
}

/// A file step that does something and is done once it reports so. What a search found is still to be read.
pub fn changes(line: &str) -> bool { line.strip_prefix("files ").is_some_and(|l| Action::parse(l.trim()).is_ok_and(|a| !matches!(a, Action::Find(..)))) }

impl Action {
    pub fn parse(s: &str) -> Result<Self> {
        let mut action: Self = serde_json::from_str(s).map_err(|_| "Give one file operation and its paths.")?;
        if cfg!(windows) { action.each(&|p| *p = short(p, &std::env::var("USERPROFILE").unwrap_or_default())); }
        let (a,b) = action.args();
        // "The biggest file in here" has no name to look for.
        let b = if matches!(&action, Self::Find(Search::Ordered { query, .. }) if query.is_empty()) { None } else { b };
        if [a,b.unwrap_or(a)].iter().any(|s| s.is_empty() || s.chars().any(char::is_control) || s.contains(['*','?','[','\\']) || s.starts_with("//")) {
            return Err("Give plain names without wildcards.".into());
        }
        Ok(action)
    }

    fn each(&mut self, f: &dyn Fn(&mut String)) {
        match self {
            Self::Folder(a) | Self::Trash(a) => f(a),
            Self::Move(a,b) | Self::Rename(a,b) | Self::Copy(a,b) => { f(a); f(b); }
            Self::Find(Search::Plain(a,_) | Search::Ordered { folder: a, .. }) => f(a),
        }
    }

    fn args(&self) -> (&str,Option<&str>) {
        match self {
            Self::Folder(a) | Self::Trash(a) => (a,None),
            Self::Move(a,b) | Self::Rename(a,b) | Self::Copy(a,b) | Self::Find(Search::Plain(a,b) | Search::Ordered { folder: a, query: b, .. }) => (a,Some(b)),
        }
    }

    /// What it does, with the names: those tell which part of a request it was for.
    pub fn called(&self) -> String {
        match self {
            Self::Folder(a) => format!("Make the folder {a}"),
            Self::Move(a,b) => format!("Move {a} to {b}"),
            Self::Rename(a,b) => format!("Rename {a} to {b}"),
            Self::Copy(a,b) => format!("Copy {a} to {b}"),
            Self::Trash(a) => format!("Move {a} to the trash"),
            Self::Find(Search::Plain(a,b) | Search::Ordered { folder: a, query: b, .. }) => format!("Find files {b} in {a}"),
        }
    }

    pub fn plan(&self) -> Plan {
        let (a,b) = self.args();
        let mut p = Plan::default();
        p.programs.push("files".into());
        p.places.push(a.into());
        p.moves = matches!(self, Self::Move(..) | Self::Rename(..));
        p.trashes = matches!(self, Self::Trash(..));
        p.reads = p.moves || matches!(self, Self::Copy(..));
        if !matches!(self, Self::Find(..) | Self::Trash(..)) { p.targets.push(b.unwrap_or(a).into()); }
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
        if let Self::Find(search) = self {
            let root = from.canonicalize()?;
            if root != home { allowed(&root,&home)?; }
            let (want, limit) = match search {
                Search::Plain(_, query) => (files::want(query), 20),
                Search::Ordered { query, kind, order, limit, .. } => {
                    if !matches!(order.as_str(), "latest" | "newest" | "oldest" | "biggest") || !(1..=50).contains(limit) { return denied(); }
                    let kind = if kind == "any" { "" } else { kind };
                    (files::want(&format!("{order} {kind} {query}")), *limit)
                }
            };
            let want = want.ok_or(io::ErrorKind::InvalidInput)?;
            let all = if home == root && super::folder_path("Home").as_deref() == Some(&home) {
                #[cfg(target_os = "macos")]
                let found = super::mac::files::names(&want, stop);
                #[cfg(not(target_os = "macos"))]
                let found = files::by_hand(&want, stop);
                found
            } else {
                files::walk_if(&[root.clone()], &want, 8, Duration::from_millis(1500), stop, &|p| !p.is_symlink() && allowed(p,&home).is_ok())
            };
            let hits = files::rank(&want,all,&home,files::now()).into_iter().filter_map(|f| {
                if f.path.ancestors().take_while(|p| *p != root).any(Path::is_symlink) { return None; }
                let p = f.path.canonicalize().ok()?;
                if !p.starts_with(&root) { return None; }
                allowed(&p,&home).ok()?;
                Some(p.display().to_string())
            }).take(limit).collect::<Vec<_>>();
            return Ok(if hits.is_empty() { "No matches found in the search.".into() } else { hits.join("\n") });
        }
        if matches!(self, Self::Trash(_)) {
            if from.is_symlink() { return denied(); }
            let from = from.canonicalize()?;
            allowed(&from,&home)?;
            let history = undo::History::load(&home,false)?;
            if stop() { return denied(); }
            let dest = undo::trash_to(&from,&home)?;
            if let Some(mut history) = history {
                history.note_trash(&home,&dest,from,stop)
                    .map_err(|_| io::Error::other(undo::UNSAVED))?;
            }
            return Ok(dest.display().to_string());
        }
        let dest = path(b.unwrap_or(a))?;
        let parent = dest.parent().ok_or(io::ErrorKind::InvalidInput)?.canonicalize()?;
        let to = parent.join(dest.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        allowed(&to,&home)?;
        if to.try_exists()? || to.is_symlink() { return Err(io::ErrorKind::AlreadyExists.into()); }
        let history = undo::History::load(&home,false)?;
        if stop() { return denied(); }
        let mut old = None;
        if matches!(self,Self::Folder(_)) {
            fs::create_dir(&to)?;
        } else {
            if from.is_symlink() { return denied(); }
            let from = from.canonicalize()?;
            allowed(&from,&home)?;
            if matches!(self,Self::Rename(..)) && from.parent() != Some(&parent) { return denied(); }
            let transfer = |take| if from.is_dir() { tree(&from,&to,&home,take,stop) } else { duplicate(&from,&to,take,stop) };
            if matches!(self,Self::Copy(..)) { transfer(false)?; }
            else {
                if let Err(e) = exclusive(&from,&to) {
                    if e.kind() != io::ErrorKind::CrossesDevices { return Err(e); }
                    transfer(true)?;
                }
                old = Some(from);
            }
        }
        if let Some(mut history) = history {
            history.note(&home,&to,old,matches!(self,Self::Folder(_)),stop)
                .map_err(|_| io::Error::other(undo::UNSAVED))?;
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

pub(crate) fn allowed(path: &Path, home: &Path) -> io::Result<()> {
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
    #[cfg(target_os = "android")]
    let rc = unsafe { libc::syscall(libc::SYS_renameat2, -100, a.as_ptr(), -100, b.as_ptr(), 1) };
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
    compare(&src,&dest,from,to,take,stop)
}

fn compare(src: &File,dest: &File,from: &Path,to: &Path,take: bool,stop: &dyn Fn() -> bool) -> io::Result<()> {
    let mut buf = [0;65536];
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
    if !same_file(src,from)? || !same_file(dest,to)? || changed != (src.metadata()?.modified()?,dest.metadata()?.modified()?) { return denied(); }
    if take {
        fs::remove_file(from)?;
    }
    Ok(())
}

// A flat list keeps even a deep tree off the stack. Parents come before children.
fn inventory(root: &Path, home: &Path, stop: &dyn Fn() -> bool) -> io::Result<Vec<(PathBuf,bool)>> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    #[cfg(unix)]
    let device = root.symlink_metadata()?.dev();
    let mut pending = vec![PathBuf::new()];
    let mut all = vec![];
    while let Some(rel) = pending.pop() {
        if stop() { return denied(); }
        let path = root.join(&rel);
        let dir = checked(&path,home)?;
        #[cfg(unix)]
        if path.symlink_metadata()?.dev() != device { return denied(); }
        if dir {
            for entry in fs::read_dir(&path)? {
                if stop() { return denied(); }
                pending.push(rel.join(entry?.file_name()));
            }
        }
        all.push((rel,dir));
    }
    all.sort_unstable();
    Ok(all)
}

pub(crate) fn checked(path: &Path,home: &Path) -> io::Result<bool> {
    allowed(path,home)?;
    let m = path.symlink_metadata()?;
    if !(m.is_dir() || m.is_file()) || path.canonicalize()? != path { return denied(); }
    Ok(m.is_dir())
}

const PARTIAL: &str = "The source was left intact. The destination may contain a partial copy.";
const CLEANUP: &str = "The whole folder was verified at the destination. Cleanup stopped. Some originals remain at the source.";

fn tree(from: &Path,to: &Path,home: &Path,take: bool,stop: &dyn Fn() -> bool) -> io::Result<()> {
    if to.starts_with(from) { return denied(); }
    let all = inventory(from,home,stop)?;
    for (rel,_) in &all { allowed(&to.join(rel),home)?; }
    if stop() || !checked(from,home)? || to.parent().is_none_or(|p| p.canonicalize().ok().as_deref() != Some(p)) { return denied(); }
    fs::create_dir(to)?;
    let mut removing = false;
    let result = (|| -> io::Result<()> {
        for (rel,dir) in all.iter().skip(1) {
            let (a,b) = (from.join(rel),to.join(rel));
            if stop() || checked(&a,home)? != *dir || !checked(b.parent().unwrap(),home)? { return denied(); }
            if *dir { fs::create_dir(&b)?; } else { duplicate(&a,&b,false,stop)?; }
        }
        if inventory(from,home,stop)? != all || inventory(to,home,stop)? != all { return denied(); }
        let verify = |rel: &Path,dir: bool,remove: bool| {
            let (a,b) = (from.join(rel),to.join(rel));
            if stop() || checked(&a,home)? != dir || checked(&b,home)? != dir { return denied(); }
            if !dir { compare(&File::open(&a)?,&File::open(&b)?,&a,&b,remove,stop)?; }
            else if remove { fs::remove_dir(a)?; }
            Ok(())
        };
        for (rel,dir) in &all { verify(rel,*dir,false)?; }
        if take {
            if stop() { return denied(); }
            removing = true;
            // Recheck each pair at removal. Never recursively delete a new arrival.
            for (rel,dir) in all.iter().rev() { verify(rel,*dir,true)?; }
        }
        Ok(())
    })();
    result.map_err(|_| io::Error::other(if removing { CLEANUP } else { PARTIAL }))
}

pub fn run(line: &str, home: &Path, stop: &dyn Fn() -> bool) -> Result<Ran> {
    let action = Action::parse(line.strip_prefix("files ").ok_or("Unsupported command.")?)?;
    let out = if matches!(action, Action::Find(_)) {
        let root = home.to_owned();
        files::bounded(stop, move |stop| action.apply(&root, stop)).ok_or("File search timed out.")?
    } else { action.apply(home, stop) }.map_err(|e| match e.kind() {
        io::ErrorKind::Other if e.to_string() == undo::UNSAVED => undo::UNSAVED,
        io::ErrorKind::Other if e.to_string() == PARTIAL => PARTIAL,
        io::ErrorKind::Other if e.to_string() == CLEANUP => CLEANUP,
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
    fs::write(home.join("Notes/report2.txt"),"a larger report").unwrap();
    let found = step(r#"{"find":{"folder":"~","query":"report","kind":"txt","order":"biggest","limit":1}}"#).unwrap();
    assert!(String::from_utf8(found.out).unwrap().ends_with("report2.txt"));
    fs::write(home.join("Notes/data.bin"), [0; 100]).unwrap();
    let found = step(r#"{"find":{"folder":"~/Notes","query":"","kind":"any","order":"biggest","limit":1}}"#).unwrap();
    assert!(String::from_utf8(found.out).unwrap().ends_with("data.bin"));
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

#[test]
fn folders_copy_and_move_only_after_every_file_matches() {
    let tmp = std::env::temp_dir().join(format!("folder-steps-{}",std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let home = tmp.canonicalize().unwrap();
    let src = home.join("Draft");
    fs::create_dir_all(src.join("Parts/Empty")).unwrap();
    fs::write(src.join("one"),"first").unwrap();
    fs::write(src.join("Parts/two"),"second").unwrap();
    let copy = |to: &str| Action::Copy("Draft".into(),to.into()).apply(&home,&|| false);
    assert!(copy("Draft/inside").is_err());
    copy("Saved").unwrap();
    assert!(home.join("Saved/Parts/Empty").is_dir());
    assert!(copy("Saved").is_err());
    #[cfg(unix)] {
        std::os::unix::fs::symlink(home.join("Saved"),src.join("alias")).unwrap();
        assert!(copy("Escape").is_err());
        assert!(!home.join("Escape").exists());
        fs::remove_file(src.join("alias")).unwrap();
    }
    let dest = home.join("Interrupted");
    let stopped = tree(&src,&dest,&home,true,&|| dest.join("one").exists()).unwrap_err();
    assert!(stopped.to_string().contains("source"));
    let dest = home.join("Changed");
    let tamper = || {
        if dest.join("Parts/two").exists() && dest.join("one").exists() { fs::write(dest.join("one"),"other").unwrap(); }
        false
    };
    assert!(tree(&src,&dest,&home,true,&tamper).is_err());
    assert_eq!(fs::read(src.join("one")).unwrap(),b"first");
    assert_eq!(fs::read(src.join("Parts/two")).unwrap(),b"second");
    let saved = home.join("Saved");
    let half = home.join("Half");
    let stopped = tree(&saved,&half,&home,true,&|| !saved.join("one").exists()).unwrap_err();
    assert_eq!(stopped.to_string(),CLEANUP);
    assert_eq!(fs::read(half.join("one")).unwrap(),b"first");
    assert_eq!(fs::read(saved.join("Parts/two")).unwrap(),b"second");
    let dest = home.join("Moved");
    tree(&src,&dest,&home,true,&|| false).unwrap();
    assert!(!src.exists() && dest.join("Parts/Empty").is_dir());
    assert_eq!(fs::read(dest.join("Parts/two")).unwrap(),b"second");
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn file_undo_is_opt_in() {
    let home = std::env::temp_dir().join(format!("undo-opt-{}",std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let setting = home.join(".file-undo");
    run(r#"files {"folder":"First"}"#,&home,&|| false).unwrap();
    assert!(!setting.exists());
    fs::write(&setting,"on\n").unwrap();
    run(r#"files {"folder":"Second"}"#,&home,&|| false).unwrap();
    let saved = fs::read_to_string(&setting).unwrap();
    fs::remove_dir_all(home).unwrap();
    assert!(saved.contains("Second") && !saved.contains("First"));
}

#[test]
fn a_file_step_is_called_by_what_it_does() {
    let called = |l: &str| Action::parse(l).unwrap().called();
    assert_eq!(called(r#"{"folder":"~/Desktop/Trips/Paris"}"#), "Make the folder ~/Desktop/Trips/Paris");
    assert_eq!(called(r#"{"move":["~/a.txt","~/Notes/a.txt"]}"#), "Move ~/a.txt to ~/Notes/a.txt");
    assert!(changes(r#"files {"folder":"~/Trips"}"#) && !changes(r#"files {"find":["~","trips"]}"#) && !changes("ls ~") && !changes("files nonsense"));
}

#[test]
fn a_path_of_windows_is_one_in_the_home_folder() {
    let short = |p| short(p, r"C:\Users\sam");
    for (p, is) in [(r"C:\Users\sam\Desktop\Trips", "~/Desktop/Trips"), (r"c:\users\Sam", "~"), (r"C:\Users\samuel\a", "C:/Users/samuel/a"), ("~/Desktop", "~/Desktop"), (r"D:\a", "D:/a")] { assert_eq!(short(p), is); }
}
