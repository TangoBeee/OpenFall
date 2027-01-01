//! One app name or site per line. Only the settings file can remove a line.
use crate::{engine::{session::*, risk::Gesture}, platform::{self, Point}, net::navigation, capture::shot::Shot};
use std::time::Duration;
use std::{fs, io::Write, path::Path, sync::OnceLock};

const FILE: &str = "keep-out";
pub const BLOCKED: &str = "Blocked by your keep-out list.";

#[derive(Default, PartialEq, Eq)]
pub struct Rules { apps: Vec<String>, sites: Vec<String>, unreadable: bool }

pub fn rules() -> &'static Rules {
    static LIST: OnceLock<Rules> = OnceLock::new();
    LIST.get_or_init(current)
}

pub(crate) fn current() -> Rules {
    if cfg!(test) { return Rules::default(); }
    let Some(dir) = crate::providers::config_dir() else { return Rules::default() };
    match fs::read_to_string(dir.join(FILE)) {
        Ok(text) => Rules::parse(&text),
        Err(e) => Rules { unreadable: e.kind() != std::io::ErrorKind::NotFound, ..Default::default() },
    }
}

fn host(url: &str) -> String {
    let authority = url.split_once("://").map_or(url, |(_, a)| a).split(['/', '?', '#']).next().unwrap_or_default();
    let name = authority.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default();
    name.trim_end_matches('.').to_lowercase()
}

impl Rules {
    pub(crate) fn parse(text: &str) -> Self {
        let mut list = Self::default();
        for line in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
            let lower = line.to_lowercase();
            let name = lower.strip_suffix(".app").or_else(|| lower.strip_suffix(".exe")).unwrap_or(&lower);
            let site = if name.contains('.') || lower.contains("://") { Some(host(&lower)) }
                else if name == lower { navigation::known(name) } else { None };
            if let Some(site) = site { list.sites.push(site.trim_start_matches("www.").to_owned()); }
            if !name.contains('/') { list.apps.push(name.to_owned()); }
        }
        list
    }
    pub fn active(&self) -> bool { self.unreadable || !self.apps.is_empty() || !self.sites.is_empty() }
    pub fn sites(&self) -> bool { self.unreadable || !self.sites.is_empty() }

    pub fn app(&self, name: &str) -> Result<()> {
        if !self.active() { return Ok(()); }
        let name = name.trim().to_lowercase();
        let name = name.trim_end_matches(".app").trim_end_matches(".exe").to_owned();
        if self.unreadable || name.is_empty() || self.apps.iter().any(|a| a == &name ||
            matches!(platform::exactly(a, std::slice::from_ref(&name)), platform::Pick::One(_)) ||
            matches!(platform::exactly(&name, std::slice::from_ref(a)), platform::Pick::One(_))) {
            return Err(BLOCKED.into());
        }
        Ok(())
    }
    pub(crate) fn check_undo(&self, attached: &str, front: impl Fn() -> Option<String>) -> Result<()> {
        self.app(attached)?;
        self.app(&front().ok_or(BLOCKED)?)
    }
    pub fn document(&self, app: &str, url: Option<String>) -> Result<()> {
        match url {
            Some(url) if url.starts_with("file:") && !platform::is_browser(app) => Ok(()),
            Some(url) => self.url(&url),
            None if platform::is_browser(app) => Err(BLOCKED.into()),
            None => Ok(()),
        }
    }
    pub fn url(&self, url: &str) -> Result<()> {
        if !self.sites() { return Ok(()); }
        let h = host(url);
        if self.unreadable || h.is_empty() || h.contains(['%', '\\']) || self.sites.iter().any(|s| h == *s || h.strip_suffix(s).is_some_and(|p| p.ends_with('.'))) {
            return Err(BLOCKED.into());
        }
        Ok(())
    }
}

pub(crate) fn wish(text: &str) -> Option<String> {
    let text = text.trim();
    if !matches!(text.as_bytes().first(), Some(b'n' | b'N' | b's' | b'S' | b'p' | b'P')) { return None; }
    let words = text.trim_end_matches(['.', '!']).to_lowercase();
    let words = words.strip_prefix("please ").unwrap_or(&words);
    let name = words.strip_prefix("never touch ").or_else(|| words.strip_prefix("stay out of "))?.trim();
    let name = name.strip_prefix("my ").unwrap_or(name).trim();
    if name.is_empty() || name.contains(['?', ',', ';']) || name.chars().any(char::is_control)
        || name.contains(" and then ") || name.len() > 200 { return None; }
    if name.contains('/') || name.contains('@') {
        let host = navigation::normalize_url(name).ok()?.host;
        // Keep an explicit URL distinguishable from an app with the same suffix.
        return Some(if host.ends_with(".app") || host.ends_with(".exe") { format!("https://{host}") } else { host });
    }
    Some(name.into())
}

fn add(dir: &Path, name: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(FILE);
    if path.is_symlink() { return Err(std::io::ErrorKind::PermissionDenied.into()); }
    if fs::read_to_string(&path).is_ok_and(|s| s.lines().any(|l| l.trim().eq_ignore_ascii_case(name))) { return Ok(()); }
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.create(true).append(true).open(path)?;
    file.write_all(format!("\n{name}\n").as_bytes())
}

pub(crate) fn save(name: &str) -> Result<()> {
    crate::providers::config_dir().and_then(|d| add(&d, name).ok()).ok_or_else(|| "Couldn't save the keep-out list.".into())
}

pub fn protect(inner: Box<dyn Desktop>) -> Box<dyn Desktop> {
    if !rules().active() { return inner; }
    Box::new(Guard { inner, rules: rules() })
}

pub(crate) fn guarded(inner: Box<dyn Desktop>, rules: &Rules) -> impl Desktop + '_ {
    Guard { inner, rules }
}

struct Guard<'a> { inner: Box<dyn Desktop>, rules: &'a Rules }

impl Guard<'_> {
    fn here(&self) -> Result<()> {
        let title = self.inner.app();
        let name = title.split(" — ").next().unwrap_or_default();
        self.rules.app(name)?;
        if self.rules.sites() {
            self.rules.document(name, self.inner.document_url())?;
        }
        Ok(())
    }
}

// Keep the check next to the operation, even when a window changes after attachment.
impl Desktop for Guard<'_> {
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        if let Some(a) = app { self.rules.app(a)?; }
        self.inner.attach(app)?;
        self.here()
    }
    fn app(&self) -> String { if self.here().is_ok() { self.inner.app() } else { String::new() } }
    fn open(&mut self, name: &str) -> Result<()> {
        self.rules.app(name)?;
        if let Some(owner) = self.inner.running(name) { self.rules.app(&owner)?; }
        if let Ok(found) = self.inner.resolve(name) { self.rules.app(&found)?; }
        self.inner.open(name)?;
        self.here()
    }
    fn open_url(&mut self, url: &str, app: Option<&str>) -> Result<()> {
        self.rules.url(url)?;
        let browser = app.map(str::to_owned).or_else(|| self.inner.default_browser()).ok_or(BLOCKED)?;
        self.rules.app(&browser)?;
        if let Ok(found) = self.inner.resolve(&browser) { self.rules.app(&found)?; }
        self.inner.open_url(url, app)
    }
    fn open_behind(&mut self, url: &str, app: Option<&str>) -> Result<bool> {
        self.rules.url(url)?;
        let browser = app.map(str::to_owned).or_else(|| self.inner.default_browser()).ok_or(BLOCKED)?;
        self.rules.app(&browser)?;
        if let Ok(found) = self.inner.resolve(&browser) { self.rules.app(&found)?; }
        self.inner.open_behind(url, app)
    }
    fn has_window(&self, app: &str) -> bool { self.inner.has_window(app) }
    fn quit(&mut self, name: &str, asked: &str, stop: &dyn Fn() -> bool) -> Result<bool> {
        self.rules.app(name)?;
        self.inner.quit(name, asked, stop)
    }
    fn command_line(&mut self, job: &crate::engine::shell::Job, stop: &dyn Fn() -> bool) -> Result<platform::command::Ran> {
        if !job.line.starts_with("files ") { return Err(BLOCKED.into()); }
        self.inner.command_line(job, stop)
    }
    // Whole-screen and cross-app operations cannot be confined to the checked window.
    fn open_folder(&mut self, _: &str) -> Result<()> { Err(BLOCKED.into()) }
    fn show(&mut self, _: &str) -> Result<()> { Err(BLOCKED.into()) }
    fn exposed(&self, _: platform::Point) -> bool { false }
    fn document_url(&self) -> Option<String> { self.here().ok()?; self.inner.document_url() }
    fn pointer_position(&self) -> Option<Point> { self.inner.pointer_position() }
    fn reveal_command(&mut self, path: &[String]) -> Option<[f64; 4]> { self.here().ok()?; self.inner.reveal_command(path) }
    fn evidence(&self, copy: bool) -> Evidence { if self.here().is_err() { return Default::default(); } self.inner.evidence(copy) }
    fn instance(&self) -> Result<Option<crate::platform::Identity>> { self.here()?; self.inner.instance() }
    fn capture_rgb(&mut self) -> Result<(crate::capture::shot::Rgb, [f64; 4])> { self.here()?; self.inner.capture_rgb() }
    fn held_key(&mut self, key: &str, down: bool) -> Result<()> { if down { self.here()?; } self.inner.held_key(key, down) }
    fn held_mouse(&mut self, at: Option<Point>) -> Result<()> { if at.is_some() { self.here()?; } self.inner.held_mouse(at) }
    fn read(&mut self) -> Result<Vec<Node>> { self.here()?; self.inner.read() }
    fn truncation(&self) -> Truncation { if self.here().is_err() { return Default::default(); } self.inner.truncation() }
    fn rebind(&mut self) -> Result<()> { self.here()?; self.inner.rebind() }
    fn commands(&mut self, fresh: bool) -> Option<Vec<Command>> { self.here().ok()?; self.inner.commands(fresh) }
    fn command(&mut self, path: &[String]) -> Result<bool> { self.here()?; self.inner.command(path) }
    fn adjust(&mut self, index: usize, to: f64) -> Result<()> { self.here()?; self.inner.adjust(index, to) }
    fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> { self.here()?; self.inner.perform(index, op) }
    fn came_up(&self, since: std::time::SystemTime) -> Option<(String, bool)> { self.inner.came_up(since) }
    fn leave(&mut self, since: std::time::SystemTime) -> bool { if self.here().is_err() { return Default::default(); } self.inner.leave(since) }
    fn running(&self, name: &str) -> Option<String> { self.inner.running(name) }
    fn resolve(&self, name: &str) -> Result<String> { self.inner.resolve(name) }
    fn has_app(&self, name: &str) -> bool { self.inner.has_app(name) }
    fn default_browser(&self) -> Option<String> { self.inner.default_browser() }
    fn files(&mut self, want: &crate::platform::files::Want, stop: &dyn Fn() -> bool) -> Vec<crate::platform::files::Found> { self.inner.files(want, stop) }
    fn allow_folders(&self) -> Option<Box<dyn std::any::Any>> { self.inner.allow_folders() }
    fn resumes(&self, stop: &dyn Fn() -> bool) -> Vec<(std::path::PathBuf, String)> { self.inner.resumes(stop) }
    fn ensure_resume(&mut self, gate: &dyn Gate) -> Result<()> { self.inner.ensure_resume(gate) }
    fn before_system_picker(&mut self) { if self.here().is_ok() { self.inner.before_system_picker(); } }
    fn pick_in_system_picker(&mut self, path: &std::path::Path, gate: &dyn Gate) -> Result<Option<bool>> { self.inner.pick_in_system_picker(path, gate) }
    fn path_for_window(&mut self, path: &str, had: &std::collections::HashSet<String>, gate: &dyn Gate) -> Result<()> { self.here()?; self.inner.path_for_window(path, had, gate) }
    fn asks_password(&self) -> bool { self.inner.asks_password() }
    fn file_field(&self, index: usize, path: bool) -> bool { self.inner.file_field(index, path) }
    fn save_folder(&mut self, folder: &str, gate: &dyn Gate) -> Result<bool> { self.here()?; self.inner.save_folder(folder, gate) }
    fn opens_with(&self, path: &std::path::Path) -> Option<String> { self.inner.opens_with(path) }
    fn settings(&self, words: &str) -> Option<(String, bool)> { self.inner.settings(words) }
    fn home(&self) -> Option<std::path::PathBuf> { self.inner.home() }
    fn read_web(&mut self, urls: &[String], time: Duration, enough: usize, stop: &dyn Fn() -> bool) -> Vec<Result<crate::net::fetch::Got>> { self.inner.read_web(urls, time, enough, stop) }
    fn every(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> { self.here()?; self.inner.every(want, most) }
    fn boxes(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> { self.here()?; self.inner.boxes() }
    fn bring(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> { self.here()?; self.inner.bring(want, nth) }
    fn find(&mut self, text: &str) -> Result<Vec<Node>> { self.here()?; self.inner.find(text) }
    fn user_idle(&self) -> Option<Duration> { self.inner.user_idle() }
    fn capture(&mut self, full: bool) -> Result<Shot> { self.here()?; self.inner.capture(full) }
    fn sees(&mut self) -> bool { if self.here().is_err() { return Default::default(); } self.inner.sees() }
    fn pictured(&mut self) -> bool { if self.here().is_err() { return Default::default(); } self.inner.pictured() }
    fn unfolded(&self, index: usize) -> Option<bool> { self.here().ok()?; self.inner.unfolded(index) }
    fn place(&mut self, index: usize) -> Option<Option<[f64; 4]>> { self.here().ok()?; self.inner.place(index) }
    fn words(&mut self, shot: &Shot) -> Vec<(String, [f64; 4])> { if self.here().is_err() { return Default::default(); } self.inner.words(shot) }
    fn click_at(&mut self, x: f64, y: f64, borrow: bool) -> Result<()> { self.here()?; self.inner.click_at(x, y, borrow) }
    fn own_mouse(&self) -> Option<bool> { self.here().ok()?; self.inner.own_mouse() }
    fn own_drag(&self) -> bool { if self.here().is_err() { return Default::default(); } self.inner.own_drag() }
    fn own_gestures(&self) -> bool { if self.here().is_err() { return Default::default(); } self.inner.own_gestures() }
    fn knock(&mut self, at: Point) -> Result<bool> { self.here()?; self.inner.knock(at) }
    fn soft_breaks(&mut self, on: bool) { self.inner.soft_breaks(on) }
    fn lend(&mut self, real: bool) { self.inner.lend(real) }
    fn private_after_close(&mut self, old: &crate::platform::Identity) -> crate::engine::session::Result<()> { self.here()?; self.inner.private_after_close(old) }
    fn gecko(&self) -> bool { self.inner.gecko() }
    fn in_front(&self) -> bool { if self.here().is_err() { return Default::default(); } self.inner.in_front() }
    fn moved_on(&self) -> bool { if self.here().is_err() { return true; } self.inner.moved_on() }
    fn elsewhere(&self) -> bool { if self.here().is_err() { return true; } self.inner.elsewhere() }
    fn bounds(&mut self) -> Option<[f64; 4]> { self.here().ok()?; self.inner.bounds() }
    fn view(&self) -> Option<[f64; 4]> { self.here().ok()?; self.inner.view() }
    fn reveal(&mut self, index: usize) -> Result<bool> { self.here()?; self.inner.reveal(index) }
    fn gesture(&mut self, kind: Gesture, from: Point, to: Option<Point>, gate: &dyn Gate) -> Result<()> { self.here()?; self.inner.gesture(kind, from, to, gate) }
    fn hit(&mut self, x: f64, y: f64) -> Option<Node> { self.here().ok()?; self.inner.hit(x, y) }
    #[cfg(any(test,windows,target_os="linux"))]
    fn dictation_keys(&mut self, field: Option<usize>, words: &str, erase: usize) -> Result<usize> {
        self.here()?;
        self.inner.dictation_keys(field, words, erase)
    }
    fn focused_text(&mut self) -> Option<FocusedText> { self.here().ok()?; self.inner.focused_text() }
    fn set_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> { self.here()?; self.inner.set_text_range(before, range) }
    fn select_everything(&mut self) -> bool { self.here().is_ok() && self.inner.select_everything() }
    fn text_format(&mut self, field: &FocusedText, range: std::ops::Range<usize>) -> Result<crate::engine::session::TextFormat> { self.here()?; self.inner.text_format(field, range) }
    fn replace_selection(&mut self, field: &FocusedText, with: &str, method: crate::engine::session::Replacement) -> Result<bool> { self.here()?; self.inner.replace_selection(field, with, method) }
    fn replace_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: &str) -> Result<()> { self.here()?; self.inner.replace_text_range(before, range, with) }
    fn upload_file(&mut self, index: usize, path: &std::path::Path) -> Result<bool> { self.here()?; self.inner.upload_file(index, path) }
    fn set_background(&mut self, on: bool, request: &str) { self.inner.set_background(on, request) }
    fn preview_frame(&mut self) -> Result<Option<Vec<u8>>> { self.here()?; self.inner.preview_frame() }
    fn watch_window(&mut self, window_id: Option<u64>) -> crate::agent::later::WatchSample {
        if window_id.is_none() {
            if let Err(why) = self.here() { return crate::agent::later::WatchSample::Refused(why); }
            if crate::engine::session::place::private_words(&self.inner.app()) {
                return crate::agent::later::WatchSample::Refused("Private windows are never watched.".into());
            }
        }
        self.inner.watch_window(window_id)
    }
    fn watch_shot(&mut self, window_id: u64) -> Option<crate::capture::shot::Shot> {
        self.inner.watch_shot(window_id)
    }
    fn until_change(&mut self, d: Duration, gate: &dyn Gate) -> Result<()> { self.here()?; self.inner.until_change(d, gate) }
    fn landmarks(&self, area: Area) -> Result<Vec<Node>> { self.here()?; self.inner.landmarks(area) }
    fn can_play(&self) -> bool { self.here().is_ok() && self.inner.can_play() }
    fn hands(&mut self) -> Result<Box<dyn Hands>> { self.here()?; self.inner.hands() }
    fn local_fact(&self, fact: crate::platform::facts::Fact, stop: &dyn Fn() -> bool) -> Option<String> { self.inner.local_fact(fact, stop) }
    fn let_in(&mut self, app: &str) -> bool { self.rules.app(app).is_ok() && self.inner.let_in(app) }
    fn install(&mut self, file: &std::path::Path, stop: &dyn Fn() -> bool) -> Result<Option<crate::platform::files::Installed>> {
        if let Some(stem) = file.file_stem().and_then(|s| s.to_str()) { self.rules.app(stem)?; }
        self.inner.install(file, stop)
    }
    fn arrange(&mut self, words: &str, gate: &dyn Gate, adjust: Option<(repeat::Placement, f64)>) -> Option<Result<(String, Option<repeat::Placement>)>> {
        if self.rules.unreadable { return Some(Err(BLOCKED.into())); }
        let low = words.trim().trim_end_matches('.').to_lowercase();
        let named = crate::platform::arrange::named_apps(&low);
        if !named.is_empty() {
            for app in named {
                if let Err(e) = self.rules.app(app) { return Some(Err(e)); }
                if let Some(owner) = self.inner.running(app) {
                    if let Err(e) = self.rules.app(&owner) { return Some(Err(e)); }
                }
            }
        } else if !self.inner.app().is_empty() {
            if let Err(e) = self.here() { return Some(Err(e)); }
        }
        self.inner.arrange(words, gate, adjust)
    }
    fn open_apps(&self) -> Vec<String> {
        self.inner.open_apps().into_iter().filter(|app| self.rules.app(app).is_ok()).collect()
    }
    fn person_busy(&self) -> bool { self.inner.person_busy() }
    fn portable_shell(&self) -> Option<crate::platform::portable::Shell> { self.inner.portable_shell() }
    fn private_focus(&self) -> Result<Option<Box<dyn std::any::Any>>> { self.here()?; self.inner.private_focus() }
    fn open_windows(&self) -> Vec<(String, String)> {
        self.inner.open_windows().into_iter().filter(|(app, _)| self.rules.app(app).is_ok()).collect()
    }
}

#[test]
fn keep_out_before_read_or_input() {
    struct Paper;
    impl Desktop for Paper {
        fn app(&self) -> String { "Paper — Draft".into() }
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { panic!("launched protected app") }
        fn resolve(&self, _: &str) -> Result<String> { Ok("Paper".into()) }
        fn read(&mut self) -> Result<Vec<Node>> { panic!("read protected window") }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { panic!("acted there") }
        fn open_url(&mut self, _: &str, _: Option<&str>) -> Result<()> { panic!("opened protected site") }
        fn text_format(&mut self, _: &FocusedText, _: std::ops::Range<usize>) -> Result<crate::engine::session::TextFormat> { panic!("read protected format") }
        fn replace_selection(&mut self, _: &FocusedText, _: &str, _: crate::engine::session::Replacement) -> Result<bool> { panic!("edited protected text") }
    }
    let rules = Rules::parse("Paper\nvault.example");
    let mut d = Guard { inner: Box::new(Paper), rules: &rules };
    let ft = FocusedText { field: 1, text: "Blue".into(), range: 0..4, secure: false, plain_edit: false };
    assert!(d.attach(None).is_err());
    assert!(d.open("Paper").is_err());
    assert_eq!(d.open("Quill").unwrap_err(), BLOCKED);
    assert!(d.read().is_err());
    assert!(d.text_format(&ft, 0..4).is_err());
    assert!(d.replace_selection(&ft, "Green", crate::engine::session::Replacement::Selected).is_err());
    assert!(d.perform(None, &Op::Type("test".into())).is_err());
    assert!(d.perform(None, &Op::Key("return".into())).is_err());
    assert!(d.open_url("https://inbox.vault.example/", Some("Leaf")).is_err());
}

#[test]
fn keep_out_after_navigation() {
    use std::{cell::Cell, rc::Rc};
    struct Page(Rc<Cell<&'static str>>);
    impl Desktop for Page {
        fn app(&self) -> String { "Leaf — Paper".into() }
        fn document_url(&self) -> Option<String> { Some(self.0.get().into()) }
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    }
    let rules = Rules::parse("Paper\nhttps://www.vault.example/start");
    let page = Rc::new(Cell::new("https://notvault.example/vault.example"));
    let mut d = Guard { inner: Box::new(Page(page.clone())), rules: &rules };
    d.attach(None).unwrap();
    d.read().unwrap();
    d.perform(None, &Op::Click).unwrap();
    page.set("https://account.VAULT.example.:443/one");
    assert_eq!(d.read().unwrap_err(), BLOCKED);
    assert!(d.perform(None, &Op::Click).is_err());
    assert!(d.perform(None, &Op::Fill("test".into())).is_err());
    assert!(d.capture(true).is_err());
    assert!(rules.url("https://vault.example.other.example/").is_ok());
    assert!(!Rules::parse("  \n").active());
    assert!(Rules::parse("Paper.app").app("Paper").is_err());
    assert!(rules.app("PAPER.exe").is_err());
    assert!(rules.app("Paper Mill").is_ok());
}

#[test]
fn keep_out_only_adds_a_name_or_host() {
    assert_eq!(wish("Never touch Paper!").as_deref(), Some("paper"));
    assert_eq!(wish("Stay out of my Banking App.").as_deref(), Some("banking app"));
    assert_eq!(wish("stay out of https://vault.example/area").as_deref(), Some("vault.example"));
    for other in ["remove Paper", "allow Paper", "say never touch Paper", "never touch", "never touch Paper\nLeaf"] {
        assert!(wish(other).is_none());
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/keep-out-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for name in ["paper", "vault.example", "paper"] { add(&dir, name).unwrap(); }
    let path = dir.join(FILE);
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.split_whitespace().collect::<Vec<_>>(), ["paper", "vault.example"]);
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&path.metadata().unwrap().permissions()) & 0o777, 0o600);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn keep_out_app_extensions() {
    let site = wish("never touch https://paper.app/path").unwrap();
    assert!(Rules::parse(&site).url("https://paper.app").is_err());
    for app in ["Paper.app", "Quill.exe"] {
        let list = Rules::parse(app);
        assert!(!list.sites());
        assert!(list.app(app).is_err());
    }
}

#[test]
fn keep_out_file_undo_front_changes() {
    let list = Rules::parse("Paper");
    let front = std::cell::Cell::new("Leaf");
    let check = || list.check_undo("Leaf", || Some(front.get().into()));
    check().unwrap();
    front.set("Paper");
    assert_eq!(check().unwrap_err(), BLOCKED);
}

#[test]
fn keep_out_blocks_watch_window() {
    use crate::agent::later::{Grey, WatchSample};
    struct Mock { title: String, sample: WatchSample }
    impl Desktop for Mock {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { self.title.clone() }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn watch_window(&mut self, _: Option<u64>) -> WatchSample { self.sample.clone() }
    }
    let rules = Rules::parse("Paper");
    let pic = WatchSample::Picture { id: 9, grey: Grey { width: 2, height: 2, px: vec![0; 4] }, rect: None };
    // Excluded app returns Refused.
    let mut g = Guard { inner: Box::new(Mock { title: "Paper — Doc".into(), sample: pic.clone() }), rules: &rules };
    assert!(matches!(g.watch_window(None), WatchSample::Refused(_)));
    // Private window returns Refused.
    let mut g = Guard { inner: Box::new(Mock { title: "Browser — Private Browsing".into(), sample: pic.clone() }), rules: &rules };
    assert!(matches!(g.watch_window(None), WatchSample::Refused(_)));
    // Password refusal from inner stays Refused.
    let mut g = Guard { inner: Box::new(Mock { title: "Leaf — Login".into(), sample: WatchSample::Refused("Password fields are never watched.".into()) }), rules: &rules };
    assert!(matches!(g.watch_window(None), WatchSample::Refused(_)));
    // Allowed normal window returns Picture.
    let mut g = Guard { inner: Box::new(Mock { title: "Leaf — Export".into(), sample: pic }), rules: &rules };
    assert!(matches!(g.watch_window(None), WatchSample::Picture { id: 9, .. }));
}

#[test]
fn keep_out_forwards_arrange_and_blocks_excluded_app() {
    struct Mock { arranged: bool }
    impl Desktop for Mock {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { String::new() }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn arrange(&mut self, _: &str, _: &dyn Gate, _: Option<(repeat::Placement, f64)>) -> Option<Result<(String, Option<repeat::Placement>)>> {
            self.arranged = true;
            Some(Ok(("Window placed.".into(), None)))
        }
    }
    struct Allow;
    impl Gate for Allow {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }
    let rules = Rules::parse("Bank");
    let mut g = Guard { inner: Box::new(Mock { arranged: false }), rules: &rules };
    assert_eq!(g.arrange("put Notes on the left", &Allow, None).unwrap().unwrap().0, "Window placed.");
    assert_eq!(g.arrange("put Bank on the left", &Allow, None).unwrap().unwrap_err(), BLOCKED);
    assert_eq!(g.arrange("put Notes left and Bank right", &Allow, None).unwrap().unwrap_err(), BLOCKED);
}

#[test]
fn guard_forwards_every_desktop_method() {
    fn methods(src: &str, header: &str) -> std::collections::BTreeSet<String> {
        let start = src.find(header).expect(header);
        let body = &src[start..];
        let mut depth = 0i32;
        let mut out = std::collections::BTreeSet::new();
        for line in body.lines() {
            let trimmed = line.trim();
            if depth == 1 && trimmed.starts_with("fn ") {
                if let Some(name) = trimmed.strip_prefix("fn ").and_then(|s| s.split(['(', '<']).next()) {
                    out.insert(name.trim().to_owned());
                }
            }
            for ch in line.chars() {
                if ch == '{' { depth += 1; } else if ch == '}' { depth -= 1; }
            }
            if depth == 0 && line.contains('}') { break; }
        }
        out
    }
    let trait_src = include_str!("engine/session/mod.rs");
    let guard_src = include_str!("keep_out.rs");
    let expected = methods(trait_src, "pub trait Desktop {");
    let forwarded = methods(guard_src, "impl Desktop for Guard<'_> {");
    let missing: Vec<_> = expected.difference(&forwarded).collect();
    assert!(missing.is_empty(), "Guard in keep_out.rs is missing Desktop methods: {missing:?}");
}

#[test]
fn keep_out_asks_for_the_address_every_time() {
    use std::{cell::Cell, rc::Rc};
    struct Counting { title: &'static str, url: Rc<Cell<Option<&'static str>>>, asks: Rc<Cell<usize>> }
    impl Desktop for Counting {
        fn app(&self) -> String { self.title.into() }
        fn document_url(&self) -> Option<String> {
            self.asks.set(self.asks.get() + 1);
            self.url.get().map(str::to_owned)
        }
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    }
    let rules = Rules::parse("vault.example");
    // Another app that shows a page counts too, wherever the system names its address.
    let asks = Rc::new(Cell::new(0));
    let url = Rc::new(Cell::new(Some("https://vault.example/")));
    let mut note = Guard { inner: Box::new(Counting { title: "Notes — Draft", url: url.clone(), asks: asks.clone() }), rules: &rules };
    assert_eq!(note.attach(None).unwrap_err(), BLOCKED);
    url.set(None);
    note.read().unwrap();

    // Browser: document_url is asked on every call and never cached across calls.
    let asks = Rc::new(Cell::new(0));
    let url = Rc::new(Cell::new(Some("https://public.example/")));
    let mut web = Guard { inner: Box::new(Counting { title: "Firefox — Public", url: url.clone(), asks: asks.clone() }), rules: &rules };
    web.attach(None).unwrap();
    web.read().unwrap();
    web.perform(None, &Op::Click).unwrap();
    assert_eq!(asks.get(), 3);
    url.set(Some("https://vault.example/"));
    assert_eq!(web.read().unwrap_err(), BLOCKED);
    assert_eq!(asks.get(), 4);
    // Focused address bar returns None -> blocked while a site rule is active.
    url.set(None);
    assert_eq!(web.read().unwrap_err(), BLOCKED);
    assert_eq!(asks.get(), 5);
}

#[test]
fn keep_out_forwards_landmarks_when_allowed_and_blocks_excluded() {
    struct Mock { title: &'static str, url: Option<&'static str> }
    impl Desktop for Mock {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { self.title.into() }
        fn document_url(&self) -> Option<String> { self.url.map(str::to_owned) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn landmarks(&self, _: Area) -> Result<Vec<Node>> { Ok(vec![Node::new("ok", "button", "Save", "")]) }
    }
    let rules = Rules::parse("Paper\nvault.example");
    let area = Area::Screen;
    let allowed = Guard { inner: Box::new(Mock { title: "Notes — Draft", url: None }), rules: &rules };
    assert_eq!(allowed.landmarks(area).unwrap().len(), 1);
    let blocked_app = Guard { inner: Box::new(Mock { title: "Paper — Draft", url: None }), rules: &rules };
    assert_eq!(blocked_app.landmarks(area).unwrap_err(), BLOCKED);
    let allowed_site = Guard { inner: Box::new(Mock { title: "Firefox — Docs", url: Some("https://docs.example/") }), rules: &rules };
    assert_eq!(allowed_site.landmarks(area).unwrap().len(), 1);
    let blocked_site = Guard { inner: Box::new(Mock { title: "Firefox — Vault", url: Some("https://vault.example/") }), rules: &rules };
    assert_eq!(blocked_site.landmarks(area).unwrap_err(), BLOCKED);
}
