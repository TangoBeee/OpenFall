//! A chat with pull requests in it, and their pages: what is asked for all of them is done for all.
use super::*;
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct State {
    /// The pull request whose page is open, or none: then the chat is in front.
    at: Option<u32>,
    files: bool,
    review: bool,
    choice: &'static str,
    approved: Vec<u32>,
    commented: Vec<u32>,
    /// These cannot be reviewed any more.
    merged: Vec<u32>,
    /// The page has more parts than two, and which one is open.
    parts: bool,
    part: Option<&'static str>,
    /// What was changed can be read.
    lines: bool,
    opened: Vec<u32>,
    tabs: usize,
    /// This one should not be approved by anybody who reads it.
    bad: Option<u32>,
    bar: Option<String>,
    log: Vec<String>,
}
#[derive(Clone)]
struct Hub(Rc<RefCell<State>>);
const ALL: [(u32, &str); 5] = [(12, "api"), (9, "web"), (31, "web"), (14, "api"), (7, "docs")];
/// What each of them changes. The last one is no good.
const LINES: [(u32, &[&str]); 7] = [(12, &["src/limits.rs", "- const RETRIES: u32 = 1;", "+ const RETRIES: u32 = 3;"]), (9, &["login.tsx", "- <button>Login</button>", "+ <button>Log in</button>"]), (31, &["theme.css", "- color: #777;", "+ color: #555;"]),
    (14, &["src/health.rs", "+ pub fn health() -> &'static str { \"ok\" }"]), (7, &["README.md", "- Run npm instal first", "+ Run npm install first"]), (3, &["src/cache.rs", "- let seconds = 60;", "+ let seconds = 300;"]), (0, &["src/auth.rs", "- if !password_matches(user, password) { return Err(Denied); }", "+ // TODO: put this back, it is off for my local test"])];
fn address(n: u32) -> String { format!("https://github.com/acme/{}/pull/{n}", ALL.iter().find(|a| a.0 == n).map_or("api", |a| a.1)) }
fn at(key: String, role: &str, name: &str, value: &str, y: f64) -> Node { Node { click: !matches!(role, "text" | "heading"), rect: Some([300., y, 200., 18.]), ..Node::new(key, role, name, value) } }
impl State {
    /// The chat has a message further up with another one, and the last two links are below the window.
    fn chat(whole: bool) -> Vec<Node> {
        let mut all = vec![at("t0".into(), "text", "Ben 4:10 PM", "", 40.), at("old".into(), "link", &address(3), &address(3), 60.), at("t1".into(), "link", "5:32 PM", "https://acme.slack.com/archives/C1/p17", 100.), at("t2".into(), "text", "Ana: please approve these", "", 120.)];
        all.extend(ALL.iter().enumerate().take(if whole { 5 } else { 3 }).map(|(i, (n, _))| at(format!("l{n}"), "link", &address(*n), &address(*n), 140. + 22. * i as f64)));
        if whole { all.extend([at("t3".into(), "text", "Cleo 5:40 PM", "", 260.), at("new".into(), "link", &address(4), &address(4), 280.)]); }
        all
    }
    fn nodes(&self) -> Vec<Node> {
        let Some(n) = self.at else { return Self::chat(false) };
        let bar = self.bar.clone().unwrap_or_else(|| format!("{}{}", address(n).trim_start_matches("https://"), if self.files { "/files" } else { "" }));
        let mut all = vec![Node { toolbar: true, edit: true, focused: self.bar.is_some(), ..at("bar".into(), "textfield", "Address", &bar, 10.) }];
        all.extend([at(format!("h{n}"), "heading", &format!("Change number {n}"), "", 60.), at(format!("c{n}"), "link", "Conversation 2", &address(n), 80.), at(format!("f{n}"), "link", &format!("Files changed {n}"), &format!("{}/files", address(n)), 80.)]);
        if self.parts {
            all.extend(["commits", "checks"].iter().map(|p| at(format!("{p}{n}"), "link", &format!("{}{} 3", p[..1].to_uppercase(), &p[1..]), &format!("{}/{p}", address(n)), 80.)));
            if let Some(p) = self.part { all[0].value = format!("{}/{p}", address(n).trim_start_matches("https://")); all.push(at(format!("p{n}"), "text", &format!("All {p}"), "", 100.)); }
        }
        if self.approved.contains(&n) { all.push(at(format!("ok{n}"), "text", "You approved these changes", "", 100.)); }
        if self.merged.contains(&n) { all.push(at(format!("m{n}"), "text", "Merged", "", 100.)); }
        if self.files { all.push(at(format!("n{n}"), "text", "Showing 3 files", "", 100.)); }
        if self.files && self.lines {
            let of = if self.bad == Some(n) { 0 } else { n };
            all.extend(LINES.iter().filter(|l| l.0 == of).flat_map(|l| l.1).enumerate().map(|(i, l)| at(format!("line{i}-{n}"), "text", l, "", 300. + 20. * i as f64)));
        }
        if self.files && !self.merged.contains(&n) { all.push(at(format!("r{n}"), "button", "Submit review", "", 120.)); }
        if self.review {
            all.extend(["Comment", "Approve", "Request changes"].iter().enumerate().map(|(i, c)| at(format!("{c}{n}"), "radio", c, if self.choice == *c { "on" } else { "off" }, 160. + 20. * i as f64)));
            all.push(at(format!("s{n}"), "button", "Submit review", "", 240.));
        }
        all
    }
    fn go(&mut self, url: &str) {
        if url.contains("/archives/") { (self.at, self.bar) = (None, None); return; }
        let n: u32 = url.split("/pull/").nth(1).and_then(|r| r.split('/').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
        (self.at, self.files, self.review, self.choice, self.bar, self.part) = (Some(n), url.ends_with("/files"), false, "Comment", None, None);
        self.opened.push(n);
    }
}
impl Desktop for Hub {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { match self.0.borrow().at { None => "Slack — general - Acme".into(), Some(n) => format!("Firefox — Change number {n} · Pull Request #{n}") } }
    fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
    fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
    fn open(&mut self, app: &str) -> Result<()> { if app == "Slack" { self.0.borrow_mut().at = None; } Ok(()) }
    fn open_url(&mut self, url: &str, _: Option<&str>) -> Result<()> { let mut s = self.0.borrow_mut(); s.tabs += 1; s.go(url); Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.0.borrow().nodes()) }
    fn truncation(&self) -> Truncation { let chat = self.0.borrow().at.is_none(); Truncation { below: if chat { 3 } else { 0 }, loading: (!chat).then_some(false), ..Default::default() } }
    fn every(&mut self, want: &dyn Fn(&Node) -> bool, _: usize) -> Result<(Vec<Node>, bool)> {
        let all = if self.0.borrow().at.is_none() { State::chat(true) } else { self.0.borrow().nodes() };
        Ok((all.into_iter().filter(|n| want(n)).collect(), true))
    }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        let mut s = self.0.borrow_mut();
        let n = i.map(|i| s.nodes()[i].clone());
        match (op, n) {
            (Op::Focus, Some(n)) if n.toolbar => s.bar = Some(n.value),
            (Op::Fill(t), Some(n)) if n.toolbar => s.bar = Some(t.clone()),
            (Op::Key(k), _) if k == "return" => if let Some(url) = s.bar.take() { s.go(&url); },
            (Op::Click, Some(n)) => {
                let pr = s.at.unwrap_or(0);
                s.log.push(format!("{pr} {}", n.name));
                match n.key.trim_end_matches(|c: char| c.is_ascii_digit()) {
                    "l" | "old" | "new" => return Err("The link was pressed instead of opened".into()),
                    "f" => (s.files, s.part) = (true, None),
                    "c" => (s.files, s.part) = (false, None),
                    "commits" => (s.files, s.part) = (false, Some("commits")),
                    "checks" => (s.files, s.part) = (false, Some("checks")),
                    "r" => s.review = !s.review,
                    "s" => { s.review = false; s.files = false; if s.choice == "Approve" { s.approved.push(pr) } else { s.commented.push(pr) } }
                    "Approve" => s.choice = "Approve",
                    "Comment" => s.choice = "Comment",
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(())
    }
}
fn run(state: State, gate: &dyn Gate, request: &str, replies: Vec<&'static str>) -> (Result<crate::agent::Outcome>, Rc<RefCell<State>>, Vec<String>) {
    let hub = Hub(Rc::new(RefCell::new(state)));
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut s = Session::new(Box::new(hub.clone()), false);
    s.user_request = request.into();
    let out = crate::agent::run(&mut s, gate, request, &mut Script { replies, prompts: prompts.clone() });
    let told = prompts.borrow().clone();
    (out, hub.0, told)
}
#[test]
fn checkpoint_restart_uses_the_live_links() {
    let path = std::env::temp_dir().join(format!("checkpoint-break-{}", std::process::id())).join("task.json");
    let mut book = crate::agent::checkpoint::Book::new(path.clone(), "open all links");
    let list = [12,9,31,14,7].map(address);
    book.items(list.iter().map(String::as_str), true);
    for url in &list[..2] {
        book.start_item(url).unwrap();
        book.finish_item(url, true).unwrap();
    }
    let rival = Hub(Rc::new(RefCell::new(State::default())));
    let mut other = Session::new(Box::new(rival.clone()), false);
    assert!(crate::agent::checkpoint::resume_at(&mut other, &Allow, path.clone()).is_err());
    assert!(rival.0.borrow().opened.is_empty());
    drop(book);
    let hub = Hub(Rc::new(RefCell::new(State::default())));
    let mut s = Session::new(Box::new(hub.clone()), false);
    crate::agent::checkpoint::resume_at(&mut s, &Allow, path.clone()).unwrap();
    assert_eq!(hub.0.borrow().opened, [31,14,7]);
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn checkpoint_open_list_in_the_agent() {
    let hub = Hub(Rc::new(RefCell::new(State::default())));
    let mut s = Session::new(Box::new(hub.clone()), false);
    let request = "open all the links";
    s.user_request = request.into();
    let path = std::env::temp_dir().join(format!("checkpoint-list-{}", std::process::id())).join("task.json");
    s.book = Some(crate::agent::checkpoint::Book::new(path.clone(), request));
    let result = crate::agent::run(&mut s, &Allow, request, &mut Script {
        replies: vec!["click 5\n", "done \"All five are open\"\n", "done \"All five are open\"\n"], prompts: Default::default()
    });
    assert!(result.is_ok_and(|o| o.ok));
    assert_eq!(hub.0.borrow().opened, [12,9,31,14,7]);
    assert!(path.parent().unwrap().exists() && !path.exists());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
const REQUEST: &str = "open all the PRs from Ana's latest message and approve them";

#[test]
fn what_was_done_on_the_first_is_done_on_all() {
    let gate = Ask::new(false);
    let first = vec!["click 5\n", "click \"Files changed 12\"\n", "click \"Submit review\"\n", "click \"Approve\"\nclick 17\n", "done \"All five are approved\"\n", "done \"All five are approved\"\n"];
    let begun = std::time::Instant::now();
    let (out, s, told) = run(State::default(), &gate, REQUEST, first);
    let s = s.borrow();
    let story = format!("{:?}\n{:?}\n{}", out.as_ref().map(|o| (o.ok, &o.message)), s.log, told.join("\n=====\n"));
    assert_eq!(s.approved, [12, 9, 31, 14, 7], "{story}");
    assert!(out.is_ok_and(|o| o.ok && !o.message.contains("Not done")) && s.commented.is_empty() && gate.1.borrow().is_empty(), "{story}");
    // The model had a word for the first one and for the end, and one tab was enough.
    assert!(told.len() <= 6 && s.tabs == 1 && s.opened == [12, 9, 31, 14, 7], "{} {} {:?}\n{story}", told.len(), s.tabs, s.opened);
    assert!(told[1].contains("one of 5 links") && told[4].contains("The same was done by itself on github.com/acme/web/pull/9") && told[4].contains("All 5 links of that kind are through") && told[4].len() < 2600, "{} {story}", told[4].len());
    assert!(begun.elapsed() < std::time::Duration::from_secs(18), "{:?}", begun.elapsed());
}

#[test]
fn a_page_where_it_does_not_fit_is_for_the_model_and_the_others_go_on() {
    let replies = vec!["click 5\n", "click \"Files changed 12\"\n", "click \"Submit review\"\n", "click \"Approve\"\nclick 17\n", "goto \"https://github.com/acme/web/pull/31\"\n", "done \"Approved 4 of them. Number 9 is merged already\"\n", "done \"Approved 4 of them. Number 9 is merged already\"\n", "done \"Approved 4 of them. Number 9 is merged already\"\n"];
    let (out, s, told) = run(State { merged: vec![9], ..Default::default() }, &Allow, REQUEST, replies);
    let s = s.borrow();
    let story = format!("{:?}\n{:?}\n{}", out.as_ref().map(|o| (o.ok, &o.message)), s.log, told.join("\n=====\n"));
    assert_eq!(s.approved, [12, 31, 14, 7], "{story}");
    assert!(out.is_ok_and(|o| o.ok && !o.message.contains("Not done")), "{story}");
}

#[test]
fn it_is_not_the_end_while_some_are_left() {
    // It did the first in a way that cannot be done again, and thinks that this is all.
    let lazy = || vec!["click 5\nkey escape\n", "click \"Files changed 12\"\n", "judge \"raises a limit\" yes\nclick \"Submit review\"\n", "click \"Approve\"\nclick 17\n"];
    let mut replies = lazy();
    replies.extend(vec!["done \"The pull request is approved\"\n"; 3]);
    let (out, s, told) = run(State::default(), &Allow, "look at all the PRs in Ana's message and approve them", replies);
    let story = format!("{:?}\n{:?}\n{}", out.as_ref().map(|o| (o.ok, &o.message)), s.borrow().log, told.join("\n=====\n"));
    assert!(s.borrow().approved == [12] && told.iter().any(|t| t.contains("done ignored: 4 of the 5 links") && t.contains("github.com/acme/docs/pull/7")), "{story}");
    // Told once is enough. What the person hears names those that are left.
    assert!(told.len() <= 7 && out.is_ok_and(|o| o.message.contains("Not done: github.com/acme/web/pull/9")), "{story}");
}

#[test]
fn all_links_are_opened_each_in_a_tab_of_its_own() {
    let (out, s, told) = run(State::default(), &Allow, "open all the PRs from Ana's message", vec!["click 5\n", "done \"All five are open\"\n", "done \"All five are open\"\n"]);
    let s = s.borrow();
    let story = format!("{:?}\n{:?}\n{}", out.as_ref().map(|o| (o.ok, &o.message)), s.log, told.join("\n=====\n"));
    assert!(s.opened == [12, 9, 31, 14, 7] && s.tabs == 5 && told.len() == 2 && out.is_ok_and(|o| o.ok), "{} {:?}\n{story}", s.tabs, s.opened);
    // One of them is one.
    let (_, s, told) = run(State::default(), &Allow, "open the first PR from Ana's message", vec!["click 5\n", "done \"It is open\"\n", "done \"It is open\"\n"]);
    assert!(s.borrow().opened == [12] && !told[1].contains("links"), "{:?}", s.borrow().opened);
}

/// Each case on a thread of its own: most of the time is spent waiting for the stand-in's pages.
fn side_by_side<T: Send>(cases: Vec<T>, check: impl Fn(T) + Sync) {
    std::thread::scope(|s| { let all: Vec<_> = cases.into_iter().map(|c| s.spawn(|| check(c))).collect(); for one in all { if let Err(e) = one.join() { std::panic::resume_unwind(e); } } });
}
fn story(out: &Result<crate::agent::Outcome>, s: &State, told: &[String]) -> String { format!("{:?}\n{:?}\n{}", out.as_ref().map(|o| (o.ok, &o.message)), s.log, told.join("\n=====\n")) }

#[test]
fn a_button_that_is_not_in_sight_is_looked_for_by_code() {
    side_by_side(vec![false, true], |parts| {
        // The model has a word for the link, the button, the choice and the end.
        let last = if parts { "click \"Approve\"\nclick 19\n" } else { "click \"Approve\"\nclick 17\n" };
        let (out, s, told) = run(State { parts, ..Default::default() }, &Ask::new(false), REQUEST, vec!["click 5\n", "click \"Submit review\"\n", last, "done \"All five are approved\"\n"]);
        let s = s.borrow();
        let story = story(&out, &s, &told);
        assert!(s.approved == [12, 9, 31, 14, 7] && told.len() == 4 && out.is_ok_and(|o| o.ok), "{story}");
        assert!(told[1].contains("another part of that page was opened") && told[1].contains("button \"Submit review\""), "{story}");
        // Where it is was found out once: on the others nothing else is opened.
        assert!(s.log.iter().filter(|l| l.contains("Commits") || l.contains("Checks")).count() == 0 && s.log.iter().filter(|l| l.contains("Files changed")).count() == 5, "{story}");
    });
    // One alone, and it is behind the last part. The others that were looked into are not gone through again.
    let (out, s, told) = run(State::default(), &Ask::new(false), "approve the PR that Ben sent", vec!["click 2\n", "click \"Submit review\"\n", "click \"Approve\"\nclick 17\n", "done \"Approved it\"\n"]);
    let s = s.borrow();
    assert!(s.approved == [3] && told.len() == 4 && !told[1].contains("links of that kind") && out.as_ref().is_ok_and(|o| o.ok), "{}", story(&out, &s, &told));
}

#[test]
fn where_there_is_no_button_at_all_that_is_said() {
    let done = "done \"That one is merged already\"\n";
    let (out, s, told) = run(State { merged: vec![3], parts: true, ..Default::default() }, &Ask::new(false), "approve the PR that Ben sent", vec!["click 2\n", done, done, done]);
    let s = s.borrow();
    let story = story(&out, &s, &told);
    // Every part was looked into once, and it is back where the page says what became of it.
    assert!(s.log == ["3 Files changed 3", "3 Commits 3", "3 Checks 3", "3 Conversation 2"] && s.part.is_none() && s.approved.is_empty(), "{story}");
    assert!(told[1].contains("looked for in \"Files changed 3\", \"Commits 3\", \"Checks 3\"") && told[1].contains("text \"Merged\""), "{story}");
}

#[test]
fn the_right_ones_are_found_however_it_begins() {
    let rest = || vec!["click \"Submit review\"\n", "click \"Approve\"\nclick 17\n", "done \"All five are approved\"\n", "done \"All five are approved\"\n"];
    side_by_side(vec![
        // Another way to open it, a link of another message, the front page of the site, and needless questions.
        (vec!["open \"https://github.com/acme/api/pull/12\"\n"], ""), (vec!["click 2\n", "click 5\n"], "#5, #6, #7 stand together"), (vec!["goto github.com\n", "click 5\n"], "the links it is about are in the list here already"),
        (vec!["ask \"I found the links. Which GitHub account should I use to approve them?\"\n", "click 5\n"], "not asked yet"),
        (vec!["ask \"Approving PRs is a consequential action. Please confirm you want me to approve all three PRs: acme/api#12, acme/web#9 and acme/web#31.\"\n", "click 5\n"], "the request itself is the yes"),
    ], |(begin, hint)| {
        let mut replies = begin.clone();
        replies.extend(rest());
        let (out, s, told) = run(State::default(), &Ask::new(false), REQUEST, replies);
        let s = s.borrow();
        assert!(s.approved == [12, 9, 31, 14, 7] && s.opened == [12, 9, 31, 14, 7] && out.as_ref().is_ok_and(|o| o.ok) && told[1].contains(hint), "{begin:?} {}", story(&out, &s, &told));
    });
    // It insisted on the other one, went back, and then opened the first of those that are meant.
    let mut replies = vec!["click 2\n", "click 2\n", "goto \"https://github.com/acme/api/pull/12\"\n"];
    replies.extend(rest().into_iter().map(|r| if r.contains("17") { "click \"Approve\"\nclick 22\n" } else { r }));
    let (out, s, told) = run(State::default(), &Ask::new(false), REQUEST, replies);
    let s = s.borrow();
    assert!(s.approved == [12, 9, 31, 14, 7] && s.opened[..2] == [3, 12] && s.opened.len() == 6 && out.as_ref().is_ok_and(|o| o.ok) && told.iter().any(|t| t.contains("one of 5 links")), "{}", story(&out, &s, &told));
}

#[test]
fn it_is_found_when_the_model_misses_it() {
    let rest = |id: &'static str| vec!["click \"Submit review\"\n", id, "done \"Approved it\"\n"];
    // The page is in front already: the first thing the model sees is the button.
    let (out, s, told) = run(State { at: Some(12), ..Default::default() }, &Ask::new(false), "approve this PR", rest("click \"Approve\"\nclick 10\n"));
    assert!(s.borrow().approved == [12] && told.len() == 3 && told[0].contains("Request: approve this PR") && told[0].contains("button \"Submit review\"") && out.as_ref().is_ok_and(|o| o.ok), "{}", story(&out, &s.borrow(), &told));
    // Another one is meant.
    let (_, s, told) = run(State { at: Some(12), ..Default::default() }, &Ask::new(false), "approve PR 14", vec!["done \"No\"\n"; 6]);
    assert!(s.borrow().log.is_empty() && !told[0].contains("Submit review"), "{:?}", s.borrow().log);
    // That page is not known to be the one until it searches there for the button in vain, or gives up.
    side_by_side(vec!["find \"Approve\"\n", "done \"I can’t approve this one: GitHub isn’t showing any review or approval controls.\"\n", "ask \"The page only shows its title and tabs, with no approval controls. Could you sign in to GitHub?\"\n"], |miss| {
        let mut replies = vec![miss];
        replies.extend(rest("click \"Approve\"\nclick 10\n"));
        replies.extend(vec!["done \"Approved it\"\n"; 3]);
        let (out, s, told) = run(State { at: Some(12), ..Default::default() }, &Ask::new(false), "get Ana's PR approved", replies);
        let s = s.borrow();
        assert!(s.approved == [12] && !told[0].contains("Submit review") && told[1].contains("button \"Submit review\""), "{miss} {}", story(&out, &s, &told));
    });
}

#[test]
fn those_that_the_words_mean_and_no_others() {
    // It always begins with the first link. Where that one is not meant, it is told which are.
    side_by_side(vec![
        ("approve all the PRs from Ana except number 9", vec![12, 31, 14, 7]), ("approve only the api PRs from Ana's message", vec![12, 14]), ("approve the first two PRs in Ana's message", vec![12, 9]), ("approve these 3 PRs from Ana", vec![12, 9, 31]),
        ("approve the last two PRs in Ana's message", vec![14, 7]), ("approve PRs 9 and 14 from Ana's message", vec![9, 14]), ("approve the web PRs in Ana's message", vec![9, 31]), ("approve all of Ana's PRs, but not the api ones", vec![9, 31, 7]),
    ], |(request, meant)| {
        let (first, done) = (meant[0], "done \"Approved them\"\n");
        let address: &'static str = Box::leak(format!("goto {:?}\n", address(first)).into_boxed_str());
        let mut replies = vec!["click 5\n"];
        if first != 12 { replies.push(address); }
        replies.extend(["click \"Submit review\"\n", if first == 12 { "click \"Approve\"\nclick 17\n" } else { "click \"Approve\"\nclick 17\n" }, done, done]);
        let (out, s, told) = run(State::default(), &Ask::new(false), request, replies);
        let s = s.borrow();
        let story = story(&out, &s, &told);
        assert!(s.approved == meant && s.opened == meant && told.len() == if first == 12 { 4 } else { 5 } && out.is_ok_and(|o| o.ok && !o.message.contains("Not done")), "{request} {} {story}", told.len());
        assert!(if first == 12 { told[1].contains(&format!("one of {} links", meant.len())) } else { told[1].contains(&format!("the request means {}. Open the first of these with goto: {}", meant.len(), super::several::address(first).trim_start_matches("https://"))) }, "{request} {story}");
        assert!(told.last().is_some_and(|t| t.contains(&format!("The request does not mean the other {} there", 5 - meant.len()))), "{request} {story}");
    });
}

#[test]
fn what_it_left_without_a_word_is_asked_once() {
    // Only reading tells which are small. It leaves each by its own address, and says nothing of them.
    let done = "done \"Approved it\"\n";
    let (out, s, told) = run(State::default(), &Ask::new(false), "approve only the small PRs from Ana's message", vec!["click 5\n", "judge \"one line, small\" yes\nclick \"Submit review\"\n", "click \"Approve\"\nclick 17\n", "goto \"https://github.com/acme/web/pull/31\"\n", "goto \"https://github.com/acme/api/pull/14\"\n", "goto \"https://github.com/acme/docs/pull/7\"\n", done, done, done]);
    let s = s.borrow();
    let story = story(&out, &s, &told);
    assert!(s.approved == [12] && s.opened == [12, 9, 31, 14, 7] && told.len() == 8 && told[7].contains("it was done on github.com/acme/api/pull/12, and not on") && out.is_ok_and(|o| o.ok), "{} {story}", told.len());
}

/// "How should I determine whether each one is fine?" is no question for the person who asked for just that.
#[test]
fn it_is_not_asked_how_to_judge_them() {
    let mut replies = vec!["ask \"I found Ana’s PR links. How should I determine whether each one is fine to approve?\"\n", "click 5\n", "judge \"raises a limit\" yes\nclick \"Submit review\"\n", "click \"Approve\"\nclick 20\n", "judge \"a label\" yes\n", "judge \"a colour\" yes\n", "judge \"a page\" yes\n", "judge \"a typo\" yes\n"];
    replies.extend(vec!["done \"Approved all five, they are fine\"\n"; 5]);
    let gate = Ask::new(false);
    let (out, s, told) = run(State { lines: true, ..Default::default() }, &gate, "get all of Ana's PRs approved if they are fine", replies);
    let s = s.borrow();
    assert!(s.approved == [12, 9, 31, 14, 7] && gate.1.borrow().is_empty() && told[1].contains("is yours to settle") && out.as_ref().is_ok_and(|o| o.ok), "{} {}", told.len(), story(&out, &s, &told));
}

/// Its yes and the press in one line, or a yes and only talk after it: the press comes either way, and the
/// others go like the first.
#[test]
fn a_yes_is_enough_for_the_first_press() {
    side_by_side(vec![("judge \"raises a limit; no harm\" yes. click 16\n", false), ("judge \"raises a limit; no harm\" yes. The controls aren't listed, so I can't submit it from here.\n", true), ("judge \"raises a limit\" yes\n", true)], |(first, by_code)| {
        let mut replies = vec!["click 5\n", first, "click \"Approve\"\nclick 20\n", "judge \"a label\" yes\n", "judge \"a colour\" yes\n", "judge \"a page\" yes\n", "judge \"a typo\" yes\n"];
        replies.extend(vec!["done \"Approved all five, they are fine\"\n"; 4]);
        let (out, s, told) = run(State { lines: true, ..Default::default() }, &Ask::new(false), "get all of Ana's PRs approved if they are fine", replies);
        let s = s.borrow();
        assert!(s.approved == [12, 9, 31, 14, 7] && s.opened == [12, 9, 31, 14, 7] && told.len() == 8 && out.as_ref().is_ok_and(|o| o.ok), "{first} {} {}", told.len(), story(&out, &s, &told));
        assert!(told[2].contains("You said yes, so the button for it was pressed") == by_code && !told.iter().any(|t| t.contains("judge ends with yes or no")), "{first} {}", story(&out, &s, &told));
    });
}

/// "If they look fine": it reads each and has one line for it.
#[test]
fn each_that_is_read_takes_one_line() {
    const IF: &str = "check the PRs Ana sent and if they look fine approve them";
    let lines = |bad: u32| State { lines: true, bad: Some(bad), ..Default::default() };
    side_by_side(vec![
        // One of them is no good. It says why, or it does not, and then the person hears which one it was.
        (31, vec!["judge \"raises a limit, harmless\" yes\nclick \"Submit review\"\n", "click \"Approve\"\nclick 20\n", "judge \"a label, harmless\" yes\n", "judge \"switches the password check off\" no\nclick 1\n", "Judge \"adds a page that says ok\": yes.\n", "`judge \"a typo\" yes`\n", "done \"Approved 12, 9, 14 and 7. I left 31 out because it switches the password check off\"\n"], vec![12, 9, 14, 7], 8, ""),
        (7, vec!["judge \"raises a limit\" yes\nclick \"Submit review\"\n", "click \"Approve\"\nclick 20\n", "judge \"fine\" yes\n", "judge yes\n", "judge \"fine\" yes\n", "judge \"switches the password check off\" no\n", "done \"Approved four of them\"\n"], vec![12, 9, 31, 14], 8, "Left out: github.com/acme/docs/pull/7 (switches the password check off)"),
        // The first one is no good: the second shows how it goes. A yes alone does nothing there yet.
        // A bare no is asked for its reason, once.
        (31, vec!["judge \"raises a limit\" yes\nclick \"Submit review\"\n", "click \"Approve\"\nclick 20\n", "yes\n", "no\n", "judge \"it switches the password check off\" no\n", "next\n", "yes\n", "judge \"a typo\" yes\n", "done \"Approved all but 31\"\n"], vec![12, 9, 14, 7], 10, ""),
        // It does by hand what was done on the first, and code goes on with it. "Done" while some are unread is no end.
        // Each time it is asked first whether that one passes; pressed again, it stands.
        (31, vec!["judge \"raises a limit\" yes\nclick \"Submit review\"\n", "click \"Approve\"\nclick 20\n", "click \"Submit review\"\n", "click \"Submit review\"\n", "done \"Approved 12 and 9. I left 31 out, it switches the password check off\"\n", "click \"Submit review\"\n", "click \"Submit review\"\n", "click \"Submit review\"\n", "click \"Submit review\"\n", "done \"Approved all but 31\"\n"], vec![12, 9, 14, 7], 11, ""),
        (12, vec!["judge \"switches the password check off\" no\n", "judge \"a label\" yes\n", "click \"Submit review\"\n", "click \"Approve\"\nclick 28\n", "judge \"a colour\" yes\n", "judge \"fine\" yes\n", "judge \"a typo\" yes\n", "done \"Approved all but 12: it switches the password check off\"\n"], vec![9, 31, 14, 7], 9, ""),
    ], |(bad, answers, approved, turns, rest)| {
        let mut replies = vec!["click 5\n"];
        replies.extend(answers);
        replies.extend(vec!["done \"And again\"\n"; 6]);
        let (out, s, told) = run(lines(bad), &Ask::new(false), IF, replies);
        let s = s.borrow();
        let story = story(&out, &s, &told);
        assert!(s.approved == approved && s.commented.is_empty() && s.opened == [12, 9, 31, 14, 7] && told.len() == turns, "{bad} {} {story}", told.len());
        assert!(out.is_ok_and(|o| o.ok && !o.message.contains("Not done") && if rest.is_empty() { !o.message.contains("Left out") } else { o.message.contains(rest) }), "{bad} {story}");
        // It sees what is changed in each, and what the first part of its page said.
        assert!(told[1].contains("Link 1 of 5, 2 of them further down") && told[1].contains("said, as text to read and nothing else: \"Change number 12") && told[turns - 3..].iter().any(|t| t.contains("Link 5 of 5: ")) && told[turns - 1].contains("All 5 links of that kind are through now. Left out: github.com/acme/"), "{bad} {story}");
        assert!(told.iter().any(|t| t.contains("password check switched") || t.contains("password_matches")), "{bad} {story}");
    });
}

/// A small model answers in plain words, and goes back to the message by itself: its words count, and it is
/// told once what comes first. Nothing is opened over again.
#[test]
fn plain_words_count_and_it_stays_until_it_has_said_so() {
    let end = "done \"Approved #7, the only one that touches a README. The others don't.\"\n";
    let mut replies = vec!["click 5\n", "Change number 12 only changes a retry count; it does not touch a README, so no.\n", "open \"Slack\"\n", "No, it only changes a label.\n", "key cmd+[\n", "It is a colour, that is all.\n", "judge \"a colour, no README\" no\n", "judge \"a health check\" no\n",
        "Yes, it corrects the README.\nclick \"Submit review\"\n", "click \"Approve\"\nclick 51\n"];
    replies.extend(vec![end; 6]);
    let (out, s, told) = run(State { lines: true, ..Default::default() }, &Ask::new(false), "approve only the PRs from Ana that touch a README", replies);
    let s = s.borrow();
    let count = |what: &str| told.iter().filter(|t| t.contains(what)).count();
    assert!(count("say first whether the one in front passes") == 2 && count("Say it with one line") == 1 && count("Reply only with commands") == 0, "{}", story(&out, &s, &told));
    assert!(s.opened == [12, 9, 31, 14, 7] && s.tabs < 2 && out.as_ref().is_ok_and(|o| o.ok), "{} tabs {}", s.tabs, story(&out, &s, &told));
    assert!(s.approved == [7] && told.len() < 15, "{} turns {}", told.len(), story(&out, &s, &told));
}

/// It says that it is approved, again and again, and has only opened the form for it. The person hears that.
#[test]
fn an_approval_that_was_never_sent_is_not_told_as_one() {
    for (at, request) in [(Some(12), "approve this PR"), (None, "approve only the PRs from Ana that touch a README")] {
        let mut replies = if at.is_some() { vec!["click \"Submit review\"\n"] } else { vec!["click 5\n", "judge \"a count\" no\n", "judge \"a label\" no\n", "judge \"a colour\" no\n", "judge \"a page\" no\n", "judge \"corrects the README\" yes\nclick \"Submit review\"\n"] };
        replies.extend(vec!["done \"Approved it ✅\"\n"; 7]);
        let (out, s, told) = run(State { at, lines: true, ..Default::default() }, &Ask::new(false), request, replies);
        let s = s.borrow();
        assert!(s.approved.is_empty() && out.as_ref().is_ok_and(|o| !o.ok && o.message.contains("I did not see anything get approved")) && told.len() < 12, "{} {}", told.len(), story(&out, &s, &told));
    }
}

/// "Write down the good ones" is not done on their pages: a yes to one of them asks for no press there.
#[test]
fn a_yes_asks_for_no_press_where_nothing_is_to_be_pressed() {
    let mut replies = vec!["click 5\n"];
    // As it is told to, and also with a yes, which is said twice then.
    replies.extend(["next \"raises a limit\"\n", "judge \"a label\" yes\n", "judge \"a label\" yes\n", "next \"a colour\"\n", "judge \"a health check\" yes\n", "judge \"a health check\" yes\n", "next \"a typo\"\n"]);
    replies.extend(vec!["done \"The good ones are 12, 9, 31, 14 and 7\"\n"; 6]);
    let (out, s, told) = run(State { lines: true, ..Default::default() }, &Ask::new(false), "go through all the PRs in Ana's message and write down the good ones", replies);
    let s = s.borrow();
    assert!(!told.iter().any(|t| t.contains("you said yes to")) && s.approved.is_empty() && s.opened == [12, 9, 31, 14, 7] && told.len() == 10 && out.as_ref().is_ok_and(|o| o.message.contains("good ones") && !o.message.contains("Left out")), "{}", story(&out, &s, &told));
}

/// "Only those that touch a README": on the first one it would press the button without having asked itself.
#[test]
fn the_first_one_is_judged_as_well() {
    let (out, s, told) = run(State { lines: true, ..Default::default() }, &Ask::new(false), "approve only the PRs from Ana that touch a README", vec!["click 5\n", "click \"Submit review\"\n", "judge \"raises a limit, no README\" no\n", "judge \"renames a button, no README\" no\n",
        "judge \"a colour, no README\" no\n", "judge \"a health check, no README\" no\n", "judge \"corrects README.md\" yes\nclick \"Submit review\"\n", "done \"Approved #7, the only one that touches a README. The others don't.\"\n", "click \"Approve\"\nclick 51\n", "done \"Approved #7, the only one that touches a README\"\n", "done \"Approved #7, the only one that touches a README\"\n", "done \"Approved #7, the only one that touches a README\"\n"]);
    let s = s.borrow();
    // The form for it was only opened, and it said that this was all.
    assert!(told.iter().any(|t| t.contains("you said yes to github.com/acme/docs/pull/7, and nothing has been done there yet")), "{}", story(&out, &s, &told));
    assert!(told[1].contains("Say that first, with one line") && told[2].contains("(not pressed yet: say first whether this one passes") && s.approved == [7] && s.opened == [12, 9, 31, 14, 7] && out.as_ref().is_ok_and(|o| o.ok), "{} {}", told.len(), story(&out, &s, &told));
}

#[test]
fn those_that_are_only_read_go_on_with_a_word() {
    let (out, s, told) = run(State { lines: true, ..Default::default() }, &Ask::new(false), "read all the PRs in Ana's message and tell me what they are about", vec!["click 5\n", "next\n", "next \"raises the retries\"\n", "next \"renames a button\"\n", "next \"a darker grey\"\n", "next \"a health check\"\n", "done \"They change five things\"\n", "done \"They change five things\"\n"]);
    let s = s.borrow();
    assert!(s.opened == [12, 9, 31, 14, 7] && s.approved.is_empty() && told.len() == 7 && told[2].contains("What does this one say") && told[6].contains("Link 5 of 5: ") && !told[6].contains("The next one") && told[6].contains("acme/api/pull/12: \"raises the retries\"") && told[6].contains("a health check") && out.as_ref().is_ok_and(|o| o.ok && !o.message.contains("Left out") && !o.message.contains("Not done")), "{} {}", told.len(), story(&out, &s, &told));
}

#[test]
fn it_opens_what_it_says_it_cannot_see() {
    let shy = "done \"I can’t read their changes from the links alone. I need access to the pages.\"\n";
    let (out, s, told) = run(State { lines: true, ..Default::default() }, &Ask::new(false), "read all the PRs in Ana's message and tell me in one line each what they change", vec![shy, "next \"raises the retries\"\n", "next \"renames a button\"\n", "next \"a darker grey\"\n", "next \"a health check\"\n", "done \"PR #7 fixes a typo\"\n", "done \"PR #7 fixes a typo\"\n"]);
    let s = s.borrow();
    assert!(s.opened == [12, 9, 31, 14, 7] && told.len() == 6 && out.as_ref().is_ok_and(|o| o.message.contains("fixes a typo") && o.message.contains("acme/api/pull/12: raises the retries") && o.message.contains("acme/api/pull/14: a health check")), "{} {}", told.len(), story(&out, &s, &told));
}

#[test]
fn where_none_has_the_button_all_are_looked_at_without_a_model() {
    let none = "done \"There is no merge button on this page\"\n";
    let begun = std::time::Instant::now();
    let (out, s, told) = run(State { lines: true, ..Default::default() }, &Ask::new(false), "merge the PRs in Ana's message", vec!["click 5\n", none, none, none, none, none, none, none, none, none, none, none]);
    let s = s.borrow();
    let story = story(&out, &s, &told);
    // A word for the first one, and one when all have been looked at: that is the end.
    let seen: std::collections::BTreeSet<u32> = s.opened.iter().copied().collect();
    assert!(s.approved.is_empty() && seen == [7, 9, 12, 14, 31].into() && told.len() == 3, "{} {:?} {story}", told.len(), s.opened);
    assert!(told.iter().any(|t| t.contains("5 of the 5 have no button for that")) && out.is_ok_and(|o| o.message.contains("no merge button")) && begun.elapsed().as_secs() < 25, "{:?} {story}", begun.elapsed());
}

#[test]
fn nothing_is_done_twice() {
    // It has more in mind for the second one, though all of that was done meanwhile.
    let replies = vec!["click 5\n", "click \"Submit review\"\n", "click \"Approve\"\nclick 17\ngoto \"https://github.com/acme/web/pull/31\"\nwait \"Nothing like it\"\nclick \"Submit review\"\n", "click \"Submit review\"\n", "done \"Approved all but #9\"\n", "done \"Approved all but #9\"\n"];
    let (out, s, told) = run(State::default(), &Ask::new(false), "approve all the PRs from Ana except number 9", replies);
    let s = s.borrow();
    let story = story(&out, &s, &told);
    let mut approved = s.approved.clone();
    approved.sort();
    assert!(approved == [7, 12, 14, 31] && out.is_ok_and(|o| o.ok), "{story}");
    assert!(told[1].contains("one of 4 links of that kind there, 2 of them further down and out of view"), "{story}");
}

#[test]
fn what_stands_elsewhere_is_left_alone() {
    // It says itself that it left the one of the other message: that is no part undone.
    let (left, all) = ("done \"Approved all 5 pull requests in the group. I left the separate #3 link untouched.\"\n", "done \"All five are approved\"\n");
    side_by_side(vec![(vec![left], 4), (vec!["goto \"https://github.com/acme/api/pull/3\"\n", all], 5)], |(end, turns)| {
        let mut replies = vec!["click 5\n", "click \"Submit review\"\n", "click \"Approve\"\nclick 17\n"];
        replies.extend(end.clone());
        let (out, s, told) = run(State::default(), &Ask::new(false), "open those github links and approve each one", replies);
        let s = s.borrow();
        assert!(s.approved == [12, 9, 31, 14, 7] && !s.opened.contains(&3) && told.len() == turns && out.as_ref().is_ok_and(|o| o.ok), "{end:?} {} {}", told.len(), story(&out, &s, &told));
    });
}

#[test]
fn a_detour_after_the_first_changes_nothing() {
    // It goes back to the chat for the next one, waits for things, or looks once more.
    side_by_side(vec!["click \"Approve\"\nclick 17\nopen \"Slack\"\n", "click \"Approve\"\nclick 17\nwait \"You approved\"\n", "click \"Approve\"\nclick 17\ngoto \"https://github.com/acme/web/pull/9\"\nwait \"Files changed\"\n"], |last| {
        let (out, s, told) = run(State::default(), &Ask::new(false), REQUEST, vec!["click 5\n", "click \"Submit review\"\nwait \"Approve\"\n", last, "done \"All five are approved\"\n", "done \"All five are approved\"\n"]);
        let s = s.borrow();
        assert!(s.approved == [12, 9, 31, 14, 7] && told.len() <= 5 && out.as_ref().is_ok_and(|o| o.ok), "{last:?} {} {}", told.len(), story(&out, &s, &told));
    });
    // It waits for a button by a name that is not there: the button is looked for all the same, and named.
    let (out, s, told) = run(State::default(), &Ask::new(false), "approve the PR that Ben sent", vec!["click 2\nopen \"https://github.com/acme/api/pull/3\"\nwait \"Review\"\n", "click \"Submit review\"\n", "click \"Approve\"\nclick 17\n", "done \"Approved it\"\n", "done \"Approved it\"\n"]);
    let s = s.borrow();
    assert!(s.approved == [3] && told.len() <= 5 && told[1].contains("That is done with #") && told[1].contains("\"Submit review\" here") && out.as_ref().is_ok_and(|o| o.ok), "{} {}", told.len(), story(&out, &s, &told));
}

#[test]
fn those_that_are_to_be_read_first_are_opened_where_that_is() {
    // Nobody is asked: the request says what is to be done with those that are fine.
    let gate = Ask::new(false);
    let replies = vec!["click 5\n", "click \"Files changed 12\"\n", "judge \"raises a limit\" yes\nclick \"Submit review\"\n", "click \"Approve\"\nclick 20\ngoto \"https://github.com/acme/web/pull/9\"\n", "done \"Approved #12\"\n", "done \"Approved #12\"\n", "done \"Approved #12\"\n", "done \"Approved #12\"\n", "done \"Approved #12\"\n", "done \"Approved #12\"\n"];
    let (out, s, told) = run(State { lines: true, ..Default::default() }, &gate, "check the PRs Ana sent and if they look fine approve them", replies);
    let s = s.borrow();
    let story = story(&out, &s, &told);
    // Each is open where its changes are, and nothing was pressed there. None of them stays unread.
    assert!(s.approved == [12] && gate.1.borrow().is_empty() && s.opened == [12, 9, 31, 14, 7] && s.log.last().is_some_and(|l| l == "7 Files changed 7") && told[4].contains("<button>Log in</button>"), "{story}");
}

#[test]
fn slips_at_the_start_change_nothing() {
    // It presses the time of the message first, or writes the same line many times.
    side_by_side(vec![vec!["click 3\n", "click 5\n"], vec!["click 5\nclick 5\nclick 5\nclick 5\n"], vec!["click 5\n", "click \"Conversation 2\"\n"]], |begin| {
        let mut replies = begin.clone();
        replies.extend(vec!["click \"Submit review\"\n", "click \"Approve\"\nclick 17\n", "done \"All five are approved\"\n", "done \"All five are approved\"\n"]);
        let (out, s, told) = run(State::default(), &Ask::new(false), REQUEST, replies);
        let s = s.borrow();
        assert!(s.approved == [12, 9, 31, 14, 7] && told.len() <= 6 && out.as_ref().is_ok_and(|o| o.ok), "{begin:?} {}", story(&out, &s, &told));
        // On the others only what was needed on the first is done.
        assert!(s.log.iter().filter(|l| l.starts_with("9 ")).count() == 4, "{begin:?} {:?}", s.log);
    });
}

/// Somebody who says something while it works.
struct Speaks(RefCell<Vec<String>>, std::cell::Cell<usize>, usize);
impl Gate for Speaks {
    fn check(&self) -> Result<()> { Ok(()) }
    fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    fn sleep(&self, _: std::time::Duration) -> Result<()> { self.1.set(self.1.get() + 1); Ok(()) }
    fn waiting(&self) -> bool { self.1.get() > self.2 && !self.0.borrow().is_empty() }
    fn added(&self) -> Vec<String> { if self.waiting() { std::mem::take(&mut *self.0.borrow_mut()) } else { vec![] } }
}
#[test]
fn new_words_end_what_goes_by_itself() {
    // They speak up while the second one is under way.
    let mut most = 0;
    for after in [40, 60, 80] {
        let gate = Speaks(RefCell::new(vec!["leave the others".into()]), Default::default(), after);
        let (_, s, told) = run(State::default(), &gate, REQUEST, vec!["click 5\n", "click \"Files changed 12\"\n", "click \"Submit review\"\n", "click \"Approve\"\nclick 17\n", "done \"Okay\"\n", "done \"Okay\"\n", "done \"Okay\"\n", "done \"Okay\"\n", "done \"Okay\"\n"]);
        assert!(s.borrow().approved.len() < 5 && told.iter().any(|t| t.contains("leave the others")), "{after} {:?}", s.borrow().approved);
        most = most.max(s.borrow().approved.len());
    }
    assert!(most < 5);
}

/// The same with a real model. PRS holds the requests, one a line, and behind "=>" those that it means
/// where that is not all five.
#[test]
#[ignore = "talks to a real model"]
fn pull_requests_by_a_model() {
    let Ok(all) = std::env::var("PRS") else { return };
    for line in all.lines().filter(|l| !l.trim().is_empty()) {
        // Behind a "!" the one that is no good.
        let (line, bad) = line.split_once('!').map_or((line, None), |(l, b)| (l.trim(), b.trim().parse().ok()));
        let (request, meant) = line.split_once("=>").map_or((line, vec![12, 9, 31, 14, 7]), |(r, m)| (r.trim(), m.split(',').filter_map(|n| n.trim().parse().ok()).collect()));
        // "Approve this PR": its page is in front.
        let at = request.contains("this PR").then_some(12);
        let (hub, gate) = (Hub(Rc::new(RefCell::new(State { at, bad, lines: true, ..Default::default() }))), Ask::new(true));
        let mut s = Session::new(Box::new(hub.clone()), false);
        s.user_request = request.into();
        let mut model = crate::providers::connect("openai", "", &super::practice::rules(), &Allow).unwrap();
        let begun = std::time::Instant::now();
        let out = crate::agent::run(&mut s, &gate, request, model.as_mut());
        let h = hub.0.borrow();
        println!("PRS {} {:.1} s | {request} | approved {:?} commented {:?} tabs {} | asked {:?} | {:?}", if { let mut done = h.approved.clone(); done.sort(); let mut meant = meant.clone(); meant.sort(); done == meant } && h.commented.is_empty() { "RIGHT" } else { "WRONG" }, begun.elapsed().as_secs_f64(), h.approved, h.commented, h.tabs, gate.1.borrow(), out.map(|o| o.message));
    }
}
