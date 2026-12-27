//! Showing vs. acting, desktop surfaces, OCR/menu/toolbar targets, follow-ups, and fresh draw bounds.
use super::*;
use crate::agent;

fn desktop() -> Command {
    let mut c = Command::new();
    c.session.demo = true;
    c.session.show = Show::recorded(Default::default());
    c.session.spoken = true;
    c.session.approve = Approve::Risky;
    c
}

fn run_reply(c: &mut Command, said: &str, lines: &[&'static str]) -> (agent::Outcome, Vec<String>) {
    let asked = Arc::new(Mutex::new(vec![]));
    let model = Replies(asked.clone(), lines.to_vec());
    let warm = std::thread::spawn(move || Ok(Box::new(model) as Box<dyn crate::providers::Model + Send>));
    c.session.attach(None, &Allow).unwrap();
    let out = agent::with_history(&mut c.session, said, |s| route(s, &Allow, said, Some(warm), "stand-in", &[], None, false)).unwrap();
    let prompts = asked.lock().unwrap().clone();
    (out, prompts)
}

fn reply(c: &mut Command, said: &str, lines: &[&'static str]) -> Vec<String> {
    let (out, prompts) = run_reply(c, said, lines);
    assert!(out.ok, "{said}: {}", out.message);
    prompts
}

fn marks(c: &Command, want: &[&str]) {
    assert_eq!(c.did(), "");
    let ops = c.session.receipts.iter().rev().map(|r| {
        assert_eq!(r["outcome"], "verified");
        r["op"].as_str().unwrap()
    }).collect::<Vec<_>>();
    assert_eq!(ops, want);
}

#[test]
fn outside_the_attached_window_never_suggests_run_and_accepts_absence() {
    for (said, missing) in [
        ("Point at Calendar in the Dock", "Calendar"),
        ("Circle the trash can at the end of the Dock", "Trash"),
        ("Show me the battery icon in the menu bar", "Battery"),
        ("Put an arrow over the blue folder on my desktop", "folder"),
        ("Show me the close button on the window behind this one", "Close"),
        ("Show me the Bluetooth switch without changing it", "Bluetooth"),
    ] {
        let mut c = desktop();
        c.state.borrow_mut().open = vec!["Notes", "Calendar"];
        let (out, p) = run_reply(&mut c, said, &["done \"I don't see it on screen.\""]);
        for prompt in &p {
            assert!(!prompt.contains("Find it out with run"), "{said}: {prompt}");
            assert!(!prompt.contains(missing), "{said}: {prompt}");
        }
        assert_eq!(c.did(), "", "{said}");
        // Single-target local point returns honest absence without acting.
        assert!(!out.message.is_empty());
        marks(&c, &[]);
    }
}

#[test]
fn this_has_a_focused_field_but_no_pointer_position() {
    let mut c = desktop();
    let p = reply(&mut c, "What is this?", &["done \"A comment field.\""]);
    assert!(p[0].contains("\"Comment\" (editable,focused)") && !p[0].contains("pointer"), "{}", p[0]);
    marks(&c, &[]);
}

#[test]
fn an_id_can_be_indicated_without_using_it() {
    for (said, line, row, ops) in [
        ("Draw an arrow to Save labeled Finish", "draw arrow #2 \"Finish\"", "#2 button \"Save\"", &["draw"][..]),
        ("Point at Save", "point #2 \"Here\"\ndone \"Here\"", "#2 button \"Save\"", &["point"][..]),
        ("Show me the Pricing link", "point #6 \"Pricing\"\ndone \"Here\"", "#6 link \"Pricing\"", &["point"]),
        ("Circle the address bar", "draw circle #1", "#1 textfield \"Address\"", &["draw"]),
        ("Show me where I'm typing", "point #10 \"Comment\"\ndone \"Here\"", "#10 textfield \"Comment\"", &["point"]),
        ("Circle Save and box Play", "draw circle #2\ndraw box #3", "#3 button \"Play\"", &["draw","draw"]),
        ("Draw an arrow from Save to Play", "draw arrow #2 to #3", "#2 button \"Save\"", &["draw"]),
        ("Point to Save and then Play", "point #2\npoint #3\ndone \"Here\"", "#3 button \"Play\"", &["point","point"]),
        ("Point at the Sign in button, not the link", "point #5\ndone \"Here\"", "#5 button \"Sign in\"", &["point"]),
    ] {
        let mut c = desktop();
        c.session.show = crate::ui::show::Show::unseen();
        let p = reply(&mut c, said, &[line]);
        if !p.is_empty() {
            assert_eq!(p.len(), 1, "{said}");
            assert!(p[0].contains(row), "{said}: {}", p[0]);
        }
        marks(&c, ops);
    }
}

#[test]
fn show_numbers_needs_no_model() {
    let mut c = desktop();
    c.session.show = crate::ui::show::Show::unseen();
    assert!(reply(&mut c, "Show numbers", &[]).is_empty());
    marks(&c, &["numbers"]);
    assert_eq!(c.session.badges.as_ref().unwrap().1.len(), 7);
}

#[test]
fn the_toolbar_is_kept_for_showing_where_to_type_a_web_address() {
    let mut c = desktop();
    let p = reply(&mut c, "Show me where to type a web address", &["point #1\ndone \"Here\""]);
    assert!(p[0].contains("textfield \"Address\"") && p[0].contains("link \"Pricing\""), "{}", p[0]);
    marks(&c, &["point"]);
}

#[test]
fn pointing_and_coaching_rule_out_a_click() {
    for said in ["Just point to Save, don't click it", "Show me how to save this", "How do I save this? Show me"] {
        let mut c = desktop();
        let _ = run_reply(&mut c, said, &["click #2\ndone \"Saved\"", "point #2\ndone \"Here\""]);
        assert_eq!(c.did(), "", "{said}");
    }
}

#[test]
fn a_notice_is_not_dismissed_before_pointing() {
    for said in ["Point to Reject all without clicking", "Point to Reject all on the cookie notice"] {
        let mut c = desktop();
        c.state.borrow_mut().says = "We use cookies to improve your experience.";
        c.state.borrow_mut().has = vec!["Reject all", "Accept all"];
        let p = reply(&mut c, said, &["point \"Reject all\"\ndone \"Here\""]);
        assert_eq!(c.did(), "", "{said}");
        assert!(p.iter().all(|t| !t.contains("sent away")), "{said}");
        assert_eq!(c.session.receipts[0]["op"], "point");
        assert_eq!(c.session.receipts[0]["outcome"], "verified");
    }
}

#[test]
fn forbids_acting_prevents_opening_app_while_in_app_still_opens() {
    let mut c = desktop();
    let _ = run_reply(&mut c, "Show me the Notes app, don't open it", &["done \"I don't see Notes here.\""]);
    assert_eq!(c.did(), "");

    let mut c = desktop();
    let _ = reply(&mut c, "In the Notes app show me the Save button", &["point \"Save\"\ndone \"Here\""]);
    assert_eq!(c.did(), "app Notes");
    assert_eq!(c.session.receipts[0]["op"], "point");
}

#[test]
fn an_alternative_hearing_stops_conflicting_shortcuts() {
    let mut c = desktop();
    c.session.hearings = vec!["Point at Save".into()];
    assert!(reply(&mut c, "Point at safe", &[]).is_empty());
    marks(&c, &["point"]);
    let mut c = desktop();
    c.session.hearings = vec!["Point at Save".into()];
    let p = reply(&mut c, "Point at Play", &["point #2\ndone \"Here\""]);
    assert!(p[0].contains("also heard as \"Point at Save\""), "{}", p[0]);
    marks(&c, &["point"]);
    for (said, other) in [("Click Save", "Show me where to click Save"), ("Open Notes", "Show me where to open Notes")] {
        let mut c = desktop();
        c.session.hearings = vec![other.into()];
        let p = reply(&mut c, said, &["point #2\ndone \"Here\"", "done \"Not acting because it may be a show request.\""]);
        assert!(!p.is_empty(), "{said}");
        assert_eq!(c.did(), "", "{said}");
    }
}

#[test]
fn plain_actions_still_run() {
    for (said, sent) in [("Open Notes", "app Notes".into()), ("Click Save", "click Save".into()), ("Find pricing on this page", format!("{}, type pricing", cmd("f")))] {
        let mut c = desktop();
        assert!(reply(&mut c, said, &[]).is_empty());
        assert_eq!(c.did(), sent);
    }
}

#[test]
fn a_point_does_not_count_as_a_click_for_an_ambiguous_label() {
    let mut c = desktop();
    let p = reply(&mut c, "Click Sign in", &["point #5\ndone \"Here\"", "click #5\ndone \"Signed in\""]);
    assert_eq!(p.len(), 2);
    assert!(p[1].contains("pointing does not"), "{}", p[1]);
    assert_eq!(c.did(), "click Sign in");
}

#[test]
fn missing_and_unplaced_targets_are_different() {
    let mut s = notes();
    s.user_request = "Point to Delete note".into();
    assert!(s.rows().iter().any(|r| r.contains("#3 button \"Delete note\"")));
    for (line, why) in [("point #3", "no screen bounds"), ("draw circle #3", "no screen position"), ("point #99", "no longer on screen")] {
        let e = agent::run_local(&mut s, &Allow, &[line.into()]).err().unwrap();
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn seen_rows_can_be_pointed_at_and_circled() {
    let mut s = super::super::sight::painted_page();
    s.show = Show::recorded(Default::default());
    let id = s.find("ADD Potato fry", |n| n.click).unwrap();
    assert!(s.seen_rows().iter().any(|r| r.starts_with(&format!("#{id} seen"))));
    for (said, op) in [("Point to Add beside potato fry", "point"), ("Circle Add beside potato fry", "draw circle")] {
        s.user_request = said.into();
        let out = agent::run_local(&mut s, &Allow, &[format!("{op} #{id}")]).unwrap();
        assert!(out.ok, "{said}: {}", out.message);
    }
}

#[test]
fn a_closed_menu_for_showing_does_not_suggest_running_it() {
    let said = "Show me where Export as PDF is in the menu";
    let mut s = super::super::menus::picture(said);
    let hint = s.commands_for(said).unwrap();
    assert!(hint.contains("File > Export as PDF") && !hint.contains("runs one at once") && hint.contains("Do not run"), "{hint}");
}

#[test]
fn history_remembers_last_marked_target_in_memory() {
    for said in ["And the one next to it", "Show me that again"] {
        let mut c = desktop();
        reply(&mut c, "Point at Save", &["point #2\ndone \"Here\""]);
        let mut next = desktop();
        next.session.history = std::mem::take(&mut c.session.history);
        let again = said.contains("again");
        let p = reply(&mut next, said, &[if again { "point #2\ndone \"Here\"" } else { "done \"I see Save.\"" }]);
        let before = p[0].split("Request:").next().unwrap();
        assert!(before.contains("Point at Save") && before.contains("last_marked") && before.contains("#2"), "{before}");
        marks(&next, if again { &["point"] } else { &[] });
    }
}

#[test]
fn resetting_history_does_not_bring_a_mark_back() {
    let mut c = desktop();
    reply(&mut c, "Point at Save", &[]);
    agent::with_history(&mut c.session, "reset", |_| unreachable!()).unwrap();
    reply(&mut c, "Click Save", &[]);
    assert!(!c.session.history.context().contains("last_marked"));
}

#[test]
fn a_second_done_cannot_claim_a_point_that_never_happened() {
    let mut c = desktop();
    let (out, p) = run_reply(&mut c, "Point out the Share button and tell me what it does", &["done \"Pointed at it\"", "done \"Pointed at it\""]);
    assert!(!out.ok, "false done without mark must fail: {}", out.message);
    assert!(p.len() == 2 && p[1].contains("nothing was marked"), "{p:?}");
    marks(&c, &[]);
}

#[test]
fn admitting_the_button_is_missing_is_accepted_without_navigation() {
    let mut c = desktop();
    let p = reply(&mut c, "Point out the Share button and tell me what it does", &["done \"I don't see Share on this page.\""]);
    assert_eq!(p.len(), 1, "{p:?}");
    marks(&c, &[]);
}

#[test]
fn a_draw_alone_is_accepted_for_point_out_and_where_is() {
    for said in ["Point out the Search box and explain it", "Where is Save and what does it do?"] {
        let mut c = desktop();
        let line = if said.contains("Search") { "draw arrow #9" } else { "draw arrow #2" };
        let p = reply(&mut c, said, &[line]);
        assert_eq!(p.len(), 1, "{said}: {p:?}");
        marks(&c, &["draw"]);
    }
}

#[test]
fn draw_rechecks_bounds_after_scroll() {
    let mut c = desktop();
    let s = &mut c.session;
    s.user_request = "Draw a box around Search".into();
    s.observe(None, &Allow).unwrap();
    let id = s.find("Search", |n| n.edit).unwrap();
    c.state.borrow_mut().down = true;
    let draw = agent::commands(&[format!("draw box #{id}")]).unwrap()[0].step(&|_,_| unreachable!()).unwrap();
    let e = s.run(&draw, &Allow).unwrap_err();
    assert!(e.contains("no longer on screen"), "{e}");
    assert_eq!(c.did(), "");
}

#[test]
fn how_to_show_me_accepts_guide_mode_without_clicking() {
    struct Person(Rc<RefCell<State>>);
    impl Gate for Person {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { panic!() }
        fn sleep(&self, _: Duration) -> Result<()> {
            assert!(self.0.borrow().says.is_empty());
            self.0.borrow_mut().says = "Saved";
            Ok(())
        }
    }
    let mut c = desktop();
    let said = "How do I save this? Show me";
    assert!(agent::guard::wants_preview(said));
    c.session.user_request = said.into();
    let mut model = Script { replies: vec!["mode guide\nclick #2\ndone \"Here\"", "done \"Here\""], prompts: Default::default() };
    let out = agent::run(&mut c.session, &Person(c.state.clone()), said, &mut model).unwrap();
    assert!(out.ok && c.session.mode == Mode::Run);
    assert_eq!(c.state.borrow().says, "Saved");
    assert_eq!(c.did(), "");
}

#[test]
fn when_guide_is_accepted_a_click_waits_for_the_person() {
    struct Person(Rc<RefCell<State>>);
    impl Gate for Person {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { panic!() }
        fn sleep(&self, _: Duration) -> Result<()> {
            assert!(self.0.borrow().says.is_empty());
            self.0.borrow_mut().says = "Saved";
            Ok(())
        }
    }
    let mut c = desktop();
    let said = "Show me how to save this";
    c.session.user_request = said.into();
    let mut model = Script { replies: vec!["mode guide\nclick #2\ndone \"Here\"", "done \"Here\""], prompts: Default::default() };
    let out = agent::run(&mut c.session, &Person(c.state.clone()), said, &mut model).unwrap();
    assert!(out.ok && c.session.mode == Mode::Run);
    assert_eq!(c.state.borrow().says, "Saved");
    assert_eq!(c.did(), "");
}

#[test]
fn a_screen_question_does_not_bypass_the_screen() {
    let mut c = desktop();
    let p = reply(&mut c, "Which one up top is Wi-Fi?", &["done \"I don't see Wi-Fi here.\""]);
    assert!(!p[0].contains("nothing from the screen") && p[0].contains("button \"Save\""), "{}", p[0]);
    marks(&c, &[]);
}

#[test]
fn desktop_landmarks_can_be_marked_with_no_app_window_open() {
    struct DesktopOnly;
    impl Desktop for DesktopOnly {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Err("No app window to work in. Open an app first.".into()) }
        fn app(&self) -> String { String::new() }
        fn read(&mut self) -> Result<Vec<Node>> { Err("No app window".into()) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { panic!("acted") }
        fn open(&mut self, _: &str) -> Result<()> { panic!("opened") }
        fn landmarks(&self, area: Area) -> Result<Vec<Node>> {
            Ok(match area {
                Area::Desktop => vec![Node { rect: Some([80., 80., 64., 64.]), ..Node::new("", "icon", "Blue Folder", "") }],
                _ => vec![],
            })
        }
    }
    let mut s = Session::new(Box::new(DesktopOnly), true);
    s.show = Show::recorded(Default::default());
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["point #1\ndone \"Here\""], prompts: prompts.clone() };
    let out = agent::run(&mut s, &Allow, "Point to the desktop icons", &mut model).unwrap();
    assert!(out.ok, "{}", out.message);
    assert!(prompts.borrow()[0].contains("Blue Folder") && prompts.borrow()[0].contains("(Desktop)"), "{}", prompts.borrow()[0]);
}

#[test]
fn a_point_is_not_accepted_for_other_actions_left_to_the_model() {
    for (said, line, act) in [
        ("Open the Pricing link", "point #6\ndone \"Here\"", "click #6\ndone \"Opened\""),
        ("Find blue shirts", "point #7\ndone \"Here\"", "fill #9 \"blue shirts\"\nkey enter\ndone \"Searched\""),
    ] {
        let mut c = desktop();
        let p = reply(&mut c, said, &[line, act]);
        assert!(p.len() >= 2, "{said}");
        assert!(p[1].contains("pointing does not"), "{said}: {}", p[1]);
    }
}

#[test]
fn showing_a_file_or_content_still_opens_or_acts() {
    let mut c = Command::new();
    let said = "Show me the latest screenshot";
    c.session.attach(None, &Allow).unwrap();
    let lines = agent::sure(&mut c.session, &Allow, said).unwrap();
    assert_eq!(lines[0].step(&|_,_| unreachable!()).unwrap(), Step::Open { app: "the latest screenshot".into() });
    assert_eq!(c.did(), "");
    for content in ["Show me the latest screenshot", "Show me my downloads", "Show me flights to Delhi"] {
        assert!(!agent::guard::show_only(content), "{content}");
    }
}

#[test]
fn a_visible_setting_can_be_indicated_without_toggling_it() {
    let mut c = desktop();
    c.state.borrow_mut().app = "Settings".into();
    c.state.borrow_mut().has = vec!["Bluetooth"];
    let p = reply(&mut c, "Point at Bluetooth", &["point \"Bluetooth\"\ndone \"Here\""]);
    if !p.is_empty() { assert!(p[0].contains("button \"Bluetooth\"")); }
    marks(&c, &["point"]);
}

#[test]
fn a_window_picture_has_pixels_but_draw_takes_percentages() {
    let state = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&state);
    s.user_request = "Circle the middle of the game window".into();
    s.run(&Step::Look, &Allow).unwrap();
    assert_eq!(s.take_image().unwrap().size, (400, 200));
    let parse = |line: &str| agent::commands(&[line.into()]).unwrap()[0].step(&|_,_| unreachable!());
    assert!(parse("draw circle 200,100").is_err());
    assert!(matches!(parse("draw circle 50,50"), Ok(Step::Draw { a: Some(Anchor::Pct(50., 50.)), .. })));
    assert!(state.borrow().clicks.is_empty());
}

#[test]
fn pointing_does_not_take_over_content_or_drawing_requests() {
    for said in ["Show me a bar chart", "Which one is cheapest?", "Where is Delhi?", "Draw a cat",
        "Draw a line with the brush", "Draw a circle on the canvas", "Open Notes and show me Save"] {
        assert!(!agent::guard::show_only(said), "{said}");
    }
    let mut c = desktop();
    let p = reply(&mut c, "Open Notes and show me the Save button", &[]);
    assert!(p.is_empty());
    assert_eq!(c.did(), "app Notes");
    assert_eq!(c.session.receipts[0]["op"], "point");
}

#[test]
fn pointing_blocks_gestures_and_conflicting_hearings() {
    for said in ["Right click Save; don’t actually click it", "Double-click Save — just point",
        "Turn on Grid without toggling it", "In this window, point at Save", "Show me Save without launching it"] {
        assert!(agent::guard::show_only(said), "{said}");
        let mut c = desktop();
        assert!(agent::sure(&mut c.session, &Allow, said).is_err());
    }
    let mut c = desktop();
    c.session.hearings = vec!["Point at Save".into()];
    run_reply(&mut c, "Right click Save", &["right_click #2", "point #2\ndone \"Here\""]);
    assert_eq!(c.did(), "");
}

#[test]
fn no_overlay_means_no_verified_model_mark() {
    let mut c = desktop();
    c.session.attach(None, &Allow).unwrap();
    c.session.user_request = "Point to Save".into();
    c.session.show = Show::off();
    for line in ["point #2", "draw circle #2"] {
        let step = crate::engine::lines::parse(line).unwrap().unwrap().step(&|_,_| unreachable!()).unwrap();
        assert!(c.session.run(&step, &Allow).unwrap_err().contains("mark"));
        assert!(c.session.last_mark.is_none());
    }
}

#[test]
fn model_only_pointing_blocks_actions_even_on_a_canvas() {
    let mut c = desktop();
    c.state.borrow_mut().app = "Canvas".into();
    let mut model = Script { replies: vec!["click #2", "draw circle #2\ndone \"Here\"", "done \"Here\""], prompts: Default::default() };
    let out = agent::plan(&mut c.session, &Allow, "Draw a circle around Save and explain it", &mut model, &mut Default::default()).unwrap();
    assert!(out.ok);
    marks(&c, &["draw"]);
    c.session.user_request = "Open Notes\nPoint at Save and explain it".into();
    assert!(c.session.run(&Step::Web { what: "help".into() }, &Allow).unwrap_err().starts_with("Blocked"));
}

#[test]
fn ten_small_requests() {
    for (said, other) in [
        ("Open Notes", ""), ("Click Save", ""), ("Click Play", ""), ("scroll down", ""), ("scroll up", ""),
        ("Find pricing on this page", ""), ("Point at Save", ""), ("Point at Play", ""),
        ("What is 6 plus 7?", ""), ("Scroll down", "scroll down"),
    ] {
        let mut c = desktop();
        if !other.is_empty() { c.session.hearings.push(other.into()); }
        let start = std::time::Instant::now();
        let (out, calls) = run_reply(&mut c, said, &["done \"Fallback\""]);
        println!("BENCH {said} {} {}", calls.len(), start.elapsed().as_micros());
        assert!(calls.is_empty() && out.ok, "{said}");
        if !other.is_empty() { assert!(c.did().starts_with("scroll ")); }
    }
}

#[test]
fn unclear_first_hearing_cannot_authorize_a_shortcut() {
    for (said, other) in [("scroll dawn", "scroll down"), ("unclear phrase", "what's on my clipboard?")] {
        let mut c = desktop();
        c.session.hearings.push(other.into());
        let (out, calls) = run_reply(&mut c, said, &["done \"No change\""]);
        assert!(!calls.is_empty() && c.did().is_empty() && !out.message.contains("fixture plum"), "{said}");
    }
}

#[test]
fn facts_stay_out_of_history_and_obey_conflicts() {
    for (said, expected) in [("what's on my clipboard?", "Clipboard"), ("battery level", "Battery"),
        ("free disk space", "Disk"), ("which app uses the most memory?", "Memory")] {
        let mut c = Command::new();
        c.session.hearings = vec![said.into()];
        let (out, calls) = run_reply(&mut c, said, &[]);
        assert!(c.session.began.is_none());
        assert!(calls.is_empty() && out.message.ends_with(expected), "{said}");
        assert!(!serde_json::to_string(&c.session.history).unwrap().contains("fixture plum"));
    }
    let mut c = Command::new();
    c.session.hearings = vec!["battery level".into()];
    assert!(!reply(&mut c, "open Notes", &["done \"No change\""]).is_empty());
    assert!(c.did().is_empty());
}
