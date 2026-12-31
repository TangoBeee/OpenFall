//! The app's own commands, by name. Whatever a menu holds, from "Export as PDF" to "Rotate Left", is
//! one step from any screen: nothing has to be opened, found or pointed at. The person's own words
//! often name one too, so it is told to the model before it looks for another way.
use super::{rank::stem, *};

/// One command of an app's menus.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Command {
    /// The menus it is in, the outermost first, and then its own title, as the app writes them.
    pub path: Vec<String>,
    /// Its shortcut, as `key` takes one. Empty when it has none.
    pub keys: String,
    /// False while the app greys it out.
    pub enabled: bool,
    /// It has a tick: it is on now.
    pub on: bool,
    /// It only opens a further menu.
    pub opens: bool,
    /// A page, file or window of the person's in a list of such, and nothing the app can do. It can be
    /// chosen by its name and is never listed.
    pub own: bool,
}
impl Command {
    fn title(&self) -> &str { self.path.last().map_or("", String::as_str) }
    /// "File > Export as PDF…"
    fn place(&self) -> String { clip(&flat(&self.path.join(" > ")), 120) }
    // Some menu bars give no shortcut. Judge the title as well, without inventing a key to press.
    fn title_key(&self, app: &str) -> Option<&'static str> {
        match self.says().first()?.as_str() {
            "close" => Some("ctrl+w"),
            "exit" | "quit" => Some("ctrl+q"),
            "paste" if risk::is_terminal(&app.to_lowercase()) => Some("ctrl+v"),
            _ => None,
        }
    }
    fn says(&self) -> Vec<String> { words(self.title()) }
}

/// The words of a title, however it is spelled: "Empty Bin…" is "empty trash" elsewhere, and what was
/// "Preferences" is now "Settings".
pub(super) fn words(title: &str) -> Vec<String> {
    let same = |w: &str| match w {
        "bin" => "trash".into(),
        "preferences" | "prefs" => "settings".into(),
        "centre" => "center".into(),
        "colour" | "colours" => w.replace("colour", "color"),
        "grey" => "gray".into(),
        "favourite" | "favourites" => w.replace("favour", "favor"),
        "minimise" | "maximise" | "customise" | "organise" | "synchronise" | "capitalise" => w.replace("ise", "ize"),
        "fullscreen" => "full screen".into(),
        _ => w.to_string(),
    };
    let plain = title.to_lowercase().replace(['’', '\''], "");
    let split = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && *w != "and").map(same).collect::<Vec<String>>().join(" ");
    split.split_whitespace().map(str::to_string).collect()
}

/// What everyone knows by its shortcut, whatever an app or a language calls it.
const KNOWN: &[(&str, &[&str])] = &[
    ("save", &["cmd+s", "ctrl+s"]),
    ("save as", &["cmd+shift+s", "ctrl+shift+s"]),
    ("open", &["cmd+o", "ctrl+o"]),
    ("new", &["cmd+n", "ctrl+n"]),
    ("print", &["cmd+p", "ctrl+p"]),
    ("undo", &["cmd+z", "ctrl+z"]),
    ("redo", &["cmd+shift+z", "ctrl+shift+z", "ctrl+y"]),
    ("cut", &["cmd+x", "ctrl+x"]),
    ("copy", &["cmd+c", "ctrl+c"]),
    ("paste", &["cmd+v", "ctrl+v"]),
    ("select all", &["cmd+a", "ctrl+a"]),
    ("find", &["cmd+f", "ctrl+f"]),
    ("close", &["cmd+w", "ctrl+w"]),
    ("quit", &["cmd+q", "ctrl+q", "alt+f4"]),
    ("settings", &["cmd+,", "ctrl+,"]),
    ("hide", &["cmd+h"]),
    ("minimize", &["cmd+m"]),
    ("zoom in", &["cmd++", "cmd+=", "ctrl++", "ctrl+="]),
    ("zoom out", &["cmd+-", "ctrl+-"]),
    ("actual size", &["cmd+0", "ctrl+0"]),
    ("full screen", &["cmd+ctrl+f", "f11"]),
];
/// Words that make another command of one: "Close All" is not what "Close" means.
const MORE: &[&str] = &["all", "delete", "remove", "quit", "close", "discard", "empty", "erase", "reset", "clear", "without", "no", "not", "dont", "stop", "send", "revert", "others", "log", "sign", "undo", "redo"];
/// Does this title say one of those, and `said` not?
pub(super) fn beyond(title: &[String], said: &[String]) -> bool { title.iter().any(|w| MORE.contains(&w.as_str()) && !said.contains(w)) }

/// Which of them `said` means: a title, a few words of one, or a way such as "View > Sort By > Name".
/// The error says which there are instead.
fn pick(all: &[Command], said: &str) -> std::result::Result<usize, String> {
    let parts: Vec<Vec<String>> = said.split(['>', '→', '›', '▸', '»']).map(words).filter(|p| !p.is_empty()).collect();
    let Some((last, above)) = parts.split_last() else { return Err("Which command? Use: menu \"Export as PDF\"".into()) };
    let within = |c: &Command| {
        let mut menus = c.path[..c.path.len().saturating_sub(1)].iter().map(|m| words(m));
        above.iter().all(|a| menus.any(|m| m == *a))
    };
    let has = |have: &[String], w: &String| have.iter().any(|h| stem(h) == stem(w));
    // How many words more it says, when it has all of these.
    let extra = |c: &Command| -> Option<usize> {
        let (title, whole) = (c.says(), c.path.iter().flat_map(|p| words(p)).collect::<Vec<_>>());
        if c.own || !last.iter().any(|w| has(&title, w)) || !last.iter().all(|w| has(&whole, w)) { return None; }
        let more: Vec<&String> = title.iter().filter(|t| !has(last, t)).collect();
        (more.len() <= 3 && !beyond(&title, last)).then_some(more.len() + usize::from(!last.iter().all(|w| has(&title, w))))
    };
    let known = KNOWN.iter().find(|(name, _)| words(name) == *last).map(|(_, keys)| *keys);
    let some = |f: &dyn Fn(&Command) -> bool| (0..all.len()).filter(|&i| f(&all[i])).collect::<Vec<usize>>();
    let least = |f: &dyn Fn(&Command) -> bool| {
        let fits: Vec<(usize, usize)> = (0..all.len()).filter(|&i| f(&all[i])).filter_map(|i| Some((extra(&all[i])?, i))).collect();
        let least = fits.iter().map(|(n, _)| *n).min();
        fits.into_iter().filter(|(n, _)| Some(*n) == least).map(|(_, i)| i).collect::<Vec<usize>>()
    };
    let ways: [&dyn Fn() -> Vec<usize>; 6] = [
        &|| some(&|c| c.says() == *last && within(c)),
        &|| some(&|c| !above.is_empty() && c.says() == *last),
        // "Make Upper Case" is "Make Uppercase".
        &|| some(&|c| c.says().concat() == last.concat() && within(c)),
        &|| some(&|c| known.is_some_and(|ks| ks.contains(&c.keys.as_str()))),
        &|| least(&within),
        &|| if above.is_empty() { vec![] } else { least(&|_| true) },
    ];
    let mut opens = None;
    for way in ways {
        let mut hits = way();
        opens = opens.or(hits.iter().copied().find(|&i| all[i].opens));
        for better in [&|i: &usize| !all[*i].opens, &|i: &usize| all[*i].enabled, &|i: &usize| !all[*i].own, &|i: &usize| !all[*i].keys.is_empty()] as [&dyn Fn(&usize) -> bool; 4] {
            if hits.len() > 1 && hits.iter().any(better) { hits.retain(better); }
        }
        hits.retain(|&i| !all[i].opens);
        match hits[..] {
            [] => {}
            [one] => return Ok(one),
            _ => return Err(format!("{said:?} can be {}. Say which.", told(all, &hits))),
        }
    }
    if let Some(i) = opens {
        let below: Vec<usize> = some(&|c| c.path.len() == all[i].path.len() + 1 && c.path.starts_with(&all[i].path) && !c.own);
        if !below.is_empty() { return Err(format!("{said:?} is a menu with {}. Say which.", told(all, &below))); }
    }
    // The nearest there is.
    let mut near: Vec<(usize, usize)> = (0..all.len()).filter(|&i| !all[i].own && !all[i].opens)
        .map(|i| { let title = all[i].says(); (if beyond(&title, last) { 0 } else { last.iter().filter(|w| has(&title, w)).count() }, i) }).filter(|(n, _)| *n > 0).collect();
    near.sort_by_key(|(n, i)| (usize::MAX - n, all[*i].says().len(), *i));
    let near: Vec<usize> = near.into_iter().map(|(_, i)| i).collect();
    let mut menus: Vec<&str> = vec![];
    for c in all { if let Some(m) = c.path.first().filter(|m| !menus.contains(&m.as_str())) { menus.push(m); } }
    Err(if near.is_empty() { format!("No command {said:?} in the menus of this app ({}). Use a listed control or a shortcut.", menus.join(", ")) }
        else { format!("No command {said:?} in the menus of this app. The nearest: {}.", told(all, &near)) })
}

/// Some of them, by their places.
fn told(all: &[Command], which: &[usize]) -> String {
    let mut out = which.iter().take(10).map(|&i| format!("{:?}", all[i].place())).collect::<Vec<_>>().join(", ");
    if which.len() > 10 { out.push_str(" and more"); }
    out
}

/// Words that say little of what is meant.
const COMMON: &[&str] = &["a", "an", "the", "to", "of", "in", "on", "as", "for", "from", "with", "by", "at", "it", "this", "that", "my", "me", "all", "and", "or", "is", "be", "do"];
/// Words of many commands: one of these alone names none.
const WEAK: &[&str] = &["new", "show", "view", "open", "file", "files", "window", "go", "get", "make", "set", "use", "add", "text", "page", "name", "date", "size", "kind", "other", "more", "start", "next", "last", "first", "up", "down",
    "left", "right", "home", "back", "tab", "document", "image", "item", "items", "find", "search", "close", "hide", "help", "select", "move", "edit", "format", "insert", "tools", "check", "play", "list", "type", "table", "app", "email", "mail", "message", "web", "work"];

/// "Window > Full-Screen Tile > Left of Screen": the half of the screen that such a command is for. That one makes
/// a desktop of its own for the window, and what should stand beside it stays behind on the other one; others are
/// grey for a window in full screen.
fn splits(name: &str) -> Option<crate::agent::early_arrange::Place> {
    use crate::agent::early_arrange::Place;
    let (said, last) = (words(name), words(name.rsplit(['>', '→', '›', '▸', '»']).next()?));
    let has = |w: &str| said.iter().any(|s| s == w);
    if !(has("tile") || has("split") || has("move") && has("resize")) || last.iter().any(|w| matches!(w.as_str(), "top" | "bottom" | "quarters" | "return" | "remove")) { return None; }
    // "Left & Right" is for two windows: the one in front takes the first of them.
    last.iter().find_map(|w| match w.as_str() { "left" => Some(Place::Left), "right" => Some(Place::Right), _ => None })
}
/// Do they ask for just that?
fn wants_split(request: &str) -> bool {
    let r = request.to_lowercase().replace('-', " ");
    ["split view", "split screen", "full screen", "fullscreen"].iter().any(|k| r.contains(k))
}
#[test]
fn halves_of_the_screen_are_no_desktop_of_their_own() {
    use crate::agent::early_arrange::Place;
    for (name, place) in [("Window > Full-Screen Tile > Left of Screen", Some(Place::Left)), ("Window > Full Screen Tile > Right of Screen", Some(Place::Right)), ("Tile Window to Left of Screen", Some(Place::Left)),
        ("Window > Move & Resize > Left", Some(Place::Left)), ("Window > Move & Resize > Right & Left", Some(Place::Right)),
        ("Window > Move & Resize > Top Left", None), ("Window > Move & Resize > Return to Previous Size", None), ("Tools > Rotate Left", None), ("Align Left", None), ("Tile", None)] { assert_eq!(splits(name), place, "{name}"); }
    assert!(wants_split("put both in split view") && wants_split("make them full-screen side by side") && !wants_split("put notes on the left half of the screen"));
}

/// Read while the app was not in front, or not quite there yet: then nearly all of them are grey, and
/// that says nothing.
fn dim(all: &[Command]) -> bool { all.iter().filter(|c| !c.enabled).count() * 2 > all.len() }

/// The commands that the words of a request speak of, the best first.
fn fitting<'a>(all: &'a [Command], request: &str, most: usize) -> Vec<&'a Command> {
    let dim = dim(all);
    let request = words(request);
    let said: HashSet<String> = request.iter().filter(|w| !COMMON.contains(&w.as_str())).map(|w| stem(w).to_string()).collect();
    let mut hits: Vec<(usize, usize, usize)> = vec![];
    for (i, c) in all.iter().enumerate().filter(|(_, c)| !c.own && !c.opens) {
        let own: Vec<String> = c.says().into_iter().filter(|w| !COMMON.contains(&w.as_str())).collect();
        let named = |w: &String| said.contains(stem(w));
        let (here, strong) = (own.iter().filter(|w| named(w)).count(), own.iter().any(|w| named(w) && !WEAK.contains(&w.as_str())));
        let above = c.path[..c.path.len() - 1].iter().skip(1).flat_map(|p| words(p)).any(|w| named(&w) && ![COMMON, WEAK].iter().any(|k| k.contains(&w.as_str())));
        if here * 2 < own.len().max(1) || here == 0 || beyond(&own, &request) || !(strong || here > 1 || above) { continue; }
        // One that cannot be chosen yet may be what comes after the next step, if that is what was said.
        if !c.enabled && !dim && (here < own.len() || own.len() < 2 && !strong) { continue; }
        hits.push((here * 3 + usize::from(above) * 2 + usize::from(here == own.len()), own.len() - here, i));
    }
    hits.sort_by_key(|(score, extra, i)| (usize::MAX - score, *extra, *i));
    hits.into_iter().take(most).map(|(_, _, i)| &all[i]).collect()
}

impl Session {
    /// One line with those of the app's commands that the request may mean. None when there are none,
    /// or they have not been read yet: it is not waited for them.
    pub fn commands_for(&mut self, request: &str) -> Option<String> {
        if self.mode != Mode::Run || !self.attached { return None; }
        let all = self.desk.commands(false)?;
        let dim = dim(&all);
        let some: Vec<String> = fitting(&all, request, 6).iter().map(|c| format!("{:?}{}", self.disclosure.mask(&c.place()), if !c.enabled && !dim { ", greyed out until it makes sense" } else if c.on { ", on now" } else { "" })).collect();
        (!some.is_empty()).then(|| if self.show_only() {
            format!("(This app's own menu commands that may fit: {}. Do not run them; point at or describe where the menu is instead.)", some.join("; "))
        } else {
            format!("(This app's own menu commands that may fit: {}. The quickest way: menu \"its name\" runs one at once.)", some.join("; "))
        })
    }

    /// The command that these words name in full, if it can be chosen now and nothing in the window
    /// goes by that name.
    pub fn command_called(&mut self, said: &str, gate: &dyn Gate) -> Option<String> {
        let want = words(said);
        if want.is_empty() || want.len() > 6 || said.contains(['"', '“', ',']) { return None; }
        if !self.attached { self.observe(None, gate).ok()?; }
        let named = |c: &&Command| !c.own && !c.opens && c.says() == want;
        let mut all = match self.desk.commands(false) { Some(all) => all, None => self.desk.commands(true)? };
        if all.iter().find(named)?.enabled == false { all = self.desk.commands(true)?; }
        let mut hits = all.iter().filter(|c| c.enabled && named(c));
        let place = hits.next().filter(|_| hits.next().is_none())?.path.join(" > ");
        self.observe(None, gate).ok()?;
        self.only(said, false).is_none().then_some(place)
    }

    /// `menu "Export as PDF"`: choose that command of the app, whatever is on screen.
    pub(super) fn command(&mut self, name: &str, text: &str, gate: &dyn Gate) -> Result<Value> {
        if let Some(place) = splits(name).filter(|_| self.mode == Mode::Run && !wants_split(&self.user_request)) {
            self.show.status(text);
            let app = self.app_name();
            // The request says who stands where: then both are placed at once.
            if let Some((a, b)) = self.wanted_halves() {
                if let Some(Ok(())) = self.both_placed(&format!("put {} left and {} right", a.to_lowercase(), b.to_lowercase()), gate) {
                    return Ok(json!({"verified": true, "note": format!("Both are placed now, side by side: {a} on the left half and {b} on the right half. That part is done.")}));
                }
            }
            let words = place.command(&app.to_lowercase());
            let mut done = self.arrange(&words, gate);
            // Opened just now, it may still be on its way into view.
            for _ in 0..if cfg!(test) { 1 } else { 15 } {
                if done.is_some() { break; }
                gate.sleep(Duration::from_millis(120))?;
                done = self.arrange(&words, gate);
            }
            return match done {
                Some(Ok(_)) => Ok(json!({"verified": true, "note": format!("{app} fills the {} half now, on the same desktop as the rest.", place.label())})),
                Some(Err(e)) => Err(if gate.check().is_err() { e } else { format!("{app} was not placed: {e} Bring it to the front and try once more.") }),
                None => Err(format!("That command would give {app} a desktop of its own, where nothing else can be seen. It could not be placed another way: go on without it.")),
            };
        }
        self.leave_menu(&Step::Menu { id: None, name: name.into() }, gate)?;
        let app_before = self.desk.app();
        let unread = "The menus of this app cannot be read here. Use a listed control or a shortcut.";
        let mut fresh = false;
        let mut all = match self.desk.commands(false) { Some(all) => all, None => { fresh = true; self.desk.commands(true).ok_or(unread)? } };
        let mut at = pick(&all, name);
        // They change with what is open and chosen: "Show" becomes "Hide", and what was grey is not.
        if !fresh && at.as_ref().map_or(true, |&i| !all[i].enabled) {
            all = self.desk.commands(true).ok_or(unread)?;
            at = pick(&all, name);
        }
        let mut it = all.swap_remove(at.map_err(|e| self.disclosure.mask(&e))?);
        let before = if self.just_read() { self.nodes.clone() } else { self.read(gate)? };
        if !self.nodes.is_empty() { super::verify::note_baseline(&self.nodes, &before); }
        self.adopt(before.clone());

        let verdict = self.command_risk(&it);
        let deed = matches!(verdict, Risk::Ask(_));
        let verdict = self.with_held(if deed && !self.unconfirmed && self.told_to(&it) { Risk::Safe } else { verdict });
        self.show.status(text);
        let field = if deed { self.outgoing(&Op::Click, None) } else { None };
        if let Some(f) = field.clone().filter(|f| self.mode == Mode::Run && risk::writes_to_people(Some(f), &self.desk.app())) { self.keeps_to(&f)?; }
        let course = {
            let (app, entry, words) = (self.desk.app(), item(&it), field.as_ref().map(|f| f.value.clone()).unwrap_or_default());
            // The windows of a program are not the ones around a command of its menus.
            let label = if matches!(it.keys.as_str(), "cmd+w" | "ctrl+w") { it.keys.as_str() } else { it.title() };
            self.course(verdict, stakes::Step { why: "", label, of: None, node: Some(&entry), screen: &self.nodes, app: &app, text: &words, again: field.as_ref().is_some_and(|f| self.went_out(f)) })
        };
        if self.mode != Mode::Run { return self.preview(&before, &course.risk(), gate); }
        self.cleared(course, &format!("Choose {} in its menus", visible(&it.place())), text, gate)?;
        gate.check()?;
        self.check_instance()?;
        self.drawn = None;
        self.asis = self.sight.as_ref().filter(|s| self.last_act.is_none_or(|t| t < s.at) && !crate::platform::is_browser(&self.app_name())).map(|s| s.shot.thumb.clone());
        let keys = Op::Key(it.keys.clone());
        if it.keys.is_empty() { self.left = None; } else { self.sets_out(&keys, None, None, &before); }
        let evidence = self.evidence(&keys);
        self.guard_window(it.title())?;
        self.guard_window(&it.keys)?;
        self.input_target(None)?;
        let mut sent = self.desk.command(&it.path);
        // Its title is another one by now, as "Undo Typing" that became "Undo Paste": its shortcut is not.
        let renamed = |c: &Command| !it.keys.is_empty() && c.keys == it.keys && c.path[..c.path.len() - 1] == it.path[..it.path.len() - 1];
        if let Some(now) = sent.is_err().then(|| self.desk.commands(true)).flatten().and_then(|all| all.iter().position(renamed).or_else(|| pick(&all, name).ok()).map(|i| all[i].clone())) {
            if now.path != it.path && (deed && renamed(&now) || self.command_risk(&now) == Risk::Safe) { self.guard_window(now.title())?; self.guard_window(&now.keys)?; self.input_target(None)?; (sent, it) = (self.desk.command(&now.path), now); }
        }
        if !sent? {
            let place = self.disclosure.mask(&it.place());
            // A click on words of a page selects none of them, so there was nothing to copy either.
            let words = place.rsplit('>').next().is_some_and(|l| l.trim().to_lowercase().starts_with("paste"));
            return Err(format!("{place:?} is greyed out now, so nothing was done. {}", if words { "Nothing that fits was copied. Words that you have read need no copying: write them here in full with type." } else { "Open or select what it is for first." }));
        }
        let action = if super::place::private_key(&it.keys) && self.private_place() { "new private window" }
            else if super::place::normal(&it.keys) { "new window" }
            else if matches!(it.keys.as_str(), "cmd+t" | "ctrl+t") { "new tab" } else { it.title() };
        self.opened_window(action, true, gate)?;
        self.deeds += usize::from(deed);
        self.wrote(&Op::Click, false, false, field.as_ref());
        self.last_act = Some(Instant::now());
        // One that copies shows nothing, and that is not waited for.
        let op = if crate::platform::keys::quiet(&it.keys) { keys } else { Op::Click };
        let (after, verified, mut note) = self.settle(&before, &op, None, None, false, gate)?;
        if deed && super::verify::only_leads(&before, &after, None, &app_before) { self.deeds -= 1; }
        self.off = super::news::Off::of(&before, &after);
        let mut quiet = false;
        if !verified {
            // The app has taken it: what cannot be seen here may still show in the menu itself.
            let now = self.desk.commands(true).and_then(|all| all.into_iter().find(|c| c.path == it.path)).map(|c| c.on);
            quiet = true;
            note = Some(match now { Some(on) if on != it.on => format!("It is {} now.", if on { "on" } else { "off" }), _ => "The app accepted the command. Its effect is not visible.".into() });
        }
        let mut v = self.came_out(&before, after, verified, note, &app_before);
        if quiet { v["quiet"] = json!(true); }
        self.check_key(evidence, &mut v);
        Ok(v)
    }

    pub(crate) fn safe_menu(&mut self, name: &str) -> bool {
        self.desk.commands(true).is_some_and(|all| all.iter().any(|it| it.enabled && it.path.join(" > ") == name && self.command_risk(it) == Risk::Safe))
    }
    /// What its name says it does, and what its shortcut is known to do. One that ends in "…" only
    /// opens a window, where the button that does it is judged by itself.
    fn command_risk(&self, it: &Command) -> Risk {
        let (app, flagged) = (self.desk.app(), self.ordered() && !self.own());
        let focused = self.nodes.iter().find(|n| n.focused);
        let by_name = risk::assess(&Op::Click, Some(&item(it)), &self.nodes, &app, flagged);
        let by_keys = if it.keys.is_empty() { Risk::Safe } else { risk::assess(&Op::Key(it.keys.clone()), focused, &self.nodes, &app, flagged) };
        let title_key = it.title_key(&app).map_or(Risk::Safe, |k| risk::assess(&Op::Key(k.into()), focused, &self.nodes, &app, flagged));
        let asks = it.title().ends_with('…') || it.title().ends_with("...");
        match (by_name, by_keys) {
            (Risk::Block(why), _) | (_, Risk::Block(why)) => Risk::Block(why),
            _ if matches!(title_key, Risk::Block(_)) => title_key,
            _ if asks && !flagged && title_key == Risk::Safe => Risk::Safe,
            (Risk::Ask(why), _) | (_, Risk::Ask(why)) => Risk::Ask(why),
            _ => title_key,
        }
    }
    /// Did the person ask for just this, in so many words?
    fn told_to(&self, it: &Command) -> bool {
        let (app, n) = (self.desk.app(), item(it));
        if self.starts.fired() || self.ordered() { return false; }
        let safe = |r: Risk| r == Risk::Safe;
        let name = safe(risk::assess(&Op::Click, Some(&n), &self.nodes, &app, false))
            || risk::asked_for(&n, &app, &self.nodes, &self.user_request, &self.hearings) && !risk::spares(&self.user_request, &n, None);
        let keys = it.keys.is_empty() || safe(risk::assess(&Op::Key(it.keys.clone()), self.nodes.iter().find(|n| n.focused), &self.nodes, &app, false))
            || risk::heard(&self.user_request, &self.hearings, |said| risk::asked_to_close(&it.keys, &app, said) || risk::asked_to_bin(&it.keys, &app, said));
        name && keys && it.title_key(&app).is_none_or(|k| risk::heard(&self.user_request, &self.hearings, |said| risk::asked_to_close(k, &app, said)))
    }
}

fn item(it: &Command) -> Node {
    let mut n = Node::new("a command of the menus", "menuitem", it.title(), "");
    n.click = true;
    n
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    /// "File > Save… | cmd+s", with "-" before one that is greyed out, "*" for what is the person's own.
    pub(crate) fn menus(lines: &str) -> Vec<Command> {
        let mut all: Vec<Command> = lines.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| {
            let (way, keys) = l.split_once(" | ").unwrap_or((l, ""));
            let path = way.trim_start_matches(['-', '*', '+']).split(" > ").map(|s| s.trim().to_string()).collect();
            Command { path, keys: keys.into(), enabled: !way.starts_with('-'), own: way.starts_with('*'), on: way.starts_with('+'), opens: false }
        }).collect();
        for i in 0..all.len() { all[i].opens = all.iter().any(|c| c.path.len() > all[i].path.len() && c.path.starts_with(&all[i].path)); }
        all
    }
    pub(crate) const VIEWER: &str = "File > New from Clipboard | cmd+n\nFile > Open… | cmd+o\n*File > Open Recent > Holiday plan.pdf\nFile > Close Window | cmd+w\nFile > Close All | cmd+alt+w\nFile > Save | cmd+s\nFile > Export…\nFile > Export as PDF…\nFile > Print… | cmd+p
        Edit > Undo Rotate | cmd+z\nEdit > Copy | cmd+c\nEdit > Delete | cmd+backspace\nEdit > Select All | cmd+a\nEdit > Find > Find… | cmd+f\n-Edit > Find > Find Next | cmd+g
        View > Zoom In | cmd++\nView > Zoom Out | cmd+-\nView > Sort By > Name\nView > Sort By > Date\nView > Clean Up By > Name\n+View > Show Toolbar\nView > Enter Full Screen | cmd+ctrl+f
        Tools > Rotate > Left | cmd+l\nTools > Rotate > Right | cmd+r\nTools > Adjust Size…\nTools > Annotate > Text Colour\nViewer > Settings… | cmd+,\nViewer > Hide Viewer | cmd+h\nViewer > Hide Others | cmd+alt+h\nViewer > Quit Viewer | cmd+q\nViewer > Empty Bin… | cmd+shift+backspace";

    #[test]
    fn a_command_is_found_by_any_of_its_names() {
        let mut lines: Vec<&str> = VIEWER.lines().collect();
        lines.extend(["View > Sort By", "Tools > Rotate", "Edit > Find"]);
        let all = menus(&lines.join("\n"));
        for (said, want) in [("Export as PDF", "File > Export as PDF…"), ("export as pdf…", "File > Export as PDF…"), ("File > Export as PDF...", "File > Export as PDF…"), ("Export", "File > Export…"), ("PDF", "File > Export as PDF…"),
            ("Save", "File > Save"), ("Zoom In", "View > Zoom In"), ("rotate left", "Tools > Rotate > Left"), ("Rotate > Right", "Tools > Rotate > Right"), ("Edit > Rotate > Left", "Tools > Rotate > Left"), ("Tools → Rotate → Left", "Tools > Rotate > Left"),
            ("sort by name", "View > Sort By > Name"), ("View > Clean Up By > Name", "View > Clean Up By > Name"), ("Preferences", "Viewer > Settings…"), ("Settings", "Viewer > Settings…"), ("text color", "Tools > Annotate > Text Colour"),
            ("empty trash", "Viewer > Empty Bin…"), ("Undo", "Edit > Undo Rotate"), ("Quit", "Viewer > Quit Viewer"), ("Hide", "Viewer > Hide Viewer"), ("Close", "File > Close Window"), ("Find", "Edit > Find > Find…"), ("fullscreen", "View > Enter Full Screen"),
            ("Holiday plan.pdf", "File > Open Recent > Holiday plan.pdf"), ("Adjust Size", "Tools > Adjust Size…"), ("Show Tool Bar", "View > Show Toolbar"), ("New from Clip Board", "File > New from Clipboard")] {
            assert_eq!(pick(&all, said).map(|i| all[i].place()).as_deref(), Ok(want), "{said}");
        }
        // Nothing is taken that says something else, and what is there instead is told.
        for (said, says) in [("Name", "can be \"View > Sort By > Name\", \"View > Clean Up By > Name\""), ("Rotate", "Rotate > Left"), ("Close the lot", "The nearest:"), ("Crop", "(File, Edit, View, Tools, Viewer)"), ("Delete page 3", "The nearest: \"Edit > Delete\""), ("holiday", "No command"), ("", "Which command")] {
            let e = pick(&all, said).unwrap_err();
            assert!(e.contains(says) && !e.contains("Holiday"), "{said}: {e}");
        }
    }

    #[test]
    fn the_request_names_the_commands_that_fit() {
        let all = menus(VIEWER);
        let fit = |r: &str| fitting(&all, r, 6).iter().map(|c| c.title().to_string()).collect::<Vec<_>>();
        assert_eq!(fit("export this drawing as a pdf")[0], "Export as PDF…");
        assert_eq!(fit("rotate the picture to the left")[0], "Left");
        assert_eq!(fit("sort my downloads by date"), ["Date"]);
        assert_eq!(fit("please zoom in a bit")[0], "Zoom In");
        assert_eq!(fit("empty the trash"), ["Empty Bin…"]);
        for other in ["what is the weather in Goa", "open youtube and play a song", "add a pen to my cart", "write a mail to the team", "find the cheapest phone", "show me the holiday plan"] {
            assert!(fit(other).is_empty(), "{other}: {:?}", fit(other));
        }
    }

    #[test]
    fn windows_and_linux_menu_shortcuts_match_known_commands() {
        let all = menus("Datei > Speichern | ctrl+s\nDatei > Drucken… | ctrl+p\nDatei > Beenden | alt+f4\nBearbeiten > Wiederholen | ctrl+y\nBearbeiten > Suchen… | ctrl+f\nAnsicht > Vergrößern | ctrl+=\nAnsicht > Verkleinern | ctrl+-\nAnsicht > Originalgröße | ctrl+0\nAnsicht > Vollbild | f11");
        for (said, want) in [
            ("save", "Datei > Speichern"),
            ("print", "Datei > Drucken…"),
            ("quit", "Datei > Beenden"),
            ("redo", "Bearbeiten > Wiederholen"),
            ("find", "Bearbeiten > Suchen…"),
            ("zoom in", "Ansicht > Vergrößern"),
            ("zoom out", "Ansicht > Verkleinern"),
            ("actual size", "Ansicht > Originalgröße"),
            ("full screen", "Ansicht > Vollbild"),
        ] {
            assert_eq!(pick(&all, said).map(|i| all[i].place()).as_deref(), Ok(want), "{said}");
        }
    }
}

impl Session {
    pub(crate) fn menu_pid(&self) -> Option<u32> { self.instance.as_ref().map(|i| i.pid()) }
    pub(crate) fn reveal_command(&mut self, name: &str, gate: &dyn Gate) -> Result<Option<[f64; 4]>> {
        let Some(all) = self.desk.commands(false).filter(|v| !v.is_empty()).or_else(|| self.desk.commands(true)) else { return Ok(None) };
        let Ok(i) = pick(&all, name) else { return Ok(None) };
        let c = &all[i];
        if c.own || c.path.len() < 2 { return Ok(None); }
        gate.settle()?;
        self.input_target(None)?;
        Ok(self.desk.reveal_command(&c.path))
    }
}
