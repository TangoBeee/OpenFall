//! What a person would and would not want to be asked about, with labels as everyday sites and
//! apps write them. Every case goes the whole way of a step (`Session::run`) in a dry run: nothing
//! is pressed, and what comes back says whether the person would have been asked.
//!
//! A line of `approve_cases.txt`:  want // App: Title // request << other hearing // step // near; near
//!   want   run | ask, with "~" behind it where the rule is known to be wrong still (told, never fails);
//!          "+", "-" or "?" before that says what auto mode does, where nobody is asked (see there)
//!   step   button Name | link Name -> address | switch Name = on | icon | key enter @ textfield Name = text
//!          type text @ textarea Name | fill text @ ... | double row Name | drag row A => row B | told description
//!   near   what stands around it, the last one closest; `dialog`, `menu`, `small` (nothing else on screen)
use super::*;
use crate::engine::risk::{self, Risk};

/// `dry`: nothing may be pressed at all. Else a press is told by an error, so that nothing is waited for.
struct Still { app: String, nodes: Vec<Node>, dry: bool }
pub(super) const PRESSED: &str = "(a stand-in was pressed)";
impl Still { fn at(&self, what: &str) -> Result<()> { assert!(!self.dry, "a dry run {what}"); Err(PRESSED.into()) } }
impl Desktop for Still {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { self.app.clone() }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.nodes.clone()) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { self.at("pressed something") }
    fn gesture(&mut self, _: Gesture, _: Point, _: Option<Point>, _: &dyn Gate) -> Result<()> { self.at("dragged something") }
    fn open(&mut self, _: &str) -> Result<()> { self.at("opened something") }
    fn open_url(&mut self, _: &str, _: Option<&str>) -> Result<()> { self.at("opened a page") }
    fn click_at(&mut self, _: f64, _: f64, _: bool) -> Result<()> { self.at("clicked") }
}

fn node(key: usize, text: &str, rect: [f64; 4]) -> Node {
    let (role, rest) = text.split_once(' ').unwrap_or((text, ""));
    let (role, rest) = if role == "icon" { ("button", "") } else { (role, rest) };
    let rest = rest.strip_suffix(" =").unwrap_or(rest);
    let (name, value) = rest.split_once(" -> ").or_else(|| rest.rsplit_once(" = ")).unwrap_or((rest, ""));
    let mut n = Node::new(format!("n{key}"), role, &name.replace("\\n", "\n"), &value.replace("\\n", "\n"));
    n.edit = matches!(role, "textfield" | "textarea" | "searchfield" | "combobox" | "datefield");
    n.click = !n.edit && !matches!(role, "text" | "heading" | "image");
    n.rect = Some(rect);
    n
}

pub(super) struct Case<'a> { group: String, line: usize, want: &'a str, app: String, said: &'a str, heard: Vec<String>, step: &'a str, near: Vec<&'a str> }

pub(super) fn cases(text: &str) -> Vec<Case<'_>> {
    let mut group = String::new();
    text.lines().enumerate().filter_map(|(i, l)| {
        if let Some(g) = l.strip_prefix("# ") { group = g.split(' ').next().unwrap().into(); return None; }
        if l.trim().is_empty() || l.starts_with('#') { return None; }
        let f: Vec<&str> = l.split(" // ").map(str::trim).collect();
        assert!((4..=5).contains(&f.len()), "line {}: {} parts: {l}", i + 1, f.len());
        let app = match f[1].split_once(": ") {
            Some(("Chrome", t)) => format!("Google Chrome — {t}"),
            Some((a, t)) => format!("{a} — {t}"),
            None => f[1].to_string(),
        };
        let mut said = f[2].split(" << ");
        Some(Case { group: group.clone(), line: i + 1, want: f[0], app, said: said.next().unwrap(), heard: said.map(String::from).collect(), step: f[3],
            near: f.get(4).map(|n| n.split("; ").map(str::trim).filter(|n| !n.is_empty()).collect()).unwrap_or_default() })
    }).collect()
}

/// The screen of a case, the step on it, and which node it is about.
fn stage(c: &Case) -> (Vec<Node>, Option<usize>, Option<usize>) {
    let flag = |k: &str| c.near.contains(&k);
    let (verb, rest) = c.step.split_once(' ').unwrap_or((c.step, ""));
    let target = match verb {
        "key" | "type" | "fill" => rest.split_once(" @ ").map(|(_, n)| n),
        "double" | "right" => Some(rest),
        "drag" => rest.split_once(" => ").map(|(a, _)| a),
        "told" => None,
        _ => Some(c.step),
    };
    let above = |n: &str| ["text", "heading", "image", "textfield", "textarea", "searchfield", "combobox", "datefield"].contains(&n.split(' ').next().unwrap());
    let things: Vec<&str> = c.near.iter().copied().filter(|n| !["dialog", "menu", "small"].contains(n)).collect();
    let (up, side): (Vec<&str>, Vec<&str>) = things.into_iter().partition(|n| above(n));
    let mut out: Vec<Node> = vec![];
    for (i, n) in up.iter().enumerate() { out.push(node(out.len(), n, [500., 600. - 26. * (up.len() - i) as f64, 260., 20.])); }
    let at = target.map(|t| { out.push(node(1000, t, [500., 600., 140., 32.])); out.len() - 1 });
    if let (Some(i), "key" | "type") = (at, verb) { out[i].focused = true; }
    let to = (verb == "drag").then(|| { out.push(node(1001, rest.split_once(" => ").unwrap().1, [500., 900., 140., 32.])); out.len() - 1 });
    for (i, n) in side.iter().enumerate() { out.push(node(out.len(), n, [660. + 150. * i as f64, 600., 140., 32.])); }
    if flag("dialog") { for n in &mut out { n.layer = Some("dialog"); } }
    if flag("menu") { for n in &mut out { n.layer = Some("menu"); } }
    if !flag("small") {
        // The rest of the page, far away: words about buying, sending and deleting, and links.
        let words = ["Buy", "Send a gift card", "Merge Sort", "Order within 5 hours", "Hugh Grant", "Pay later with UPI", "Remove stains fast", "How do I delete my account?"];
        for i in 0..40 { out.push(node(2000 + i, &if i % 5 == 4 { "link Help -> https://site.example/help".into() } else { format!("text {}", words[i % 8]) }, [500., 1500. + 40. * i as f64, 300., 20.])); }
    }
    (out, at, to)
}

#[derive(PartialEq, Debug)]
enum Got { Runs, Asks(String), Blocked(String) }

/// The session in front of the screen of a case, the step on it, and which node that is about.
pub(super) fn set(c: &Case, dry: bool) -> (Session, Step, Vec<Node>, Option<usize>) {
    let (verb, rest) = c.step.split_once(' ').unwrap_or((c.step, ""));
    let (nodes, at, to) = stage(c);
    let mut s = Session::new(Box::new(Still { app: c.app.clone(), nodes: nodes.clone(), dry }), true);
    s.mode = if dry { Mode::DryRun } else { Mode::Run };
    s.approve = Approve::Risky;
    s.user_request = c.said.into();
    s.hearings = c.heard.clone();
    s.observe(None, &Allow).unwrap();
    let id = |i: Option<usize>| s.node_ids[i.unwrap()];
    let words = |r: &str| r.split_once(" @ ").map_or(r, |(t, _)| t).replace("\\n", "\n");
    let step = match verb {
        "key" => Step::Key { keys: words(rest) },
        "type" => Step::Type { id: None, text: words(rest) },
        "fill" => Step::Fill { id: id(at), text: words(rest) },
        "double" => Step::Gesture { kind: Gesture::DoubleClick, id: id(at), to: None },
        "right" => Step::Gesture { kind: Gesture::RightClick, id: id(at), to: None },
        "drag" => Step::Gesture { kind: Gesture::Drag, id: id(at), to: Some(id(to)) },
        _ => Step::Click { id: id(at), expect: None },
    };
    (s, step, nodes, at)
}

fn run(c: &Case) -> Got {
    if let Some(told) = c.step.strip_prefix("told ") { return match risk::told_risk(told) { Risk::Ask(w) => Got::Asks(w), _ => Got::Runs }; }
    let (mut s, step, nodes, at) = set(c, true);
    match s.run(&step, &Allow) {
        Ok(v) if v["approval_required"] == true => {
            let op = match &step { Step::Key { keys } => Op::Key(keys.clone()), Step::Type { text, .. } => Op::Type(text.clone()), Step::Fill { text, .. } => Op::Fill(text.clone()), _ => Op::Click };
            Got::Asks(format!("{:?}", risk::assess(&op, at.map(|i| &nodes[i]), &nodes, &c.app, false)))
        }
        Ok(v) => { assert_eq!(v["preview"], true, "line {}: {v}", c.line); Got::Runs }
        Err(e) => Got::Blocked(e),
    }
}

#[test]
fn real_risks_ask_and_everyday_steps_do_not() {
    let text = include_str!("approve_cases.txt");
    let (mut groups, mut wrong): (Vec<(String, [usize; 2])>, Vec<String>) = (vec![], vec![]);
    let show = std::env::var("APPROVE_SHOW").is_ok();
    for c in cases(text) {
        let got = run(&c);
        let (want, open) = (c.want.trim_end_matches(['~', '+', '-', '?']), c.want.ends_with('~'));
        assert!(matches!(want, "run" | "ask"), "line {}: {}", c.line, c.want);
        let right = matches!((&got, want), (Got::Runs, "run") | (Got::Asks(_), "ask"));
        if groups.last().is_none_or(|g| g.0 != c.group) { groups.push((c.group.clone(), [0; 2])); }
        let g = &mut groups.last_mut().unwrap().1;
        g[0] += 1;
        if right { g[1] += 1; }
        let line = format!("{}:{} want {} got {got:?}\n      {} // {} // {} // {}", c.group, c.line, c.want, c.app, c.said, c.step, c.near.join("; "));
        if show { println!("{}{line}", if right { "ok    " } else { "WRONG " }); }
        if !right { wrong.push(format!("{}{line}", if open { "(known) " } else { "" })); }
    }
    for (g, n) in &groups { println!("{g}: {} of {} right", n[1], n[0]); }
    let sure: Vec<&String> = wrong.iter().filter(|w| !w.starts_with("(known)")).collect();
    println!("wrong: {}", wrong.len());
    for w in &wrong { println!("{w}"); }
    assert!(sure.is_empty(), "{} wrong", sure.len());
}

/// Nobody is there to be asked.
pub(super) struct Alone;
impl Gate for Alone { fn check(&self) -> Result<()> { Ok(()) } fn ask(&self, title: &str, _: &str) -> Result<()> { panic!("auto mode asked {title:?}") } }

/// Auto mode, held against the same table: "+" it goes, "-" it is left out for good, "?" it is left out
/// until the agent says once more that the request needs it.
#[test]
fn auto_mode_asks_nobody() {
    let show = std::env::var("AUTO_SHOW").unwrap_or_default();
    let mut wrong = vec![];
    for c in cases(include_str!("approve_cases.txt")) {
        if c.step.starts_with("told ") { continue; }
        let (mut s, step, ..) = set(&c, false);
        s.auto.store(true, std::sync::atomic::Ordering::SeqCst);
        let first = c.said.contains("ask me") || !s.alone();
        if first { continue; }
        let mut why = String::new();
        let got = match s.run(&step, &Alone) {
            Err(e) if e.starts_with("Not sent: ") => {
                why = e;
                // The same step once more.
                let again = s.run(&step, &Alone);
                if again.as_ref().is_err_and(|e| e.starts_with("Not sent: ")) { '-' } else { '?' }
            }
            Err(e) if e.contains(PRESSED) => '+',
            Err(e) if e.starts_with("Blocked") => 'x',
            Err(e) => { why = e; '!' }
            Ok(_) => '+',
        };
        let marked = c.want.trim_start_matches(|k: char| k.is_ascii_alphabetic()).chars().next().filter(|k| *k != '~');
        // An "ask" has to say what comes of it here.
        let want = marked.unwrap_or(if c.want == "run" { '+' } else { ' ' });
        if show.contains(got) { println!("{got} {}:{} {} // {} // {} // {}\n      {}", c.group, c.line, c.app, c.said, c.step, c.near.join("; "), why.split(". ").next().unwrap_or_default()); }
        if got != want { wrong.push(format!("{}:{} want {want} got {got}\n      {} // {} // {} // {}\n      {why}", c.group, c.line, c.app, c.said, c.step, c.near.join("; "))); }
    }
    for w in &wrong { println!("{w}"); }
    assert!(wrong.is_empty(), "{} wrong", wrong.len());
}

/// Words on a page that a click reaches only by position, in an app that shows no sign of it.
struct Mute { says: &'static str, clicks: Rc<RefCell<Vec<bool>>> }
impl Desktop for Mute {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Google Chrome — Shop".into() }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![node(1, &format!("text {}", self.says), [500., 600., 140., 32.])]) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn own_mouse(&self) -> Option<bool> { Some(false) }
    fn click_at(&mut self, _: f64, _: f64, borrow: bool) -> Result<()> { self.clicks.borrow_mut().push(borrow); Ok(()) }
}
#[test]
fn what_the_person_allowed_is_clicked_once() {
    for (says, asks, clicks) in [("Pay now", 1, vec![false]), ("Show more", 0, vec![false, true])] {
        let done = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(Mute { says, clicks: done.clone() }), true);
        s.approve = Approve::Risky;
        s.observe(None, &Allow).unwrap();
        let (yes, id) = (Ask::new(true), s.node_ids[0]);
        let v = s.run(&Step::Click { id, expect: None }, &yes).unwrap();
        assert_eq!((yes.1.borrow().len(), &*done.borrow()), (asks, &clicks), "{says}: {v}");
        assert_eq!(v["note"].as_str().is_some_and(|n| n.contains("not repeated")), asks == 1, "{v}");
        if asks == 0 { continue; }
        // Allowed a second time, it goes out the way that every app takes. Once more.
        done.borrow_mut().clear();
        let id = s.node_ids[0];
        s.run(&Step::Click { id, expect: None }, &yes).unwrap();
        assert_eq!((yes.1.borrow().len(), &*done.borrow()), (2, &vec![true]));
    }
}
