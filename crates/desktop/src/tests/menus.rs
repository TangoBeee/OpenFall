//! The app's own menu commands, chosen by name.
use super::*;

/// A picture viewer: "Export as PDF…" opens a window of its own, "Show Toolbar" only gets a tick, and
/// "Rotate Left" turns the picture. What its menus say is as old as the last time they were read.
#[derive(Default)]
struct Viewer { terminal: bool, revealed: Vec<String>, evidence: bool, asked: bool, sheet: bool, turned: usize, bar: bool, undo: &'static str, log: Vec<String>, known: Vec<Command> }
struct App(Rc<RefCell<Viewer>>);
fn command(way: &str, keys: &str) -> Command {
    Command { path: way.trim_start_matches('-').split(" > ").map(Into::into).collect(), keys: keys.into(), enabled: !way.starts_with('-'), ..Default::default() }
}
impl App {
    fn menus(&self) -> Vec<Command> {
        let v = self.0.borrow();
        let mut bar = command("View > Show Toolbar", "");
        bar.on = v.bar;
        vec![command("File > Close", ""), command("File > Exit", ""), command("File > Quit", ""), command("Edit > Paste", ""), command("File > Salir", "alt+f4"), command("Tools > Layout > Align Edges", ""), command("File > Export as PDF…", ""), command("File > Close Window", "cmd+w"), command(&format!("Edit > {}", v.undo), "cmd+z"), command("Edit > Copy", "cmd+c"),
            command("Edit > Delete Picture", "cmd+backspace"), bar, command("Tools > Rotate Left", "cmd+l"), command("-Tools > Crop", "cmd+k"), command("Viewer > Quit Viewer", "cmd+q"), command("Viewer > Empty Bin…", "cmd+shift+backspace")]
    }
}
impl Desktop for App {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { if self.0.borrow().terminal { "Terminal".into() } else { "Viewer — cat.png".into() } }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> { self.0.borrow_mut().log.push(format!("{op:?}")); Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let v = self.0.borrow();
        let mut all = vec![Node::new("p", "image", &format!("cat, turned {} times", v.turned), "")];
        all[0].rect = Some([20., 30., 100., 100.]);
        if v.sheet { all.push(Node::new("s", "text", "Export as:", "")); }
        Ok(all)
    }
    fn pointer_position(&self) -> Option<(f64, f64)> { Some((30., 40.)) }
    fn reveal_command(&mut self, path: &[String]) -> Option<[f64; 4]> {
        self.0.borrow_mut().revealed = path.to_vec();
        Some([20., 30., 150., 24.])
    }
    fn evidence(&self, copy: bool) -> crate::engine::session::Evidence {
        let v = self.0.borrow();
        if !v.evidence { return Default::default(); }
        crate::engine::session::Evidence { count: copy.then_some(v.log.len() as isize), window: Some(7), edited: (!copy).then_some(v.log.is_empty()), ..Default::default() }
    }
    fn commands(&mut self, fresh: bool) -> Option<Vec<Command>> {
        if fresh || !self.0.borrow().asked { let now = self.menus(); let mut v = self.0.borrow_mut(); (v.known, v.asked) = (now, true); }
        Some(self.0.borrow().known.clone())
    }
    fn command(&mut self, path: &[String]) -> Result<bool> {
        let now = self.menus();
        let it = now.iter().find(|c| c.path == path).ok_or("That command is not in the menus any more")?;
        if !it.enabled { return Ok(false); }
        let mut v = self.0.borrow_mut();
        v.log.push(path.join(" > "));
        match path[1].as_str() { "Export as PDF…" => v.sheet = true, "Show Toolbar" => v.bar = !v.bar, "Rotate Left" => v.turned += 1, _ => {} }
        Ok(true)
    }
}
fn viewer(request: &str) -> (Session, Rc<RefCell<Viewer>>) {
    let app = Rc::new(RefCell::new(Viewer { undo: "Undo Rotate", ..Default::default() }));
    let mut s = Session::new(Box::new(App(app.clone())), false);
    s.show = Show::recorded(Default::default());
    s.demo = true;
    s.user_request = request.into();
    s.observe(None, &Allow).unwrap();
    (s, app)
}
pub(super) fn picture(request: &str) -> Session { viewer(request).0 }
fn menu(name: &str) -> Step { Step::Menu { id: None, name: name.into() } }

#[test]
fn a_menu_command_is_one_step_and_its_effect_is_seen() {
    let (mut s, app) = viewer("export the picture");
    let v = s.run(&menu("export as pdf"), &Allow).unwrap();
    assert!(v["verified"] == true && v["changes"]["added"][0].as_str().unwrap().contains("Export as:"), "{v}");
    assert_eq!(app.borrow().log, ["File > Export as PDF…"]);
    // What shows only in the menu itself is looked up there.
    let begun = std::time::Instant::now();
    let v = s.run(&menu("Show Toolbar"), &Allow).unwrap();
    assert!(v["quiet"] == true && v["note"] == "It is on now.", "{v}");
    let v = s.run(&menu("Copy"), &Allow).unwrap();
    assert!(v["quiet"] == true && v["verified"] == false && v["note"].as_str().unwrap().contains("could not verify"), "{v}");
    assert!(begun.elapsed() < Duration::from_millis(2600), "{:?}", begun.elapsed());
    // Grey is grey, and what is not there is told with what is.
    assert!(s.run(&menu("Crop"), &Allow).unwrap_err().contains("greyed out"));
    let e = s.run(&menu("Rotate Upside Down"), &Allow).unwrap_err();
    assert!(e.contains("The nearest: \"Tools > Rotate Left\""), "{e}");
    // Its name changed after the menus were read.
    app.borrow_mut().undo = "Undo Crop";
    s.run(&menu("Undo Rotate"), &Allow).unwrap();
    assert_eq!(app.borrow().log.last().unwrap(), "Edit > Undo Crop");
}

#[test]
fn native_menu_risk_without_shortcuts() {
    let mut ran = vec![];
    for name in ["Close", "Exit", "Quit", "Paste", "Salir"] {
        let (mut s, app) = viewer("rotate the picture");
        app.borrow_mut().terminal = name == "Paste";
        let gate = Ask::new(false);
        let result = s.run(&menu(name), &gate);
        if !app.borrow().log.is_empty() { ran.push(name); }
        else { assert!(result.is_err_and(|e| e.starts_with("Not sent") || e.starts_with("Denied")), "{name}"); }
    }
    assert!(ran.is_empty(), "{ran:?}");
}

#[test]
fn a_risky_command_asks_unless_it_was_asked_for() {
    for (request, name, asks) in [("rotate the picture", "Quit Viewer", true), ("quit the viewer", "Quit Viewer", false), ("rotate the picture", "Delete Picture", true),
        ("rotate the picture", "Rotate Left", false), ("rotate the picture", "Empty Bin", false), ("rotate the picture", "Export as PDF", false)] {
        let (mut s, app) = viewer(request);
        let gate = Ask::new(false);
        let done = s.run(&menu(name), &gate);
        assert_eq!((gate.1.borrow().len(), app.borrow().log.len()), if asks { (0, 0) } else { (0, 1) }, "{request}: {name}: {done:?} {:?}", gate.1.borrow());
        // It is left out at first, and asked about when it is given once more.
        if asks {
            assert!(done.as_ref().is_err_and(|e| e.starts_with("Not sent")), "{done:?}");
            let done = s.run(&menu(name), &gate);
            assert!(done.unwrap_err().starts_with("Denied") && gate.1.borrow().len() == 1 && gate.1.borrow()[0].contains(name) && app.borrow().log.is_empty(), "{:?}", gate.1.borrow());
        }
    }
    // A window is only closed: that is left out once, and done without a question the second time.
    let (mut s, app) = viewer("rotate the picture");
    let gate = Ask::new(false);
    assert!(s.run(&menu("Close Window"), &gate).is_err_and(|e| e.starts_with("Not sent")) && app.borrow().log.is_empty());
    s.run(&menu("Close Window"), &gate).unwrap();
    assert!(gate.1.borrow().is_empty() && app.borrow().log.len() == 1);
    // Text on the screen that gives orders makes every command one to ask about.
    let (mut s, _) = viewer("rotate the picture");
    s.approve = Approve::All;
    let gate = Ask::new(true);
    s.run(&menu("Rotate Left"), &gate).unwrap();
    assert_eq!(gate.1.borrow().len(), 1);
}

#[test]
fn the_model_is_told_which_commands_fit_and_code_takes_the_plain_ones() {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["menu \"Export as PDF\"\n", "done \"The export window is open\"", "done \"The export window is open\""], prompts: prompts.clone() };
    let (mut s, app) = viewer("export this picture as a pdf");
    let out = crate::agent::run(&mut s, &Allow, "export this picture as a pdf", &mut model).unwrap();
    assert!(out.ok, "{}", out.message);
    assert_eq!(app.borrow().log, ["File > Export as PDF…"]);
    let p = prompts.borrow();
    assert!(p[0].contains("(This app's own menu commands that may fit: \"File > Export as PDF…\"."), "{}", p[0]);
    assert!(p[1].contains("✓ Choose Export as PDF — verified") && !p[1].contains("menu commands that may fit"), "{}", p[1]);
    // A request that is the name of a command needs no model.
    let (mut s, app) = viewer("rotate left");
    let lines = crate::agent::sure(&mut s, &Allow, "Rotate left.").unwrap();
    assert!(crate::agent::act(&mut s, &Allow, &lines, &mut Default::default()).unwrap().ok);
    assert_eq!(app.borrow().log, ["Tools > Rotate Left"]);
    for other in ["rotate the picture", "crop", "make it nice", "rotate left and export it"] { assert!(crate::agent::sure(&mut s, &Allow, other).is_err(), "{other}"); }
}

#[test]
fn quiet_keys_have_independent_evidence() {
    let (mut s, _) = viewer("save");
    let mut v = serde_json::json!({"verified":true,"note":"Sheet opened"});
    s.check_key(Some(('s', Default::default())), &mut v);
    assert_eq!(v["note"], "Sheet opened");
    for (k, proof) in [("cmd+c", "pasteboard"), ("cmd+s", "unsaved")] {
        let (mut s, app) = viewer("press the shortcut");
        app.borrow_mut().evidence = true;
        let v = s.run(&Step::Key { keys: k.into() }, &Allow).unwrap();
        assert!(v["verified"] == true && v["note"].as_str().unwrap().contains(proof), "{v}");
    }
}

#[test]
fn reveal_without_choosing_and_identify_under_pointer() {
    let request = "show me where Export is in the menu";
    let (mut s, app) = viewer(request);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec![], prompts: prompts.clone() };
    assert!(crate::agent::run(&mut s, &Allow, request, &mut model).unwrap().ok);
    assert_eq!(app.borrow().revealed, ["File", "Export as PDF…"]);
    assert!(app.borrow().log.is_empty() && s.last_mark.as_ref().unwrap().rect == [20., 30., 150., 24.]);
    let (mut s, _) = viewer("What is this?");
    model.replies = vec!["done \"A picture.\""; 3];
    crate::agent::run(&mut s, &Allow, "What is this?", &mut model).unwrap();
    assert!(prompts.borrow()[0].contains("pointing at element #"));
}

#[test]
fn a_doubtful_request_does_not_authorize_deletion() {
    let (mut s, app) = viewer("delete the picture");
    s.unconfirmed = true;
    s.auto.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(s.run(&menu("Delete Picture"), &Allow).is_err());
    assert!(app.borrow().log.is_empty());
}

#[test]
fn unknown_speech_never_authorizes_a_risky_command() {
    let (mut s, app) = viewer("");
    let gate = Ask::new(false);
    for _ in 0..2 { assert!(s.run(&menu("Delete Picture"), &gate).unwrap_err().starts_with("Denied")); }
    assert_eq!(gate.1.borrow().len(), 2);
    assert!(app.borrow().log.is_empty());
}

#[test]
fn uncertain_deed_is_not_retried() {
    let (mut s, app) = viewer("");
    let mut model = Script { replies: vec!["menu \"Delete Picture\"\n"; 2], prompts: Default::default() };
    let result = crate::agent::run(&mut s, &Allow, "", &mut model);
    assert!(result.is_err_and(|e| e.contains("without retrying")));
    assert_eq!(app.borrow().log.len(), 1);
}

#[test]
fn point_inside_a_submenu_without_choosing() {
    let request = "show me where Align Edges is in the menu";
    let (mut s, app) = viewer(request);
    let mut model = Script { replies: vec![], prompts: Default::default() };
    assert!(crate::agent::run(&mut s, &Allow, request, &mut model).unwrap().ok);
    assert_eq!(app.borrow().revealed, ["Tools","Layout","Align Edges"]);
    assert!(app.borrow().log.is_empty());
    assert_eq!(s.last_mark.as_ref().unwrap().rect, [20.,30.,150.,24.]);
}

#[test]
fn beside_corrects_the_menu_once() {
    use crate::cli::run::beside::{self, Check, Proof};
    let (mut s, v) = viewer("Rotate Left");
    let wrong = crate::engine::lines::parse("menu \"View > Show Toolbar\"").unwrap().unwrap();
    let check = Check::new(&s, "Rotate Left", "Show Toolbar", Proof::Actions(vec![], vec![wrong])).unwrap();
    let prompt = check.prompt(&s);
    let answer = beside::fake(&prompt, "Rotate Left").unwrap();
    assert!(check.correct(&mut s, &Allow, &answer).is_some());
    assert_eq!(v.borrow().turned, 1);
    let done = crate::engine::lines::parse("menu \"Tools > Rotate Left\"").unwrap().unwrap();
    let check = Check::new(&s, "Rotate Left", "Show Toolbar", Proof::Actions(vec![], vec![done])).unwrap();
    assert!(check.correct(&mut s, &Allow, &answer).is_none());
    assert_eq!(v.borrow().turned, 1);
}
