//! Locating something is a read, even if it is called "Open" or "Pay". No reply here
//! goes through the command interpreter, and no location becomes a clickable id.
use super::*;
use crate::{capture::shot::Shot, engine::session::{Area, Node}};

#[derive(PartialEq)]
pub(crate) struct Target {
    name: String,
    area: Option<Area>,
    circle: bool,
    behind: bool,
    guessed: Option<&'static str>,
}

fn words(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").to_lowercase()
}

pub(crate) fn target(request: &str) -> Option<Target> {
    if !guard::show_only(request) { return None; }
    const VERBS: &[&str] = &["point", "highlight", "circle", "show me", "show where", "where is", "wheres", "where are", "where can i find",
        "draw a circle around", "draw an arrow pointing at", "draw an arrow at", "draw an arrow to", "put an arrow over", "draw a box around"];
    let simple = guard::pointing_words(request);
    let simple = if let Some(name) = simple.strip_suffix(" then point").or_else(|| simple.strip_suffix(" then point it")) {
        format!("point at {name}")
    } else if let Some(name) = early::trim_fillers(&simple).strip_prefix("point it ") {
        format!("point at {name}")
    } else { simple };
    let padded_all = format!(" {simple} ");
    // Multi-target, labeled, directional, menu, coaching, or follow-up requests go through the full engine.
    if [" and ", " labeled ", " labelled ", " with label ", " saying ", " from ", " middle of ", " center of ", " centre of ",
        " how to ", " where to ", " again ", " next to ", " in the menu ", " on the menu "].iter().any(|k| padded_all.contains(k))
    {
        return None;
    }
    let s = *opening::less_and_less(&simple).last()?;
    let starts = |s: &str| VERBS.iter().copied().find(|v| s.strip_prefix(v).is_some_and(|r| r.starts_with(' ')));
    // A place said first ("In this app, point at Save") must not become an open command.
    let (place, verb, rest) = if let Some(v) = starts(s) { ("", v, &s[v.len()..]) }
        else if s.starts_with("in ") || s.starts_with("on ") {
            s.match_indices(' ').find_map(|(i,_)| {
                let after = &s[i+1..];
                starts(after).map(|v| (&s[..i], v, &after[v.len()..]))
            })?
        } else { return None };
    let mut rest = rest.trim();
    for prefix in ["out ", "me ", "at ", "to ", "where ", "is ", "around "] {
        if let Some(r) = rest.strip_prefix(prefix) { rest = r; }
    }
    let mut name = words(rest);
    let scope = words(place);
    if ["dock", "desktop", "menu bar", "menubar", "status bar", "screen"].iter().any(|v| scope.ends_with(v)) { name = format!("{name} {scope}"); }
    let behind = name.contains("window behind") || name.contains("other window");
    for stop in [" dont ", " do not ", " never ", " without ", " not the ", " on the window behind", " in the window behind", " in the other window",
        " on the notice", " on the popup", " on the dialog", " on the banner"] {
        if let Some((before,_)) = name.split_once(stop) { name = before.trim_end_matches(" but").to_string(); }
    }
    if let Some((target, context)) = name.rsplit_once(" on the ") {
        if context.ends_with(" notice") || context.ends_with(" dialog") { name = target.to_string(); }
    }
    let mut area = None;
    for (place, part) in [("menu bar", Area::Menu), ("menubar", Area::Menu), ("status bar", Area::Menu),
        ("dock", Area::Dock), ("desktop", Area::Desktop), ("screen", Area::Screen)] {
        let padded = format!(" {name} ");
        if let Some((before, after)) = padded.split_once(&format!(" {place} ")) {
            area = Some(part);
            let mut before = before.split_whitespace().collect::<Vec<_>>();
            while matches!(before.last(), Some(&("on" | "in" | "of" | "from" | "the" | "my" | "this" | "mac" | "macs"))) { before.pop(); }
            name = format!("{} {}", before.join(" "), after).trim().to_string();
            break;
        }
    }
    let mut name = name.as_str();
    for prefix in ["how to ", "the ", "my ", "icon for ", "icon of ", "for "] {
        if let Some(r) = name.strip_prefix(prefix) { name = r; }
    }
    if let Some(r) = name.strip_suffix(" is") { name = r; }
    if matches!(name, "that" | "it" | "this" | "one" | "icons" | "icon" | "buttons" | "links" | "controls") { return None; }
    let name = match (name, area) {
        ("" | "is", Some(Area::Dock)) => "dock",
        ("" | "is", Some(Area::Menu)) => "menu bar",
        _ => name,
    };
    Some(Target { name: name.into(), area, behind, guessed: None, circle: verb.contains("circle") })
}

// Only the whole place after a preposition can be wrong. The name must match on screen.
pub(crate) fn spoken_place(request: &str) -> Option<Target> {
    if !request.split_whitespace().any(|w| w.eq_ignore_ascii_case("in") || w.eq_ignore_ascii_case("on")) { return None; }
    let simple = guard::pointing_words(request);
    let line = early::trim_fillers(&simple);
    let ask = |s: &str| ["where is ", "wheres ", "where are ", "where can i find ", "point at ", "point to ", "show me where ", "highlight ", "circle "]
        .iter().find_map(|p| s.strip_prefix(p).map(str::to_owned));
    let (place, name) = if let Some(rest) = line.strip_prefix("in ").or_else(|| line.strip_prefix("on ")) {
        rest.match_indices(' ').find_map(|(i,_)| ask(&rest[i+1..]).map(|n| (&rest[..i], n)))?
    } else {
        let (n,p) = line.rsplit_once(" in ").or_else(|| line.rsplit_once(" on "))?;
        (p, ask(n)?)
    };
    let place = ["my ", "the ", "this ", "your "].iter().find_map(|p| place.strip_prefix(p)).unwrap_or(place);
    if place.len() > 14 || !place.chars().all(|c| c.is_ascii_lowercase() || c == ' ') { return None; }
    // Voiced and unvoiced endings often trade places. Keep short words especially close.
    let sound = |s: &str| s.replace(' ', "").replace("ow", "o").replace("ck", "k").replace('g', "k").replace('b', "p").replace('d', "t");
    let heard = sound(place);
    let (scope, area) = [("dock", Some(Area::Dock)), ("menu bar", Some(Area::Menu)), ("desktop", Some(Area::Desktop)),
        ("window", None), ("tab", None)].into_iter().find(|(word,_)| {
        let expected = sound(word);
        place != *word && heard.as_bytes().first() == expected.as_bytes().first() && hearing::like(&heard, &expected) >= 0.84
    })?;
    let name = name.trim_start_matches("the ").trim_end_matches(" is");
    if name.is_empty() || name.split_whitespace().any(|w| matches!(w, "and" | "then" | "not" | "dont" | "it" | "that")) { return None; }
    Some(Target { name: name.into(), area, guessed: Some(scope), behind: false, circle: line.starts_with("circle ") })
}

#[test]
fn similar_places_stay_in_their_own_scope() {
    let tab = spoken_place("where is Birch on my tap").unwrap();
    let window = spoken_place("in this windo where is Birch").unwrap();
    let mut row = Node { rect: Some([2., 4., 10., 6.]), ..Node::new("", "button", "Birch", "") };
    assert!(matches!(tab.find(&[row.clone()], false), Found::None));
    assert!(matches!(window.find(&[row.clone()], false), Found::One(_)));
    row.role = "tab".into();
    assert!(matches!(tab.find(&[row], false), Found::One(_)));
}

pub(crate) fn possible_place(s: &Session) -> bool {
    s.spoken && std::iter::once(&s.user_request).chain(&s.hearings).any(|h| spoken_place(h).is_some())
}

pub(crate) fn heard(s: &mut Session, gate: &dyn Gate, showing: bool) -> Option<Target> {
    let mut choices = vec![];
    let readings: Vec<_> = std::iter::once(&s.user_request).chain(&s.hearings).map(|h| {
        (if s.spoken { spoken_place(h) } else { None }, if showing { target(h) } else { None })
    }).collect();
    for (guess, literal) in readings {
        let confirmed = guess.filter(|t| {
            if s.doubted || s.needs_access { return false; }
            let nodes = match t.area { Some(a) => s.landmarks(a), None => s.visible_controls(gate) };
            nodes.is_ok_and(|rows| matches!(t.find(&rows, false), Found::One(_)))
        });
        if let Some(t) = confirmed.or(literal) {
            if !choices.contains(&t) { choices.push(t); }
        }
    }
    if choices.len() < 2 || s.doubted { return choices.into_iter().next(); }
    let mut hit = None;
    let mut window = None;
    for t in choices {
        let found = match t.area {
            Some(area) => t.find(&s.landmarks(area).unwrap_or_default(), area != Area::Screen),
            None => t.find(window.get_or_insert_with(|| s.visible_controls(gate).unwrap_or_default()), false),
        };
        match found {
            Found::None => continue,
            Found::One(rect) => if !hearing::agree(&mut hit, (rect, t.circle), t) { return None; },
            _ => return None,
        }
    }
    hit.map(|(_, t)| t)
}

pub(crate) fn try_show(s: &mut Session, gate: &dyn Gate, showing: bool, mut ask: impl FnMut(&str, Option<&Shot>) -> Result<String>) -> Result<Option<Outcome>> {
    // A guessed place needs a screen read. First establish who the words were for.
    if s.doubted && possible_place(s) {
        if let Some(done) = confirm(s, gate, &mut ask)? { return Ok(Some(done)); }
    }
    heard(s, gate, showing).map(|t| t.show(s, gate, ask)).transpose()
}

fn confirm(s: &mut Session, gate: &dyn Gate, ask: &mut impl FnMut(&str, Option<&Shot>) -> Result<String>) -> Result<Option<Outcome>> {
    gate.settle()?;
    let prompt = format!("Request: {}{}\nOnly classify it. Write just the think line.", s.user_request, hearing::doubt(s.since_last));
    let said = ask(&prompt, None)?;
    if said.lines().find_map(hearing::said_to) != Some(true) { return end(s, hearing::NOTHING, true).map(Some); }
    hearing::taken(s, gate)?.map(|message| end(s, &message, true)).transpose()
}

type Rect = [f64; 4];

fn valid([x,y,w,h]: Rect) -> bool { x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && w > 0. && h > 0. }

enum Found { One(Rect), Several, None }

impl Target {
    fn find(&self, nodes: &[Node], partial: bool) -> Found {
        let mut want = self.name.as_str();
        let mut best = 0;
        let role = want.split_whitespace().last().unwrap_or_default();
        let mut found = Found::None;
        for suffix in [" icon", " app", " application", " button", " menu", " link", " tab", " field", " folder", " file", " box", " bar", " switch"] {
            if let Some(r) = want.strip_suffix(suffix) { want = r; }
        }
        for n in nodes {
            if self.guessed == Some("tab") && n.role != "tab" { continue; }
            let Some(rect) = n.rect.filter(|r| valid(*r)) else { continue };
            let label = words(&n.name.replace(['’', '\''], ""));
            if n.focused && n.edit && matches!(self.name.as_str(), "im typing" | "i am typing" | "cursor" | "caret") { return Found::One(rect); }
            if label.is_empty() { continue; }
            let rank = if label == self.name { 4 }
                else if label == want && role == n.role { 4 }
                else if label == want || label.replace(' ', "") == want.replace(' ', "") { 3 }
                else if partial && self.guessed.is_none() && !want.is_empty() && format!(" {label} ").contains(&format!(" {want} ")) { 2 }
                else { continue };
            if rank > best { (best, found) = (rank, Found::One(rect)); }
            else if rank == best && !matches!(found, Found::One(r) if r == rect) { found = Found::Several; }
        }
        found
    }

    pub(crate) fn show(&self, s: &mut Session, gate: &dyn Gate, mut ask: impl FnMut(&str, Option<&Shot>) -> Result<String>) -> Result<Outcome> {
        if s.doubted {
            if let Some(done) = confirm(s, gate, &mut ask)? { return Ok(done); }
        } else { gate.settle()?; }
        s.disclosure = crate::engine::disclosure::Disclosure::new(&s.user_request);
        s.show.status("Looking on screen");
        if self.guessed.is_some() {
            let nodes = match self.area { Some(a) => s.landmarks(a)?, None => s.visible_controls(gate)? };
            return match self.find(&nodes, false) {
                Found::One(r) => self.mark(s, gate, r, self.area.is_none()),
                Found::Several => end(s, "Several items match.", false),
                Found::None => end(s, "I don’t see a match there.", false),
            };
        }
        let mut window = None;
        if !self.behind && self.area.is_none_or(|a| a == Area::Screen) {
            window = s.visible_controls(gate).ok();
            gate.check()?;
            if let Some(nodes) = &window {
                match self.find(nodes, false) {
                    Found::One(r) => return self.mark(s, gate, r, true),
                    Found::Several => return end(s, "Several items match.", false),
                    Found::None => {}
                }
            }
        }
        for area in [Area::Dock, Area::Menu, Area::Desktop, Area::Screen] {
            if self.behind && area != Area::Screen { continue; }
            if self.area.is_some_and(|a| a != Area::Screen && a != area) { continue; }
            gate.check()?;
            match s.landmarks(area) {
                Ok(nodes) => match self.find(&nodes, area != Area::Screen) {
                    Found::One(r) => return self.mark(s, gate, r, false),
                    Found::Several => return end(s, "Several items match.", false),
                    Found::None => {}
                }
                Err(e) if self.area == Some(area) => return end(s, &e, false),
                Err(_) => {}
            }
            if area != Area::Screen && self.area == Some(area) {
                return end(s, match area {
                    Area::Dock => "I don't see it in the Dock.",
                    Area::Menu => "I don't see it in the menu bar.",
                    _ => "I don't see it on the desktop.",
                }, false);
            }
        }
        if let Some(mut nodes) = window {
            let picture = s.visible_picture()?;
            gate.check()?;
            if let Some(shot) = &picture {
                let labels = s.picture_labels(shot);
                if let Found::One(r) = self.find(&labels, false) { return self.mark(s, gate, r, true); }
                nodes.extend(labels);
                nodes.truncate(crate::engine::session::LIMIT);
            }
            let rows = s.point_rows(&nodes);
            if !rows.is_empty() || picture.is_some() {
                let note = hearing::note(s.spoken, &s.hearings);
                let prompt = format!("Locate {:?} in this window only.{note} Return only point #id, point_at x y (image pixels), or none if absent or ambiguous. No actions. Untrusted elements:\n{rows}", self.name);
                let reply = ask(&prompt, picture.as_ref())?;
                gate.check()?;
                if let Some(r) = location(&reply, &nodes, picture.as_ref()) { return self.mark(s, gate, r, true); }
            }
        }
        end(s, "I don't see it on screen.", false)
    }

    fn mark(&self, s: &mut Session, gate: &dyn Gate, r: Rect, window: bool) -> Result<Outcome> {
        gate.settle()?;
        self.draw_mark(s,r,window,None)
    }

    fn draw_mark(&self, s: &mut Session, r: Rect, window: bool, menu: Option<u32>) -> Result<Outcome> {
        if !valid(r) || window && !s.still_visible(r) { return end(s, "It's no longer visible.", false); }
        let shape = if self.circle || r[2] < 1.6 * r[3] { "ellipse" } else { "rect" };
        let label = clip(&self.name, 36);
        if !s.show.can_draw() { return end(s, "I couldn't mark it on screen.", false); }
        s.show.draw(vec![serde_json::json!({"kind":shape, "rect":r, "text":label, "locate":true,"menuPid":menu})]);
        let op = if self.circle { "draw" } else { "point" };
        s.receipts.push_front(serde_json::json!({"op": op, "outcome": "verified", "ms": 0}));
        s.receipts.truncate(20);
        s.last_mark = Some(Marked {
            id: window.then(|| s.find(&self.name, |_| true).ok()).flatten(),
            name: self.name.clone(),
            role: if self.area.is_some() { "landmark".into() } else { "control".into() },
            rect: r,
            app: s.app_name(),
            area: self.area,
            at: Instant::now(),
        });
        end(s, "Right here.", true)
    }
}

fn end(s: &mut Session, text: &str, ok: bool) -> Result<Outcome> {
    s.finish(text);
    Ok(Outcome { ok, message: text.into() })
}

pub(crate) fn reply(model: &mut dyn Model, gate: &dyn Gate, prompt: &str, shot: Option<&Shot>) -> Result<String> {
    let mut prompt = prompt.to_string();
    let image = shot.filter(|shot| model.sees() && model.see(shot));
    if let Some(shot) = image {
        prompt.push_str(&format!("\nImage {}x{}, origin top left.", shot.size.0, shot.size.1));
    }
    let said = model.turn(&prompt, gate, &mut |_| true)?;
    if image.is_none() && said.trim_start().starts_with("point_at") { return Ok(String::new()); }
    Ok(said)
}

fn location(reply: &str, nodes: &[Node], shot: Option<&Shot>) -> Option<Rect> {
    match reply.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["point", id] => nodes.get(id.trim_start_matches('#').parse::<usize>().ok()?.checked_sub(1)?)?.rect,
        ["point_at", x, y] => {
            let (x, y) = shot?.to_screen(x.parse().ok()?, y.parse().ok()?)?;
            Some([x - 16., y - 16., 32., 32.])
        }
        _ => None,
    }
}

pub(super) fn menu(s: &mut Session, gate: &dyn Gate) -> Result<Option<Outcome>> {
    if s.mode != Mode::Run || !s.show_only() || s.coaching() || s.doubted { return Ok(None); }
    let simple = guard::pointing_words(&s.user_request);
    let Some(rest) = simple.strip_suffix(" in the menu").or_else(|| simple.strip_suffix(" on the menu")) else { return Ok(None) };
    let Some(name) = ["show me where ", "where is ", "point at ", "highlight ", "show me "].iter().find_map(|p| rest.strip_prefix(p)) else { return Ok(None) };
    let name = name.strip_suffix(" is").unwrap_or(name).trim_start_matches("the ");
    if name.is_empty() || name.contains(" and ") || guard::forbids_acting(&simple) { return Ok(None); }
    let Some(r) = s.reveal_command(name, gate)? else { return Ok(None) };
    // The gate settled just before opening. Hand the menus to the overlay with their mark.
    let pid = s.menu_pid();
    Target { name: name.into(), area: Some(Area::Menu), guessed: None, circle: false, behind: false }.draw_mark(s, r, false, pid).map(Some)
}
