//! What everyday requests do before a model is asked, through the whole route of a command: on a
//! made-up computer, with a stand-in for the model that only writes down what it was asked.
use super::*;
use crate::{cli::run::route, net::navigation::nearest, platform::{exactly, pick_error, rank, Pick}};
use std::sync::{Arc, Mutex};

#[path = "showing.rs"]
mod showing;

/// What is installed: no Zoom, Spotify or WhatsApp, and nothing of Google's but the browser.
fn apps() -> Vec<String> {
    ["Google Chrome", "Firefox", "Notes", "Calendar", "Maps", "Music", "News", "Photos", "Mail", "Messages", "Terminal", "Finder", "App Store",
        "System Settings", "Visual Studio Code", "Slack", "Photo Booth", "OpenShot Video Editor"].map(str::to_string).to_vec()
}

/// A shop's page is in front. Everything that reaches the computer is written down.
#[derive(Default)]
struct State { app: String, site: String, focus: &'static str, filled: Vec<(String, String)>, finding: bool, broken: bool, results: Option<String>, log: Vec<String>,
    /// What was typed in the address bar.
    bar: Option<String>,
    /// The site no longer has its results at the old address.
    moved: bool,
    /// It sends the head of its results first, and the results themselves some looks later.
    late: std::cell::Cell<u32>,
    /// The page is scrolled down: its search field is out of view.
    down: bool,
    /// The app in front was started just now.
    fresh: bool,
    /// What the pages of these sites are called. Others have their address for a title.
    titled: Vec<(&'static str, &'static str)>,
    /// What else can be read in the window.
    says: &'static str,
    /// More buttons in it.
    has: Vec<&'static str>,
    /// What this computer says of its sound, where that can be asked for.
    sound: &'static str,
    /// The apps that are open besides, and the one of them that asks about unsaved work first.
    quit_title: Option<String>,
    open: Vec<&'static str>, unsaved: &'static str,
    /// Focused text field content, selection range, and whether rich-text formatting stayed intact.
    text: Option<crate::engine::session::FocusedText>,
    formatting_kept: bool,
    rich: &'static str,
    /// Tabs exposed by the window itself, and which one is currently selected.
    exposes_tabs: bool,
    tabs: Vec<String>,
    active_tab: usize,
    /// Omit the default "Play" button from the mock page.
    no_play: bool,
    /// Simulated vertical scroll offset of the page.
    scroll_y: f64 }
impl State {
    fn visit(&mut self, url: &str) {
        self.site = url.trim_start_matches("https://").trim_end_matches('/').into();
        if let Some((_, q)) = url.split_once("?q=").filter(|_| !self.moved) {
            self.filled.push(("Search".into(), q.replace('+', " ")));
            self.results = Some(q.replace('+', " "));
        }
    }
}
struct Computer(Rc<RefCell<State>>);
impl Desktop for Computer {
    fn local_fact(&self, fact: crate::platform::facts::Fact, _: &dyn Fn() -> bool) -> Option<String> {
        Some(format!("fixture plum {fact:?}"))
    }
    fn has_app(&self, name: &str) -> bool { matches!(exactly(name, &apps()), Pick::One(_)) }
    fn resolve(&self, name: &str) -> Result<String> {
        match rank(name, &apps()) { Pick::One(n) => Ok(n), other => Err(pick_error(name, other, &apps())) }
    }
    fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        if let Some(a) = app { self.0.borrow_mut().app = a.into(); }
        Ok(())
    }
    fn instance(&self) -> Result<Option<crate::platform::Identity>> {
        Ok((self.0.borrow().exposes_tabs || self.0.borrow().text.is_some()).then(|| crate::platform::Identity::new(1,1,"Leaf".into(),"1".into())))
    }
    fn app(&self) -> String { let s = self.0.borrow(); format!("{} — {}", s.app, s.titled.iter().find(|t| s.site.starts_with(t.0)).map_or(s.site.as_str(), |t| t.1)) }
    fn open(&mut self, name: &str) -> Result<()> {
        let mut s = self.0.borrow_mut();
        if s.broken { return Err("The open command failed".into()); }
        s.log.push(format!("app {name}"));
        s.app = name.into();
        // A note is ready to be written in; other apps start with no field chosen.
        s.focus = if name == "Notes" { "Note" } else { "" };
        Ok(())
    }
    fn leave(&mut self, _: std::time::SystemTime) -> bool {
        let mut s = self.0.borrow_mut();
        if s.fresh { let line = format!("left {}", s.app); s.log.push(line); (s.fresh, s.app) = (false, "Finder".into()); return true; }
        false
    }
    fn home(&self) -> Option<std::path::PathBuf> { Some("/nowhere".into()) }
    fn command_line(&mut self, job: &crate::engine::shell::Job, _: &dyn Fn() -> bool) -> Result<crate::platform::command::Ran> {
        let mut s = self.0.borrow_mut();
        if s.sound.is_empty() { return Err("Commands are not run on this system. Do it by hand.".into()); }
        s.log.push(job.line.clone());
        Ok(crate::platform::command::Ran { out: format!("{}\n", if job.line.contains("get volume") { s.sound } else { "" }).into_bytes(), code: Some(0), ..Default::default() })
    }
    fn running(&self, name: &str) -> Option<String> {
        let s = self.0.borrow();
        if s.titled.iter().any(|(_, title)| title.eq_ignore_ascii_case(name)) { return Some(s.app.clone()); }
        let one = s.open.iter().copied().chain([s.app.as_str()]).find(|n| n.eq_ignore_ascii_case(name)).map(str::to_string);
        one
    }
    fn quit(&mut self, name: &str, asked: &str, _: &dyn Fn() -> bool) -> Result<bool> {
        let mut s = self.0.borrow_mut();
        s.quit_title = Some(asked.into());
        s.log.push(format!("quit {name}"));
        if s.unsaved == name { return Ok(false); }
        s.open.retain(|n| *n != name);
        if s.app == name { s.app = "Finder".into(); }
        Ok(true)
    }
    fn open_folder(&mut self, folder: &str) -> Result<()> {
        let mut s = self.0.borrow_mut();
        s.log.push(format!("folder {folder}"));
        (s.app, s.site) = ("Finder".into(), folder.into());
        Ok(())
    }
    fn open_url(&mut self, url: &str, app: Option<&str>) -> Result<()> {
        let mut s = self.0.borrow_mut();
        s.visit(url);
        if s.exposes_tabs { s.tabs.push("New page".into()); s.active_tab = 1; }
        let line = format!("site {}{}", s.site, app.map(|a| format!(" in {a}")).unwrap_or_default());
        s.log.push(line);
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        let s = self.0.borrow();
        let web = crate::platform::is_browser(&s.app);
        let mut out: Vec<Node> = vec![];
        let mut put = |role: &str, name: &str| {
            let value = if name == "Address" { s.bar.as_deref().unwrap_or(&s.site) } else { s.filled.iter().rev().find(|f| f.0 == name).map_or("", |f| &f.1) };
            let mut n = Node::new(format!("{role} {name}"), role, name, value);
            if out.iter().any(|x| x.key == n.key) { n.key.push_str(&format!(" #{}", out.len())); }
            (n.click, n.edit) = (matches!(role, "button" | "link"), role == "textfield");
            n.focused = n.edit && s.focus == name;
            n.toolbar = web && matches!(name, "Address" | "Find in page");
            let y = 40. * out.len() as f64 + 60. - if n.toolbar { 0. } else { s.scroll_y };
            n.rect = Some([20., y, 200., 24.]);
            out.push(n);
        };
        if web { put("textfield", "Address"); }
        if s.finding { put("textfield", "Find in page"); }
        for (role, name) in [("button", "Save"), ("button", "Play"), ("link", "Sign in"), ("button", "Sign in"), ("link", "Pricing"), ("link", "Blue shirts"),
            ("link", "First video of the week"), ("textfield", "Search"), ("textfield", "Comment"), ("textfield", "Note")] {
            if !(s.down && name == "Search") && !(s.no_play && name == "Play") { put(role, name); }
        }
        put("text", &format!("{} changes", s.log.len()));
        if !s.says.is_empty() { put("text", s.says); }
        for name in &s.has { put("button", name); }
        // Each site has a page of its own.
        if web && !s.site.is_empty() { for i in 1..6 { put("text", &format!("Line {i} of {}", s.site)); } }
        // What a search brought.
        if let Some(q) = &s.results {
            if s.late.get() == 0 { for i in 1..6 { put("link", &format!("Result {i}: {q}")); } }
            else { for t in ["Results for", "About", "Sort"] { put("text", &format!("{t} {q}")); } s.late.set(s.late.get() - 1); }
        }
        for (i, title) in s.tabs.iter().enumerate() {
            let mut n = Node::new(format!("tab {title}"), "tab", title, if i == s.active_tab { "selected" } else { "" });
            n.click = true;
            n.toolbar = web;
            n.rect = Some([20. + 120. * i as f64, 12., 110., 24.]);
            out.push(n);
        }
        Ok(out)
    }
    fn truncation(&self) -> Truncation { let s = self.0.borrow(); Truncation { below: if s.results.is_some() && s.late.get() == 0 { 9 } else { 0 }, above: usize::from(s.down), ..Default::default() } }
    fn gesture(&mut self, kind: Gesture, (x, y): Point, _: Option<Point>, _: &dyn Gate) -> Result<()> {
        let rows = self.read()?;
        let n = rows.iter().find(|n| n.rect.is_some_and(|[a, b, w, h]| x == a + w/2. && y == b + h/2.)).ok_or("Missed control")?;
        self.0.borrow_mut().log.push(format!("{kind:?} {}", n.name));
        Ok(())
    }
    fn focused_text(&mut self) -> Option<crate::engine::session::FocusedText> {
        self.0.borrow().text.clone()
    }
    fn set_text_range(&mut self, _before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> {
        let mut s = self.0.borrow_mut();
        let ft = s.text.as_mut().ok_or("No focused text")?;
        if ft.secure { return Err("Never edit password fields".into()); }
        ft.range = range.clone();
        s.log.push(format!("select_range {}..{}", range.start, range.end));
        Ok(())
    }
    fn text_format(&mut self, _: &FocusedText, _: std::ops::Range<usize>) -> Result<TextFormat> {
        let s = self.0.borrow();
        if s.rich.is_empty() { return Err("Unsupported".into()); }
        Ok(TextFormat::Style(s.formatting_kept.to_string()))
    }
    fn replace_selection(&mut self, field: &FocusedText, with: &str, method: Replacement) -> Result<bool> {
        let mut s = self.0.borrow_mut();
        let path = match method { Replacement::Selected => "selected", Replacement::Typing => "typing", Replacement::Page => "page", Replacement::Dictation => "dictation" };
        s.log.push(format!("attempt {path}"));
        if s.rich == "moved" { s.text.as_mut().unwrap().field += 1; return Ok(false); }
        if s.rich == "changed" { s.formatting_kept = !s.formatting_kept; }
        else if s.rich != path { return Ok(false); }
        drop(s);
        self.replace_text_range(field,field.range.clone(),with)?;
        Ok(true)
    }
    fn replace_text_range(&mut self, _before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: &str) -> Result<()> {
        let mut s = self.0.borrow_mut();
        let ft = s.text.as_mut().ok_or("No focused text")?;
        if ft.secure { return Err("Never edit password fields".into()); }
        ft.text.replace_range(range.clone(), with);
        let end = range.start + with.len();
        ft.range = range.start..end;
        s.log.push(format!("replace_range {}..{}", range.start, range.end));
        Ok(())
    }
    fn perform(&mut self, at: Option<usize>, op: &Op) -> Result<()> {
        let name = at.map(|i| self.read().unwrap()[i].name.clone()).unwrap_or_default();
        let mut s = self.0.borrow_mut();
        s.log.push(match op {
            Op::Click => format!("click {name}"),
            Op::Fill(t) => format!("fill {name}={t}"),
            Op::Type(t) => format!("type {t}"),
            Op::Key(k) => format!("key {k}"),
            Op::Scroll(n) => format!("scroll {n}"),
            Op::Focus => format!("focus {name}"),
        });
        match op {
            Op::Click => {
                if let Some(i) = s.tabs.iter().position(|t| t == &name) {
                    s.active_tab = i;
                }
            }
            Op::Focus => s.focus = if name == "Address" { "Address" } else { s.focus },
            Op::Fill(t) if name == "Address" => s.bar = Some(t.clone()),
            Op::Key(k) if k == "return" => if let Some(to) = s.bar.take() { s.down = false; s.visit(&to) },
            Op::Scroll(n) => {
                if *n < 0 { s.down = false; }
                s.scroll_y += if *n > 0 { 120. } else { -120. };
            }
            Op::Fill(t) => {
                // What is written in has the cursor.
                s.focus = ["Search", "Comment", "Note"].into_iter().find(|f| *f == name).unwrap_or(s.focus);
                s.formatting_kept = false;
                s.filled.push((name, t.clone()));
            }
            Op::Key(k) if k.ends_with("+f") => (s.finding, s.focus) = (true, "Find in page"),
            Op::Key(k) if k == "enter" => {
                s.results = s.filled.iter().rev().find(|f| f.0 == "Search").map(|f| f.1.clone());
                // The results have an address of their own.
                if let Some(q) = s.results.clone().filter(|_| !s.site.is_empty()) { s.site = format!("{}/results?q={}", s.site.split('/').next().unwrap(), q.replace(' ', "+")); }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Writes down what it is asked and calls everything done.
pub(super) struct StandIn(pub(super) Arc<Mutex<Vec<String>>>);
impl crate::providers::Model for StandIn {
    fn label(&self) -> String { "stand-in".into() }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.0.lock().unwrap().push(user.into());
        on_text("done \"ok\"");
        Ok("done \"ok\"".into())
    }
}

/// The same with replies of its own, one after the other.
struct Replies(Arc<Mutex<Vec<String>>>, Vec<&'static str>);
impl crate::providers::Model for Replies {
    fn label(&self) -> String { "replies".into() }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        let mut asked = self.0.lock().unwrap();
        let reply = self.1.get(asked.len()).copied().unwrap_or("done \"ok\"");
        asked.push(user.into());
        on_text(reply);
        Ok(reply.into())
    }
}

/// One command from the bar: the computer it ran on, how it ended, and what the model was asked.
struct Command { session: Session, state: Rc<RefCell<State>>, provider: &'static str, open: Option<(String, String)> }
impl Command {
    fn new() -> Self {
        let state = Rc::new(RefCell::new(State { app: "Firefox".into(), site: "shop.example".into(), focus: "Comment", ..Default::default() }));
        Command { session: Session::new(Box::new(Computer(state.clone())), false), state, provider: "stand-in", open: None }
    }
    fn say(&mut self, text: &str) -> (Result<crate::agent::Outcome>, Option<String>) {
        let (out, first) = self.ask(text);
        (out, first.map(|p| p.split("\n\nNow: ").next().unwrap().split_once("Request: ").unwrap().1.to_string()))
    }
    /// The same with all that the model was asked.
    fn ask(&mut self, text: &str) -> (Result<crate::agent::Outcome>, Option<String>) {
        let asked = Arc::new(Mutex::new(vec![]));
        let model = StandIn(asked.clone());
        let warm = std::thread::spawn(move || Ok(Box::new(model) as Box<dyn crate::providers::Model + Send>));
        let _ = self.session.attach(None, &Allow);
        let out = route(&mut self.session, &Allow, text, Some(warm), self.provider, &[], self.open.as_ref(), false);
        let first = asked.lock().unwrap().first().cloned();
        (out, first)
    }
    fn did(&self) -> String { self.state.borrow().log.join(", ") }
    /// What was said at the end, how often a model that replies with this was asked, and what this command did.
    fn with(&mut self, text: &str, replies: &[&'static str], heard: bool) -> (String, usize, String) {
        let asked = Arc::new(Mutex::new(vec![]));
        let model = Replies(asked.clone(), replies.to_vec());
        let warm = std::thread::spawn(move || Ok(Box::new(model) as Box<dyn crate::providers::Model + Send>));
        let _ = self.session.attach(None, &Allow);
        self.state.borrow_mut().log.clear();
        let (provider, open) = (self.provider, self.open.clone());
        let out = crate::agent::with_history(&mut self.session, text, |s| route(s, &Allow, text, Some(warm), provider, &[], open.as_ref(), heard));
        let turns = asked.lock().unwrap().len();
        (out.map_or_else(|e| e, |o| o.message.split(" · ").next().unwrap().to_string()), turns, self.did())
    }
}
fn cmd(key: &str) -> String { format!("key {}+{key}", if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }) }

/// What code did by itself on a page in the browser, and what was left for the model. Empty
/// means nothing.
fn check(cases: &[(&str, &str, &str)]) { check_in("Firefox", cases); }
fn check_in(app: &str, cases: &[(&str, &str, &str)]) {
    at_once(cases, |(said, did, left)| {
        let mut c = Command::new();
        c.state.borrow_mut().app = app.into();
        let (out, asked) = c.say(said);
        assert!(out.is_ok(), "{said}: {:?}", out.err());
        assert_eq!(c.did(), *did, "{said}");
        let asked = asked.unwrap_or_default();
        assert_eq!(asked.lines().next().unwrap_or_default(), *left, "{said}");
        assert_eq!(asked.contains("\n(Already done: "), !did.is_empty() && !left.is_empty(), "{said}: {asked}");
    });
}
/// Each case has stand-ins of its own and mostly waits, so none waits for the one before it.
pub(super) fn at_once<T: Sync>(cases: &[T], check: impl Fn(&T) + Sync) {
    std::thread::scope(|all| for case in cases { let check = &check; all.spawn(move || check(case)); });
}
fn left_to_the_model(all: &[&str]) { check(&all.iter().map(|said| (*said, "", *said)).collect::<Vec<_>>()); }

#[test]
fn an_app_opens_by_its_own_name_only() {
    check(&[
        ("switch to slack", "app Slack", ""), ("open the app store", "app App Store", ""), ("open settings", "app System Settings", ""),
        ("open vs code", "app Visual Studio Code", ""), ("open chrome", "app Google Chrome", ""), ("open the app Notes", "app Notes", ""),
        ("open finder", "app Finder", ""), ("open calendar", "app Calendar", ""), ("open the news", "app News", ""), ("open maps", "app Maps", ""),
        ("open photos", "app Photos", ""), ("launch photo booth", "app Photo Booth", ""), ("Please open Notes!", "app Notes", ""), ("open \"Photo Booth\"", "app Photo Booth", ""),
        ("open system settings and turn on dark mode", "app System Settings", "turn on dark mode"),
        ("open notes and write a shopping list with milk and eggs", "app Notes", "write a shopping list with milk and eggs"),
        ("open terminal and run ls", "app Terminal", "run ls"), ("open music and play something", "app Music", "play something"),
        ("open mail and archive the newsletters", "app Mail", "archive the newsletters"), ("open messages and text mum hello", "app Messages", "text mum hello"),
    ]);
    left_to_the_model(&["start a timer for the pasta", "start a new game", "start the video", "launch a new game", "switch to the second tab",
        "switch to the other window", "start a zoom meeting", "close slack", "open my email", "open a new note", "open a new document", "open studio code"]);
}

#[test]
fn a_site_opens_by_a_name_everybody_knows_or_by_its_address() {
    let amazon = format!("site {}", nearest("amazon.com"));
    check_in("Mail", &[
        ("open chess.com and start playing with a bot", "site chess.com", "start playing with a bot"),
        ("visit bbc.com", "site bbc.com", ""), ("open chess dot com", "site chess.com", ""), ("go to youtube", "site youtube.com", ""), ("open You Tube", "site youtube.com", ""),
        ("open gmail", "site mail.google.com", ""), ("open twitter", "site x.com", ""), ("open figma", "site figma.com", ""), ("open zomato", "site zomato.com", ""),
        ("open google calendar", "site calendar.google.com", ""), ("open google maps and find a petrol pump near me", "site maps.google.com", "find a petrol pump near me"),
        ("open whatsapp and message mum", "site web.whatsapp.com", "message mum"), ("open spotify and play kesariya", "site open.spotify.com, fill Search=kesariya, key enter", "play kesariya"),
        ("launch spotify", "site open.spotify.com", ""), ("start zoom", "site zoom.com", ""), ("open zoom and start a meeting", "site zoom.com", "start a meeting"),
        ("open youtube and play tum hi ho", "site youtube.com, fill Search=tum hi ho, key enter", "play tum hi ho"), ("open netflix and play the next episode", "site netflix.com", "play the next episode"),
        ("open instagram and like the first post", "site instagram.com", "like the first post"),
        ("open linkedin and accept the first request", "site linkedin.com", "accept the first request"),
        ("go to github and open the latest issue", "site github.com", "open the latest issue"),
        ("open swiggy and order biryani", "site swiggy.com, fill Search=biryani, key enter", "order biryani"), ("open swiggy and open cart", "site swiggy.com", "open cart"),
        ("open amazon", &amazon, ""), ("open amazon and add a pen to my cart", &format!("{amazon}, fill Search=pen, key enter"), "add a pen to my cart"),
        ("open amazon and add the cheapest one to my cart", &amazon, "add the cheapest one to my cart"),
        ("open firefox and go to github", "site github.com in Firefox", ""), ("open chrome, open github.com and star it", "site github.com in Google Chrome", "star it"),
    ]);
}

/// With whatever politeness around it, and in words of their own: no model is asked.
#[test]
fn what_is_to_be_opened_may_be_said_in_many_ways() {
    check_in("Mail", &[
        ("Hey, can you open up Notes now? Thank you.", "app Notes", ""), ("yeah bring up the photo booth app again", "app Photo Booth", ""), ("switch over to slack please", "app Slack", ""),
        ("open the browser", "app Firefox", ""), ("open my browser and go to github", "site github.com in Firefox", ""), ("open youtube in chrome", "site youtube.com in Google Chrome", ""),
        ("open notes, mail and calendar", "app Notes, app Mail, app Calendar", ""), ("open youtube and gmail", "site youtube.com, site mail.google.com in Firefox", ""), ("open chrome, youtube and gmail", "site youtube.com in Google Chrome, site mail.google.com in Google Chrome", ""),
        ("YouTube.", "site youtube.com", ""), ("photo booth please", "app Photo Booth", ""), ("the notes app", "app Notes", ""), ("can you take me to youtube real quick", "site youtube.com", ""),
        ("hey, now open notes and write a poem", "app Notes", "write a poem"), ("alright, open up github and star the first one", "site github.com", "star the first one"),
    ]);
    // A word that may be a command here, or a part of this window.
    left_to_the_model(&["notes", "messages", "zoom", "go to messages", "show me my photos", "open my calendar", "open notes in chrome", "open youtube on my phone"]);
}

/// Whether a sentence was meant for Openfall is for the agent to say, when that is in doubt.
#[test]
fn nothing_is_done_about_a_sentence_in_doubt_before_the_agent_said_so() {
    at_once(&["open notes", "youtube", "click save", "search amazon for a pen", "take the pen out of my amazon cart", "open chrome and open github", "copy that"], |said| {
        let mut c = Command::new();
        let asked = Arc::new(Mutex::new(vec![]));
        let model = StandIn(asked.clone());
        let warm = std::thread::spawn(move || Ok(Box::new(model) as Box<dyn crate::providers::Model + Send>));
        let _ = c.session.attach(None, &Allow);
        let _ = route(&mut c.session, &Allow, said, Some(warm), "stand-in", &[], None, true);
        assert_eq!(c.did(), "", "{said}");
        assert!(asked.lock().unwrap().first().is_some_and(|p| p.contains(said) && !p.contains("Already done")), "{said}");
    });
}

#[test]
fn an_answer_that_opens_something_is_told_whole() {
    let mut c = Command::new();
    c.open = Some(("write a poem".into(), "Shall I write it in Notes?".into()));
    let asked = c.ask("yes, open notes").1.unwrap();
    assert_eq!(c.did(), "app Notes");
    assert!(asked.contains("yes, open notes\n(Already done: opened notes. Do only the rest.)"), "{asked}");
}

#[test]
fn a_folder_that_everybody_has_opens_at_once() {
    if !crate::platform::folder_path("Downloads").is_some_and(|p| p.is_dir()) { return; }
    check(&[("open the downloads folder", "folder Downloads", ""), ("open my downloads folder", "folder Downloads", ""), ("take me to my downloads folder", "folder Downloads", ""), ("open my downloads", "folder Downloads", "")]);
}

#[test]
fn an_ordinary_word_is_no_website() {
    left_to_the_model(&["open cart", "open my cart", "open downloads", "open the menu", "open the first email", "open the second result",
        "open the last file I worked on", "open the website of the indian railways", "open budget.xlsx", "open sunrise",
        "go to settings", "go to sleep", "go to the next page", "go to my orders", "visit my profile", "visit london"]);
}

#[test]
fn a_key_is_pressed_when_nothing_else_can_be_meant() {
    let (tab, close, copy, save, undo, reload) = (cmd("t"), cmd("w"), cmd("c"), cmd("s"), cmd("z"), cmd("r"));
    let (back, end) = if cfg!(target_os = "macos") { (cmd("["), cmd("down")) } else { ("key alt+left".into(), cmd("end")) };
    check(&[
        ("right click on save", "RightClick Save", ""), ("double-click Play", "DoubleClick Play", ""),
        ("open a new tab", &tab, ""), ("new tab", &tab, ""), ("close this tab", &close, ""), ("copy", &copy, ""), ("undo", &undo, ""),
        ("reload", &reload, ""), ("refresh the page", &reload, ""), ("go back", &back, ""), ("scroll to the bottom", &end, ""), ("scroll down", "scroll 1", ""), ("scroll down 3", "scroll 3", ""),
        ("press enter", "key enter", ""), ("hit enter", "key enter", ""), ("press escape", "key escape", ""), ("scroll down 2 and type \"x\"", "scroll 2, type x", ""),
        // However it is said.
        ("Hey, can you close this tab please?", &close, ""), ("open another tab", &tab, ""), ("refresh this page now", &reload, ""), ("go back please", &back, ""), ("scroll down a bit", "scroll 1000", ""), ("could you scroll up a little", "scroll -1000", ""),
        ("press the enter key", "key enter", ""), ("hit tab twice", "key tab, key tab", ""), ("undo the last change", &undo, ""), ("go to the bottom of the page", &end, ""),
    ]);
    left_to_the_model(&["scroll down to the comments", "scroll until you see the price", "go back to the home page", "right click on sign in", "redo it",
        "close all tabs", "copy the first paragraph", "save this as a pdf", "new note"]);
    // The keys that Windows and Linux have for it; on a Mac it is in the menu.
    if cfg!(target_os = "macos") { left_to_the_model(&["close the window", "zoom in"]); }
    else { check(&[("close the window", "key alt+f4", ""), ("zoom in", "key ctrl+=", "")]); }
    // Those keys mean something else in an app that is no browser, and the other way around.
    check_in("Notes", &[("save", &save, ""), ("reload", "", "reload"), ("new tab", "", "new tab"), ("open notes and save it", &format!("app Notes, {save}"), "")]);
}

/// A field that does not know the key for "select all" has its text selected all the same, but no terminal has.
#[test]
fn everything_is_selected_where_the_key_does_nothing() {
    for (app, secure, selects) in [("Notes", false, true), ("Terminal", false, false), ("Notes", true, false)] {
        let mut c = Command::new();
        (c.session.user_request, c.session.mode) = ("select all".into(), crate::engine::session::Mode::Run);
        {
            let mut s = c.state.borrow_mut();
            s.app = app.into();
            s.text = Some(crate::engine::session::FocusedText { field: 1, text: "violet sky".into(), range: 10..10, secure, plain_edit: false });
        }
        c.session.observe(None, &Allow).unwrap();
        let out = c.session.run(&Step::Key { keys: if cfg!(target_os = "macos") { "cmd+a" } else { "ctrl+a" }.into() }, &Allow);
        assert_eq!(c.state.borrow().text.as_ref().unwrap().range == (0..10), selects, "{app} {secure}: {out:?}");
    }
}

/// The keys that close a window on Windows and Linux go out when that is what was asked, and only then.
#[test]
fn a_window_is_closed_by_its_keys_when_that_was_asked() {
    for (said, closes) in [("close the window", true), ("close this tab", false), ("make a note of this", false)] {
        let mut c = Command::new();
        (c.session.user_request, c.session.mode) = (said.into(), crate::engine::session::Mode::Run);
        c.session.observe(None, &Allow).unwrap();
        let _ = c.session.run(&Step::Key { keys: "alt+f4".into() }, &Allow);
        assert_eq!(c.did().contains("alt+f4"), closes, "{said}: {}", c.did());
    }
}

#[test]
fn ordinal_counts_only_buttons_with_the_given_name() {
    let mut c = Command::new();
    c.state.borrow_mut().has.extend(["Other", "Save"]);
    let (out, asked) = c.ask("click the second Save button");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.state.borrow().log, ["click Save"]);
    let second = c.session.numbered_name("second Save button").unwrap();
    assert_ne!(Some(second), c.session.numbered_name("first Save button"));
    assert_eq!(Some(second), c.session.numbered_name("last Save button"));
    for label in ["third Save button", "second Save link", "second Sa button", "second button"] {
        assert_eq!(c.session.numbered_name(label), None);
    }
}

#[test]
fn a_control_is_pressed_by_its_whole_name_when_there_is_one() {
    check(&[("click save", "click Save", ""), ("click play", "click Play", ""), ("press play", "click Play", ""), ("press the play button", "click Play", ""),
        ("click on the pricing link", "click Pricing", ""), ("Hey, click save now", "click Save", ""), ("can you press the save button for me?", "click Save", ""),
        // Its name and nothing else.
        ("save", "click Save", ""), ("pricing please", "click Pricing", ""), ("save button", "click Save", ""), ("Play", "click Play", "")]);
    // Two of them, a part of a name, a place in a list, a look.
    left_to_the_model(&["click on sign in", "click on the blue button", "click on the second result", "click the first video", "click the link that says pricing",
        "tap the heart", "press the red button", "click it", "sign in", "comment", "first video"]);
}

/// A player in view is worked by its own buttons, whatever words are used for them. Without one, or
/// with two things to play, it is for the model.
#[test]
fn a_player_in_view_is_worked_by_its_own_buttons() {
    let did = |said: &str, has: &[&'static str]| {
        let mut c = Command::new();
        c.state.borrow_mut().has = has.to_vec();
        let (out, asked) = c.say(said);
        assert!(out.is_ok(), "{said}: {:?}", out.err());
        (c.did(), asked.is_some())
    };
    const PLAYING: &[&str] = &["Pause (k)", "Next (SHIFT+n)", "Unmute (m)"];
    for (said, button) in [("pause the video", "Pause (k)"), ("pause it", "Pause (k)"), ("stop the music please", "Pause (k)"), ("play the next song", "Next (SHIFT+n)"), ("skip this song", "Next (SHIFT+n)"), ("next video", "Next (SHIFT+n)"), ("unmute it", "Unmute (m)")] {
        // The page has a "Play" of its own, so here is what plays and what pauses.
        assert_eq!(did(said, if button.starts_with("Next") { &["Next (SHIFT+n)"] } else { PLAYING }), (format!("click {button}"), false), "{said}");
    }
    assert_eq!(did("resume the video", &[]), ("click Play".into(), false));
    // Two that play, no player at all, and a page that has only a next one.
    assert_eq!(did("play the video", &["Play"]), ("".into(), true));
    assert_eq!(did("next song", PLAYING), ("".into(), true), "one that plays and one that pauses: which of them is it?");
    for said in ["pause the video", "previous song", "play some music", "next week", "next"] { assert_eq!(did(said, &[]), ("".into(), true), "{said}"); }
}

/// The sound of the whole computer, without a model. What was muted stays so when it is turned down.
#[test]
#[cfg(target_os = "macos")]
fn the_volume_is_set_at_once() {
    let run = |said: &str, muted: bool| {
        let mut c = Command::new();
        c.state.borrow_mut().sound = if muted { "output volume:50, input volume:50, alert volume:100, output muted:true" } else { "output volume:50, input volume:50, alert volume:100, output muted:false" };
        let (_, turns, did) = c.with(said, &[], false);
        assert_eq!(turns, 0, "{said}: {did}");
        did.replace("osascript -e ", "")
    };
    for (said, muted, did) in [("turn the volume up", false, "'get volume settings', 'set volume output volume 62'"), ("make it louder please", true, "'get volume settings', 'set volume output volume 62'"), ("turn it down a bit", false, "'get volume settings', 'set volume output volume 44'"),
        ("quieter", true, "'get volume settings', 'set volume output volume 38 with output muted'"), ("set the volume to 30 percent", false, "'set volume output volume 30'"), ("mute my mac", false, "'set volume with output muted'"), ("turn the sound back on", true, "'set volume without output muted'"),
        ("mute the sound on my mac", false, "'set volume with output muted'"), ("turn on the sound on my mac", true, "'set volume without output muted'"), ("set the volume on my mac to 40", false, "'set volume output volume 40'"), ("put the volume on 50", false, "'set volume output volume 50'"),
        ("turn the volume up 10", false, "'get volume settings', 'set volume output volume 60'"), ("decrease the volume 20 percent", false, "'get volume settings', 'set volume output volume 30'"), ("turn the volume up to 20", false, "'set volume output volume 20'")] {
        assert_eq!(run(said, muted), did, "{said}");
    }
    // More than one meaning.
    for said in ["turn off mute on my mac", "lower the volume at 10", "set the volume to 20 at 9"] { assert_eq!(Command::new().with(said, &["done \"ok\""], false).2, "", "{said}"); }
    // One that has a knob of its own is left to the model.
    let mut c = Command::new();
    c.state.borrow_mut().sound = "output volume:missing value, input volume:50, alert volume:100, output muted:missing value";
    assert_eq!(c.with("louder", &["done \"This screen has a knob of its own\""], false).2, "osascript -e 'get volume settings'");
}

#[test]
fn quit_keeps_the_title_that_picked_the_instance() {
    let mut c = Command::new();
    c.state.borrow_mut().app = "Canvas".into();
    c.state.borrow_mut().titled.push(("", "Violet"));
    c.with("quit Violet", &[], false);
    assert_eq!(c.state.borrow().quit_title.as_deref(), Some("violet"));
}

/// An app that is open is quit by its name, without going there first. It asks about unsaved work itself.
#[test]
fn an_app_is_closed_by_its_name() {
    let run = |said: &str, front: &str, open: &[&'static str], unsaved: &'static str, has: &[&'static str]| {
        let mut c = Command::new();
        { let mut s = c.state.borrow_mut(); (s.app, s.open, s.unsaved, s.has) = (front.into(), open.to_vec(), unsaved, has.to_vec()); }
        c.with(said, &[], false)
    };
    for (said, front, app) in [("close notes", "Firefox", "Notes"), ("quit the Slack app please", "Firefox", "Slack"), ("Quit Slack.", "Slack", "Slack"), ("exit vs code", "Firefox", "Visual Studio Code"), ("quit chrome", "Slack", "Google Chrome"),
        ("close this app", "Mail", "Mail"), ("can you close the messages app?", "Firefox", "Messages"), ("close messages", "Firefox", "Messages")] {
        let (end, turns, did) = run(said, front, &["Notes", "Slack", "Visual Studio Code", "Google Chrome", "Messages"], "", &[]);
        assert_eq!((turns, did), (0, format!("quit {app}")), "{said}: {end}");
    }
    // It wants to know something first: it comes to the front, and the person is told.
    let (end, turns, did) = run("close notes", "Firefox", &["Notes"], "Notes", &[]);
    assert_eq!((end.as_str(), turns, did.as_str()), ("Notes wants to know something first: have a look 👀", 0, "quit Notes, app Notes"));
    // Not open, a window or a tab of it, something on the page, more than one thing, and nothing for code.
    for (said, has) in [("close mail", None), ("close the slack window", None), ("close the slack tab", None), ("close messages", Some("Messages")), ("close all my apps", None), ("close slack and notes", None), ("don't close slack", None), ("close the video", None), ("close the store", None), ("close the photo", None), ("close the code", Some("Code")), ("quit", None), ("close the popup", None), ("close account", None)] {
        let (_, turns, did) = run(said, "Firefox", &["Notes", "Slack", "Messages"], "", has.as_slice());
        assert!(turns > 0 && did.is_empty(), "{said}: {did}");
    }
    // Something may be running in there: nothing is closed before they said yes to that.
    assert_eq!(run("close terminal", "Firefox", &["Terminal"], "", &[]).2, "");
}
/// "This" is what was there when they said it, and a second half may change the first.
#[test]
fn what_follows_may_change_what_came_before() {
    left_to_the_model(&["open youtube and close this tab", "open notes and copy this", "open slack and close this app", "close this tab, but save it first", "close this tab, no wait", "close this tab, the other one", "copy this, no, cut it", "copy this, as a picture", "forward this", "start the music", "hey calendar", "good notes"]);
    check(&[("close this tab and open notes", &format!("{}, app Notes", cmd("w")), ""), ("copy this and open notes and paste it", &format!("{}, app Notes, {}", cmd("c"), cmd("v")), ""), ("hey openfall, slack", "app Slack", "")]);
}
/// The same as a step of an agent: only what was asked for goes without a question.
#[test]
fn an_agent_closes_only_what_was_asked_for() {
    let run = |said: &str, line: &'static str| {
        let mut c = Command::new();
        c.state.borrow_mut().open = vec!["Notes", "Slack"];
        c.with(said, &[line], false).2
    };
    assert_eq!(run("close the two apps notes and slack for me", "quit \"Notes\"\nquit \"Slack\"\ndone \"ok\""), "quit Notes, quit Slack");
    assert_eq!(run("shut everything, close all apps but the browser", "quit \"Notes\"\nquit \"Slack\"\ndone \"ok\""), "quit Notes, quit Slack");
    assert_eq!(run("tidy up my desktop a little", "quit \"Notes\"\ndone \"ok\""), "");
    assert_eq!(run("close the notes of that meeting on the page", "quit \"Slack\"\ndone \"ok\""), "");
}

#[test]
fn only_words_that_are_the_text_itself_are_typed() {
    check(&[
        ("type hello", "type hello", ""), ("type good morning", "type good morning", ""), ("type \"made in india, for my mum\"", "type made in india, for my mum", ""),
        ("open notes and type hello", "app Notes, type hello", ""),
        ("type \"hello there\" into the search box", "fill Search=hello there", ""), ("type good morning in the comment box", "fill Comment=good morning", ""),
        ("fill Search with rust", "fill Search=rust", ""),
        // Nothing is chosen to type in there.
        ("open mail and type hello", "app Mail", "type hello"),
    ]);
    left_to_the_model(&["type a reply saying thanks", "type a letter to my landlord about the leak", "type my name", "type today's date", "type email address", "type in the search box",
        "type \"hello\" and press enter", "type hello in the subject", "fill the form with my details", "fill in the form", "fill my name in the form", "fill Search with my name"]);
}

#[test]
fn the_rest_is_for_the_model() {
    left_to_the_model(&["play some music", "play the next song", "pause", "pause the video", "stop the video", "paste it in notes", "search for cheap flights to delhi",
        "find this on amazon", "find a cheap cable", "find my order from last week", "read this page to me", "summarize this page",
        "what is on my screen", "what does this error mean", "take a screenshot", "turn on dark mode", "turn off wifi", "turn the volume down", "mute", "send hi to sam",
        "reply to ana that I'm on my way", "book a cab to the airport", "buy a pen", "delete this email", "archive all newsletters", "rename this file to budget",
        "make the text bigger", "translate this to hindi", "Can you see a red button?"]);
}

/// The site that a request names is open, and what it asks to look up is found, before the model
/// looks. Nothing is left for it when that was all.
#[test]
fn a_search_on_a_site_needs_no_model() {
    let amazon = format!("site {}", nearest("amazon.com"));
    check(&[("search youtube for cat videos", "site youtube.com in Firefox, fill Search=cat videos, key enter", "")]);
    check_in("Mail", &[("open amazon and search for a blue pen", &format!("{amazon}, fill Search=blue pen, key enter"), ""),
        ("play tum hi ho on youtube in chrome", "site youtube.com in Google Chrome, fill Search=tum hi ho, key enter", "play tum hi ho on youtube in chrome"),
        ("search amazon for a blue pen and add the cheapest one to my cart", &format!("{amazon}, fill Search=blue pen, key enter"), "search amazon for a blue pen and add the cheapest one to my cart"),
        ("take the blue pen out of my amazon cart", &amazon, "take the blue pen out of my amazon cart")]);
    // The command before it named the site, and the person is still there.
    at_once(&[("open youtube", "youtube.com", false), ("search youtube for dogs", "youtube.com/results?q=dogs", false), ("open youtube", "news.example", true), ("open amazon", "youtube.com", true)], |(before, now, asked)| {
        let mut c = Command::new();
        crate::agent::with_history(&mut c.session, before, |s| route(s, &Allow, before, None, "stand-in", &[], None, false)).unwrap();
        c.state.borrow_mut().site = now.to_string();
        assert_eq!(c.say("now search for cat videos").1.is_some(), *asked, "{before}, {now}");
    });
    // Heard in two ways: the model settles what is meant.
    let mut c = Command::new();
    (c.session.spoken, c.session.hearings) = (true, vec!["open youtube and search for cat video".into()]);
    assert!(c.say("open youtube and search for cat videos").1.is_some());
    assert_eq!(c.did(), "site youtube.com in Firefox");
}

/// "Take the pen out again" needs the request before it. What was looked up belongs to that; what
/// was written to someone or into a form is not kept.
#[test]
fn the_next_request_knows_what_was_looked_up() {
    let after = |said: &str| {
        let mut c = Command::new();
        let _ = c.session.attach(None, &Allow);
        crate::agent::with_history(&mut c.session, said, |s| route(s, &Allow, said, None, "stand-in", &[], None, false)).unwrap();
        c.session.history.context()
    };
    let found = after("search youtube for cat videos");
    assert!(found.contains("search youtube for cat videos") && found.contains("Here is what came up for"), "{found}");
    for written in ["type good morning", "type good morning in the comment box"] {
        let told = after(written);
        assert!(told.contains("Text entry in current app") && !told.contains("good morning"), "{told}");
    }
}

/// Opening the site is most of the wait. The result used to count only what came after it: "0.0s".
#[test]
fn a_result_tells_how_long_the_whole_request_took() {
    let seconds = |said: &str, before: u64| {
        let mut c = Command::new();
        let _ = c.session.attach(None, &Allow);
        let out = crate::agent::with_history(&mut c.session, said, |s| {
            s.began = Some(s.began.unwrap() - std::time::Duration::from_secs(before));
            route(s, &Allow, said, None, "stand-in", &[], None, false)
        }).unwrap().message;
        assert_eq!(c.session.began, None, "the next request has a start of its own");
        out.rsplit_once(" · ").and_then(|(_, t)| t.strip_suffix('s')?.parse::<f64>().ok()).unwrap_or_else(|| panic!("{out}"))
    };
    for said in ["search youtube for cat videos", "type good morning"] {
        let (short, long) = (seconds(said, 0), seconds(said, 30));
        assert!(short < 20. && (30. ..50.).contains(&long), "{said}: {short} {long}");
    }
}

/// A search shows how the site writes the address of its results. The next one starts there.
#[test]
fn the_second_search_on_a_site_starts_at_its_results() {
    let mut first = Command::new();
    first.state.borrow_mut().app = "Mail".into();
    first.say("search youtube for dogs").0.unwrap();
    assert_eq!(first.did(), "site youtube.com, fill Search=dogs, key enter");
    let mut second = Command::new();
    second.session.memory = std::mem::take(&mut first.session.memory);
    second.state.borrow_mut().app = "Mail".into();
    assert!(second.say("search youtube for cat videos").0.unwrap().message.starts_with("Here is what came up for"));
    assert_eq!(second.did(), "site youtube.com/results?q=cat+videos");
    // How often it has failed there, whether the site is in front, whether it has them elsewhere now.
    at_once(&[
        ("open youtube and play tum hi ho", 0, false, false, "site youtube.com/results?q=tum+hi+ho", true),
        // It is open already: no second tab for it.
        ("search youtube for cat videos", 0, true, false, "fill Search=cat videos, key enter", true),
        // That it does not work is noticed, and after the second time nobody tries.
        ("search youtube for cats", 1, false, true, "site youtube.com/results?q=cats, fill Search=cats, key enter", false),
        ("search youtube for cats", 2, false, false, "site youtube.com, fill Search=cats, key enter", false),
    ], |(said, failed, front, moved, did, again)| {
        let mut c = Command::new();
        c.session.memory.searched("https://youtube.com/results?q=dogs", "dogs");
        for _ in 0..*failed { c.session.memory.results_came("youtube.com", false); }
        { let mut s = c.state.borrow_mut(); (s.app, s.site, s.moved) = (if *front { "Firefox" } else { "Mail" }.into(), if *front { "youtube.com" } else { "" }.into(), *moved); }
        let (out, asked) = c.say(said);
        assert_eq!(c.did(), *did, "{said}");
        // Playing it is up to the model, which goes on from there.
        assert!(if said.contains("play") { asked.is_some_and(|a| a.contains("searched for \"tum hi ho\"")) } else { asked.is_none() && out.unwrap().message.starts_with("Here is what came up for") }, "{said}");
        assert_eq!(c.session.memory.results("youtube.com", "x").is_some(), *again, "{said}, {failed}");
    });
}

/// Its front page was opened while the person was still speaking: on to the results in that tab.
#[test]
fn a_site_that_opened_early_goes_on_to_its_results() {
    let said = "search youtube for cat videos";
    let mut c = Command::new();
    c.state.borrow_mut().app = "Mail".into();
    c.session.memory.searched("https://youtube.com/results?q=dogs", "dogs");
    let early = [crate::agent::early::Certain::Site { host: "youtube.com".into(), browser: None }];
    crate::cli::run::run_certain(&mut c.session, &Allow, &early[0], false).unwrap();
    let out = route(&mut c.session, &Allow, said, None, "stand-in", &early, None, false).unwrap();
    assert!(out.message.starts_with("Here is what came up for “cat videos”"), "{}", out.message);
    assert_eq!(c.did(), "site youtube.com, focus Address, fill Address=https://youtube.com/results?q=cat+videos, key return");
}

/// "Open notes", and it opened while they were still speaking; but then came "dot com". What was
/// started only for that goes again, and nothing that was there before.
#[test]
fn what_was_begun_wrongly_is_taken_back() {
    use crate::agent::early::Certain;
    let (app, site) = (|n: &str| Certain::App(n.into()), |h: &str| Certain::Site { host: h.into(), browser: None });
    let shut = cmd("w");
    let cases = [
        // What began, whether that app was started for it, the whole sentence, what happened, and whether a model was asked.
        (app("notes"), true, "open notes.com", "app Notes, left Notes, site notes.com".to_string(), false),
        (app("notes"), false, "open notes.com", "app Notes, site notes.com".into(), false),
        (app("notes"), true, "Open Notes.", "app Notes".into(), false),
        (app("notes"), true, "can you open up notes and write a poem", "app Notes".into(), true),
        // Nothing opens by itself now: back to where they were.
        (app("notes"), true, "open the notes of the last meeting", "app Notes, left Notes, app Firefox".into(), true),
        (site("youtube.com"), false, "open vimeo.com", format!("site youtube.com in Firefox, {shut}, site vimeo.com"), false),
    ];
    for (early, fresh, said, did, asks) in cases {
        let mut c = Command::new();
        if matches!(early, Certain::Site { .. }) { let mut state = c.state.borrow_mut(); state.exposes_tabs = true; state.tabs.push("Earlier".into()); }
        c.session.attach(None, &Allow).unwrap();
        c.session.begun = Some((std::time::SystemTime::now(), "Firefox".into()));
        crate::cli::run::run_certain(&mut c.session, &Allow, &early, false).unwrap();
        c.state.borrow_mut().fresh = fresh;
        let asked = Arc::new(Mutex::new(vec![]));
        let model = StandIn(asked.clone());
        let warm = std::thread::spawn(move || Ok(Box::new(model) as Box<dyn crate::providers::Model + Send>));
        let _ = route(&mut c.session, &Allow, said, Some(warm), "stand-in", &[early], None, false);
        assert_eq!((c.did(), !asked.lock().unwrap().is_empty()), (did, asks), "{said}");
    }
}

#[test]
fn words_are_looked_for_on_the_page() {
    let did = format!("{}, type refund", cmd("f"));
    check(&["find in page refund", "find refund on this page", "find the word refund on this page", "search this page for refund", "please find refund in the page"].map(|said| (said, did.as_str(), "")));
}

#[test]
fn a_number_means_the_numbers_on_the_screen() {
    left_to_the_model(&["3", "click 3"]);
    let mut c = Command::new();
    assert!(c.say("show numbers").1.is_none());
    c.session.history.badges = c.session.badge_ticket();
    assert!(c.say("click 1").1.is_none());
    assert_eq!(c.did(), "click Save");
    // As the answer to a question it is no such number.
    let mut c = Command::new();
    c.open = Some(("find a cable".into(), "How many do you need?".into()));
    assert!(c.say("3").1.unwrap().starts_with("The person answered your question: 3\n"));
}

#[test]
fn what_cannot_be_opened_is_left_to_the_model() {
    for (said, done) in [("open notes and type hello", ""), ("open github.com, open notes and type hello", "\n(Already done: opened github.com. Do only the rest.)")] {
        let mut c = Command::new();
        c.state.borrow_mut().broken = true;
        let (out, asked) = c.say(said);
        assert!(out.unwrap().ok);
        assert_eq!(asked.unwrap(), format!("{said}{done}"));
    }
}

#[test]
fn a_preview_takes_the_same_shortcuts_and_sends_nothing() {
    for (said, asked) in [("click save", None), ("click sign in", Some("click sign in")), ("open notes", None)] {
        let mut c = Command::new();
        c.session.mode = Mode::DryRun;
        let (out, first) = c.say(said);
        assert!(out.unwrap().message.starts_with("Preview complete"), "{said}");
        assert_eq!((c.did().as_str(), first.as_deref()), ("", asked), "{said}");
    }
}

/// "Open the paint website": an agent has to find it once. Then it is over when it is open, and the next time
/// nobody has to look for it.
#[test]
fn a_site_that_had_to_be_found_is_known_by_its_name_then() {
    const FOUND: &[&str] = &["goto \"jspaint.app\"", "done \"The paint website is open\""];
    let paint = || { let c = Command::new(); c.state.borrow_mut().titled = vec![("jspaint.app", "untitled - JS Paint")]; c };
    let ended = |said: &str, turns: usize, did: &str| (said.to_string(), turns, did.to_string());
    let mut c = paint();
    assert_eq!(c.with("Hey, can you open the paint website?", FOUND, false), ended("Opened jspaint.app", 1, "site jspaint.app in Firefox"));
    assert!(c.session.tick, "it can be seen");
    c.state.borrow_mut().visit("shop.example");
    let (_, turns, did) = c.with("open paint website again please", FOUND, false);
    assert_eq!((turns, did.as_str()), (0, "site jspaint.app in Firefox"));
    c.state.borrow_mut().visit("shop.example");
    let (_, turns, did) = c.with("open the paint website and draw a cat", &["done \"Which cat?\""], false);
    assert!(turns > 0 && did == "site jspaint.app in Firefox", "{turns} {did}");
    // It was not what they meant after all.
    c.with("open the paint website", FOUND, false);
    c.with("no, not that one", &["goto \"other.example\""], false);
    c.state.borrow_mut().visit("shop.example");
    assert_eq!(c.with("open the paint website", FOUND, false), ended("Opened jspaint.app", 1, "site jspaint.app in Firefox"));
}

#[test]
fn it_is_over_only_when_that_was_all_and_the_page_is_there() {
    let paint = |title| { let c = Command::new(); c.state.borrow_mut().titled = vec![("jspaint.app", title), ("meteo.example", "Forecast for today")]; c };
    let known = |c: &Command, name: &str| c.session.memory.place(name).unwrap_or_default().to_string();
    at_once(&[
        // More is to be done, but the site is known.
        ("open the paint website and draw a cat", "goto \"jspaint.app\"", "JS Paint", false, "paint website", "jspaint.app"),
        // The page has another name: the agent looks at it once.
        ("open the weather website", "goto \"meteo.example\"", "", false, "weather website", "meteo.example"),
        // Something is in the way.
        ("open the paint website", "goto \"jspaint.app\"", "Sign in to JS Paint", false, "paint website", "jspaint.app"),
        // Not a name that lasts, or not its front page.
        ("open the company website", "goto \"company.example\"", "", true, "company website", ""), ("open the paint website", "goto \"jspaint.app/about\"", "JS Paint", true, "paint website", ""),
        // Without that word one time is not enough.
        ("open acme wiki", "goto \"wiki.acme.example\"", "", true, "acme wiki", ""),
        // Something else than a thing with a name.
        ("open the latest invoice from Acme", "goto \"acme.example\"", "", false, "latest invoice acme", ""),
    ], |(said, reply, title, over, name, site)| {
        let mut c = paint(title);
        let (_, turns, did) = c.with(said, &[reply], false);
        assert!(did.starts_with("site ") && (turns == 1) == *over, "{said}: {turns} {did}");
        assert_eq!(known(&c, name), *site, "{said}");
    });
    // The window in front named that address: whoever wrote it there may have wanted just that.
    let mut c = paint("JS Paint");
    c.state.borrow_mut().says = "The best paint website: JSPAINT.app";
    assert_eq!((c.with("open the paint website", &["goto \"jspaint.app\""], false).1, known(&c, "paint website")), (1, String::new()));
    // Whether it was said to Openfall at all is for the agent to say.
    let mut c = paint("JS Paint");
    let (_, turns, _) = c.with("open the paint website", &["goto \"jspaint.app\""], true);
    assert_eq!((turns, known(&c, "paint website")), (2, String::new()));
}

#[test]
fn a_site_that_was_heard_in_two_ways_is_left_to_the_model() {
    let mut c = Command::new();
    (c.session.spoken, c.session.hearings) = (true, vec!["open jis.com".into()]);
    let asked = c.say("open chess.com").1.unwrap();
    assert!(asked.starts_with("open chess.com\n(Spoken") && c.did().is_empty(), "{asked}");
}

#[test]
fn without_a_model_a_shortcut_says_what_it_missed() {
    let mut c = Command::new();
    c.provider = "local";
    let e = c.say("click sign in").0.err().unwrap();
    assert!(e.contains("sign in") && !e.contains("needs an AI"), "{e}");
    assert!(c.say("order a pizza").0.err().unwrap().contains("needs an AI"));
}

/// Pages come from top to bottom: with only their head there, the model would have to scroll or
/// pick an advert.
#[test]
fn the_model_starts_when_the_results_are_there() {
    let mut c = Command::new();
    c.state.borrow().late.set(9);
    let (out, asked) = c.ask("open amazon and add a blue pen to my cart");
    let asked = asked.unwrap();
    assert!(out.is_ok() && asked.contains("(Already done: searched for \"blue pen\"") && asked.contains("Result 5: blue pen") && !asked.contains("Sort blue pen"), "{asked}");
}

/// The site is in front already, and scrolled down: straight to its results, or back up to the
/// field that a person would type in.
#[test]
fn a_search_field_that_is_out_of_view_is_no_reason_to_ask_a_model() {
    at_once(&[
        (true, "search youtube for cat videos", "focus Address, fill Address=https://youtube.com/results?q=cat+videos, key return"),
        (false, "search youtube for cat videos", "scroll -1, fill Search=cat videos, key enter"),
    ], |(known, said, did)| {
        let mut c = Command::new();
        if *known { c.session.memory.searched("https://youtube.com/results?q=dogs", "dogs"); }
        { let mut s = c.state.borrow_mut(); (s.site, s.down) = ("youtube.com".into(), true); }
        let (out, asked) = c.say(said);
        assert_eq!(c.did(), *did, "{said}");
        assert!(asked.is_none() && out.unwrap().message.starts_with("Here is what came up for"), "{said}");
    });
}

#[test]
fn pointing_precedes_shortcuts_and_dismissals() {
    let mut c = Command::new();
    c.session.show = Show::recorded(Default::default());
    c.state.borrow_mut().has.extend(["Accept all", "Reject all", "Cookie preferences"]);
    for text in ["Where is the Save button?", "Just point to Save, don't click it", "Show me the Pricing link",
        "Point at the Sign in button, not the link", "Point at Save", "Point to Reject all without clicking",
        "Show me where I'm typing"] {
        let (result, turns, did) = c.with(text, &["click 1"], false);
        assert_eq!((result.as_str(), turns, did.as_str()), ("Right here.", 0, ""), "{text}");
    }
    let (_, turns, did) = c.with("show me an unfamiliar symbol", &["open \"Flint\"\nclick 1"], false);
    assert_eq!((turns, did.as_str()), (1, ""));
    let (said, turns, did) = c.with("point to Save", &["think \"to somebody else\"\nclick 1"], true);
    assert_eq!((said.as_str(), turns, did.as_str()), (crate::agent::hearing::NOTHING, 1, ""));
}

#[test]
fn a_spoken_role_separates_equal_names() {
    check(&[("click the sign in button", "click Sign in", "")]);
    left_to_the_model(&["click Sign in", "click the pricing button"]);
    let mut c = Command::new();
    c.state.borrow_mut().has.push("Save button");
    assert!(c.ask("click Save button").1.is_some());
    assert!(c.state.borrow().log.is_empty());
}

#[test]
fn focused_text_range_commands_run_without_model() {
    use crate::engine::session::FocusedText;
    let init = |text: &str, range: std::ops::Range<usize>, secure: bool| {
        let c = Command::new();
        {
            let mut s = c.state.borrow_mut();
            s.app = "Notes".into();
            s.focus = "Note";
            s.formatting_kept = true;
            s.text = Some(FocusedText { field: 1, text: text.into(), range, secure, plain_edit: !secure });
        }
        c
    };

    let mut c = init("draft", 0..0, false);
    c.session.attach(None, &Allow).unwrap();
    let lines = crate::agent::sure(&mut c.session, &Allow, "replace draft by final").unwrap();
    c.state.borrow_mut().text.as_mut().unwrap().text = "other".into();
    assert!(crate::agent::act(&mut c.session, &Allow, &lines, &mut Default::default()).is_err());
    assert!(c.did().is_empty());

    let mut c = init("draft", 0..0, false);
    for req in ["show me how to replace draft by final", "preview replace draft by final"] {
        let _ = c.ask(req);
        assert!(c.did().is_empty());
    }
    assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "draft");

    // 1. Select the second paragraph
    let mut c = init("First paragraph.\n\nSecond paragraph here.\n\nThird paragraph.", 0..0, false);
    let (out, asked) = c.say("select the second paragraph");
    assert!(asked.is_none() && out.unwrap().ok);
    let ft = c.state.borrow().text.clone().unwrap();
    assert_eq!(&ft.text[ft.range], "Second paragraph here.");

    // 2. Select the word X (word boundary: ignores "catalog")
    let mut c = init("The cat sat by the catalog.", 0..0, false);
    let (out, asked) = c.say("select the word cat");
    assert!(asked.is_none() && out.unwrap().ok);
    let ft = c.state.borrow().text.clone().unwrap();
    assert_eq!(&ft.text[ft.range], "cat");

    // 3. Replace X by Y (rest of text and formatting stay)
    let mut c = init("Send the draft tomorrow.", 0..0, false);
    let (out, asked) = c.say("replace draft by final");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "Send the final tomorrow.");
    assert!(c.state.borrow().formatting_kept);

    // 4. Insert X before/after Y
    let mut c = init("Meet at noon.", 0..0, false);
    let (out, asked) = c.say("insert \"sharp \" before \"noon\"");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "Meet at sharp noon.");
    assert!(c.state.borrow().formatting_kept);

    let (out, asked) = c.say("insert \" today\" after \"noon\"");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "Meet at sharp noon today.");

    // 5. Make this upper case (only on non-empty selection)
    let mut c = init("Hello quiet world.", 6..11, false);
    let (out, asked) = c.say("make this upper case");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "Hello QUIET world.");
    assert!(c.state.borrow().formatting_kept);

    // Empty selection -> left to model
    let mut c = init("Hello quiet world.", 6..6, false);
    assert!(c.say("make this upper case").1.is_some());
    assert!(c.did().is_empty());

    // Non-single match (2 matches or 0 matches) -> left to model
    let mut c = init("cat and cat", 0..0, false);
    assert!(c.say("select the word cat").1.is_some());
    assert!(c.say("replace cat by dog").1.is_some());
    assert!(c.say("insert big before cat").1.is_some());
    assert!(c.say("replace wolf by dog").1.is_some());
    assert!(c.did().is_empty());

    // Password field -> never touched, left to model
    let mut c = init("secret pass", 0..6, true);
    assert!(c.say("select the word secret").1.is_some());
    assert!(c.say("replace secret by open").1.is_some());
    assert!(c.say("make this upper case").1.is_some());
    assert!(c.did().is_empty());
    assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "secret pass");

    // Unreadable range -> left to model
    let mut c = Command::new();
    assert!(c.say("replace draft by final").1.is_some());
    assert!(c.did().is_empty());
}

#[test]
fn text_edits_use_explicit_scope_and_undo_only_the_verified_edit() {
    use crate::engine::session::FocusedText;
    let mut c = Command::new();
    c.state.borrow_mut().text = Some(FocusedText {
        field: 1, text: "Tuesday and Tuesday. Next line.".into(), range: 0..0, secure: false, plain_edit: true,
    });
    for (command, expected) in [
        ("change first Tuesday to Friday", "Friday and Tuesday. Next line."),
        ("undo that", "Tuesday and Tuesday. Next line."),
        ("change all Tuesday to Friday", "Friday and Friday. Next line."),
        ("delete the phrase \"Next line.\"", "Friday and Friday. "),
    ] {
        let (out, asked) = c.say(command);
        assert!(asked.is_none() && out.unwrap().ok, "{command}");
        assert_eq!(c.state.borrow().text.as_ref().unwrap().text, expected);
    }
    c.state.borrow_mut().text.as_mut().unwrap().text.push('!');
    assert!(c.say("undo that").1.is_some());
    assert!(c.say("select the phrase Friday").1.is_some());
    c.state.borrow_mut().text.as_mut().unwrap().range = 11..17;
    assert!(c.say("change Friday to Tuesday").1.is_none());
    c.state.borrow_mut().text.as_mut().unwrap().range = 0..18;
    assert!(c.say("make the selection title case").1.is_none());
    assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "Friday And Tuesday. !");
    c.state.borrow_mut().text.as_mut().unwrap().plain_edit = false;
    assert!(c.say("change Friday to Monday").1.is_some());
    assert!(c.say("select the sentence \"Friday And Tuesday.\"").1.is_none());
    let ft = c.state.borrow().text.clone().unwrap();
    assert_eq!(&ft.text[ft.range], "Friday And Tuesday.");
}

#[test]
fn tab_navigation_uses_listed_tabs_and_never_closes() {
    let mut c = Command::new();
    {
        let mut s = c.state.borrow_mut();
        s.tabs = vec!["Inbox - Mail".into(), "Roadmap - Docs".into(), "Weather".into(), "Notes - Docs".into()];
        s.active_tab = 0;
    }

    // "go to the third tab"
    let (out, asked) = c.say("go to the third tab");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.state.borrow().active_tab, 2);

    // "back to the tab before" -> back to tab 0 ("Inbox - Mail")
    let (out, asked) = c.say("back to the tab before");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.state.borrow().active_tab, 0);

    // "the tab with X" -> unique match
    let (out, asked) = c.say("the tab with Roadmap");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.state.borrow().active_tab, 1);

    // "the last tab"
    let (out, asked) = c.say("the last tab");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.state.borrow().active_tab, 3);

    // Ambiguous "the tab with Docs" (matches Roadmap - Docs and Notes - Docs) -> left to model
    let log_before = c.state.borrow().log.len();
    assert!(c.say("the tab with Docs").1.is_some());
    assert_eq!(c.state.borrow().log.len(), log_before);

    // Never closes tabs (all go to model, nothing clicked)
    for req in ["close the third tab", "close the last tab", "close the tab with Weather"] {
        let before = c.state.borrow().log.len();
        assert!(c.say(req).1.is_some(), "{req}");
        assert_eq!(c.state.borrow().log.len(), before, "{req}");
    }
}

#[test]
fn scroll_followups_and_media_play_pause_require_known_state() {
    // Before any scroll: follow-ups go to the model.
    let mut c = Command::new();
    for req in ["a bit back", "go on scrolling", "to the end", "a bit more"] {
        assert!(c.say(req).1.is_some(), "should go to model before scroll: {req}");
    }
    assert!(c.did().is_empty());

    // After scrolling down a bit more: follow-ups work without the model.
    let (out, asked) = c.say("scroll down a bit more");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.did(), "scroll 1000"); // HALF = 1000

    let (out, asked) = c.say("go on scrolling");
    assert!(asked.is_none() && out.as_ref().is_ok_and(|o| o.ok), "asked={asked:?} out={:?} did={}", out.as_ref().map(|o| (&o.message, o.ok)), c.did());
    assert!(c.did().ends_with("scroll 1"), "{}", c.did());

    let (out, asked) = c.say("a bit back");
    assert!(asked.is_none() && out.unwrap().ok);
    assert!(c.did().ends_with("scroll -1000"), "{}", c.did());

    // After scrolling up, "a bit back" goes down again.
    let (out, asked) = c.say("a bit back");
    assert!(asked.is_none() && out.unwrap().ok);
    assert!(c.did().ends_with("scroll 1000"), "{}", c.did());

    // "to the end" jumps to the bottom.
    let (out, asked) = c.say("to the end");
    assert!(asked.is_none() && out.unwrap().ok);
    let end_key = if cfg!(target_os = "macos") { "key cmd+down" } else { "key ctrl+end" };
    assert!(c.did().ends_with(end_key), "{}", c.did());

    let _ = c.say("play/pause");
    let before = c.did();
    assert!(c.say("a bit more").1.is_some());
    assert_eq!(c.did(), before);

    // Media play/pause toggle:
    // 1. Default page has only "Play" (known paused) -> toggles Play.
    let mut c = Command::new();
    let (out, asked) = c.say("play/pause");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.did(), "click Play");

    // 2. Only "Pause (k)" visible (known playing) -> toggles Pause.
    let mut c = Command::new();
    { let mut s = c.state.borrow_mut(); s.no_play = true; s.has.push("Pause (k)"); }
    let (out, asked) = c.say("play/pause");
    assert!(asked.is_none() && out.unwrap().ok);
    assert_eq!(c.did(), "click Pause (k)");

    // 3. Both "Play" and "Pause (k)" visible (ambiguous state) -> left to model.
    let mut c = Command::new();
    c.state.borrow_mut().has.push("Pause (k)");
    assert!(c.say("play/pause").1.is_some());
    assert!(c.did().is_empty());

    let mut c = Command::new();
    c.state.borrow_mut().has.push("Resume");
    assert!(c.say("play/pause").1.is_some());
    assert!(c.did().is_empty());

    // 4. Neither playing nor paused (no Play/Pause button) -> left to model.
    let mut c = Command::new();
    c.state.borrow_mut().no_play = true;
    assert!(c.say("play/pause").1.is_some());
    assert!(c.say("toggle playback").1.is_some());
    assert!(c.did().is_empty());
}

#[test]
fn multilingual_switch_and_back_reuse_desktop_shortcuts() {
    for req in ["Notes पर जाओ", "Notes par jao", "cambia a Notes", "passe à Notes", "wechsle zu Notes", "mude para Notes"] {
        let mut c = Command::new();
        assert!(c.say(req).1.is_none(), "{req}");
        assert_eq!(c.did(), "app Notes", "{req}");
    }
    for req in ["वापस जाओ", "wapas jao", "ve atrás", "reviens en arrière", "geh zurück", "volte atrás"] {
        let mut c = Command::new();
        assert!(c.say(req).1.is_none(), "{req}");
        assert_eq!(c.did(), if cfg!(target_os = "macos") { "key cmd+[" } else { "key alt+left" }, "{req}");
    }
}

#[test]
fn multilingual_search_and_play_pause_use_visible_controls() {
    let mut c = Command::new();
    let before = "open youtube";
    crate::agent::with_history(&mut c.session, before, |s| route(s, &Allow, before, None, "stand-in", &[], None, false)).unwrap();
    assert!(c.say("cherche Quartz").1.is_none());
    assert!(c.did().ends_with("fill Search=Quartz, key enter"), "{}", c.did());
    let mut c = Command::new();
    assert!(c.say("play pause karo").1.is_none());
    assert_eq!(c.did(), "click Play");
    let mut c = Command::new();
    { let mut s = c.state.borrow_mut(); s.no_play = true; s.has.push("Pause (k)"); }
    assert!(c.say("mets en pause").1.is_none());
    assert_eq!(c.did(), "click Pause (k)");
}

#[test]
fn multilingual_simple_commands_run_without_model() {
    // Open across all 5 languages (Hindi Dev & Latin, Spanish, French, German, Portuguese)
    for req in ["Notes खोलो", "Notes kholo", "abre Notes", "ouvre Notes", "öffne Notes", "abrir Notes"] {
        let mut c = Command::new();
        let (out, asked) = c.say(req);
        assert!(asked.is_none() && out.as_ref().is_ok_and(|o| o.ok), "{req}: asked={asked:?} out={:?} did={}", out.as_ref().map(|o| (&o.message, o.ok)), c.did());
        assert_eq!(c.did(), "app Notes", "{req}");
    }

    // Close app across all 5 languages
    for req in ["Calendar बंद करो", "Calendar band karo", "cierra Calendar", "ferme Calendar", "schließe Calendar", "fechar Calendar"] {
        let mut c = Command::new();
        c.state.borrow_mut().open.push("Calendar");
        let (out, asked) = c.say(req);
        assert!(asked.is_none() && out.as_ref().is_ok_and(|o| o.ok), "{req}: asked={asked:?} out={:?} did={}", out.as_ref().map(|o| (&o.message, o.ok)), c.did());
        assert_eq!(c.did(), "quit Calendar", "{req}");
    }

    // Scroll down across all 5 languages
    for req in ["नीचे स्क्रॉल करो", "niche scroll karo", "desplazar hacia abajo", "défiler vers le bas", "nach unten scrollen", "rolar para baixo"] {
        let mut c = Command::new();
        let (out, asked) = c.say(req);
        assert!(asked.is_none() && out.as_ref().is_ok_and(|o| o.ok), "{req}: asked={asked:?} out={:?} did={}", out.as_ref().map(|o| (&o.message, o.ok)), c.did());
        assert_eq!(c.did(), "scroll 1", "{req}");
    }

    // Click by name across all 5 languages
    for req in ["Save पर क्लिक करो", "Save pe click karo", "haz clic en Save", "clique sur Save", "klicke auf Save", "clica em Save"] {
        let mut c = Command::new();
        let (out, asked) = c.say(req);
        assert!(asked.is_none() && out.as_ref().is_ok_and(|o| o.ok), "{req}: asked={asked:?} out={:?} did={}", out.as_ref().map(|o| (&o.message, o.ok)), c.did());
        assert_eq!(c.did(), "click Save", "{req}");
    }

    // Tabs across all 5 languages (new tab + third tab)
    for req in ["नया टैब", "naya tab", "nueva pestaña", "nouvel onglet", "neuer Tab", "nova aba"] {
        let mut c = Command::new();
        let (out, asked) = c.say(req);
        assert!(asked.is_none() && out.as_ref().is_ok_and(|o| o.ok), "{req}: asked={asked:?} out={:?} did={}", out.as_ref().map(|o| (&o.message, o.ok)), c.did());
        assert_eq!(c.did(), cmd("t"), "{req}");
    }
    for req in ["तीसरा टैब", "teesra tab", "tercera pestaña", "troisième onglet", "dritter Tab", "terceira aba"] {
        let mut c = Command::new();
        c.state.borrow_mut().tabs = vec!["Mail".into(), "Docs".into(), "Weather".into()];
        let (out, asked) = c.say(req);
        assert!(asked.is_none() && out.as_ref().is_ok_and(|o| o.ok), "{req}: asked={asked:?} out={:?} did={}", out.as_ref().map(|o| (&o.message, o.ok)), c.did());
        assert_eq!(c.state.borrow().active_tab, 2, "{req}");
    }

    // Volume across all 5 languages (macOS)
    #[cfg(target_os = "macos")]
    for req in ["आवाज़ बढ़ाओ", "awaz badhao", "subir el volumen", "augmenter le volume", "Lautstärke erhöhen", "aumentar o volume"] {
        let mut c = Command::new();
        c.state.borrow_mut().sound = "output volume:40, input volume:50, alert volume:100, output muted:false";
        let (out, asked) = c.say(req);
        assert!(asked.is_none() && out.as_ref().is_ok_and(|o| o.ok), "{req}: asked={asked:?} out={:?} did={}", out.as_ref().map(|o| (&o.message, o.ok)), c.did());
        assert!(c.did().contains("set volume output volume 52"), "{req}: {}", c.did());
    }

    // Ambiguous words go to the model
    for req in ["para", "band", "son", "auf", "chalu", "roko", "alto"] {
        let mut c = Command::new();
        assert!(c.say(req).1.is_some(), "ambiguous word should go to model: {req}");
        assert!(c.did().is_empty(), "{req}");
    }
}

#[test]
fn tab_names_are_not_fragments_or_instructions() {
    let mut c = Command::new();
    c.state.borrow_mut().tabs = vec!["Today".into(), "Cartography".into(), "Show me the weather".into()];
    for req in ["the tab with Art", "show me the weather tab", "preview the second tab"] {
        let _ = c.ask(req);
        assert!(c.did().is_empty(), "{req}");
    }
    c.state.borrow_mut().tabs = vec!["Same".into(), "Same".into()];
    c.session.observe(None, &Allow).unwrap();
    assert!(c.session.tab_nth(Some(2)).is_none());
}

#[test]
fn failed_single_launch_is_not_replayed_by_a_model() {
    let mut c = Command::new();
    c.state.borrow_mut().broken = true;
    let (out, prompt) = c.ask("Open Notes");
    assert!(out.is_err() && prompt.is_none());
}

#[test]
fn followup_crosses_runs() {
    let mut c = Command::new();
    for (words, expected) in [("scroll up 6", "scroll -6"), ("scroll little more", "scroll -2"), ("too much", "scroll 1"), ("the other way", "scroll -1000"), ("again", "scroll -1000"), ("much more", "scroll -1")] {
        let (msg, calls, did) = c.with(words, &[], false);
        assert_eq!((calls,did.as_str()), (0,expected), "{words}: {msg}");
        let bytes = serde_json::to_vec(&c.session.history).unwrap();
        c = Command::new();
        c.session.history = serde_json::from_slice(&bytes).unwrap();
    }
    assert!(c.with("undo that", &[], false).1 > 0);
    assert!(c.did().is_empty());
    assert_eq!(c.with("more", &[], false).1, 1);
    c.with("scroll down", &[], false);
    c.state.borrow_mut().app = "Pine".into();
    assert_eq!(c.with("more", &[], false).1, 1);
}

#[test]
fn followup_tabs() {
    let mut c = Command::new();
    c.state.borrow_mut().tabs = vec!["Hill".into(), "Lake".into(), "Pine".into()];
    for (words, expected) in [("go to the second tab",1), ("the next one",2), ("undo that",1)] {
        let (msg, calls, did) = c.with(words, &[], false);
        assert_eq!((calls,c.state.borrow().active_tab), (0,expected), "{words}: {msg} {did}");
    }
    c.state.borrow_mut().tabs.swap(0,1);
    assert_eq!(c.with("the next one", &[], false).1, 1);
}

#[cfg(target_os="macos")]
#[test]
fn followup_volume() {
    let mut c = Command::new();
    for (words, state, to) in [("louder","output volume:50, output muted:false",62), ("a little more","output volume:62, output muted:false",66), ("undo that","output volume:66, output muted:false",62)] {
        c.state.borrow_mut().sound = state;
        let (msg,calls,did) = c.with(words, &[], false);
        assert!(c.session.beside.is_none() && calls == 0 && did.ends_with(&format!("output volume {to}'")), "{words}: {msg} {did}");
    }
    c.state.borrow_mut().sound = "output volume:80, output muted:false";
    assert_eq!(c.with("more", &[], false).1, 1);
    assert!(!c.did().contains("set volume"));
}

#[test]
fn followup_model_context() {
    let mut c = Command::new();
    c.with("scroll up 3", &[], false);
    let (_, prompt) = c.ask("a touch more");
    assert!(prompt.unwrap().contains("Last act (context only): Scroll -3"));
    c.state.borrow_mut().app = "Pine".into();
    assert!(!c.ask("a touch more").1.unwrap().contains("Last act (context only)"));
}

#[test]
fn beside_only_after_uncertain_local_actions() {
    use crate::cli::run::beside;
    let mut calls = 0;
    let mut c = Command::new();
    for words in ["scroll down", "a bit more", "new tab", "click Save", "play/pause", "open Notes"] {
        let (message, turns, did) = c.with(words, &[], false);
        assert!(turns == 0 && !did.is_empty(), "{words}: {message}");
        if let Some(check) = c.session.beside.take() {
            calls += 1;
            beside::fake(&check.prompt(&c.session), "ok");
        }
    }
    assert_eq!(calls, 0);

    // Without alternate hearings and with chosen == request, Proof::Actions cannot correct anything, so no check fires.
    let mut c = Command::new();
    let (_, turns, did) = c.with("open Calendar and open Notes", &[], false);
    assert_eq!(turns, 0);
    assert!(did.ends_with("app Notes"));
    assert!(c.session.beside.is_none());
    let undo_line = crate::engine::lines::parse("menu \"Edit > Undo Typing\"").unwrap().unwrap();
    assert!(beside::Check::new(&c.session, "undo", "undo", beside::Proof::Actions(vec![], vec![undo_line])).is_none());

    // With alternate hearings, Check::new DOES fire for multi-step local actions.
    c.session.hearings = vec!["open Calculator and open Notes".into()];
    let check = beside::Check::new(&c.session, "open Calendar and open Notes", "open Calendar and open Notes",
        beside::Proof::Actions(vec![crate::agent::early::Certain::App("Calendar".into()), crate::agent::early::Certain::App("Notes".into())], vec![])).unwrap();
    let prompt = check.prompt(&c.session);
    assert!(prompt.to_lowercase().contains("notes") && prompt.contains("Calendar"), "{prompt}");
    assert!(beside::fake(&prompt, "ok").is_none());
    assert!(check.correct(&mut c.session, &Allow, "open Notes").is_none());
    assert_eq!(c.did(), did);
    c.session.hearings.clear();
    c.with("tell me a story", &["done \"Once upon a time.\""], false);
    assert!(c.session.beside.is_none());
}

#[test]
fn named_fields_need_no_model() {
    check(&[("fill in Comment Jade, Note jade@example.org and Search Lima", "fill Comment=Jade, fill Note=jade@example.org, fill Search=Lima", "")]);
    let mut c = Command::new();
    c.state.borrow_mut().filled.push(("Note".into(), "Old".into()));
    assert!(c.say("fill in Comment Jade and Note Lime").1.is_some());
    assert_eq!(c.did(), "");
    assert!(c.say("fill in Comment Jade and Note with Lime").1.is_none());
    assert_eq!(c.did(), "fill Comment=Jade, fill Note=Lime");
    left_to_the_model(&["fill in Comment Jade and Missing Lima", "fill in Comment Jade and Comment Lime",
        "fill in Comment Salt and Pepper, Note Blue", "fill in Comment Jade, Note Blue and submit"]);
}

#[test]
fn several_words_in_each_field() {
    check(&[("fill in Comment Mira Holt, Note New Delhi, Search the fifth of March", "fill Comment=Mira Holt, fill Note=New Delhi, fill Search=the fifth of March", "")]);
    left_to_the_model(&[
        "fill in Comment my full name, Note New Delhi",
        "fill in Comment Mira Holt, Note New Delhi then submit",
        "fill in Comment Mira Note New Delhi, Search Paris",
        "fill in Comment Mira Holt, Comment New Delhi",
        "fill in Note: with care, Comment: fast",
        "fill in Comment is Mira Holt, Note New Delhi",
    ]);
}

#[test]
#[cfg(not(windows))]
fn beside_corrects_only_the_current_setting() {
    use crate::cli::run::beside::{self, Check, Proof};
    let mut c = Command::new();
    c.state.borrow_mut().sound = "ok";
    let request = "turn on dark mode";
    for newer in [true, false] {
        c.session.user_request = request.into();
        let wrong = crate::engine::lines::parse("run setting dark off").unwrap().unwrap();
        let check = Check::new(&c.session, request, "turn off dark mode", Proof::Actions(vec![], vec![wrong])).unwrap();
        let answer = beside::fake(&check.prompt(&c.session), request).unwrap();
        if newer { c.session.user_request = "stop".into(); }
        assert_eq!(check.correct(&mut c.session, &Allow, &answer).is_some(), !newer);
    }
    assert_eq!(c.did(), "setting dark on");
}

#[test]
#[cfg(not(windows))]
fn beside_reverts_wrong_secondary_hearing_and_skips_repeat() {
    use crate::cli::run::beside::{self, Check, Proof};
    let mut c = Command::new();
    c.state.borrow_mut().sound = "ok";
    // Wrong choice ran; model picks a hearing from s.hearings -> corrected.
    c.session.user_request = "toggle dark mode".into();
    c.session.hearings = vec!["turn on dark mode".into()];
    let wrong = crate::engine::lines::parse("run setting dark off").unwrap().unwrap();
    let check = Check::new(&c.session, "toggle dark mode", "turn off dark mode", Proof::Actions(vec![], vec![wrong])).unwrap();
    let answer = beside::fake(&check.prompt(&c.session), "turn on dark mode").unwrap();
    assert!(check.correct(&mut c.session, &Allow, &answer).is_some());
    assert_eq!(c.did(), "setting dark on");

    // Wrong secondary hearing ran (chosen is in s.hearings); model reverts to primary self.request -> corrected!
    c.session.user_request = "turn off dark mode".into();
    c.session.hearings = vec!["turn on dark mode".into()];
    let wrong_secondary = crate::engine::lines::parse("run setting dark on").unwrap().unwrap();
    let check = Check::new(&c.session, "turn off dark mode", "turn on dark mode", Proof::Actions(vec![], vec![wrong_secondary.clone()])).unwrap();
    let answer = beside::fake(&check.prompt(&c.session), "turn off dark mode").unwrap();
    assert!(check.correct(&mut c.session, &Allow, &answer).is_some());
    assert!(c.did().ends_with("setting dark off"));

    // Model repeats self.chosen (already ran) -> refused as no-op.
    let check = Check::new(&c.session, "turn off dark mode", "turn on dark mode", Proof::Actions(vec![], vec![wrong_secondary])).unwrap();
    let answer = beside::fake(&check.prompt(&c.session), "turn on dark mode").unwrap();
    assert!(check.correct(&mut c.session, &Allow, &answer).is_none());
}

#[test]
fn beside_skips_when_focus_moved_on() {
    use crate::cli::run::beside::{self, Check, Proof};
    use crate::agent::early::Certain;
    struct Switchable { front: Rc<RefCell<bool>> }
    impl Desktop for Switchable {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Notes".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn in_front(&self) -> bool { *self.front.borrow() }
    }
    let front = Rc::new(RefCell::new(true));
    let mut s = Session::new(Box::new(Switchable { front: front.clone() }), false);
    let request = "open the home folder";
    s.user_request = request.into();
    s.hearings = vec!["open the pictures folder".into()];
    let check = Check::new(&s, request, "open the pictures folder", Proof::Actions(vec![Certain::App("pictures folder".into())], vec![])).unwrap();
    let answer = beside::fake(&check.prompt(&s), request).unwrap();
    *front.borrow_mut() = false;
    assert!(check.correct(&mut s, &Allow, &answer).is_none());
}

#[test]
fn beside_corrects_a_folder() {
    use crate::cli::run::beside::{self, Check, Proof};
    use crate::agent::early::Certain;
    let mut c = Command::new();
    let request = "open the home folder";
    c.session.user_request = request.into();
    c.session.hearings = vec!["open the pictures folder".into()];
    let check = Check::new(&c.session, request, "open the pictures folder", Proof::Actions(vec![Certain::App("pictures folder".into())], vec![])).unwrap();
    let answer = beside::fake(&check.prompt(&c.session), request).unwrap();
    assert!(check.correct(&mut c.session, &Allow, &answer).is_some());
    assert_eq!(c.did(), "folder Home");
}

#[test]
fn follow_verified_word_edit() {
    let mut c = Command::new();
    c.state.borrow_mut().text = Some(crate::engine::session::FocusedText {
        field: 1, text: "Tuesday\nTuesday".into(), range: 0..0, secure: false, plain_edit: true,
    });
    for (command, expected) in [
        ("change first Tuesday to Friday", "Friday\nTuesday"),
        ("no, Thursday", "Thursday\nTuesday"),
        ("I meant Friday", "Friday\nTuesday"),
        ("do the same in the next paragraph", "Friday\nFriday"),
        ("undo that", "Friday\nTuesday"),
    ] {
        let (out, asked) = c.ask(command);
        assert!(asked.is_none() && out.unwrap().ok, "{command} {:?}", asked.as_ref().map(|a| a.chars().take(90).collect::<String>()));
        assert_eq!(c.state.borrow().text.as_ref().unwrap().text, expected);
    }
}

#[test]
fn edit_across_processes() {
    use std::{io::Write, process::Stdio};
    let mut c = Command::new();
    let child = std::env::var_os("OPENFALL_EDIT_FIXTURE").is_some();
    c.state.borrow_mut().text = Some(crate::engine::session::FocusedText {
        field: if child { 99 } else { 7 }, text: if child { "# Blue\nGreen" } else { "# Blue\nBlue" }.into(),
        range: 7..11, secure: false, plain_edit: true,
    });
    if child {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        c.session.last_text_edit = LastTextEdit::unpack(line.strip_prefix("\u{1}edit ").unwrap());
        assert!(c.session.last_text_edit.is_some());
        let (result,asked) = c.ask("also in the title");
        assert!(asked.is_none() && result.unwrap().ok);
        assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "# Green\nGreen");
        return;
    }
    assert!(c.ask("change Blue to Green").1.is_none());
    let proof = c.session.last_text_edit.as_ref().unwrap().pack().unwrap();
    assert!(!proof.contains("Blue"));
    let mut next = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact",std::thread::current().name().unwrap()]).env("OPENFALL_EDIT_FIXTURE","1")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    writeln!(next.stdin.take().unwrap(),"\u{1}edit {proof}").unwrap();
    let out = next.wait_with_output().unwrap();
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),"{}",String::from_utf8_lossy(&out.stdout));
}

#[test]
fn edit_requires_fresh_unique_public_field() {
    let mut c = Command::new();
    c.state.borrow_mut().text = Some(crate::engine::session::FocusedText {
        field: 7, text: "Blue".into(), range: 0..4, secure: false, plain_edit: true,
    });
    assert!(c.ask("change Blue to Green").1.is_none());
    let ft = c.state.borrow().text.clone().unwrap();
    assert!(c.session.verified_edit(&ft).is_some());
    let i = c.session.nodes.iter().position(|n| n.focused).unwrap();
    let mut duplicate = c.session.nodes[i].clone();
    duplicate.focused = false;
    c.session.nodes.push(duplicate);
    assert!(c.session.verified_edit(&ft).is_none());
    c.session.nodes.pop();
    c.session.private_task = true;
    assert!(c.session.remember_edit("Blue","Green",0..5,"Green").is_none());
    c.session.private_task = false;
    c.session.nodes[i].role = "securefield".into();
    assert!(c.session.remember_edit("Blue","Green",0..5,"Green").is_none());
    c.session.nodes[i].role = "textfield".into();
    c.state.borrow_mut().app = "Browser — Private Window".into();
    assert!(c.session.remember_edit("Blue","Green",0..5,"Green").is_none());
    c.state.borrow_mut().app = "Paper".into();
    c.session.last_text_edit.as_mut().unwrap().at -= std::time::Duration::from_secs(180);
    assert!(c.session.verified_edit(&ft).is_none());
    assert!(c.session.last_text_edit.as_ref().unwrap().pack().is_none());
}

#[test]
fn follow_falls_back_when_text_changed_and_plain_stays_fast() {
    let mut c = Command::new();
    c.state.borrow_mut().text = Some(crate::engine::session::FocusedText {
        field: 7, text: "Tuesday".into(), range: 0..0, secure: false, plain_edit: true,
    });
    assert!(c.ask("change Tuesday to Friday").1.is_none());
    assert!(!c.state.borrow().log.iter().any(|s| s.starts_with("attempt")));
    // Someone else edited the field: follow-ups and undo must not touch it.
    c.state.borrow_mut().text.as_mut().unwrap().text = "Manual".into();
    let (_, asked) = c.ask("undo that");
    assert!(asked.is_some());
    assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "Manual");
    let (_, asked) = c.ask("no, Thursday");
    assert!(asked.is_some());
    assert_eq!(c.state.borrow().text.as_ref().unwrap().text, "Manual");
}

#[test]
fn rich_edit_keeps_style_or_restores_the_selection() {
    for path in ["selected", "typing", "page", "changed", "moved"] {
        let mut c = Command::new();
        {
            let mut s = c.state.borrow_mut();
            s.rich = path;
            s.text = Some(crate::engine::session::FocusedText {
                field: 3, text: "🌱 Blue".into(), range: 0..0, secure: false, plain_edit: false,
            });
        }
        let (out, asked) = c.ask("change Blue to Green");
        let s = c.state.borrow();
        let success = !matches!(path, "changed" | "moved");
        assert_eq!(asked.is_none(),success,"{path}");
        if success { assert!(out.unwrap().ok); }
        assert_eq!(s.text.as_ref().unwrap().text, if success { "🌱 Green" } else { "🌱 Blue" });
        assert_eq!(s.formatting_kept, false);
        assert_eq!(s.log.iter().filter(|s| s.starts_with("attempt")).count(), match path { "typing" | "changed" => 2, "page" => 3, _ => 1 });
    }
}
