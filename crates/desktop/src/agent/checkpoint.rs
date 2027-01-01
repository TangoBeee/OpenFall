use crate::engine::session::{Session, Step};
use ring::digest::{digest, SHA256};
use serde::{Deserialize, Serialize};
use std::{fs, io::{self, Write}, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

const WEEK: u64 = 7 * 86400;
const ERROR: &str = "I couldn't save progress safely, so I stopped.";
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() }
type Id = [u8; 32];
fn id(text: &str) -> Id { digest(&SHA256, text.as_bytes()).as_ref().try_into().unwrap() }

// A request can itself contain a message or a password. Keep only instructions made entirely
// of task words and small counts. Never cut off a qualifier and resume a different instruction.
fn goal(text: &str) -> String {
    let words = "please open visit check review read summarize approve reject accept archive delete remove close send submit pay download save mark as done unread all each every both the these those of in this list one by first last only up to no more than at most and then links link pages page items item documents files requests forms messages invitations tickets issues articles";
    // Beside a verb that gives something away, a number may be the message, the sum or the code itself.
    let given = text.split_whitespace().any(|w| ["send", "submit", "pay"].iter().any(|v| w.trim_end_matches(['.', ',']).eq_ignore_ascii_case(v)));
    if text.len() <= 256 && text.split_whitespace().all(|w| {
        let w = w.trim_end_matches(['.', ',']);
        words.split_whitespace().any(|s| w.eq_ignore_ascii_case(s)) || !given && w.len() <= 4 && w.parse::<u16>().is_ok()
    }) { text.into() } else { String::new() }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Action { Open, Click, Edit, Key, Tool, Command, Other }
impl Action {
    fn of(step: &Step) -> Option<Self> {
        Some(match step {
            Step::Look | Step::Zoom(_) | Step::ZoomAt(_) | Step::Scroll { .. } | Step::Wait { .. } | Step::Pause { .. } |
            Step::Find { .. } | Step::Web { .. } | Step::ToolInfo { .. } | Step::Draw { .. } | Step::Numbers | Step::Point { .. } => return None,
            Step::Open { .. } | Step::Goto { .. } => Self::Open,
            Step::Click { .. } | Step::ClickAt { .. } => Self::Click,
            Step::Type { .. } | Step::Fill { .. } | Step::Cell { .. } | Step::TextRange { .. } => Self::Edit,
            Step::Key { .. } => Self::Key,
            Step::Run { .. } => Self::Command,
            Step::ToolCall { .. } => Self::Tool,
            _ => Self::Other,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Reason { Unavailable, Unverified }
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Status { Waiting, Started, Done, Failed(Reason) }
#[derive(Clone, Serialize, Deserialize)]
struct Item { key: Id, status: Status, tries: u8 }
#[derive(Default, Clone, Serialize, Deserialize)]
struct List(Vec<Item>);
impl List {
    fn add(&mut self, url: &str) {
        let key = id(url);
        if !self.0.iter().any(|i| i.key == key) { self.0.push(Item { key, status: Status::Waiting, tries: 0 }); }
    }
    fn done(&self) -> usize { self.0.iter().filter(|i| i.status == Status::Done).count() }
    fn next(&self) -> Option<Id> {
        self.0.iter().find(|i| i.status == Status::Waiting).or_else(||
            self.0.iter().find(|i| i.status == Status::Failed(Reason::Unavailable) && i.tries == 1)).map(|i| i.key)
    }
    fn start(&mut self, key: Id) -> Result<(), String> {
        let waiting = self.0.iter().any(|i| i.status == Status::Waiting);
        let item = self.0.iter_mut().find(|i| i.key == key).ok_or(ERROR)?;
        if item.status != Status::Waiting && !(item.status == Status::Failed(Reason::Unavailable) && !waiting && item.tries == 1) {
            return Err("Blocked: that item was already attempted.".into());
        }
        item.tries += 1;
        item.status = Status::Started;
        Ok(())
    }
    fn finish(&mut self, key: Id, why: Option<Reason>) {
        if let Some(item) = self.0.iter_mut().find(|i| i.key == key && i.status == Status::Started) {
            item.status = why.map_or(Status::Done, Status::Failed);
        }
    }
    fn report(&self) -> String {
        self.0.iter().enumerate().filter_map(|(n,i)| {
            let Status::Failed(why) = i.status else { return None };
            Some(format!("Item {}: {}.", n+1, match why { Reason::Unavailable => "unavailable", Reason::Unverified => "opening could not be verified" }))
        }).collect::<Vec<_>>().join(" ")
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    offered: bool, list: List, opening: bool, version: u8, updated: u64, goal: String, plan: Vec<String>, place: Id, done: Vec<Action>, pending: Option<Action>,
}

fn save(path: &Path, state: &State) -> io::Result<()> {
    let dir = path.parent().unwrap();
    let mut folder = fs::DirBuilder::new();
    let mut file = fs::OpenOptions::new();
    #[cfg(unix)] {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        folder.mode(0o700);
        file.mode(0o600);
    }
    folder.recursive(true).create(dir)?;
    if !dir.symlink_metadata()?.is_dir() { return Err(io::ErrorKind::InvalidInput.into()); }
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let data = serde_json::to_string(state)?;
    let mut out = file.write(true).create_new(true).open(&tmp)?;
    let write = || -> io::Result<()> {
        serde_json::to_writer(&mut out, &(id(&data), data))?;
        out.flush()?;
        out.sync_all()?;
        drop(out);
        fs::rename(&tmp, path)?;
        #[cfg(unix)]
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    };
    let result = write();
    if result.is_err() { let _ = fs::remove_file(tmp); }
    result
}

fn load(path: &Path, time: u64) -> Option<State> {
    let meta = path.symlink_metadata().ok()?;
    let valid = || -> Option<State> {
        if !meta.is_file() || meta.len() > 1024 * 1024 { return None; }
        let (sum, data): (Id, String) = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        if sum != id(&data) { return None; }
        let state: State = serde_json::from_str(&data).ok()?;
        (state.version == 1 && state.updated <= time && state.goal == goal(&state.goal)).then_some(state)
    };
    let Some(state) = valid() else { let _ = fs::rename(path, path.with_extension("bad")); return None };
    if time - state.updated >= WEEK { let _ = fs::remove_file(path); return None; }
    Some(state)
}

// Atomic saves replace the file. Hold a separate lock from first save through completion.
fn own(path: &Path) -> Result<fs::File, String> {
    let key = id(path.to_str().ok_or(ERROR)?);
    let tag = u128::from_le_bytes(key[..16].try_into().unwrap());
    crate::engine::acting_lock::acquire_named(&format!("checkpoint-{tag:x}.lock"))
        .map_err(|_| "I couldn't take over this checkpoint. It may still be in use.".into())
}

pub(crate) struct Book {
    owner: Option<fs::File>,
    path: PathBuf, state: State, hidden: bool, request: Option<String>,
    writing: Option<std::thread::JoinHandle<io::Result<()>>>,
}
impl Book {
    pub(crate) fn new(path: PathBuf, request: &str) -> Self {
        let state = State { offered: false, list: List::default(), opening: false, version: 1, updated: 0,
            goal: String::new(), plan: vec![], place: [0;32], done: vec![], pending: None };
        Self { owner: None, path, state, request: Some(request.into()), hidden: false, writing: None }
    }
    pub(crate) fn items<'a>(&mut self, urls: impl Iterator<Item=&'a str>, opening: bool) {
        if self.hidden || !self.state.list.0.is_empty() { return; }
        self.state.opening = opening;
        for url in urls { self.state.list.add(url); }
    }
    pub(super) fn work_on(&mut self, url: &str) -> Result<(), String> {
        if self.hidden { return Ok(()); }
        let key = id(url);
        if self.state.list.0.iter().any(|i| i.key == key && i.status == Status::Started) { return Ok(()); }
        self.state.list.start(key)
    }
    pub(crate) fn start_item(&mut self, url: &str) -> Result<(), String> {
        if self.hidden || self.state.list.0.is_empty() { return Ok(()); }
        self.state.list.start(id(url))?;
        self.flush()
    }
    pub(crate) fn finish_item(&mut self, url: &str, verified: bool) -> Result<(), String> {
        if self.hidden || self.state.list.0.is_empty() { return Ok(()); }
        let key = id(url);
        if !self.state.list.0.iter().any(|i| i.key == key && i.status == Status::Started) { return Ok(()); }
        self.state.list.finish(key, (!verified).then_some(Reason::Unverified));
        self.flush()
    }
    pub(super) fn next<'a>(&self, urls: impl Iterator<Item=&'a str>) -> Option<&'a str> {
        let next = self.state.list.next()?;
        urls.into_iter().find(|url| id(url) == next)
    }
    pub(super) fn failures(&self) -> String { self.state.list.report() }
    /// Is something on its list still open? A task that ended well has nothing else to go on with.
    pub(crate) fn incomplete(&self) -> bool { self.state.list.0.iter().any(|i| i.status != Status::Done) }
    fn wait(&mut self) -> Result<(), String> {
        if let Some(job) = self.writing.take() { job.join().map_err(|_| ERROR)?.map_err(|_| ERROR)?; }
        Ok(())
    }
    pub(crate) fn private(&mut self) {
        self.hidden = true;
        let _ = self.wait();
        if self.owner.is_some() { let _ = fs::remove_file(&self.path); }
    }
    fn ensure_path(&mut self) -> Result<(), String> {
        if let Some(request) = self.request.take() {
            self.state.goal = goal(&request);
            self.state.plan = self.state.goal.split(" then ").map(str::to_owned).collect();
        }
        if self.path.as_os_str().is_empty() {
            let name = match std::env::var("OPENFALL_PROGRESS").ok().filter(|s| valid(s)) {
                Some(name) => name,
                None => {
                    let mut bytes = [0;16];
                    getrandom::fill(&mut bytes).map_err(|_| ERROR)?;
                    format!("{:032x}", u128::from_le_bytes(bytes))
                }
            };
            self.path = directory().ok_or(ERROR)?.join(format!("{name}.json"));
        }
        if self.owner.is_none() { self.owner = Some(own(&self.path)?); }
        Ok(())
    }
    fn flush(&mut self) -> Result<(), String> {
        self.wait()?;
        self.ensure_path()?;
        self.state.updated = now();
        save(&self.path, &self.state).map_err(|_| ERROR.into())
    }
    fn before(&mut self, action: Action) -> Result<(), String> {
        if self.hidden { return Ok(()); }
        // What is still noted here was carried out by this very task: its effect was not seen, and it has been told so.
        // Only after a crash nobody knows, and then nothing goes on by itself: see `reconcile`.
        self.state.pending = Some(action);
        self.flush()
    }
    fn proven(&mut self, action: Action, place: &str, active: bool) -> Result<(), String> {
        if self.hidden { return Ok(()); }
        self.state.done.push(action);
        if !active { return Ok(()); }
        self.wait()?;
        self.state.place = id(place);
        if self.state.pending.take().is_some() { return self.flush(); }
        if self.state.opening && self.state.list.0.iter().any(|i| i.status == Status::Started) { return Ok(()); }
        self.state.updated = now();
        self.ensure_path()?;
        let (path, state) = (self.path.clone(), self.state.clone());
        self.writing = Some(std::thread::Builder::new().spawn(move || save(&path, &state)).map_err(|_| ERROR)?);
        Ok(())
    }
}
impl Drop for Book { fn drop(&mut self) { let _ = self.wait(); } }

impl Session {
    pub(crate) fn checkpoint_start(&mut self, request: &str) {
        if !self.keep_progress || self.private_task || self.private_answer || self.private_place() || super::is_private() { return; }
        self.book = Some(Book::new(PathBuf::new(), request));
    }
    pub(crate) fn checkpoint_before(&mut self, step: &Step) -> Result<(), String> {
        if !self.list_progress && !self.began.is_some_and(|t| t.elapsed().as_secs() >= 30) { return Ok(()); }
        if let Some(action) = Action::of(step) {
            if action != Action::Open {
                if let Some(book) = &mut self.book { book.before(action)?; }
            }
        }
        Ok(())
    }
    pub(crate) fn checkpoint_step(&mut self, step: &Step) -> Result<(), String> {
        let Some(action) = Action::of(step) else { return Ok(()) };
        if self.book.as_ref().is_some_and(|b| b.state.pending.is_some_and(|a| a != action)) { return Ok(()); }
        let active = self.began.is_some_and(|t| t.elapsed().as_secs() >= 30) || self.list_progress;
        let place = if active { self.page() } else { String::new() };
        if let Some(book) = &mut self.book { book.proven(action, &place, active)?; }
        Ok(())
    }
}
fn valid(name: &str) -> bool { name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit()) }
fn directory() -> Option<PathBuf> { Some(crate::providers::config_dir()?.join("checkpoints")) }
fn offer(path: &Path) -> Option<String> {
    let _owner = own(path).ok()?;
    let mut state = load(path, now())?;
    if state.offered { return None; }
    state.offered = true;
    save(path, &state).ok()?;
    Some(if state.list.0.is_empty() { format!("I had verified {} steps, go on?", state.done.len()) }
        else { format!("I was at {} of {}, go on?", state.list.done(), state.list.0.len()) })
}

pub(crate) fn command(args: &[String]) {
    let Some(dir) = directory() else { return };
    if let [op, name] = args {
        if !valid(name) { return; }
        let path = dir.join(format!("{name}.json"));
        if op == "cancel" { let _ = fs::remove_file(path); }
        else if op == "position" {
            if let Some(state) = load(&path, now()) { println!("{}-{}", state.done.len(), state.list.done()); }
        }
        return;
    }
    let Some(op) = args.first() else { return };
    let mut latest = None;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let ext = path.extension().and_then(|s| s.to_str());
        if matches!(ext, Some("tmp" | "bad")) && entry.metadata().and_then(|m| m.modified()).ok()
            .and_then(|m| m.elapsed().ok()).is_some_and(|age| age.as_secs() >= WEEK) {
            let _ = fs::remove_file(path);
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()).filter(|s| valid(s)) else { continue };
        if ext != Some("json") { continue; }
        let Some(state) = load(&path, now()) else { continue };
        if op == "offer" && state.offered { continue; }
        if latest.as_ref().is_none_or(|(time, _, _)| state.updated > *time) { latest = Some((state.updated, name.to_owned(), path)); }
    }
    if let Some((_, name, path)) = latest {
        if op == "latest" { println!("{name}"); }
        if op == "offer" { if let Some(line) = offer(&path) { println!("{name} {line}"); } }
    }
}

const CHECK: &str = "That action may have happened. Can you check whether it went through? I stopped without repeating it.";
impl State {
    fn reconcile(&mut self, address: Option<&str>) -> Result<(), String> {
        if self.pending.is_some() { return Err(CHECK.into()); }
        for item in &mut self.list.0 {
            if item.status == Status::Started {
                if !self.opening || address.map(id) != Some(item.key) { return Err(CHECK.into()); }
                item.status = Status::Done;
            }
        }
        Ok(())
    }
}

// A fresh engine has no old approvals. Only act on the exact links found again on the live list.
pub(crate) fn resume(session: &mut Session, gate: &dyn crate::engine::session::Gate, name: &str) -> Result<String, String> {
    let missing = "I couldn't find a usable checkpoint. Nothing was repeated.";
    if !valid(name) { return Err(missing.into()); }
    let path = directory().ok_or(missing)?.join(format!("{name}.json"));
    resume_at(session, gate, path)
}

pub(crate) fn resume_at(session: &mut Session, gate: &dyn crate::engine::session::Gate, path: PathBuf) -> Result<String, String> {
    let owner = own(&path)?;
    let mut state = load(&path, now()).ok_or("I couldn't read that checkpoint. Nothing was repeated.")?;
    session.claim()?;
    session.observe(None, gate)?;
    state.reconcile(session.address())?;
    if !state.opening || state.list.0.is_empty() || state.goal.is_empty() || super::guard::each(&state.goal).0 != super::each::Wants::Open {
        return Err(format!("I verified {} steps. I can't tell what remains safely. What should I do next?", state.done.len()));
    }
    let links = session.checkpoint_links();
    let mut found = std::collections::HashMap::new();
    for url in links { found.entry(id(&url)).or_insert(url); }
    let mut book = Book::new(path, &state.goal);
    book.owner = Some(owner);
    book.state = state;
    book.flush()?;
    session.user_request = book.state.goal.clone();
    if book.state.list.0.iter().any(|i| i.status != Status::Done && !found.contains_key(&i.key)) {
        return Err("Show the original list and say “go on with the list”.".into());
    }
    while let Some(key) = book.state.list.next() {
        gate.check()?;
        if gate.waiting() { return Err("Stopped for the new request.".into()); }
        let url = found.get(&key).ok_or(ERROR)?;
        book.start_item(url)?;
        let result = session.run(&Step::Goto { url: url.clone(), app: None }, gate)?;
        book.finish_item(url, result["verified"] == true)?;
        crate::ui::show::note_items(book.state.list.done(), book.state.list.0.len());
    }
    let failed = book.failures();
    book.private();
    if failed.is_empty() { Ok(format!("Opened all {} links.", book.state.list.done())) } else { Err(failed) }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            if let Some(dir) = self.0.parent() { let _ = fs::remove_dir_all(dir); }
        }
    }
    fn path(name: &str) -> Temp {
        Temp(std::env::temp_dir().join(format!("resume-{}-{name}", std::process::id())).join("test.json"))
    }
    #[test]
    fn wake_does_not_cancel_a_manual_pause() {
        use crate::engine::session::Gate;
        let gate = crate::mcp::Control::default();
        gate.pause_in_words("pause");
        gate.desk_away(true);
        gate.desk_away(false);
        assert!(gate.woke());
        assert!(!gate.woke());
        assert_eq!(gate.pause_in_words("resume"), Some("Continuing."));
    }
    #[test]
    fn verified_on_a_made_up_desktop() {
        use crate::engine::session::Gate;
        struct Allow;
        impl Gate for Allow {
            fn check(&self) -> Result<(), String> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
        }
        let p = path("desktop");
        let mut s = Session::new(Box::<crate::platform::Notes>::default(), true);
        s.observe(None, &Allow).unwrap();
        s.book = Some(Book::new(p.0.clone(), "check all items"));
        s.list_progress = true;
        s.run(&Step::Fill { id: 1, text: "never in checkpoint".into() }, &Allow).unwrap();
        assert!(!fs::read_to_string(&p.0).unwrap().contains("never in checkpoint"));
        let state = load(&p.0, now()).unwrap();
        assert_eq!(state.pending, None);
        assert_eq!(state.done, [Action::Edit]);
        s.book.as_mut().unwrap().private();
    }
    /// A chess piece taken up shows nothing yet: a long game goes on all the same.
    #[test]
    fn a_step_without_a_visible_effect_does_not_end_a_long_task() {
        let p = path("unseen");
        let mut b = Book::new(p.0.clone(), "play chess");
        b.before(Action::Click).unwrap();
        b.before(Action::Click).unwrap();
        b.proven(Action::Click, "board", true).unwrap();
        b.before(Action::Edit).unwrap();
        b.before(Action::Key).unwrap();
        assert_eq!(load(&p.0, now()).unwrap().pending, Some(Action::Key));
        b.private();
    }
    #[test]
    fn restart_offers_once_and_never_dispatches_a_pending_send() {
        let p = path("offer");
        let mut b = Book::new(p.0.clone(), "send all invitations");
        b.before(Action::Click).unwrap();
        assert!(offer(&p.0).is_none());
        drop(b);
        assert!(offer(&p.0).is_some());
        assert!(offer(&p.0).is_none());
        let mut saved = load(&p.0, now()).unwrap();
        assert!(saved.reconcile(None).is_err());
        assert!(saved.reconcile(Some("https://test.invalid/1")).is_err());
        assert!(saved.pending.is_some());
    }
    #[test]
    fn restart_checks_the_actual_destination() {
        let p = path("compare");
        let mut b = Book::new(p.0.clone(), "open all links");
        b.items(["a","b"].into_iter(), true);
        b.state.list.start(id("a")).unwrap();
        assert!(b.state.reconcile(Some("b")).is_err());
        b.state.reconcile(Some("a")).unwrap();
        assert_eq!(b.state.list.next(), Some(id("b")));
    }
    #[test]
    fn five_hundred_restart_after_123() {
        let p = path("many");
        let mut b = Book::new(p.0.clone(), "open all links");
        let mut visits = vec![0;500];
        for n in 0..500 { b.state.list.add(&format!("https://test.invalid/{n}")); }
        while let Some(key) = b.state.list.next() {
            if b.state.list.done() == 123 {
                b.flush().unwrap();
                b.state = load(&p.0, now()).unwrap();
                b.state.list.0.reverse();
                assert_eq!(b.state.list.done(), 123);
            }
            let n = (0..500).find(|i| id(&format!("https://test.invalid/{i}")) == key).unwrap();
            b.state.list.start(key).unwrap();
            visits[n] += 1;
            b.state.list.finish(key, None);
            assert!(b.state.list.start(key).is_err());
        }
        assert_eq!(visits, vec![1;500]);
        assert_eq!(b.state.list.done(), 500);
        b.private();
    }
    #[test]
    fn unverified_open_is_not_retried_after_restart() {
        let p = path("unclear");
        let mut book = Book::new(p.0.clone(), "open all links");
        book.items(["one","two"].into_iter(), true);
        book.start_item("one").unwrap();
        book.finish_item("one", false).unwrap();
        let mut list = load(&p.0, now()).unwrap().list;
        assert_eq!(list.next(), Some(id("two")));
        list.start(id("two")).unwrap();
        list.finish(id("two"), None);
        assert_eq!(list.next(), None);
        assert!(list.start(id("one")).is_err());
        assert!(list.report().contains("could not be verified"));
    }
    #[test]
    fn same_names_and_one_permanent_failure() {
        let mut list = List::default();
        for (_, url) in [("Same", "one"), ("Same", "two")] { list.add(url); }
        let mut seen = vec![];
        while let Some(key) = list.next() {
            list.start(key).unwrap();
            seen.push(key);
            list.finish(key, (key == id("one")).then_some(Reason::Unavailable));
        }
        assert_eq!(seen, [id("one"), id("two"), id("one")]);
        assert_eq!(list.done(), 1);
        assert!(list.report().contains("unavailable"));
    }
    #[test]
    fn crash_during_send_never_repeats() {
        let p = path("send");
        let mut book = Book::new(p.0.clone(), "send all invitations");
        book.before(Action::Click).unwrap();
        let saved = load(&p.0, now()).unwrap();
        assert_eq!(saved.pending, Some(Action::Click));
        assert!(saved.done.is_empty());
        assert!(load(&p.0, now()).unwrap().reconcile(None).is_err());
        book.proven(Action::Click, "outbox", true).unwrap();
        let saved = load(&p.0, now()).unwrap();
        assert_eq!(saved.pending, None);
        assert_eq!(saved.done, [Action::Click]);
        book.private();
        assert!(!p.0.exists());
    }
    #[test]
    fn short_and_private_leave_nothing() {
        let p = path("private");
        let mut book = Book::new(p.0.clone(), "open all links");
        book.proven(Action::Open, "desk", false).unwrap();
        assert!(!p.0.exists());
        book.private();
        book.proven(Action::Open, "desk", true).unwrap();
        drop(book);
        assert!(!p.0.parent().unwrap().exists());
    }
    #[test]
    fn message_or_payment_is_not_a_count() {
        for text in ["send 1234", "pay 4321", "send 12 34", "send 1234 messages", "open all links then send 1234"] {
            assert!(goal(text).is_empty());
        }
        for text in ["open the first 12 links", "download all files", "send all invitations"] { assert_eq!(goal(text), text); }
    }
    #[test]
    fn proven_only_and_expiry() {
        let p = path("progress");
        let mut book = Book::new(p.0.clone(), "open the first 12 links");
        book.proven(Action::Open, "desk", true).unwrap();
        drop(book);
        let state = load(&p.0, now()).unwrap();
        assert_eq!(state.goal, "open the first 12 links");
        assert_eq!(state.done, [Action::Open]);
        assert!(!fs::read_to_string(&p.0).unwrap().contains("desk"));
        assert!(goal("send a message saying hello").is_empty());
        assert!(goal("open secret123").is_empty());
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&p.0).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert!(load(&p.0, now()+WEEK).is_none() && !p.0.exists());
    }
    #[test]
    fn damaged_or_old_is_set_aside() {
        let p = path("broken");
        fs::create_dir_all(p.0.parent().unwrap()).unwrap();
        for data in ["{", r#"{"version":0}"#] {
            fs::write(&p.0, data).unwrap();
            assert!(load(&p.0, now()).is_none());
            assert!(!p.0.exists() && p.0.with_extension("bad").exists());
        }
    }
}
