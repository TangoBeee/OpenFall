use super::*;
use crate::engine::session::{Gate, review_detail, visible};
use std::{io::{Seek,Write}, time::SystemTime};
use serde::{Deserialize,Serialize};

pub(super) const UNSAVED: &str = "The file operation finished, but I couldn't save it for undo.";
const DAY: u64 = 24*60*60;
const OFF: &str = "File undo is off. Say “turn on file undo” for future file changes. I can't restore text fields this way.";
const EMPTY: &str = "There are no recent file changes to undo. I can't restore text fields this way.";
const CHANGED: &str = "The file or folder changed, its old place is taken, or the path isn't safe. Nothing was moved.";

#[derive(Serialize,Deserialize,PartialEq)]
struct Act {
    when: u64,
    old: Option<PathBuf>,
    path: PathBuf,
    entries: Vec<Entry>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    trashed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

fn current_task() -> Option<String> {
    std::env::var("OPENFALL_TASK").ok().filter(|s| !s.is_empty())
}

/// Only the kind of act and plain file name; never user words or file contents.
fn act_label(old: Option<&Path>, path: &Path, folder: bool, trashed: bool) -> Option<String> {
    let verb = if trashed { "trash" }
        else if folder { "make folder" }
        else if old.is_none() { "copy" }
        else if old.and_then(Path::parent) == path.parent() { "rename" }
        else { "move" };
    let target = if trashed { old.unwrap_or(path) } else { path };
    let name: String = target.file_name()?.to_string_lossy().chars().filter(|c| !c.is_control()).take(80).collect();
    let name = name.trim();
    Some(if name.is_empty() { verb.into() } else { format!("{verb} {name}") })
}

/// Pick the indices of acts belonging to the meant task, and its name when unclear.
fn select_acts(acts: &[Act], task: Option<&str>) -> Option<(Vec<usize>, Option<String>)> {
    if acts.is_empty() { return None; }
    if let Some(tid) = task {
        let own: Vec<usize> = acts.iter().enumerate().filter(|(_, a)| a.task.as_deref() == Some(tid)).map(|(i, _)| i).collect();
        if !own.is_empty() { return Some((own, None)); }
    }
    let newest = acts.last()?;
    let target = newest.task.as_deref();
    let indices: Vec<usize> = acts.iter().enumerate().filter(|(_, a)| a.task.as_deref() == target).map(|(i, _)| i).collect();
    let multiple = indices.len() < acts.len();
    let mismatch = task.is_some() && target != task;
    let unclear = (multiple || mismatch).then(|| {
        newest.label.clone().unwrap_or_else(|| {
            newest.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "latest file change".into())
        })
    });
    Some((indices, unclear))
}

#[derive(Serialize,Deserialize,PartialEq)]
struct Entry {
    name: PathBuf,
    size: Option<u64>,
    modified: SystemTime,
    created: Option<SystemTime>,
}

fn checked_in_trash(path: &Path, trash_dir: &Path) -> io::Result<bool> {
    if !path.starts_with(trash_dir) || path == trash_dir { return denied(); }
    let m = path.symlink_metadata()?;
    if !(m.is_dir() || m.is_file()) || path.canonicalize()? != path { return denied(); }
    Ok(m.is_dir())
}

fn inventory_in_trash(root: &Path, trash_dir: &Path, stop: &dyn Fn() -> bool) -> io::Result<Vec<(PathBuf,bool)>> {
    let mut pending = vec![PathBuf::new()];
    let mut all = vec![];
    while let Some(rel) = pending.pop() {
        if stop() { return denied(); }
        let path = root.join(&rel);
        let dir = checked_in_trash(&path, trash_dir)?;
        if dir {
            for entry in fs::read_dir(&path)? {
                if stop() { return denied(); }
                pending.push(rel.join(entry?.file_name()));
            }
        }
        all.push((rel, dir));
    }
    all.sort_unstable();
    Ok(all)
}

#[cfg(any(test, target_os = "linux"))]
fn xdg_trash_root(home: &Path) -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.starts_with(home))
        .unwrap_or_else(|| home.join(".local/share"));
    Ok(base.join("Trash"))
}

#[cfg(any(test, windows))]
fn windows_recycle_meta(path: &Path) -> Option<PathBuf> {
    let s = path.to_str()?;
    let (dir, name) = s.rsplit_once(['\\', '/'])?;
    let sep = s.as_bytes()[dir.len()] as char;
    let (up, sid) = dir.rsplit_once(['\\', '/'])?;
    let (_, bin) = up.rsplit_once(['\\', '/'])?;
    if !bin.eq_ignore_ascii_case("$Recycle.Bin") || !sid.starts_with("S-") { return None; }
    let rest = name.strip_prefix("$R").or_else(|| name.strip_prefix("$r"))?;
    Some(PathBuf::from(format!("{dir}{sep}$I{rest}")))
}

fn trash_dir_for(path: &Path, home: &Path) -> io::Result<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let _ = path;
        return Ok(home.join(".Trash"));
    }
    #[cfg(target_os = "linux")]
    {
        #[cfg(test)]
        if home.join(".Trash").is_dir() && path.starts_with(home.join(".Trash")) {
            return Ok(home.join(".Trash"));
        }
        let _ = path;
        return Ok(xdg_trash_root(home)?.join("files"));
    }
    #[cfg(windows)]
    {
        #[cfg(test)]
        if home.join(".Trash").is_dir() && path.starts_with(home.join(".Trash")) {
            return Ok(home.join(".Trash"));
        }
        let _ = home;
        if windows_recycle_meta(path).is_some() {
            return path.parent().map(Path::to_path_buf).ok_or_else(|| io::Error::from(io::ErrorKind::PermissionDenied));
        }
        return denied();
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = (path, home);
        denied()
    }
}

fn cleanup_trash_meta(path: &Path, trashed: bool) {
    let _ = path;
    if !trashed { return; }
    #[cfg(any(test, target_os = "linux"))]
    if let Some(files_dir) = path.parent().filter(|p| p.file_name() == Some(std::ffi::OsStr::new("files"))) {
        if let (Some(root), Some(name)) = (files_dir.parent(), path.file_name().and_then(|n| n.to_str())) {
            let _ = fs::remove_file(root.join("info").join(format!("{name}.trashinfo")));
        }
    }
    #[cfg(windows)]
    if let Some(meta) = windows_recycle_meta(path) {
        let _ = fs::remove_file(meta);
    }
}

fn snapshot(path: &Path,home: &Path,in_trash: bool,stop: &dyn Fn() -> bool) -> io::Result<Vec<Entry>> {
    let all = if in_trash {
        let bin = trash_dir_for(path, home)?;
        if bin.canonicalize()? != bin { return denied(); }
        if checked_in_trash(path, &bin)? { inventory_in_trash(path, &bin, stop)? } else { vec![(PathBuf::new(),false)] }
    } else if checked(path,home)? { inventory(path,home,stop)? } else { vec![(PathBuf::new(),false)] };
    all.into_iter().map(|(name,dir)| {
        if stop() { return denied(); }
        let p = if name.as_os_str().is_empty() { path.to_owned() } else { path.join(&name) };
        let m = p.symlink_metadata()?;
        if m.is_dir() != dir || m.is_file() == dir { return denied(); }
        Ok(Entry { name, size: (!dir).then(|| m.len()), modified:m.modified()?, created:m.created().ok() })
    }).collect()
}

pub(crate) struct History { file: File, acts: Vec<Act> }

impl History {
    // The first line is the switch. Removing the file also forgets everything.
    pub(super) fn open(_home: &Path,create: bool) -> io::Result<Option<File>> {
        #[cfg(test)]
        let path = _home.join(".file-undo");
        #[cfg(not(test))]
        let path = {
            let Some(dir) = crate::providers::config_dir() else {
                return if create { denied() } else { Ok(None) };
            };
            if create {
                let mut builder = fs::DirBuilder::new();
                #[cfg(unix)]
                std::os::unix::fs::DirBuilderExt::mode(&mut builder,0o700);
                builder.recursive(true).create(&dir)?;
            }
            if dir.is_symlink() { return denied(); }
            dir.join("file-undo")
        };
        let mut options = File::options();
        options.read(true).write(true).create(create);
        #[cfg(unix)] {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        #[cfg(windows)] {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0).custom_flags(0x00200000);
        }
        let file = match options.open(path) {
            Err(e) if !create && e.kind() == io::ErrorKind::NotFound => return Ok(None),
            other => other?,
        };
        let m = file.metadata()?;
        if !m.is_file() { return denied(); }
        #[cfg(unix)] {
            use std::os::{fd::AsRawFd,unix::fs::{MetadataExt,PermissionsExt}};
            if m.nlink() != 1 || m.uid() != unsafe { libc::geteuid() } { return denied(); }
            if unsafe { libc::flock(file.as_raw_fd(),libc::LOCK_EX) } != 0 { return denied(); }
            if m.mode() & 0o777 != 0o600 { file.set_permissions(fs::Permissions::from_mode(0o600))?; }
        }
        if !create && file.metadata()?.len() == 0 { return Ok(None); }
        Ok(Some(file))
    }

    pub(crate) fn load(home: &Path,create: bool) -> io::Result<Option<Self>> {
        let Some(mut file) = Self::open(home,create)? else { return Ok(None) };
        let mut data = String::new();
        file.read_to_string(&mut data)?;
        let (switch,body) = data.split_once('\n').unwrap_or((&data,""));
        if switch.trim() != "on" && !create { return Ok(None); }
        let mut acts: Vec<Act> = if switch.trim() == "on" && !body.trim().is_empty() { serde_json::from_str(body)? } else { vec![] };
        let now = files::now();
        let count = acts.len();
        acts.retain(|a| now.checked_sub(a.when).is_some_and(|age| age < DAY));
        let mut scrubbed = false;
        for a in &mut acts {
            let folder = !a.trashed && a.old.is_none() && a.entries.len() == 1 && a.entries[0].size.is_none();
            let clean = act_label(a.old.as_deref(), &a.path, folder, a.trashed);
            if a.label != clean { a.label = clean; scrubbed = true; }
        }
        let mut h = Self { file, acts };
        if count != h.acts.len() || scrubbed || create { h.save()?; }
        Ok(Some(h))
    }

    fn save(&mut self) -> io::Result<()> {
        let excess = self.acts.len().saturating_sub(50);
        self.acts.drain(..excess);
        let body = serde_json::to_vec(&self.acts)?;
        self.file.rewind()?;
        self.file.set_len(0)?;
        self.file.write_all(b"on\n")?;
        self.file.write_all(&body)?;
        self.file.sync_all()
    }

    pub(super) fn note_for(&mut self,home: &Path,path: &Path,old: Option<PathBuf>,folder: bool,trashed: bool,task: Option<String>,stop: &dyn Fn() -> bool) -> io::Result<()> {
        if crate::agent::is_private() { return Ok(()); }
        let entries = snapshot(path,home,trashed,stop)?;
        if folder && (entries.len() != 1 || entries[0].size.is_some()) { return denied(); }
        let label = act_label(old.as_deref(), path, folder, trashed);
        self.acts.push(Act { when:files::now(), old, path:path.into(), entries, trashed, task, label });
        self.save()
    }

    pub(crate) fn note(&mut self,home: &Path,path: &Path,old: Option<PathBuf>,folder: bool,stop: &dyn Fn() -> bool) -> io::Result<()> {
        self.note_for(home,path,old,folder,false,current_task(),stop)
    }

    pub(super) fn note_trash(&mut self,home: &Path,path: &Path,old: PathBuf,stop: &dyn Fn() -> bool) -> io::Result<()> {
        self.note_for(home,path,Some(old),false,true,current_task(),stop)
    }
}

impl Act {
    fn intact(&self,home: &Path,gate: &dyn Gate) -> bool {
        let safe = |p: &Path| {
            p.is_absolute() && !p.components().any(|c| matches!(c,std::path::Component::ParentDir))
                && p.to_str().is_some_and(|s| !s.chars().any(char::is_control))
                && allowed(p,home).is_ok()
                && p.parent().is_some_and(|d| d.canonicalize().as_deref().ok() == Some(d))
        };
        if self.trashed {
            let Ok(bin) = trash_dir_for(&self.path, home) else { return false; };
            if bin.canonicalize().ok().as_deref() != Some(bin.as_path()) || self.path.parent() != Some(bin.as_path()) { return false; }
        } else if !safe(&self.path) { return false; }
        if let Some(old) = &self.old {
            if !safe(old) || !old.symlink_metadata().is_err_and(|e| e.kind() == io::ErrorKind::NotFound) { return false; }
        } else if self.trashed { return false; }
        let stop = || gate.check().is_err() || gate.waiting();
        snapshot(&self.path,home,self.trashed,&stop).is_ok_and(|entries| entries == self.entries &&
            self.old.as_ref().is_none_or(|old| entries.iter().all(|e| allowed(&old.join(&e.name),home).is_ok())))
    }
}

#[cfg(any(test, target_os = "linux"))]
fn encode_trash_path(path: &Path) -> String {
    let mut out = String::new();
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

#[cfg(any(test, target_os = "linux"))]
fn ensure_safe_dir(dir: &Path, home: &Path) -> io::Result<()> {
    let mut cur = home.to_path_buf();
    let rel = dir.strip_prefix(home).map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))?;
    for part in rel.components() {
        cur.push(part);
        match cur.symlink_metadata() {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return denied(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                #[cfg_attr(not(unix), allow(unused_mut))]
                let mut b = fs::DirBuilder::new();
                #[cfg(unix)]
                std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
                b.create(&cur)?;
            }
            Err(e) => return Err(e),
        }
    }
    if dir.canonicalize()? != dir { return denied(); }
    Ok(())
}

#[cfg(any(test, target_os = "linux"))]
fn linux_trash_to(path: &Path, home: &Path) -> io::Result<PathBuf> {
    let root = xdg_trash_root(home)?;
    let files = root.join("files");
    let info = root.join("info");
    ensure_safe_dir(&files, home)?;
    ensure_safe_dir(&info, home)?;
    let base = path.file_name().and_then(|n| n.to_str()).ok_or(io::ErrorKind::InvalidInput)?;
    let stem = Path::new(base).file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let ext = Path::new(base).extension().and_then(|s| s.to_str());
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    let body = format!("[Trash Info]\nPath={}\nDeletionDate={now}\n", encode_trash_path(path));
    for n in 0..100u32 {
        let name = if n == 0 {
            base.to_owned()
        } else if let Some(e) = ext {
            format!("{stem}-{n}.{e}")
        } else {
            format!("{stem}-{n}")
        };
        let info_path = info.join(format!("{name}.trashinfo"));
        let mut opts = File::options();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let mut info_file = match opts.open(&info_path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        if info_file.write_all(body.as_bytes()).is_err() {
            let _ = fs::remove_file(&info_path);
            return denied();
        }
        let dest = files.join(&name);
        match exclusive(path, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&info_path);
                continue;
            }
            Err(e) => {
                let _ = fs::remove_file(&info_path);
                return Err(e);
            }
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(any(test, target_os = "macos"))]
pub(super) fn trash_to(path: &Path,home: &Path) -> io::Result<PathBuf> {
    let bin = home.join(".Trash");
    if bin.canonicalize()? != bin { return denied(); }
    let base = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let stem = Path::new(base).file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let ext = Path::new(base).extension().and_then(|s| s.to_str());
    for n in 0..100u32 {
        let dest = if n == 0 {
            bin.join(base)
        } else if let Some(e) = ext {
            bin.join(format!("{stem}-{n}.{e}"))
        } else {
            bin.join(format!("{stem}-{n}"))
        };
        match exclusive(path,&dest) {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(all(not(test), target_os = "linux"))]
pub(super) fn trash_to(path: &Path, home: &Path) -> io::Result<PathBuf> {
    linux_trash_to(path, home)
}

#[cfg(all(not(test), windows))]
pub(super) fn trash_to(path: &Path, _home: &Path) -> io::Result<PathBuf> {
    windows_trash_to(path)
}

#[cfg(all(not(test), not(any(target_os = "macos", target_os = "linux", windows))))]
pub(super) fn trash_to(_path: &Path,_home: &Path) -> io::Result<PathBuf> { denied() }

#[cfg(any(test,target_os="macos"))]
fn trash(path: &Path,home: &Path) -> io::Result<()> { trash_to(path,home).map(|_| ()) }

#[cfg(all(not(test),target_os="linux"))]
fn trash(path: &Path,home: &Path) -> io::Result<()> {
    match linux_trash_to(path, home) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            let status = std::process::Command::new("/usr/bin/gio").args(["trash","--"]).arg(path)
                .stderr(std::process::Stdio::null()).status()?;
            if status.success() { Ok(()) } else { denied() }
        }
        Err(e) => Err(e),
    }
}

#[cfg(any(windows, test))]
fn windows_trash_path(raw: &str) -> Option<Vec<u16>> {
    if raw.is_empty() || raw.contains('\0') { return None; }
    let plain = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        raw.to_owned()
    };
    if plain.is_empty() { return None; }
    Some(plain.encode_utf16().chain([0, 0]).collect())
}

#[cfg(all(not(test), windows))]
fn windows_trash_to(path: &Path) -> io::Result<PathBuf> {
    use std::sync::{Arc, Mutex};
    use windows_core::{implement, Ref, HRESULT, PCWSTR};
    use windows::Win32::{
        Foundation::E_ABORT,
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED},
        UI::Shell::{
            FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
            IShellItem, SHCreateItemFromParsingName, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO,
            FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, SIGDN_FILESYSPATH,
        },
    };
    const TSF_DELETE_RECYCLE_IF_POSSIBLE: u32 = 0x0080;

    #[implement(IFileOperationProgressSink)]
    struct Sink(Arc<Mutex<Option<PathBuf>>>);
    impl IFileOperationProgressSink_Impl for Sink_Impl {
        fn StartOperations(&self) -> windows::core::Result<()> { Ok(()) }
        fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> { Ok(()) }
        fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> { Ok(()) }
        fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> { Ok(()) }
        fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> { Ok(()) }
        fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> { Ok(()) }
        fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> { Ok(()) }
        fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> { Ok(()) }
        fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
            // Never delete permanently when the Recycle Bin cannot accept this item.
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE == 0 {
                return Err(E_ABORT.into());
            }
            Ok(())
        }
        fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, hr: HRESULT, created: Ref<IShellItem>) -> windows::core::Result<()> {
            if hr.is_ok() {
                if let Some(item) = created.as_ref() {
                    if let Ok(pwstr) = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) } {
                        if let Ok(s) = unsafe { pwstr.to_string() } {
                            *self.0.lock().unwrap() = Some(PathBuf::from(s));
                        }
                        unsafe { CoTaskMemFree(Some(pwstr.0 as *const _)) };
                    }
                }
            }
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> { Ok(()) }
        fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> { Ok(()) }
        fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> { Ok(()) }
        fn ResetTimer(&self) -> windows::core::Result<()> { Ok(()) }
        fn PauseTimer(&self) -> windows::core::Result<()> { Ok(()) }
        fn ResumeTimer(&self) -> windows::core::Result<()> { Ok(()) }
    }

    let raw = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let wide = windows_trash_path(raw).ok_or(io::ErrorKind::InvalidInput)?;
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let uninit = hr.is_ok();
    let res = (|| -> io::Result<PathBuf> {
        let op: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL) }.map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))?;
        let flags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING | FOFX_RECYCLEONDELETE;
        unsafe { op.SetOperationFlags(flags) }.map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))?;
        let captured = Arc::new(Mutex::new(None));
        let sink: IFileOperationProgressSink = Sink(captured.clone()).into();
        let cookie = unsafe { op.Advise(&sink) }.map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))?;
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.map_err(|_| io::Error::from(io::ErrorKind::NotFound))?;
        let perform = unsafe { op.DeleteItem(&item, None).and_then(|()| op.PerformOperations()) };
        let _ = unsafe { op.Unadvise(cookie) };
        perform.map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))?;
        if unsafe { op.GetAnyOperationsAborted() }.map(|b| b.as_bool()).unwrap_or(true) {
            return denied();
        }
        let dest = captured.lock().unwrap().take().ok_or_else(|| io::Error::from(io::ErrorKind::PermissionDenied))?;
        Ok(dest.canonicalize().unwrap_or(dest))
    })();
    if uninit { unsafe { CoUninitialize() }; }
    res
}

#[cfg(all(not(test),windows))]
fn trash(path: &Path,home: &Path) -> io::Result<()> { trash_to(path, home).map(|_| ()) }

#[cfg(all(not(test), target_os = "android"))]
fn trash(_path: &Path,_home: &Path) -> io::Result<()> { denied() }

pub(crate) fn has_recent(home: &Path) -> bool {
    home.canonicalize().ok().and_then(|h| History::load(&h,false).ok().flatten()).is_some_and(|h| !h.acts.is_empty())
}

pub(crate) enum Wish { On, Off, Forget, Undo, UndoMaybe, UndoAll, Text }

pub(crate) fn wish(text: &str) -> Option<Wish> {
    let text = text.trim();
    if text.len() > 80 || !matches!(text.as_bytes().first().map(u8::to_ascii_lowercase),Some(b't'|b'p'|b'f'|b'u'|b'e'|b'd')) { return None; }
    let mut buf = [0;80];
    let bytes = &mut buf[..text.len()];
    bytes.copy_from_slice(text.as_bytes());
    bytes.make_ascii_lowercase();
    let lower = std::str::from_utf8(bytes).ok()?.trim_end_matches(['.','!']);
    let words = lower.strip_prefix("please ").unwrap_or(lower);
    Some(match words {
        "turn on file undo" | "turn file undo on" | "enable file undo" | "file undo on" => Wish::On,
        "turn off file undo" | "turn file undo off" | "disable file undo" | "file undo off" => Wish::Off,
        "forget it" | "forget file history" => Wish::Forget,
        "undo that" => Wish::UndoMaybe,
        "undo what you did" | "put it back" | "undo the last file change" | "undo my last file change" => Wish::Undo,
        "undo all of it" | "put all of it back" | "put it all back" | "undo all file changes" | "undo all the file changes" | "undo all" => Wish::UndoAll,
        "undo what you typed" | "undo the text" | "put the text back" | "undo typing" => Wish::Text,
        _ => return None,
    })
}

impl Wish {
    pub(crate) fn run(self,home: &Path,gate: &dyn Gate,check: impl Fn() -> Result<()>) -> Result<String> {
        self.run_for(home, current_task().as_deref(), gate, check)
    }

    pub(crate) fn run_for(self,home: &Path,task: Option<&str>,gate: &dyn Gate,check: impl Fn() -> Result<()>) -> Result<String> {
        const ERROR: &str = "Couldn't access file undo history.";
        gate.settle()?;
        if gate.waiting() { return Err("Cancelled.".into()); }
        if matches!(self,Self::Text) { return Ok("File undo can't restore text fields.".into()); }
        let home = home.canonicalize().map_err(|_| ERROR)?;
        let is_undo = matches!(self,Self::Undo | Self::UndoMaybe | Self::UndoAll);
        if is_undo { check()?; }
        if matches!(self,Self::Off | Self::Forget) {
            use std::io::BufRead;
            let Some(file) = History::open(&home,false).map_err(|_| ERROR)? else { return Ok(OFF.into()) };
            let mut switch = Vec::new();
            if matches!(self,Self::Forget) {
                io::BufReader::new(&file).read_until(b'\n',&mut switch).map_err(|_| ERROR)?;
            }
            if switch.trim_ascii() == b"on" {
                History { file, acts:vec![] }.save().map_err(|_| ERROR)?;
                return Ok("Forgot the file undo history.".into());
            }
            file.set_len(0).and_then(|_| file.sync_all()).map_err(|_| ERROR)?;
            return Ok("File undo is off and its history is empty.".into());
        }
        let history = History::load(&home,matches!(self,Self::On)).map_err(|_| ERROR)?;
        let Some(h) = history else { return Ok(OFF.into()) };
        if matches!(self,Self::On) { return Ok("File undo is on for the last 50 file changes, kept for one day.".into()); }
        let Some((indices, unclear)) = select_acts(&h.acts, task) else { return Ok(EMPTY.into()) };
        if matches!(self,Self::UndoAll) {
            let count = indices.len();
            let planned: Vec<Act> = indices.iter().map(|&i| Act {
                when: h.acts[i].when,
                old: h.acts[i].old.clone(),
                path: h.acts[i].path.clone(),
                entries: h.acts[i].entries.iter().map(|e| Entry { name: e.name.clone(), size: e.size, modified: e.modified, created: e.created }).collect(),
                trashed: h.acts[i].trashed,
                task: h.acts[i].task.clone(),
                label: h.acts[i].label.clone(),
            }).collect();
            drop(h);
            if !planned.last().unwrap().intact(&home,gate) { return Ok(CHANGED.into()); }
            let mut summary = if count == 1 {
                let a = &planned[0];
                let p = visible(&a.path.to_string_lossy());
                match &a.old { Some(old) => format!("{p} → {}",visible(&old.to_string_lossy())), None => p }
            } else {
                let first = visible(&planned.last().unwrap().path.to_string_lossy());
                format!("{count} file changes (starting with {first})")
            };
            if let Some(name) = &unclear { summary = format!("{summary} [from {name}]"); }
            let detail = review_detail(summary)?;
            gate.confirm("Undo all these file changes?",&detail,&detail)?;
            check()?;
            let mut h = History::load(&home,false).map_err(|_| ERROR)?.ok_or(CHANGED)?;
            let Some((live_idx, _)) = select_acts(&h.acts, task) else { return Ok(CHANGED.into()) };
            if live_idx.len() != planned.len() || live_idx.iter().zip(&planned).any(|(&i, p)| &h.acts[i] != p) { return Ok(CHANGED.into()); }
            let mut undone = 0usize;
            for &idx in live_idx.iter().rev() {
                if !h.acts[idx].intact(&home,gate) {
                    if undone > 0 { let _ = h.save(); }
                    return Ok(if undone == 0 { CHANGED.into() } else { format!("Undid {undone} of {count} changes, then stopped: {CHANGED}") });
                }
                if let Err(e) = gate.check() {
                    if undone > 0 { let _ = h.save(); }
                    return Err(e);
                }
                if gate.waiting() {
                    if undone > 0 { let _ = h.save(); }
                    return Err("Cancelled.".into());
                }
                let step = match &h.acts[idx].old {
                    Some(old) => exclusive(&h.acts[idx].path,old).map(|()| cleanup_trash_meta(&h.acts[idx].path, h.acts[idx].trashed)).map_err(|_| "Couldn't safely move it back. Nothing more was moved."),
                    None => trash(&h.acts[idx].path,&home).map_err(|_| "Couldn't safely move it to the Trash."),
                };
                if let Err(e) = step {
                    if undone > 0 { let _ = h.save(); }
                    return Err(e.into());
                }
                h.acts.remove(idx);
                undone += 1;
            }
            h.save().map_err(|_| "Undone, but I couldn't update file undo history.")?;
            return Ok(match unclear {
                Some(name) => format!("Undid all {undone} file changes ({name})."),
                None => format!("Undid all {undone} file changes."),
            });
        }
        let idx = *indices.last().unwrap();
        let act = Act {
            when: h.acts[idx].when,
            old: h.acts[idx].old.clone(),
            path: h.acts[idx].path.clone(),
            entries: h.acts[idx].entries.iter().map(|e| Entry { name: e.name.clone(), size: e.size, modified: e.modified, created: e.created }).collect(),
            trashed: h.acts[idx].trashed,
            task: h.acts[idx].task.clone(),
            label: h.acts[idx].label.clone(),
        };
        drop(h);
        if !act.intact(&home,gate) { return Ok(CHANGED.into()); }
        let path = visible(&act.path.to_string_lossy());
        let (question,mut detail) = match &act.old {
            Some(old) if act.trashed => ("Restore this from the Trash?",format!("{path} → {}",visible(&old.to_string_lossy()))),
            Some(old) => ("Move this back to its old location?",format!("{path} → {}",visible(&old.to_string_lossy()))),
            None => ("Move this to the Trash?",path),
        };
        if let Some(name) = &unclear { detail = format!("{detail} [from {name}]"); }
        if detail.chars().nth(300).is_some() { return Err("The paths are too long to show for approval.".into()); }
        let detail = review_detail(detail)?;
        gate.confirm(question,&detail,&detail)?;
        // The person or another request may have changed either the files or the history.
        check()?;
        let mut h = History::load(&home,false).map_err(|_| ERROR)?.ok_or(CHANGED)?;
        let Some((live_idx, _)) = select_acts(&h.acts, task) else { return Ok(CHANGED.into()) };
        let live = *live_idx.last().unwrap();
        if h.acts.get(live) != Some(&act) || !act.intact(&home,gate) { return Ok(CHANGED.into()); }
        gate.check()?;
        if gate.waiting() { return Err("Cancelled.".into()); }
        match &act.old {
            Some(old) => {
                exclusive(&act.path,old).map_err(|_| "Couldn't safely move it back. Nothing was moved.")?;
                cleanup_trash_meta(&act.path, act.trashed);
            }
            None => trash(&act.path,&home).map_err(|_| "Couldn't safely move it to the Trash.")?,
        }
        h.acts.remove(live);
        h.save().map_err(|_| "Undone, but I couldn't update file undo history.")?;
        let base = if act.trashed { "Restored it from the Trash" } else if act.old.is_some() { "Moved it back" } else { "Moved it to the Trash" };
        Ok(match unclear {
            Some(name) => format!("{base} ({name})."),
            None => format!("{base}."),
        })
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    struct Allow;
    impl Gate for Allow {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self,title: &str,detail: &str) -> Result<()> {
            assert!(!title.contains("Draft") && !detail.is_empty());
            Ok(())
        }
    }
    fn sandbox(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("undo-{name}-{}",std::process::id()));
        fs::create_dir(&home).unwrap();
        fs::create_dir(home.join(".Trash")).unwrap();
        say(&home,"Turn on file undo.");
        home.canonicalize().unwrap()
    }
    fn say(home: &Path,text: &str) -> String { wish(text).unwrap().run(home,&Allow,|| Ok(())).unwrap() }
    fn step(home: &Path,line: &str) { run(&format!("files {line}"),home,&|| false).unwrap(); }

    #[test]
    fn file_undo_corrupt_history() {
        let h = sandbox("corrupt");
        let path = h.join(".file-undo");
        for (request,expected) in [("forget file history","on\n[]"),("turn off file undo","")] {
            fs::write(&path,b"on\n[{").unwrap();
            say(&h,request);
            assert_eq!(fs::read_to_string(&path).unwrap(),expected);
        }
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn file_undo_limits_and_forget() {
        let h = sandbox("limits");
        for n in 0..51 { step(&h,&format!(r#"{{"folder":"Draft{n}"}}"#)); }
        let load = || History::load(&h,false).unwrap().unwrap();
        {
            let mut log = load();
            assert_eq!(log.acts.len(),50);
            assert!(log.acts[0].path.ends_with("Draft1"));
            log.acts[0].when -= DAY;
            log.save().unwrap();
        }
        assert_eq!(load().acts.len(),49);
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(load().file.metadata().unwrap().permissions().mode() & 0o777,0o600);
        }
        say(&h,"forget it");
        assert!(!fs::read_to_string(h.join(".file-undo")).unwrap().contains("Draft"));
        say(&h,"turn off file undo");
        step(&h,r#"{"folder":"Other"}"#);
        assert_eq!(say(&h,"put it back"),OFF);
        assert!(h.join("Other").exists());
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn file_undo_move_and_rename_refuse_conflicts() {
        let h = sandbox("moves");
        fs::write(h.join("Draft"),"private contents").unwrap();
        fs::create_dir(h.join("Box")).unwrap();
        step(&h,r#"{"rename":["Draft","Final"]}"#);
        step(&h,r#"{"move":["Final","Box/Final"]}"#);
        assert!(!fs::read_to_string(h.join(".file-undo")).unwrap().contains("private contents"));
        fs::write(h.join("Final"),"new").unwrap();
        assert_eq!(say(&h,"put it back"),CHANGED);
        assert_eq!(fs::read(h.join("Final")).unwrap(),b"new");
        fs::remove_file(h.join("Final")).unwrap();
        say(&h,"undo what you did");
        say(&h,"put it back");
        assert_eq!(fs::read(h.join("Draft")).unwrap(),b"private contents");
        assert_eq!(say(&h,"put it back"),EMPTY);
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn file_undo_trash_only_unchanged_trees() {
        let h = sandbox("trees");
        fs::create_dir(h.join("Draft")).unwrap();
        fs::write(h.join("Draft/a"),"one").unwrap();
        step(&h,r#"{"copy":["Draft","Copy"]}"#);
        step(&h,r#"{"folder":"Box"}"#);
        say(&h,"put it back");
        assert!(h.join(".Trash/Box").is_dir());
        say(&h,"put it back");
        assert_eq!(fs::read(h.join(".Trash/Copy/a")).unwrap(),b"one");
        step(&h,r#"{"copy":["Draft","Other"]}"#);
        let file = h.join("Other/a");
        let before = file.metadata().unwrap().modified().unwrap();
        fs::write(&file,"two").unwrap();
        File::options().write(true).open(&file).unwrap().set_modified(before - Duration::from_secs(20)).unwrap();
        assert_eq!(say(&h,"put it back"),CHANGED);
        assert!(h.join("Other/a").exists());
        step(&h,r#"{"folder":"Fresh"}"#);
        fs::write(h.join("Fresh/b"),"new").unwrap();
        assert_eq!(say(&h,"put it back"),CHANGED);
        assert!(h.join("Fresh/b").exists());
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn file_undo_only_clear_requests() {
        let h = sandbox("words");
        for text in ["don't turn on file undo","put it back on the shelf","type forget it","undo what you did?"] {
            assert!(wish(text).is_none());
        }
        step(&h,r#"{"folder":"Draft"}"#);
        assert!(say(&h,"undo what you typed").contains("text fields"));
        assert!(h.join("Draft").exists());
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn file_undo_checks_again_after_approval() {
        struct Review<F>(F);
        impl<F: Fn() -> Result<()>> Gate for Review<F> {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self,question: &str,detail: &str) -> Result<()> {
                assert!(question.contains("Trash") && !question.contains("Draft") && detail.contains("Draft"));
                self.0()
            }
        }
        let h = sandbox("review");
        fs::write(h.join("Original"),"one").unwrap();
        step(&h,r#"{"copy":["Original","Draft"]}"#);
        let path = h.join("Draft");
        let denied = Review(|| Err("Denied".into()));
        assert_eq!(Wish::Undo.run(&h,&denied,|| Ok(())).unwrap_err(),"Denied");
        let count = std::cell::Cell::new(0);
        let changed = || {
            count.set(count.get()+1);
            if count.get() == 2 { Err(crate::keep_out::BLOCKED.into()) } else { Ok(()) }
        };
        assert_eq!(Wish::Undo.run(&h,&Allow,changed).unwrap_err(),crate::keep_out::BLOCKED);
        let edit = Review(|| { fs::write(&path,"changed").unwrap(); Ok(()) });
        assert_eq!(Wish::Undo.run(&h,&edit,|| Ok(())).unwrap(),CHANGED);
        assert_eq!(fs::read(path).unwrap(),b"changed");
        fs::remove_dir_all(h).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn file_undo_refuses_redirected_old_parent() {
        let h = sandbox("redirect");
        fs::create_dir(h.join("Box")).unwrap();
        fs::write(h.join("Box/a"),"one").unwrap();
        step(&h,r#"{"move":["Box/a","Draft"]}"#);
        fs::rename(h.join("Box"),h.join(".hidden")).unwrap();
        std::os::unix::fs::symlink(h.join(".hidden"),h.join("Box")).unwrap();
        assert_eq!(say(&h,"put it back"),CHANGED);
        assert!(h.join("Draft").exists() && !h.join(".hidden/a").exists());
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn file_undo_trash_all_of_it_and_one_day_retention() {
        let h = sandbox("trash-all");
        fs::write(h.join("Draft.txt"),"secret body").unwrap();
        fs::create_dir(h.join("Box")).unwrap();
        // Trash a file, then restore it with "undo that".
        step(&h,r#"{"trash":"Draft.txt"}"#);
        assert!(!h.join("Draft.txt").exists() && h.join(".Trash/Draft.txt").exists());
        assert!(!fs::read_to_string(h.join(".file-undo")).unwrap().contains("secret body"));
        assert!(has_recent(&h));
        say(&h,"undo that");
        assert_eq!(fs::read(h.join("Draft.txt")).unwrap(),b"secret body");
        // Multiple changes undone at once with "undo all of it".
        step(&h,r#"{"rename":["Draft.txt","Renamed.txt"]}"#);
        step(&h,r#"{"move":["Renamed.txt","Box/Renamed.txt"]}"#);
        step(&h,r#"{"copy":["Box/Renamed.txt","Copy.txt"]}"#);
        say(&h,"undo all of it");
        assert_eq!(fs::read(h.join("Draft.txt")).unwrap(),b"secret body");
        assert!(!h.join("Box/Renamed.txt").exists() && h.join(".Trash/Copy.txt").exists());
        // Retention is one day (24h), not seven days.
        step(&h,r#"{"folder":"OldFolder"}"#);
        {
            let mut log = History::load(&h,false).unwrap().unwrap();
            log.acts[0].when -= 24*60*60;
            log.save().unwrap();
        }
        assert!(History::load(&h,false).unwrap().unwrap().acts.is_empty());
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn file_undo_keeps_concurrent_tasks_separate_and_names_newest_when_unclear() {
        let h = sandbox("tasks");
        fs::write(h.join("alpha.txt"),"a").unwrap();
        fs::write(h.join("beta.txt"),"b").unwrap();
        fs::create_dir(h.join("DirA")).unwrap();
        fs::create_dir(h.join("DirB")).unwrap();
        // Two tasks interleave their file changes.
        let mut log = History::load(&h,false).unwrap().unwrap();
        exclusive(&h.join("alpha.txt"),&h.join("DirA/alpha.txt")).unwrap();
        log.note_for(&h,&h.join("DirA/alpha.txt"),Some(h.join("alpha.txt")),false,false,Some("task-a".into()),&|| false).unwrap();
        exclusive(&h.join("beta.txt"),&h.join("DirB/beta.txt")).unwrap();
        log.note_for(&h,&h.join("DirB/beta.txt"),Some(h.join("beta.txt")),false,false,Some("task-b".into()),&|| false).unwrap();
        drop(log);
        // Undoing for task-a undoes ONLY task-a, leaving task-b untouched.
        let msg = Wish::Undo.run_for(&h,Some("task-a"),&Allow,|| Ok(())).unwrap();
        assert!(h.join("alpha.txt").exists() && h.join("DirB/beta.txt").exists(), "{msg}");
        // Add another task-a change so two tasks are present again, then undo without a matching task:
        // unclear -> takes the newest (task-a) and names it.
        let mut log = History::load(&h,false).unwrap().unwrap();
        exclusive(&h.join("alpha.txt"),&h.join("DirA/alpha2.txt")).unwrap();
        log.note_for(&h,&h.join("DirA/alpha2.txt"),Some(h.join("alpha.txt")),false,false,Some("task-a".into()),&|| false).unwrap();
        drop(log);
        let msg = Wish::Undo.run_for(&h,Some("task-other"),&Allow,|| Ok(())).unwrap();
        assert!(msg.contains("move alpha2.txt") && h.join("alpha.txt").exists() && h.join("DirB/beta.txt").exists(), "{msg}");
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn file_undo_omits_private_work_sanitizes_label_and_prunes_disk() {
        let h = sandbox("privacy");
        let record = h.join(".file-undo");
        // Private window work must never land in the file-undo record.
        let state = std::sync::Arc::new(crate::agent::TaskState::default());
        {
            let _guard = crate::agent::Privacy::enter(&state, true);
            step(&h, r#"{"folder":"PrivateNote"}"#);
        }
        assert!(h.join("PrivateNote").is_dir());
        assert!(!fs::read_to_string(&record).unwrap().contains("PrivateNote"));
        // Normal work gets only kind + plain file name; tampered labels with user words are scrubbed on load.
        fs::write(h.join("Report.txt"), "top secret body").unwrap();
        step(&h, r#"{"rename":["Report.txt","Final.txt"]}"#);
        let raw = fs::read_to_string(&record).unwrap();
        assert!(raw.contains("\"rename Final.txt\"") && !raw.contains("top secret body"), "{raw}");
        let tampered = raw.replace("\"rename Final.txt\"", "\"rename please move my secret words\"");
        fs::write(&record, tampered).unwrap();
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&record, fs::Permissions::from_mode(0o644)).unwrap();
        }
        {
            let mut log = History::load(&h, false).unwrap().unwrap();
            #[cfg(unix)] {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(log.file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
            }
            assert_eq!(log.acts[0].label.as_deref(), Some("rename Final.txt"));
            log.acts[0].when -= DAY;
            log.save().unwrap();
        }
        assert!(!fs::read_to_string(&record).unwrap().contains("secret words"));
        // Entries older than a day vanish from disk on load.
        assert!(History::load(&h, false).unwrap().unwrap().acts.is_empty());
        let after = fs::read_to_string(&record).unwrap();
        assert!(!after.contains("Final.txt") && !after.contains("Report.txt"), "{after}");
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn undo_all_saves_progress_when_interrupted_midway() {
        struct StopAfter(std::cell::Cell<usize>);
        impl Gate for StopAfter {
            fn check(&self) -> Result<()> {
                let n = self.0.get();
                self.0.set(n + 1);
                if n >= 5 { Err("Interrupted".into()) } else { Ok(()) }
            }
            fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
        }
        let h = sandbox("partial");
        fs::write(h.join("a.txt"), "one").unwrap();
        step(&h, r#"{"rename":["a.txt","b.txt"]}"#);
        step(&h, r#"{"copy":["b.txt","c.txt"]}"#);
        let gate = StopAfter(std::cell::Cell::new(0));
        assert!(Wish::UndoAll.run(&h, &gate, || Ok(())).is_err());
        // c.txt was already trashed; history on disk must drop it so b.txt can still be undone.
        assert!(!h.join("c.txt").exists() && h.join("b.txt").exists());
        assert_eq!(History::load(&h, false).unwrap().unwrap().acts.len(), 1);
        say(&h, "undo what you did");
        assert!(h.join("a.txt").exists() && !h.join("b.txt").exists());
        fs::remove_dir_all(h).unwrap();
    }

    #[test]
    fn windows_trash_path_strips_verbatim_prefix_and_double_terminates() {
        let decode = |v: Vec<u16>| {
            assert!(v.ends_with(&[0, 0]));
            String::from_utf16_lossy(&v[..v.len() - 2])
        };
        assert_eq!(decode(windows_trash_path(r"\\?\C:\Users\alice\copy.txt").unwrap()), r"C:\Users\alice\copy.txt");
        assert_eq!(decode(windows_trash_path(r"\\?\UNC\server\share\doc.txt").unwrap()), r"\\server\share\doc.txt");
        assert_eq!(decode(windows_trash_path(r"C:\Temp\folder").unwrap()), r"C:\Temp\folder");
        assert!(windows_trash_path("").is_none());
        assert!(windows_trash_path("a\0b").is_none());
        assert_eq!(
            windows_recycle_meta(Path::new("/$Recycle.Bin/S-1-5-21-1000/$Rabc123.txt")).as_deref(),
            Some(Path::new("/$Recycle.Bin/S-1-5-21-1000/$Iabc123.txt"))
        );
        assert_eq!(
            windows_recycle_meta(Path::new(r"\\?\C:\$Recycle.Bin\S-1-5-21-1000\$Rabc123.txt")).as_deref(),
            Some(Path::new(r"\\?\C:\$Recycle.Bin\S-1-5-21-1000\$Iabc123.txt"))
        );
        assert!(windows_recycle_meta(Path::new("/Users/alice/doc.txt")).is_none());
    }

    #[test]
    fn linux_freedesktop_trash_writes_info_handles_collisions_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let a = home.join("my note.txt");
        fs::write(&a, "first").unwrap();
        let dest1 = linux_trash_to(&a, &home).unwrap();
        assert!(!a.exists() && dest1.ends_with(".local/share/Trash/files/my note.txt"));
        let info1 = home.join(".local/share/Trash/info/my note.txt.trashinfo");
        let meta = fs::read_to_string(&info1).unwrap();
        assert!(meta.starts_with("[Trash Info]\nPath="));
        assert!(meta.contains("my%20note.txt"));
        assert!(meta.contains("DeletionDate="));

        // Second file with same name gets a -1 suffix without overwriting.
        fs::write(&a, "second").unwrap();
        let dest2 = linux_trash_to(&a, &home).unwrap();
        assert!(dest2.ends_with(".local/share/Trash/files/my note-1.txt"));
        assert_eq!(fs::read(&dest1).unwrap(), b"first");
        assert_eq!(fs::read(&dest2).unwrap(), b"second");

        // Restoring cleans up the .trashinfo metadata file.
        cleanup_trash_meta(&dest1, true);
        assert!(!info1.exists());
    }
}
