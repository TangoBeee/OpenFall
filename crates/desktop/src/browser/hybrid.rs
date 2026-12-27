//! One desktop for the agent with two ways in. Normally everything, websites included, goes
//! through the person's own apps and browser (`native`), where they are already signed in.
//!
//! OPENFALL_WEB=on sends websites to a separate Chromium window with Openfall's own profile
//! instead (`web`), read straight from the page. Browsers only allow that kind of control on
//! a profile of its own, so the person has to sign in there once per site. The agent, its
//! safety rules and its checks are the same for both; only reading and acting differ.
use super::web::{self, Web};
use crate::capture::shot::Shot;
use crate::engine::risk::Gesture;
use crate::engine::session::{Area, Desktop, FocusedText, Replacement, TextFormat, Gate, Hands, Node, Op, Result, Truncation};
use crate::platform::Point;
use crate::platform::Identity;
use std::time::Duration;

pub struct Hybrid {
    native: Box<dyn Desktop>,
    web: Option<Web>,
    on_web: bool,
}

impl Hybrid {
    pub fn new(native: Box<dyn Desktop>) -> Self {
        Self { native, web: None, on_web: false }
    }
    fn enabled() -> bool {
        matches!(std::env::var("OPENFALL_WEB").as_deref(), Ok("on" | "1" | "true"))
    }
    /// The web window, when it is the one in use.
    fn page(&mut self) -> Option<&mut Web> {
        if self.on_web { self.web.as_mut() } else { None }
    }
    fn is_web_app(&mut self, name: &str) -> bool {
        let n = name.trim().to_lowercase();
        let n = n.split(" — ").next().unwrap_or(&n).to_string();
        self.web.as_mut().is_some_and(|w| w.name.to_lowercase() == n && w.alive())
    }
}

impl Desktop for Hybrid {
    fn document_url(&self) -> Option<String> { if self.on_web { None } else { self.native.document_url() } }
    fn landmarks(&self, area: Area) -> Result<Vec<Node>> { self.native.landmarks(area) }
    fn exposed(&self, at: Point) -> bool { !self.on_web && self.native.exposed(at) }
    fn hands(&mut self) -> Result<Box<dyn Hands>> {
        if self.on_web { return Err("Playing live works in the person's own browser, not in the separate web window".into()) }
        self.native.hands()
    }
    fn view(&self) -> Option<[f64; 4]> {
        if self.on_web { None } else { self.native.view() }
    }
    fn bounds(&mut self) -> Option<[f64; 4]> {
        if self.on_web { None } else { self.native.bounds() }
    }
    fn place(&mut self, index: usize) -> Option<Option<[f64; 4]>> {
        if self.on_web { None } else { self.native.place(index) }
    }
    fn pointer_position(&self) -> Option<(f64, f64)> { if self.on_web { None } else { self.native.pointer_position() } }
    fn reveal_command(&mut self, path: &[String]) -> Option<[f64; 4]> { if self.on_web { None } else { self.native.reveal_command(path) } }
    fn evidence(&self, copy: bool) -> crate::engine::session::Evidence {
        if self.on_web && !copy { Default::default() } else { self.native.evidence(copy) }
    }
    fn commands(&mut self, fresh: bool) -> Option<Vec<crate::engine::session::Command>> {
        if self.on_web { None } else { self.native.commands(fresh) }
    }
    fn command(&mut self, path: &[String]) -> Result<bool> {
        if self.on_web { Err("Not in the separate web window".into()) } else { self.native.command(path) }
    }
    fn adjust(&mut self, index: usize, to: f64) -> Result<()> {
        if self.on_web { Err("Not in the separate web window".into()) } else { self.native.adjust(index, to) }
    }
    fn reveal(&mut self, index: usize) -> Result<bool> {
        if self.on_web { Ok(false) } else { self.native.reveal(index) }
    }
    fn boxes(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> {
        if self.on_web { Ok(None) } else { self.native.boxes() }
    }
    fn default_browser(&self) -> Option<String> {
        self.native.default_browser()
    }
    fn has_app(&self, name: &str) -> bool {
        self.native.has_app(name)
    }
    fn local_fact(&self, _fact: crate::platform::facts::Fact, _stop: &dyn Fn() -> bool) -> Option<String> { self.native.local_fact(_fact, _stop) }
    fn files(&mut self, want: &crate::platform::files::Want, stop: &dyn Fn() -> bool) -> Vec<crate::platform::files::Found> {
        self.native.files(want, stop)
    }
    fn opens_with(&self, path: &std::path::Path) -> Option<String> {
        self.native.opens_with(path)
    }
    fn arrange(&mut self, words: &str, gate: &dyn crate::engine::session::Gate, adjust: Option<(crate::engine::session::repeat::Placement, f64)>) -> Option<crate::engine::session::Result<(String, Option<crate::engine::session::repeat::Placement>)>> {
        self.native.arrange(words, gate, adjust)
    }
    fn settings(&self, words: &str) -> Option<(String, bool)> {
        self.native.settings(words)
    }
    fn home(&self) -> Option<std::path::PathBuf> {
        self.native.home()
    }
    fn command_line(&mut self, job: &crate::engine::shell::Job, stop: &dyn Fn() -> bool) -> Result<crate::platform::command::Ran> {
        self.native.command_line(job, stop)
    }
    fn read_web(&mut self, urls: &[String], time: std::time::Duration, enough: usize, stop: &dyn Fn() -> bool) -> Vec<Result<crate::net::fetch::Got>> {
        self.native.read_web(urls, time, enough, stop)
    }
    fn allow_folders(&self) -> Option<Box<dyn std::any::Any>> { self.native.allow_folders() }
    fn let_in(&mut self, app: &str) -> bool { self.native.let_in(app) }
    fn resumes(&self, stop: &dyn Fn() -> bool) -> Vec<(std::path::PathBuf, String)> { self.native.resumes(stop) }
    fn path_for_window(&mut self, path: &str, had: &std::collections::HashSet<String>, gate: &dyn Gate) -> Result<()> { self.native.path_for_window(path, had, gate) }
    fn install(&mut self, file: &std::path::Path, stop: &dyn Fn() -> bool) -> Result<Option<crate::platform::files::Installed>> { self.native.install(file, stop) }
    fn show(&mut self, what: &str) -> Result<()> {
        self.on_web = false;
        self.native.show(what)
    }
    fn instance(&self) -> Result<Option<Identity>> {
        if self.on_web { Ok(None) } else { self.native.instance() }
    }
    fn capture_rgb(&mut self) -> Result<(crate::capture::shot::Rgb, [f64; 4])> {
        if self.on_web { return Err("Native close-ups unavailable".into()) }
        self.native.capture_rgb()
    }
    fn held_key(&mut self, key: &str, down: bool) -> Result<()> {
        if self.on_web { return Err("Held keys are not used on web pages; use key".into()) }
        self.native.held_key(key, down)
    }
    fn held_mouse(&mut self, at: Option<Point>) -> Result<()> {
        if self.on_web { return Err("Hold and drag are not available on web pages yet".into()) }
        self.native.held_mouse(at)
    }
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        match app {
            Some(a) if self.is_web_app(a) => {
                self.on_web = true;
                Ok(())
            }
            Some(a) => {
                self.on_web = false;
                self.native.attach(Some(a))
            }
            // "The app in front": while working in the web window, that is still it.
            None if self.on_web && self.web.as_mut().is_some_and(Web::alive) => Ok(()),
            None => {
                self.on_web = false;
                self.native.attach(None)
            }
        }
    }
    fn app(&self) -> String {
        match (&self.web, self.on_web) {
            (Some(w), true) => w.app(),
            _ => self.native.app(),
        }
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        match self.page() {
            Some(w) => w.read(),
            None => self.native.read(),
        }
    }
    fn truncation(&self) -> Truncation {
        if self.on_web { Truncation::default() } else { self.native.truncation() }
    }
    fn rebind(&mut self) -> Result<()> {
        if self.on_web { Ok(()) } else { self.native.rebind() }
    }
    fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        match self.page() {
            Some(w) => w.perform(index, op),
            None => self.native.perform(index, op),
        }
    }
    fn open(&mut self, name: &str) -> Result<()> {
        if self.is_web_app(name) {
            self.on_web = true;
            if let Some(w) = self.web.as_mut() { w.front() }
            return Ok(());
        }
        self.on_web = false;
        self.native.open(name)
    }
    fn came_up(&self, since: std::time::SystemTime) -> Option<(String, bool)> { self.native.came_up(since) }
    fn leave(&mut self, since: std::time::SystemTime) -> bool { self.native.leave(since) }
    fn running(&self, name: &str) -> Option<String> { self.native.running(name) }
    fn quit(&mut self, name: &str, stop: &dyn Fn() -> bool) -> Result<bool> { self.native.quit(name, stop) }
    fn resolve(&self, name: &str) -> Result<String> {
        self.native.resolve(name)
    }
    fn open_url(&mut self, url: &str, app: Option<&str>) -> Result<()> {
        if Self::enabled() {
            // The named browser when it is Chromium; with no name, the web window in use or
            // an installed Chromium browser.
            let browser = match app {
                Some(a) => web::executable(a).map(|_| a.to_string()),
                None => self.web.as_ref().map(|w| w.name.clone()).or_else(web::default_browser),
            };
            if let Some(b) = browser {
                let reuse = self.web.as_mut().is_some_and(|w| w.name == b && w.alive());
                if reuse {
                    self.web.as_mut().unwrap().navigate(url)?;
                } else {
                    self.web = Some(Web::open(&b, url)?);
                }
                self.on_web = true;
                return Ok(());
            }
        }
        self.on_web = false;
        self.native.open_url(url, app)
    }
    fn open_folder(&mut self, folder: &str) -> Result<()> {
        self.on_web = false;
        self.native.open_folder(folder)
    }
    fn find(&mut self, text: &str) -> Result<Vec<Node>> {
        match self.page() {
            Some(w) => w.find(text),
            None => self.native.find(text),
        }
    }
    fn bring(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        if self.page().is_some() { Ok(None) } else { self.native.bring(want, nth) }
    }
    fn every(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> {
        if self.page().is_none() { return self.native.every(want, most); }
        let mut hits = self.read()?;
        hits.retain(|n| want(n));
        hits.truncate(most);
        // Its reader does not tell what is further down.
        Ok((hits, false))
    }
    fn user_idle(&self) -> Option<Duration> {
        self.native.user_idle()
    }
    fn sees(&mut self) -> bool {
        !self.on_web && self.native.sees()
    }
    fn pictured(&mut self) -> bool { !self.on_web && self.native.pictured() }
    fn words(&mut self, shot: &Shot) -> Vec<(String, [f64; 4])> {
        self.native.words(shot)
    }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        if self.on_web { return Err("Use the listed page elements; screenshots are not needed for web pages.".into()) }
        self.native.capture(full)
    }
    fn click_at(&mut self, x: f64, y: f64, borrow: bool) -> Result<()> {
        match self.page() {
            Some(w) => w.click_at(x, y),
            None => self.native.click_at(x, y, borrow),
        }
    }
    fn own_mouse(&self) -> Option<bool> {
        if self.on_web { Some(true) } else { self.native.own_mouse() }
    }
    fn own_drag(&self) -> bool { self.on_web || self.native.own_drag() }
    fn knock(&mut self, at: Point) -> Result<bool> { if self.on_web { Ok(false) } else { self.native.knock(at) } }
    fn soft_breaks(&mut self, on: bool) { if let Some(w) = self.web.as_mut() { w.soft = on; } self.native.soft_breaks(on) }
    fn lend(&mut self, real: bool) {
        self.native.lend(real)
    }
    fn private_after_close(&mut self, old: &crate::platform::Identity) -> crate::engine::session::Result<()> { if self.on_web { return Err("No native browser window.".into()); } self.native.private_after_close(old) }
    fn gecko(&self) -> bool { !self.on_web && self.native.gecko() }
    fn private_focus(&self) -> Result<Option<Box<dyn std::any::Any>>> { if self.on_web { Ok(None) } else { self.native.private_focus() } }
    fn in_front(&self) -> bool { self.on_web || self.native.in_front() }
    fn moved_on(&self) -> bool { !self.on_web && self.native.moved_on() }
    fn elsewhere(&self) -> bool {
        !self.on_web && self.native.elsewhere()
    }
    fn gesture(&mut self, kind: Gesture, from: Point, to: Option<Point>, gate: &dyn Gate) -> Result<()> {
        if self.on_web { return Err("Drag gestures are not available on web pages yet".into()) }
        self.native.gesture(kind, from, to, gate)
    }
    fn hit(&mut self, x: f64, y: f64) -> Option<Node> {
        if self.on_web { None } else { self.native.hit(x, y) }
    }
    fn focused_text(&mut self) -> Option<crate::engine::session::FocusedText> {
        if self.on_web { self.page()?.focused_range().map(|s| s.0) } else { self.native.focused_text() }
    }
    fn set_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> {
        if self.on_web { return self.page().ok_or("Page gone")?.select_range(before,range); }
        self.native.set_text_range(before, range)
    }
    fn text_format(&mut self, field: &FocusedText, range: std::ops::Range<usize>) -> Result<TextFormat> {
        if !self.on_web { return self.native.text_format(field,range); }
        self.page().and_then(Web::focused_range).filter(|(f,_)| f == field).map(|(_,style)| style).ok_or("Page selection changed.".into())
    }
    fn replace_selection(&mut self, field: &FocusedText, with: &str, method: Replacement) -> Result<bool> {
        if !self.on_web { return self.native.replace_selection(field,with,method); }
        if method != Replacement::Page { return Ok(false); }
        self.page().ok_or("Page gone")?.insert_selection(field,with)
    }
    fn replace_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: &str) -> Result<()> {
        if self.on_web { return Err("Range text editing unavailable in separate web window".into()); }
        self.native.replace_text_range(before, range, with)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::session::Session;
    struct Allow;
    impl Gate for Allow {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }
    /// The app always goes through here. What is not passed on falls back to the trait's own answer,
    /// "not on this system", without a word, while the tests of the system itself stay green.
    #[test]
    fn what_the_system_can_do_is_passed_on() {
        struct Able;
        impl Desktop for Able {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Game".into() }
            fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
            fn hands(&mut self) -> Result<Box<dyn Hands>> { Err("its own hands".into()) }
            fn view(&self) -> Option<[f64; 4]> { Some([1., 2., 3., 4.]) }
            fn bounds(&mut self) -> Option<[f64; 4]> { Some([0., 0., 5., 6.]) }
            fn reveal(&mut self, index: usize) -> Result<bool> { Ok(index == 7) }
            fn place(&mut self, index: usize) -> Option<Option<[f64; 4]>> { Some((index == 7).then_some([0., 0., 1., 1.])) }
            fn boxes(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> { Ok(Some(vec![])) }
            fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
            fn has_app(&self, name: &str) -> bool { name == "Its own" }
        }
        let mut desk = Hybrid::new(Box::new(Able));
        assert_eq!(desk.hands().err().as_deref(), Some("its own hands"));
        assert_eq!(desk.view(), Some([1., 2., 3., 4.]));
        assert_eq!((desk.bounds(), desk.reveal(7), desk.reveal(1)), (Some([0., 0., 5., 6.]), Ok(true), Ok(false)));
        assert_eq!((desk.place(7), desk.place(1)), (Some(Some([0., 0., 1., 1.])), Some(None)));
        assert_eq!((desk.boxes().unwrap().map(|b| b.len()), desk.default_browser().as_deref(), desk.has_app("Its own")), (Some(0), Some("Firefox"), true));
        // Read from the source itself: the next one that is forgotten shows here.
        let names = |source: &str, start: &str| -> Vec<String> {
            let source = source.replace("\r\n", "\n");
            let body = source.split_once(start).unwrap().1.split_once("\n}\n").unwrap().0.to_string();
            body.lines().filter_map(|l| Some(l.strip_prefix("    fn ")?.split(['(', '<']).next()?.to_string())).collect()
        };
        let here = names(include_str!("hybrid.rs"), "\nimpl Desktop for Hybrid {");
        let mut missing = names(include_str!("../engine/session/mod.rs"), "\npub trait Desktop {");
        assert!(missing.len() > 30 && here.len() > 25, "{missing:?} {here:?}");
        missing.retain(|n| !here.contains(n));
        assert!(missing.is_empty(), "answered by the trait and not by the system: {missing:?}");
        // In the separate web window neither belongs to what is in front.
        desk.on_web = true;
        assert!(desk.hands().err().unwrap().contains("separate web window") && desk.view().is_none());
        assert_eq!((desk.bounds(), desk.reveal(7), desk.place(7)), (None, Ok(false), None));
    }
    /// The whole agent path (session, safety checks, verification, settling) through the
    /// web lane, headless and in a throwaway profile. Opens example.com, so it needs the
    /// network and a Chromium browser:
    /// cargo test -p openfall agent_path_through_web -- --ignored --nocapture
    #[test]
    #[ignore]
    fn agent_path_through_web() {
        let Some(browser) = ["Google Chrome", "Google Chrome for Testing", "Microsoft Edge"].iter().find(|n| web::executable(n).is_some()).map(|n| n.to_string()) else { return };
        let dir = std::env::temp_dir().join(format!("of-web-agent-{}", std::process::id()));
        std::env::set_var("OPENFALL_WEB_DIR", &dir);
        std::env::set_var("OPENFALL_WEB", "on");
        std::env::set_var("OPENFALL_WEB_HEADLESS", "1");
        let mut s = Session::new(Box::new(Hybrid::new(Box::<crate::platform::Notes>::default())), false);
        let run = |s: &mut Session, line: &str| {
            let t = std::time::Instant::now();
            let out = crate::agent::run_local(s, &Allow, &[line.to_string()]);
            eprintln!("{line}: {:?} in {:?}", out.as_ref().map(|o| (&o.message, o.ok)), t.elapsed());
            out
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let out = run(&mut s, &format!("goto \"example.com\" in \"{browser}\"")).unwrap();
            assert!(out.ok, "{}", out.message);
            assert!(s.app().ends_with("— Example Domain"), "{}", s.app());
            let rows = s.rows();
            eprintln!("{}", rows.join("\n"));
            assert!(rows.iter().any(|r| r.contains("link") && r.contains("Learn more")), "{rows:?}");
            let out = run(&mut s, r#"click "Learn more""#).unwrap();
            assert!(out.ok, "{}", out.message);
            assert!(!s.app().ends_with("— Example Domain"), "the link opened its page: {}", s.app());
        }));
        let _ = std::process::Command::new("pkill").arg("-f").arg(dir.to_string_lossy().to_string()).status();
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&dir);
        if let Err(e) = result { std::panic::resume_unwind(e) }
    }
}
