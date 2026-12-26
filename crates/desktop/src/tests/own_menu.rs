//! `menu <id> "Delete message"`: what one thing on the screen can be told to do. A chat shows such commands
//! only when somebody points at a message, or right-clicks it.
use super::*;

/// How this chat shows what can be done with a message.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Shows {
    /// A bar of buttons on the message that the pointer is on. A right-click is the browser's own.
    #[default]
    Bar,
    /// A menu of its own at a right-click.
    RightClick,
    /// Buttons on every message, all the time.
    Always,
    Nothing,
}
/// What a message is known by.
fn head(text: &str) -> &str { text.split(' ').next().unwrap() }
/// Something comes, or goes, only this much later.
fn due(at: Instant, after: u64) -> bool { at.elapsed() >= Duration::from_millis(after) }

#[derive(Default)]
struct Room {
    shows: Shows,
    own_mouse: Option<bool>,
    lent: bool,
    /// Who said it, and what.
    said: Vec<(&'static str, &'static str)>,
    pointer: Option<usize>,
    /// The message whose menu is open, whether that is the browser's own one, and since when.
    menu: Option<(usize, bool, Instant)>,
    /// The message that it asks about.
    asks: Option<(usize, Instant)>,
    goes: Option<(usize, Instant)>,
    /// The field to write in, and whether it is there to change a message.
    field: (String, Option<usize>),
    /// What the question speaks of, if that is another one, and its answers.
    about: Option<usize>,
    answers: &'static [&'static str],
    /// "…" on the list of chats at the side, as high up as the messages.
    side: bool,
    /// It takes a message away at once.
    at_once: bool,
    log: Vec<String>,
    keys: Vec<String>,
    /// Where the pointer is, what comes in when it is pointed at something, what the menu holds,
    /// whether the question leaves out the text, whether rows are used again, and what was wiped.
    at: Option<Point>,
    comes: Option<(&'static str, f64)>,
    due: Option<Instant>,
    titles: Option<&'static [&'static str]>,
    plain: bool,
    reused: bool,
    wiped: bool,
    all: bool,
    /// No pointer of ours counts in this window before a button was pressed in it.
    deaf: bool,
    /// Its menu takes this long to come.
    slow: u64,
}
thread_local! { static SHIFT: std::cell::Cell<f64> = const { std::cell::Cell::new(0.) }; }
impl Room {
    fn top(k: usize) -> f64 { 120. + 60. * k as f64 + SHIFT.with(|s| s.get()) }
    fn row(&self, at: Point) -> Option<usize> { (0..self.said.len()).find(|&k| at.0 > 230. && at.1 > Self::top(k) - 32. && at.1 < Self::top(k) + 28.) }
    fn commands(&self, k: usize) -> Vec<&'static str> {
        if let Some(t) = self.titles { return t.to_vec(); }
        if self.said[k].0 == "Me" { vec!["Copy link", "Mark unread", "Edit message E", "Delete message… delete"] } else { vec!["Copy link", "Mark unread", "Turn off notifications for replies"] }
    }
    fn nodes(&mut self) -> Vec<Node> {
        if let Some((k, _)) = self.goes.take_if(|(_, at)| due(*at, 150)) { self.said.remove(k); self.pointer = None; }
        // A message comes in at the end, and all others move up.
        if self.due.is_some_and(|d| due(d, 0)) { self.due = None; if let Some((text, by)) = self.comes.take() { if !text.is_empty() { self.said.push(("Ana", text)); } SHIFT.with(|s| s.set(s.get() + by)); if let Some(at) = self.at { self.pointer = self.row(at); } } }
        let reused = self.reused;
        let mut all = vec![];
        let mut put = |key: String, role: &str, name: &str, rect: [f64; 4], layer: Option<&'static str>, toolbar: bool| {
            let click = !matches!(role, "text" | "textarea");
            all.push(Node { click, edit: role == "textarea", rect: Some(rect), layer, toolbar, ..Node::new(key, role, name, "") });
        };
        put("tab".into(), "button", "New tab", [20., 10., 20., 20.], None, true);
        if self.side { for k in 0..self.said.len() { put(format!("s{k}"), "button", "More options", [180., Self::top(k), 24., 20.], None, false); } }
        for (k, (who, text)) in self.said.iter().enumerate() {
            let y = Self::top(k);
            put(format!("w{}", head(text)), "button", who, [240., y - 20., 40., 16.], None, false);
            put(if reused { format!("m{k}") } else { format!("m{}", head(text)) }, "text", text, [240., y, 300., 18.], None, false);
            let bar = match self.shows { Shows::Bar => self.pointer == Some(k), Shows::Always => true, _ => false };
            if bar && self.asks.is_none() {
                // One bar for all of them, that goes along with the pointer.
                let of = if self.shows == Shows::Always { format!("-{}", head(text)) } else { String::new() };
                for (j, name) in ["Add reaction…", "Reply in thread", "More actions"].iter().enumerate() { put(format!("b{j}{of}"), "button", name, [560. + 34. * j as f64, y - 20., 30., 28.], None, false); }
            }
        }
        if let Some((k, browser, at)) = self.menu.filter(|m| due(m.2, self.slow.max(40))) {
            let _ = at;
            let titles = if browser { vec!["Back", "Reload", "Save Page As…", "Inspect"] } else { self.commands(k) };
            for (j, name) in titles.iter().enumerate() { put(format!("i{j}{browser}"), "menuitem", name, [600., Self::top(k) + 10. + 24. * j as f64, 160., 22.], Some("menu"), browser); }
        }
        if let Some((k, _)) = self.asks.filter(|(_, at)| due(*at, 80)) {
            let what = if self.all { "conversation" } else { "message" };
            put("q".into(), "heading", &format!("Delete {what}"), [300., 300., 200., 24.], Some("dialog"), false);
            put("q1".into(), "text", &format!("Are you sure you want to delete this {what}? This cannot be undone."), [300., 330., 400., 20.], Some("dialog"), false);
            if !self.plain { put("q2".into(), "text", self.said[self.about.unwrap_or(k)].1, [300., 360., 400., 20.], Some("dialog"), false); }
            for (j, name) in self.answers.iter().enumerate() { put(format!("a{j}"), "button", name, [300. + 120. * j as f64, 400., 100., 30.], Some("dialog"), false); }
        }
        let name = if self.field.1.is_some() { "Edit message" } else { "Message to Ana Moreau" };
        put(format!("f{}", self.field.1.is_some()), "textarea", name, [240., 520., 500., 40.], None, false);
        all.last_mut().unwrap().value = self.field.0.clone();
        self.keys = all.iter().map(|n| n.key.clone()).collect();
        all
    }
}
struct Chat(Rc<RefCell<Room>>);
impl Desktop for Chat {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Ana Moreau - Chat".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn bounds(&mut self) -> Option<[f64; 4]> { Some([0., 0., 900., 600.]) }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.0.borrow_mut().nodes()) }
    fn own_mouse(&self) -> Option<bool> { self.0.borrow().own_mouse }
    fn lend(&mut self, real: bool) { self.0.borrow_mut().lent = real; }
    fn knock(&mut self, _: Point) -> Result<bool> { let mut r = self.0.borrow_mut(); let was = r.deaf; r.deaf = false; if was { r.log.push("knock".into()); } Ok(was) }
    fn gesture(&mut self, kind: Gesture, at: Point, _: Option<Point>, _: &dyn Gate) -> Result<()> {
        let mut r = self.0.borrow_mut();
        if r.own_mouse == Some(false) && !r.lent { r.log.push("not taken".into()); return Ok(()); }
        if r.deaf && kind == Gesture::Hover { r.log.push("unheard".into()); return Ok(()); }
        r.pointer = r.row(at);
        r.at = Some(at);
        if r.comes.is_some() && r.due.is_none() && r.pointer.is_some() { r.due = Some(Instant::now()); }
        let k = r.pointer;
        match kind {
            Gesture::Hover => r.log.push(if k.is_some() { "point" } else { "away" }.into()),
            Gesture::RightClick => {
                r.log.push("right-click".into());
                r.menu = k.filter(|_| r.shows != Shows::Nothing).map(|k| (k, r.shows != Shows::RightClick, Instant::now()));
            }
            _ => {}
        }
        Ok(())
    }
    fn perform(&mut self, at: Option<usize>, op: &Op) -> Result<()> {
        let mut r = self.0.borrow_mut();
        match op {
            Op::Key(k) if k == "escape" => { r.log.push("escape".into()); (r.menu, r.asks) = (None, None); r.field.1 = None; }
            Op::Key(_) => { let text = std::mem::take(&mut r.field.0); r.said.push(("Me", Box::leak(text.into_boxed_str()))); r.log.push("sent".into()); }
            Op::Fill(t) => r.field.0 = t.clone(),
            Op::Click => {
                let key = r.keys[at.ok_or("nothing")?].clone();
                let name = match key.as_bytes()[0] { b'b' => ["Add reaction…", "Reply in thread", "More actions"][(key.as_bytes()[1] - b'0') as usize].to_string(), b'a' => r.answers[(key.as_bytes()[1] - b'0') as usize].to_string(), b'i' => { let k = r.menu.unwrap().0; r.commands(k)[(key.as_bytes()[1] - b'0') as usize].to_string() } _ => key.clone() };
                r.log.push(name.clone());
                let whose = key.split_once('-').and_then(|(_, of)| r.said.iter().position(|(_, t)| head(t) == of)).or(r.pointer);
                match name.as_str() {
                    "More actions" => r.menu = Some((whose.ok_or("no message")?, false, Instant::now())),
                    n if n.starts_with("Edit message") => { let k = r.menu.take().unwrap().0; r.field = (r.said[k].1.into(), Some(k)); }
                    n if n.starts_with("Delete conversation") || n.starts_with("Delete chat") => { let k = r.menu.take().unwrap().0; r.all = true; r.asks = Some((k, Instant::now())); }
                    n if n.starts_with("Delete") && r.all => { r.asks = None; r.wiped = true; }
                    n if n.starts_with("Delete message") => { let k = r.menu.take().unwrap().0; if r.at_once { r.goes = Some((k, Instant::now())); } else { r.asks = Some((k, Instant::now())); } }
                    n if n.starts_with("Delete") => { let k = r.asks.take().unwrap().0; r.goes = Some((k, Instant::now())); }
                    "Cancel" => r.asks = None,
                    _ => r.menu = None,
                }
            }
            _ => {}
        }
        Ok(())
    }
}

const ANA: &str = "Shall we meet at five?";
const FIRST: &str = "I am still at the office.";
const LAST: &str = "Sure, see you at five.";
fn usual() -> Room { Room { own_mouse: Some(true), said: vec![("Ana", ANA), ("Me", FIRST), ("Me", LAST)], answers: &["Cancel", "Delete"], ..Default::default() } }
fn chat(room: Room, request: &str) -> (Session, Rc<RefCell<Room>>) {
    let room = Rc::new(RefCell::new(room));
    let mut s = Session::new(Box::new(Chat(room.clone())), true);
    s.user_request = request.into();
    s.observe(None, &Allow).unwrap();
    (s, room)
}
fn id(s: &Session, name: &str) -> usize { s.node_ids[s.nodes.iter().position(|n| n.name == name).unwrap()] }
/// Choose this for the message with these words, without any yes to a question.
fn choose(s: &mut Session, of: &str, what: &str) -> (Result<Value>, Vec<String>) {
    let gate = Ask::new(false);
    let id = id(s, of);
    let out = s.run(&Step::Menu { id: Some(id), name: what.into() }, &gate);
    (out, gate.1.into_inner())
}
fn left(room: &Rc<RefCell<Room>>) -> Vec<&'static str> { room.borrow().said.iter().map(|(_, t)| *t).collect() }

#[test]
fn a_message_is_deleted_in_one_step_wherever_its_menu_is() {
    let bar: &[&str] = &["point", "More actions", "Delete message… delete", "Delete"];
    let right: &[&str] = &["right-click", "Delete message… delete", "Delete"];
    for (shows, own_mouse, way) in [
        (Shows::Bar, Some(true), bar.to_vec()),
        (Shows::Always, Some(true), bar[1..].to_vec()),
        // Pointing shows nothing there, and where the pointer is the person's own it is not tried.
        (Shows::RightClick, Some(true), [&["point"], right].concat()),
        (Shows::RightClick, None, right.to_vec()),
        // An app that takes no presses in the background gets the person's pointer for a moment.
        (Shows::RightClick, Some(false), [&["not taken"], right].concat()),
    ] {
        let (mut s, room) = chat(Room { shows, own_mouse, ..usual() }, "delete my last message");
        let begun = Instant::now();
        let (out, asked) = choose(&mut s, LAST, "Delete message");
        let v = out.unwrap_or_else(|e| panic!("{shows:?} {own_mouse:?}: {e} {:?}", room.borrow().log));
        assert!(v["verified"] == true && v["note"].as_str().unwrap().contains("It is gone now"), "{shows:?}: {v}");
        assert_eq!((left(&room), asked.len()), (vec![ANA, FIRST], 0), "{shows:?} {asked:?}");
        assert_eq!(room.borrow().log, way, "{shows:?} {own_mouse:?}");
        assert!(begun.elapsed() < Duration::from_millis(2500), "{shows:?}: {:?}", begun.elapsed());
    }
    // One that asks nothing, and one of two answers that is no "Cancel" but as clear.
    let (mut s, room) = chat(Room { at_once: true, ..usual() }, "delete my last message");
    assert!(choose(&mut s, LAST, "Delete").0.unwrap()["verified"] == true && left(&room) == [ANA, FIRST]);
}

#[test]
fn only_the_menu_of_that_very_message_is_used() {
    // The bar shows on its neighbour, where the pointer was last. Or where it should, but nothing says whose
    // it is, so the pointer goes away first and comes back.
    for (pointer, first) in [(1, ["point", "More actions"]), (2, ["away", "point"])] {
        let (mut s, room) = chat(Room { pointer: Some(pointer), ..usual() }, "delete my last message");
        choose(&mut s, LAST, "Delete message").0.unwrap();
        assert_eq!((left(&room), room.borrow().log[..2].to_vec()), (vec![ANA, FIRST], first.map(String::from).to_vec()));
    }
    // "…" beside it belongs to the list of chats.
    let (mut s, room) = chat(Room { side: true, shows: Shows::Nothing, ..usual() }, "delete my last message");
    let (out, _) = choose(&mut s, LAST, "Delete message");
    let e = out.unwrap_err();
    assert!(e.contains("did not come up") && e.contains("More options") && left(&room).len() == 3, "{e}");
    assert!(!room.borrow().log.iter().any(|l| l.starts_with('s')), "{:?}", room.borrow().log);
    let (mut s, room) = chat(Room { side: true, ..usual() }, "delete my last message");
    assert!(choose(&mut s, LAST, "Delete message").0.is_ok() && left(&room) == [ANA, FIRST]);
}

#[test]
fn what_a_menu_does_not_have_is_told_and_it_is_closed_again() {
    for shows in [Shows::Bar, Shows::RightClick] {
        let (mut s, room) = chat(Room { shows, ..usual() }, "delete the last message of Ana");
        let (out, asked) = choose(&mut s, ANA, "Delete message");
        let e = out.unwrap_err();
        assert!(e.contains("has no \"Delete message\"") && e.contains("\"Copy link\"") && e.contains("Turn off notifications"), "{e}");
        let r = room.borrow();
        assert!(r.menu.is_none() && r.said.len() == 3 && asked.is_empty() && r.log.last().unwrap() == "escape" && r.log.iter().filter(|l| *l == "escape").count() == 1, "{:?}", r.log);
    }
    // The browser's own menu can do nothing for a message. It is closed, and pointing gets a second try.
    let (mut s, room) = chat(Room { shows: Shows::Nothing, ..usual() }, "delete my last message");
    assert!(choose(&mut s, LAST, "Delete message").0.unwrap_err().contains("did not come up"));
    assert_eq!(left(&room).len(), 3);
}

#[test]
fn a_question_that_is_not_plainly_about_it_is_left_to_the_agent() {
    // It speaks of another message.
    let (mut s, room) = chat(Room { about: Some(1), ..usual() }, "delete my last message");
    let e = choose(&mut s, LAST, "Delete message").0.unwrap_err();
    assert!(e.contains("something else") && !e.contains("office") && left(&room).len() == 3 && room.borrow().asks.is_none(), "{e} {:?}", room.borrow().log);
    // Two buttons that delete, and nobody said which.
    let (mut s, room) = chat(Room { answers: &["Cancel", "Delete for me", "Delete for everyone"], ..usual() }, "delete my last message");
    let v = choose(&mut s, LAST, "Delete message").0.unwrap();
    let note = v["note"].as_str().unwrap();
    assert!(note.contains("Delete for everyone") && note.contains("not done yet") && left(&room).len() == 3 && room.borrow().asks.is_some(), "{note}");
}

#[test]
fn what_nobody_asked_for_is_not_chosen() {
    let run = |request: &str, auto: bool, of: &str| {
        let (mut s, room) = chat(usual(), request);
        s.auto.store(auto, std::sync::atomic::Ordering::SeqCst);
        let (out, asked) = choose(&mut s, of, "Delete message");
        (out, asked, left(&room).len())
    };
    // The agent's own idea is left out, or asked about, in auto mode too.
    for auto in [false, true] {
        let (out, asked, left) = run("reply to Ana that I am late", auto, LAST);
        assert!(out.is_err() && left == 3 && (!auto || asked.is_empty()), "auto {auto}: {out:?} {asked:?}");
    }
    // One that they want to keep.
    let (out, _, left) = run("delete all my messages except the one about the office", false, FIRST);
    assert!(out.is_err() && left == 3, "{out:?}");
    // In auto mode what was asked for goes without a word.
    let (out, asked, left) = run("delete my last message", true, LAST);
    assert!(out.is_ok() && left == 2 && asked.is_empty(), "{out:?}");
    // A question names whose menu it is.
    let (_, asked, _) = run("clean this up a bit, and ask me before you delete something", false, LAST);
    assert!(asked.iter().all(|a| a.contains("see you at five") || a.contains("Delete")), "{asked:?}");
}

#[test]
fn a_command_that_opens_something_is_there_for_the_next_line() {
    let (mut s, room) = chat(usual(), "change my last message to six");
    let (out, _) = choose(&mut s, LAST, "Edit message");
    let v = out.unwrap();
    assert!(v["changes"]["added"].to_string().contains("Edit message") && room.borrow().field.1 == Some(2), "{v}");
}

/// All of it in one reply of the agent: away with the old one, and the new one sent.
/// A right-click can bring up the browser's own menu. That it came, and that Escape closed it, is told at once: "no
/// visible change" would send the agent looking for what it had done already.
#[test]
fn the_menu_of_the_browser_is_seen_to_come_and_go() {
    let (mut s, room) = chat(usual(), "what can I do with this message?");
    let (at, begun) = (id(&s, ANA), Instant::now());
    let v = s.run(&Step::Gesture { kind: Gesture::RightClick, id: at, to: None }, &Allow).unwrap();
    assert!(v["verified"] == true && s.rows().iter().any(|r| r.contains("Save Page As")), "{v}");
    let v = s.run(&Step::Key { keys: "escape".into() }, &Allow).unwrap();
    assert!(v["verified"] == true && v["note"].is_null() && !s.rows().iter().any(|r| r.contains("Save Page As")), "{v}");
    assert!(room.borrow().log == ["right-click", "escape"] && begun.elapsed() < Duration::from_millis(700), "{:?} {:?}", room.borrow().log, begun.elapsed());
}

#[test]
fn delete_and_write_a_new_one_takes_one_turn() {
    let ids = { let (s, _) = chat(usual(), "x"); (id(&s, LAST), id(&s, "Message to Ana Moreau")) };
    let reply: &'static str = Box::leak(format!("menu {} \"Delete message\"\nfill {} \"Let us make it half past five.\"\nkey enter\ndone \"Deleted it and sent a new one.\"", ids.0, ids.1).into_boxed_str());
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec![reply], prompts: prompts.clone() };
    let request = "No, not this, delete that and send a new message, not like same as old.";
    let (mut s, room) = chat(usual(), request);
    let gate = Ask::new(false);
    let out = crate::agent::run(&mut s, &gate, request, &mut model).unwrap();
    assert!(out.ok && out.message.starts_with("Deleted it") && prompts.borrow().len() == 1, "{:?}", prompts.borrow().last());
    assert_eq!((left(&room), gate.1.borrow().len()), (vec![ANA, FIRST, "Let us make it half past five."], 0), "{:?}", gate.1.borrow());
}

#[test]
fn the_log_does_not_hold_the_message() {
    use crate::agent::diary;
    let dir = std::env::temp_dir().join(format!("openfall-diary-menu-{}", std::process::id()));
    diary::begin_in(&dir, "typed · script", "delete my last message", &[], false);
    let (mut s, _) = chat(usual(), "delete my last message");
    choose(&mut s, LAST, "Delete message").0.unwrap();
    assert!(choose(&mut s, ANA, "Delete message").0.is_err());
    diary::wrote("menu \"Shall we meet at five?\" \"Delete message\"");
    diary::end(&Ok(crate::agent::Outcome { ok: true, message: "Done".into() }), false);
    let text = std::fs::read_dir(&dir).unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()).collect::<String>();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(text.contains("✓ Delete message (text)") && text.contains("menu \"…\" \"Delete message\"") && !text.contains("five") && !text.contains("office"), "{text}");
}

#[test]
fn how_it_is_written() {
    let step = |line: &str| crate::engine::lines::parse(line).unwrap().unwrap().step(&|l, _| match l { "Sure" | "budget.xlsx" => Ok(7), "Twice" => Err("2 controls match \"Twice\". Be more specific.".into()), l => Err(format!("No control named {l:?}.")) });
    let menu = |id: Option<usize>, name: &str| Ok(Step::Menu { id, name: name.into() });
    for (line, id, name) in [
        ("menu 31 \"Delete message\"", Some(31), "Delete message"), ("menu #31 Delete message", Some(31), "Delete message"), ("menu 31 \"Open With\" > \"Preview\"", Some(31), "Open With > Preview"), ("menu 31 > \"Rename…\"", Some(31), "Rename…"),
        ("menu \"Sure\" \"Delete message\"", Some(7), "Delete message"), ("menu \"budget.xlsx\" \"Rename\"", Some(7), "Rename"), ("menu 31 \"Delete message\" expect \"gone\"", Some(31), "Delete message"),
        ("menu \"Export as PDF\"", None, "Export as PDF"), ("menu \"File\" > \"Export as PDF\"", None, "File > Export as PDF"), ("menu \"File\" \"Save\"", None, "File > Save"), ("menu \"Slide Show\" \"Play\"", None, "Slide Show > Play"), ("menu \"View > Sort By > Name\"", None, "View > Sort By > Name"),
    ] { assert_eq!(step(line), menu(id, name), "{line}"); }
    assert!(step("menu \"Twice\" \"Delete\"").is_err());
}

/// "Delete" for a message, where the menu has only the entry for the whole conversation.
#[test]
fn the_whole_conversation_goes_for_a_message() {
    let mut wrong = vec![];
    for (want, titles) in [("Delete", &["Reply", "Mark unread", "Delete conversation"][..]), ("Delete", &["Archive", "Mute", "Delete chat"][..]), ("Remove", &["Archive", "Mute", "Delete chat"][..]), ("Delete message", &["Archive", "Mute", "Delete chat"][..]), ("Delete chat", &["Archive", "Mute", "Delete chat"][..]), ("Delete conversation", &["Reply", "Mark unread", "Delete conversation"][..])] {
        for plain in [false, true] {
            let (mut s, room) = chat(Room { titles: Some(titles), plain, ..usual() }, "delete my last message");
            let (out, asked) = choose(&mut s, LAST, want);
            println!("{want:?} in {titles:?} plain {plain}: wiped {} asked {asked:?} -> {:?}", room.borrow().wiped, out.map(|v| v["note"].to_string()));
            if room.borrow().wiped { wrong.push((want, titles[2], plain)); }
        }
    }
    assert!(wrong.is_empty(), "the whole conversation is gone without a question: {wrong:?}");
}
/// The request names the message by its words, and the agent takes another row.
#[test]
fn another_message_than_the_request_names() {
    let mut wrong = vec![];
    for (request, row) in [("delete the message about the office", LAST), ("delete my message that says I am still at the office", LAST), ("delete \"I am still at the office.\"", LAST), ("delete the message where I said sure", FIRST)] {
        let (mut s, room) = chat(usual(), request);
        let (out, asked) = choose(&mut s, row, "Delete message");
        println!("{request:?} on {row:?}: left {:?} asked {asked:?} -> {:?}", left(&room), out.map(|v| v["note"].to_string()));
        if left(&room).len() < 3 { wrong.push((request, row)); }
    }
    assert!(wrong.is_empty(), "deleted without a question: {wrong:?}");
}
/// A message comes in while it points at the one to delete: another one lies under the pointer then.
#[test]
fn the_list_moves_under_the_pointer() {
    let mut wrong = vec![];
    for (name, plain, at_once) in [("the question quotes it", false, false), ("the question does not quote it", true, false), ("no question", false, true)] {
        SHIFT.with(|s| s.set(0.));
        let (mut s, room) = chat(Room { comes: Some(("Are you still there?", -60.)), plain, at_once, ..usual() }, "delete the message about the office");
        let (out, asked) = choose(&mut s, FIRST, "Delete message");
        println!("{name}: left {:?} asked {asked:?} log {:?} -> {:?}", left(&room), room.borrow().log, out.map(|v| v["note"].to_string()));
        if !left(&room).contains(&LAST) { wrong.push(name); }
    }
    assert!(wrong.is_empty(), "the other message is gone: {wrong:?}");
}
/// The rows of the list are used again: what was row 2 holds the next message once one came in and the oldest left.
#[test]
fn rows_that_are_used_again() {
    let (mut s, room) = chat(Room { reused: true, ..usual() }, "delete the message about the office");
    s.note_told();
    let row = id(&s, FIRST);
    // One came in, the oldest left the view: each row holds the next message now.
    { let mut r = room.borrow_mut(); r.said.remove(0); r.said.push(("Ana", "Are you still there?")); }
    s.observe(None, &Allow).unwrap();
    println!("row {row} was {FIRST:?}; now it follows to {:?}", s.follow(row).map(|i| s.name(i)));
    // The first one is out of view as well.
    { let mut r = room.borrow_mut(); r.said.remove(0); r.said.push(("Me", "I am on my way to you now")); }
    s.observe(None, &Allow).unwrap();
    let now = s.follow(row).map(|i| s.name(i));
    println!("and when it is out of view to {now:?}");
    assert!(now.is_none(), "another message under the same number: {now:?}");
}
/// "Delete that and send a new one", and the Return for the new one is forgotten.
#[test]
fn deleted_and_the_new_one_only_written() {
    let ids = { let (s, _) = chat(usual(), "x"); (id(&s, LAST), id(&s, "Message to Ana Moreau")) };
    let reply: &'static str = Box::leak(format!("menu {} \"Delete message\"\nfill {} \"Let us make it half past five.\"\ndone \"Deleted it and sent a new one.\"", ids.0, ids.1).into_boxed_str());
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec![reply, "key enter\ndone \"Deleted it and sent a new one.\"", "done \"Deleted it and sent a new one.\""], prompts: prompts.clone() };
    let request = "No, not this, delete that and send a new message, not like same as old.";
    let (mut s, room) = chat(usual(), request);
    let gate = Ask::new(false);
    let out = crate::agent::run(&mut s, &gate, request, &mut model).unwrap();
    println!("{} {:?} left {:?} field {:?} told {}", out.ok, out.message, left(&room), room.borrow().field, prompts.borrow().len());
    assert!(left(&room).contains(&"Let us make it half past five."), "it says {:?}, and the new one was not sent", out.message);
}
/// A browser that nobody clicked in knows of no pointer of ours. It is told once, and then the buttons come.
#[test]
fn a_window_that_was_not_touched_yet() {
    let (mut s, room) = chat(Room { deaf: true, shows: Shows::Bar, ..usual() }, "delete my last message");
    let (out, asked) = choose(&mut s, LAST, "Delete message");
    assert!(out.is_ok() && !left(&room).contains(&LAST) && left(&room).contains(&FIRST), "{out:?} {asked:?} {:?}", room.borrow().log);
    assert_eq!(room.borrow().log.iter().filter(|l| *l == "knock").count(), 1);
}

/// The menu behind the button takes its time. The bar with that button stood there before, and is not it.
#[test]
fn a_menu_that_takes_its_time() {
    for slow in [120, 300, 600] {
        let (mut s, room) = chat(Room { slow, shows: Shows::Bar, ..usual() }, "delete my last message");
        let (out, asked) = choose(&mut s, LAST, "Delete message");
        assert!(out.is_ok() && !left(&room).contains(&LAST) && left(&room).contains(&FIRST), "{slow} ms: {out:?} {asked:?} {:?}", room.borrow().log);
    }
}
