//! What one thing on the screen can be told to do: a message, a file, a row, a post. Its commands stand in
//! a menu of its own. People get at it by pointing at the thing and pressing what comes up beside it, or by
//! a right-click. `menu 31 "Delete message"` is all of that in one step: it brings the menu up, chooses in
//! it, and answers what is asked then ("Delete this message?").
//!
//! Only what surely belongs to that one thing is pressed, and each press goes the way of every other one:
//! what has consequences is held against the request, and asked about, where it always is.
use super::{menus::{beyond, words}, rank::stem, verify::BACK, *};

/// What apps call it when something is taken away.
const AWAY: &[&str] = &["delete", "remove", "unsend", "erase", "trash"];
/// Words with which such a command says no more than that.
const SLIGHT: &[&str] = &["for", "everyone", "everybody", "me", "you", "this", "the", "it", "a", "an", "my", "from", "here", "permanently", "forever", "now", "to", "move", "selected"];
/// What a menu can belong to: "Delete" in it is the same as "Delete message".
const THINGS: &[&str] = &["message", "comment", "post", "reply", "file", "folder", "item", "chat", "conversation", "mail", "email", "event", "note", "task", "card", "row", "photo", "picture", "image", "video", "link", "document", "text", "tweet",
    "thread", "entry", "line", "song", "track", "page", "bookmark", "recording", "attachment"];
/// Words that a title may leave out, or have more of, and still say the same.
const SMALL: &[&str] = &["a", "an", "the", "this", "that", "it", "as", "to", "of", "in", "on", "my", "selected"];
/// From here on a title says where, and no longer what.
const WHERE: &[&str] = &["to", "in", "from", "for", "with", "into", "at"];
/// Answers to a question that has no word of its own for it.
const YES: &[&str] = &["ok", "okay", "yes", "confirm", "continue", "proceed"];

fn away(w: &str) -> bool { AWAY.contains(&w) }
fn has(list: &[String], w: &str) -> bool { list.iter().any(|x| stem(x) == stem(w)) }
/// What it is about, and then where, to whom or how.
fn parts(w: &[String]) -> (&[String], &[String]) { w.split_at(w.iter().skip(1).position(|w| WHERE.contains(&w.as_str())).map_or(w.len(), |i| i + 1)) }

/// How far the title of a command is from what was asked for: 0 where both say the same, None where it is
/// something else. `harm`: it has consequences, so it may say nothing more than that.
fn far(title: &str, want: &str, harm: bool) -> Option<usize> {
    let (all, want) = (words(title), words(want));
    if all.is_empty() || want.is_empty() { return None; }
    // Pages write its key after it: "Delete message… delete", "Copy ⌘C".
    let key = |w: &String| w.chars().count() == 1 || matches!(w.as_str(), "ctrl" | "control" | "cmd" | "command" | "alt" | "option" | "shift" | "meta" | "del" | "delete" | "backspace" | "esc" | "escape" | "enter" | "return" | "tab" | "space");
    let mut bare = all.clone();
    while bare.len() > 1 && bare.last().is_some_and(key) { bare.pop(); }
    let as_near = |t: &[String]| -> Option<usize> {
        if t == want.as_slice() { return Some(0); }
        let ((what, place), (wanted, wanted_place)) = (parts(t), parts(&want));
        let takes = t.iter().any(|w| away(w));
        let other_word = if has(what, &want[0]) { 0 } else if away(&want[0]) && takes { 1 } else { return None };
        let missing: Vec<&String> = wanted[1..].iter().filter(|w| !has(what, w)).chain(wanted_place.iter().filter(|w| !has(t, w))).filter(|w| !SMALL.contains(&w.as_str())).collect();
        if missing.iter().any(|w| !THINGS.iter().any(|t| stem(t) == stem(w)) && !away(w)) { return None; }
        let more = |list: &[String]| list.iter().filter(|w| !has(&want, w) && !away(w)).cloned().collect::<Vec<String>>();
        let (object, rest) = (more(what), more(place));
        let slight = |w: &String| SLIGHT.contains(&w.as_str());
        let thing = |w: &String| THINGS.iter().any(|t| stem(t) == stem(w));
        // "Delete chat" is not "Delete" of a message in it.
        let holder = |w: &String| ["chat", "conversation", "thread", "folder", "channel", "group", "playlist", "album"].iter().any(|t| stem(t) == stem(w));
        // "Copy link" is not "Copy message".
        if !missing.is_empty() && object.iter().any(|w| !slight(w) && !SMALL.contains(&w.as_str())) { return None; }
        let extra: Vec<&String> = object.iter().chain(&rest).collect();
        if harm || takes {
            let heavy = extra.iter().filter(|w| !slight(w)).count();
            if heavy > 0 && !(heavy == 1 && want.len() == 1 && object.iter().any(|w| thing(w) && !holder(w))) { return None; }
        } else if extra.len() > 3 || beyond(t, &want) { return None; }
        Some(other_word + missing.len() + extra.iter().map(|w| if thing(w) || SMALL.contains(&w.as_str()) || slight(w) { 1 } else { 2 }).sum::<usize>())
    };
    as_near(&all).or_else(|| if bare.len() < all.len() { as_near(&bare).map(|n| n + 1) } else { None })
}

/// Does this button bring up a menu of more commands, by what it is called?
fn more(n: &Node) -> bool {
    const LEADS: &[&str] = &["action", "actions", "option", "options", "menu", "overflow", "kebab", "aktionen", "optionen", "menü", "acciones", "opciones", "menú", "azioni", "opzioni", "acties", "opties", "ações", "opções", "अधिक", "メニュー", "更多"];
    const OTHER: &[&str] = &["main", "navigation", "nav", "account", "user", "profile", "app", "apps", "site", "sidebar", "settings", "sort", "filter", "view", "display", "share", "format", "text", "column", "columns", "emoji", "language", "hamburger", "start", "context"];
    if !button(n) { return false; }
    let name = n.name.trim();
    if !name.is_empty() && name.chars().all(|c| matches!(c, '.' | '…' | '⋯' | '⋮' | '•' | '︙' | '·' | '∙' | ' ')) { return true; }
    let w = words(name);
    match w.as_slice() {
        [one] if matches!(one.as_str(), "more" | "mehr" | "más" | "plus" | "altro" | "meer" | "mais") => true,
        _ => w.iter().take(4).any(|w| LEADS.contains(&w.as_str())) && (w.first().is_some_and(|w| w == "context") || !w.iter().any(|w| OTHER.contains(&w.as_str()))),
    }
}
fn button(n: &Node) -> bool { n.click && n.enabled && !n.edit && !n.toolbar && !matches!(n.role.as_str(), "link" | "text" | "heading" | "image") && n.rect.is_some_and(|r| r[2] > 1. && r[3] > 1.) }
fn in_menu(n: &Node) -> bool { n.layer == Some("menu") || n.role.starts_with("menuitem") }
fn holds(a: [f64; 4], b: [f64; 4]) -> bool { b[0] >= a[0] - 1. && b[1] >= a[1] - 1. && b[0] + b[2] <= a[0] + a[2] + 1. && b[1] + b[3] <= a[1] + a[3] + 1. }

/// What is there now and was not before, as places in `now`. A page that is drawn anew gives the same
/// things out again under other names. `shift`: how far the page has moved meanwhile; with it what came
/// here from elsewhere counts too, as the one bar of buttons does that goes from message to message.
fn come(was: &[Node], now: &[Node], shift: Option<[f64; 2]>) -> Vec<usize> {
    let old: HashMap<&str, &Node> = was.iter().map(|n| (n.key.as_str(), n)).collect();
    let near = |a: Option<[f64; 4]>, b: Option<[f64; 4]>, by: [f64; 2]| match (a, b) { (Some(a), Some(b)) => (a[0] + by[0] - b[0]).abs() <= 4. && (a[1] + by[1] - b[1]).abs() <= 4., (None, None) => true, _ => false };
    let by = shift.unwrap_or_default();
    (0..now.len()).filter(|&i| {
        let n = &now[i];
        match old.get(n.key.as_str()) {
            Some(o) => shift.is_some() && !near(o.rect, n.rect, by),
            None => !was.iter().any(|o| o.role == n.role && o.name == n.name && (near(o.rect, n.rect, by) || near(o.rect, n.rect, [0.; 2]))),
        }
    }).collect()
}
/// The commands among them. Where some are in a menu, only those are.
fn commands(now: &[Node], new: Vec<usize>) -> Vec<usize> {
    let all: Vec<usize> = new.into_iter().filter(|&i| !now[i].edit && (now[i].click || now[i].role.starts_with("menuitem")) && !now[i].name.trim().is_empty()).collect();
    let menu: Vec<usize> = all.iter().copied().filter(|&i| in_menu(&now[i])).collect();
    let all = if menu.is_empty() { all } else { menu };
    // The row of a menu and the button in it are one and the same.
    all.iter().enumerate().filter(|(k, &i)| !all[..*k].iter().any(|&j| now[j].name.trim() == now[i].name.trim() && now[j].rect.zip(now[i].rect).is_some_and(|(a, b)| holds(a, b) || holds(b, a)))).map(|(_, &i)| i).collect()
}
/// Buttons that come up when it is pointed at hang at the right end of a thing, over it or on its upper
/// edge. Some chats put them to the left of what one has written oneself.
fn hangs_on(thing: [f64; 4], b: [f64; 4]) -> bool {
    let middle = b[1] + b[3] / 2.;
    middle >= thing[1] - 45. && middle <= thing[1] + thing[3] + 12. && b[0] + b[2] > thing[0] - 160.
}

/// Titles as they are told to the model.
fn listed(nodes: &[Node], which: &[usize]) -> String {
    let mut out = which.iter().take(16).map(|&i| format!("{:?}{}", clip(&flat(nodes[i].name.trim()), 50), if nodes[i].enabled { "" } else { " (greyed out)" })).collect::<Vec<_>>().join(", ");
    if which.len() > 16 { out.push_str(" and more"); }
    out
}

/// What came of looking for the menu in one way.
enum Way {
    /// It is open, and these are its commands.
    Menu(Vec<usize>),
    /// The command itself is a button there.
    Button(usize),
    Nothing,
}
/// What an app wants to know before it takes something away.
enum Asks { Nothing, This(usize), Which(Vec<usize>), Another, Fields }

impl Session {
    /// `menu 31 "Delete message"`: choose that command of this one thing.
    pub(super) fn own_command(&mut self, id: usize, want: &str, text: &str, gate: &dyn Gate) -> Result<Value> {
        let app_before = self.desk.app();
        let mut thing = match self.index(id) {
            Ok(i) => self.nodes[i].clone(),
            Err(e) => self.seen(id).map(|s| Node { rect: Some(s.rect), ..Node::new("", "text", &s.text, "") }).ok_or(e)?,
        };
        if thing.toolbar { return Err(format!("{} belongs to the browser and has no such menu. Take the thing on the page.", self.label(id))); }
        if self.mode != Mode::Run {
            let probe = Node { click: true, ..Node::new("", "menuitem", want, "") };
            let risk = risk::assess(&Op::Click, Some(&probe), &self.nodes, &self.desk.app(), self.ordered());
            return self.preview(&self.nodes.clone(), &risk, gate);
        }
        if let Ok(i) = self.index(id) {
            self.bring_into_view(i, gate)?;
            let fresh = &self.nodes[self.index(id)?];
            thing.check_item(fresh)?;
            thing = fresh.clone();
        }
        if thing.rect.is_none_or(|r| r[2] <= 1. || r[3] <= 1.) { return Err(format!("{} has no place on the screen. Scroll it into view first.", self.label(id))); }
        // One that is open already may be that of something else.
        if self.nodes.iter().any(|n| in_menu(n) && !n.toolbar && n.layer == Some("menu") && far(&n.name, want, false).is_some()) && !in_menu(&thing) {
            self.deliver(None, &Op::Key("escape".into()))?;
            self.last_act = Some(Instant::now());
            gate.sleep(Duration::from_millis(150))?;
            let now = self.read(gate)?;
            self.adopt(now);
            if thing.list_item() {
                let fresh = &self.nodes[self.index(id)?];
                thing.check_item(fresh)?;
                thing = fresh.clone();
            }
        }
        let first = self.nodes.clone();
        self.whose = Some(clip(&flat(thing.name.trim()), 60)).filter(|n| !n.is_empty());
        let done = self.in_its_menu(&thing, want, &first, text, gate);
        self.whose = None;
        match done {
            Ok((verified, note)) => {
                let (after, note) = (self.nodes.clone(), self.disclosure.mask(&note));
                Ok(self.came_out(&first, after, verified, Some(note), &app_before))
            }
            Err(e) => {
                // Nothing of ours stays open. After a stop there is no more of this.
                let _ = self.put_away(&first, gate);
                Err(self.disclosure.mask(&e))
            }
        }
    }

    fn in_its_menu(&mut self, thing: &Node, want: &str, first: &[Node], text: &str, gate: &dyn Gate) -> Result<(bool, String)> {
        // The thing is the button with the menu.
        if matches!(thing.role.as_str(), "menubutton" | "popup" | "menuitem") || more(thing) {
            let at = self.nodes.iter().position(|n| n.key == thing.key).ok_or("It is gone from the screen.")?;
            self.press_open(at, text, gate)?;
            let items = self.come_up(first, thing, 800, gate)?;
            if items.is_empty() { return Err("No menu came of it. Look at the current elements.".into()); }
            return self.choose_in(thing, first, items, want, text, gate);
        }
        let (mut offered, mut thing) = (vec![], thing.clone());
        // What the right-click did to the page, such as a first press in it, may be what the pointer needed.
        for way in [0, 1, 2, 1] {
            // It may lie elsewhere by now: a new message pushes the others up.
            if let Some(n) = self.nodes.iter().find(|n| n.key == thing.key && n.name == thing.name).filter(|n| n.rect.is_some()) { thing = n.clone(); }
            let thing = &thing;
            let found = match way {
                0 => self.on_its_row(thing, want, first, text, gate)?,
                1 if self.desk.own_mouse() == Some(true) && offered.is_empty() => self.pointed(thing, want, first, &mut offered, text, gate)?,
                2 => self.right_clicked(thing, first, text, gate)?,
                _ => Way::Nothing,
            };
            match found {
                Way::Menu(items) => return self.choose_in(thing, first, items, want, text, gate),
                Way::Button(at) => return self.take_command(thing, first, at, want, text, gate),
                Way::Nothing => {}
            }
        }
        let mut e = "A menu of its own did not come up, neither by pointing at it nor by a right-click.".to_string();
        if !offered.is_empty() { e.push_str(&format!(" Pointing at it brought only: {}.", offered.join(", "))); }
        // One that stands near it all the time, where nothing proves that it is its own.
        // A button in a line with words of its own belongs to that line.
        let line = |a: [f64; 4], b: [f64; 4]| (a[1] + a[3] / 2. - b[1] - b[3] / 2.).abs() < a[3].min(b[3]) / 2.;
        let others = |i: usize| self.nodes[i].rect.is_some_and(|at| !thing.rect.is_some_and(|r| line(at, r)) && self.nodes.iter().any(|n| n.role == "text" && !n.toolbar && !n.name.trim().is_empty() && n.rect.is_some_and(|r| line(at, r))));
        let near: Vec<String> = (0..self.nodes.len()).filter(|&i| more(&self.nodes[i]) && !others(i) && self.nodes[i].rect.zip(thing.rect).is_some_and(|(b, r)| b[1] + b[3] > r[1] - 90. && b[1] < r[1] + r[3] + 40.))
            .take(3).map(|i| format!("#{} {:?}", self.node_ids[i], clip(&flat(&self.nodes[i].name), 40))).collect();
        if !near.is_empty() { e.push_str(&format!(" Near it is {}: with the id of the one that belongs to it, menu <id> {want:?} opens that one.", near.join(", "))); }
        // Neither can it be opened, nor is there more of the page: what is wanted is nowhere here.
        self.nowhere = !thing.click && offered.is_empty() && near.is_empty() && !self.truncation.truncated && self.truncation.above + self.truncation.below == 0;
        Err(e)
    }

    /// The nearest of these, and whether several are as near.
    fn nearest(&self, among: &[usize], want: &str) -> Result<Option<usize>> {
        let app = self.desk.app();
        let mut fits: Vec<(usize, usize)> = among.iter().filter_map(|&i| {
            let n = &self.nodes[i];
            let harm = risk::assess(&Op::Click, Some(n), &[], &app, false) != Risk::Safe;
            Some((far(&n.name, want, harm)?, i))
        }).collect();
        let Some(least) = fits.iter().map(|(n, _)| *n).min() else { return Ok(None) };
        fits.retain(|(n, _)| *n == least);
        match fits[..] {
            [(_, one)] => Ok(Some(one)),
            _ => Err(format!("{want:?} can be {}. Say which.", listed(&self.nodes, &fits.iter().map(|(_, i)| *i).collect::<Vec<_>>()))),
        }
    }

    /// A button that is there all the time, on that very row and after it. One before it may be that of a
    /// list at the side, where "Delete" takes the whole conversation away.
    fn on_its_row(&mut self, thing: &Node, want: &str, first: &[Node], text: &str, gate: &dyn Gate) -> Result<Way> {
        let Some(r) = thing.rect.filter(|_| !thing.name.trim().is_empty()) else { return Ok(Way::Nothing) };
        let says = format!("beside {:?}", clip(thing.name.trim(), 60));
        let near = super::follow::owners(&self.nodes);
        let after = |b: [f64; 4]| { let y = b[1] + b[3] / 2.; y > r[1] - 12. && y < r[1] + r[3] + 12. && b[0] + b[2] / 2. > r[0] };
        let mut own: Vec<usize> = (0..self.nodes.len()).filter(|&i| button(&self.nodes[i]) && near[i].as_deref() == Some(says.as_str()) && self.nodes[i].rect.is_some_and(after)).collect();
        // In a row or a card of its own.
        if own.is_empty() && !matches!(thing.role.as_str(), "text" | "button" | "link") && r[3] < 400. { own = (0..self.nodes.len()).filter(|&i| button(&self.nodes[i]) && self.nodes[i].key != thing.key && self.nodes[i].rect.is_some_and(|b| holds(r, b))).collect(); }
        if let Some(at) = self.nearest(&own, want)? { return Ok(Way::Button(at)); }
        let leads: Vec<usize> = own.into_iter().filter(|&i| more(&self.nodes[i])).collect();
        let [at] = leads[..] else { return Ok(Way::Nothing) };
        self.press_open(at, text, gate)?;
        let items = self.come_up(first, thing, 800, gate)?;
        Ok(if items.is_empty() { Way::Nothing } else { Way::Menu(items) })
    }

    /// Point at it and see which buttons come up on it.
    fn pointed(&mut self, thing: &Node, want: &str, first: &[Node], offered: &mut Vec<String>, text: &str, gate: &dyn Gate) -> Result<Way> {
        let Some((part, true)) = self.goal(thing, false) else { return Ok(Way::Nothing) };
        let at = (part[0] + (part[2] / 2.).min(40.), part[1] + part[3] / 2.);
        if let Some(other) = self.hidden_by(thing, at, gate)? { return Err(format!("It is covered by {:?}. Deal with that first.", clip(&flat(&other), 60))); }
        let there = |s: &Self, r: [f64; 4]| s.nodes.iter().any(|n| more(n) && n.rect.is_some_and(|b| hangs_on(r, b)));
        // A bar of buttons may show already where the pointer was last, and be that of its neighbour. What
        // does not go away with the pointer was there all the time, and will not count as new.
        if there(self, part) {
            let Some(win) = self.desk.bounds() else { return Ok(Way::Nothing) };
            self.point((win[0] + win[2] / 2., win[1] + 3.), gate)?;
            let begun = Instant::now();
            while there(self, part) {
                if begun.elapsed() > Duration::from_millis(300) { break; }
                gate.sleep(Duration::from_millis(30))?;
                let now = self.read(gate)?;
                self.adopt(now);
            }
        }
        let was = self.nodes.clone();
        self.show.aim(part, text);
        self.show.pause();
        self.point(at, gate)?;
        let (mut begun, mut last, mut most) = (Instant::now(), 0, 400);
        let new = loop {
            gate.sleep(Duration::from_millis(30))?;
            let now = self.read(gate)?;
            self.adopt(now);
            let new: Vec<usize> = come(&was, &self.nodes, Some(self.slid_by(&was, thing))).into_iter().filter(|&i| button(&self.nodes[i]) && self.nodes[i].rect.is_some_and(|b| hangs_on(part, b))).collect();
            if !new.is_empty() && new.len() == last { break new; }
            if begun.elapsed() > Duration::from_millis(most) {
                // Nobody was in that window before us, and it does not know of our pointer yet.
                if !new.is_empty() || !{ self.input_target(None)?; self.desk.knock(at)? } { break new; }
                self.point(at, gate)?;
                (begun, most) = (Instant::now(), 700);
            }
            last = new.len();
        };
        if new.is_empty() { return Ok(Way::Nothing); }
        // Another one lies there now, and those buttons are its own.
        if !self.lies_at(thing, at) { return Ok(Way::Nothing); }
        if let Some(at) = self.nearest(&new, want)? { return Ok(Way::Button(at)); }
        let leads: Vec<usize> = new.iter().copied().filter(|&i| more(&self.nodes[i])).collect();
        let menus: Vec<usize> = new.iter().copied().filter(|&i| matches!(self.nodes[i].role.as_str(), "menubutton" | "popup")).collect();
        let lead = match (&leads[..], &menus[..]) { ([at], _) | ([], [at]) => *at, _ => { *offered = new.iter().map(|&i| format!("#{} {:?}", self.node_ids[i], clip(&flat(&self.nodes[i].name), 40))).collect(); return Ok(Way::Nothing); } };
        // Only what comes after the press is its menu: the bar with that button was there before it.
        let bar = self.nodes.clone();
        self.press_open(lead, text, gate)?;
        let items = self.come_up(&bar, thing, 800, gate)?;
        Ok(if items.is_empty() || !self.lies_at(thing, at) { self.put_away(first, gate)?; Way::Nothing } else { Way::Menu(items) })
    }

    /// Its own menu by a right-click. A browser has one too: that one can do nothing for the thing.
    fn right_clicked(&mut self, thing: &Node, first: &[Node], text: &str, gate: &dyn Gate) -> Result<Way> {
        let was = self.nodes.clone();
        let Some((part, true)) = self.goal(thing, false) else { return Err("It is out of view. Scroll to it first.".into()) };
        let at = (part[0] + part[2] / 2., part[1] + part[3] / 2.);
        if let Some(other) = self.hidden_by(thing, at, gate)? { return Err(format!("It is covered by {:?}. Deal with that first.", clip(&flat(&other), 60))); }
        self.show.aim(part, text);
        self.show.pause();
        let own = self.desk.own_gestures();
        for lent in [false, true] {
            if lent && (!own || !self.may_borrow()) { break; }
            gate.check()?;
            self.check_instance()?;
            self.show.press(part);
            self.desk.lend(lent || !own);
            let done = self.guarded_gesture(Gesture::RightClick, at, None, gate);
            self.desk.lend(false);
            done.map_err(|e| format!("{UNKNOWN} ({e})"))?;
            self.last_act = Some(Instant::now());
            self.menu_open = true;
            let items = self.come_up(&was, thing, 700, gate)?;
            if items.is_empty() { continue; }
            if !lent && own { self.reacted(); }
            let (browsers, own): (Vec<usize>, Vec<usize>) = items.into_iter().partition(|&i| self.nodes[i].toolbar);
            if !own.is_empty() && self.lies_at(thing, at) { return Ok(Way::Menu(own)); }
            if !own.is_empty() { self.put_away(first, gate)?; break; }
            if !browsers.is_empty() { self.put_away(first, gate)?; break; }
        }
        self.menu_open = false;
        Ok(Way::Nothing)
    }

    /// Is it still this that lies at that point? Behind a menu some pages say nothing of the rest: then there is
    /// nothing against it.
    fn lies_at(&self, thing: &Node, at: Point) -> bool {
        let same: Vec<[f64; 4]> = self.nodes.iter().filter(|n| if thing.name.trim().is_empty() { n.key == thing.key } else { n.name == thing.name && n.role == thing.role }).filter_map(|n| n.rect).collect();
        same.is_empty() || same.iter().any(|r| at.0 >= r[0] - 2. && at.0 <= r[0] + r[2] + 2. && at.1 >= r[1] - 2. && at.1 <= r[1] + r[3] + 2.)
    }
    /// Our own pointer goes there, and stays.
    fn point(&mut self, at: Point, gate: &dyn Gate) -> Result<()> {
        gate.check()?;
        self.check_instance()?;
        self.guarded_gesture(Gesture::Hover, at, None, gate).map_err(|e| format!("{UNKNOWN} ({e})"))?;
        self.last_act = Some(Instant::now());
        Ok(())
    }
    /// Press what only brings up a menu.
    fn press_open(&mut self, at: usize, text: &str, gate: &dyn Gate) -> Result<()> {
        let n = self.nodes[at].clone();
        if let Some((part, true)) = self.goal(&n, false) {
            self.show.aim(part, text);
            self.show.pause();
            self.show.press(part);
            self.show.release();
        }
        gate.check()?;
        self.check_instance()?;
        self.deliver(Some(at), &Op::Click).map_err(|e| format!("{UNKNOWN} ({e})"))?;
        self.last_act = Some(Instant::now());
        Ok(())
    }
    /// How far the page has moved since then, by where the thing is.
    fn slid_by(&self, was: &[Node], thing: &Node) -> [f64; 2] {
        let at = |v: &[Node]| v.iter().find(|n| n.key == thing.key).and_then(|n| n.rect);
        at(was).zip(at(&self.nodes)).map_or([0.; 2], |(a, b)| [b[0] - a[0], b[1] - a[1]])
    }
    /// The commands that have come up since then, once no more of them come.
    fn come_up(&mut self, was: &[Node], thing: &Node, most: u64, gate: &dyn Gate) -> Result<Vec<usize>> {
        let (begun, mut last) = (Instant::now(), 0);
        loop {
            gate.sleep(Duration::from_millis(30))?;
            let late = begun.elapsed() >= Duration::from_millis(most);
            match self.sync_instance().and_then(|_| self.read(gate)) { Ok(now) => self.adopt(now), Err(_) if !late => { gate.check()?; continue } Err(e) => return Err(format!("{UNKNOWN} ({e})")) }
            let by = self.slid_by(was, thing);
            let new: Vec<usize> = come(was, &self.nodes, None).into_iter().filter(|&i| !self.nodes[i].toolbar || in_menu(&self.nodes[i]))
                .filter(|&i| by == [0.; 2] || in_menu(&self.nodes[i]) || !was.iter().any(|o| o.name == self.nodes[i].name && o.role == self.nodes[i].role)).collect();
            let items = commands(&self.nodes, new);
            if !items.is_empty() && items.len() == last || late { return Ok(items); }
            last = items.len();
        }
    }
    /// What lies over it at this point, if that is something else.
    fn hidden_by(&mut self, thing: &Node, at: Point, gate: &dyn Gate) -> Result<Option<String>> {
        if let Some(other) = self.over(thing, at, gate)? { return Ok(Some(other)); }
        let Some(there) = self.desk.hit(at.0, at.1).filter(|n| !n.name.trim().is_empty()) else { return Ok(None) };
        let set = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect::<HashSet<String>>();
        let (own, here) = (set(&format!("{} {}", thing.name, thing.value)), set(&format!("{} {}", there.name, there.value)));
        // What holds it, or is a part of it, may be called anything.
        let apart = there.rect.zip(thing.rect).is_some_and(|(a, b)| !holds(a, b) && !holds(b, a));
        Ok((apart && !own.is_empty() && !here.is_empty() && own.is_disjoint(&here)).then(|| there.name.clone()))
    }
    /// Close what came up, if it is still there. Escape means something else in many apps as soon as there
    /// is nothing left to close.
    fn put_away(&mut self, was: &[Node], gate: &dyn Gate) -> Result<()> {
        self.menu_open = false;
        let now = self.read(gate)?;
        let open = |now: &[Node]| come(was, now, None).into_iter().any(|i| in_menu(&now[i]) || now[i].layer == Some("dialog"));
        if open(&now) {
            self.deliver(None, &Op::Key("escape".into()))?;
            self.last_act = Some(Instant::now());
            for _ in 0..8 {
                gate.sleep(Duration::from_millis(40))?;
                let now = self.read(gate)?;
                let still = open(&now);
                self.adopt(now);
                if !still { break; }
            }
        } else { self.adopt(now); }
        Ok(())
    }

    /// Choose in the menu that is open: the command itself, or the way to it, "Open With > Preview".
    fn choose_in(&mut self, thing: &Node, first: &[Node], mut items: Vec<usize>, want: &str, text: &str, gate: &dyn Gate) -> Result<(bool, String)> {
        let way: Vec<&str> = want.split(['>', '→', '›', '▸', '»']).map(str::trim).filter(|p| !p.is_empty()).collect();
        let Some((last, above)) = way.split_last() else { return Err("Which command? Use: menu <id> \"Delete message\"".into()) };
        for part in above.iter().map(Some).chain([None]) {
            if let Some(at) = self.nearest(&items, last)? { return self.take_command(thing, first, at, last, text, gate); }
            let Some(at) = part.map(|p| self.nearest(&items, p)).transpose()?.flatten() else { break };
            let (was, id) = (self.nodes.clone(), self.node_ids[at]);
            self.run_inner(&Step::Click { id, expect: None }, text, gate)?;
            items = self.come_up(&was, thing, 800, gate)?;
        }
        Err(format!("Its menu has no {last:?}, only: {}.", listed(&self.nodes, &items)))
    }

    /// Press the command, and see it through.
    fn take_command(&mut self, thing: &Node, first: &[Node], at: usize, want: &str, text: &str, gate: &dyn Gate) -> Result<(bool, String)> {
        let (it, was) = (self.nodes[at].clone(), self.nodes.clone());
        let title = clip(&flat(it.name.trim()), 60);
        if !it.enabled { return Err(format!("{title:?} is greyed out in its menu, so nothing was done.")); }
        let done = self.run_inner(&Step::Click { id: self.node_ids[at], expect: None }, &format!("{title} — {text}"), gate)?;
        self.menu_open = false;
        let verified = done["verified"] == true;
        let mut note = format!("Chose {title:?} in its menu.");
        if !words(&it.name).iter().chain(&words(want)).any(|w| away(w)) {
            // "Rename…" opens something to go on in.
            if it.name.trim_end().ends_with(['…', '.']) {
                let begun = Instant::now();
                while begun.elapsed() < Duration::from_millis(700) && !come(&was, &self.nodes, None).iter().any(|&i| !self.nodes[i].toolbar && !in_menu(&self.nodes[i])) {
                    gate.sleep(Duration::from_millis(40))?;
                    let now = self.read(gate)?;
                    self.adopt(now);
                }
            }
            return Ok((verified, note));
        }
        let (mut begun, mut most, mut answered) = (Instant::now(), 1500, false);
        loop {
            let asks = self.asked_after(&was, thing, first);
            match asks {
                Asks::This(at) if !answered => {
                    let button = clip(&flat(self.nodes[at].name.trim()), 60);
                    self.run_inner(&Step::Click { id: self.node_ids[at], expect: None }, &format!("{button} — {text}"), gate)?;
                    note = format!("Chose {title:?} in its menu, and {button:?} in the question that came.");
                    (begun, most, answered) = (Instant::now(), 2500, true);
                    continue;
                }
                Asks::Which(all) if !answered => return Ok((true, format!("{note} Now it asks, and it is not done yet: {}. Click the one that is meant.", listed(&self.nodes, &all)))),
                Asks::Another if !answered => return Err("The question that came is about something else than this, so nothing was taken away.".into()),
                Asks::Fields if !answered => return Ok((true, format!("{note} It wants something filled in first; it is not done yet."))),
                Asks::Nothing if self.gone(thing, first) => return Ok((true, format!("{note} It is gone now."))),
                _ => {}
            }
            if begun.elapsed() > Duration::from_millis(most) { return Ok((false, format!("{note} But it is still listed: look whether it went through."))); }
            gate.sleep(Duration::from_millis(40))?;
            match self.sync_instance().and_then(|_| self.read(gate)) { Ok(now) => self.adopt(now), Err(_) => gate.check()? }
        }
    }

    /// Is that thing not there any more, while the page around it is? Behind a dialog some pages say nothing
    /// of all the rest.
    fn gone(&self, thing: &Node, first: &[Node]) -> bool {
        let same = |v: &[Node]| if thing.name.trim().is_empty() { v.iter().filter(|n| n.key == thing.key).count() } else { v.iter().filter(|n| n.role == thing.role && n.name == thing.name).count() };
        let now: HashSet<(&str, &str)> = self.nodes.iter().map(|n| (n.role.as_str(), n.name.as_str())).collect();
        let around: Vec<&Node> = first.iter().filter(|n| !n.toolbar && !in_menu(n) && n.name != thing.name && !n.name.trim().is_empty()).collect();
        same(&self.nodes) < same(first) && around.iter().filter(|n| now.contains(&(n.role.as_str(), n.name.as_str()))).count() * 2 >= around.len()
    }

    /// The question that an app asks before it takes something away, and which button says yes to it.
    fn asked_after(&self, was: &[Node], thing: &Node, first: &[Node]) -> Asks {
        let new: Vec<usize> = come(was, &self.nodes, None).into_iter().filter(|&i| !self.nodes[i].toolbar).collect();
        let says = |i: usize| words(&self.nodes[i].name);
        let buttons: Vec<usize> = new.iter().copied().filter(|&i| { let n = &self.nodes[i]; n.click && n.enabled && !n.edit && !n.name.trim().is_empty() && !matches!(n.role.as_str(), "checkbox" | "radio" | "switch" | "text" | "heading" | "image") }).collect();
        let back = |i: usize| BACK.contains(&self.nodes[i].name.trim().to_lowercase().as_str());
        if buttons.is_empty() || !buttons.iter().any(|&i| back(i) || in_menu(&self.nodes[i])) && !new.iter().any(|&i| self.nodes[i].layer == Some("dialog")) { return Asks::Nothing; }
        if new.iter().any(|&i| self.nodes[i].edit) { return Asks::Fields; }
        // It shows what it is about. That has to be this.
        let plain = |s: &str| words(s).join(" ");
        let own = plain(&thing.name);
        let long = |s: &str| s.split(' ').count() >= 2 && s.chars().count() >= 8;
        let quotes: Vec<String> = new.iter().filter(|&&i| !self.nodes[i].click).map(|&i| plain(&self.nodes[i].name)).filter(|q| long(q)).collect();
        let half = |q: &String| { let (a, b): (HashSet<&str>, HashSet<&str>) = (q.split(' ').collect(), own.split(' ').collect()); a.intersection(&b).count() * 2 >= b.len() };
        if long(&own) && !quotes.iter().any(|q| q.contains(&own) || own.contains(q.as_str()) || half(q)) {
            if first.iter().filter(|n| n.role == thing.role && !n.click).map(|n| plain(&n.name)).any(|p| long(&p) && p != own && quotes.iter().any(|q| *q == p || q.contains(&p))) { return Asks::Another; }
        }
        let mut yes: Vec<usize> = buttons.iter().copied().filter(|&i| !back(i) && says(i).iter().any(|w| away(w))).collect();
        // The box itself, or its title, can be pressed too on some pages.
        if yes.iter().any(|&i| self.nodes[i].role == "button") { yes.retain(|&i| self.nodes[i].role == "button"); }
        let plainly: Vec<usize> = buttons.iter().copied().filter(|&i| YES.contains(&self.nodes[i].name.trim().to_lowercase().as_str())).collect();
        match (&yes[..], &plainly[..]) {
            ([at], _) | ([], [at]) => Asks::This(*at),
            ([], _) => Asks::Which(buttons),
            _ => Asks::Which(yes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_goes_by_more_than_one_title() {
        let far = |title: &str, want: &str| far(title, want, risk::assess(&Op::Click, Some(&Node { click: true, ..Node::new("i", "menuitem", title, "") }), &[], "Chat", false) != Risk::Safe);
        // The same, or nearly.
        for (title, want) in [("Delete message…", "Delete message"), ("Delete", "Delete message"), ("Delete message", "Delete"), ("Remove message", "Delete message"), ("Unsend", "Delete message"), ("Delete message… delete", "Delete message"), ("Delete ⌫", "Delete"), ("Move to Trash", "Delete file"),
            ("Move to Bin", "Move to trash"), ("Edit", "Edit message"), ("Edit message E", "Edit message"), ("Mark as unread", "Mark unread"), ("Mark unread", "Mark as unread"), ("Pin to this conversation", "Pin message"), ("Copy link to message", "Copy link"), ("Reply", "Reply in thread"), ("Reply in thread", "Reply"),
            ("Forward message…", "Forward"), ("Rename…", "Rename file"), ("Delete for everyone", "Delete message for everyone"), ("Nachricht löschen…", "Nachricht löschen"), ("Löschen", "löschen"), ("Get Info", "Get info")] {
            assert!(far(title, want).is_some(), "{title:?} for {want:?}");
        }
        // Something else, however much of it is the same.
        for (title, want) in [("Delete conversation", "Delete message"), ("Delete channel", "Delete"), ("Delete all messages", "Delete message"), ("Delete all", "Delete"), ("Remove from favourites", "Delete"), ("Remove reaction", "Delete message"), ("Copy link to message", "Copy message"), ("Copy message", "Copy link"),
            ("Edit channel", "Edit message"), ("Turn off notifications for replies", "Reply"), ("Alle löschen", "Löschen"), ("Nachricht löschen", "Nachricht bearbeiten"), ("Report message", "Delete message"), ("Archive", "Delete"), ("Mark unread", "Mark read"), ("Unpin", "Pin"), ("Delete message and replies", "Delete message")] {
            assert_eq!(far(title, want), None, "{title:?} for {want:?}");
        }
        // The nearer one is taken, and of two that are as near neither.
        assert!(far("Delete", "Delete message") < far("Delete for everyone", "Delete message") && far("Delete for everyone", "Delete message") == far("Delete for me", "Delete message"));
        assert!(far("Edit message", "Edit") < far("Edit notifications", "Edit"));
        assert!(far("Reply", "Reply") < far("Reply in thread", "Reply"));
    }

    #[test]
    fn buttons_that_lead_to_more() {
        let n = |role: &str, name: &str| Node { click: true, rect: Some([0., 0., 20., 20.]), ..Node::new("b", role, name, "") };
        for name in ["More actions", "More", "…", "⋯", "⋮", "...", "More options", "Show options", "Context menu", "Message actions", "More message options", "Actions for this post", "Weitere Aktionen"] { assert!(more(&n("button", name)), "{name}"); }
        for name in ["Main menu", "Account options", "Settings menu", "Show more", "Load more", "See more", "Sort options", "Filter options", "Menu for navigation", "Send", "", "More from Ana", "View options", "Text options"] { assert!(!more(&n("button", name)), "{name}"); }
        assert!(!more(&n("link", "More actions")) && !more(&Node { enabled: false, ..n("button", "More actions") }) && !more(&Node { toolbar: true, ..n("button", "More actions") }));
    }

    #[test]
    fn what_is_new_is_not_what_was_drawn_again() {
        let n = |key: &str, name: &str, y: f64| Node { click: true, rect: Some([10., y, 60., 20.]), ..Node::new(key, "button", name, "") };
        let was = [n("a", "Reply", 10.), n("b", "Reply", 50.), n("bar", "More actions", 10.)];
        // Other marks for the same things; one that came; and the bar that went over to the next row.
        let now = [n("c", "Reply", 10.), n("d", "Reply", 50.), n("bar", "More actions", 50.), n("e", "Pin", 50.)];
        assert_eq!(come(&was, &now, None), [3]);
        assert_eq!(come(&was, &now, Some([0.; 2])), [2, 3]);
        // The whole page went up by 30 when a message came: nothing of it is new.
        let up = [n("a", "Reply", -20.), n("b", "Reply", 20.), n("bar", "More actions", -20.)];
        assert!(come(&was, &up, Some([0., -30.])).is_empty() && come(&was, &up, None).is_empty());
    }
}
