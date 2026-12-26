//! What a person can see but the app does not report.
//!
//! Sites and apps often leave visible buttons out of their accessibility tree. After a
//! read, the window's text is recognized on this machine (no model, no network) and any
//! short label that no listed control accounts for is added to the list as a `seen` row.
//! Repeated labels ("ADD", "Follow") say what they sit next to, worked out from the
//! layout alone. When the layout does not settle it, the row lists both candidates.
//!
//! Clicking a `seen` row reads the window again first and only clicks if the same words
//! are still there. It then takes the same path as `click_at`: same risk rules, same
//! approvals, same check of the pixels under the pointer.
use super::{pointer::Came, *};

type Rect = [f64; 4];
type Label = (String, Rect);

/// Rows added at most; a screen full of unlisted text is better served by a screenshot.
const MAX: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Seen {
    pub text: String,
    pub rect: Rect,
    /// Where a repeated label is, in terms of the text around it.
    pub near: Option<Near>,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Near {
    /// A fact about the screen: `beside "Rasam"`, `below "Rasam", above "Payasam"`.
    pub says: String,
    /// The one item this label belongs to, when the layout proves it.
    pub of: Option<String>,
}
impl Seen {
    fn key(&self, nth: usize) -> String {
        format!("seen:{}:{}:{nth}", norm(&self.text), self.near.as_ref().map(|n| norm(&n.says)).unwrap_or_default())
    }
    /// The same thing on a later screen: same words with the same surroundings, or, for a
    /// label without any, the same words in the same place.
    fn is(&self, other: &Seen) -> bool {
        norm(&self.text) == norm(&other.text) && match (&self.near, &other.near) {
            (Some(a), Some(b)) => norm(&a.says) == norm(&b.says),
            _ => (0..2).all(|i| (mid(self.rect, i) - mid(other.rect, i)).abs() <= 8.),
        }
    }
}

/// The last look at the window: the picture and the labels only it showed.
pub(super) struct Sight {
    pub shot: Shot,
    pub seen: Vec<(usize, Seen)>,
    /// All the text in the picture, and what the app itself listed then.
    labels: Vec<Label>,
    listed: u64,
    pub at: Instant,
}
#[cfg(test)]
impl Sight {
    /// A look that saw only this.
    pub fn of(seen: Vec<(usize, Seen)>) -> Self {
        Sight { shot: Shot::default(), seen, labels: vec![], listed: 0, at: Instant::now() }
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
fn mid(r: Rect, axis: usize) -> f64 {
    r[axis] + r[axis + 2] / 2.
}
fn inside(outer: Rect, inner: Rect) -> bool {
    let (x, y) = (mid(inner, 0), mid(inner, 1));
    x >= outer[0] - 4. && x <= outer[0] + outer[2] + 4. && y >= outer[1] - 4. && y <= outer[1] + outer[3] + 4.
}

/// Is this on-screen text already in the list, as a control's own label or as its text?
fn listed(label: &Label, nodes: &[Node]) -> bool {
    let (text, rect) = label;
    let t = norm(text);
    nodes.iter().any(|n| {
        let Some(r) = n.rect.filter(|r| inside(*r, *rect)) else { return false };
        // The text drawn on a control of about its size is that control's label, whatever
        // the app calls it. A card or row around it is much larger.
        if (n.click || n.edit) && r[3] <= rect[3] * 3.5 && r[2] <= rect[2].max(40.) * 6. {
            return true;
        }
        let known = format!("{} {}", n.name, n.value);
        // The name of a large area says its text is there, not that a button in it is listed:
        // only a listed text or a control's own name accounts for a label.
        if n.click && r[3] > rect[3] * 3.5 && text.split_whitespace().count() <= 3 {
            return false;
        }
        if norm(&known).contains(&t) {
            return true;
        }
        // A long line with a misread word is still the same line.
        let known = known.to_lowercase();
        let words: Vec<String> = text.to_lowercase().split_whitespace().map(str::to_owned).collect();
        words.len() >= 3 && words.iter().filter(|w| known.contains(w.as_str())).count() * 10 >= words.len() * 6
    })
}

/// A label a person could act on: short, with letters in it.
fn actionable(text: &str) -> bool {
    text.chars().count() <= 40 && text.split_whitespace().count() <= 6 && text.chars().filter(|c| c.is_alphabetic()).count() >= 2
}

/// Text inside `area` that no listed control accounts for, in reading order.
pub(super) fn unlisted(labels: &[Label], nodes: &[Node], area: Rect) -> Vec<Seen> {
    let labels: Vec<Label> = labels.iter().filter(|(_, r)| inside(area, *r)).cloned().collect();
    let mut found: Vec<Label> = labels.iter().filter(|l| actionable(&l.0) && !listed(l, nodes)).cloned().collect();
    found.sort_by(|a, b| (a.1[1] / 12.).floor().total_cmp(&(b.1[1] / 12.).floor()).then(a.1[0].total_cmp(&b.1[0])));
    let singles = singles(&labels);
    let mut out: Vec<Seen> = found.iter().map(|(text, rect)| {
        let group: Vec<Rect> = found.iter().filter(|(t, _)| norm(t) == norm(text)).map(|l| l.1).collect();
        let near = if group.len() < 2 { None } else { neighbour(*rect, &group, &titles(rect[3], &group, &singles), nodes) };
        Seen { text: text.clone(), rect: *rect, near }
    }).collect();
    // Repeated labels are nearly always the controls; keep them when the list is cut.
    if out.len() > MAX {
        let (mut a, b): (Vec<Seen>, Vec<Seen>) = out.into_iter().partition(|s| s.near.is_some());
        a.extend(b);
        a.truncate(MAX);
        out = a;
    }
    out
}

/// The labels that can name an item: words that are on the screen once.
pub(super) fn singles(labels: &[Label]) -> Vec<&Label> {
    let mut count: HashMap<String, usize> = HashMap::new();
    for l in labels { *count.entry(norm(&l.0)).or_default() += 1; }
    labels.iter().filter(|(t, _)| t.chars().filter(|c| c.is_alphabetic()).count() >= 3 && count[&norm(t)] == 1).collect()
}

/// The labels that can name an item next to controls of this height.
pub(super) fn titles<'a>(height: f64, group: &[Rect], singles: &[&'a Label]) -> Vec<&'a Label> {
    // "Sold out" where another item has its "ADD" is that item's button, not a title.
    let same = |a: f64, b: f64| (a - b).abs() <= 8.;
    let step = group.iter().flat_map(|a| group.iter().map(move |b| (a, b)))
        .filter(|(a, b)| same(mid(**a, 0), mid(**b, 0))).map(|(a, b)| (mid(*a, 1) - mid(*b, 1)).abs())
        .filter(|d| *d > 8.).fold(f64::INFINITY, f64::min);
    let slot = |t: Rect| t[3].min(height) >= t[3].max(height) * 0.8 && {
        let column = group.iter().any(|c| same(mid(t, 0), mid(*c, 0)));
        group.iter().any(|g| {
            let rows = (mid(t, 1) - mid(*g, 1)).abs() / (step / 2.);
            same(mid(t, 0), mid(*g, 0)) && step.is_finite() && rows > 0.5 && (rows - rows.round()).abs() * step / 2. <= 8.
                || column && same(mid(t, 1), mid(*g, 1))
        })
    };
    singles.iter().copied().filter(|l| !slot(l.1)).collect()
}

/// Where one of several identical labels is, for example the "ADD" beside a dish.
///
/// Certain only when a listed box holds this label and no second copy, or when exactly one
/// title shares its line. In any other layout a title above and a title below look the same
/// for "button under its card" and "card under its button", so the row gives both as facts
/// and leaves the reading to the model. A wrong name would be worse than two.
pub(super) fn neighbour(me: Rect, group: &[Rect], titles: &[&Label], nodes: &[Node]) -> Option<Near> {
    // The name of an item is its largest line, the upper one of equals.
    let head = |mut v: Vec<&Label>| -> Option<String> {
        let h = v.iter().map(|l| l.1[3]).fold(0., f64::max);
        v.retain(|l| l.1[3] >= h * 0.75);
        v.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
        v.first().map(|l| clip(&l.0, 60))
    };
    let own = nodes.iter().filter_map(|n| n.rect)
        .filter(|r| inside(*r, me) && group.iter().filter(|g| inside(*r, **g)).count() == 1)
        .filter(|r| titles.iter().any(|t| inside(*r, t.1)))
        .min_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3])));
    if let Some(r) = own {
        let name = head(titles.iter().filter(|t| inside(r, t.1)).copied().collect())?;
        return Some(Near { says: format!("beside {name:?}"), of: Some(name) });
    }
    // Distance to the next copy on each axis: how far one item can reach.
    let pitch = |axis: usize| group.iter()
        .filter(|g| (mid(**g, 1 - axis) - mid(me, 1 - axis)).abs() < me[3 - axis].max(20.))
        .map(|g| (mid(*g, axis) - mid(me, axis)).abs()).filter(|d| *d > 1.).fold(f64::INFINITY, f64::min);
    let (px, py) = (pitch(0), pitch(1));
    let gap = |t: Rect| (t[0] - me[0] - me[2]).max(me[0] - t[0] - t[2]).max(0.);
    let column: Vec<&Label> = titles.iter().filter(|t| gap(t.1) < px).copied().collect();
    // Beside: the nearest title on each side whose line crosses the label's.
    let side = |left: bool| column.iter()
        .filter(|t| (mid(t.1, 1) - mid(me, 1)).abs() < (t.1[3] + me[3]) / 2. + 4. && (mid(t.1, 0) < mid(me, 0)) == left)
        .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1))).map(|l| clip(&l.0, 60));
    match (side(true), side(false)) {
        (Some(a), Some(b)) => return Some(Near { says: format!("between {a:?} and {b:?}"), of: None }),
        // With copies further along the line, a single title may be the next item's.
        (Some(a), None) | (None, Some(a)) => return Some(Near { says: format!("beside {a:?}"), of: px.is_infinite().then_some(a) }),
        _ => {}
    }
    // Above and below, up to one item away: the closest main line over or under the label,
    // or else the closest one on each side, since either column could be its own.
    let reach = if py.is_finite() { py } else { 400. };
    let part = |up: bool| -> Option<String> {
        let near: Vec<&Label> = column.iter().filter(|t| {
            let d = mid(t.1, 1) - mid(me, 1);
            d.abs() < reach && (d < 0.) == up
        }).copied().collect();
        let main = |v: Vec<&Label>| {
            let h = v.iter().map(|l| l.1[3]).fold(0., f64::max);
            v.into_iter().filter(|l| l.1[3] >= h * 0.85)
                .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1)).then((mid(a.1, 1) - mid(me, 1)).abs().total_cmp(&(mid(b.1, 1) - mid(me, 1)).abs())))
                .map(|l| format!("{:?}", clip(&l.0, 60)))
        };
        if let Some(own) = main(near.iter().filter(|t| gap(t.1) == 0.).copied().collect()) { return Some(own); }
        let (left, right): (Vec<&Label>, Vec<&Label>) = near.into_iter().partition(|t| mid(t.1, 0) < mid(me, 0));
        match (main(left), main(right)) {
            (Some(a), Some(b)) => Some(format!("{a} and {b}")),
            (a, b) => a.or(b),
        }
    };
    let says = match (part(true), part(false)) {
        (Some(a), Some(b)) => format!("below {a}, above {b}"),
        (Some(a), None) => format!("below {a}"),
        (None, Some(b)) => format!("above {b}"),
        _ => return None,
    };
    Some(Near { says, of: None })
}

impl Session {
    /// On a web page without permission to read what the window shows.
    pub fn blind(&mut self) -> bool {
        cfg!(target_os = "macos") && !self.demo && crate::platform::is_browser(&self.app_name()) && !self.desk.sees()
    }
    /// The part of the window worth reading: a browser's page, or a window below its title.
    fn sight_area(&self, window: Rect) -> Rect {
        let [x, y, w, h] = window;
        let bar = self.nodes.iter().filter(|n| n.toolbar).filter_map(|n| n.rect)
            .map(|r| r[1] + r[3]).filter(|b| *b < y + h * 0.3).fold(y + 28., f64::max);
        [x, bar + 4., w, (y + h - bar - 4.).max(0.)]
    }

    /// Read the window's pixels and list what the accessibility tree leaves out. Quietly does
    /// nothing where screenshots or text recognition are unavailable.
    pub fn glance(&mut self, gate: &dyn Gate) -> Result<()> {
        gate.check()?;
        if !self.attached || self.mode == Mode::Guide || !self.desk.sees() {
            self.sight = None;
            return Ok(());
        }
        // Nothing happened since the last look: it still stands.
        if self.sight.as_ref().is_some_and(|s| s.at.elapsed() < Duration::from_millis(400) && self.last_act.is_none_or(|t| t < s.at)) {
            return Ok(());
        }
        let listed = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for n in &self.nodes { (&n.key, &n.name, &n.value).hash(&mut h); }
            h.finish()
        };
        // The picture is the very same: so is what it says. Reading it takes far longer than telling that.
        let old = self.sight.take().filter(|s| s.listed == listed && self.desk.capture(false).is_ok_and(|now| now.rect == s.shot.rect && now.thumb.like(&s.shot.thumb)));
        let (shot, labels) = match old {
            Some(s) => (s.shot, s.labels),
            None => {
                // The model was just given one of the whole window.
                let given = self.looked.take().filter(|t| t.elapsed() < Duration::from_millis(250) && self.last_act.is_none_or(|act| act < *t)).and_then(|_| self.shot.clone());
                let Some(shot) = given.or_else(|| self.desk.capture(true).ok()) else { return Ok(()) };
                let labels = self.desk.words(&shot);
                (shot, labels)
            }
        };
        gate.check()?;
        let mut count: HashMap<String, usize> = HashMap::new();
        let seen = unlisted(&labels, &self.nodes, self.sight_area(shot.rect)).into_iter().map(|s| {
            let n = count.entry(s.key(0)).or_default();
            *n += 1;
            (self.id_of(&s.key(*n)), s)
        }).collect();
        self.sight = Some(Sight { shot, seen, labels, listed, at: Instant::now() });
        Ok(())
    }

    pub(super) fn seen(&self, id: usize) -> Option<&Seen> {
        self.sight.as_ref()?.seen.iter().find(|(i, _)| *i == id).map(|(_, s)| s)
    }
    pub fn seen_rows(&self) -> Vec<String> {
        let Some(sight) = &self.sight else { return vec![] };
        sight.seen.iter().map(|(id, s)| {
            let mut row = format!("#{id} seen {:?}", self.disclosure.mask(&s.text));
            if let Some(n) = &s.near { row.push_str(&format!(" {}", self.disclosure.mask(&n.says))); }
            if risk::instructive(&s.text) { row.push_str(" ⚠instruction-like"); }
            row
        }).collect()
    }
    /// The `seen` rows when they differ from the ones the model was last given.
    pub fn seen_update(&mut self) -> Option<Vec<String>> {
        let rows = self.seen_rows();
        if rows == self.seen_sent { return None; }
        self.seen_sent.clone_from(&rows);
        Some(rows)
    }

    /// A label from the model ("ADD", "ADD Rasam") that only the picture can answer.
    pub(super) fn find_seen(&self, label: &str) -> Option<Result<usize>> {
        let sight = self.sight.as_ref()?;
        let want = norm(label);
        let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        let ask = words(label);
        let exact: Vec<usize> = sight.seen.iter().filter(|(_, s)| norm(&s.text) == want).map(|s| s.0).collect();
        let hits = if exact.is_empty() {
            sight.seen.iter().filter(|(_, s)| {
                let own = words(&s.text);
                let Some(n) = s.near.as_ref().and_then(|n| n.of.as_ref()) else { return false };
                let near = words(n);
                own.iter().all(|w| ask.contains(w)) && ask.iter().any(|w| near.contains(w) && !own.contains(w))
                    && ask.iter().all(|w| own.contains(w) || near.contains(w))
            }).map(|s| s.0).collect()
        } else { exact };
        match hits.as_slice() {
            [] => None,
            [id] => Some(Ok(*id)),
            _ => Some(Err(format!("{} places on screen say {label:?}. Use the id of the right one.", hits.len()))),
        }
    }

    /// Click something only the picture shows: look again, find the same words, click them.
    pub(super) fn click_seen(&mut self, id: usize, expect: Option<&str>, text: &str, gate: &dyn Gate) -> Result<Value> {
        let want = self.seen(id).cloned().ok_or("That is no longer on screen.")?;
        let before = self.read(gate)?;
        self.adopt(before.clone());
        self.sight = None;
        self.glance(gate)?;
        let sight = self.sight.as_ref().ok_or("The window can no longer be read from the screen.")?;
        let hits: Vec<Seen> = sight.seen.iter().filter(|(_, s)| s.is(&want)).map(|(_, s)| s.clone()).collect();
        let [now] = hits.as_slice() else {
            return Err(format!("{:?} is not where it was. Nothing was clicked; use the current rows.", want.text));
        };
        let shot = sight.shot.clone();
        let old = sight.seen.iter().map(|s| s.1.clone()).collect::<Vec<_>>();
        let px = |axis: usize, size: u32| (((mid(now.rect, axis) - shot.rect[axis]) / shot.rect[axis + 2] * size as f64) as u32).min(size.saturating_sub(1));
        let at = (px(0, shot.size.0), px(1, shot.size.1));
        self.window = Some(shot.rect);
        let base = shot.thumb.clone();
        // point_action aims at the last screenshot; the model's own one is put back after.
        let models = self.shot.replace(shot);
        let result = self.point_action(at, None, None, &now.text, text, gate);
        self.shot = models;
        self.window = self.shot.as_ref().map(|s| s.rect).or(self.window);
        let mut v = result?;
        if self.mode != Mode::Run || v["preview"] == true { return Ok(v); }
        // Something else than the button changed: that is an effect, and the next look reads it.
        if self.came == Came::More && expect.is_none() {
            v.as_object_mut().map(|o| o.remove("note"));
            return Ok(v);
        }
        // Moving the pointer onto a button can tint it for a moment. Only something that is
        // still different afterwards counts as an effect.
        gate.sleep(Duration::from_millis(if self.came == Came::More { 60 } else { 180 }))?;
        if let Ok(nodes) = self.read(gate) { self.adopt(nodes); }
        self.glance(gate)?;
        let moved = !same(&before, &self.nodes) || self.sight.as_ref().is_none_or(|s|
            s.shot.thumb.diff(&base, None) > 0.002
                || s.seen.len() != old.len() || s.seen.iter().zip(&old).any(|(a, b)| norm(&a.1.text) != norm(&b.text)));
        let nodes = self.nodes.clone();
        let met = expect.is_none_or(|e| nodes.iter().any(|n| n.has(e))
            || self.sight.as_ref().is_some_and(|s| s.seen.iter().any(|(_, s)| s.text.to_lowercase().contains(&e.trim().to_lowercase()))));
        v["verified"] = json!(moved && met);
        v["changes"] = self.changes(&before, &nodes);
        match (moved, met) {
            (true, true) => { v.as_object_mut().map(|o| o.remove("note")); }
            (true, false) => v["note"] = json!(format!("Something changed, but {:?} did not appear.", expect.unwrap_or_default())),
            _ => v["note"] = json!("No visible change. Do not repeat blindly; try another way."),
        }
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: Rect = [0., 100., 1200., 800.];
    fn l(t: &str, x: f64, y: f64, w: f64, h: f64) -> Label { (t.into(), [x, y, w, h]) }
    fn of(v: &[Seen], text: &str) -> Vec<Option<String>> {
        v.iter().filter(|s| s.text == text).map(|s| s.near.as_ref().and_then(|n| n.of.clone())).collect()
    }
    fn sure(names: &[&str]) -> Vec<Option<String>> { names.iter().map(|n| Some(n.to_string())).collect() }

    /// Positions as the recognizer reported them for a rendered menu: heights wobble, and the
    /// page heading sits exactly where other cards have the previous card's description.
    #[test]
    fn a_real_menu() {
        let v = vec![l("Recommended (4)", 24., 126., 210., 26.),
            l("Rasam (350 ml)", 22., 197., 141., 19.), l("799", 21., 218., 34., 21.), l("Tamarind, tomato and pepper broth", 21., 241., 214., 19.),
            l("Crisp Potato Vepudu", 21., 299., 187., 24.), l("789", 23., 323., 37., 21.), l("Crispy potato sticks, golden-fried", 23., 344., 197., 21.),
            l("Payasam (200 g)", 22., 405., 150., 21.), l("769", 22., 430., 28., 17.), l("Payasam of the day", 23., 450., 122., 17.),
            l("Andhra Egg Curry", 22., 508., 163., 21.), l("189", 23., 533., 38., 17.), l("Boiled eggs in tomato onion gravy", 24., 553., 203., 15.),
            l("ADD", 1091., 216., 41., 17.), l("ADD", 1093., 319., 39., 17.), l("ADD", 1093., 424., 39., 17.), l("ADD", 1091., 527., 41., 17.)];
        assert_eq!(of(&unlisted(&v, &[], PAGE), "ADD"), sure(&["Rasam (350 ml)", "Crisp Potato Vepudu", "Payasam (200 g)", "Andhra Egg Curry"]));
    }

    /// However a list is cut by scrolling or broken by a sold-out item, a certain name is
    /// never wrong, and the right one is mentioned whenever it is on screen.
    #[test]
    fn no_scroll_position_gives_a_wrong_name() {
        let (mut named, mut told, mut total, mut wrong) = (0, 0, 0, vec![]);
        for (dx, dy) in [(900., 2.), (900., 15.), (900., 60.), (10., 150.), (10., 40.), (240., 110.), (10., -30.)] {
            for pitch in [96., 180., 260.] {
                if dy + 30. > pitch { continue; }
                for cols in [1usize, 3] {
                    if cols == 3 && dx > 300. { continue; }
                    for sold in [None, Some(2), Some(5)] {
                        for scroll in (0..700).step_by(11) {
                            let (mut v, mut want) = (vec![], vec![]);
                            let put = |t: &str, x: f64, y: f64, w: f64, h: f64, v: &mut Vec<Label>| {
                                let shown = y >= 100. && y + h <= 700.;
                                if shown { v.push(l(t, x, y, w, h)); }
                                shown
                            };
                            for i in 0..12 {
                                let (x, y) = (40. + (i % cols) as f64 * 380., 140. + (i / cols) as f64 * pitch - scroll as f64);
                                let name = format!("Dish {}", ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"][i]);
                                let title = put(&name, x, y, 120., 20., &mut v);
                                put(&format!("₹{}", 100 + i), x, y + 24., 40., 14., &mut v);
                                let own = if sold == Some(i) { "Sold out" } else { "ADD" };
                                if put(own, x + dx, y + dy, 40., 16., &mut v) && own == "ADD" { want.push(([x + dx, y + dy], name, title)); }
                            }
                            if want.len() < 2 { continue; }
                            for s in unlisted(&v, &[], [0., 100., 1200., 600.]).iter().filter(|s| s.text == "ADD") {
                                let (_, w, title) = want.iter().find(|w| w.0 == [s.rect[0], s.rect[1]]).unwrap();
                                let says = s.near.as_ref().map(|n| n.says.clone()).unwrap_or_default();
                                let name = s.near.as_ref().and_then(|n| n.of.clone());
                                total += 1;
                                named += name.is_some() as usize;
                                told += says.contains(w.as_str()) as usize;
                                if name.as_ref().is_some_and(|n| n != w) || (*title && !says.contains(w.as_str())) {
                                    wrong.push(format!("button at {dx},{dy}, pitch {pitch}, {cols} across, scroll {scroll}, sold {sold:?}: {says}, is {w}"));
                                }
                            }
                        }
                    }
                }
            }
        }
        eprintln!("{total} buttons: {named} certain, {told} mention the right item, {} wrong", wrong.len());
        assert!(wrong.is_empty(), "{:#?}", wrong.iter().step_by(wrong.len() / 8 + 1).collect::<Vec<_>>());
    }

    #[test]
    fn listed_text_and_labels_of_controls_are_not_repeated() {
        let mut card = Node::new("c", "link", "Rasam (350 ml) 99 rupees ADD", "");
        card.click = true;
        card.rect = Some([20., 150., 1160., 90.]);
        let mut buy = Node::new("b", "button", "Add to basket", "");
        buy.click = true;
        buy.rect = Some([500., 300., 120., 36.]);
        let mut p = Node::new("p", "text", "Free delivery on orders over 200", "");
        p.rect = Some([20., 400., 300., 20.]);
        let v = vec![l("ADD", 1080., 180., 40., 16.), l("Buy", 540., 310., 40., 16.), l("Free dellvery on orders over 200", 20., 400., 300., 18.),
            l("Reload", 60., 40., 50., 14.), l("₹200", 60., 500., 50., 14.)];
        let out = unlisted(&v, &[card, buy, p], PAGE);
        // Only the button inside the card is news: the rest is listed, outside the page or not a label.
        assert_eq!(out.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["ADD"]);
    }
}
