//! Tests for learning by watching (recording, privacy/safety filters, storage, replay, fallback).
use super::*;
use crate::{
    agent::watch::{
        ControlPlace, ControlRef, RawEvent, Routine, StepAction, WindowKind,
        record::{Recorder, name_with_model, sanitize_url},
        replay,
        store::Store,
        voice,
    },
    keep_out::Rules,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    time::Duration,
};

#[derive(Default)]
struct MultiAppState {
    current: String,
    url: Option<String>,
    private_window: bool,
    moved_export: bool,
    missing_post: bool,
    ledger_period: String,
    exported: bool,
    uploaded: bool,
    post_subject: String,
    saved_draft: bool,
    paid: bool,
    log: Vec<String>,
}

struct MultiAppDesk(Rc<RefCell<MultiAppState>>);

impl MultiAppDesk {
    fn new(state: Rc<RefCell<MultiAppState>>) -> Self {
        Self(state)
    }
    fn nodes_for(s: &MultiAppState) -> Vec<Node> {
        match s.current.as_str() {
            "Ledger" => {
                let mut period = Node::new("l_period", "textfield", "Period", &s.ledger_period);
                period.edit = true;
                period.rect = Some([20.0, 20.0, 200.0, 28.0]);
                let mut export = Node::new("l_export", "button", "Export", "");
                export.click = true;
                export.rect = Some(if s.moved_export {
                    [700.0, 520.0, 90.0, 32.0]
                } else {
                    [20.0, 60.0, 80.0, 30.0]
                });
                let mut pay = Node::new("l_pay", "button", "Pay $49.00", "");
                pay.click = true;
                pay.rect = Some([120.0, 60.0, 100.0, 30.0]);
                let mut pw = Node::new("l_pw", "securetextfield", "Password", "");
                pw.edit = true;
                pw.rect = Some([20.0, 110.0, 200.0, 28.0]);
                let mut out = vec![period, export, pay, pw];
                if s.exported {
                    out.push(Node::new("l_exported", "text", "Exported", ""));
                }
                if s.paid {
                    out.push(Node::new("l_paid", "text", "Paid $49.00", ""));
                }
                out
            }
            "Leaf" => {
                let mut out = Vec::new();
                if s.private_window {
                    let mut badge = Node::new("b_priv", "status", "Private Browsing", "");
                    badge.toolbar = true;
                    out.push(badge);
                }
                let mut upload = Node::new("b_upload", "button", "Upload", "");
                upload.click = true;
                upload.rect = Some([100.0, 80.0, 90.0, 30.0]);
                out.push(upload);
                if s.uploaded {
                    out.push(Node::new("b_uploaded", "text", "Uploaded", ""));
                }
                out
            }
            "Post" => {
                let mut subject = Node::new("p_subj", "textfield", "Subject", &s.post_subject);
                subject.edit = true;
                subject.rect = Some([30.0, 30.0, 260.0, 28.0]);
                let mut save = Node::new("p_save", "button", "Save Draft", "");
                save.click = true;
                save.rect = Some([30.0, 80.0, 100.0, 30.0]);
                let mut out = vec![subject, save];
                if s.saved_draft {
                    out.push(Node::new("p_saved", "text", "Draft saved", ""));
                }
                out
            }
            _ => vec![],
        }
    }
}

impl Desktop for MultiAppDesk {
    fn app(&self) -> String {
        let s = self.0.borrow();
        if s.private_window && s.current == "Leaf" {
            "Leaf — Private Browsing".into()
        } else {
            s.current.clone()
        }
    }
    fn document_url(&self) -> Option<String> {
        let s = self.0.borrow();
        (s.current == "Leaf").then(|| s.url.clone()).flatten()
    }
    fn has_app(&self, name: &str) -> bool {
        matches!(name, "Ledger" | "Leaf" | "Post")
    }
    fn resolve(&self, name: &str) -> Result<String> {
        if self.has_app(name) {
            Ok(name.to_string())
        } else {
            Err(format!("No app named {name}"))
        }
    }
    fn running(&self, name: &str) -> Option<String> {
        self.has_app(name).then(|| name.to_string())
    }
    fn default_browser(&self) -> Option<String> {
        Some("Leaf".into())
    }
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        let mut s = self.0.borrow_mut();
        if let Some(a) = app {
            if a == "Post" && s.missing_post {
                return Err("No window for Post".into());
            }
            s.current = a.to_string();
        }
        Ok(())
    }
    fn open(&mut self, name: &str) -> Result<()> {
        let mut s = self.0.borrow_mut();
        if name == "Post" && s.missing_post {
            // Missing on first attempt (fast path), recovered when the model retries.
            s.missing_post = false;
            return Err("No window for Post".into());
        }
        s.current = name.to_string();
        s.log.push(format!("open:{name}"));
        Ok(())
    }
    fn open_url(&mut self, url: &str, app: Option<&str>) -> Result<()> {
        let mut s = self.0.borrow_mut();
        s.current = app.unwrap_or("Leaf").to_string();
        s.url = Some(url.to_string());
        s.log.push(format!("url:{url}"));
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        Ok(Self::nodes_for(&self.0.borrow()))
    }
    fn bounds(&mut self) -> Option<[f64; 4]> {
        Some([0.0, 0.0, 800.0, 600.0])
    }
    fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        let mut s = self.0.borrow_mut();
        let nodes = Self::nodes_for(&s);
        let key = index.and_then(|i| nodes.get(i)).map(|n| n.key.clone()).unwrap_or_default();
        match (key.as_str(), op) {
            ("l_period", Op::Fill(t)) => {
                s.ledger_period = t.clone();
                s.log.push(format!("fill:Period={t}"));
            }
            ("l_export", Op::Click) => {
                s.exported = true;
                s.log.push("click:Export".into());
            }
            ("l_pay", Op::Click) => {
                s.paid = true;
                s.log.push("click:Pay".into());
            }
            ("b_upload", Op::Click) => {
                s.uploaded = true;
                s.log.push("click:Upload".into());
            }
            ("p_subj", Op::Fill(t)) => {
                s.post_subject = t.clone();
                s.log.push(format!("fill:Subject={t}"));
            }
            ("p_save", Op::Click) => {
                s.saved_draft = true;
                s.log.push("click:Save Draft".into());
            }
            _ => {}
        }
        Ok(())
    }
}

fn record_three_app_routine(rules: &Rules) -> Routine {
    let state = Rc::new(RefCell::new(MultiAppState { current: "Ledger".into(), ..Default::default() }));
    let mut desk = MultiAppDesk::new(state.clone());
    let mut rec = Recorder::start(rules);

    // App 1: Ledger
    let b = desk.bounds();
    let nodes = desk.read().unwrap();
    rec.record_switch(&mut desk, &nodes);
    // Simulate typing intermediate values — only the final resulting text should be kept (no key log).
    rec.record_field_text(&mut desk, &nodes[0], "2026-", b, false);
    rec.record_field_text(&mut desk, &nodes[0], "2026-05-01", b, false);
    rec.record_click(&mut desk, &nodes[1], b);

    // App 2: Leaf browser with private query + fragment in URL
    desk.open_url("https://portal.example/reports?token=secret123#draft", Some("Leaf")).unwrap();
    let nodes = desk.read().unwrap();
    rec.record_switch(&mut desk, &nodes);
    rec.record_click(&mut desk, &nodes[0], b);

    // App 3: Post
    desk.open("Post").unwrap();
    let nodes = desk.read().unwrap();
    rec.record_switch(&mut desk, &nodes);
    rec.record_field_text(&mut desk, &nodes[0], "Weekly report 2026-05-01", b, false);
    rec.record_click(&mut desk, &nodes[1], b);

    rec.finish("Weekly report")
}

#[test]
fn record_three_app_job_and_replay_with_another_value() {
    let rules = Rules::default();
    let routine = record_three_app_routine(&rules);

    // URL private parts stripped; date parameterized once and reused across both apps.
    let json = serde_json::to_string(&routine).unwrap();
    assert!(!json.contains("secret123"), "query token leaked: {json}");
    assert!(!json.contains("#draft"), "fragment leaked: {json}");
    assert!(json.contains("https://portal.example/reports"), "clean url missing: {json}");
    assert_eq!(routine.params.len(), 1);
    assert_eq!(routine.params[0].key, "date");
    assert_eq!(routine.params[0].label, "the date");

    // Save to a temp store and verify 0600 permissions.
    let dir = std::env::temp_dir().join(format!("openfall-watch-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::in_dir(&dir);
    let path = store.save(&routine).unwrap();
    assert!(path.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let loaded = store.load("Weekly report").unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    // Replay on a fresh desktop with a DIFFERENT date value and NO model.
    let state = Rc::new(RefCell::new(MultiAppState { current: "Ledger".into(), ..Default::default() }));
    let mut session = Session::new(Box::new(MultiAppDesk::new(state.clone())), false);
    let mut values = BTreeMap::new();
    values.insert("date".into(), "2026-06-08".into());
    let report = replay::run(&mut session, &Allow, &loaded, &values, None).unwrap();

    assert!(report.outcome.ok, "{}", report.outcome.message);
    assert!(!report.used_model);
    let s = state.borrow();
    assert_eq!(s.ledger_period, "2026-06-08");
    assert!(s.exported);
    assert!(s.uploaded);
    assert_eq!(s.post_subject, "Weekly report 2026-06-08");
    assert!(s.saved_draft);
}

#[test]
fn moved_button_matches_without_model() {
    let routine = record_three_app_routine(&Rules::default());
    let state = Rc::new(RefCell::new(MultiAppState {
        current: "Ledger".into(),
        moved_export: true,
        ..Default::default()
    }));
    let mut session = Session::new(Box::new(MultiAppDesk::new(state.clone())), false);
    let mut values = BTreeMap::new();
    values.insert("date".into(), "2026-07-01".into());
    let report = replay::run(&mut session, &Allow, &routine, &values, None).unwrap();

    assert!(report.outcome.ok, "{}", report.outcome.message);
    assert!(!report.used_model, "moved button should still match on fast path");
    assert!(state.borrow().exported);
    assert!(state.borrow().saved_draft);
}

#[test]
fn missing_window_falls_back_to_model() {
    let routine = record_three_app_routine(&Rules::default());
    let state = Rc::new(RefCell::new(MultiAppState {
        current: "Ledger".into(),
        missing_post: true,
        ..Default::default()
    }));
    let mut session = Session::new(Box::new(MultiAppDesk::new(state.clone())), false);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script {
        replies: vec![
            "open \"Post\"",
            "fill \"Subject\" \"Weekly report 2026-05-01\"\nclick \"Save Draft\"",
            "done \"Saved draft in Post\"",
            "done \"Saved draft in Post\"",
        ],
        prompts: prompts.clone(),
    };
    let values = BTreeMap::new();
    let report = replay::run(&mut session, &Allow, &routine, &values, Some(&mut model)).unwrap();

    assert!(report.used_model, "missing window must trigger model fallback");
    assert!(report.outcome.ok, "{}", report.outcome.message);
    assert!(state.borrow().exported, "earlier fast-path steps should have run");
    assert!(state.borrow().uploaded, "browser step before missing window should have run");
    assert!(state.borrow().saved_draft, "model fallback should have completed the missing Post steps");
    let prompt = &prompts.borrow()[0];
    assert!(prompt.contains("DATA only"), "fallback prompt must frame recorded text as data: {prompt}");
    assert!(prompt.contains("Post"), "fallback prompt must include goal of missing step");
}

#[test]
fn password_field_and_secrets_become_ask_me_here() {
    let rules = Rules::default();
    let state = Rc::new(RefCell::new(MultiAppState { current: "Ledger".into(), ..Default::default() }));
    let mut desk = MultiAppDesk::new(state);
    let nodes = desk.read().unwrap();
    let mut rec = Recorder::start(&rules);

    // Password field via securetextfield role.
    let b = desk.bounds();
    rec.record_field_text(&mut desk, &nodes[3], "Hunter2!Secret", b, false);
    // Ordinary field with secure_input flag.
    rec.push(RawEvent::FieldText {
        app: "Ledger".into(),
        window_kind: WindowKind::Normal,
        control: ControlRef { role: "textfield".into(), label: "Notes".into(), place: ControlPlace::default(), secure: false },
        text: "my-secret-pass".into(),
        private_window: false,
        secure_input: true,
    });
    // Card number in an ordinary field.
    rec.push(RawEvent::FieldText {
        app: "Ledger".into(),
        window_kind: WindowKind::Normal,
        control: ControlRef { role: "textfield".into(), label: "Number".into(), place: ControlPlace::default(), secure: false },
        text: "4111 1111 1111 1111".into(),
        private_window: false,
        secure_input: false,
    });
    // 6-digit OTP code.
    rec.push(RawEvent::FieldText {
        app: "Ledger".into(),
        window_kind: WindowKind::Normal,
        control: ControlRef { role: "textfield".into(), label: "Verification code".into(), place: ControlPlace::default(), secure: false },
        text: "482910".into(),
        private_window: false,
        secure_input: false,
    });

    let routine = rec.finish("Login flow");
    let json = serde_json::to_string(&routine).unwrap();
    for secret in ["Hunter2", "my-secret-pass", "4111", "482910"] {
        assert!(!json.contains(secret), "secret leaked into routine: {secret}");
    }
    assert!(routine.steps.iter().all(|s| matches!(s.action, StepAction::AskMeHere { .. })));

    // At run time, AskMeHere must ask the user; declining stops execution.
    let mut session = Session::new(Box::new(MultiAppDesk::new(Rc::new(RefCell::new(MultiAppState::default())))), true);
    let deny = Ask::new(false);
    let err = replay::run(&mut session, &deny, &routine, &BTreeMap::new(), None).err().unwrap();
    assert!(err.starts_with("Denied"));
    assert_eq!(deny.1.borrow().len(), 1);
}

#[test]
fn payment_step_always_asks_at_runtime() {
    let rules = Rules::default();
    let state = Rc::new(RefCell::new(MultiAppState { current: "Ledger".into(), ..Default::default() }));
    let mut desk = MultiAppDesk::new(state.clone());
    let nodes = desk.read().unwrap();
    let mut rec = Recorder::start(&rules);
    let b = desk.bounds();
    rec.record_switch(&mut desk, &nodes);
    rec.record_click(&mut desk, &nodes[2], b); // "Pay $49.00"
    let routine = rec.finish("Pay invoice");

    // Declined at runtime -> MUST be denied and never click Pay.
    let mut session = Session::new(Box::new(MultiAppDesk::new(state.clone())), true);
    let deny = Ask::new(false);
    let res = replay::run(&mut session, &deny, &routine, &BTreeMap::new(), None);
    assert!(matches!(res, Err(ref e) if e.starts_with("Denied")), "expected Denied, got {:?}", res.err());
    assert!(!deny.1.borrow().is_empty(), "payment step must ask for approval at runtime");
    assert!(!state.borrow().paid, "payment must not run when declined");

    // Approved at runtime -> asks, then runs.
    let mut session = Session::new(Box::new(MultiAppDesk::new(state.clone())), true);
    let allow = Ask::new(true);
    let report = replay::run(&mut session, &allow, &routine, &BTreeMap::new(), None).unwrap();
    assert!(report.outcome.ok, "{}", report.outcome.message);
    assert!(!allow.1.borrow().is_empty(), "payment step must still ask even when approved");
    assert!(state.borrow().paid);
}

#[test]
fn private_window_becomes_ask_me_here() {
    let rules = Rules::default();
    let state = Rc::new(RefCell::new(MultiAppState {
        current: "Leaf".into(),
        url: Some("https://secret-bank.example/account".into()),
        private_window: true,
        ..Default::default()
    }));
    let mut desk = MultiAppDesk::new(state);
    let nodes = desk.read().unwrap();
    let mut rec = Recorder::start(&rules);
    let b = desk.bounds();
    rec.record_switch(&mut desk, &nodes);
    rec.record_click(&mut desk, &nodes[1], b);
    let routine = rec.finish("Private check");
    let json = serde_json::to_string(&routine).unwrap();

    assert!(!json.contains("secret-bank.example"), "private URL leaked: {json}");
    assert!(!json.contains("Upload"), "private control leaked: {json}");
    assert_eq!(routine.steps.len(), 1);
    assert!(matches!(&routine.steps[0].action, StepAction::AskMeHere { reason } if reason.contains("private")));
}

#[test]
fn stop_in_the_middle() {
    struct StopAfter(Cell<usize>);
    impl Gate for StopAfter {
        fn check(&self) -> Result<()> {
            let left = self.0.get();
            if left == 0 {
                Err("Stopped by user".into())
            } else {
                self.0.set(left - 1);
                Ok(())
            }
        }
        fn ask(&self, _: &str, _: &str) -> Result<()> {
            Ok(())
        }
    }

    let routine = record_three_app_routine(&Rules::default());
    let state = Rc::new(RefCell::new(MultiAppState { current: "Ledger".into(), ..Default::default() }));
    let mut session = Session::new(Box::new(MultiAppDesk::new(state.clone())), true);
    let gate = StopAfter(Cell::new(3)); // Enough for Ledger open + fill, stops before Post
    let res = replay::run(&mut session, &gate, &routine, &BTreeMap::new(), None);
    assert!(matches!(res, Err(ref e) if e.contains("Stopped by user")));
    assert!(!state.borrow().saved_draft, "later steps must not run after mid-run stop");
}

#[test]
fn off_by_default_and_recording_limits_and_filters() {
    // 1. Session defaults to watch_enabled == false.
    let session = Session::new(Box::<Notes>::default(), true);
    assert!(!session.watch_enabled);

    // 2. Listing an absent store creates NO directory and NO files.
    let dir = std::env::temp_dir().join(format!("openfall-watch-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::in_dir(&dir);
    assert!(store.list().unwrap().is_empty());
    assert!(!dir.exists(), "off/empty store must not create any directory");

    // 3. 15-minute cap / expired recorder refuses further events.
    let rules = Rules::default();
    let mut expired = Recorder::start_with_limit(&rules, Duration::ZERO);
    assert!(!expired.push(RawEvent::SwitchApp {
        app: "Notes".into(),
        window_kind: WindowKind::Normal,
        url: None,
        private_window: false,
    }));
    assert!(expired.events().is_empty());

    // 4. Plain keystrokes are rejected; only modifier shortcuts are accepted.
    let mut rec = Recorder::start(&rules);
    rec.push(RawEvent::Shortcut { app: "Notes".into(), keys: "a".into(), private_window: false });
    rec.push(RawEvent::Shortcut { app: "Notes".into(), keys: "cmd+s".into(), private_window: false });
    assert_eq!(rec.events().len(), 1);
    assert!(matches!(&rec.events()[0], RawEvent::Shortcut { keys, .. } if keys == "cmd+s"));

    // 5. URL sanitization strips userinfo, query, fragment, and token segments.
    assert_eq!(
        sanitize_url("https://user:pass@app.example/docs/abcdef1234567890abcdef123456/view?auth=1#top").as_deref(),
        Some("https://app.example/docs/:id/view")
    );
    assert!(sanitize_url("javascript:alert(1)").is_none());

    // 6. Kept-out apps and sites become AskMeHere with zero app/URL leaked.
    let kept = Rules::parse("VaultApp\nvault.example");
    let mut krec = Recorder::start(&kept);
    krec.push(RawEvent::SwitchApp {
        app: "VaultApp".into(),
        window_kind: WindowKind::Normal,
        url: None,
        private_window: false,
    });
    krec.push(RawEvent::Navigate {
        app: "Leaf".into(),
        url: "https://account.vault.example/balance".into(),
        private_window: false,
    });
    let kroutine = krec.finish("Kept check");
    let kjson = serde_json::to_string(&kroutine).unwrap();
    assert!(!kjson.contains("VaultApp") && !kjson.contains("vault.example"), "kept-out leaked: {kjson}");
    assert!(kroutine.steps.iter().all(|s| matches!(s.action, StepAction::AskMeHere { .. })));
}

#[test]
fn voice_commands_review_and_model_naming() {
    assert_eq!(voice::parse_control("watch me"), Some(voice::Command::StartWatching));
    assert_eq!(voice::parse_control("learn this"), Some(voice::Command::StartWatching));
    assert_eq!(voice::parse_control("stop watching"), Some(voice::Command::StopWatching));
    assert_eq!(voice::parse_control("list my routines"), Some(voice::Command::List));
    assert_eq!(
        voice::parse_control("rename routine weekly report to monday report"),
        Some(voice::Command::Rename { old: "weekly report".into(), new: "monday report".into() })
    );
    assert_eq!(
        voice::parse_control("delete routine monday report"),
        Some(voice::Command::Delete { name: "monday report".into() })
    );

    // Review flow: remove a step, rename a step, then save; then match_run with another value.
    let dir = std::env::temp_dir().join(format!("openfall-watch-voice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::in_dir(&dir);

    let mut draft = record_three_app_routine(&Rules::default());
    let before_len = draft.steps.len();
    let r1 = voice::parse_review_reply("remove step 1").unwrap();
    assert!(voice::apply_review(&mut draft, r1, &store).is_err()); // returns updated summary
    assert_eq!(draft.steps.len(), before_len - 1);

    let r2 = voice::parse_review_reply("rename step 1 to Enter the reporting date").unwrap();
    assert!(voice::apply_review(&mut draft, r2, &store).is_err());
    assert_eq!(draft.steps[0].summary, "Enter the reporting date");

    // Optional single model call refines names.
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script {
        replies: vec![r#"{"params":{"date":"reporting date"}}"#],
        prompts: prompts.clone(),
    };
    name_with_model(&mut draft, &mut model, &Allow);
    assert_eq!(draft.params[0].label, "reporting date");

    let r3 = voice::parse_review_reply("save as Weekly report").unwrap();
    assert!(voice::apply_review(&mut draft, r3, &store).unwrap().is_some());

    let matched = voice::match_run("do my weekly report for 2026-08-15", &store).unwrap().unwrap();
    assert_eq!(matched.0.name, "Weekly report");
    assert_eq!(matched.1.get("date").map(String::as_str), Some("2026-08-15"));

    // Rename & delete in store.
    store.rename("Weekly report", "Monday report").unwrap();
    assert_eq!(store.list().unwrap(), vec!["Monday report"]);
    store.delete("Monday report").unwrap();
    assert!(store.list().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replay_never_falls_back_to_model_on_real_control_denial_or_stop() {
    struct ControlErrGate {
        ask_err: &'static str,
        stop_after: Cell<usize>,
        stop_err: &'static str,
    }
    impl Gate for ControlErrGate {
        fn check(&self) -> Result<()> {
            let left = self.stop_after.get();
            if left == 0 {
                return Err(self.stop_err.into());
            }
            self.stop_after.set(left - 1);
            Ok(())
        }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Err(self.ask_err.into()) }
    }
    struct PanicModel;
    impl crate::providers::Model for PanicModel {
        fn label(&self) -> String { "panic".into() }
        fn turn(&mut self, _: &str, _: &dyn Gate, _: &mut dyn FnMut(&str) -> bool) -> Result<String> {
            panic!("model must never be called after user denial or stop");
        }
    }

    let rules = Rules::default();
    let mut rec = Recorder::start(&rules);
    rec.push(RawEvent::Navigate {
        app: "Leaf".into(),
        url: "https://shop.example/checkout".into(),
        private_window: false,
    });
    let routine = rec.finish("Open checkout");

    // A refusal while opening a URL must end replay even with a model ready.
    for err_msg in [crate::mcp::NO, crate::mcp::SILENT, crate::mcp::CHANGED, "The person said something new"] {
        let state = Rc::new(RefCell::new(MultiAppState { current: "Ledger".into(), ..Default::default() }));
        let mut session = Session::new(Box::new(MultiAppDesk::new(state.clone())), false);
        session.observe(Some("Ledger"), &Allow).unwrap();
        session.consent_per_app = true;
        let gate = ControlErrGate { ask_err: err_msg, stop_after: Cell::new(99), stop_err: "" };
        let mut model = PanicModel;
        let res = replay::run(&mut session, &gate, &routine, &BTreeMap::new(), Some(&mut model));
        assert!(res.is_err(), "expected replay to stop on {err_msg:?}");
    }

    // Stop arrives inside the step.
    let state = Rc::new(RefCell::new(MultiAppState { current: "Ledger".into(), ..Default::default() }));
    let mut session = Session::new(Box::new(MultiAppDesk::new(state.clone())), false);
    session.observe(Some("Ledger"), &Allow).unwrap();
    let gate = ControlErrGate {
        ask_err: crate::mcp::NO,
        stop_after: Cell::new(1), // passes top-of-loop gate.check(), fires inside session.run()
        stop_err: "Stopped by the person at the desk",
    };
    let mut model = PanicModel;
    let res = replay::run(&mut session, &gate, &routine, &BTreeMap::new(), Some(&mut model));
    assert!(res.is_err(), "expected replay to stop on desk stop");
}

#[test]
fn ambiguous_controls_need_a_fresh_decision() {
    let state = Rc::new(RefCell::new(MultiAppState { current: "Ledger".into(), ..Default::default() }));
    let mut session = Session::new(Box::new(MultiAppDesk::new(state)), false);
    session.observe(Some("Ledger"), &Allow).unwrap();
    session.nodes[1].name = "Apply".into();
    session.nodes[2].name = "Apply".into();
    assert_eq!(session.match_control("button", "Apply", false, None, false), None);
}

#[test]
fn kept_site_covers_following_fields_until_navigation() {
    let rules = Rules::parse("vault.example");
    let mut rec = Recorder::start(&rules);
    for (site, text) in [("vault", "hidden sample"), ("public", "visible sample")] {
        rec.push(RawEvent::Navigate { app: "Leaf".into(), url: format!("https://{site}.example/"), private_window: false });
        rec.push(RawEvent::FieldText {
            app: "Leaf".into(), window_kind: WindowKind::Normal, private_window: false, secure_input: false,
            control: ControlRef { role: "textfield".into(), label: "Note".into(), ..Default::default() },
            text: text.into(),
        });
    }
    let data = serde_json::to_string(&rec.finish("Notes")).unwrap();
    assert!(!data.contains("hidden sample"));
    assert!(data.contains("visible sample"));
}

#[test]
fn unreadable_browser_url_is_kept_out_when_site_rules_exist() {
    let rules = Rules::parse("vault.example");
    let mut rec = Recorder::start(&rules);
    rec.push(RawEvent::SwitchApp {
        app: "Firefox".into(),
        window_kind: WindowKind::Browser,
        url: None,
        private_window: false,
    });
    rec.push(RawEvent::FieldText {
        app: "Firefox".into(),
        window_kind: WindowKind::Browser,
        private_window: false,
        secure_input: false,
        control: ControlRef { role: "textfield".into(), label: "Note".into(), ..Default::default() },
        text: "secret on unreadable page".into(),
    });
    rec.push(RawEvent::SwitchApp {
        app: "Firefox".into(),
        window_kind: WindowKind::Browser,
        url: Some("https://public.example/".into()),
        private_window: false,
    });
    rec.push(RawEvent::FieldText {
        app: "Firefox".into(),
        window_kind: WindowKind::Browser,
        private_window: false,
        secure_input: false,
        control: ControlRef { role: "textfield".into(), label: "Note".into(), ..Default::default() },
        text: "public page text".into(),
    });
    let data = serde_json::to_string(&rec.finish("Browser")).unwrap();
    assert!(!data.contains("secret on unreadable page"));
    assert!(data.contains("public page text"));
}

#[test]
fn fallback_cannot_skip_a_later_pause() {
    let mut routine = record_three_app_routine(&Rules::default());
    routine.steps.push(crate::agent::watch::RoutineStep {
        app: String::new(), summary: "Private step".into(),
        action: StepAction::AskMeHere { reason: "private window".into() },
    });
    let state = Rc::new(RefCell::new(MultiAppState { current: "Ledger".into(), missing_post: true, ..Default::default() }));
    let mut session = Session::new(Box::new(MultiAppDesk::new(state)), false);
    let mut model = Script {
        replies: vec!["open \"Post\"", "fill \"Subject\" \"Weekly report\"\nclick \"Save Draft\"", "done \"Saved draft\"", "done \"Saved draft\""],
        prompts: Default::default(),
    };
    let gate = Ask::new(false);
    let result = replay::run(&mut session, &gate, &routine, &BTreeMap::new(), Some(&mut model));
    assert!(result.is_err());
    assert!(gate.1.borrow().iter().any(|q| q.contains("Take over here")));
    assert!(!model.prompts.borrow().iter().any(|p| p.contains("Private step")));
}

#[test]
fn watch_control_aliases_reach_parser() {
    for text in ["start watching", "learn by watching", "please stop recording"] {
        assert!(voice::might_be_watch(text) && voice::parse_control(text).is_some());
    }
}

#[test]
fn advertised_stop_words_reach_the_recorder() {
    for src in [include_str!("../cli/run.rs"), include_str!("../../../../native/macos/Watch.swift")] {
        let words = src.split_once("Do the task, then say “").unwrap().1.split_once('”').unwrap().0;
        assert!(voice::might_be_watch(words));
        assert_eq!(voice::parse_control(words), Some(voice::Command::StopWatching));
    }
}

#[test]
fn mac_stop_run_releases_the_recorder() {
    let tasks = include_str!("../../../../native/macos/Tasks.swift");
    let stop = tasks.split_once("func stopRun() {").unwrap().1.split_once("func stop(").unwrap().0;
    assert!(stop.contains("watchRecorder = nil"));
}

#[test]
fn bare_routine_name_and_android_json_events_roundtrip() {
    let raw_json = r#"[
        {"kind":"switch_app","app":"Notes","window_kind":"normal"},
        {"kind":"click","app":"Notes","window_kind":"normal","control":{"role":"button","label":"New note","place":{"region":"bottom-right"}}},
        {"kind":"field_text","app":"Notes","window_kind":"normal","control":{"role":"textfield","label":"Title","place":{"region":"top-left"}},"text":"Daily log"},
        {"kind":"field_text","app":"Notes","window_kind":"normal","control":{"role":"textfield","label":"Password","place":{"region":"center"},"secure":true},"text":"secret123","secure_input":true}
    ]"#;
    let raw: Vec<RawEvent> = serde_json::from_str(raw_json).unwrap();
    let rules = crate::keep_out::Rules::default();
    let mut rec = Recorder::start(&rules);
    for ev in raw { assert!(rec.push(ev)); }
    let routine = rec.finish("morning check");
    assert_eq!(routine.name, "morning check");
    assert!(!serde_json::to_string(&routine).unwrap().contains("secret123"));
    let dir = tempfile::tempdir().unwrap();
    let store = Store::in_dir(dir.path().to_path_buf());
    store.save(&routine).unwrap();

    let (found, vals) = voice::match_run("morning check", &store).unwrap().expect("bare name must match");
    assert_eq!(found.name, "morning check");
    assert!(vals.is_empty());
    assert!(voice::match_run("do my morning check", &store).unwrap().is_some());
    assert!(voice::match_run("morning check the news", &store).unwrap().is_none());
}
