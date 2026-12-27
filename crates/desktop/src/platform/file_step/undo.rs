use super::*;
use crate::engine::session::{Gate, review_detail, visible};
use std::{io::{Seek,Write}, time::SystemTime};
use serde::{Deserialize,Serialize};

pub(super) const UNSAVED: &str = "The file operation finished, but I couldn't save it for undo.";
const WEEK: u64 = 7*24*60*60;
const OFF: &str = "File undo is off. Say “turn on file undo” for future file changes. I can't restore text fields this way.";
const EMPTY: &str = "There are no recent file changes to undo. I can't restore text fields this way.";
const CHANGED: &str = "The file or folder changed, its old place is taken, or the path isn't safe. Nothing was moved.";

#[derive(Serialize,Deserialize,PartialEq)]
struct Act {
    when: u64,
    old: Option<PathBuf>,
    path: PathBuf,
    entries: Vec<Entry>,
}

#[derive(Serialize,Deserialize,PartialEq)]
struct Entry {
    name: PathBuf,
    size: Option<u64>,
    modified: SystemTime,
    created: Option<SystemTime>,
}

fn snapshot(path: &Path,home: &Path,stop: &dyn Fn() -> bool) -> io::Result<Vec<Entry>> {
    let all = if checked(path,home)? { inventory(path,home,stop)? } else { vec![(PathBuf::new(),false)] };
    all.into_iter().map(|(name,dir)| {
        if stop() { return denied(); }
        let p = if name.as_os_str().is_empty() { path.to_owned() } else { path.join(&name) };
        let m = p.symlink_metadata()?;
        if m.is_dir() != dir || m.is_file() == dir { return denied(); }
        Ok(Entry { name, size: (!dir).then(|| m.len()), modified:m.modified()?, created:m.created().ok() })
    }).collect()
}

pub(super) struct History { file: File, acts: Vec<Act> }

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

    pub(super) fn load(home: &Path,create: bool) -> io::Result<Option<Self>> {
        let Some(mut file) = Self::open(home,create)? else { return Ok(None) };
        let mut data = String::new();
        file.read_to_string(&mut data)?;
        let (switch,body) = data.split_once('\n').unwrap_or((&data,""));
        if switch.trim() != "on" && !create { return Ok(None); }
        let mut acts: Vec<Act> = if switch.trim() == "on" && !body.trim().is_empty() { serde_json::from_str(body)? } else { vec![] };
        let now = files::now();
        let count = acts.len();
        acts.retain(|a| now.checked_sub(a.when).is_some_and(|age| age < WEEK));
        let mut h = Self { file, acts };
        if count != h.acts.len() || create { h.save()?; }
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

    pub(super) fn note(&mut self,home: &Path,path: &Path,old: Option<PathBuf>,folder: bool,stop: &dyn Fn() -> bool) -> io::Result<()> {
        let entries = snapshot(path,home,stop)?;
        if folder && (entries.len() != 1 || entries[0].size.is_some()) { return denied(); }
        self.acts.push(Act { when:files::now(), old, path:path.into(), entries });
        self.save()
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
        if !safe(&self.path) { return false; }
        if let Some(old) = &self.old {
            if !safe(old) || !old.symlink_metadata().is_err_and(|e| e.kind() == io::ErrorKind::NotFound) { return false; }
        }
        let stop = || gate.check().is_err() || gate.waiting();
        snapshot(&self.path,home,&stop).is_ok_and(|entries| entries == self.entries &&
            self.old.as_ref().is_none_or(|old| entries.iter().all(|e| allowed(&old.join(&e.name),home).is_ok())))
    }
}

#[cfg(any(test,target_os="macos"))]
fn trash(path: &Path,home: &Path) -> io::Result<()> {
    let bin = home.join(".Trash");
    if bin.canonicalize()? != bin { return denied(); }
    exclusive(path,&bin.join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?))
}

#[cfg(all(not(test),target_os="linux"))]
fn trash(path: &Path,_home: &Path) -> io::Result<()> {
    let status = std::process::Command::new("/usr/bin/gio").args(["trash","--"]).arg(path)
        .stderr(std::process::Stdio::null()).status()?;
    if status.success() { Ok(()) } else { denied() }
}

#[cfg(all(not(test),windows))]
fn trash(_path: &Path,_home: &Path) -> io::Result<()> { denied() }

pub(crate) enum Wish { On, Off, Forget, Undo, Text }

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
        "undo what you did" | "put it back" | "undo the last file change" | "undo my last file change" => Wish::Undo,
        "undo what you typed" | "undo the text" | "put the text back" | "undo typing" => Wish::Text,
        _ => return None,
    })
}

impl Wish {
    pub(crate) fn run(self,home: &Path,gate: &dyn Gate,check: impl Fn() -> Result<()>) -> Result<String> {
        const ERROR: &str = "Couldn't access file undo history.";
        gate.settle()?;
        if gate.waiting() { return Err("Cancelled.".into()); }
        if matches!(self,Self::Text) { return Ok("File undo can't restore text fields.".into()); }
        let home = home.canonicalize().map_err(|_| ERROR)?;
        if matches!(self,Self::Undo) { check()?; }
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
        let Some(mut h) = history else { return Ok(OFF.into()) };
        if matches!(self,Self::On) { return Ok("File undo is on for the last 50 file changes, up to seven days.".into()); }
        let Some(act) = h.acts.pop() else { return Ok(EMPTY.into()) };
        drop(h);
        if !act.intact(&home,gate) { return Ok(CHANGED.into()); }
        let path = visible(&act.path.to_string_lossy());
        let (question,detail) = match &act.old {
            Some(old) => ("Move this back to its old location?",format!("{path} → {}",visible(&old.to_string_lossy()))),
            None => ("Move this to the Trash?",path),
        };
        if detail.chars().nth(300).is_some() { return Err("The paths are too long to show for approval.".into()); }
        let detail = review_detail(detail)?;
        gate.confirm(question,&detail,&detail)?;
        // The person or another request may have changed either the files or the history.
        check()?;
        let mut h = History::load(&home,false).map_err(|_| ERROR)?.ok_or(CHANGED)?;
        if h.acts.last() != Some(&act) || !act.intact(&home,gate) { return Ok(CHANGED.into()); }
        gate.check()?;
        if gate.waiting() { return Err("Cancelled.".into()); }
        match &act.old {
            Some(old) => exclusive(&act.path,old).map_err(|_| "Couldn't safely move it back. Nothing was moved.")?,
            None => trash(&act.path,&home).map_err(|_| "Couldn't safely move it to the Trash.")?,
        }
        h.acts.pop();
        h.save().map_err(|_| "Undone, but I couldn't update file undo history.")?;
        Ok(if act.old.is_some() { "Moved it back." } else { "Moved it to the Trash." }.into())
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
            log.acts[0].when -= WEEK;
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
}
