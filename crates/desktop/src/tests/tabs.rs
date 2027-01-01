//! A site is opened once.
use super::*;

/// A browser with one tab in view.
#[derive(Default)]
struct Browser {
    /// Which app is attached, and which is in front.
    at: String,
    address: String,
    typed: Option<String>,
    focused: bool,
    log: Vec<String>,
    /// Reads until a window shows, for a browser that starts slowly.
    starting: usize,
    /// The address bar adds something of its own.
    completes: bool,
    /// On another desktop, for this many more looks. Its page cannot be read meanwhile.
    away: std::cell::Cell<usize>,
    /// It shows its page from there all the same.
    shows: bool,
}
struct Desk(Rc<RefCell<Browser>>);
impl Desktop for Desk {
    fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
    fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        let mut b = self.0.borrow_mut();
        if app.is_some() && b.starting > 0 { b.starting -= 1; return Err("not open".into()); }
        if let Some(a) = app { b.at = a.into(); }
        Ok(())
    }
    fn app(&self) -> String { let b = self.0.borrow(); format!("{} — {}", b.at, b.address) }
    fn elsewhere(&self) -> bool {
        let b = self.0.borrow();
        let left = b.away.get();
        b.away.set(left.saturating_sub(1));
        b.at == "Firefox" && left > 0
    }
    fn open(&mut self, app: &str) -> Result<()> { let mut b = self.0.borrow_mut(); b.at = app.into(); b.away.set(0); b.log.push(format!("raise {app}")); Ok(()) }
    fn open_url(&mut self, url: &str, _: Option<&str>) -> Result<()> {
        let mut b = self.0.borrow_mut();
        b.log.push(format!("tab {url}"));
        b.address = url.trim_start_matches("https://").into();
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        let b = self.0.borrow();
        if b.at != "Firefox" { return Ok(vec![Node::new("t", "text", "Some editor", "")]); }
        let mut bar = Node::new("bar", "textfield", "Search with Google or enter address", b.typed.as_deref().unwrap_or(&b.address));
        (bar.toolbar, bar.edit, bar.focused) = (true, true, b.focused);
        if b.away.get() > 0 && !b.shows { return Ok(vec![bar]); }
        Ok(vec![bar, Node::new("p", "text", &format!("Page {}", b.address), "")])
    }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
        let mut b = self.0.borrow_mut();
        match op {
            Op::Focus => b.focused = true,
            Op::Fill(t) => { let more = if b.completes { "/more" } else { "" }; b.typed = Some(format!("{t}{more}")); }
            Op::Key(k) if k == "return" => if let Some(t) = b.typed.take() { b.address = t.trim_start_matches("https://").into(); let a = b.address.clone(); b.log.push(format!("same tab {a}")); },
            Op::Key(_) => { b.typed = None; b.focused = false; }
            _ => {}
        }
        Ok(())
    }
}
fn browser(at: &str, address: &str) -> (Session, Rc<RefCell<Browser>>) {
    let b = Rc::new(RefCell::new(Browser { at: at.into(), address: address.into(), ..Default::default() }));
    let mut s = Session::new(Box::new(Desk(b.clone())), false);
    s.user_request = "open chess.com and play".into();
    s.observe(None, &Allow).unwrap();
    (s, b)
}
fn goto(s: &mut Session, url: &str) -> Value { s.run(&Step::Goto { url: url.into(), app: None }, &Allow).unwrap() }

#[test]
fn a_site_that_is_already_there_is_not_opened_again() {
    let (mut s, b) = browser("Firefox", "www.chess.com/play/computer");
    let v = goto(&mut s, "chess.com");
    assert!(v["note"].as_str().unwrap().contains("Already on chess.com"), "{v}");
    assert!(b.borrow().log.is_empty(), "{:?}", b.borrow().log);
}

#[test]
fn a_site_behind_another_app_is_brought_forward() {
    let (mut s, b) = browser("Editor", "www.chess.com/");
    goto(&mut s, "chess.com");
    assert_eq!(b.borrow().log, ["raise Firefox"]);
}

#[test]
fn asking_twice_opens_one_tab_and_its_other_pages_stay_in_it() {
    let (mut s, b) = browser("Editor", "example.org");
    goto(&mut s, "chess.com");
    goto(&mut s, "https://www.chess.com");
    goto(&mut s, "https://www.chess.com/play/computer");
    assert_eq!(b.borrow().log, ["tab https://chess.com/", "same tab www.chess.com/play/computer"]);
}

#[test]
fn a_tab_the_person_had_open_is_never_led_away() {
    let (mut s, b) = browser("Firefox", "www.chess.com/analysis");
    goto(&mut s, "https://www.chess.com/play/computer");
    assert_eq!(b.borrow().log, ["tab https://www.chess.com/play/computer"]);
}

#[test]
fn an_address_the_bar_changed_is_not_followed() {
    let (mut s, b) = browser("Editor", "example.org");
    goto(&mut s, "chess.com");
    b.borrow_mut().completes = true;
    goto(&mut s, "https://chess.com/play");
    assert_eq!(b.borrow().log, ["tab https://chess.com/", "tab https://chess.com/play"]);
}

#[test]
fn a_browser_that_starts_slowly_gets_the_address_once() {
    let (mut s, b) = browser("Editor", "example.org");
    b.borrow_mut().starting = 30;
    goto(&mut s, "chess.com");
    assert_eq!(b.borrow().log, ["tab https://chess.com/"], "no window for 3 s is a slow start");
}

#[test]
fn a_browser_left_on_another_desktop_is_waited_for() {
    let (mut s, b) = browser("Firefox", "www.chess.com/");
    b.borrow().away.set(3);
    s.catch_up(false, &Allow).unwrap();
    assert!(s.rows().iter().any(|r| r.contains("Page www.chess.com")), "{:?}", s.rows());
    assert!(b.borrow().log.is_empty(), "nobody is pulled back to it: {:?}", b.borrow().log);
}

#[test]
fn a_browser_that_stays_on_another_desktop_ends_the_wait() {
    let (mut s, b) = browser("Firefox", "www.chess.com/");
    b.borrow().away.set(usize::MAX);
    s.away_for = Duration::from_millis(250);
    let e = s.observe(None, &Allow).unwrap_err();
    assert!(e.starts_with("Paused: Firefox"), "{e}");
}

#[test]
fn a_browser_opened_just_now_is_shown_and_not_waited_for_without_end() {
    let (mut s, b) = browser("Firefox", "www.chess.com/");
    // Opened by a step, and still out of sight: it is brought into view once.
    b.borrow().away.set(usize::MAX);
    s.opened_at = Some(Instant::now());
    let begun = Instant::now();
    s.catch_up(false, &Allow).unwrap();
    assert!(b.borrow().log == ["raise Firefox"] && begun.elapsed() < Duration::from_secs(5), "{:?}", b.borrow().log);
}

#[test]
fn something_new_from_the_person_ends_the_wait() {
    struct Said;
    impl Gate for Said {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
        fn waiting(&self) -> bool { true }
    }
    let (mut s, b) = browser("Firefox", "www.chess.com/");
    b.borrow().away.set(usize::MAX);
    let begun = Instant::now();
    s.observe(None, &Said).unwrap();
    assert!(begun.elapsed() < Duration::from_secs(1));
}

#[test]
fn starting_in_a_browser_on_another_desktop_shows_it() {
    let (mut s, b) = browser("Editor", "www.chess.com/");
    b.borrow().away.set(usize::MAX);
    s.observe(Some("Firefox"), &Allow).unwrap();
    assert_eq!(b.borrow().log, ["raise Firefox"]);
    // Once at work there, leaving is the person's choice.
    b.borrow().away.set(3);
    s.observe(Some("Firefox"), &Allow).unwrap();
    assert_eq!(b.borrow().log.len(), 1, "{:?}", b.borrow().log);
}

#[test]
fn a_page_that_can_be_read_from_another_desktop_is_worked_on() {
    let (mut s, b) = browser("Firefox", "www.chess.com/");
    b.borrow().away.set(usize::MAX);
    b.borrow_mut().shows = true;
    let begun = Instant::now();
    s.observe(None, &Allow).unwrap();
    assert!(s.rows().iter().any(|r| r.contains("Page www.chess.com")) && begun.elapsed() < Duration::from_millis(500));
}

/// A browser with several tabs: what each calls itself, its address, and what is written in its form.
#[derive(Default)]
struct Row { tabs: Vec<(String, String, String)>, front: usize, typed: Option<String>, log: Vec<String> }
struct Many(Rc<RefCell<Row>>);
/// "www.linkedin.com/in/x" calls itself "Page of linkedin | LinkedIn".
fn called(address: &str) -> String {
    let host = address.split('/').next().unwrap().trim_start_matches("www.");
    let name = host.split('.').next().unwrap();
    format!("Page {} | {name}", address.split_once('/').map_or("", |a| a.1))
}
impl Desktop for Many {
    fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
    fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { let r = self.0.borrow(); format!("Firefox — {}", r.tabs[r.front].0) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn open_url(&mut self, url: &str, _: Option<&str>) -> Result<()> {
        let (mut r, at) = (self.0.borrow_mut(), url.trim_start_matches("https://").trim_end_matches('/').to_string());
        r.log.push(format!("new {at}"));
        r.tabs.push((called(&at), at, String::new()));
        r.front = r.tabs.len() - 1;
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        let r = self.0.borrow();
        let mut bar = Node::new("bar", "textfield", "Search or enter address", r.typed.as_deref().unwrap_or(&r.tabs[r.front].1));
        (bar.toolbar, bar.edit, bar.focused) = (true, true, true);
        let mut out = vec![bar];
        for (i, t) in r.tabs.iter().enumerate() { let mut n = Node::new(format!("tab{i}"), "tab", &t.0, if i == r.front { "on" } else { "off" }); (n.toolbar, n.click) = (true, true); out.push(n); }
        let mut f = Node::new(format!("f{}", r.front), "textfield", "Full name", &r.tabs[r.front].2);
        f.edit = true;
        out.push(f);
        Ok(out)
    }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        let mut r = self.0.borrow_mut();
        match (i, op) {
            (Some(i), Op::Click) if i > 0 && i <= r.tabs.len() => { r.front = i - 1; let t = r.tabs[r.front].1.clone(); r.log.push(format!("tab {t}")); }
            (Some(0), Op::Fill(t)) => r.typed = Some(t.clone()),
            (_, Op::Key(k)) if k == "return" => if let Some(t) = r.typed.take() { let at = t.trim_start_matches("https://").trim_end_matches('/').to_string(); let f = r.front; r.tabs[f] = (called(&at), at.clone(), String::new()); r.log.push(format!("same {at}")); },
            _ => {}
        }
        Ok(())
    }
}
fn row(request: &str, tabs: &[&str]) -> (Session, Rc<RefCell<Row>>) {
    let r = Rc::new(RefCell::new(Row { tabs: tabs.iter().map(|a| (called(a), a.to_string(), String::new())).collect(), ..Default::default() }));
    let mut s = Session::new(Box::new(Many(r.clone())), false);
    s.user_request = request.into();
    s.observe(None, &Allow).unwrap();
    (s, r)
}

#[test]
fn a_site_in_another_tab_is_gone_back_to() {
    let (mut s, r) = row("fill the form from my linkedin", &["example.org/form", "www.linkedin.com/feed"]);
    goto(&mut s, "linkedin.com");
    assert_eq!(r.borrow().log, ["tab www.linkedin.com/feed"]);
    // Two of them: which one is meant is not guessed.
    let (mut s, r) = row("open linkedin", &["example.org", "www.linkedin.com/feed", "www.linkedin.com/jobs"]);
    goto(&mut s, "linkedin.com");
    assert_eq!(r.borrow().log, ["new linkedin.com"]);
}

#[test]
fn tabs_that_were_only_read_do_not_pile_up() {
    let (mut s, r) = row("find me a good job", &["example.org"]);
    for at in ["https://one.example/a", "https://two.example/b", "https://three.example/c"] { goto(&mut s, at); }
    assert_eq!(r.borrow().log, ["new one.example/a", "same two.example/b", "same three.example/c"]);
    assert_eq!(r.borrow().tabs[0].1, "example.org", "the person's own tab stays");
}

#[test]
fn what_is_to_be_compared_or_is_half_written_keeps_its_tab() {
    let (mut s, r) = row("compare these two jobs", &["example.org"]);
    for at in ["https://one.example/a", "https://two.example/b"] { goto(&mut s, at); }
    assert_eq!(r.borrow().log, ["new one.example/a", "new two.example/b"]);
    let (mut s, r) = row("fill the forms", &["example.org"]);
    goto(&mut s, "https://jobs.example/a");
    r.borrow_mut().tabs[1].2 = "Asha".into();
    goto(&mut s, "https://jobs.example/b");
    assert_eq!(r.borrow().log, ["new jobs.example/a", "new jobs.example/b"], "the form with something in it is not left");
    // More than one of its own: it is told which there are, and not what else the person has open.
    let rows = s.rows().join("\n");
    assert!(rows.contains("Page a | jobs") && rows.contains("Page b | jobs") && !rows.contains("| example"), "{rows}");
}
