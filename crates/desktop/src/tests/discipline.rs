//! End-to-end tests for tool discipline, live status, honest end, negated stops,
//! bare continue, chat box guard, listening cues, and inner error suppression.
use super::*;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A made-up browser showing an online video editor tool, recording shell commands and clicks.
struct WebEditor {
    app: String,
    url: String,
    nodes: Vec<Node>,
    shell_runs: Rc<RefCell<Vec<String>>>,
    clicks: Rc<RefCell<Vec<String>>>,
    fail_clicks: bool,
}
impl WebEditor {
    fn new(fail_clicks: bool) -> (Self, Rc<RefCell<Vec<String>>>, Rc<RefCell<Vec<String>>>) {
        let shell_runs = Rc::new(RefCell::new(vec![]));
        let clicks = Rc::new(RefCell::new(vec![]));
        let mut music = Node::new("m", "button", "Add Music", "");
        music.click = true;
        let mut fx = Node::new("f", "button", "Add Effects", "");
        fx.click = true;
        let mut exp = Node::new("e", "button", "Export", "");
        exp.click = true;
        let desk = Self {
            app: "Chrome — ClipStudio Online Video Editor".into(),
            url: "https://clipstudio.example/project".into(),
            nodes: vec![music, fx, exp],
            shell_runs: shell_runs.clone(),
            clicks: clicks.clone(),
            fail_clicks,
        };
        (desk, shell_runs, clicks)
    }
}
impl Desktop for WebEditor {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { self.app.clone() }
    fn document_url(&self) -> Option<String> { Some(self.url.clone()) }
    fn home(&self) -> Option<std::path::PathBuf> { Some(std::env::temp_dir()) }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.nodes.clone()) }
    fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        if let (Some(i), Op::Click) = (index, op) {
            let name = self.nodes[i].name.clone();
            self.clicks.borrow_mut().push(name.clone());
            if self.fail_clicks { return Err("Control did not respond".into()); }
            self.nodes[i].name = format!("{name} (done)");
            let result = ["Music track added", "Effects applied", "Total duration 00:15"][i];
            self.nodes.push(Node::new(format!("result{i}"), "text", result, ""));
        }
        Ok(())
    }
    fn open(&mut self, app: &str) -> Result<()> { self.app = app.into(); Ok(()) }
    // Not the apps of the computer that runs the test.
    fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
    fn command_line(&mut self, job: &crate::engine::shell::Job, _: &dyn Fn() -> bool) -> Result<crate::platform::command::Ran> {
        self.shell_runs.borrow_mut().push(job.line.clone());
        Ok(crate::platform::command::Ran { out: b"ok".to_vec(), code: Some(0), ..Default::default() })
    }
}

#[test]
fn run_a_refuses_shell_workaround_while_opened_tool_is_in_front_and_shows_plain_status() {
    let (desk, shell_runs, clicks) = WebEditor::new(false);
    let log: Arc<Mutex<Vec<(Instant, Value)>>> = Default::default();
    let mut s = Session::new(Box::new(desk), false);
    s.show = crate::ui::show::Show::recorded(log.clone());
    // Step 1: prior request opened the online video editor tool.
    s.observe(None, &Allow).unwrap();
    s.opened_tool = Some("clipstudio.example".into());
    let mut h = std::mem::take(&mut s.history);
    h.remember(&s, "Open a free online video editor tool", &Ok(crate::agent::Outcome { message: "Opened clipstudio.example".into(), ok: true }));
    s.history = h;

    // Step 2: model tries to leave the editor and run a shell command; code refuses it.
    // Model then uses the editor's controls and finishes honestly.
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script {
        replies: vec![
            "run \"mkdir -p ~/Desktop/vid\"\n",
            "click 1\n", "click 2\n", "click 3\n",
            "done \"Created a 15-second video in clipstudio.example with music and effects (animations missing).\"",
        ],
        prompts: prompts.clone(),
    };
    let out = crate::agent::run(
        &mut s,
        &Allow,
        "create a 15-second video about a famous inventor with music, animations and effects",
        &mut model,
    ).unwrap();
    assert!(out.ok, "{}", out.message);
    assert!(shell_runs.borrow().is_empty(), "shell workaround must not run while tool is in front");
    assert_eq!(clicks.borrow().as_slice(), ["Add Music", "Add Effects", "Export"]);
    assert!(prompts.borrow()[1].contains("refused"), "model must be told why shell was refused: {}", prompts.borrow()[1]);

    // Item 2: island received generic plain step words, never raw element labels or a bare "Working…"
    let statuses: Vec<String> = log.lock().unwrap().iter()
        .filter(|(_, v)| v["ev"] == "status")
        .filter_map(|(_, v)| v["text"].as_str().map(String::from))
        .collect();
    assert!(statuses.iter().any(|t| t == "Clicking in Chrome"), "statuses: {statuses:?}");
    assert!(!statuses.iter().any(|t| t.contains("Add Music")), "raw element label must not leak to status: {statuses:?}");
    assert!(!statuses.iter().any(|t| t == "Working" || t == "Working…"), "bare Working must not appear: {statuses:?}");
}

#[test]
fn run_a_fallback_requires_tries_and_announcement_and_honest_end_names_missing() {
    let (desk, shell_runs, _) = WebEditor::new(true);
    let log: Arc<Mutex<Vec<(Instant, Value)>>> = Default::default();
    let mut s = Session::new(Box::new(desk), false);
    s.show = crate::ui::show::Show::recorded(log.clone());
    s.observe(None, &Allow).unwrap();
    s.opened_tool = Some("clipstudio.example".into());
    let mut h = std::mem::take(&mut s.history);
    h.remember(&s, "Open a free online video editor tool", &Ok(crate::agent::Outcome { message: "Opened".into(), ok: true }));
    s.history = h;

    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script {
        replies: vec![
            // Two real tries inside the tool fail:
            "click 1\n",
            "click 2\n",
            // Switching without announcing is refused:
            "run \"mkdir -p ~/Desktop/fallback\"\n",
            // Announcing first allows the fallback:
            "say \"ClipStudio controls are not responding, so I will build a draft in the background.\"\nrun \"mkdir -p ~/Desktop/fallback\"\n",
            // Dishonest done claiming success without mentioning missing tool/features is rejected once:
            "done \"Done! Your video is ready.\"",
            // Second dishonest done gets the honest missing note appended by code:
            "done \"Done! Your video is ready.\"",
        ],
        prompts: prompts.clone(),
    };
    let out = crate::agent::run(
        &mut s,
        &Allow,
        "create a 15-second video with music, animations and effects",
        &mut model,
    ).unwrap();
    assert_eq!(shell_runs.borrow().len(), 1, "shell runs only after 2 failed tries + announcement");
    assert!(prompts.borrow()[3].contains("Before leaving"), "must require say before switching: {}", prompts.borrow()[3]);
    assert!(prompts.borrow()[5].contains("Not confirmed yet"), "honest end must challenge first done: {}", prompts.borrow()[5]);
    assert!(out.message.contains("Missing or unconfirmed:"), "final message must name missing parts: {}", out.message);
    assert!(out.message.contains("clipstudio.example"), "must note not made in tool: {}", out.message);
    assert!(out.message.contains("music") && out.message.contains("effects"), "must name missing features: {}", out.message);
}

/// An app that takes time before its first window appears.
struct SlowApp {
    opened_at: Option<Instant>,
    ready_after: Duration,
    apps_opened: Rc<RefCell<Vec<String>>>,
}
impl Desktop for SlowApp {
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        if let Some(t) = self.opened_at {
            if t.elapsed() >= self.ready_after { return Ok(()); }
            return Err("No attached window".into());
        }
        if app.is_some() { return Err("No attached window".into()); }
        Err("No attached window".into())
    }
    fn app(&self) -> String { "MovieMaker".into() }
    fn has_app(&self, name: &str) -> bool { matches!(name, "MovieMaker" | "OtherApp") }
    fn resolve(&self, name: &str) -> Result<String> {
        if self.has_app(name) { Ok(name.into()) } else { Err(format!("No app {name}")) }
    }
    fn open(&mut self, name: &str) -> Result<()> {
        self.apps_opened.borrow_mut().push(name.into());
        if name == "MovieMaker" { self.opened_at = Some(Instant::now()); }
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        if self.opened_at.is_some_and(|t| t.elapsed() >= self.ready_after) {
            let mut b = Node::new("n", "button", "New Project", "");
            b.click = true;
            return Ok(vec![b]);
        }
        Err("The app has no open window".into())
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
}

#[test]
fn run_b_slow_app_gets_time_and_is_not_silently_swapped() {
    // Part 1: slow app that opens within startup_wait succeeds without swapping.
    let opened = Rc::new(RefCell::new(vec![]));
    let desk = SlowApp { opened_at: None, ready_after: Duration::from_millis(200), apps_opened: opened.clone() };
    let mut s = Session::new(Box::new(desk), false);
    s.startup_wait = Duration::from_millis(800);
    let res = s.run(&Step::Open { app: "MovieMaker".into() }, &Allow);
    assert!(res.is_ok(), "slow app should succeed within startup_wait: {res:?}");
    assert_eq!(opened.borrow().as_slice(), ["MovieMaker"]);

    // Part 2: if it still never shows a window, swapping to OtherApp without telling the person is refused.
    let opened2 = Rc::new(RefCell::new(vec![]));
    let desk2 = SlowApp { opened_at: None, ready_after: Duration::from_secs(60), apps_opened: opened2.clone() };
    let mut s2 = Session::new(Box::new(desk2), false);
    s2.startup_wait = Duration::from_millis(120);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script {
        replies: vec![
            "open \"MovieMaker\"\n",
            "open \"OtherApp\"\n",
            "say \"MovieMaker has no window yet, so I am switching to OtherApp.\"\nopen \"OtherApp\"\n",
            "done \"Created a 15-second video in OtherApp instead (MovieMaker had no window).\"",
            "done \"Created a 15-second video in OtherApp instead (MovieMaker had no window).\"",
        ],
        prompts: prompts.clone(),
    };
    let out = crate::agent::run(&mut s2, &Allow, "open MovieMaker and create a 15-second video", &mut model).unwrap();
    assert_eq!(opened2.borrow().as_slice(), ["MovieMaker", "OtherApp"], "OtherApp only opens after announcing");
    assert!(prompts.borrow()[2].contains("Before leaving"), "must require telling the person before swapping: {}", prompts.borrow()[2]);
    assert!(out.message.contains("MovieMaker"), "{}", out.message);
}

#[test]
fn item_2_status_question_answered_without_disturbing_task_and_stall_detected() {
    let _guard = STATUS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    struct LiveGate(RefCell<Vec<String>>);
    impl Gate for LiveGate {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
        fn added(&self) -> Vec<String> { std::mem::take(&mut *self.0.borrow_mut()) }
    }
    let log: Arc<Mutex<Vec<(Instant, Value)>>> = Default::default();
    let mut s = Session::new(Box::<Notes>::default(), true);
    s.show = crate::ui::show::Show::recorded(log.clone());
    crate::ui::show::set_live("Adding music");
    let gate = LiveGate(RefCell::new(vec!["What are you doing?".into(), "Are you stuck?".into()]));
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script {
        replies: vec!["click 2\n", "done \"Saved\""],
        prompts: prompts.clone(),
    };
    let out = crate::agent::run(&mut s, &gate, "save the note", &mut model).unwrap();
    assert!(out.ok);
    // Prompt was NOT disturbed by "What are you doing?" / "Are you stuck?"
    assert!(!prompts.borrow()[0].contains("What are you doing"), "{}", prompts.borrow()[0]);
    let said: Vec<String> = log.lock().unwrap().iter()
        .filter(|(_, v)| v["ev"] == "say")
        .filter_map(|(_, v)| v["text"].as_str().map(String::from))
        .collect();
    assert_eq!(said.len(), 2, "both status questions must be answered immediately: {said:?}");
    assert!(said[1].starts_with("Not stuck — "), "stuck answer missing: {said:?}");

    // Stall detection: after stall_after with no progress, nudges once, then ends cleanly.
    let log2: Arc<Mutex<Vec<(Instant, Value)>>> = Default::default();
    let mut s2 = Session::new(Box::<Notes>::default(), true);
    s2.show = crate::ui::show::Show::recorded(log2.clone());
    s2.stall_after = Duration::from_millis(40);
    struct SlowModel(usize);
    impl crate::providers::Model for SlowModel {
        fn label(&self) -> String { "slow".into() }
        fn turn(&mut self, _: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
            self.0 += 1;
            std::thread::sleep(Duration::from_millis(55));
            on_text("look\n");
            Ok("look\n".into())
        }
    }
    let out2 = crate::agent::run(&mut s2, &Allow, "do something", &mut SlowModel(0)).unwrap();
    assert!(!out2.ok && out2.message.contains("stuck"), "{}", out2.message);
    let said2: Vec<String> = log2.lock().unwrap().iter()
        .filter(|(_, v)| v["ev"] == "say")
        .filter_map(|(_, v)| v["text"].as_str().map(String::from))
        .collect();
    assert!(said2.iter().any(|m| m.contains("trying another way")), "must say it is trying another way: {said2:?}");
}

#[test]
fn item_4_negated_stop_never_cancels() {
    for phrase in ["Don't stop", "Don’t stop", "dont stop", "do not stop", "don't stop until it's done", "never stop"] {
        assert!(!crate::agent::stands::over(phrase), "stands::over: {phrase}");
        assert!(!crate::agent::guard::enough_of_it(phrase), "enough_of_it: {phrase}");
    }
}

/// A code editor with a "Run > Continue" menu and a chat box, recording any interaction.
struct CodeEditor {
    acted: Rc<RefCell<Vec<String>>>,
}
impl Desktop for CodeEditor {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "CodeEditor — main.rs".into() }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut chat = Node::new("c1", "textfield", "Chat with Assistant", "");
        chat.edit = true;
        chat.focused = true;
        Ok(vec![chat])
    }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
        self.acted.borrow_mut().push(format!("{op:?}"));
        Ok(())
    }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
}

#[test]
fn run_c_listen_continue_chat_guard_and_no_inner_error() {
    // 1. "Hey, so listen." with "No attached window" desktop -> "I'm listening.", no error, no model call.
    struct EmptyDesk;
    impl Desktop for EmptyDesk {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Err("No attached window".into()) }
        fn app(&self) -> String { String::new() }
        fn read(&mut self) -> Result<Vec<Node>> { Err("No attached window".into()) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Err("No attached window".into()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    }
    let mut s = Session::new(Box::new(EmptyDesk), false);
    let mut unused = Script { replies: vec![], prompts: Rc::new(RefCell::new(vec![])) };
    let out = crate::agent::run(&mut s, &Allow, "Hey, so listen.", &mut unused).unwrap();
    assert!(out.ok && out.message == "I'm listening.", "{}", out.message);
    assert!(crate::agent::no_window("No attached window"));
    assert!(!crate::agent::telling::plain_error("No attached window").contains("No attached window"));

    // 2. "Continue" with nothing unfinished -> asks in few words, never touches the code editor in front.
    let acted = Rc::new(RefCell::new(vec![]));
    let mut ed = Session::new(Box::new(CodeEditor { acted: acted.clone() }), false);
    ed.observe(None, &Allow).unwrap();
    let mut unused2 = Script { replies: vec![], prompts: Rc::new(RefCell::new(vec![])) };
    let out2 = crate::agent::run(&mut ed, &Allow, "Continue", &mut unused2).unwrap();
    assert!(out2.ok && out2.message.contains("continue"), "{}", out2.message);
    assert!(acted.borrow().is_empty(), "bare Continue must never click or type in front app: {:?}", acted.borrow());

    // 3. Chat box write guard: refuses typing into chat box when request did not ask to write there.
    ed.user_request = "open the build panel".into();
    let err = ed.run(&Step::Fill { id: 1, text: "Continue".into() }, &Allow).unwrap_err();
    assert!(err.contains("chat or message box"), "{err}");
    assert!(acted.borrow().is_empty());

    // 4. When the request DOES ask to write in chat, typing is allowed.
    ed.user_request = "write hello in the chat".into();
    let ok = ed.run(&Step::Fill { id: 1, text: "hello".into() }, &Allow);
    assert!(ok.is_ok(), "{ok:?}");

    // 5. "Continue" WITH an unfinished task of Openfall resumes that task.
    let mut s3 = Session::new(Box::<Notes>::default(), true);
    s3.observe(None, &Allow).unwrap();
    let mut h = std::mem::take(&mut s3.history);
    h.remember(&s3, "save the draft", &Ok(crate::agent::Outcome { message: "Stopped: no progress".into(), ok: false }));
    s3.history = h;
    let prompts3 = Rc::new(RefCell::new(vec![]));
    let mut model3 = Script { replies: vec!["click 2\n", "done \"Saved the draft\""], prompts: prompts3.clone() };
    let out3 = crate::agent::run(&mut s3, &Allow, "Continue", &mut model3).unwrap();
    assert!(out3.ok && prompts3.borrow()[0].contains("save the draft"), "{}", prompts3.borrow()[0]);
}

#[test]
fn review_1_unrelated_followups_and_explicit_switches_go_on_at_once() {
    let (desk, shell_runs, _) = WebEditor::new(false);
    let mut s = Session::new(Box::new(desk), false);
    s.observe(None, &Allow).unwrap();
    s.opened_tool = Some("clipstudio.example".into());
    let mut h = std::mem::take(&mut s.history);
    h.remember(&s, "Open a free online video editor tool", &Ok(crate::agent::Outcome { message: "Opened".into(), ok: true }));
    s.history = h;
    s.opened_tool = None;

    // Unrelated file search runs at once with no refusal.
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script {
        replies: vec!["run \"ls -t ~/Downloads | head -1\"\n", "done \"Found report.txt.\""],
        prompts: prompts.clone(),
    };
    let out = crate::agent::run(&mut s, &Allow, "find my newest file", &mut model).unwrap();
    assert!(out.ok, "{}", out.message);
    assert_eq!(shell_runs.borrow().len(), 1, "unrelated file search must run immediately");
    assert!(!prompts.borrow()[1].contains("refused"), "unrelated file search must not be refused: {}", prompts.borrow()[1]);

    // Unrelated short request ("open Settings") switches at once, does not inherit bound_tool, and gets no extra turn.
    let prompts2 = Rc::new(RefCell::new(vec![]));
    let mut model2 = Script {
        replies: vec!["open \"Settings\"\ndone \"Opened Settings.\""],
        prompts: prompts2.clone(),
    };
    let out2 = crate::agent::run(&mut s, &Allow, "open Settings", &mut model2).unwrap();
    assert!(out2.ok && !out2.message.contains("clipstudio.example"), "{}", out2.message);
    assert_eq!(prompts2.borrow().len(), 1, "open Settings must get no extra model turn");

    // Host/alias matching for explicit switches.
    assert!(crate::agent::guard::names_target("go to wikipedia", "https://en.wikipedia.org/wiki/Rust", true));
    assert!(crate::agent::guard::names_target("open chrome", "Google Chrome", false));
    assert!(crate::agent::guard::names_target("open the browser", "Google Chrome", false));
    assert!(!crate::agent::guard::belongs_in_tool("find my newest file", "clipstudio.example"));
    assert!(!crate::agent::guard::belongs_in_tool("write a script to rename files", "clipstudio.example"));
    assert!(!crate::agent::guard::belongs_in_tool("go to wikipedia", "clipstudio.example"));
    assert!(!crate::agent::guard::belongs_in_tool("open Settings", "clipstudio.example"));
    assert!(!crate::agent::guard::belongs_in_tool("draw a small house with a blue door in the paint website", "news.example"));
    assert!(!crate::agent::guard::belongs_in_tool("make a table with the numbers app", "news.example"));
    assert!(crate::agent::guard::belongs_in_tool("make a poster in this app", "clipstudio.example"));
    assert!(crate::agent::guard::belongs_in_tool("create a 15-second video", "clipstudio.example"));
    assert!(crate::agent::guard::belongs_in_tool("export it in clipstudio", "clipstudio.example"));
}

#[test]
fn review_3_stall_skips_requested_wait_and_resets_after_pause() {
    struct WaitModel(usize);
    impl crate::providers::Model for WaitModel {
        fn label(&self) -> String { "wait-model".into() }
        fn turn(&mut self, _: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
            self.0 += 1;
            std::thread::sleep(Duration::from_millis(35));
            let reply = if self.0 < 3 { "pause 20\n" } else { "done \"Finished waiting.\"" };
            on_text(reply);
            Ok(reply.into())
        }
    }
    let mut s = Session::new(Box::<Notes>::default(), true);
    s.stall_after = Duration::from_millis(25);
    let out = crate::agent::run(&mut s, &Allow, "wait 5 seconds then tell me", &mut WaitModel(0)).unwrap();
    assert!(out.ok && !out.message.contains("stuck"), "requested wait must not trigger stall stop: {}", out.message);
}

#[test]
fn review_4_chat_guard_allows_game_boxes_sidebar_fields_and_indirect_replies() {
    struct MixedWindow;
    impl Desktop for MixedWindow {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Browser — WordGame".into() }
        fn read(&mut self) -> Result<Vec<Node>> {
            let mut guess = Node::new("g", "textfield", "Type a guess", "");
            guess.edit = true;
            let mut title = Node::new("t", "textfield", "Document Title", "");
            title.edit = true;
            let mut chat = Node::new("c", "textfield", "Message", "");
            chat.edit = true;
            Ok(vec![guess, title, chat])
        }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    }
    let mut s = Session::new(Box::new(MixedWindow), false);
    s.observe(None, &Allow).unwrap();
    // "Type a guess" and "Document Title" are not chat boxes even with a "Message" sidebar present.
    s.user_request = "enter the word apple".into();
    assert!(s.run(&Step::Fill { id: 1, text: "apple".into() }, &Allow).is_ok());
    assert!(s.run(&Step::Fill { id: 2, text: "Notes".into() }, &Allow).is_ok());
    // "Message" box still blocks unrelated requests...
    s.user_request = "open the build panel".into();
    assert!(s.run(&Step::Fill { id: 3, text: "hi".into() }, &Allow).is_err());
    // ...but allows indirect and non-English replies.
    for req in ["thank him", "let him know", "Ana ko bolo main late hoon"] {
        assert!(crate::agent::guard::asks_to_write_in_chat(req), "must allow: {req}");
    }
}

#[test]
fn review_5_missing_from_result_accepts_done_text_and_shell_with_phrases() {
    assert!(crate::agent::guard::missing_from_result(
        "make a folder with my name",
        &["run mkdir ~/Desktop/Alex".into()],
        "Created the folder.",
        None,
        false,
    ).is_empty());
    assert!(crate::agent::guard::missing_from_result(
        "make a slide with a blue background",
        &["click 1".into()],
        "Made a slide with a blue background.",
        None,
        false,
    ).is_empty());
}

static STATUS_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn review_6_status_privacy_generic_verbs_reset_and_dedup() {
    let _guard = STATUS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    use crate::ui::show;
    // Generic verbs never leak raw element labels.
    let w = show::step_words(&Step::Click { id: 1, expect: None }, "Click “Secret Contact”", "Mail — Inbox");
    assert_eq!(w, "Clicking in Mail");
    assert!(!w.contains("Secret Contact"));
    assert_eq!(show::plain_step("Click “Secret Contact”"), "Clicking");

    // Privacy is shared with helper threads handed the flag, never leaked to unrelated threads.
    let flag = crate::agent::private_flag();
    crate::agent::private_mode(true);
    let helper = std::thread::spawn(move || {
        let _p = crate::agent::Privacy::share(flag);
        crate::agent::is_private()
    }).join().unwrap();
    let other = std::thread::spawn(crate::agent::is_private).join().unwrap();
    crate::agent::private_mode(false);
    assert!(helper, "privacy must be visible to helper threads of the same session");
    assert!(!other, "privacy must not leak to unrelated threads");

    // Show::end resets LIVE status.
    show::set_live("Old stale phase");
    let mut sh = show::Show::off();
    sh.end("Done.");
    let ans = show::answer_status("What are you doing?").unwrap();
    assert!(!ans.contains("Old stale phase"), "LIVE must reset on end: {ans}");

    // Consecutive identical bar lines are deduplicated.
    show::reset_live();
    assert_eq!(show::update_bar_line("Thinking").as_deref(), Some("Thinking"));
    assert_eq!(show::update_bar_line("Thinking"), None);
    assert_eq!(show::update_bar_line("Clicking").as_deref(), Some("Clicking"));
}
