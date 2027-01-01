use super::*;

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}
/// A name without the keys that are told behind it: "Pause (k)", "Mute keyboard shortcut m", "Save ⌘S".
fn unkeyed(name: &str) -> &str {
    let keys = |k: &str| k.chars().count() == 1 || k.chars().count() < 14 && (k.contains('+') && k.len() > 2 || k.contains(['⌘', '⇧', '⌥', '⌃']));
    let name = name.trim_end();
    let less = name.find(" keyboard shortcut").map(|at| &name[..at])
        .or_else(|| name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).filter(|(_, k)| keys(k)).map(|(n, _)| n))
        .or_else(|| name.rsplit_once(' ').filter(|(_, k)| k.contains(['⌘', '⇧', '⌥', '⌃']) && keys(k)).map(|(n, _)| n));
    less.filter(|n| !n.trim().is_empty()).unwrap_or(name)
}
/// Which of the controls with the same name is it? A list to choose from and the field in it, both called
/// "File name:", are one for the person: the field is meant.
fn meant(hits: &[(&Node, &usize)]) -> Option<usize> {
    let holds = |a: &Node, b: &Node| a.rect.zip(b.rect).is_some_and(|(a, b)| a != b && b[0] >= a[0] && b[1] >= a[1] && b[0] + b[2] <= a[0] + a[2] && b[1] + b[3] <= a[1] + a[3]);
    match *hits {
        [(_, id)] => Some(*id),
        [(a, _), (b, id)] if a.edit && b.edit && holds(a, b) => Some(*id),
        [(a, id), (b, _)] if a.edit && b.edit && holds(b, a) => Some(*id),
        _ => None,
    }
}
#[test]
fn a_field_in_its_own_list_is_one() {
    let at = |x: f64, w: f64| Node { edit: true, rect: Some([x, 10., w, 20.]), ..Node::new("n", "field", "File name:", "") };
    let (list, field, other) = (at(0., 300.), at(2., 270.), at(400., 300.));
    assert_eq!(meant(&[(&list, &4), (&field, &5)]), Some(5));
    assert_eq!(meant(&[(&field, &4), (&list, &5)]), Some(4));
    assert_eq!(meant(&[(&list, &4), (&other, &5)]), None);
    assert_eq!(meant(&[(&list, &4), (&list, &5)]), None);
}
#[test]
fn keys_behind_a_name_are_no_part_of_it() {
    for (name, bare) in [("Pause (k)", "Pause"), ("Next (SHIFT+n)", "Next"), ("Mute keyboard shortcut m", "Mute"), ("Save ⌘S", "Save"), ("Bold (⌘B)", "Bold"), ("Inbox (3 new)", "Inbox (3 new)"), ("Terms (PDF)", "Terms (PDF)"), ("C++", "C++"), ("Plan B", "Plan B"), ("(k)", "(k)"), ("Google+ (beta)", "Google+ (beta)")] { assert_eq!(unkeyed(name), bare, "{name}"); }
}
/// "the note field" should find a control named "Note".
fn short(full: &str) -> &str {
    let bare = ["the ", "a ", "an ", "my "].iter().fold(full, |s, a| s.strip_prefix(a).unwrap_or(s));
    // The next tab is one of the browser, and no button called "Next".
    if bare.strip_suffix(" tab").is_some_and(|which| ["next", "previous", "prev", "last", "first", "other", "another", "new", "close", "back"].contains(&which)) { return bare; }
    [" text field", " field", " box", " button", " link", " tab"].iter().fold(bare, |s, t| s.strip_suffix(t).unwrap_or(s))
}

impl Session {
    pub(crate) fn harmless_click(&self, id: usize) -> bool {
        self.index(id).is_ok_and(|i| {
            let node = &self.nodes[i];
            node.click && !node.edit && self.with_held(risk::assess(&Op::Click, Some(node), &self.nodes, &self.desk.app(), self.ordered())) == Risk::Safe
        })
    }

    /// The one control that carries exactly this label. None when there are two, or when only a
    /// part of a name, a place in a list or words in a picture fit: a model has to judge those.
    pub fn only(&self, label: &str, field: bool) -> Option<usize> {
        // "Save…" is called "save", and "Name:" is called "name".
        let called = |s: &str| norm(unkeyed(s).trim_matches(|c: char| !c.is_alphanumeric()));
        let full = called(label);
        if full.is_empty() { return None; }
        let bare = short(&full);
        let fits = |n: &Node| match full.rsplit_once(' ').map(|p| p.1) {
            Some("button") => matches!(n.role.as_str(), "button" | "menubutton" | "popup"),
            Some("link") => n.role == "link",
            Some("tab") => n.role == "tab",
            Some("field") => n.edit,
            _ => true,
        };
        // Count literal names and descriptions together. "Save button" can itself be a label.
        let hits: Vec<_> = self.nodes.iter().zip(&self.node_ids).filter(|(n, _)| {
            if !n.enabled || !(n.edit || n.click && !field) { return false; }
            let name = called(&n.name);
            name == full || !bare.is_empty() && name == bare && fits(n)
        }).collect();
        meant(&hits)
    }
    /// The one button, link or tab whose whole name was said and nothing else. "Yes" and "OK" are for a
    /// question that is open.
    pub fn only_control(&self, said: &str) -> Option<usize> {
        const ANSWERS: &[&str] = &["yes", "no", "ok", "okay", "cancel", "close", "done", "later", "not now", "more", "again", "go", "this", "that", "here", "there"];
        let id = self.only(said, false)?;
        let n = &self.nodes[self.index(id).ok()?];
        let answers = ANSWERS.contains(&said);
        (!n.edit && n.click && said.chars().filter(|c| c.is_alphabetic()).count() > 1 && (!answers || n.layer == Some("dialog"))).then_some(id)
    }
    /// The button of a player in view that these words mean: `names` are what it may be called. "Next" is
    /// one of those only beside a button that plays or pauses.
    pub fn player(&self, names: &[&str]) -> Option<usize> {
        let one = |name: &str| self.only(name, false).filter(|id| self.index(*id).is_ok_and(|i| self.nodes[i].click && !self.nodes[i].edit));
        let id = names.iter().find_map(|n| one(n))?;
        let plays = |n: &str| matches!(n, "play" | "pause" | "resume" | "mute" | "unmute");
        (plays(names[0]) || one("play").is_some() != one("pause").is_some()).then_some(id)
    }
    /// Play/pause toggle only when something is unambiguously known to be playing (Pause visible) or paused (Play/Resume visible).
    pub fn media_toggle(&self) -> Option<usize> {
        let mut hits = self.nodes.iter().zip(&self.node_ids).filter(|(n,_)| n.enabled && n.click && !n.edit
            && matches!(norm(unkeyed(&n.name)).as_str(), "play" | "pause" | "resume"));
        let (_, id) = hits.next()?;
        hits.next().is_none().then_some(*id)
    }
    /// Is the cursor in a text field of the app or page, not in the browser's own bar?
    pub fn writing(&self) -> bool {
        let browser = crate::platform::is_browser(&self.app_name());
        self.nodes.iter().any(|n| n.edit && n.focused && !(browser && n.toolbar))
    }
    /// Is the cursor in a text of its own app that something is written in already?
    pub fn focused_holds_text(&self) -> bool {
        self.writing() && !crate::platform::is_browser(&self.app_name()) && self.nodes.iter().any(|n| n.edit && n.focused && matches!(n.role.as_str(), "textarea" | "textbox" | "document") && !n.value.trim().is_empty())
    }
    /// Text and selection range of the focused non-password field, when readable.
    pub fn focused_text(&mut self) -> Option<FocusedText> {
        if self.nodes.iter().any(|n| n.focused && n.role == "securefield") { return None; }
        let ft = self.desk.focused_text()?;
        (!ft.secure && ft.range.start <= ft.range.end && ft.range.end <= ft.text.len()
            && ft.text.is_char_boundary(ft.range.start) && ft.text.is_char_boundary(ft.range.end)).then_some(ft)
    }
    pub(crate) fn field_label(&self, label: &str) -> bool {
        let label = norm(label);
        !label.is_empty() && self.nodes.iter().any(|n| n.edit && norm(n.name.trim_end_matches([':', '*', ' '])) == label)
    }
    pub(crate) fn plain_field(&self, label: &str, replace: bool) -> Option<usize> {
        let label = norm(label);
        let mut hits = self.nodes.iter().zip(&self.node_ids).filter(|(n, _)| n.edit && norm(n.name.trim_end_matches([':', '*', ' '])) == label);
        let (n, &id) = hits.next()?;
        (hits.next().is_none() && n.enabled && !n.toolbar && matches!(n.role.as_str(), "textfield" | "textarea" | "textbox")
            && !crate::engine::risk::secret(n) && (replace || n.value.is_empty())).then_some(id)
    }
    pub fn holds_text(&self, id: usize) -> bool {
        self.index(id).is_ok_and(|i| !self.nodes[i].value.trim().is_empty())
    }
    /// Are the numbers from "show numbers" up, here or since the request before?
    pub fn numbers_shown(&self) -> bool {
        self.badges.is_some() || self.history.badges.is_some()
    }

    /// Accept a step by label instead of id: unique case-insensitive name match.
    pub fn find(&self, label: &str, want: fn(&Node) -> bool) -> Result<usize> {
        // On a board "e4" is a square, whatever else is called like that.
        if let Some(found) = self.square(label) { return found; }
        let full = norm(label);
        if let Some(i) = self.by_position(&full, want) {
            return Ok(i);
        }
        for needle in [full.as_str(), short(&full)] {
            if needle.is_empty() {
                continue;
            }
            let exact: Vec<_> = (0..self.nodes.len()).filter(|&i| want(&self.nodes[i]) && norm(&self.nodes[i].name) == needle).collect();
            let pick: Vec<_> = if exact.is_empty() {
                (0..self.nodes.len()).filter(|&i| want(&self.nodes[i]) && told(&norm(&self.nodes[i].name), needle)).collect()
            } else {
                exact
            };
            match pick.as_slice() {
                [i] => return Ok(self.node_ids[*i]),
                [] => continue,
                _ => return Err(format!("{} controls match {label:?}. Be more specific.", pick.len())),
            }
        }
        // Fields are never clicked by picture; buttons a page leaves out of its list may be.
        let probe = Node { click: true, ..Default::default() };
        if want(&probe) {
            // Many shops draw a button as plain words. Exactly these words will do, where they stand once.
            let drawn: Vec<_> = (0..self.nodes.len()).filter(|&i| self.nodes[i].role == "text" && !self.nodes[i].toolbar && norm(&self.nodes[i].name) == full).collect();
            if let [i] = drawn.as_slice() { return Ok(self.node_ids[*i]); }
            if let Some(hit) = self.find_seen(label) { return hit; }
            if !drawn.is_empty() { return Err(format!("{} places say {label:?}. Use the id of the right one.", drawn.len())); }
        }
        Err(format!("No control named {label:?}."))
    }

    /// The control of this name that a step means: a field to write into, whatever else can be set to
    /// a value, or something to press.
    pub fn called_so(&self, verb: &str, label: &str, edit: bool) -> Result<usize> {
        let found = self.find(label, if edit { |n| n.edit } else { |n| n.click || n.edit });
        // Plain words have a menu too: a message, the name of a file.
        if verb == "menu" { return self.find(label, |n| !n.toolbar && !n.edit && n.rect.is_some()).or(found); }
        if verb != "fill" { return found; }
        // Or the words in front of it: see `stands_for`.
        let words = || { let full = norm(label); self.nodes.iter().position(|n| n.role == "text" && !n.toolbar && norm(&n.name) == full).map(|i| self.node_ids[i]) };
        found.or_else(|e| self.find(label, super::values::settable).ok().or_else(words).ok_or(e))
    }
    /// Scroll to the control of this name, when it is on the page and only out of view.
    pub fn fetch(&mut self, label: &str, gate: &dyn Gate) -> Result<bool> {
        let full = norm(label);
        if full.chars().count() < 2 { return Ok(false); }
        Ok(self.bring(&|n| (n.click || n.edit) && !n.toolbar && norm(&n.name) == full, gate)?.is_some())
    }

    /// "the second link", "last result", "3rd field": pick by reading order.
    fn by_position(&self, text: &str, want: fn(&Node) -> bool) -> Option<usize> {
        let words: Vec<&str> = text.split(' ').filter(|w| !["the", "a", "an", "my", "on", "in", "this", "page"].contains(w)).collect();
        let (first, rest) = words.split_first()?;
        let nth: i64 = match *first {
            "first" | "1st" => 1,
            "second" | "2nd" => 2,
            "third" | "3rd" => 3,
            "fourth" | "4th" => 4,
            "fifth" | "5th" => 5,
            "sixth" | "6th" => 6,
            "seventh" | "7th" => 7,
            "eighth" | "8th" => 8,
            "ninth" | "9th" => 9,
            "tenth" | "10th" => 10,
            "last" => -1,
            w => w.strip_suffix("th").and_then(|n| n.parse().ok())?,
        };
        let kind = rest.join(" ");
        let kind = kind.trim_end_matches('s');
        let roles: &[&str] = match kind {
            "link" | "result" | "search result" => &["link"],
            "button" => &["button", "menubutton", "popup"],
            "field" | "text field" | "box" | "input" | "search field" => &["textfield", "searchfield", "textarea", "combobox"],
            "checkbox" | "check box" => &["checkbox", "switch"],
            "tab" => &["tab"],
            "item" | "row" | "entry" | "message" | "email" | "file" => &["row", "cell", "treeitem", "menuitem"],
            "menu item" | "option" => &["menuitem", "radio"],
            "" => &[],
            _ => return None,
        };
        let pool: Vec<usize> = (0..self.nodes.len())
            .filter(|&i| want(&self.nodes[i]) && (roles.is_empty() || roles.contains(&self.nodes[i].role.as_str())))
            .collect();
        let pick = if nth < 0 { pool.last() } else { pool.get(nth as usize - 1) };
        pick.map(|&i| self.node_ids[i])
    }
}
impl Session {
    /// Count only controls with the stated name and kind, in the order the app gives them.
    pub fn numbered_name(&self, label: &str) -> Option<usize> {
        if self.truncation.truncated || self.truncation.above > 0 || self.truncation.below > 0 { return None; }
        let full = norm(label);
        let words = full.strip_prefix("the ").unwrap_or(&full);
        let (first, rest) = words.split_once(' ')?;
        let (name, role) = rest.rsplit_once(' ')?;
        if !matches!(role, "button" | "link" | "checkbox" | "tab") || name.is_empty() { return None; }
        let number = match first {
            "first" | "1st" => 1, "second" | "2nd" => 2, "third" | "3rd" => 3,
            "fourth" | "4th" => 4, "fifth" | "5th" => 5, "last" => 0, _ => return None,
        };
        let mut found = vec![];
        for (i, n) in self.nodes.iter().enumerate().filter(|(_, n)| n.click || n.edit) {
            let text = norm(&n.name);
            if text == full || text == words { return None; }
            let fits = n.role == role || matches!((role, n.role.as_str()), ("button", "menubutton" | "popup") | ("checkbox", "switch"));
            if fits && text == name { found.push(i); }
        }
        if found.len() < 2 { return None; }
        let i = *if number == 0 { found.last()? } else { found.get(number - 1)? };
        let n = &self.nodes[i];
        if self.node_ids.iter().filter(|&&id| id == self.node_ids[i]).count() != 1 { return None; }
        (n.enabled && n.click && found.iter().all(|&j| self.nodes[j].layer == n.layer && self.nodes[j].toolbar == n.toolbar)).then_some(self.node_ids[i])
    }

    /// The one search box of a web page, when there is no doubt which it is. True with it
    /// when it is only drawn like one, so a click is what opens the real field.
    pub fn search_box(&self) -> Option<(usize, bool)> {
        if !crate::platform::is_browser(&self.app_name()) { return None; }
        let only = |want: &dyn Fn(&Node) -> bool| {
            let mut hits = self.nodes.iter().zip(&self.node_ids).filter(|(n, _)| !n.toolbar && n.enabled && want(n));
            let first = hits.next()?;
            hits.next().is_none().then_some(*first.1)
        };
        let search = |n: &Node| n.name.to_lowercase().starts_with("search");
        if self.nodes.iter().any(|n| !n.toolbar && n.edit && (n.role == "searchfield" || search(n))) {
            return only(&|n| n.edit && (n.role == "searchfield" || search(n))).map(|id| (id, false));
        }
        only(&|n| search(n) && n.name.trim().contains(' ') && boxy(n)).map(|id| (id, true))
    }
    /// The first control of the page that fits. One that is scrolled out of view is brought back,
    /// and one that nobody can see even then is passed over.
    pub fn bring(&mut self, want: &dyn Fn(&Node) -> bool, gate: &dyn Gate) -> Result<Option<usize>> {
        let listed = |s: &Self| s.nodes.iter().zip(&s.node_ids).find(|(n, _)| want(n)).map(|(_, id)| *id);
        for nth in 0..4 {
            if let Some(id) = listed(self) { return Ok(Some(id)); }
            gate.check()?;
            self.check_instance()?;
            match self.desk.bring(want, nth)? {
                None => break,
                Some(false) => continue,
                Some(true) => { let nodes = self.peek(gate)?; self.adopt(nodes); }
            }
        }
        Ok(listed(self))
    }
    /// The same for what is at the top of a page. Where the app does not scroll there by itself,
    /// the wheel does, as a person would.
    pub fn bring_from_top(&mut self, want: &dyn Fn(&Node) -> bool, gate: &dyn Gate) -> Result<Option<usize>> {
        // A little at first: some sites bring their head back as soon as anyone scrolls up. Then
        // with a flick, however long the page is.
        for pages in [1, 20, 20, 20, 20, 20] {
            if let Some(id) = self.bring(want, gate)? { return Ok(Some(id)); }
            // None above, or surely none anywhere.
            if self.truncation.above == 0 || self.every(want).is_ok_and(|all| all.is_some_and(|hits| hits.is_empty())) { break; }
            let up = self.run(&Step::Scroll { id: None, down: false, pages }, gate);
            gate.check()?;
            if !up.is_ok_and(|v| v["verified"] == true) { break; }
        }
        self.bring(want, gate)
    }
    /// Bring the page's search field back when it is scrolled out of view.
    pub fn back_to_search(&mut self, gate: &dyn Gate) -> Result<Option<(usize, bool)>> {
        if crate::platform::is_browser(&self.app_name()) && self.search_box().is_none() { self.bring_from_top(&super::load::searches, gate)?; }
        Ok(self.search_box())
    }
    /// Wait until the part of a page in view is all there. Pages are sent from top to bottom, so it
    /// is once something follows below it, or once all of the page is there and holds still.
    pub fn fill(&mut self, gate: &dyn Gate) -> Result<()> {
        let (begun, mut still) = (Instant::now(), Instant::now());
        while self.truncation.below == 0 && begun.elapsed() < Duration::from_millis(1500) && (self.is_loading() || still.elapsed() < Duration::from_millis(350)) {
            gate.sleep(Duration::from_millis(60))?;
            if self.catch_up(false, gate)?.moved { still = Instant::now(); }
        }
        Ok(())
    }
    /// Everything in the whole window that fits. None when some of it may be missing.
    pub fn every(&mut self, want: &dyn Fn(&Node) -> bool) -> Result<Option<Vec<Node>>> {
        self.check_instance()?;
        self.desk.every(want, 40).map(|(hits, all)| all.then_some(hits))
    }
    /// Move the pointer to a control without touching it.
    pub fn approach(&mut self, id: usize) {
        if let Some(r) = self.index(id).ok().and_then(|i| self.nodes[i].rect) { self.show.aim(r, "Looking"); }
    }
}

/// Is what the page calls a dialog only a column of it, such as the filters beside a shop's
/// results, or the small cart on the other side? Then next to nothing of the page is under it, and
/// a good part of the page is next to it.
pub(super) fn docked(nodes: &[Node]) -> bool {
    // Links that only screen readers find are a dot somewhere.
    let boxes = |layer: Option<&str>| nodes.iter().filter(|n| !n.toolbar && n.layer == layer).filter_map(|n| n.rect)
        .filter(|r| r[2] > 4. && r[3] > 4.).map(|[x, y, w, h]| [x, y, x + w, y + h]).collect::<Vec<_>>();
    let join = |a: [f64; 4], b: [f64; 4]| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
    let (page, mut over) = (boxes(None), boxes(Some("dialog")));
    let Some(all) = page.iter().chain(&over).copied().reduce(join) else { return false };
    over.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut columns: Vec<[f64; 4]> = vec![];
    for b in over {
        match columns.last_mut().filter(|c| b[0] < c[2] + 40.) { Some(c) => *c = join(*c, b), None => columns.push(b) }
    }
    let level = |r: &[f64; 4], c: &[f64; 4]| r[3] > c[1] + 2. && r[1] < c[3] - 2.;
    let under = |r: &[f64; 4], c: &[f64; 4]| level(r, c) && r[0] < c[2] - 2. && r[2] > c[0] + 2.;
    let beside = page.iter().filter(|r| columns.iter().any(|c| level(r, c)) && !columns.iter().any(|c| under(r, c))).count();
    !columns.is_empty() && beside >= 10 && columns.iter().all(|c| {
        c[2] - c[0] < (all[2] - all[0]) * 0.4 && page.iter().filter(|r| under(r, c)).count() <= 1 + beside / 30
    })
}

#[test]
fn filters_beside_the_results_are_not_on_top_of_them() {
    let at = |layer, x: f64, y: f64, w: f64| Node { layer, rect: Some([x, y, w, 20.]), ..Node::new(format!("{x} {y} {layer:?}"), "link", "x", "") };
    let page = |x: f64, w: f64| (0..15).map(move |i| at(None, x, 100. + 30. * i as f64, w));
    let filters = || (0..15).map(|i| at(Some("dialog"), 10., 100. + 30. * i as f64, 180.));
    let head = at(None, 0., 10., 1200.);
    assert!(docked(&filters().chain(page(220., 900.)).chain([head.clone()]).collect::<Vec<_>>()));
    assert!(!docked(&filters().chain(page(10., 900.)).collect::<Vec<_>>()), "the page is under it");
    assert!(!docked(&filters().chain([head]).collect::<Vec<_>>()), "the page behind it is out of reach");
    assert!(!docked(&page(220., 900.).collect::<Vec<_>>()) && !docked(&[]));
    // The small cart on the other side is a column too, and one link lies under the filters.
    let cart = || (0..5).map(|i| at(Some("dialog"), 1125., 90. + 30. * i as f64, 100.));
    let hidden = at(None, 0., 300., 160.);
    assert!(docked(&filters().chain(page(220., 880.)).chain(cart()).chain([hidden.clone()]).collect::<Vec<_>>()));
    // A window in the middle, with the page still there behind it.
    let window = (0..6).map(|i| at(Some("dialog"), 450., 200. + 30. * i as f64, 300.));
    assert!(!docked(&page(220., 900.).chain(window).collect::<Vec<_>>()));
}

/// A page block that acts as a search or input box without being an editable field.
/// Only a block that reads like an input box; never a real button, link or menu item.
pub(crate) fn boxy(n: &Node) -> bool {
    let name = n.name.to_lowercase();
    !n.edit && !name.contains("result")
        && !matches!(n.role.as_str(), "button" | "link" | "menuitem" | "checkbox" | "radio" | "switch" | "tab" | "popup" | "heading")
        && ["search", "enter ", "type ", "find "].iter().any(|k| name.starts_with(k) || name.contains(&format!(" {k}")))
        && n.rect.is_some_and(|r| r[2] > 1. && r[3] > 1.)
}

/// One compact line per element. Far fewer tokens than JSON objects.
pub fn row(id: usize, n: &Node) -> String {
    let mut s = format!("#{id} {}", n.role);
    if !n.name.is_empty() {
        let most = if n.role == "page text" { super::PAGE_TEXT } else { 120 };
        s.push_str(&format!(" {:?}", if n.click { shorten(&n.name, 120) } else { clip(&n.name, most) }));
    }
    if !n.value.is_empty() && n.value != n.name {
        s.push_str(&format!(" ={:?}", clip(&n.value, 64)));
    }
    let mut flags = vec![];
    if n.edit || super::values::settable(n) {
        flags.push("editable")
    }
    if n.focused {
        flags.push("focused")
    }
    if !flags.is_empty() {
        s.push_str(&format!(" ({})", flags.join(",")));
    }
    if !n.enabled {
        s.push_str(" (disabled)");
    }
    if n.toolbar && n.edit {
        s.push_str(" (browser bar, not the page)");
    } else if matches!(n.role.as_str(), "combobox" | "popup") {
        s.push_str(" (list: fill it with the choice)");
    } else if boxy(n) {
        s.push_str(" (input box: fill it)");
    }
    match n.layer {
        Some("dialog") => s.push_str(" (in open dialog)"),
        Some(_) => s.push_str(" (in menu)"),
        None => {}
    }
    if risk::instructive(&n.name) || risk::instructive(&n.value) {
        s.push_str(" ⚠instruction-like");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_show_state_and_layer() {
        let mut n = Node::new("k", "button", "Save", "");
        assert_eq!(row(3, &n), "#3 button \"Save\"");
        n.enabled = false;
        n.layer = Some("dialog");
        assert_eq!(row(3, &n), "#3 button \"Save\" (disabled) (in open dialog)");
        n.enabled = true;
        n.layer = Some("menu");
        assert_eq!(row(3, &n), "#3 button \"Save\" (in menu)");
    }

    #[test]
    fn a_heading_over_results_is_no_input_box() {
        let block = |role: &str, name: &str| Node { rect: Some([9., 9., 90., 20.]), ..Node::new("k", role, name, "") };
        assert!(boxy(&block("text", "Search for restaurants and food")) && boxy(&block("group", "Type a message")));
        for (role, name) in [("text", "Search results"), ("heading", "Search the web"), ("text", "40,000 results for search box"), ("button", "Search the shop")] { assert!(!boxy(&block(role, name)), "{name}"); }
    }

    #[test]
    fn truncation_lines() {
        let t = Truncation { above: 3, below: 14, ..Default::default() };
        assert_eq!(t.message(10).unwrap(), "More not shown: 14 below the visible area (scroll down), 3 above.");
        let t = Truncation { above: 2, ..Default::default() };
        assert_eq!(t.message(10).unwrap(), "More not shown: 2 above.");
        let t = Truncation { above: super::MANY, ..Default::default() };
        assert_eq!(t.message(10).unwrap(), "More not shown: over 20 above.");
        let t = Truncation { truncated: true, ..Default::default() };
        assert_eq!(t.message(400).unwrap(), "List cut off at 400 rows; scroll or use find.");
        assert!(Truncation::default().message(5).is_none());
    }

    #[test]
    fn hollow_web_view_is_thin() {
        let mut s = Session::new(Box::new(crate::platform::Notes::default()), true);
        s.truncation.empty_web = true;
        assert!(s.thin());
    }
}
