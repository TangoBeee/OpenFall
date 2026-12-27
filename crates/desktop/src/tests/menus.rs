//! The app's own menu commands, chosen by name.
use super::*;

/// A picture viewer: "Export as PDF…" opens a window of its own, "Show Toolbar" only gets a tick, and
/// "Rotate Left" turns the picture. What its menus say is as old as the last time they were read.
#[derive(Default)]
struct Viewer { asked: bool, sheet: bool, turned: usize, bar: bool, undo: &'static str, log: Vec<String>, known: Vec<Command> }
struct App(Rc<RefCell<Viewer>>);
fn command(way: &str, keys: &str) -> Command {
    Command { path: way.trim_start_matches('-').split(" > ").map(Into::into).collect(), keys: keys.into(), enabled: !way.starts_with('-'), ..Default::default() }
}
impl App {
    fn menus(&self) -> Vec<Command> {
        let v = self.0.borrow();
        let mut bar = command("View > Show Toolbar", "");
        bar.on = v.bar;
        vec![command("File > Export as PDF…", ""), command("File > Close Window", "cmd+w"), command(&format!("Edit > {}", v.undo), "cmd+z"), command("Edit > Copy", "cmd+c"),
            command("Edit > Delete Picture", "cmd+backspace"), bar, command("Tools > Rotate Left", "cmd+l"), command("-Tools > Crop", "cmd+k"), command("Viewer > Quit Viewer", "cmd+q"), command("Viewer > Empty Bin…", "cmd+shift+backspace")]
    }
}
impl Desktop for App {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Viewer — cat.png".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> { self.0.borrow_mut().log.push(format!("{op:?}")); Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let v = self.0.borrow();
        let mut all = vec![Node::new("p", "image", &format!("cat, turned {} times", v.turned), "")];
        if v.sheet { all.push(Node::new("s", "text", "Export as:", "")); }
        Ok(all)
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
    assert!(v["quiet"] == true && v["note"].as_str().unwrap().starts_with("Done by the app"), "{v}");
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
