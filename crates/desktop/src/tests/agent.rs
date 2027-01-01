use super::*;
use serde_json::json;

#[test]
fn agent_streams_batches_and_reports_evidence() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script {
        replies: vec![
            "say \"Writing the note\"\nfill 1 \"Buy milk\"\nclick 2 expect \"Saved\"\n",
            "done \"Saved the note\"",
        ],
        prompts: prompts.clone(),
    };
    let mut s = Session::new(Box::<Notes>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "write buy milk and save", &mut model).unwrap();
    assert!(out.ok);
    assert!(out.message.starts_with("Saved the note · 2 steps verified"), "{}", out.message);
    let p = prompts.borrow();
    assert!(p[0].contains("#1 textfield \"Note\""));
    assert!(p[1].contains("✓ Fill “Note” with \"Buy milk\" — verified"));
    assert!(p[1].contains("✓ Click “Save” — verified"));
    assert!(p[1].contains("Changed: #4 text \"Saved\""));
}

#[test]
fn agent_does_not_accept_done_after_a_failure() {
    let mut model = Script {
        replies: vec!["click 2 expect \"Published\"\ndone \"Published\"", "ask \"It did not publish. What next?\""],
        prompts: Rc::new(RefCell::new(vec![])),
    };
    let mut s = Session::new(Box::<Notes>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "publish", &mut model).unwrap();
    assert_eq!(out.message, "It did not publish. What next?");
}

#[test]
fn local_commands_run_without_a_model() {
    let mut s = Session::new(Box::<Notes>::default(), true);
    let lines = crate::agent::local("Fill Note with Friday").unwrap();
    let out = crate::agent::run_local(&mut s, &Allow, &lines).unwrap();
    assert!(out.ok, "{}", out.message);
    assert!(s.rows()[0].contains("Friday"));
}

#[test]
fn follow_up_is_bounded_and_omits_typed_text() {
    let mut history = crate::agent::Conversation::default();
    let mut s = notes();
    for request in ["oldest","a","b","draft a note"] {
        history.remember(&s,request,&Ok(crate::agent::Outcome { message:"ready".into(), ok:true }));
    }
    let result = crate::agent::run_local(&mut s,&Allow,&["fill #1 \"private phrase\"".into()]);
    history.remember(&s,"type private phrase",&result);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies:vec!["done \"ok\"", "done \"ok\""], prompts:prompts.clone() };
    let mut next = notes();
    next.history = history;
    crate::agent::run(&mut next,&Allow,"now send it",&mut model).unwrap();
    let p = &prompts.borrow()[0];
    assert!(p.contains("draft a note") && p.contains("ready") && p.contains("now send it"));
    assert!(!p.contains("oldest") && !p.contains("private phrase"));
}

// ---- loop guards

/// A model whose replies can be marked as cut off, or fail once.
struct Flaky {
    replies: Vec<&'static str>,
    cut: bool,
    fail_first: bool,
    prompts: Rc<RefCell<Vec<String>>>,
}
impl crate::providers::Model for Flaky {
    fn label(&self) -> String {
        "flaky".into()
    }
    fn truncated(&self) -> bool {
        self.cut && self.replies.len() == 1
    }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        if std::mem::take(&mut self.fail_first) {
            crate::providers::failure::record(Some(crate::providers::failure::Failure { status: Some(503), retry_after: Some(0), ..Default::default() }));
            return Err("Provider error 503: busy".into());
        }
        self.prompts.borrow_mut().push(user.to_owned());
        let reply = self.replies.remove(0);
        on_text(reply);
        Ok(reply.into())
    }
}

fn run_flaky(replies: Vec<&'static str>, cut: bool, fail_first: bool) -> (Session, Result<crate::agent::Outcome>, Vec<String>) {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Flaky { replies, cut, fail_first, prompts: prompts.clone() };
    let mut s = Session::new(Box::<Notes>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "save", &mut model);
    let p = prompts.borrow().clone();
    (s, out, p)
}

#[test]
fn repeating_a_step_that_did_nothing_is_nudged_then_refused_not_fatal() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script {
        replies: vec!["click 2", "click 2", "click 2", "click 2", "ask \"stuck\""],
        prompts: prompts.clone(),
    };
    let mut s = Session::new(Box::<Notes>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "save", &mut model).unwrap();
    assert_eq!(out.message, "stuck");
    let p = prompts.borrow();
    assert!(!p[2].contains("did nothing last time"), "{}", p[2]);
    assert!(p[3].contains("did nothing last time"), "{}", p[3]);
    assert!(p[4].contains("refused"), "{}", p[4]);
}

#[test]
fn a_legit_repeat_with_changing_screen_is_not_blocked() {
    let mut model = Script {
        replies: vec!["scroll down", "scroll down", "scroll down", "scroll down", "done \"ok\"", "done \"ok\""],
        prompts: Rc::new(RefCell::new(vec![])),
    };
    let mut s = Session::new(Box::<Notes>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "scroll", &mut model).unwrap();
    assert!(!out.message.contains("Stopped"), "{}", out.message);
}

/// A page whose Next button swaps in a completely different screen.
#[derive(Default)]
struct Pages(bool);
impl Desktop for Pages {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Shop".into() }
    fn read(&mut self) -> Result<Vec<Node>> {
        if !self.0 {
            let mut next = Node::new("next", "button", "Next", "");
            next.click = true;
            return Ok(vec![next, Node::new("t", "text", "Welcome", "")]);
        }
        Ok((0..90).map(|i| Node::new(format!("i{i}"), "text", &format!("item {i}"), "")).collect())
    }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
        if matches!(op, Op::Click) { self.0 = true; }
        Ok(())
    }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
}

#[test]
fn a_big_screen_change_stops_the_rest_of_the_batch() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click 1\nclick 2\ndone \"early\"", "done \"ok\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Pages>::default(), true);
    s.observe(None, &Allow).unwrap();
    let out = crate::agent::run(&mut s, &Allow, "next", &mut model).unwrap();
    assert!(out.message.starts_with("ok"), "{}", out.message);
    let p = prompts.borrow();
    assert!(p[1].contains("screen changed a lot"), "{}", p[1]);
    assert!(p[1].contains("not run, the screen changed first"), "{}", p[1]);
    assert_eq!(p[1].matches("Click “Next”").count(), 1, "{}", p[1]);
    assert!(p[1].contains("done ignored"), "{}", p[1]);
}

/// A page whose link takes the focus at once and opens its page a little later.
#[derive(Default)]
struct SlowLink(Option<Instant>);
impl Desktop for SlowLink {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Shop".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut link = Node::new("l", "link", "Food", "");
        link.click = true;
        link.focused = self.0.is_some();
        if self.0.is_some_and(|t| t.elapsed() > Duration::from_millis(400)) {
            return Ok((0..6).map(|i| Node::new(format!("d{i}"), "text", &format!("Dish {i}"), "")).collect());
        }
        Ok(vec![link])
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { self.0 = Some(Instant::now()); Ok(()) }
}

#[test]
fn a_link_is_followed_to_its_page_before_done_counts() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click 1\ndone \"opened a page\"", "done \"ok\"", "done \"ok\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<SlowLink>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "add a dish to the cart", &mut model).unwrap();
    assert!(out.message.starts_with("ok"), "{}", out.message);
    let p = prompts.borrow();
    assert!(p[1].contains("Dish 3"), "the page, not just the focus: {}", p[1]);
    assert!(p[1].contains("done ignored") && p[1].contains("add a dish to the cart"), "{}", p[1]);
}

#[test]
fn label_steps_continue_after_a_big_change() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click 1\nwait \"item 5\"\nclick 1", "done \"ok\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Pages>::default(), true);
    s.observe(None, &Allow).unwrap();
    crate::agent::run(&mut s, &Allow, "next", &mut model).unwrap();
    let p = prompts.borrow();
    // The guessed wait ran on the new screen; the stale id after it did not.
    assert!(p[1].contains("✓ Wait"), "{}", p[1]);
    assert!(p[1].contains("not run, the screen changed first: \"click 1\""), "{}", p[1]);
}

#[test]
fn guard_big_change_rules() {
    use crate::engine::session::Step;
    let click = Step::Click { id: 1, expect: None };
    let scroll = Step::Scroll { id: None, down: true, pages: 1 };
    let replaced = json!({"verified": true, "changes": {"replaced": true}});
    assert!(crate::agent::guard::big_change(&click, &replaced));
    assert!(!crate::agent::guard::big_change(&scroll, &replaced));
    assert!(crate::agent::guard::big_change(&click, &json!({"changes": {"added": ["#3 button \"OK\" (in open dialog)"]}})));
    assert!(crate::agent::guard::big_change(&click, &json!({"app": "Other", "switched": true, "changes": {}})));
    // A new window title in the same app (Notes – 1 note) is not a switch.
    assert!(!crate::agent::guard::big_change(&click, &json!({"app": "Notes — 1 note", "changes": {}})));
    assert!(!crate::agent::guard::big_change(&click, &json!({"changes": {"added": ["#3 text \"x\""]}})));
}

#[test]
fn prose_lines_are_skipped_but_bad_commands_still_fail() {
    let (_, out, p) = run_flaky(vec!["Let me save that now.\nclick 2 expect \"Saved\"\nSure, done.\ndone \"ok\""], false, false);
    assert!(out.unwrap().message.starts_with("ok · 1 step verified"));
    assert_eq!(p.len(), 1);
    use crate::agent::guard::is_prose;
    assert!(is_prose("Let me look", "Unknown command \"let\". Use click"));
    assert!(!is_prose("goto", "Unknown command \"goto\""));
    assert!(!is_prose("Let me", "Use: fill <id>"));
    // A sentence that starts like a command, and commands that only went wrong.
    assert!(is_prose("Click the cheapest item and look at its page.", "click needs a target"));
    for wrong in ["click Save", "fill the name field with \"Bob\" now", "click on number 12 of the list"] { assert!(!is_prose(wrong, "needs a target"), "{wrong}"); }
}

#[test]
fn chatter_three_times_names_the_model() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["I think so.", "Maybe later.", "Not sure."], prompts };
    let mut s = Session::new(Box::<Notes>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "save", &mut model).unwrap();
    assert!(!out.ok);
    assert!(out.message.contains("script") && out.message.contains("another"), "{}", out.message);
}

#[test]
fn a_cut_off_reply_does_not_run_its_unfinished_line() {
    let (s, out, p) = run_flaky(vec!["click 2 expect \"Saved\"\nfill 1 \"half writ", "done \"ok\""], true, false);
    assert!(out.unwrap().ok);
    assert!(p[1].contains("cut off"), "{}", p[1]);
    assert!(!s.rows()[0].contains("half"), "{:?}", s.rows());
}

#[test]
fn a_transient_error_before_anything_ran_is_retried_once() {
    let (_, out, p) = run_flaky(vec!["click 2 expect \"Saved\"\ndone \"ok\""], false, true);
    assert!(out.unwrap().ok);
    assert_eq!(p.len(), 1);
}

#[test]
fn every_documented_verb_is_in_the_prompt_and_parses() {
    for verb in crate::agent::guard::VERBS {
        if *verb != "mode" {
            let unknown = |l: String| matches!(crate::engine::lines::parse(&l), Some(Err(e)) if e.starts_with("Unknown command"));
            assert!(!(unknown(format!("{verb} x")) && unknown(verb.to_string())), "parser rejects {verb}");
        }
    }
    for verb in ["click", "double_click", "right_click", "hover", "drag", "fill", "type", "key", "scroll", "focus", "open", "wait", "look",
        "click_at", "say", "done", "ask", "goto", "open_url", "find", "zoom", "point", "hold", "release"] {
        assert!(crate::agent::SYSTEM.contains(verb), "prompt lacks {verb}");
    }
    // Both work on every computer; on a phone neither does.
    for verb in ["menu \"", "\nrun \""] {
        assert!(crate::agent::SYSTEM.contains(verb), "prompt lacks {verb}");
        assert!(!crate::agent::PHONE.contains(verb), "{verb}");
    }
}

/// A results page: Enter shows a spinner at once and the results a second later. A right-click
/// opens a menu that swallows scrolling. One row is below the fold until it is revealed.
#[derive(Default)]
struct Results { app: &'static str, entered: Option<Instant>, clicks: usize, menu: bool, down: f64, log: Rc<RefCell<Vec<String>>> }
impl Desktop for Results {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { format!("{} — Shop", self.app) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn bounds(&mut self) -> Option<[f64; 4]> { Some([0., 0., 800., 600.]) }
    fn reveal(&mut self, _: usize) -> Result<bool> { self.down = 500.; Ok(true) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut field = Node::new("q", "textfield", "Search", "rice");
        field.edit = true;
        field.focused = true;
        let mut low = Node::new("low", "text", "Low card", "");
        low.rect = Some([20., 590. - self.down, 300., 80.]);
        let mut all = vec![field, low, Node::new("n", "text", &format!("{} chosen", self.clicks), "")];
        if self.menu {
            let mut m = Node::new("m", "menuitem", "Reload", "");
            (m.click, m.layer) = (true, Some("menu"));
            all.push(m);
        }
        if let Some(t) = self.entered {
            all.push(Node::new("spin", "text", "Loading", ""));
            if t.elapsed() > Duration::from_millis(1000) { all.extend((0..6).map(|i| Node::new(format!("r{i}"), "text", &format!("Result {i}"), ""))); }
        }
        Ok(all)
    }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
        self.log.borrow_mut().push(format!("{op:?}"));
        match op {
            Op::Key(k) if k == "escape" => self.menu = false,
            Op::Key(_) => self.entered = Some(Instant::now()),
            _ => {}
        }
        Ok(())
    }
    fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> {
        self.clicks += 1;
        self.log.borrow_mut().push(format!("click {x} {y}"));
        Ok(())
    }
    fn gesture(&mut self, _: Gesture, _: Point, _: Option<Point>, _: &dyn Gate) -> Result<()> { self.menu = true; Ok(()) }
}

#[test]
fn results_are_waited_for_instead_of_searching_again() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["key enter", "done \"ok\"", "done \"ok\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Results>::default(), true);
    crate::agent::run(&mut s, &Allow, "find rice", &mut model).unwrap();
    assert!(prompts.borrow()[1].contains("Result 5"), "{}", prompts.borrow()[1]);
}

#[test]
fn a_target_below_the_fold_is_scrolled_into_view_and_a_stray_menu_is_closed_first() {
    let desk = Results::default();
    let log = desk.log.clone();
    let mut s = Session::new(Box::new(desk), true);
    s.observe(None, &Allow).unwrap();
    let low = s.node_ids[s.nodes.iter().position(|n| n.name == "Low card").unwrap()];
    s.run(&Step::Click { id: low, expect: None }, &Allow).unwrap();
    // 590 is only just inside; after scrolling its middle is at 90 + 40.
    assert_eq!(*log.borrow(), ["click 170 130"]);
    s.run(&Step::Gesture { kind: Gesture::RightClick, id: low, to: None }, &Allow).unwrap();
    s.run(&Step::Click { id: low, expect: None }, &Allow).unwrap();
    assert_eq!(log.borrow()[1..], ["Key(\"escape\")", "click 170 130"]);
}

#[test]
fn a_right_click_on_a_page_needs_a_reason() {
    let go = |app: &'static str, request: &str| {
        let prompts = Rc::new(RefCell::new(vec![]));
        let mut model = Script { replies: vec!["right_click 2", "done \"ok\"", "done \"ok\"", "done \"ok\""], prompts: prompts.clone() };
        let mut s = Session::new(Box::new(Results { app, ..Default::default() }), true);
        crate::agent::run(&mut s, &Allow, request, &mut model).unwrap();
        let p = prompts.borrow()[1].clone();
        p
    };
    assert!(go("Firefox", "add rice to the cart").contains("write menu <id>"));
    assert!(!go("Firefox", "right-click the card").contains("write menu <id>"));
    assert!(!go("Finder", "compress the card").contains("write menu <id>"));
}

#[test]
fn a_guessed_wait_after_enter_costs_nothing_and_does_not_finish_the_task() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["key enter\nwait \"Showing items\"\ndone \"searched\"", "done \"ok\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Results>::default(), true);
    crate::agent::run(&mut s, &Allow, "get rice", &mut model).unwrap();
    let p = prompts.borrow();
    assert!(!p[1].contains("Showing items") && !p[1].contains("✗"), "{}", p[1]);
    assert!(p[1].contains("Result 5") && p[1].contains("done ignored"), "{}", p[1]);
}

#[test]
fn a_game_that_cannot_be_seen_ends_with_what_is_missing() {
    let go = |request: &str| {
        let mut model = Script { replies: vec!["look", "done \"ok\"", "done \"ok\"", "done \"ok\""], prompts: Default::default() };
        let mut s = Session::new(Box::new(Results { app: "Firefox", ..Default::default() }), true);
        crate::agent::run(&mut s, &Allow, request, &mut model).unwrap()
    };
    let out = go("play a game of chess with a bot");
    assert!(!out.ok && out.message.contains("can't see the game"), "{}", out.message);
    assert!(go("what does this page show").ok, "anything else may do without");
}

/// No window at all, as right after the start: there is nothing to play there.
struct Nothing(&'static str);
impl Desktop for Nothing {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Err("No app window is open".into()) }
    fn app(&self) -> String { self.0.into() }
    fn read(&mut self) -> Result<Vec<Node>> { Err("No app window is open".into()) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
}
struct Eyes(Script);
impl crate::providers::Model for Eyes {
    fn label(&self) -> String { "eyes".into() }
    fn sees(&self) -> bool { true }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> { self.0.turn(user, gate, on_text) }
}
#[test]
fn a_misheard_game_does_not_keep_the_model_out() {
    for (request, app) in [("Download OBS and set up a virtual game.", ""), ("play a game of snake", ""), ("play a game of snake", "Finder")] {
        let prompts = Rc::new(RefCell::new(vec![]));
        let mut model = Eyes(Script { replies: vec!["ask \"Please sign in to your account first.\"", "ask \"Please sign in to your account first.\""], prompts: prompts.clone() });
        let mut s = Session::new(Box::new(Nothing(app)), false);
        let out = crate::agent::run(&mut s, &Allow, request, &mut model).unwrap();
        assert!(!prompts.borrow().is_empty() && out.message == "Please sign in to your account first.", "{request} in {app:?}: {}", out.message);
    }
}

/// A computer that wants a press of the person: it comes after some looks, or never.
struct Presses { looks: usize, after: usize }
impl Desktop for Presses {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "System Settings — Extensions".into() }
    fn read(&mut self) -> Result<Vec<Node>> { self.looks += 1; Ok(vec![Node::new("a", "text", if self.looks > self.after { "Camera extension is on" } else { "Camera extension is off" }, "")]) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
}
#[test]
fn it_goes_on_by_itself_after_a_press_that_only_they_can_give() {
    const ASKS: &str = "ask \"Please press Allow in System Settings and enter your Mac password.\"";
    let go = |after, auto: bool| {
        let prompts = Rc::new(RefCell::new(vec![]));
        let mut model = Script { replies: vec![ASKS, "ask \"Please sign in to your account first.\"", "ask \"Please sign in to your account first.\"", "ask \"Please sign in to your account first.\""], prompts: prompts.clone() };
        let mut s = Session::new(Box::new(Presses { looks: 0, after }), false);
        s.auto.store(auto, std::sync::atomic::Ordering::SeqCst);
        let out = crate::agent::run(&mut s, &Allow, "set up the virtual camera", &mut model).unwrap();
        let told = prompts.borrow().iter().any(|p| p.contains("they may have done it") && p.contains("extension is on"));
        (out.message, told)
    };
    for auto in [true, false] {
        let (said, told) = go(6, auto);
        assert!(told && said == "Please sign in to your account first.", "{auto}: {said}");
    }
    // Nobody is there: then it stays a question.
    let (said, told) = go(100_000, false);
    assert!(!told && said.starts_with("Please press Allow"), "{said}");
    // A restart closes all they have open: they hear of it at once, and nothing more is tried.
    let mut model = Script { replies: vec!["ask \"Please restart your Mac: OBS needs that for its camera.\""], prompts: Default::default() };
    let mut s = Session::new(Box::new(Presses { looks: 0, after: 6 }), false);
    s.auto.store(true, std::sync::atomic::Ordering::SeqCst);
    let begun = Instant::now();
    let out = crate::agent::run(&mut s, &Allow, "set up the virtual camera", &mut model).unwrap();
    assert!(out.message.starts_with("Please restart your Mac") && begun.elapsed() < Duration::from_secs(3), "{}", out.message);
    assert!(!crate::agent::guard::starts_anew("Should I restart the app?"));
    use crate::agent::guard::for_the_computer as computer;
    for yes in ["Press Allow for the OBS camera extension in System Settings.", "macOS wants your password: enter it, please.", "Confirm it with Touch ID."] { assert!(computer(yes), "{yes}"); }
    for no in ["Sign in to GitHub first.", "Should I open System Settings?", "Which app do you mean?", "Enter the code from the text message."] { assert!(!computer(no), "{no}"); }
}

/// A shop's front page with a search box that is only drawn; clicking it opens the real one.
#[derive(Default)]
struct Front { open: bool, boxes: usize }
impl Desktop for Front {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Shop".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut real = Node::new("real", "textfield", "Search dishes", "");
        real.edit = true;
        real.rect = Some([10., 10., 200., 30.]);
        if self.open { return Ok(vec![real]); }
        Ok((0..self.boxes).map(|i| {
            let mut b = Node::new(format!("b{i}"), "text", "Search for food", "");
            b.rect = Some([10., 40. * i as f64, 200., 30.]);
            b
        }).chain([Node::new("t", "text", "Welcome", "")]).collect())
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn click_at(&mut self, _: f64, _: f64, _: bool) -> Result<()> { self.open = true; Ok(()) }
}

#[test]
fn a_shop_starts_at_its_search_box_without_asking_the_model() {
    let first = |boxes, request: &str| {
        let prompts = Rc::new(RefCell::new(vec![]));
        let mut model = Script { replies: vec!["done \"ok\"", "done \"ok\""], prompts: prompts.clone() };
        let mut s = Session::new(Box::new(Front { open: false, boxes }), true);
        crate::agent::run(&mut s, &Allow, request, &mut model).unwrap();
        let p = prompts.borrow()[0].clone();
        p
    };
    assert!(first(1, "add rice to my cart").contains("Search dishes"));
    assert!(first(1, "what does this page say").contains("Welcome"), "only when it is about finding something");
    assert!(first(2, "add rice to my cart").contains("Welcome"), "two boxes: the model decides");
}

#[test]
fn a_progress_phrase_does_not_end_a_task() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["fill 1 \"milk\"\ndone \"Writing the note\"", "done \"Note written\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Notes>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "put milk in the note", &mut model).unwrap();
    assert!(out.message.starts_with("Note written"), "{}", out.message);
    assert!(prompts.borrow()[1].contains("done ignored"));
}

#[test]
fn a_find_tells_the_model_what_it_found() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["find \"Save\"", "done \"ok\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Notes>::default(), true);
    crate::agent::run(&mut s, &Allow, "find Save and tell me whether it is enabled", &mut model).unwrap();
    assert!(prompts.borrow()[1].contains("Found: #2 button \"Save\""), "{}", prompts.borrow()[1]);
}

#[test]
fn what_was_to_be_found_out_is_read_first() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click \"Save\"\ndone \"Pressed save to see what happens\"", "done \"It says that it is saved\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Notes>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "press save and tell me what it says", &mut model).unwrap();
    assert!(out.message.starts_with("It says") && prompts.borrow()[1].contains("you have not seen what the last step showed"), "{} {:?}", out.message, prompts.borrow());
}

/// Says something once the first step of a task has run.
struct Talks(RefCell<Vec<String>>, std::cell::Cell<bool>);
impl Gate for Talks {
    fn check(&self) -> Result<()> { Ok(()) }
    fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    fn waiting(&self) -> bool { self.1.get() && !self.0.borrow().is_empty() }
    fn added(&self) -> Vec<String> {
        if !self.1.replace(true) { return vec![]; }
        self.0.take()
    }
}

#[test]
fn words_added_during_a_task_change_it_before_it_ends() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click 1\ndone \"first\"", "done \"second\"", "done \"second\""], prompts: prompts.clone() };
    let gate = Talks(RefCell::new(vec!["no, the other one".into()]), Default::default());
    let mut s = Session::new(Box::<Notes>::default(), true);
    s.recent_apps = "Mail > Notes".into();
    s.observe(None, &gate).unwrap();
    let out = crate::agent::run(&mut s, &gate, "press it", &mut model).unwrap();
    assert!(out.message.starts_with("second"), "{}", out.message);
    let p = prompts.borrow();
    assert!(p[0].contains("Apps used just before, oldest first (context only): Mail > Notes"), "{}", p[0]);
    assert!(p[1].starts_with("The person now says: no, the other one"), "{}", p[1]);
    assert!(p[1].contains("stopped here"), "{}", p[1]);
}

/// What may have been said to someone else stops nothing and is no part of the request.
#[test]
fn talk_in_the_room_changes_nothing_in_a_task() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click 1\nlook", "done \"first\"", "done \"first\""], prompts: prompts.clone() };
    let gate = Talks(RefCell::new(vec!["\u{2}no, the other one\u{1f}no the other wun".into()]), Default::default());
    let mut s = Session::new(Box::<Notes>::default(), true);
    s.user_request = "press it".into();
    s.observe(None, &gate).unwrap();
    let out = crate::agent::run(&mut s, &gate, "press it", &mut model).unwrap();
    assert!(out.message.starts_with("first"), "{}", out.message);
    let p = prompts.borrow();
    assert!(p[1].starts_with("(The open microphone also heard: \"no, the other one\" or \"no the other wun\"") && !p[1].contains("The person now says"), "{}", p[1]);
    assert_eq!(s.user_request, "press it");
}

/// Two browsers; the person's own is Firefox. A human check is on the page until `left` reads pass.
struct Checked { opened: Rc<RefCell<Vec<String>>>, left: usize, clicks: Rc<std::cell::Cell<usize>> }
impl Desktop for Checked {
    fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { self.opened.borrow().last().cloned().unwrap_or("Finder".into()) }
    fn open(&mut self, app: &str) -> Result<()> { self.opened.borrow_mut().push(app.into()); Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        if self.opened.borrow().is_empty() { return Ok(vec![Node::new("d", "text", "Desktop", "")]); }
        self.left = self.left.saturating_sub(1);
        let mut n = if self.left > 0 { Node::new("h", "checkbox", "I am human", "") } else { Node::new("r", "button", "Results", "") };
        n.click = true;
        Ok(vec![n])
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { self.clicks.set(self.clicks.get() + 1); Ok(()) }
}

#[test]
fn uses_the_default_browser_and_leaves_the_human_check_to_the_person() {
    let (opened, clicks) = (Rc::new(RefCell::new(vec![])), Rc::new(std::cell::Cell::new(0)));
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["open \"Google Chrome\"\nclick \"I am human\"", "done \"ok\"", "done \"ok\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::new(Checked { opened: opened.clone(), left: 14, clicks: clicks.clone() }), false);
    s.user_request = "order a cable".into();
    let out = crate::agent::run(&mut s, &Allow, "order a cable", &mut model).unwrap();
    assert!(out.ok, "{}", out.message);
    assert_eq!(*opened.borrow(), ["Firefox"]);
    assert_eq!(clicks.get(), 0, "the check was clicked");
    let p = prompts.borrow();
    assert!(p[1].contains("human check") && p[1].contains("Results"), "{}", p[1]);
    drop(p);
    // Nor does an agent that drives from outside answer it.
    let mut other = Session::new(Box::new(Checked { opened: Rc::new(RefCell::new(vec!["Firefox".into()])), left: 90, clicks: clicks.clone() }), false);
    other.observe(None, &Allow).unwrap();
    let args = json!({"steps":[{"op":"click","id":1}]});
    let v = crate::mcp::call(&mut other, "act", &args, &Allow).unwrap();
    assert!(v["results"][0]["error"].as_str().is_some_and(|e| e.contains("human check")) && clicks.get() == 0, "{v}");
    s.user_request = "open chrome and order a cable".into();
    assert_eq!(s.default_instead_of("Google Chrome"), None);
}

/// Every click adds something new, so the task always moves forward.
struct Endless { n: usize, works: bool }
impl Desktop for Endless {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Board".into() }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut n = Node::new("b", "button", &format!("Move {}", self.n), "");
        n.click = true;
        Ok(vec![n])
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { if self.works { self.n += 1; } Ok(()) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
}

struct Again { left: usize, turn: usize }
impl crate::providers::Model for Again {
    fn label(&self) -> String { "again".into() }
    fn turn(&mut self, _: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.turn += 1;
        let reply = if self.turn > self.left { "done \"Won\"".to_string() } else { format!("click \"Move {}\"", self.turn - 1) };
        on_text(&reply);
        Ok(reply)
    }
}

#[test]
fn a_big_task_runs_on_while_its_steps_work() {
    let mut s = Session::new(Box::new(Endless { n: 0, works: true }), true);
    let out = crate::agent::run(&mut s, &Allow, "sort all of these", &mut Again { left: 45, turn: 0 }).unwrap();
    assert!(out.ok && out.message.starts_with("Won"), "{}", out.message);
    let mut model = Again { left: 500, turn: 0 };
    let mut s = Session::new(Box::new(Endless { n: 0, works: false }), true);
    let out = crate::agent::run(&mut s, &Allow, "sort all of these", &mut model).unwrap();
    assert!(!out.ok && model.turn < 15, "{} {}", out.message, model.turn);
}

#[test]
fn a_site_opens_in_the_default_browser_unless_it_is_open_already() {
    struct Two(Rc<RefCell<Vec<Option<String>>>>);
    impl Desktop for Two {
        fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Google Chrome — Chess".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn open_url(&mut self, _: &str, app: Option<&str>) -> Result<()> { self.0.borrow_mut().push(app.map(str::to_string)); Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> {
            let mut bar = Node::new("u", "textfield", "Address", "chess.com/play");
            (bar.edit, bar.toolbar) = (true, true);
            Ok(vec![bar, Node::new("t", "text", "Board", "")])
        }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    }
    super::shortcuts::at_once(&[("play a game", "lichess.org", "Firefox"), ("play a game", "chess.com/puzzles", "Google Chrome"), ("open chrome and play", "lichess.org", "Google Chrome")], |(request, site, browser)| {
        let opened = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(Two(opened.clone())), false);
        s.attach(None, &Allow).unwrap();
        s.observe(None, &Allow).unwrap();
        s.user_request = request.to_string();
        s.run(&Step::Goto { url: site.to_string(), app: None }, &Allow).unwrap();
        assert_eq!(*opened.borrow(), [Some(browser.to_string())], "{request}, {site}");
    });
}

/// Counts how often it was told to forget, and fails once because of a limit per minute.
struct Forgets { turn: usize, fresh: Rc<std::cell::Cell<usize>>, prompts: Rc<RefCell<Vec<String>>> }
impl crate::providers::Model for Forgets {
    fn label(&self) -> String { "forgets".into() }
    fn fresh(&mut self) -> Result<bool> { self.fresh.set(self.fresh.get() + 1); Ok(true) }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.prompts.borrow_mut().push(user.into());
        self.turn += 1;
        if self.turn == 2 {
            crate::providers::failure::record(crate::providers::failure::limited("Rate limit reached. Please try again in 100ms."));
            return Err("Rate limit reached".into());
        }
        let reply = match self.turn { 1 => "click \"Move 0\"", 3 => "click \"Move 1\"", _ => "done \"Won\"" };
        on_text(reply);
        Ok(reply.into())
    }
}

#[test]
fn a_limit_per_minute_does_not_end_a_task() {
    let (fresh, prompts) = (Rc::new(std::cell::Cell::new(0)), Rc::new(RefCell::new(vec![])));
    let mut s = Session::new(Box::new(Endless { n: 0, works: true }), true);
    let out = crate::agent::run(&mut s, &Allow, "sort all of these", &mut Forgets { turn: 0, fresh: fresh.clone(), prompts: prompts.clone() }).unwrap();
    assert!(out.ok && out.message.starts_with("Won"), "{}", out.message);
    assert_eq!(fresh.get(), 1);
    let p = prompts.borrow();
    assert!(p[2].contains("in the middle of it"));
    assert!(p[2].starts_with("Request: sort all of these") && p[2].contains("✓ Click “Move 0”") && p[2].contains("button \"Move 1\""), "{}", p[2]);
}

/// Three pens in a list; "Add to cart" of the second shows that it was added.
#[derive(Default)]
struct Pens(Rc<RefCell<Vec<usize>>>);
impl Desktop for Pens {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Shop".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut v = vec![];
        for (i, (name, price)) in [("Fountain Pen", "$9"), ("Ball Pen", "$2"), ("Gel Pen", "$4")].iter().enumerate() {
            let y = 100. + 200. * i as f64;
            for (role, name, at) in [("link", *name, 0.), ("text", *price, 30.), ("button", "Add to cart", 60.)] {
                let mut n = Node::new(format!("{role}{i}"), role, name, "");
                n.click = role != "text";
                n.rect = Some([100., y + at, 120., 20.]);
                v.push(n);
            }
        }
        v.push(Node { rect: Some([600., 20., 100., 20.]), ..Node::new("c", "text", if self.0.borrow().is_empty() { "Your cart is empty" } else { "1 item in cart" }, "") });
        Ok(v)
    }
    fn perform(&mut self, i: Option<usize>, _: &Op) -> Result<()> { self.0.borrow_mut().push(i.unwrap_or(99)); Ok(()) }
}

#[test]
fn the_cheapest_is_worked_out_before_the_model_is_asked() {
    // Only the wish itself is done without a model. More to do, or a name to be found, is for that.
    for (request, asked, told) in [("add the cheapest pen to my cart", false, true), ("add the cheapest pen to my cart and tell me the total", true, true), ("add the ball pen to my cart", true, false)] {
        let (prompts, pressed) = (Rc::new(RefCell::new(vec![])), Rc::new(RefCell::new(vec![])));
        let mut model = Script { replies: vec!["click 6", "done \"added\"", "done \"added\""], prompts: prompts.clone() };
        let mut s = Session::new(Box::new(Pens(pressed.clone())), true);
        let out = crate::agent::run(&mut s, &Allow, request, &mut model).unwrap();
        let p = prompts.borrow();
        assert_eq!((p.is_empty(), pressed.borrow().as_slice()), (!asked, &[5][..]), "{request}: {}", out.message);
        if !asked { assert!(out.message.starts_with("Added the cheapest pen to your cart: “Ball Pen”, $2 (3 compared) 🛒 · 1 step verified"), "{}", out.message); continue; }
        assert_eq!(p[0].contains("lowest price is #4 \"Ball Pen\" at $2, its own Add button is #6."), told, "{}", p[0]);
        assert!(p[1..].iter().all(|p| !p.contains("lowest price")), "said once: {p:?}");
    }
}

/// What was heard in two ways is for the model to settle, also where one of them is plain.
#[test]
fn what_was_heard_in_two_ways_is_not_taken_at_once() {
    for (also, asked) in [("add the cheapest pan to my cart", true), ("add the cheapest pen to my card", false)] {
        let (prompts, pressed) = (Rc::new(RefCell::new(vec![])), Rc::new(RefCell::new(vec![])));
        let mut model = Script { replies: vec!["click 6", "done \"added\"", "done \"added\""], prompts: prompts.clone() };
        let mut s = Session::new(Box::new(Pens(pressed.clone())), true);
        s.user_request = "add the cheapest pen to my cart".into();
        s.hearings = vec![also.into()];
        crate::agent::run(&mut s, &Allow, "add the cheapest pen to my cart", &mut model).unwrap();
        assert_eq!((!prompts.borrow().is_empty(), pressed.borrow().as_slice()), (asked, &[5][..]), "{also}");
    }
}

/// The same shop with adverts on its first screen: the results come after a scroll. While there
/// is nothing below the adverts yet, the wheel turns and nothing moves.
#[derive(Default)]
struct Ads { down: bool, pens: Pens, late: u32 }
impl Desktop for Ads {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Shop".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut v = self.pens.read()?;
        self.late = self.late.saturating_sub(1);
        if !self.down {
            for n in &mut v { if n.role == "link" { n.name = format!("Golden {}", n.name); } }
            v.push(Node { rect: Some([100., 700., 120., 20.]), ..Node::new("h", "heading", "Results", "") });
        }
        Ok(v)
    }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        if matches!(op, Op::Scroll(1)) { self.down = self.late == 0; Ok(()) } else { self.pens.perform(i, op) }
    }
    fn truncation(&self) -> Truncation { Truncation { above: usize::from(self.down), below: usize::from(self.late == 0), ..Default::default() } }
}

#[test]
fn adverts_are_passed_before_prices_are_compared() {
    for request in ["add the cheapest pen to my cart", "add the cheapest pen to my cart and tell me the total"] {
        let (prompts, pressed) = (Rc::new(RefCell::new(vec![])), Rc::new(RefCell::new(vec![])));
        let mut model = Script { replies: vec!["click 6", "done \"added\"", "done \"added\""], prompts: prompts.clone() };
        let mut s = Session::new(Box::new(Ads { pens: Pens(pressed.clone()), ..Default::default() }), true);
        s.user_request = request.into();
        let out = crate::agent::run(&mut s, &Allow, request, &mut model).unwrap();
        assert_eq!(*pressed.borrow(), [5], "{}", out.message);
        // The one that is advertised is never what it says.
        assert!(prompts.borrow().first().map_or(out.message.contains("“Ball Pen”, $2"), |p| p.contains("lowest price is #") && p.contains("\"Ball Pen\" at $2") && !p.contains("Golden")), "{} {prompts:?}", out.message);
    }
}

#[test]
fn a_page_that_is_still_coming_is_not_scrolled_past() {
    let mut s = Session::new(Box::new(Ads { late: 7, ..Default::default() }), true);
    s.user_request = "add the cheapest pen to my cart".into();
    s.observe(None, &Allow).unwrap();
    s.fill(&Allow).unwrap();
    assert!(crate::agent::lookup::down_to_results(&mut s, true, &Allow).unwrap());
    assert!(s.ranked("add the cheapest pen to my cart").is_some_and(|r| !r.below()), "{:?}", s.rows());
}

/// A shop's page in a browser, longer than its window: the cheapest pen is far down.
#[derive(Clone, Default)]
struct Long {
    /// How far it is scrolled, and how many pens are there by now.
    top: f64,
    here: usize,
    app: &'static str,
    /// What is out of view lies flat along the edge, not all of it was read, or nothing scrolls there.
    flat: bool,
    deep: bool,
    stiff: bool,
    /// It says it went there, but springs back.
    springs: bool,
    /// Its pens stand side by side, three in a row.
    wide: bool,
    /// At its end is a low price that belongs to nothing.
    odd: bool,
    page: u32,
    /// The page before it is in front: it has the way there.
    front: bool,
}
const PENS: [(&str, &str); 12] = [("Gel Pen", "$4"), ("Ball Pen", "$3"), ("Fountain Pen", "$9"), ("Roller Pen", "$5"), ("Desk Lamp", "$1"), ("Fine Pen", "$6"), ("Brush Pen", "$7"), ("Space Pen", "$8"), ("School Pen", "$2"), ("Pen Refill Set", "$4"), ("Quill Pen", "$11"), ("Dip Pen", "$12")];
impl Long {
    fn all(&self) -> Vec<Node> {
        if self.front { return (0..6).map(|i| Node { click: true, rect: Some([10., 80. + 30. * i as f64, 90., 20.]), ..Node::new(format!("front{i}"), "link", ["Pens", "Paper", "Ink", "Desks", "Lamps", "Chairs"][i], "") }).collect(); }
        let odd = (self.odd && self.here == PENS.len()).then(|| Node { rect: Some([600., 2600. - self.top, 60., 20.]), ..Node::new("odd", "text", "$0.50", "") });
        PENS[..self.here].iter().enumerate().flat_map(|(i, (name, price))| {
            let (x, y) = if self.wide { (100. + 276. * (i % 3) as f64, 100. + 400. * (i / 3) as f64 - self.top) } else { (100., 100. + 200. * i as f64 - self.top) };
            [("link", *name, 0.), ("text", *price, 30.), ("button", "Add to cart", 60.)].map(|(role, name, at)| Node { click: role != "text", rect: Some([x, y + at, 120., 20.]), ..Node::new(format!("{role}{i} {}", self.page), role, name, "") })
        }).chain(odd).collect()
    }
    fn seen(n: &Node) -> bool { n.rect.is_some_and(|r| r[1] >= 60. && r[1] < 660.) }
}
impl Desktop for Long {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { format!("{} — Shop", self.app) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.all().into_iter().filter(Self::seen).collect()) }
    fn every(&mut self, want: &dyn Fn(&Node) -> bool, _: usize) -> Result<(Vec<Node>, bool)> {
        let mut v: Vec<Node> = self.all().into_iter().filter(|n| want(n)).collect();
        if self.flat { for n in v.iter_mut().filter(|n| !Self::seen(n)) { n.rect.as_mut().unwrap()[3] = 0.; } }
        // The rest of the page comes while the first part of it is looked at.
        self.here = PENS.len();
        Ok((v, !self.deep))
    }
    fn bring(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        let Some(hit) = self.all().into_iter().filter(|n| want(n)).nth(nth) else { return Ok(None) };
        // It ends up at the very top, so what stands above it is out of view again.
        if !self.stiff && !self.springs { self.top += hit.rect.unwrap()[1] - 60.; }
        Ok(Some(!self.stiff))
    }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
        if let Op::Scroll(n) = op { self.top = (self.top + 500. * f64::from(*n)).max(0.); } else { self.front = false; }
        Ok(())
    }
    fn truncation(&self) -> Truncation {
        let out = |up: bool| self.all().iter().filter(|n| !Self::seen(n) && (n.rect.unwrap()[1] < 60.) == up).count();
        Truncation { above: out(true), below: out(false), loading: Some(self.here < PENS.len()), ..Default::default() }
    }
}

#[test]
fn the_cheapest_of_the_whole_page_is_brought_into_view() {
    let long = || Long { app: "Firefox", here: PENS.len(), ..Default::default() };
    let pen = "add the cheapest pen to my cart";
    // Refills are for pens: ten of the twelve are one.
    let on_page = "of the 10 on the page called \"pen\", lowest price is #";
    for (page, request, says, scrolled) in [
        // The lamp costs less and is no pen.
        (long(), pen, Some((on_page, "\"School Pen\" at $2, its own Add button is #")), true),
        (long(), "add the most expensive pen to my cart", Some(("on the page", "\"Dip Pen\" at $12, its own Add button is #")), true),
        // It is in view already.
        (Long { top: 1500., ..long() }, pen, Some((on_page, "\"School Pen\" at $2")), false),
        // Half of the page had come when it was looked at first.
        (Long { here: 4, ..long() }, pen, Some((on_page, "\"School Pen\" at $2")), true),
        // What was certain at first stands when what comes later is not.
        (Long { here: 9, odd: true, ..long() }, pen, Some(("of the 8 on the page", "\"School Pen\" at $2")), true), (Long { odd: true, ..long() }, pen, Some(("of the 3 on screen", "\"Ball Pen\" at $3")), false),
        // Side by side it can be told even where all that is out of view lies flat.
        (Long { wide: true, flat: true, ..long() }, pen, Some((on_page, "\"School Pen\" at $2, its own Add button is #")), true),
        // Where not all of it can be told: what is on screen, as before.
        (Long { flat: true, ..long() }, pen, Some(("of the 3 on screen", "\"Ball Pen\" at $3")), false), (Long { deep: true, ..long() }, pen, Some(("of the 3 on screen", "\"Ball Pen\" at $3")), false),
        (Long { app: "Notes", ..long() }, pen, Some(("of the 3 on screen", "\"Ball Pen\" at $3")), false),
        // What is certain is told, also where the page does not go there.
        (Long { stiff: true, ..long() }, pen, Some(("of the 10 on the page called \"pen\", lowest price is \"School Pen\" at $2", "(out of view: use find to get there), open it to add it")), false),
        (Long { springs: true, ..long() }, pen, Some(("of the 10 on the page called \"pen\", lowest price is \"School Pen\" at $2", "(out of view: use find to get there), open it to add it")), false),
        // Nothing to compare, or something for the cart to say.
        (long(), "add the gel pen to my cart", None, false),
    ] {
        let mut s = Session::new(Box::new(page), true);
        s.user_request = request.into();
        s.observe(None, &Allow).unwrap();
        assert_eq!(crate::agent::lookup::down_to_results(&mut s, true, &Allow).unwrap(), scrolled, "{request} {says:?}");
        let line = s.ranked(request).map(|r| { assert!(r.ids.iter().all(|id| s.rows().iter().any(|row| row.starts_with(&format!("#{id} ")))), "in view: {r:?} {:?}", s.rows()); r.line });
        match says { Some((start, item)) => assert!(line.as_ref().is_some_and(|l| l.contains(start) && l.contains(item)), "{request}: {line:?}"), None => assert_eq!(line, None) }
    }
}

#[test]
fn a_list_that_the_model_opens_is_compared_as_a_whole_too() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click \"Pens\"", "done \"found it\"", "done \"found it\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::new(Long { app: "Firefox", here: PENS.len(), front: true, ..Default::default() }), true);
    let request = "open the pens page and tell me the cheapest pen";
    s.user_request = request.into();
    crate::agent::run(&mut s, &Allow, request, &mut model).unwrap();
    let p = prompts.borrow();
    assert!(p[1].contains("of the 10 on the page called \"pen\", lowest price is #") && p[1].contains("link \"School Pen\"") && !p[1].contains("link \"Gel Pen\""), "{}", p[1]);
}

#[test]
fn find_goes_to_the_first_one_when_none_is_in_view() {
    let mut s = Session::new(Box::new(Long { app: "Firefox", here: PENS.len(), ..Default::default() }), true);
    s.observe(None, &Allow).unwrap();
    // "$1", "$11" and "$12", all of them further down.
    let v = s.run(&Step::Find { text: "$1".into() }, &Allow).unwrap();
    let says = |v: &serde_json::Value| v["matches"].as_array().unwrap().iter().map(|m| m.as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(says(&v).len() == 3 && says(&v)[0].starts_with('#') && says(&v)[0].contains("\"$1\"") && says(&v)[2].starts_with("(off screen)"), "{v}");
    // What is in view stays where it is, also by a name that was cut short.
    let before = s.rows();
    let v = s.run(&Step::Find { text: "Fine P…".into() }, &Allow).unwrap();
    assert!(says(&v).len() == 1 && says(&v)[0].starts_with('#'), "{v}");
    assert_eq!(s.rows(), before);
}

#[test]
fn the_best_of_one_page_is_not_that_of_the_next() {
    let page = Rc::new(RefCell::new(Long { app: "Firefox", here: PENS.len(), ..Default::default() }));
    struct Shared(Rc<RefCell<Long>>);
    impl Desktop for Shared {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { self.0.borrow().app() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { self.0.borrow_mut().read() }
        fn every(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> { self.0.borrow_mut().every(want, most) }
        fn bring(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> { self.0.borrow_mut().bring(want, nth) }
        fn perform(&mut self, at: Option<usize>, op: &Op) -> Result<()> { self.0.borrow_mut().perform(at, op) }
        fn truncation(&self) -> Truncation { self.0.borrow().truncation() }
    }
    let pen = "add the cheapest pen to my cart";
    let mut s = Session::new(Box::new(Shared(page.clone())), true);
    s.user_request = pen.into();
    s.observe(None, &Allow).unwrap();
    assert!(crate::agent::lookup::down_to_results(&mut s, false, &Allow).unwrap());
    let first = s.ranked(pen).unwrap();
    assert!(first.line.contains("School Pen"));
    // Scrolled on, on the same page: it stands.
    s.run(&Step::Scroll { id: None, down: false, pages: 1 }, &Allow).unwrap();
    assert_eq!(s.ranked(pen).unwrap(), first);
    // Another request, or another page, is compared by itself.
    assert!(s.ranked("add the most expensive pen to my cart").unwrap().line.contains("on screen"));
    (page.borrow_mut().page, page.borrow_mut().top) = (1, 0.);
    s.observe(None, &Allow).unwrap();
    assert!(s.ranked(pen).unwrap().line.contains("of the 3 on screen"), "{:?}", s.ranked(pen));
}

/// A page that goes on loading, and does not move when the wheel turns.
struct Growing(usize);
impl Desktop for Growing {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Shop".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        self.0 = (self.0 + 1).min(6);
        Ok((0..self.0).map(|i| Node { rect: Some([10., 30. * i as f64, 90., 20.]), ..Node::new(format!("{i}"), "link", &format!("Row {i}"), "") }).collect())
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn truncation(&self) -> Truncation { Truncation { below: self.0, ..Default::default() } }
}

#[test]
fn what_only_comes_in_addition_is_no_scrolling() {
    let mut s = Session::new(Box::new(Growing(1)), true);
    let v = s.run(&Step::Scroll { id: None, down: true, pages: 1 }, &Allow).unwrap();
    assert!(v["verified"] == false, "{v}");
    let mut s = Session::new(Box::<Ads>::default(), true);
    let v = s.run(&Step::Scroll { id: None, down: true, pages: 1 }, &Allow).unwrap();
    assert!(v["verified"] == true, "{v}");
}

/// A calculator: its display comes first in the list, before the keys.
#[derive(Default)]
struct Keypad(Rc<RefCell<String>>);
impl Desktop for Keypad {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Calculator".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let at = |i: usize| Some([60. * (i % 4) as f64, 60. * (i / 4) as f64, 48., 48.]);
        let mut all = vec![Node { rect: at(0), ..Node::new("w", "text", "Basic", "") }, Node { rect: at(1), ..Node::new("d", "text", &format!("shows {}", self.0.borrow()), "") }];
        all.extend(["7", "8", "9", "4", "5", "6", "1", "2", "3", "0", "Equals"].iter().enumerate().map(|(i, k)| Node { click: true, rect: at(i + 4), ..Node::new(format!("k{k}"), "button", k, "") }));
        Ok(all)
    }
    fn perform(&mut self, i: Option<usize>, _: &Op) -> Result<()> {
        let name = self.read()?[i.ok_or("no target")?].name.clone();
        self.0.borrow_mut().push_str(&name);
        Ok(())
    }
}
#[test]
fn a_figure_means_the_key_that_says_it() {
    let shown = Rc::new(RefCell::new(String::new()));
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut brain = Script { replies: vec!["click 2\nclick 7\nclick \"4\"\nclick 0\nclick 1", "done \"Typed it. The display shows 27401\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::new(Keypad(shown.clone())), true);
    let out = crate::agent::run(&mut s, &Allow, "press 2 7 4 0 1 on the keypad", &mut brain).unwrap();
    assert_eq!(*shown.borrow(), "27401", "{} {:?}", out.message, prompts.borrow());
}

/// A shop that puts a letter offer on top of its cookie notice while one is still reading.
struct Covered(Rc<RefCell<(u8, Vec<String>)>>);
impl Desktop for Covered {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Shop".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut s = self.0.borrow_mut();
        // The first look is the one the model plans from.
        s.0 = s.0.saturating_add(1);
        let button = |name: &str| Node { click: true, rect: Some([20., 60., 90., 24.]), ..Node::new(name, "button", name, "") };
        let done = |name: &str| s.1.iter().any(|d| d == name);
        let mut all = vec![Node::new("h", "heading", "New season", "")];
        if s.0 > 1 && !done("No thanks") { return Ok(vec![Node::new("l", "text", "Get our letter", ""), button("No thanks")]); }
        if !done("Reject all") { all.extend([Node::new("c", "text", "We use cookies", ""), button("Reject all")]); }
        all.push(button(if done("Sale") { "Sale items" } else { "Sale" }));
        Ok(all)
    }
    fn perform(&mut self, i: Option<usize>, _: &Op) -> Result<()> {
        let name = self.read()?[i.ok_or("no target")?].name.clone();
        self.0.borrow_mut().1.push(name);
        Ok(())
    }
}
#[test]
fn a_button_that_was_covered_is_not_forgotten() {
    let (shop, prompts) = (Rc::new(RefCell::new((0, vec![]))), Rc::new(RefCell::new(vec![])));
    let replies = vec!["click \"Reject all\"", "click \"No thanks\"\nclick \"Sale\"", "done \"Rejected the cookies and opened the sale\"", "click \"Reject all\"", "done \"Rejected the cookies and opened the sale\""];
    let first = Script { replies, prompts: prompts.clone() };
    let mut s = Session::new(Box::new(Covered(shop.clone())), true);
    // By its number, as the model was given it.
    struct ById(Script);
    impl crate::providers::Model for ById {
        fn label(&self) -> String { self.0.label() }
        fn turn(&mut self, prompt: &str, gate: &dyn Gate, on: &mut dyn FnMut(&str) -> bool) -> Result<String> {
            if self.0.prompts.borrow().is_empty() {
                let id = prompt.lines().find(|l| l.contains("Reject all")).and_then(|l| l.trim_start_matches('#').split(' ').next()).unwrap().to_string();
                self.0.replies[0] = Box::leak(format!("click {id}").into_boxed_str());
            }
            self.0.turn(prompt, gate, on)
        }
    }
    let out = crate::agent::run(&mut s, &Allow, "reject the cookies, dismiss the letter and open the sale", &mut ById(first)).unwrap();
    assert!(out.ok && shop.borrow().1 == ["No thanks", "Sale", "Reject all"], "{} {:?} {:#?}", out.message, shop.borrow().1, prompts.borrow());
    assert!(prompts.borrow().iter().any(|p| p.contains("\"Reject all\" was covered when you clicked it")), "{:#?}", prompts.borrow());
}

/// A shop with a cookie notice on its page. Its letter offer comes on top of everything as soon as the
/// model has been asked, or with the first press on its page.
#[derive(Default)]
struct Nagging { pressed: Vec<String>, asked: bool, late: bool, stubborn: bool }
struct Nags(Rc<RefCell<Nagging>>);
impl Desktop for Nags {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Shop".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let s = self.0.borrow();
        let at = |role: &str, name: &str, x: f64, y: f64, layer| Node { click: role == "button", rect: Some([x, y, 140., 24.]), layer, ..Node::new(name, role, name, "") };
        let done = |name: &str| s.pressed.iter().any(|d| d == name);
        if (if s.late { done("Sale") } else { s.asked }) && (s.stubborn || !done("No thanks")) {
            return Ok(vec![at("heading", "Subscribe to our newsletter", 400., 300., Some("dialog")), at("button", "Subscribe", 400., 360., Some("dialog")), at("button", "No thanks", 560., 360., Some("dialog"))]);
        }
        let mut all: Vec<Node> = ["Sale", "New", "Shoes", "Bags", "Hats"].iter().enumerate().map(|(i, n)| at("button", n, 100., 100. + 40. * i as f64, None)).collect();
        if done("Sale") { all.push(at("heading", "Sale items", 100., 40., None)); }
        if done("Bags") { all.push(at("heading", "All bags", 300., 40., None)); }
        if !done("Reject all") { all.extend([at("text", "We use cookies to improve your visit.", 100., 700., None), at("button", "Reject all", 100., 740., None), at("button", "Accept all", 260., 740., None)]); }
        Ok(all)
    }
    fn perform(&mut self, i: Option<usize>, _: &Op) -> Result<()> {
        let name = self.read()?[i.ok_or("no target")?].name.clone();
        self.0.borrow_mut().pressed.push(name);
        Ok(())
    }
}
/// Writes the numbers of the buttons that its replies name in braces.
struct Numbers(Script, Rc<RefCell<Nagging>>);
impl crate::providers::Model for Numbers {
    fn label(&self) -> String { self.0.label() }
    fn turn(&mut self, prompt: &str, gate: &dyn Gate, on: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        let mut reply = self.0.replies[0].to_string();
        for name in ["Sale", "Bags"] {
            if let Some(id) = prompt.lines().rev().find(|l| l.contains(&format!("button \"{name}\""))).and_then(|l| l.trim_start_matches('#').split(' ').next()) { reply = reply.replace(&format!("{{{name}}}"), id); }
        }
        self.0.replies[0] = Box::leak(reply.into_boxed_str());
        self.1.borrow_mut().asked = true;
        self.0.turn(prompt, gate, on)
    }
}
#[test]
fn notices_are_sent_away_without_the_model() {
    // One comes while the model thinks, or right after its first step: the rest of the reply goes on.
    for late in [false, true] {
        let (shop, prompts) = (Rc::new(RefCell::new(Nagging { late, ..Default::default() })), Rc::new(RefCell::new(vec![])));
        let mut model = Numbers(Script { replies: vec!["click {Sale}\nclick {Bags}\ndone \"The sale and the bags are open\"", "done \"The sale and the bags are open\""], prompts: prompts.clone() }, shop.clone());
        let mut s = Session::new(Box::new(Nags(shop.clone())), true);
        s.user_request = "open the sale and then the bags".into();
        let out = crate::agent::run(&mut s, &Allow, "open the sale and then the bags", &mut model).unwrap();
        let expected: &[&str] = if late { &["Reject all", "Sale", "No thanks", "Bags"] } else { &["Reject all", "No thanks", "Sale", "Bags"] };
        assert_eq!(shop.borrow().pressed, expected, "{late} {} {:#?}", out.message, prompts.borrow());
        let prompts = prompts.borrow();
        assert!(out.ok && prompts.len() == 1, "{late} {} {prompts:#?}", out.message);
        // It is told, and has nothing to do with it any more.
        assert!(prompts[0].contains("(A cookie notice lay over the page. It was sent away with \"Reject all\".)") && !prompts[0].contains("button \"Reject all\""), "{}", prompts[0]);
    }
}
#[test]
fn a_notice_that_will_not_go_or_is_asked_for_is_left_to_the_model() {
    // It comes back at once: pressed once by code, and then the model is told what is there.
    let (shop, prompts) = (Rc::new(RefCell::new(Nagging { stubborn: true, ..Default::default() })), Rc::new(RefCell::new(vec![])));
    let mut model = Numbers(Script { replies: [vec!["click {Sale}"], vec!["ask \"The page keeps showing its newsletter. What now?\""; 6]].concat(), prompts: prompts.clone() }, shop.clone());
    let mut s = Session::new(Box::new(Nags(shop.clone())), true);
    s.user_request = "open the sale".into();
    crate::agent::run(&mut s, &Allow, "open the sale", &mut model).unwrap();
    assert_eq!(shop.borrow().pressed, ["Reject all", "No thanks"], "{:#?}", prompts.borrow());
    assert!(prompts.borrow()[1].contains("button \"No thanks\""), "{:#?}", prompts.borrow());
    // The person wants something with it.
    let (shop, prompts) = (Rc::new(RefCell::new(Nagging::default())), Rc::new(RefCell::new(vec![])));
    let mut model = Numbers(Script { replies: [vec!["click \"Accept all\""], vec!["done \"Accepted the cookies\""; 4]].concat(), prompts: prompts.clone() }, shop.clone());
    shop.borrow_mut().late = true;
    let mut s = Session::new(Box::new(Nags(shop.clone())), true);
    s.user_request = "accept all cookies here".into();
    crate::agent::run(&mut s, &Allow, "accept all cookies here", &mut model).unwrap();
    assert_eq!(shop.borrow().pressed, ["Accept all"], "{:#?}", prompts.borrow());
}

/// What needs no model is told in a few friendly words too.
#[test]
fn a_local_task_ends_with_a_friendly_word() {
    use crate::engine::session::Step;
    for (step, says) in [
        (Step::Open { app: "Notes".into() }, "Notes is open 👍"),
        (Step::Goto { url: "https://www.swiggy.com/restaurants?x=1".into(), app: None }, "swiggy.com is open 👍"),
        (Step::Goto { url: "https://shop.example/s?k=blue+pen".into(), app: None }, "Here is what came up for “blue pen” 🔎"),
        (Step::Type { id: None, text: "hello".into() }, "Typed it ✍️"),
        (Step::Key { keys: "cmd+t".into() }, "Done 👍"),
    ] { assert_eq!(crate::agent::did_it(&step), says); }
}

/// The private log of a task: each step and why something was held back, without what was typed and
/// without what stood on the screen.
#[test]
fn the_log_tells_what_happened_and_why() {
    use crate::agent::diary;
    let dir = std::env::temp_dir().join(format!("openfall-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut s = notes();
    let field = ids(&s).iter().find(|r| r.contains("textfield")).unwrap().trim_start_matches('#').split(' ').next().unwrap().to_string();
    let first: &'static str = Box::leak(format!("done \"All done\"\nfill {field} \"Buy two litres of milk\"\nclick 999").into_boxed_str());
    let second: &'static str = Box::leak(format!("fill {field} \"Buy two litres of milk\"\ndone \"Your note is written 📝\"").into_boxed_str());
    let mut model = Script { replies: vec![first, second, "done \"Your note is written 📝\""], prompts: Default::default() };
    diary::begin_in(&dir, "typed · script", "write a note about the shopping", &[], false);
    let out = crate::agent::run(&mut s, &Allow, "write a note about the shopping", &mut model);
    diary::end(&out, false);
    let told = diary::told_in(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    for part in ["  asked   write a note about the shopping", "in front: ", "turn 1 sent (", "> done", "told it: (done ignored: ", "> fill ", "(22 characters)", "✓ Fill “", "END   Your note is written 📝"] { assert!(told.contains(part), "{part}\n{told}"); }
    assert!(!told.contains("milk") && !told.contains("Elements now"), "{told}");
}

#[test]
fn try_again_is_the_request_before_and_nothing_remembered() {
    let mut history = crate::agent::Conversation::default();
    let s = notes();
    history.remember(&s, "Uninstall OBS", &Ok(crate::agent::Outcome { message: "It is blocked".into(), ok: false }));
    history.remember(&s, "Try again.", &Ok(crate::agent::Outcome { message: "It is blocked".into(), ok: false }));
    // Said twice, it still is about the first.
    assert_eq!(history.last_request(), Some("Uninstall OBS"));
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["ask \"Which one?\""; 12], prompts: prompts.clone() };
    let mut next = notes();
    next.history = history;
    next.user_request = "Try again.".into();
    next.memory.answered("The game did not answer. Can you check that Minecraft is responsive and try again?", "Okay okay");
    let _ = crate::agent::run(&mut next, &Allow, "Try again.", &mut model);
    let p = &prompts.borrow()[0];
    assert!(p.contains("they mean their request before this one, \"Uninstall OBS\"") && p.contains("To uninstall a program") && !p.contains("Minecraft"), "{p}");
}

/// A page of a browser with these controls; `then` is what stands there after a click on a control of that name.
struct Page { nodes: Vec<Node>, then: Vec<(&'static str, Vec<Node>)>, wrote: Rc<RefCell<Vec<String>>> }
impl Desktop for Page {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Jobs".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.nodes.clone()) }
    fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> {
        let i = self.nodes.iter().position(|n| n.rect.is_some_and(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])).ok_or("nothing there")?;
        self.perform(Some(i), &Op::Click)
    }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        let Some(i) = i else { return Ok(()) };
        match op {
            Op::Click => { let name = self.nodes[i].name.clone(); if let Some(k) = self.then.iter().position(|t| t.0 == name) { self.nodes = self.then.remove(k).1; } }
            // The list takes no text, as it is none.
            Op::Fill(t) if self.nodes[i].role != "combobox" => { self.wrote.borrow_mut().push(t.clone()); self.nodes[i].value = t.clone(); }
            _ => {}
        }
        Ok(())
    }
}
fn control(key: &str, role: &str, name: &str, value: &str, y: f64) -> Node {
    let mut n = Node::new(key, role, name, value);
    (n.edit, n.rect) = (matches!(role, "textfield" | "combobox"), Some([100., y, 300., 30.]));
    n.click = !n.edit && !matches!(role, "text" | "heading");
    n
}

#[test]
fn a_human_check_in_a_form_stops_nobody_from_filling_it_in() {
    // The heading "CAPTCHA" of such a form never goes away: it was waited for, for two minutes, and then given up.
    let form = vec![control("a", "textfield", "First name", "", 100.), control("b", "textfield", "City", "", 150.), control("h", "heading", "CAPTCHA", "", 200.), control("c", "textfield", "Type below image text", "", 250.)];
    let (wrote, prompts) = (Rc::new(RefCell::new(vec![])), Rc::new(RefCell::new(vec![])));
    let mut model = Script { replies: vec!["fill \"First name\" \"Asha\"\nfill \"City\" \"Pune\"\ndone \"Filled in, the human check is left for you\""; 3], prompts: prompts.clone() };
    let mut s = Session::new(Box::new(Page { nodes: form, then: vec![], wrote: wrote.clone() }), false);
    s.user_request = "fill the form but dont submit".into();
    let begun = Instant::now();
    let out = crate::agent::run(&mut s, &Allow, "fill the form but dont submit", &mut model).unwrap();
    assert!(out.ok && begun.elapsed() < Duration::from_secs(8), "{}", out.message);
    assert!(wrote.borrow().starts_with(&["Asha".to_string(), "Pune".to_string()]), "{:?}", wrote.borrow());
    assert!(prompts.borrow()[0].contains("has a human check in it") && prompts.borrow()[0].contains("wants nothing sent"), "{}", prompts.borrow()[0]);
}

#[test]
fn a_human_check_that_is_done_is_over() {
    let page = |value: &str| {
        let mut s = Session::new(Box::new(Page { nodes: vec![control("h", "checkbox", "I'm not a robot", value, 100.), control("t", "text", "reCAPTCHA", "", 140.)], then: vec![], wrote: Default::default() }), false);
        s.observe(None, &Allow).unwrap();
        s.human_check()
    };
    assert!(page("off") && !page("on"));
}

#[test]
fn a_list_that_a_page_reports_as_a_field_is_chosen_from() {
    for shows in ["-None-", ""] {
        let list = |v: &str| vec![control("n", "textfield", "Name", "", 60.), control("l", "combobox", "Notice period", v, 100.)];
        let open = { let mut l = list(shows); for (k, t, y) in [("1", "15 days", 140.), ("2", "30 days", 180.)] { let mut o = control(k, "menuitem", t, "", y); o.layer = Some("menu"); l.push(o); } l };
        let mut s = Session::new(Box::new(Page { nodes: list(shows), then: vec![("Notice period", open), ("30 days", list("30 days"))], wrote: Default::default() }), false);
        s.observe(None, &Allow).unwrap();
        let v = s.run(&Step::Fill { id: 2, text: "30 days".into() }, &Allow).unwrap();
        assert!(v["verified"] == true && s.rows().iter().any(|r| r.contains("=\"30 days\"")), "{shows:?} {v} {:?}", s.rows());
        assert!(s.rows().iter().any(|r| r.contains("fill it with the choice")));
    }
}

#[test]
fn a_form_is_not_done_while_needed_fields_are_empty() {
    let form = vec![control("a", "textfield", "First name *", "", 100.), control("b", "textfield", "City *", "", 150.), control("t", "combobox", "Salutation", "-None-", 200.), control("r", "button", "ATTACH RESUME/CV", "", 250.), control("o", "textfield", "Portfolio", "", 300.)];
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["fill 1 \"Asha\"\ndone \"All filled in\"", "done \"All filled in\"", "done \"The rest is left open\"", "done \"The rest is left open\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::new(Page { nodes: form, then: vec![], wrote: Default::default() }), false);
    s.user_request = "can you fill their forms but dont submit".into();
    crate::agent::run(&mut s, &Allow, "can you fill their forms but dont submit", &mut model).unwrap();
    let p = prompts.borrow();
    assert!(p[0].contains("Attach the resume with fill"), "{}", p[0]);
    let told = p[1].lines().find(|l| l.contains("Still open here")).unwrap_or_default();
    assert!(told.contains("Still open here") && told.contains("City") && told.contains("Salutation") && told.contains("ATTACH RESUME") && !told.contains("First name") && !told.contains("Portfolio"), "{}", p[1]);
}

/// A form with a button for a file, and the window of the system that it opens.
struct Upload { button: &'static str, home: std::path::PathBuf, open: bool, given: Rc<RefCell<Vec<String>>> }
impl Desktop for Upload {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Jobs".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn home(&self) -> Option<std::path::PathBuf> { Some(self.home.clone()) }
    fn resumes(&self, _: &dyn Fn() -> bool) -> Vec<(std::path::PathBuf, String)> { vec![(self.home.join("Asha 2026.pdf"), "Asha Rao\nasha@mail.example".into())] }
    fn path_for_window(&mut self, path: &str, _: &std::collections::HashSet<String>, _: &dyn Gate) -> Result<()> { self.given.borrow_mut().push(path.into()); self.open = false; Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut all = vec![control("n", "textfield", "Name", "Asha", 60.), control("b", "button", self.button, "", 100.)];
        if self.open { all.extend([control("c", "button", "Cancel", "", 300.), control("o", "button", "Open", "", 340.)]); }
        else if let Some(p) = self.given.borrow().last() { all.push(control("f", "text", p.rsplit('/').next().unwrap(), "", 140.)); }
        Ok(all)
    }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> { if matches!((i, op), (Some(1), Op::Click)) { self.open = true; } Ok(()) }
    fn click_at(&mut self, _: f64, y: f64, _: bool) -> Result<()> { if (100. ..130.).contains(&y) { self.open = true; } Ok(()) }
}

#[test]
fn the_resume_is_known_before_the_first_step_and_given_to_the_form() {
    let home = std::env::temp_dir().join(format!("openfall-test-upload-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    for f in ["Asha 2026.pdf", "passport.pdf"] { std::fs::write(home.join(f), "x").unwrap(); }
    let (given, prompts) = (Rc::new(RefCell::new(vec![])), Rc::new(RefCell::new(vec![])));
    let mut s = Session::new(Box::new(Upload { button: "Upload File", home: home.clone(), open: false, given: given.clone() }), false);
    s.user_request = "fill the job form but dont apply".into();
    let mut model = Script { replies: vec!["fill 2 \"~/passport.pdf\"", "fill 2 \"~/Asha 2026.pdf\"\ndone \"Filled in\"", "done \"Filled in\"", "done \"Filled in\"", "done \"Filled in\""], prompts: prompts.clone() };
    crate::agent::run(&mut s, &Allow, "fill the job form but dont apply", &mut model).unwrap();
    let p = prompts.borrow();
    assert!(p[0].contains("Asha 2026.pdf") && p[0].contains("asha@mail.example"), "{}", p[0]);
    // Another file of theirs is not handed to a page, whatever a model says.
    assert!(p[1].contains("Not given"), "{}", p[1]);
    let given = given.borrow().clone();
    std::fs::remove_dir_all(&home).unwrap();
    assert!(given.len() == 1 && std::path::Path::new(&given[0]).ends_with("Asha 2026.pdf"), "{given:?}");
}

#[test]
fn pointing_never_lets_a_model_press_the_target() {
    for request in ["point at Close", "where is the Close button?", "highlight Close", "circle Close", "show me the Close button"] {
        let prompts = Rc::new(RefCell::new(vec![]));
        let mut model = Script { replies: vec!["click_at 40 40\ndone \"ok\""], prompts: prompts.clone() };
        let state = Rc::new(RefCell::new(CanvasState::default()));
        let mut s = canvas(&state);
        let events = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        s.show = Show::recorded(events.clone());
        let out = crate::agent::run(&mut s, &Allow, request, &mut model);
        assert!(events.lock().unwrap().iter().any(|(_, event)| event["ev"] == "draw"));
        assert!(state.borrow().clicks.is_empty() && prompts.borrow().is_empty(), "{request}");
        assert!(out.unwrap().ok);
    }
}

#[test]
fn editor_needs_evidence_after_each_act() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["fill 1 \"Moonrise\"\nclick 2\ndone \"Exported\"", "done \"Exported\"", "done \"Exported\"", "done \"Exported\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Notes>::default(), false);
    let out = crate::agent::run(&mut s, &Allow, "Create a poster with title \"Moonrise\" and pictures and export it", &mut model).unwrap();
    let p = prompts.borrow();
    assert!(p[0].contains("template") && p[0].contains("library"));
    assert!(p[1].contains("✓text") && p[1].contains("·pictures") && !p[1].contains("✓ Click"));
    assert!(!out.ok && out.message.contains("export"));
}

#[test]
fn editor_wall_respects_the_named_tool() {
    let mut s = Session::new(Box::<Notes>::default(), false);
    s.observe(None, &Allow).unwrap();
    s.nodes = vec![Node::new("w", "heading", "Sign in to continue", "")];
    let open = Step::Open { app: "Free Studio".into() };
    for fixed in [true, false] {
        let place = if fixed { s.app_name() } else { "any editor".into() };
        s.start_editor(&format!("Create a video with music and effects in {place}"));
        assert!(s.editor_note(true).contains("Wall."));
        assert_eq!(s.editor_blocked(&open), fixed);
        assert!(s.editor_blocked(&Step::Key { keys: "enter".into() }));
    }
}

#[test]
fn editor_export_must_settle_and_match() {
    use crate::platform::files::{Found, Want};
    struct Studio(usize);
    impl Desktop for Studio {
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Studio".into() }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn files(&mut self, _: &Want, _: &dyn Fn() -> bool) -> Vec<Found> {
            self.0 += 1;
            if self.0 == 1 { return vec![]; } // initial snapshot in start_editor
            let i = self.0 - 2;
            vec![Found { path: if i == 0 { "Other.out" } else { "Dawn.out" }.into(), size: [30, 0, 5, 15, 15, 15][i.min(5)], changed: u64::MAX, ..Default::default() }]
        }
    }
    let mut s = Session::new(Box::new(Studio(0)), false);
    s.start_editor("Create a video with music and export Dawn.out");
    s.nodes = vec![Node::new("a","button","Music","")];
    assert!(s.editor_note(false).contains("·music"));
    s.nodes.push(Node::new("b","text","Music track","Sunrise"));
    assert!(s.editor_end(&Allow).unwrap().is_none());
    assert!(s.editor_note(false).contains("✓export"));
}

#[test]
fn picker_waits_for_a_visible_path() {
    #[derive(Default)]
    struct Picker { reads: usize, typed: bool, submitted: bool }
    impl Desktop for Picker {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Studio".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> {
            self.reads += 1;
            let mut page_loc = Node::new("page_loc", "textfield", "Location", "");
            page_loc.edit = true;
            let mut cancel = Node::new("c", "button", "Cancel", "");
            cancel.layer = Some("dialog");
            let mut open = Node::new("o", "button", "Open", "");
            open.layer = Some("dialog");
            let mut nodes = vec![page_loc, cancel, open];
            if self.reads >= 2 {
                let mut field = Node::new("p", "textfield", "File name", if self.typed && self.reads >= 4 { "/sample.dat" } else { "" });
                field.edit = true;
                field.focused = true;
                field.layer = Some("dialog");
                nodes.push(field);
            }
            Ok(nodes)
        }
        fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
            match op {
                Op::Fill(p) => { assert_eq!(i, Some(3)); assert_eq!(p, "/sample.dat"); self.typed = true; }
                Op::Click => { assert_eq!(i, Some(2)); assert!(self.reads >= 4); self.submitted = true; }
                _ => panic!(),
            }
            Ok(())
        }
    }
    let mut picker = Picker::default();
    let had: std::collections::HashSet<String> = ["page_loc".into()].into_iter().collect();
    struct Waiting;
    impl Gate for Waiting {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { panic!() }
        fn sleep(&self, _: std::time::Duration) -> Result<()> {
            // Another task can type between the picker appearing and its field updating.
            std::thread::spawn(|| crate::engine::acting_lock::with_shared(true, || {
                crate::engine::acting_lock::focus(false).map(drop)
            })).join().unwrap()
        }
    }
    crate::engine::acting_lock::with_shared(true, || picker.path_for_window("/sample.dat", &had, &Waiting)).unwrap();
    assert!(picker.submitted);
}

#[test]
fn editor_wall_detects_signup_upgrade_and_respects_domain() {
    let addr = |url: &str| {
        let mut n = Node::new("addr", "textfield", "Address", url);
        n.toolbar = true;
        n.edit = true;
        n
    };
    let open = Step::Open { app: "Free Studio".into() };
    // app.clipchamp.com -> registrable domain "clipchamp" matches named tool
    let mut s = Session::new(Box::<Notes>::default(), false);
    s.start_editor("Create a video with music and effects in Clipchamp");
    s.nodes = vec![addr("https://app.clipchamp.com/edit"), Node::new("b", "button", "Sign up to continue", "")];
    assert!(s.editor_note(true).contains("Wall."));
    assert!(s.editor_blocked(&open));

    // editor.site.com -> "in an editor" does NOT fix the tool, and Upgrade to Pro in value triggers wall
    let mut s2 = Session::new(Box::<Notes>::default(), false);
    s2.start_editor("Create a video with music and effects in an editor");
    s2.nodes = vec![addr("https://editor.site.com/new"), Node::new("d", "dialog", "Export", "Upgrade to Pro")];
    assert!(s2.editor_note(true).contains("Wall."));
    assert!(!s2.editor_blocked(&open));
    assert!(s2.editor_blocked(&Step::Click { id: 1, expect: None }));
}

#[test]
fn editor_wall_switches_at_most_twice_covers_public_upload_and_keeps_progress() {
    let addr = |url: &str| {
        let mut n = Node::new("addr", "textfield", "Address", url);
        n.toolbar = true;
        n.edit = true;
        n
    };
    let goto = Step::Goto { url: "https://other.example/edit".into(), app: None };
    let mut s = Session::new(Box::<Notes>::default(), false);
    s.start_editor("Create a video with music and export it in a free web video editor");
    // Tool 1: user made music progress, then hits a public-upload wall.
    s.nodes = vec![addr("https://first.example/edit")];
    let _ = s.editor_note(true);
    s.nodes.push(Node::new("m", "text", "Audio track", "theme.mp3"));
    assert!(s.editor_note(false).contains("✓music"));
    s.nodes.push(Node::new("w1", "dialog", "Export", "Publish publicly to export"));
    let n1 = s.editor_note(false);
    assert!(n1.contains("Wall.") && n1.contains("music"), "{n1}");
    assert!(!s.editor_blocked(&goto));
    assert!(s.editor_blocked(&Step::Click { id: 1, expect: None }));

    // Switch 1 -> Tool 2: hits an account wall.
    s.nodes = vec![addr("https://second.example/edit"), Node::new("w2", "heading", "Sign in to continue", "")];
    let n2 = s.editor_note(false);
    assert!(n2.contains("Wall."), "{n2}");
    assert!(!s.editor_blocked(&goto));

    // Switch 2 -> Tool 3: hits a payment wall. At most two changes: now blocked from switching again.
    s.nodes = vec![addr("https://third.example/edit"), Node::new("w3", "heading", "Payment required", "")];
    let n3 = s.editor_note(false);
    assert!(n3.contains("Wall.") && n3.contains("two"), "{n3}");
    assert!(s.editor_blocked(&goto));
    assert!(matches!(s.editor_end(&Allow).unwrap(), Some(crate::engine::session::EditorEnd::Fail(_))));
}

#[test]
fn editor_wall_ignores_ambient_upgrade_buttons() {
    let mut s = Session::new(Box::<Notes>::default(), false);
    s.start_editor("Create a video with music and effects in Notes");
    s.nodes = vec![
        Node::new("u1", "button", "Upgrade to Pro", ""),
        Node::new("u2", "link", "Start free trial", ""),
        Node::new("u3", "seen", "Unlock with Pro", ""),
        Node::new("u4", "button", "Choose a plan", ""),
        Node::new("u5", "link", "Create a free account", ""),
    ];
    assert!(!s.editor_note(true).contains("Wall."));
    assert!(!s.editor_blocked(&Step::Click { id: 1, expect: None }));
}

#[test]
fn editor_fails_unverified_non_export_after_retry() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["fill 1 \"Moonrise\"", "done \"Poster ready\"", "done \"Poster ready\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Notes>::default(), false);
    let out = crate::agent::run(&mut s, &Allow, "Create a poster with title \"Moonrise\" and pictures", &mut model).unwrap();
    assert!(!out.ok && out.message.contains("pictures"));
}

#[test]
fn editor_resnapshots_before_on_navigation() {
    let addr = |url: &str| {
        let mut n = Node::new("addr", "textfield", "Address", url);
        n.toolbar = true;
        n.edit = true;
        n
    };
    let mut s = Session::new(Box::<Notes>::default(), false);
    s.start_editor("Create a 30-second video with music and export it");
    s.nodes = vec![addr("https://search.example/")];
    let _ = s.editor_note(true);
    // Navigate into the editor: landing UI already has a stock clip duration and track label.
    s.nodes = vec![
        addr("https://editor.example/new"),
        Node::new("d", "text", "Duration", "00:30"),
        Node::new("m", "text", "Audio track", "stock.mp3"),
    ];
    let note = s.editor_note(false);
    assert!(note.contains("·length") && note.contains("·music"), "{note}");
    // Subsequent edits inside the editor DO verify.
    s.nodes.push(Node::new("d2", "text", "Timeline duration", "00:30"));
    s.nodes.push(Node::new("m2", "text", "Audio track", "chosen.mp3"));
    let note2 = s.editor_note(false);
    assert!(note2.contains("✓length") && note2.contains("✓music"), "{note2}");
}

#[test]
fn editor_export_accepts_single_fresh_file_and_missing_duration_metadata() {
    use crate::platform::files::{Found, Want};
    struct Exports { snap: Option<Vec<Found>>, later: Vec<Found> }
    impl Desktop for Exports {
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Studio".into() }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn files(&mut self, _: &Want, _: &dyn Fn() -> bool) -> Vec<Found> {
            if let Some(snap) = self.snap.take() { return snap; }
            self.later.clone()
        }
    }
    let old = Found { path: "/tmp/old.mp4".into(), size: 100, changed: u64::MAX, ..Default::default() };
    let proj = Found { path: "/tmp/edit.prproj".into(), size: 200, changed: u64::MAX, ..Default::default() };
    let mut s = Session::new(Box::new(Exports { snap: Some(vec![old.clone()]), later: vec![old, proj] }), false);
    s.start_editor("Create a video with music and export old.mp4 and edit.prproj");
    s.nodes = vec![Node::new("b", "text", "Music track", "Sunrise")];
    assert!(s.editor_end(&Allow).unwrap().is_some());
    assert!(s.editor_note(false).contains("·export"));

    // Single newly written file is accepted when request says "export it" without a persistent toast.
    let unnamed = Found { path: "/tmp/untitled-export.mp4".into(), size: 500, changed: u64::MAX, ..Default::default() };
    let mut s2 = Session::new(Box::new(Exports { snap: Some(vec![]), later: vec![unnamed] }), false);
    s2.start_editor("Create a video with music and export it");
    s2.nodes = vec![Node::new("b", "text", "Music track", "Sunrise")];
    assert!(s2.editor_end(&Allow).unwrap().is_none());
    assert!(s2.editor_note(false).contains("✓export"));

    // When length() returns None, export still succeeds if length was verified in the editor,
    // and still retries for missing length if length was not verified.
    let fresh = Found { path: "/tmp/nonexistent-openfall-export-check.mp4".into(), size: 500, changed: u64::MAX, ..Default::default() };
    let mut s3 = Session::new(Box::new(Exports { snap: Some(vec![]), later: vec![fresh.clone()] }), false);
    s3.start_editor("Create a 30-second video and export nonexistent-openfall-export-check.mp4");
    assert!(s3.editor_end(&Allow).unwrap().is_some());
    let note3 = s3.editor_note(false);
    assert!(note3.contains("✓export") && note3.contains("·length"), "{note3}");

    let mut s4 = Session::new(Box::new(Exports { snap: Some(vec![]), later: vec![fresh] }), false);
    s4.start_editor("Create a 30-second video and export nonexistent-openfall-export-check.mp4");
    s4.nodes = vec![Node::new("d", "text", "Duration", "00:30")];
    assert!(s4.editor_end(&Allow).unwrap().is_none());
}

#[test]
fn upload_sends_escape_twice_when_sheet_and_picker_stay_open() {
    struct FailPicker { home: std::path::PathBuf, layers_open: usize, escapes: Rc<RefCell<usize>> }
    impl Desktop for FailPicker {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Browser".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn home(&self) -> Option<std::path::PathBuf> { Some(self.home.clone()) }
        fn path_for_window(&mut self, _: &str, _: &std::collections::HashSet<String>, _: &dyn Gate) -> Result<()> {
            self.layers_open = 2; // Go-to-Folder sheet over NSOpenPanel
            Err("Picker failed".into())
        }
        fn read(&mut self) -> Result<Vec<Node>> {
            let mut all = vec![control("b", "button", "Upload File", "", 100.)];
            if self.layers_open > 0 { all.extend([control("c", "button", "Cancel", "", 300.), control("o", "button", "Open", "", 340.)]); }
            Ok(all)
        }
        fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
            match op {
                Op::Click if i == Some(0) => self.layers_open = 1,
                Op::Key(k) if k == "escape" => {
                    *self.escapes.borrow_mut() += 1;
                    self.layers_open = self.layers_open.saturating_sub(1);
                }
                _ => {}
            }
            Ok(())
        }
    }
    let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/esc-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("report.pdf"), "x").unwrap();
    let escapes = Rc::new(RefCell::new(0));
    let mut s = Session::new(Box::new(FailPicker { home: home.clone(), layers_open: 0, escapes: escapes.clone() }), false);
    s.user_request = "upload report.pdf".into();
    s.observe(None, &Allow).unwrap();
    let res = s.run(&Step::Fill { id: 1, text: "~/report.pdf".into() }, &Allow);
    std::fs::remove_dir_all(home).unwrap();
    assert!(res.is_err());
    assert_eq!(*escapes.borrow(), 2);
}

#[test]
fn editor_import_uses_only_the_named_asset() {
    let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/import-{}", std::process::id()));
    std::fs::create_dir(&home).unwrap();
    for f in ["Sunset.dat", "Other.dat"] { std::fs::write(home.join(f), "x").unwrap(); }
    let given = Rc::new(RefCell::new(vec![]));
    let mut s = Session::new(Box::new(Upload { button: "Import", home: home.clone(), open: false, given: given.clone() }), false);
    let request = "Create a poster with pictures and text and import Sunset.dat";
    s.user_request = request.into();
    s.observe(None, &Allow).unwrap();
    s.start_editor(request);
    let fill = |name: &str| Step::Fill { id: 2, text: format!("~/{name}") };
    assert!(s.run(&fill("Other.dat"), &Allow).is_err());
    assert!(given.borrow().is_empty());
    let result = s.run(&fill("Sunset.dat"), &Allow);
    std::fs::remove_dir_all(home).unwrap();
    assert_eq!(result.unwrap()["verified"], true);
    assert_eq!(given.borrow().len(), 1);
}

#[test]
fn long_task_turns() {
    use crate::providers::{Model, failure};
    use std::{cell::Cell, time::Duration};
    struct Clock(Cell<u64>, Cell<bool>);
    impl Gate for Clock {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Err("Unexpected consent".into()) }
        fn sleep(&self, d: Duration) -> Result<()> {
            if d.as_secs() >= 60 { self.0.set(self.0.get() + d.as_secs()); }
            Ok(())
        }
        fn added(&self) -> Vec<String> {
            if self.0.get() > 0 && !self.1.replace(true) { vec!["Use blue now".into()] } else { vec![] }
        }
    }
    #[derive(Default)]
    struct Counter { step: usize, limited: bool, context: String, counts: Vec<usize> }
    impl Model for Counter {
        fn label(&self) -> String { "counter".into() }
        fn fresh(&mut self) -> Result<bool> { self.context.clear(); Ok(true) }
        fn turn(&mut self, prompt: &str, _: &dyn Gate, emit: &mut dyn FnMut(&str) -> bool) -> Result<String> {
            if self.step == 250 && !self.limited {
                self.limited = true;
                failure::record(Some(failure::of("x", 429, "", "", Some(7200))));
                return Err("Busy".into());
            }
            self.context.push_str(prompt);
            self.step += 1;
            assert!(self.context.contains("never save"));
            if self.step > 252 { assert!(self.context.contains("Use blue now")); }
            if matches!(self.step, 10 | 500) {
                self.counts.push(self.context.split(|c: char| !c.is_alphanumeric()).filter(|s| !s.is_empty()).count()
                    + self.context.chars().filter(|c| !c.is_alphanumeric() && !c.is_whitespace()).count());
            }
            assert!(self.step <= 501);
            let color = if self.context.contains("Use blue now") { "blue" } else { "red" };
            let reply = if self.step == 501 { "done \"Finished\"\n".into() } else { format!("fill 1 \"{color} {}\"\n", self.step) };
            emit(&reply);
            self.context.push_str(&reply);
            Ok(reply)
        }
    }
    let mut session = Session::new(Box::<Notes>::default(), true);
    let clock = Clock(Cell::new(0), Cell::new(false));
    let mut model = Counter::default();
    let out = crate::agent::run(&mut session, &clock, "Count to 500 in the note in red, never save", &mut model).unwrap();
    assert!(out.ok && out.message.contains("500 steps verified"), "{}", out.message);
    assert_eq!(clock.0.get(), 7200);
    let n = model.counts;
    eprintln!("Context tokens at steps 10 and 500: {n:?}");
    assert!(n[0].abs_diff(n[1]) * 5 <= n[0]);
}

#[test]
fn a_slow_upload_needs_more_than_the_old_button_or_a_similar_file() {
    struct Form(usize);
    impl Desktop for Form {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Forms".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn home(&self) -> Option<std::path::PathBuf> { Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/form-{}", std::process::id()))) }
        fn read(&mut self) -> Result<Vec<Node>> {
            let mut nodes = vec![control("b", "button", "Upload portfolio", "", 50.)];
            if self.0 > 0 {
                self.0 += 1;
                nodes.push(control("f", "text", if self.0 < 4 { "portfolio-old.pdf" } else { "portfolio.pdf" }, "", 90.));
            }
            Ok(nodes)
        }
        fn upload_file(&mut self, _: usize, _: &std::path::Path) -> Result<bool> { self.0 = 1; Ok(true) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { panic!() }
    }
    let home = Form(0).home().unwrap();
    std::fs::create_dir(&home).unwrap();
    let path = home.join("portfolio.pdf");
    std::fs::write(&path, "sample").unwrap();
    let mut s = Session::new(Box::new(Form(0)), false);
    s.user_request = "upload portfolio.pdf".into();
    s.observe(None, &Allow).unwrap();
    let result = s.run(&Step::Fill { id: 1, text: "~/portfolio.pdf".into() }, &Allow);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(home).unwrap();
    assert_eq!(result.unwrap()["verified"], true);
    assert!(s.rows().join(" ").contains("portfolio.pdf"));
}

#[test]
fn a_save_sheet_replaced_after_folder_selection_takes_the_name() {
    struct Save(bool, String);
    impl Desktop for Save {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Studio".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn instance(&self) -> Result<Option<crate::platform::Identity>> {
            Ok(Some(crate::platform::Identity::new(1, 1, "Studio".into(), self.0.to_string())))
        }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![control("n", "textfield", "Save As", &self.1, 60.)]) }
        fn file_field(&self, _: usize, path: bool) -> bool { !path }
        fn rebind(&mut self) -> Result<()> { Ok(()) }
        fn save_folder(&mut self, _: &str, _: &dyn Gate) -> Result<bool> { self.0 = true; Ok(true) }
        fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
            if let Op::Fill(t) = op { assert_eq!(t, "drawing.pdf"); self.1 = t.clone(); }
            Ok(())
        }
    }
    let mut s = Session::new(Box::new(Save(false, String::new())), false);
    s.user_request = "save drawing.pdf".into();
    s.observe(None, &Allow).unwrap();
    let text = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").join("drawing.pdf").display().to_string();
    assert_eq!(s.run(&Step::Fill { id: 1, text }, &Allow).unwrap()["verified"], true);
}
