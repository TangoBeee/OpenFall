//! Controls that hold a value: a slider, a stepper, a list, a switch or a date. The model says what
//! it has to be. How to get there is worked out here, and what came of it is read back.
use super::*;
use crate::engine::dates;
use chrono::{Datelike, NaiveDate};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind { Switch, Number, List, Day }

fn today() -> NaiveDate { chrono::Local::now().date_naive() }
/// The signs of a list that opens, and the names that fonts of icons have for them.
const OPENS: [&str; 10] = ["▾", "▼", "⌄", "⏷", "▿", "﹀", "expand_more", "arrow_drop_down", "keyboard_arrow_down", "unfold_more"];
/// A choice without what only decorates it: "Goa ▾" and "✓ Goa" are Goa.
fn bare(s: &str) -> String {
    let marks = |c: char| c.is_whitespace() || "▾▼⌄⏷▿﹀✓✔●○•…:".contains(c);
    let s = OPENS.iter().fold(s.trim(), |s, t| s.strip_suffix(t).unwrap_or(s).trim_end());
    s.trim_matches(marks).split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}
/// Does what a list shows carry this name: "Large" for "Large (5 m)", and not "United" for "United Kingdom"?
fn names(shown: &str, asked: &str) -> bool {
    shown == asked || !asked.is_empty() && shown.strip_prefix(asked).is_some_and(|r| r.trim_start().starts_with(['(', '[', '-', '–', '—', ',', ':', '/', '|', '·']))
}
/// Is this field the day (0), the month (1) or the year (2) of a date?
fn part(n: &Node) -> Option<usize> {
    let first = n.name.split_whitespace().next()?.to_lowercase();
    [["day", "tag", "jour", "día", "dia", "giorno", "dag", "दिन", "日"], ["month", "monat", "mois", "mes", "mês", "mese", "maand", "महीना", "月"], ["year", "jahr", "année", "año", "ano", "anno", "jaar", "वर्ष", "年"]]
        .iter().position(|w| w.contains(&first.as_str())).filter(|_| n.role == "stepper" && n.edit && !n.toolbar)
}
/// Is this about a day, by its name or by what it holds?
fn dated(n: &Node) -> bool {
    let all = format!("{} {}", n.name, n.value).to_lowercase();
    let words: Vec<&str> = all.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    n.role == "datefield" || dates::written(&all, today()).is_some() || !dates::read(&n.value, today()).is_empty() || !dates::read(&n.name, today()).is_empty()
        || ["check in", "check out", "add dates", "日期", "日付", "तारीख"].iter().any(|k| words.join(" ").contains(k))
        || words.iter().any(|w| ["date", "dates", "day", "checkin", "checkout", "arrival", "arrive", "departure", "depart", "return", "due", "deadline", "birthday", "dob", "born", "start", "starts", "end", "ends", "from", "until", "when",
            "datum", "fecha", "data", "tarih", "anreise", "abreise", "arrivée", "départ", "llegada", "salida", "arrivo", "partenza"].contains(w))
}
/// On or off, as a control tells it or a request says it.
fn truth(s: &str) -> Option<bool> {
    match s.trim().to_lowercase().as_str() {
        "on" | "1" | "true" | "yes" | "checked" | "check" | "enabled" | "selected" | "ticked" => Some(true),
        "off" | "0" | "false" | "no" | "unchecked" | "uncheck" | "disabled" | "unselected" | "unticked" => Some(false),
        _ => None,
    }
}
/// The number in "20%", "-81", "3 nights", "1,200" or "1:30".
fn number(s: &str) -> Option<f64> {
    let s = s.replace(['−', '–'], "-");
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let end = s[start..].find(|c: char| !c.is_ascii_digit() && !".,:".contains(c)).map_or(s.len(), |e| start + e);
    let text = s[start..end].trim_end_matches(['.', ',', ':']);
    let minus = s[..start].trim_end().ends_with('-') || start > 1 && s[..start].ends_with('.') && s[..start - 1].ends_with('-');
    let parts: Vec<&str> = text.split(':').collect();
    let size = if parts.len() > 1 { parts.iter().try_fold(0., |a, p| p.parse::<f64>().ok().map(|p| a * 60. + p))? } else {
        // Thousands, and the hundreds of thousands of India: 1,200 and 1,20,000. Else it is a fraction.
        let groups: Vec<usize> = text.split('.').next()?.split(',').skip(1).map(str::len).collect();
        let grouped = groups.last() == Some(&3) && groups.iter().all(|g| (2..4).contains(g));
        let plain = if text.contains(',') && !grouped { text.replace(',', ".") } else { text.replace(',', "") };
        plain.parse::<f64>().ok().map(|v| if start > 0 && s[..start].ends_with('.') { v / 10f64.powi(plain.len() as i32) } else { v })?
    };
    Some(if minus { -size } else { size })
}
fn close(a: f64, b: f64) -> bool { (a - b).abs() < 1e-6_f64.max(b.abs() * 1e-9) }

/// What `fill` does with a control, other than writing into it. None where it can only write, or
/// where there is no value to set.
pub(super) fn kind(n: &Node, to: &str) -> Option<Kind> {
    let day = || !to.is_empty() && !dates::read(to, today()).is_empty();
    // Many pages draw their lists as plain words with such a sign behind them.
    let opens = n.name.chars().count() < 80 && OPENS.iter().any(|t| n.name.trim_end().ends_with(t)) && !bare(&n.name).is_empty();
    match n.role.as_str() {
        // One part of a date, and the whole date for it.
        "stepper" if n.edit && part(n).is_some() && to.trim().parse::<f64>().is_err() && day() => Some(Kind::Day),
        _ if n.edit => None,
        "checkbox" | "switch" | "radio" => Some(Kind::Switch),
        "slider" | "stepper" => Some(Kind::Number),
        "datefield" => Some(Kind::Day),
        "text" | "heading" | "link" if !super::targets::boxy(n) && !(opens && n.role == "text") => None,
        _ if day() && dated(n) => Some(Kind::Day),
        "popup" | "combobox" | "menubutton" => Some(Kind::List),
        _ if opens && (n.click || n.role == "text") => Some(Kind::List),
        _ if n.click && matches!(n.value.as_str(), "on" | "off") && truth(to).is_some() => Some(Kind::Switch),
        _ => None,
    }
}
/// A list that shows that nothing is chosen yet: "-None-", "Select…". What is written into starts empty.
pub(super) fn unchosen(n: &Node) -> bool {
    let v = bare(&n.value).trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    n.role == "combobox" && (matches!(v.as_str(), "none" | "select" | "choose" | "any" | "not selected" | "nothing selected") || ["select ", "choose ", "please select", "please choose", "pick "].iter().any(|k| v.starts_with(k)))
}
/// Is it a field to search with, or for whom a message is? What such a one offers is not the same as what was written.
pub(super) fn searches(n: &Node) -> bool {
    n.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "search" | "find" | "to" | "cc" | "bcc" | "recipient" | "recipients" | "ask" | "query"))
}
/// Shown to the model as something it can `fill`.
pub(super) fn settable(n: &Node) -> bool { matches!(kind(n, ""), Some(Kind::Number | Kind::List | Kind::Day)) }

/// So many squares with a number make a calendar.
const CALENDAR: usize = 10;

/// A month of a calendar on the screen: which, counted from the year 0, where its name stands and
/// its squares, each with its number.
struct Month { which: i32, at: [f64; 4], days: Vec<(usize, u32)> }

/// The months that are shown with their days, in order. So many days make a calendar: once it is
/// known for one, fewer do, as it may hang over the end of the window.
fn months(nodes: &[Node], today: NaiveDate, least: usize) -> Vec<Month> {
    let mid = |r: [f64; 4]| (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    let page = |n: &&Node| !n.toolbar;
    let years: Vec<(i32, [f64; 4])> = nodes.iter().filter(page).filter_map(|n| dates::year_of(&n.name).or_else(|| dates::year_of(&n.value)).zip(n.rect)).collect();
    let mut heads: Vec<(i32, [f64; 4])> = nodes.iter().filter(page).filter_map(|n| {
        let (at, (year, month)) = (n.rect?, dates::month_of(&n.name).or_else(|| dates::month_of(&n.value))?);
        // Its year may stand beside it, or be left out for the months to come.
        let beside = || years.iter().filter(|y| (mid(y.1).1 - mid(at).1).abs() < 40. && (mid(y.1).0 - mid(at).0).abs() < 250.).min_by(|a, b| (mid(a.1).0 - mid(at).0).abs().total_cmp(&(mid(b.1).0 - mid(at).0).abs())).map(|y| y.0);
        let year = year.or_else(beside).unwrap_or(today.year() + i32::from(month < today.month()));
        Some((year * 12 + month as i32 - 1, at))
    }).collect();
    heads.dedup_by(|a, b| a.0 == b.0 && (a.1[1] - b.1[1]).abs() < 30.);
    let all = heads.clone();
    let mut out: Vec<Month> = heads.into_iter().filter_map(|(which, at)| {
        let (x, y) = mid(at);
        // The next one to either side, and the next one below.
        let row = |o: &&(i32, [f64; 4])| (mid(o.1).1 - y).abs() < 30. && (mid(o.1).0 - x).abs() > 60.;
        let right = all.iter().filter(row).map(|o| mid(o.1).0).filter(|o| *o > x).fold(f64::MAX, f64::min);
        let left = all.iter().filter(row).map(|o| mid(o.1).0).filter(|o| *o < x).fold(f64::MIN, f64::max);
        let (left, right) = (if left > f64::MIN { (left + x) / 2. } else { x - 420. }, if right < f64::MAX { (right + x) / 2. } else { x + 420. });
        let below = all.iter().map(|o| mid(o.1)).filter(|o| o.1 > y + 60. && o.0 > left && o.0 < right).map(|o| o.1).fold(y + 620., f64::min);
        let mut days: Vec<(usize, u32, f64)> = nodes.iter().enumerate().filter(|(_, n)| !n.toolbar && !n.edit).filter_map(|(i, n)| {
            let (cx, cy) = n.rect.filter(|r| r[2] < 180. && r[3] < 140.).map(mid)?;
            let full = dates::read(&n.name, today);
            let day = match full[..] { [d] if d.year() * 12 + d.month0() as i32 == which => Some(d.day()), [] => dates::day_of(&n.name), _ => None };
            (cx > left && cx < right && cy > y + 4. && cy < below).then_some(()).and(day).map(|d| (i, d, cx))
        }).collect();
        // An eighth column holds the numbers of the weeks.
        let mut columns: Vec<f64> = vec![];
        for d in &days { if !columns.iter().any(|c| (c - d.2).abs() < 8.) { columns.push(d.2); } }
        if columns.len() == 8 { let first = columns.iter().copied().fold(f64::MAX, f64::min); days.retain(|d| (d.2 - first).abs() >= 8.); }
        (days.len() >= least).then(|| Month { which, at, days: days.into_iter().map(|d| (d.0, d.1)).collect() })
    }).collect();
    out.sort_by_key(|m| m.which);
    out
}
/// The square of this day. Those of the month before and after may be shown around it.
fn square(nodes: &[Node], shown: &[Month], day: NaiveDate, today: NaiveDate) -> Option<usize> {
    let named: Vec<(usize, Vec<NaiveDate>)> = nodes.iter().enumerate().filter(|(_, n)| !n.toolbar && !n.edit && n.click && n.rect.is_some_and(|r| r[2] < 180. && r[3] < 140.))
        .map(|(i, n)| (i, dates::read(&n.name, today))).filter(|(_, d)| d.len() == 1).collect();
    if named.len() > 9 { if let Some((i, _)) = named.iter().find(|(_, d)| d[0] == day) { return Some(*i); } }
    let m = shown.iter().find(|m| m.which == day.year() * 12 + day.month0() as i32)?;
    let fits = |d: &&(usize, u32)| d.1 == day.day();
    match m.days.iter().position(|d| d.1 == 1) {
        Some(first) => m.days[first..].iter().find(fits),
        None if day.day() > 22 => m.days.iter().rfind(fits),
        None => m.days.iter().find(fits),
    }.map(|d| d.0)
}
/// What turns the calendar to the next month, or to the one before.
fn turner(nodes: &[Node], shown: &[Month], on: bool) -> Option<usize> {
    let edge = |by: fn(&[f64; 4]) -> f64, start: f64, f: fn(f64, f64) -> f64| shown.iter().map(|m| by(&m.at)).fold(start, f);
    let (top, bottom) = (edge(|r| r[1], f64::MAX, f64::min), edge(|r| r[1] + r[3], f64::MIN, f64::max));
    let (left, right) = (edge(|r| r[0], f64::MAX, f64::min), edge(|r| r[0] + r[2], f64::MIN, f64::max));
    let days: HashSet<usize> = shown.iter().flat_map(|m| m.days.iter().map(|d| d.0)).collect();
    let near: Vec<(usize, &Node, [f64; 4])> = nodes.iter().enumerate().filter(|(i, n)| n.click && !n.toolbar && n.enabled && !days.contains(i)).filter_map(|(i, n)| n.rect.map(|r| (i, n, r)))
        .filter(|(_, _, r)| r[1] + r[3] > top - 90. && r[1] < bottom + 420. && r[0] + r[2] > left - 460. && r[0] < right + 460.).collect();
    let words: &[&str] = if on { &["next", "forward", "chevron_right", "arrow_forward", "arrow_right", "nächst", "weiter", "suivant", "siguiente", "avanti", "successiv", "próxim", "volgende", "अगल", "下", "次", "다음", "след"] }
        else { &["prev", "back", "chevron_left", "arrow_back", "arrow_left", "zurück", "vorherig", "précédent", "anterior", "indietro", "precedente", "vorige", "पिछल", "上", "前", "이전", "пред"] };
    let signs: &[&str] = if on { &["›", ">", "→", "❯", "⟩", "▶", "▸", "»"] } else { &["‹", "<", "←", "❮", "⟨", "◀", "◂", "«"] };
    let of = |year: bool, month: bool| near.iter().find(|(_, n, _)| {
        let name = n.name.trim().to_lowercase();
        (words.iter().any(|w| name.contains(w)) || signs.contains(&name.as_str())) && (year || !name.contains("year") && !name.contains(['»', '«'])) && (!month || name.contains("month"))
    }).map(|b| b.0);
    // By its name; else the small button to that side of the month.
    of(false, true).or_else(|| of(false, false)).or_else(|| {
        let level = |r: &[f64; 4]| (r[1] + r[3] / 2. - (top + bottom) / 2.).abs() < 24. && r[2] < 90.;
        let mut side: Vec<_> = near.iter().filter(|(_, n, r)| level(r) && n.name.trim().chars().count() < 3 && if on { r[0] >= right - 4. } else { r[0] + r[2] <= left + 4. }).collect();
        side.sort_by(|a, b| a.2[0].total_cmp(&b.2[0]));
        if on { side.first() } else { side.last() }.map(|b| b.0)
    })
}

impl Session {
    /// The control that these words stand for: the one of the same name, which may be out of view, or
    /// the one inside, right behind or below them.
    fn stands_for(&mut self, n: &Node, to: &str, gate: &dyn Gate) -> Result<Option<usize>> {
        let name = bare(&n.name);
        if name.is_empty() || name.chars().count() > 60 { return Ok(None); }
        let takes = |x: &Node| x.enabled && !x.toolbar && x.key != n.key && (x.edit || kind(x, to).is_some());
        if let Some(id) = self.bring(&|x| takes(x) && bare(&x.name) == name, gate)? { return Ok(Some(id)); }
        let Some([x, y, w, h]) = self.still(n).and_then(|i| self.nodes[i].rect) else { return Ok(None) };
        let near = |[a, b, c, d]: [f64; 4]| {
            let (behind, below) = (a - (x + w), b - (y + h));
            if a > x - 4. && b > y - 4. && a + c < x + w + 4. && b + d < y + h + 4. { Some(0.) }
            else if (b + d / 2. - y - h / 2.).abs() < 16. && (-4. ..240.).contains(&behind) { Some(behind) } else if (a - x).abs() < 40. && (-4. ..30.).contains(&below) { Some(below) } else { None }
        };
        let mut all: Vec<(f64, usize)> = self.nodes.iter().enumerate().filter(|(_, x)| takes(x) && x.layer == n.layer).filter_map(|(i, x)| Some((near(x.rect?)?, i))).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(all.first().map(|b| self.node_ids[b.1]))
    }
    /// Give a control its value where that takes more than to write into it. None for a plain field.
    pub(super) fn set(&mut self, id: usize, to: &str, text: &str, gate: &dyn Gate) -> Option<Result<Value>> {
        if self.mode != Mode::Run { return None; }
        let id = self.follow(id)?;
        if let Some(v) = self.give_file(id, to, gate) { return Some(v); }
        if let Some(v) = self.save_as(id, to, text, gate) { return Some(v); }
        let n = self.nodes[self.index(id).ok()?].clone();
        if !n.edit && kind(&n, to).is_none() && n.role == "text" && !super::targets::boxy(&n) {
            return match self.stands_for(&n, to, gate) {
                Ok(Some(id)) => Some(self.set(id, to, text, gate).unwrap_or_else(|| self.run_inner(&Step::Fill { id, text: to.into() }, text, gate))),
                Ok(None) => None,
                Err(e) => Some(Err(e)),
            };
        }
        let day = self.day(to);
        let page = n.edit && n.role == "combobox" && !n.toolbar && crate::platform::is_browser(&self.app_name());
        if page && day.is_none() && !searches(&n) && !unchosen(&n) { return Some(self.write_or_choose(id, &n, to, text, gate)); }
        let kind = if page && unchosen(&n) { Some(Kind::List) } else if n.edit { day.map(|_| Kind::Day) } else { kind(&n, to) }?;
        Some(self.set_now(id, n, kind, to, day, text, gate))
    }
    #[allow(clippy::too_many_arguments)]
    fn set_now(&mut self, id: usize, n: Node, kind: Kind, to: &str, day: Option<NaiveDate>, text: &str, gate: &dyn Gate) -> Result<Value> {
        self.check_user(gate)?;
        self.sync_instance()?;
        if !self.demo { self.begin_acting()?; }
        if !n.enabled { return Err(format!("{} is greyed out: it cannot be set now.", self.label(id))); }
        match (kind, day) {
            (Kind::Switch, _) => self.switch(id, &n, to, gate),
            (Kind::Number, _) => self.slide(id, &n, to, text, gate),
            (Kind::List, _) => self.choose(id, &n, to, gate),
            (Kind::Day, Some(day)) => self.pick_day(id, &n, to, day, text, gate),
            (Kind::Day, None) => Err(format!("{} takes a date, such as \"2027-01-31\".", self.label(id))),
        }
    }
    /// The day that is meant. One that can be read two ways is read as the request has it, and then
    /// as people write it in this country.
    fn day(&self, to: &str) -> Option<NaiveDate> {
        let all = dates::read(to, today());
        let said = all.iter().find(|d| all.len() > 1 && dates::shows(&self.user_request, **d));
        said.or_else(|| all.get(usize::from(crate::net::navigation::month_first()))).or(all.first()).copied()
    }
    /// A list that may or may not take text: pages report both alike. It is written into; what its list then offers
    /// under just that name is chosen, and one that took no text is opened.
    fn write_or_choose(&mut self, id: usize, n: &Node, to: &str, text: &str, gate: &dyn Gate) -> Result<Value> {
        let old: HashSet<String> = self.nodes.iter().map(|n| n.key.clone()).collect();
        let v = self.run_inner(&Step::Fill { id, text: to.into() }, text, gate)?;
        let begun = Instant::now();
        loop {
            let offered = self.choice(to, n, &old).filter(|&c| self.index(c).is_ok_and(|i| bare(&self.nodes[i].name) == bare(to) && self.nodes[i].layer.is_some() | matches!(self.nodes[i].role.as_str(), "option" | "menuitem" | "row" | "cell" | "button")));
            if let Some(c) = offered {
                self.run(&Step::Click { id: c, expect: None }, gate)?;
                return Ok(self.outcome(&self.nodes.clone(), true, None));
            }
            if v["verified"] == false || begun.elapsed() > Duration::from_millis(400) { break; }
            gate.sleep(Duration::from_millis(60))?;
            self.again_now(gate)?;
        }
        if v["verified"] == true { return Ok(v); }
        match self.still(n).map(|i| self.node_ids[i]) { Some(id) => self.choose(id, n, to, gate), None => Ok(v) }
    }
    /// Where a control is on the list now. It may have been drawn anew: then it is the one in its place.
    fn still(&self, n: &Node) -> Option<usize> {
        let near = |a: Option<[f64; 4]>, b: Option<[f64; 4]>| a.zip(b).is_some_and(|(a, b)| (a[0] - b[0]).abs() < 30. && (a[1] - b[1]).abs() < 30.);
        self.nodes.iter().position(|x| x.key == n.key).or_else(|| self.nodes.iter().position(|x| x.role == n.role && near(x.rect, n.rect)))
    }
    /// The same words as for any other step: what came of it all since `before`.
    pub(super) fn outcome(&mut self, before: &[Node], ok: bool, note: Option<String>) -> Value {
        let after = self.nodes.clone();
        let mut v = json!({"verified": ok, "changes": self.changes(before, &after)});
        if let Some(note) = note { v["note"] = json!(note); }
        v
    }
    pub(super) fn again_now(&mut self, gate: &dyn Gate) -> Result<()> {
        let nodes = self.read(gate)?;
        self.adopt(nodes);
        Ok(())
    }

    /// A file window that closes gives way to the window it belonged to: the same app, taken hold of anew.
    pub(super) fn again_after_picker(&mut self, gate: &dyn Gate) -> Result<()> {
        let began = std::time::Instant::now();
        loop {
            match self.again_now(gate) {
                Err(_) if !gate.waiting() && self.desk.in_front() && began.elapsed() < std::time::Duration::from_secs(2) => {
                    gate.check()?;
                    self.desk.rebind()?;
                    let live = self.desk.instance()?;
                    self.check_place(live.as_ref())?;
                    if self.instance.as_ref().zip(live.as_ref()).is_some_and(|(a, b)| a.window_moved(b)) { self.instance = live; }
                    gate.sleep(std::time::Duration::from_millis(40))?;
                }
                other => return other,
            }
        }
    }

    /// A named switch must report its state. A plain button with the same name makes it ambiguous.
    pub fn named_switch(&self, name: &str) -> Option<usize> {
        if self.truncation.truncated || name.is_empty() { return None; }
        let mut hits = self.nodes.iter().enumerate().filter(|(_, n)| (n.click || n.edit) && n.name.trim().to_lowercase() == name);
        let (i, n) = hits.next()?;
        if hits.next().is_some() || !n.enabled || n.edit || !matches!(n.role.as_str(), "switch" | "checkbox") { return None; }
        truth(&n.value)?;
        Some(self.node_ids[i])
    }

    fn switch(&mut self, id: usize, n: &Node, to: &str, gate: &dyn Gate) -> Result<Value> {
        let before = self.nodes.clone();
        let (id, n) = match truth(to) {
            // One of several, by its name.
            None if bare(to) != bare(&n.name) => {
                let other = before.iter().position(|x| x.role == n.role && x.enabled && bare(&x.name) == bare(to));
                let i = other.ok_or_else(|| format!("{} is on or off, and none beside it is called {to:?}.", self.label(id)))?;
                (self.node_ids[i], before[i].clone())
            }
            _ => (id, n.clone()),
        };
        let want = truth(to).unwrap_or(true);
        if truth(&n.value) == Some(want) { return Ok(self.outcome(&before, true, Some("It was so already.".into()))); }
        self.run(&Step::Click { id, expect: None }, gate)?;
        let now = self.still(&n).map(|i| self.nodes[i].value.clone()).unwrap_or_default();
        let ok = truth(&now) == Some(want);
        Ok(self.outcome(&before, ok, (!ok).then(|| format!("It was pressed, and says {now:?} now."))))
    }

    /// Ask first where that is called for. `words`: what is written there.
    pub(super) fn allowed(&mut self, verdict: Risk, node: Option<&Node>, words: &str, action: String, text: &str, gate: &dyn Gate) -> Result<()> {
        let course = { let app = self.desk.app(); self.course(verdict, stakes::Step { label: node.map_or("", risk::label), node, screen: &self.nodes, app: &app, text: words, ..Default::default() }) };
        self.cleared(course, &action, text, gate)?;
        gate.check()?;
        self.check_user(gate)?;
        self.check_instance()
    }

    /// The number a control holds now, and where it is on the list.
    fn holds(&mut self, n: &Node, gate: &dyn Gate) -> Result<(usize, f64)> {
        self.again_now(gate)?;
        let i = self.still(n).ok_or("That control is gone from the screen.")?;
        number(&self.nodes[i].value).map(|v| (i, v)).ok_or_else(|| "It does not tell its value any more.".into())
    }
    /// Once that number is another one and holds still, or after so long.
    fn moved(&mut self, n: &Node, from: f64, most: u64, gate: &dyn Gate) -> Result<f64> {
        let (begun, mut last) = (Instant::now(), from);
        loop {
            gate.sleep(Duration::from_millis(15))?;
            let (_, v) = self.holds(n, gate)?;
            if v != from && v == last || begun.elapsed() >= Duration::from_millis(most) { return Ok(v); }
            last = v;
        }
    }
    fn slide(&mut self, id: usize, n: &Node, to: &str, text: &str, gate: &dyn Gate) -> Result<Value> {
        let before = self.nodes.clone();
        let said = number(to).ok_or_else(|| format!("{} takes a number, such as \"20\".", self.label(id)))?;
        let now = number(&n.value).ok_or_else(|| format!("{} does not tell its value. Look, and drag it by the picture.", self.label(id)))?;
        // 75% of a slider that goes from 0 to 1.
        let wants = if now.fract() != 0. && now < 1. && said > 1. { vec![said / 100.] }
            else if to.contains('%') && !n.value.contains('%') && (now == 0. || now == 1.) && said > 1. { vec![said, said / 100.] } else { vec![said] };
        if close(now, wants[0]) { return Ok(self.outcome(&before, true, Some("It was so already.".into()))); }
        let verdict = self.with_held(risk::assess(&Op::Click, Some(n), &self.nodes, &self.desk.app(), self.ordered() && !self.own()));
        self.allowed(verdict, Some(n), "", format!("Set {} to {}", review_target(n)?, visible(to)), text, gate)?;
        if let Some((r, true)) = self.goal(n, false) {
            self.show.aim(r, text);
            self.show.pause();
            self.show.press(r);
            self.show.release();
        }
        let (mut at, mut want) = (now, said);
        for w in wants {
            want = w;
            let i = self.still(n).ok_or("That control is gone from the screen.")?;
            self.input_target(Some(i))?;
            if self.desk.adjust(i, want).is_ok() { at = self.moved(n, at, 400, gate)?; }
            if !close(at, want) { at = self.by_keys(n, at, want, gate)?; }
            if !close(at, want) { at = self.by_track(n, at, want, gate)?; }
            if close(at, want) { break; }
        }
        self.last_act = Some(Instant::now());
        self.again_now(gate)?;
        self.fresh = self.read_at;
        let ok = close(at, want);
        Ok(self.outcome(&before, ok, (!ok).then(|| format!("It is at {at} now, not at {want}."))))
    }
    /// With the arrow keys: one press tells how far each goes.
    fn by_keys(&mut self, n: &Node, mut at: f64, want: f64, gate: &dyn Gate) -> Result<f64> {
        let (i, _) = self.holds(n, gate)?;
        if self.deliver(Some(i), &Op::Focus).is_err() { return Ok(at); }
        self.again_now(gate)?;
        if self.nodes.iter().any(|x| x.focused && x.edit) { return Ok(at); }
        let press = |s: &mut Self, key: &str| -> Result<()> { gate.check()?; s.deliver(None, &Op::Key(key.into())) };
        for (up, down) in [("right", "left"), ("up", "down")] {
            press(self, up)?;
            let v = self.moved(n, at, 250, gate)?;
            let step = v - at;
            at = v;
            if step == 0. { continue; }
            for _ in 0..12 {
                let times = ((want - at) / step).round();
                if times == 0. { break; }
                for _ in 0..times.abs().min(60.) as usize { press(self, if times > 0. { up } else { down })?; }
                let v = self.moved(n, at, 400, gate)?;
                // Its end.
                if v == at { break; }
                at = v;
            }
            break;
        }
        Ok(at)
    }
    /// With the mouse: two places on it tell where all others are.
    fn by_track(&mut self, n: &Node, mut at: f64, want: f64, gate: &dyn Gate) -> Result<f64> {
        let Some(([x, y, w, h], true)) = self.goal(n, false) else { return Ok(at) };
        if n.role != "slider" || w.max(h) < 40. { return Ok(at); }
        let spot = |p: f64| if w >= h { (x + 3. + (w - 6.) * p, y + h / 2.) } else { (x + w / 2., y + 3. + (h - 6.) * p) };
        let (mut p, mut last) = (0.3, None::<(f64, f64)>);
        for _ in 0..8 {
            gate.check()?;
            let (px, py) = spot(p);
            if self.press_at(px, py, self.desk.own_mouse().is_none()).is_err() { break; }
            at = self.moved(n, at, 300, gate)?;
            if close(at, want) { break; }
            let next = match last { None => 0.7, Some((p0, v0)) if (at - v0).abs() > 1e-9 => p + (want - at) * (p - p0) / (at - v0), _ => break };
            last = Some((p, at));
            p = next.clamp(0., 1.);
        }
        Ok(at)
    }

    /// The choice of this name among those that are there. `old`: what was on the screen before.
    fn choice(&self, to: &str, list: &Node, old: &HashSet<String>) -> Option<usize> {
        let to = bare(to);
        let rank = |n: &Node| {
            let (name, new) = (bare(&n.name), !old.contains(&n.key));
            let listed = n.layer == Some("menu") || matches!(n.role.as_str(), "menuitem" | "option" | "row" | "cell");
            if n.key == list.key || n.toolbar || n.edit || !n.enabled || name.is_empty() { return None; }
            if name == to { return if new { Some(0) } else if listed { Some(1) } else { None }; }
            let rest = name.strip_prefix(to.as_str()).filter(|r| r.starts_with(|c: char| !c.is_alphanumeric()));
            if !new { None } else if rest.is_some() { Some(2) } else if told(&name, &to) { Some(3) } else { None }
        };
        let all: Vec<(u8, usize)> = self.nodes.iter().enumerate().filter_map(|(i, n)| rank(n).map(|r| (r, i))).collect();
        let best = all.iter().map(|r| r.0).min()?;
        let mut hits = all.iter().filter(|r| r.0 == best);
        let first = hits.next()?;
        (best < 2 || hits.next().is_none()).then(|| self.node_ids[first.1])
    }
    fn choose(&mut self, id: usize, n: &Node, to: &str, gate: &dyn Gate) -> Result<Value> {
        let before = self.nodes.clone();
        let old: HashSet<String> = before.iter().map(|n| n.key.clone()).collect();
        let shows = |x: &Node| { let v = bare(if x.value.trim().is_empty() { &x.name } else { &x.value }); names(&v, &bare(to)) || v.ends_with(&format!(": {}", bare(to))) };
        if shows(n) { return Ok(self.outcome(&before, true, Some("It was so already.".into()))); }
        let mut hit = self.choice(to, n, &old);
        // The list of a page that the browser draws: what is typed is chosen while the list stays
        // closed. Quicker than opening it, and some browsers tell nothing of an open one.
        if hit.is_none() && matches!(n.role.as_str(), "popup" | "combobox") && !n.edit && !n.toolbar && !n.value.trim().is_empty() && crate::platform::is_browser(&self.app_name()) {
            if let Some(v) = self.choose_closed(n, to, &shows, &before, gate)? { return Ok(v); }
        }
        if hit.is_none() {
            let id = self.still(n).map_or(id, |i| self.node_ids[i]);
            self.run(&Step::Click { id, expect: None }, gate)?;
            let came = |s: &Self| s.nodes.iter().any(|x| !old.contains(&x.key));
            let begun = Instant::now();
            loop {
                hit = self.choice(to, n, &old);
                if hit.is_some() || came(self) || begun.elapsed() > Duration::from_millis(500) { break; }
                gate.sleep(Duration::from_millis(50))?;
                self.again_now(gate)?;
            }
            // A list that is searched by typing, or one that is longer than what is seen of it.
            let field = self.nodes.iter().position(|x| x.edit && x.focused && !x.toolbar && !old.contains(&x.key)).map(|i| self.node_ids[i]);
            if let (None, Some(field)) = (hit, field) {
                self.run(&Step::Type { id: Some(field), text: to.into() }, gate)?;
                let begun = Instant::now();
                while hit.is_none() && begun.elapsed() < Duration::from_millis(1500) {
                    hit = self.choice(to, n, &old);
                    if hit.is_none() { gate.sleep(Duration::from_millis(60))?; self.again_now(gate)?; }
                }
            } else if hit.is_none() && came(self) {
                hit = self.bring(&|x| x.key != n.key && !x.edit && !old.contains(&x.key) && bare(&x.name) == bare(to), gate)?;
            } else if hit.is_none() && matches!(n.role.as_str(), "popup" | "combobox") && !self.writing() {
                // The system draws this list itself. The one that begins with what is typed gets chosen.
                self.deliver(None, &Op::Type(to.into()))?;
                gate.sleep(Duration::from_millis(120))?;
                // An open list takes it with Return. Only there: where none stands open, that sends the whole form off.
                self.last_act = Some(Instant::now());
                let open = |s: &Self| s.still(n).and_then(|i| s.desk.unfolded(i)) == Some(true);
                if open(self) {
                    self.deliver(None, &Op::Key("return".into()))?;
                    gate.sleep(Duration::from_millis(120))?;
                    self.again_now(gate)?;
                    if open(self) { self.deliver(None, &Op::Key("escape".into()))?; gate.sleep(Duration::from_millis(80))?; self.again_now(gate)?; }
                } else { self.run(&Step::Key { keys: "tab".into() }, gate)?; }
                let ok = self.still(n).is_some_and(|i| shows(&self.nodes[i]));
                let says = self.still(n).map(|i| clip(&self.disclosure.mask(&self.nodes[i].value), 60)).unwrap_or_default();
                return Ok(self.outcome(&before, ok, (!ok).then(|| format!("{to:?} was typed at its list; it says {says:?} now. Perhaps it is called something else there: look."))));
            }
        }
        let Some(hit) = hit else {
            let names: Vec<String> = self.nodes.iter().filter(|x| !old.contains(&x.key) && !x.edit && !x.name.trim().is_empty()).map(|x| format!("{:?}", clip(&self.disclosure.mask(&bare(&x.name)), 40))).take(20).collect();
            let note = if names.is_empty() { "It opened no list that can be read. Look at the window.".to_string() } else { format!("{to:?} is not in this list, which is open now and has: {}. Click the one that fits.", names.join(", ")) };
            return Ok(self.outcome(&before, false, Some(note)));
        };
        self.run(&Step::Click { id: hit, expect: None }, gate)?;
        let now = self.still(n).map(|i| self.nodes[i].clone());
        // One that opened in the place of the list itself is gone with it.
        let ok = now.as_ref().is_none_or(|x| shows(x) || x.has(to));
        let says = now.map(|x| clip(if x.value.trim().is_empty() { &x.name } else { &x.value }, 60)).unwrap_or_default();
        Ok(self.outcome(&before, ok, (!ok).then(|| format!("{to:?} was clicked in its list; the control says {says:?} now."))))
    }

    /// None: typing did not choose it, and the list has to be opened.
    fn choose_closed(&mut self, n: &Node, to: &str, shows: &dyn Fn(&Node) -> bool, before: &[Node], gate: &dyn Gate) -> Result<Option<Value>> {
        let verdict = self.with_held(risk::assess(&Op::Click, Some(n), &self.nodes, &self.desk.app(), self.ordered() && !self.own()));
        self.allowed(verdict, Some(n), "", format!("Set {} to {}", review_target(n)?, visible(to)), "", gate)?;
        let Some(i) = self.still(n) else { return Ok(None) };
        if self.deliver(Some(i), &Op::Focus).is_err() { return Ok(None); }
        let begun = Instant::now();
        loop {
            self.again_now(gate)?;
            // Typed only into the list itself: a page may take letters for shortcuts.
            if self.still(n).is_some_and(|i| self.nodes[i].focused) { break; }
            if begun.elapsed() > Duration::from_millis(250) { return Ok(None); }
            gate.sleep(Duration::from_millis(25))?;
        }
        if let Some((r, true)) = self.goal(n, false) { self.show.aim(r, ""); self.show.press(r); self.show.release(); }
        self.deliver(None, &Op::Type(to.into()))?;
        let begun = Instant::now();
        loop {
            gate.sleep(Duration::from_millis(40))?;
            self.again_now(gate)?;
            let Some(i) = self.still(n) else { return Ok(None) };
            if shows(&self.nodes[i]) { break; }
            // What was typed before has to be forgotten, or the next letters are added to it.
            if begun.elapsed() > Duration::from_millis(400) { gate.sleep(Duration::from_millis(700))?; return Ok(None); }
        }
        self.last_act = Some(Instant::now());
        self.fresh = self.read_at;
        Ok(Some(self.outcome(before, true, None)))
    }

    fn shows_day(&self, n: &Node, day: NaiveDate) -> bool {
        self.still(n).is_some_and(|i| { let x = &self.nodes[i]; dates::shows(&x.value, day) || dates::shows(&x.name, day) })
    }
    /// Day, month and year of the date field this is, or is a part of.
    fn date_parts(&self, n: &Node) -> Option<[Node; 3]> {
        if n.role != "datefield" && part(n).is_none() { return None; }
        let [x, y, w, h] = n.rect?;
        let far = |m: &Node| m.rect.map_or(f64::MAX, |r| if (r[1] + r[3] / 2. - y - h / 2.).abs() > h.max(12.) / 2. + 4. { f64::MAX } else { (r[0] + r[2] / 2. - x - w / 2.).abs() });
        let one = |k: usize| self.nodes.iter().filter(|m| part(m) == Some(k) && far(m) < w.max(220.)).min_by(|a, b| far(a).total_cmp(&far(b))).cloned();
        Some([one(0)?, one(1)?, one(2)?])
    }
    fn pick_day(&mut self, id: usize, n: &Node, to: &str, day: NaiveDate, text: &str, gate: &dyn Gate) -> Result<Value> {
        let (before, today) = (self.nodes.clone(), today());
        let mut changed = false;
        // The browser's own field for a date: its parts are written one by one.
        if let Some(parts) = self.date_parts(n) {
            let want = [day.day() as f64, day.month() as f64, day.year() as f64];
            for (p, w) in parts.iter().zip(want) {
                let id = self.still(p).map(|i| self.node_ids[i]).ok_or("That field is gone from the screen.")?;
                self.run(&Step::Fill { id, text: format!("{w:.0}") }, gate)?;
            }
            self.again_now(gate)?;
            let ok = parts.iter().zip(want).all(|(p, w)| self.still(p).and_then(|i| number(&self.nodes[i].value)) == Some(w));
            return Ok(self.outcome(&before, ok, (!ok).then(|| "The day, month and year do not all show it. Look at them, and fill the one that is wrong.".into())));
        }
        if n.edit {
            // Written first, the way the field asks for it.
            let known = [&n.value, &n.name].into_iter().find_map(|s| dates::written(s, day));
            // A page that does not say how it wants its dates makes another day of it once the field is left.
            let doubtful = known.is_none() && n.role == "textfield" && !n.toolbar && dated(n) && crate::platform::is_browser(&self.app_name());
            let typed = known.unwrap_or_else(|| to.into());
            // Many of these only open a calendar and take no text.
            self.hurried = true;
            let v = self.run_inner(&Step::Fill { id, text: typed }, text, gate);
            self.hurried = false;
            let mut v = v?;
            changed = doubtful && self.shows_day(n, day);
            if changed {
                self.deliver(None, &Op::Key("tab".into()))?;
                gate.sleep(Duration::from_millis(150))?;
                self.again_now(gate)?;
                if self.shows_day(n, day) { return Ok(self.outcome(&before, true, None)); }
                // Emptied, so that its calendar begins at today.
                let id = self.still(n).map(|i| self.node_ids[i]).ok_or("That field is gone from the screen.")?;
                self.hurried = true;
                let gone = self.run_inner(&Step::Fill { id, text: String::new() }, text, gate);
                self.hurried = false;
                gone?;
                self.again_now(gate)?;
                v["verified"] = json!(false);
            }
            if v["verified"] == true { return Ok(v); }
            if self.shows_day(n, day) { v["verified"] = json!(true); v["note"] = Value::Null; return Ok(v); }
            if !dated(n) && months(&self.nodes, today, CALENDAR).is_empty() { return Ok(v); }
        } else if self.shows_day(n, day) { return Ok(self.outcome(&before, true, Some("It was so already.".into()))); }
        let ready = |s: &Self| { let m = months(&s.nodes, today, CALENDAR); !m.is_empty() || square(&s.nodes, &m, day, today).is_some() };
        if !ready(self) {
            let id = self.still(n).map(|i| self.node_ids[i]).ok_or("That field is gone from the screen.")?;
            self.run(&Step::Click { id, expect: None }, gate)?;
            let begun = Instant::now();
            // What was written may show only now.
            while !ready(self) && !self.shows_day(n, day) && begun.elapsed() < Duration::from_millis(900) { gate.sleep(Duration::from_millis(50))?; self.again_now(gate)?; }
            if !ready(self) && self.shows_day(n, day) { return Ok(self.outcome(&before, true, None)); }
        }
        let unread = if changed { "The page made another date of it, so it is empty now. Write it in the page's own way, such as 03/31/2027 or 31.03.2027." } else { "No calendar came that can be read. Look at the window." };
        let said = day.format("%-d %B %Y").to_string();
        let (mut turns, mut brought) = (0, 0);
        // What it opened may hang over the end of the window: a few of its days are enough now.
        let open = |s: &Self| months(&s.nodes, today, if ready(s) { CALENDAR } else { 1 });
        if !ready(self) && turner(&self.nodes, &open(self), true).is_none() {
            return Ok(self.outcome(&before, false, Some(unread.into())));
        }
        loop {
            let shown = open(self);
            if let Some(i) = square(&self.nodes, &shown, day, today) {
                if !self.nodes[i].enabled { return Ok(self.outcome(&before, false, Some(format!("{said} is greyed out in this calendar: it cannot be chosen.")))); }
                self.run(&Step::Click { id: self.node_ids[i], expect: None }, gate)?;
                let ok = self.shows_day(n, day);
                return Ok(self.outcome(&before, ok, (!ok).then(|| format!("{said} was clicked in the calendar, and the field does not show it yet. If the calendar is still open, confirm it there."))));
            }
            let want = day.year() * 12 + day.month0() as i32;
            let Some((first, last)) = shown.first().map(|m| m.which).zip(shown.last().map(|m| m.which)) else {
                return Ok(self.outcome(&before, false, Some(unread.into())));
            };
            // The month is there, and this day of it out of view.
            if (first..=last).contains(&want) && brought < 4 {
                let known: HashSet<String> = self.nodes.iter().map(|x| x.key.clone()).collect();
                let says = |x: &Node, d: u32| !x.edit && !x.toolbar && !known.contains(&x.key) && (dates::day_of(&x.name) == Some(d) || dates::read(&x.name, today)[..].first() == Some(&day));
                // The last days of the month before may stand above it: from the middle on there is one of each.
                let near = if brought == 0 && day.day() > 22 { 20 } else { day.day() };
                brought += 1;
                if self.bring(&|x| says(x, near), gate)?.is_some() { continue; }
                if brought < 4 { continue; }
            }
            let on = want > last;
            let far = if on { want - last } else { first - want };
            let at = |m: i32| NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).map(|d| d.format("%B %Y").to_string()).unwrap_or_default();
            let next = turner(&self.nodes, &shown, on).filter(|_| (1..=36).contains(&far) && turns < 40);
            let Some(next) = next else {
                return Ok(self.outcome(&before, false, Some(format!("The calendar is open at {}. Turn it to {}, then click the day.", at(first), at(want)))));
            };
            self.run(&Step::Click { id: self.node_ids[next], expect: None }, gate)?;
            turns += 1;
            let (begun, was) = (Instant::now(), first);
            while open(self).first().is_none_or(|m| m.which == was) {
                if begun.elapsed() > Duration::from_millis(900) { return Ok(self.outcome(&before, false, Some(format!("The calendar does not turn from {}. Look at the window.", at(was))))); }
                gate.sleep(Duration::from_millis(40))?;
                self.again_now(gate)?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_and_a_date_are_known_by_their_parts() {
        assert!(names("large (5 m)", "large") && names("india", "india") && !names("united kingdom", "united") && !names("larger", "large"));
        let seg = |name: &str| { let mut n = Node::new(name, "stepper", name, ""); n.edit = true; n };
        assert_eq!([part(&seg("Day")), part(&seg("Month Date of birth")), part(&seg("Jahr")), part(&seg("Days off"))], [Some(0), Some(1), Some(2), None]);
        assert_eq!(kind(&seg("Day"), "14 February 2027"), Some(Kind::Day));
        assert_eq!(kind(&seg("Day"), "14"), None);
        assert_eq!(kind(&seg("Number of chairs"), "6"), None);
    }
    #[test]
    fn numbers_in_what_controls_say() {
        for (s, v) in [("20%", 20.), ("-81", -81.), ("−12", -12.), ("3 nights", 3.), ("1,200", 1200.), ("0,75", 0.75), ("0.5", 0.5), (".5", 0.5), ("₹1,20,000", 120000.), ("1:30", 90.), ("1:02:03", 3723.), ("+20", 20.), ("50.", 50.)] {
            let got = number(s).unwrap();
            assert!(close(got, v), "{s}: {got}");
        }
        assert_eq!(number("Off"), None);
    }

    #[test]
    fn what_can_be_set() {
        let node = |role: &str, name: &str, value: &str, click: bool, edit: bool| Node { click, edit, rect: Some([0., 0., 90., 20.]), ..Node::new("k", role, name, value) };
        for (n, to, want) in [
            (node("slider", "Brightness", "0", true, false), "20", Some(Kind::Number)),
            (node("popup", "Destination", "Goa", true, false), "Manali", Some(Kind::List)),
            (node("button", "Goa ▾", "", true, false), "Manali", Some(Kind::List)),
            (node("text", "Goa ▾", "", false, false), "Manali", Some(Kind::List)),
            (node("text", "▾", "", false, false), "Manali", None),
            (node("text", "Goa", "", false, false), "Manali", None),
            (node("button", "Submit", "", true, false), "Manali", None),
            (node("button", "Check in Add dates", "", true, false), "2027-01-12", Some(Kind::Day)),
            (node("button", "Submit", "", true, false), "2027-01-12", None),
            (node("link", "Release date", "https://x.org", true, false), "2027-01-12", None),
            (node("checkbox", "Wi-Fi", "1", true, false), "off", Some(Kind::Switch)),
            (node("button", "Bold", "off", true, false), "on", Some(Kind::Switch)),
            (node("textfield", "Name", "", false, true), "Asha", None),
            (node("textfield", "Check-in date", "", false, true), "2027-01-12", None),
        ] { assert_eq!(kind(&n, to), want, "{} {to}", n.name); }
        assert!(settable(&node("slider", "", "0", true, false)) && settable(&node("button", "Goa ▾", "", true, false)) && !settable(&node("button", "Go", "", true, false)) && !settable(&node("checkbox", "Wi-Fi", "1", true, false)));
        assert_eq!((bare("Goa ▾"), bare("✓ Goa"), bare("C++"), bare("Sort by: ")), ("goa".into(), "goa".into(), "c++".into(), "sort by".into()));
    }

    /// Two months side by side as many pages show them, with days of the ones around, and one alone
    /// with the numbers of the weeks.
    #[test]
    fn a_day_is_found_in_a_calendar() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        let mut nodes = vec![];
        let mut put = |role: &str, name: String, x: f64, y: f64, click: bool| nodes.push(Node { click, rect: Some([x, y, 30., 20.]), ..Node::new(format!("n{}", nodes.len()), role, &name, "") });
        put("button", "‹".into(), 10., 100., true);
        for (left, title, lead, len) in [(60., "December 2026", 2, 31), (400., "January 2027", 5, 31)] {
            put("text", title.into(), left + 90., 100., false);
            for k in 0..42 {
                let d = if k < lead { 30 - lead + k + 1 } else if k - lead < len { k - lead + 1 } else { k - lead - len + 1 };
                put("button", d.to_string(), left + (k % 7) as f64 * 36., 130. + (k / 7) as f64 * 26., true);
            }
        }
        put("button", "›".into(), 700., 100., true);
        let shown = months(&nodes, today, CALENDAR);
        assert_eq!(shown.iter().map(|m| (m.which, m.days.len())).collect::<Vec<_>>(), [(2026 * 12 + 11, 42), (2027 * 12, 42)]);
        let at = |y: i32, m: u32, d: u32| square(&nodes, &shown, NaiveDate::from_ymd_opt(y, m, d).unwrap(), today).map(|i| (nodes[i].name.clone(), nodes[i].rect.unwrap()[0] >= 400., nodes[i].rect.unwrap()[1]));
        assert_eq!(at(2027, 1, 12), Some(("12".into(), true, 130. + 2. * 26.)));
        assert_eq!(at(2026, 12, 30), Some(("30".into(), false, 130. + 4. * 26.)));
        assert_eq!(at(2027, 1, 2), Some(("2".into(), true, 130.)));
        assert_eq!(at(2027, 2, 2), None);
        assert_eq!((turner(&nodes, &shown, true), turner(&nodes, &shown, false)), (Some(nodes.len() - 1), Some(0)));

        let mut one = vec![Node { rect: Some([100., 40., 90., 20.]), ..Node::new("h", "heading", "March", "") }, Node { rect: Some([200., 40., 40., 20.]), ..Node::new("y", "text", "2027", "") }];
        for row in 0..5 {
            one.push(Node { rect: Some([20., 80. + row as f64 * 30., 20., 20.]), ..Node::new(format!("w{row}"), "text", &(9 + row).to_string(), "") });
            for c in 0..7 { let d = row * 7 + c + 1; if d < 32 { one.push(Node { click: true, rect: Some([60. + c as f64 * 30., 80. + row as f64 * 30., 24., 20.]), ..Node::new(format!("d{d}"), "button", &d.to_string(), "") }); } }
        }
        let shown = months(&one, today, CALENDAR);
        let i = square(&one, &shown, NaiveDate::from_ymd_opt(2027, 3, 10).unwrap(), today).unwrap();
        assert_eq!((shown.len(), shown[0].which, one[i].key.as_str()), (1, 2027 * 12 + 2, "d10"));
        // A month in the words of a page is no calendar.
        assert!(months(&one[..4], today, CALENDAR).is_empty());
    }
}
