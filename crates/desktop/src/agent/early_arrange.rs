//! Place windows while the person is still talking.
//!
//! Certain clauses (known open app, known place, finished clause) run in code with no model call.
//! Otherwise, small text-only questions run on one background thread (never blocking speech or the
//! end of a sentence), at most 2 per sentence across arranging and opening combined.
//! A revised transcript, a negation ("not"), a deferred request ("later"), or active dragging/typing
//! starts nothing. Each window or place is applied at most once.
use super::{
    early::{self, next_clause, trim_fillers, Certain, EarlyAsk},
    opening::Names,
};
use crate::{engine::session::Gate, providers::Model};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Condvar, Mutex,
    },
    thread,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Full,
}

impl Place {
    /// Parse a place phrase like "left", "right half", "top-left corner", "full".
    pub fn parse(raw: &str) -> Option<Self> {
        let words = words_of(raw);
        let has = |w: &str| words.iter().any(|x| x == w);
        let left = has("left");
        let right = !left && has("right");
        let top = has("top") || has("upper");
        let bottom = !top && (has("bottom") || has("lower"));
        Some(match (top, bottom) {
            (true, _) => if left { Self::TopLeft } else if right { Self::TopRight } else { Self::Top },
            (_, true) => if left { Self::BottomLeft } else if right { Self::BottomRight } else { Self::Bottom },
            _ if left => Self::Left,
            _ if right => Self::Right,
            _ if has("half") => Self::Left,
            _ if words.iter().any(|w| Self::is_full_word(w)) => Self::Full,
            _ => return None,
        })
    }

    /// True when `raw` names only a place, not an app or page item ("right half" yes, "Top stories" no).
    pub fn is_only_a_place(raw: &str) -> bool {
        const ALLOWED: &[&str] = &[
            "left", "right", "top", "upper", "bottom", "lower", "half", "side", "corner",
            "quarter", "tile", "snap", "move", "the", "of", "on", "in", "to", "screen",
            "window", "max", "maximize", "maximise", "full", "fill", "zoom", "fullscreen", "size",
        ];
        let words = words_of(raw);
        !words.is_empty() && Self::parse(raw).is_some() && words.iter().all(|w| ALLOWED.contains(&w.as_str()))
    }

    pub fn is_full_word(w: &str) -> bool {
        matches!(w, "max" | "maximize" | "maximise" | "full" | "fill" | "zoom" | "fullscreen")
    }

    pub fn is_whole_screen(self) -> bool {
        self == Self::Full
    }

    pub fn own_words(self) -> &'static [&'static str] {
        match self {
            Self::Left => &["left"],
            Self::Right => &["right"],
            Self::Top => &["top"],
            Self::Bottom => &["bottom"],
            Self::TopLeft => &["top", "left"],
            Self::TopRight => &["top", "right"],
            Self::BottomLeft => &["bottom", "left"],
            Self::BottomRight => &["bottom", "right"],
            Self::Full => &[],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::TopLeft => "top left",
            Self::TopRight => "top right",
            Self::BottomLeft => "bottom left",
            Self::BottomRight => "bottom right",
            Self::Full => "full",
        }
    }

    /// Canonical command string accepted by `Session::arrange` / `arrange::run`.
    pub fn command(self, app: &str) -> String {
        match self {
            Self::Full => format!("maximize {app}"),
            _ => format!("put {app} {}", self.label()),
        }
    }

    /// Target frame in `area` ([x, y, w, h] of visible screen).
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn frame(self, [x, y, w, h]: [f64; 4]) -> [f64; 4] {
        let hw = (w / 2.).floor();
        let hh = (h / 2.).floor();
        let is_right = matches!(self, Self::Right | Self::TopRight | Self::BottomRight);
        let is_bottom = matches!(self, Self::Bottom | Self::BottomLeft | Self::BottomRight);
        let is_corner = matches!(self, Self::TopLeft | Self::TopRight | Self::BottomLeft | Self::BottomRight);
        let mut r = [x, y, w, h];
        if matches!(self, Self::Left | Self::Right) || is_corner {
            r[2] = if is_right { w - hw } else { hw };
            if is_right { r[0] += hw; }
        }
        if matches!(self, Self::Top | Self::Bottom) || is_corner {
            r[3] = if is_bottom { h - hh } else { hh };
            if is_bottom { r[1] += hh; }
        }
        r
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WindowPlace {
    pub app: String,
    pub place: Place,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowPlan {
    pub places: Vec<WindowPlace>,
    /// Nothing else was asked for, and every window in it is known.
    pub is_all: bool,
}

impl WindowPlan {
    pub const INSTRUCTIONS: &'static str = "\
Someone is talking to the assistant on their computer. The assistant can put whole windows in their place at once and needs to know which, as far as they have said it.
Write one line for every single thing they ask for, in their order. There are two kinds:
window: PLACE: APP
other: a few words
\"window\" is only for a whole app window that they want moved to, opened in or made to fill a place on the screen now, and only when they said the place. PLACE is left, right, top, bottom, top left, top right, bottom left, bottom right or full. APP is its name from the list of open apps, or the name they said when it is not open yet. \"This window\" is the app in front; \"it\" and \"that\" are the window they named last, or else the app in front. For a website write the website.
\"other\" is everything else: reading, explaining, clicking, scrolling, typing, playing, opening something without a place. When they say where something is in a page, an app or a list, such as a post at the top or a button on the right, that is no place for a window.
Leave out what they only talk about, want later or don't want. When the sentence breaks off, end with the line: unfinished
When they ask for nothing, answer: none
Example, for \"put my notes on the right, then read me the message on the left\":
window: right: Notes
other: read the message on the left";

    pub fn question(said: &str, finished: bool, open: &[String], front: Option<&str>) -> String {
        let apps: Vec<String> = open.iter().map(|a| {
            if front.is_some_and(|f| f.eq_ignore_ascii_case(a)) { format!("{a} (in front)") } else { a.clone() }
        }).collect();
        let clipped: String = said.chars().take(500).collect();
        format!(
            "Open apps: {}\nThey said{}: \"{}{}\"",
            if apps.is_empty() { "none".into() } else { apps.join(", ") },
            if finished { "" } else { " so far" },
            clipped,
            if finished { "" } else { "…" }
        )
    }

    pub fn parse(answer: &str, resolve_app: &dyn Fn(&str) -> Option<String>) -> Self {
        let mut places = Vec::new();
        let mut is_known = true;
        for raw in answer.lines() {
            let line = raw.trim().trim_matches(|c: char| " -*•.`\t".contains(c));
            if line.is_empty() { continue; }
            let parts: Vec<&str> = line.splitn(3, ':').map(str::trim).collect();
            let parsed = (parts.len() == 3 && parts[0].eq_ignore_ascii_case("window") && Place::is_only_a_place(parts[1]))
                .then(|| Place::parse(parts[1]).zip(resolve_app(parts[2].trim_end_matches(" (in front)").trim())))
                .flatten();
            match parsed {
                Some((place, app)) => places.push(WindowPlace { app, place }),
                None => if !line.eq_ignore_ascii_case("none") { is_known = false; },
            }
        }
        // Two windows of one app cannot be told apart by its name.
        let mut counts: HashMap<String, usize> = HashMap::new();
        for p in &places { *counts.entry(p.app.to_lowercase()).or_default() += 1; }
        let had_twice = counts.values().any(|&c| c > 1);
        places.retain(|p| counts.get(&p.app.to_lowercase()).copied().unwrap_or(0) == 1);
        let is_all = is_known && !had_twice && !places.is_empty();
        Self { places, is_all }
    }

    /// Places that count while the sentence goes on: the place's own words must appear in `said`,
    /// once per window, or two consecutive answers must agree.
    pub fn sure_places(&self, said: &str, before: &[WindowPlace]) -> Vec<WindowPlace> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for w in words_of(said) { *counts.entry(w).or_default() += 1; }
        self.places.iter().filter(|wp| {
            if wp.place.is_whole_screen() {
                if let Some(k) = counts.iter().find(|(w, &c)| c > 0 && Place::is_full_word(w)).map(|(w, _)| w.clone()) {
                    *counts.get_mut(&k).unwrap() -= 1;
                    return true;
                }
                return before.contains(wp);
            }
            let own = wp.place.own_words();
            if own.iter().all(|w| counts.get(*w).copied().unwrap_or(0) > 0) {
                for w in own { *counts.get_mut(*w).unwrap() -= 1; }
                true
            } else {
                before.contains(wp)
            }
        }).cloned().collect()
    }
}

fn words_of(raw: &str) -> Vec<String> {
    raw.to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Negation or deferred intent ("not", "don't", "later", "after 5 minutes") starts nothing early.
pub fn blocked(text: &str) -> bool {
    if super::later::mentions(text) { return true; }
    let low = text.to_lowercase();
    low.split(|c: char| !c.is_alphanumeric() && c != '\'').any(|w| {
        matches!(w, "not" | "don't" | "dont" | "never" | "later" | "without" | "instead" | "actually" | "unless" | "except" | "wait" | "no")
    })
}

fn match_open(name: &str, open: &[String], front: Option<&str>) -> Option<String> {
    let clean = name.trim().trim_matches(|c: char| matches!(c, '"' | '“' | '”' | '\'' | ',' | '.'));
    let low = clean.to_lowercase();
    let stripped = low.strip_prefix("the ").or_else(|| low.strip_prefix("my ")).unwrap_or(&low);
    let stripped = stripped.strip_suffix(" window").or_else(|| stripped.strip_suffix(" app")).unwrap_or(stripped).trim();
    if matches!(low.as_str(), "this" | "this window" | "current window") {
        return front.map(str::to_string);
    }
    if stripped.is_empty() { return None; }
    let mut hits = open.iter().filter(|a| a.to_lowercase() == stripped);
    let first = hits.next()?;
    hits.next().is_none().then(|| first.clone())
}

fn certain_clause(clause: &str, open: &[String], front: Option<&str>) -> Vec<WindowPlace> {
    let clean = trim_fillers(clause);
    if clean.is_empty() { return vec![]; }
    let low = clean.to_lowercase();
    // "put A left and B right"
    if let Some((a, b)) = low.strip_prefix("put ").and_then(|s| s.strip_suffix(" right")).and_then(|s| s.split_once(" left and ")) {
        if let (Some(a), Some(b)) = (match_open(a, open, front), match_open(b, open, front)) {
            if !a.eq_ignore_ascii_case(&b) {
                return vec![
                    WindowPlace { app: a, place: Place::Left },
                    WindowPlace { app: b, place: Place::Right },
                ];
            }
        }
    }
    // "maximize <app>" / "make <app> full size"
    for prefix in ["maximize ", "maximise "] {
        if let Some(rest) = low.strip_prefix(prefix) {
            if let Some(app) = match_open(rest, open, front) {
                return vec![WindowPlace { app, place: Place::Full }];
            }
        }
    }
    if let Some(rest) = low.strip_prefix("make ") {
        for suffix in [" full size", " full screen", " fullscreen", " full"] {
            if let Some(target) = rest.strip_suffix(suffix) {
                if let Some(app) = match_open(target, open, front) {
                    return vec![WindowPlace { app, place: Place::Full }];
                }
            }
        }
    }
    // "(put|move|place|snap|tile) <target> [to|on|in] [the] <place>"
    let rest = ["put ", "move ", "place ", "snap ", "tile "].iter().find_map(|v| low.strip_prefix(v));
    let Some(rest) = rest else { return vec![] };
    for sep in [" to the ", " on the ", " in the ", " to ", " on ", " in "] {
        if let Some((target, place_raw)) = rest.rsplit_once(sep) {
            if Place::is_only_a_place(place_raw) {
                if let (Some(app), Some(place)) = (match_open(target, open, front), Place::parse(place_raw)) {
                    return vec![WindowPlace { app, place }];
                }
            }
        }
    }
    // Without preposition: "put Notes left", "snap Notes top right"
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    for tail in [3usize, 2, 1] {
        if tokens.len() <= tail { continue; }
        let place_raw = tokens[tokens.len() - tail..].join(" ");
        if !Place::is_only_a_place(&place_raw) { continue; }
        let target = tokens[..tokens.len() - tail].join(" ");
        if let (Some(app), Some(place)) = (match_open(&target, open, front), Place::parse(&place_raw)) {
            return vec![WindowPlace { app, place }];
        }
    }
    vec![]
}

/// Clauses that code alone can place with certainty (known open app, known place, finished clause).
/// When `whole` is false, the last clause is still being spoken and is not taken.
fn certain_in_code_with_rest(partial: &str, whole: bool, open: &[String], front: Option<&str>) -> (Vec<WindowPlace>, String) {
    if blocked(partial) { return (vec![], String::new()); }
    let padded;
    let text = if whole { partial.trim() } else { padded = format!("{} ", partial.trim_end()); padded.as_str() };
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let (clause, used, last) = next_clause(&text[at..]);
        if last && !whole { break; }
        let found = certain_clause(clause, open, front);
        if found.is_empty() { break; }
        at += used;
        for wp in found {
            if !out.contains(&wp) { out.push(wp); }
        }
    }
    (out, text[at.min(text.len())..].trim().to_string())
}

fn is_question(text: &str) -> bool {
    super::guard::asks(text) || super::guard::asks(trim_fillers(text))
}

fn named_apps(said: &str, open: &[String]) -> (usize, Option<usize>) {
    let low = said.to_lowercase();
    let mut count = 0;
    let mut first_word = None;
    for a in open {
        let al = a.to_lowercase();
        if !al.is_empty() {
            if let Some(pos) = low.find(&al) {
                count += 1;
                let w = low[..pos].split_whitespace().count();
                first_word = Some(first_word.map_or(w, |f: usize| f.min(w)));
            }
        }
    }
    if let Some(pos) = low.find("this window") {
        count += 1;
        let w = low[..pos].split_whitespace().count();
        first_word = Some(first_word.map_or(w, |f: usize| f.min(w)));
    }
    (count, first_word)
}

/// Tracks one spoken sentence and decides which windows to place while talking.
#[derive(Default)]
pub struct EarlyArranger {
    previous: String,
    aborted: bool,
    questions: usize,
    last_asked: Option<(String, bool)>,
    last_plan: Option<WindowPlan>,
    planned_for: String,
    sure: Vec<WindowPlace>,
    placed: Vec<WindowPlace>,
    names: usize,
    words_at_last: usize,
    asked_again: usize,
}

impl EarlyArranger {
    pub const MOST_QUESTIONS: usize = 2;
    const WORDS_AFTER_NAME: usize = 4;
    const WORDS_UNTIL_AGAIN: usize = 2;

    #[cfg(test)]
    pub fn questions(&self) -> usize { self.questions }
    pub fn placed(&self) -> &[WindowPlace] { &self.placed }
    #[cfg(test)]
    pub fn aborted(&self) -> bool { self.aborted }

    /// Run code-only placement and, if needed and allowed, prepare one model question without calling it.
    pub(crate) fn prepare_question(
        &mut self,
        partial: &str,
        open: &[String],
        front: Option<&str>,
        busy: bool,
        can_ask: bool,
    ) -> (Vec<WindowPlace>, Option<String>) {
        let trimmed = partial.trim();
        if self.aborted || trimmed.is_empty() { return (vec![], None); }
        if !self.previous.is_empty() && !trimmed.starts_with(&self.previous) {
            self.aborted = true;
            return (vec![], None);
        }
        trimmed.clone_into(&mut self.previous);
        if blocked(trimmed) {
            self.aborted = true;
            return (vec![], None);
        }
        if busy { return (vec![], None); }

        // 1. Certain in code first: no model call needed.
        let (certain, rest) = certain_in_code_with_rest(trimmed, false, open, front);
        let new_certain = self.take_new(certain.clone());
        if !new_certain.is_empty() {
            return (new_certain, None);
        }

        // 2. Otherwise, at most 2 small text-only questions per sentence, only when 3+ words,
        // not a question about an app, and both an open app and a place are named.
        if !can_ask || self.questions >= Self::MOST_QUESTIONS { return (vec![], None); }
        let words = trimmed.split_whitespace().count();
        if words < 3 || is_question(trimmed) { return (vec![], None); }
        let check = if certain.is_empty() { trimmed } else { rest.as_str() };
        if check.split_whitespace().count() < 3 || Place::parse(check).is_none() { return (vec![], None); }
        let (names, first_word) = named_apps(check, open);
        if names == 0 { return (vec![], None); }
        let prev_names = self.names;
        self.names = self.names.max(names);
        if prev_names == 0 { self.words_at_last = first_word.unwrap_or(words.saturating_sub(1)); }
        let is_next_name = prev_names > 0 && names > prev_names;
        let lacks_place = self.questions > 0 && self.asked_again < 2 && self.sure.len() < names;
        let needed = if lacks_place { Self::WORDS_UNTIL_AGAIN } else { Self::WORDS_AFTER_NAME };
        if !is_next_name && words < self.words_at_last + needed { return (vec![], None); }
        let norm = trimmed.to_lowercase();
        if self.last_asked.as_ref().is_some_and(|(w, f)| w == &norm && !*f) { return (vec![], None); }
        self.asked_again = if is_next_name { 0 } else { self.asked_again + usize::from(lacks_place) };
        self.words_at_last = words;
        self.questions += 1;
        self.last_asked = Some((norm, false));

        (vec![], Some(WindowPlan::question(trimmed, false, open, front)))
    }

    pub(crate) fn apply_answer(&mut self, answer: &str, current: &str, open: &[String], front: Option<&str>) -> Vec<WindowPlace> {
        let plan = WindowPlan::parse(answer, &|name| match_open(name, open, front));
        let prev = self.last_plan.as_ref().map(|p| p.places.as_slice()).unwrap_or(&[]);
        self.sure = plan.sure_places(current, prev);
        current.clone_into(&mut self.planned_for);
        self.last_plan = Some(plan);
        let candidates = self.sure.clone();
        self.take_new(candidates)
    }

    /// Process a partial transcript while talking. Returns only newly decided window placements
    /// (never repeating one already returned). `busy` is true while the person is dragging or typing.
    #[cfg(test)]
    pub fn hear(
        &mut self,
        partial: &str,
        open: &[String],
        front: Option<&str>,
        busy: bool,
        ask: &mut dyn FnMut(&str) -> Option<String>,
    ) -> Vec<WindowPlace> {
        let (placed, q) = self.prepare_question(partial, open, front, busy, true);
        if !placed.is_empty() { return placed; }
        let Some(q) = q else { return vec![] };
        let Some(answer) = ask(&q) else { return vec![] };
        self.apply_answer(&answer, partial.trim(), open, front)
    }

    /// True if every clause in the final request is already covered by what was placed early.
    pub fn covers_all(&self, final_text: &str, open: &[String], front: Option<&str>) -> bool {
        if self.placed.is_empty() || blocked(final_text) { return false; }
        let trimmed = final_text.trim();
        let mut at = 0;
        let mut all = Vec::new();
        while at < trimmed.len() {
            let (clause, used, _) = next_clause(&trimmed[at..]);
            at += used;
            let found = certain_clause(clause, open, front);
            if found.is_empty() {
                return trimmed == self.planned_for && self.last_plan.as_ref().is_some_and(|p| p.is_all && p.places.iter().all(|wp| self.placed.contains(wp)));
            }
            all.extend(found);
        }
        !all.is_empty() && all.iter().all(|wp| self.placed.contains(wp))
    }

    fn take_new(&mut self, items: Vec<WindowPlace>) -> Vec<WindowPlace> {
        let mut fresh = Vec::new();
        for wp in items {
            let already = self.placed.iter().any(|p| p.app.eq_ignore_ascii_case(&wp.app) || p.place == wp.place);
            if !already {
                self.placed.push(wp.clone());
                fresh.push(wp);
            }
        }
        fresh
    }
}

/// Factory that creates the single background thread's own model connection on the first question.
pub type Connector = Box<dyn FnOnce(&dyn Gate) -> Option<Box<dyn Model + Send>> + Send>;

#[derive(Default, Debug, PartialEq)]
pub struct EarlyReady {
    pub places: Vec<WindowPlace>,
    pub open: Option<Certain>,
}

enum QuestionKind {
    Arrange,
    Open(Certain),
}

struct Question {
    kind: QuestionKind,
    asked_for: String,
    prompt: String,
}

struct Answer {
    kind: QuestionKind,
    asked_for: String,
    reply: String,
}

#[derive(Default)]
struct Shared {
    pending: Option<Question>,
    answers: Vec<Answer>,
    stopped: bool,
}

struct StopGate {
    stop: Arc<AtomicBool>,
    parent: Arc<dyn Gate + Send + Sync>,
}

impl Gate for StopGate {
    fn check(&self) -> crate::engine::session::Result<()> {
        if self.stop.load(SeqCst) {
            return Err("Cancelled".into());
        }
        self.parent.check()
    }
    fn ask(&self, _: &str, _: &str) -> crate::engine::session::Result<()> {
        Err("Approval required".into())
    }
}

/// Non-blocking early speech handler: runs code-only window arranging immediately and sends at most
/// 2 model questions per sentence (arranging + opening combined) to one background thread that owns
/// its own model connection. Never waits for an answer; stops without joining when the sentence ends.
pub struct EarlyHear {
    arranger: EarlyArranger,
    asker: EarlyAsk,
    questions: usize,
    opened: Vec<Certain>,
    connect: Option<Connector>,
    gate: Arc<dyn Gate + Send + Sync>,
    shared: Arc<(Mutex<Shared>, Condvar)>,
    stop: Arc<AtomicBool>,
    started: bool,
}

impl EarlyHear {
    pub const MOST_QUESTIONS: usize = 2;
    pub const SYSTEM: &'static str = "Answer briefly and follow the exact format given in each message.";

    pub fn new(connect: Option<Connector>, gate: Arc<dyn Gate + Send + Sync>) -> Self {
        Self {
            arranger: EarlyArranger::default(),
            asker: EarlyAsk::default(),
            questions: 0,
            opened: Vec::new(),
            connect,
            gate,
            shared: Arc::new((Mutex::new(Shared::default()), Condvar::new())),
            stop: Arc::new(AtomicBool::new(false)),
            started: false,
        }
    }

    pub fn placed(&self) -> &[WindowPlace] { self.arranger.placed() }

    pub fn place(&mut self, wp: &WindowPlace, session: &mut crate::engine::session::Session, gate: &dyn Gate) {
        if !matches!(session.arrange(&wp.place.command(&wp.app), gate), Some(Ok(_))) {
            self.arranger.placed.retain(|p| p != wp);
            self.arranger.aborted = true;
        }
    }

    pub fn remaining<'a>(&self, text: &'a str, open: &[String], front: Option<&str>) -> &'a str {
        if self.covers_all(text, open, front) { return ""; }
        if blocked(text) { return text; }
        let mut rest = text;
        while !rest.is_empty() {
            let (clause, used, last) = next_clause(rest);
            let found = certain_clause(clause, open, front);
            if last || found.is_empty() || !found.iter().all(|p| self.placed().contains(p)) { break; }
            rest = rest[used..].trim_start();
        }
        // "…and write hello in it": only the whole sentence says what "it" is. Placing it again changes nothing.
        let points_back = rest.split(|c: char| !c.is_alphanumeric())
            .any(|w| ["it", "its", "there", "that", "this", "them", "both", "one"].iter().any(|p| w.eq_ignore_ascii_case(p)));
        if points_back { text } else { rest }
    }

    pub fn covers_all(&self, final_text: &str, open: &[String], front: Option<&str>) -> bool {
        self.arranger.covers_all(final_text, open, front)
    }

    #[cfg(test)]
    pub fn questions(&self) -> usize { self.questions }

    /// Stop the background thread without waiting for it. Late answers are discarded.
    pub fn stop(&mut self) {
        self.stop.store(true, SeqCst);
        self.connect = None;
        let (lock, cvar) = &*self.shared;
        if let Ok(mut s) = lock.lock() {
            s.stopped = true;
            s.pending = None;
            s.answers.clear();
            cvar.notify_all();
        }
    }

    fn can_ask(&self) -> bool {
        !self.stop.load(SeqCst)
            && self.questions < Self::MOST_QUESTIONS
            && (self.started || self.connect.is_some())
    }

    fn submit(&mut self, q: Question) {
        if self.stop.load(SeqCst) { return; }
        if !self.started {
            let Some(connect) = self.connect.take() else { return };
            self.started = true;
            let shared = self.shared.clone();
            let stop = self.stop.clone();
            let parent = self.gate.clone();
            let _ = thread::Builder::new().name("early-hear".into()).spawn(move || {
                let (lock, cvar) = &*shared;
                let mut connect = Some(connect);
                let mut model: Option<Box<dyn Model + Send>> = None;
                loop {
                    let q = {
                        let Ok(mut s) = lock.lock() else { return };
                        loop {
                            if s.stopped || stop.load(SeqCst) { return; }
                            if let Some(q) = s.pending.take() { break q; }
                            s = match cvar.wait(s) { Ok(g) => g, Err(_) => return };
                        }
                    };
                    let gate = StopGate { stop: stop.clone(), parent: parent.clone() };
                    if let Some(c) = connect.take() {
                        model = c(&gate);
                        if model.is_none() || stop.load(SeqCst) { return; }
                    }
                    let Some(m) = model.as_mut() else { return };
                    m.careful(false);
                    m.ponder(false);
                    let _ = m.fresh();
                    let reply = m.turn(&q.prompt, &gate, &mut |_| !stop.load(SeqCst) && gate.check().is_ok()).ok();
                    if stop.load(SeqCst) { return; }
                    if let Some(reply) = reply {
                        if let Ok(mut s) = lock.lock() {
                            if s.stopped { return; }
                            s.answers.push(Answer { kind: q.kind, asked_for: q.asked_for, reply });
                        }
                    }
                }
            });
        }
        let (lock, cvar) = &*self.shared;
        if let Ok(mut s) = lock.lock() {
            if !s.stopped {
                // Only the newest waiting question is kept.
                s.pending = Some(q);
                cvar.notify_one();
            }
        }
    }

    fn drain_answers(
        &mut self,
        current: &str,
        open: &[String],
        front_arrange: Option<&str>,
        front_open: Option<&str>,
        done: &[Certain],
        can_arrange: bool,
        busy: bool,
    ) -> EarlyReady {
        let answers = {
            let (lock, _) = &*self.shared;
            match lock.lock() {
                Ok(mut s) => std::mem::take(&mut s.answers),
                Err(_) => return EarlyReady::default(),
            }
        };
        let mut ready = EarlyReady::default();
        let trimmed = current.trim();
        let step_begun = !done.is_empty();
        if answers.is_empty() || trimmed.is_empty() || self.stop.load(SeqCst) || self.arranger.aborted
            || step_begun || busy || blocked(trimmed) || super::later::mentions(trimmed)
        {
            return ready;
        }
        let now_low = trimmed.to_lowercase();
        for ans in answers {
            if !now_low.starts_with(&ans.asked_for.to_lowercase()) { continue; }
            match ans.kind {
                QuestionKind::Arrange if can_arrange => {
                    let placed = self.arranger.apply_answer(&ans.reply, trimmed, open, front_arrange);
                    self.arranger.planned_for = ans.asked_for;
                    ready.places.extend(placed);
                }
                QuestionKind::Open(step) if ready.open.is_none() && !early::place_words(trimmed) => {
                    if !ans.reply.trim().to_lowercase().starts_with("yes") { continue; }
                    if !early::first_destination(done, &step, front_open) { continue; }
                    if self.opened.iter().any(|x| early::same(x, &step)) { continue; }
                    if matches!(&step, Certain::App(a) if self.arranger.placed().iter().any(|p| p.app.eq_ignore_ascii_case(a))) {
                        continue;
                    }
                    self.opened.push(step.clone());
                    ready.open = Some(step);
                }
                _ => {}
            }
        }
        ready
    }

    /// Hear one partial transcript. Returns at once: takes any ready answer from an earlier
    /// question, runs code-only window arranging, and at most submits one new background question.
    #[allow(clippy::too_many_arguments)]
    pub fn hear(
        &mut self,
        partial: &str,
        open: &[String],
        front_arrange: Option<&str>,
        front_open: Option<&str>,
        names: &dyn Names,
        done: &[Certain],
        can_arrange: bool,
        code_took: bool,
        busy: bool,
    ) -> EarlyReady {
        let trimmed = partial.trim();
        if trimmed.is_empty() { return EarlyReady::default(); }
        if !done.is_empty() {
            self.stop();
            return EarlyReady::default();
        }
        if blocked(trimmed) || super::later::mentions(trimmed) {
            self.arranger.aborted = true;
            self.stop();
            return EarlyReady::default();
        }
        if !self.arranger.previous.is_empty() && !trimmed.starts_with(&self.arranger.previous) {
            self.arranger.aborted = true;
            self.stop();
            return EarlyReady::default();
        }

        let mut ready = self.drain_answers(trimmed, open, front_arrange, front_open, done, can_arrange, busy);

        let mut submitted = false;
        if can_arrange {
            let allow_model = self.can_ask() && !code_took && ready.open.is_none();
            let (certain, q) = self.arranger.prepare_question(trimmed, open, front_arrange, busy, allow_model);
            ready.places.extend(certain);
            if let Some(question) = q {
                self.questions += 1;
                submitted = true;
                self.submit(Question {
                    kind: QuestionKind::Arrange,
                    asked_for: trimmed.to_string(),
                    prompt: format!("{}\n\n{question}", WindowPlan::INSTRUCTIONS),
                });
            }
        } else {
            trimmed.clone_into(&mut self.arranger.previous);
        }

        if !submitted && self.can_ask() && !code_took && !busy && ready.places.is_empty() && ready.open.is_none()
            && !early::place_words(trimmed) && !blocked(trimmed) && !is_question(trimmed)
        {
            if let Some((step, question)) = self.asker.next_question(trimmed, names, done, front_open) {
                self.questions += 1;
                self.submit(Question {
                    kind: QuestionKind::Open(step),
                    asked_for: trimmed.to_string(),
                    prompt: format!("{}\n\n{question}", EarlyAsk::INSTRUCTIONS),
                });
            }
        }

        ready
    }

    /// Called when the sentence ends. Takes any answer that is already there (never waiting),
    /// then stops the background thread without joining it.
    #[allow(clippy::too_many_arguments)]
    pub fn finish(
        &mut self,
        final_text: &str,
        open: &[String],
        front_arrange: Option<&str>,
        front_open: Option<&str>,
        done: &[Certain],
        can_arrange: bool,
        busy: bool,
    ) -> EarlyReady {
        let ready = self.drain_answers(final_text, open, front_arrange, front_open, done, can_arrange, busy);
        self.stop();
        ready
    }
}

impl Drop for EarlyHear {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> Vec<String> { vec!["Notes".into(), "Calendar".into(), "Terminal".into()] }

    #[test]
    fn review_partial_plan_cannot_finish_a_longer_request() {
        let mut arr = EarlyArranger::default();
        let said = "could Notes go on the left";
        arr.prepare_question(said, &apps(), None, false, true);
        arr.apply_answer("window: left: Notes", said, &apps(), None);
        assert!(!arr.covers_all(&format!("{said} and read the first line"), &apps(), None));
    }

    #[test]
    fn certain_in_code_needs_finished_clause_and_no_model() {
        let open = apps();
        let mut arr = EarlyArranger::default();
        let calls = std::cell::Cell::new(0);
        let mut ask = |_: &str| { calls.set(calls.get() + 1); None };
        // Unfinished clause: waits.
        assert!(arr.hear("put Notes left", &open, Some("Notes"), false, &mut ask).is_empty());
        assert_eq!(calls.get(), 0);
        // Finished clause: placed in code with zero model calls.
        let got = arr.hear("put Notes left and", &open, Some("Notes"), false, &mut ask);
        assert_eq!(got, [WindowPlace { app: "Notes".into(), place: Place::Left }]);
        assert_eq!(calls.get(), 0);
        // Never twice.
        let again = arr.hear("put Notes left and open Calendar", &open, Some("Notes"), false, &mut ask);
        assert!(again.is_empty());
        assert!(arr.covers_all("put Notes left", &open, Some("Notes")));
    }

    #[test]
    fn model_question_caps_at_four_and_checks_sure_places() {
        let open = apps();
        let mut arr = EarlyArranger::default();
        let calls = std::cell::Cell::new(0);
        let mut ask = |_: &str| -> Option<String> {
            calls.set(calls.get() + 1);
            Some("window: right: Notes\nother: keep going".into())
        };
        // Phrasing code cannot be sure of (e.g., another language or indirect wording) asks the model.
        let got = arr.hear("keep Notes over on the right side while I talk", &open, Some("Notes"), false, &mut ask);
        assert_eq!(got, [WindowPlace { app: "Notes".into(), place: Place::Right }]);
        assert_eq!(calls.get(), 1);

        // Long sentence with many more words never exceeds 4 model questions.
        let mut s = "keep Notes over on the right side while I talk".to_string();
        for i in 0..20 {
            s.push_str(&format!(" word{i} more{i} extra{i} added{i}"));
            let _ = arr.hear(&s, &open, Some("Notes"), false, &mut ask);
        }
        assert!(arr.questions() <= EarlyArranger::MOST_QUESTIONS);
    }

    #[test]
    fn changed_transcript_negation_later_and_busy_start_nothing() {
        let open = apps();
        let mut calls = 0;
        let mut ask = |_: &str| { calls += 1; Some("window: left: Notes".into()) };

        // Changed transcript aborts.
        let mut arr = EarlyArranger::default();
        let _ = arr.hear("put Notes", &open, Some("Notes"), false, &mut ask);
        assert!(arr.hear("move Calendar left and", &open, Some("Notes"), false, &mut ask).is_empty());
        assert!(arr.aborted());

        // "not" starts nothing.
        let mut arr = EarlyArranger::default();
        assert!(arr.hear("do not put Notes left and", &open, Some("Notes"), false, &mut ask).is_empty());
        assert!(arr.aborted());

        // "later" starts nothing.
        let mut arr = EarlyArranger::default();
        assert!(arr.hear("put Notes left later and", &open, Some("Notes"), false, &mut ask).is_empty());
        assert!(arr.aborted());

        // Dragging or typing (busy = true) starts nothing.
        let mut arr = EarlyArranger::default();
        assert!(arr.hear("put Notes left and", &open, Some("Notes"), true, &mut ask).is_empty());
        assert!(arr.placed().is_empty());
        assert_eq!(calls, 0);
    }

    #[test]
    fn window_plan_drops_duplicate_app_and_hallucinated_place() {
        let open = apps();
        let plan = WindowPlan::parse("window: left: Notes\nwindow: right: Notes", &|n| match_open(n, &open, None));
        assert!(plan.places.is_empty() && !plan.is_all);

        let plan = WindowPlan::parse("window: right: Notes\nunfinished", &|n| match_open(n, &open, None));
        // Model guessed "right" before the user said it.
        assert!(plan.sure_places("open Notes and move it to", &[]).is_empty());
        // Once the user says "right", it counts.
        assert_eq!(plan.sure_places("open Notes and move it to the right", &[]), [WindowPlace { app: "Notes".into(), place: Place::Right }]);
    }

    #[test]
    fn early_placement_records_undo_in_session() {
        use crate::engine::session::{repeat::Placement, Desktop, Gate, Node, Op, Result, Session};
        struct Desk { rect: [f64; 4], busy: bool }
        impl Desktop for Desk {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Notes".into() }
            fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
            fn open_apps(&self) -> Vec<String> { vec!["Notes".into()] }
            fn person_busy(&self) -> bool { self.busy }
            fn arrange(&mut self, words: &str, _: &dyn Gate, adjust: Option<(Placement, f64)>) -> Option<Result<(String, Option<Placement>)>> {
                if let Some((p, f)) = adjust {
                    let after = std::array::from_fn(|i| (p.after[i] + f * (p.after[i] - p.before[i])).round());
                    self.rect = after;
                    return Some(Ok(("Window placed.".into(), Some(Placement { number: p.number, before: p.after, after }))));
                }
                if words == "put Notes left" {
                    let before = self.rect;
                    let after = [0., 0., 600., 800.];
                    self.rect = after;
                    return Some(Ok(("Window placed.".into(), Some(Placement { number: 7, before, after }))));
                }
                None
            }
        }
        struct Allow;
        impl Gate for Allow {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
        }
        let mut s = Session::new(Box::new(Desk { rect: [100., 100., 500., 400.], busy: false }), true);
        s.attach(None, &Allow).unwrap();
        let mut arr = EarlyArranger::default();
        let open = s.open_apps();
        let placed = arr.hear("put Notes left and", &open, Some("Notes"), s.person_busy(), &mut |_| None);
        assert_eq!(placed.len(), 1);
        assert!(s.arrange(&placed[0].place.command(&placed[0].app), &Allow).unwrap().is_ok());
        let mut h = EarlyHear::new(None, Arc::new(OpenGate));
        h.arranger = arr;
        assert_eq!(h.remaining("put Notes left and read the first line", &open, None), "read the first line");
        assert_eq!(h.remaining("put Notes left and write hello in it", &open, None), "put Notes left and write hello in it");
        // Simulate next turn: previous change is now in history.change, and "undo that" restores before.
        s.history.change = s.history.current;
        let undone = s.arrange("undo that", &Allow).unwrap().unwrap();
        assert_eq!(undone, "Window placed.");
        assert_eq!(s.history.current.unwrap().window.unwrap().after, [100., 100., 500., 400.]);
        let mut h = EarlyHear::new(None, Arc::new(OpenGate));
        let failed = h.arranger.hear("put Notes right and", &open, None, false, &mut |_| None);
        h.place(&failed[0], &mut s, &Allow);
        assert!(!h.covers_all("put Notes right", &open, None));
    }

    struct OpenGate;
    impl Gate for OpenGate {
        fn check(&self) -> crate::engine::session::Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> crate::engine::session::Result<()> { Ok(()) }
    }

    struct TestNames;
    impl Names for TestNames {
        fn app(&self, n: &str) -> bool {
            matches!(n.to_lowercase().as_str(), "notes" | "calendar" | "terminal" | "chrome")
        }
    }

    struct FakeModel {
        delay: std::time::Duration,
        reply: String,
        calls: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Model for FakeModel {
        fn label(&self) -> String { "fake".into() }
        fn turn(
            &mut self,
            _user: &str,
            _gate: &dyn Gate,
            _on_text: &mut dyn FnMut(&str) -> bool,
        ) -> crate::engine::session::Result<String> {
            self.calls.fetch_add(1, SeqCst);
            if !self.delay.is_zero() {
                thread::sleep(self.delay);
            }
            Ok(self.reply.clone())
        }
    }

    fn make_hear(delay: std::time::Duration, reply: &str, calls: Arc<std::sync::atomic::AtomicUsize>) -> EarlyHear {
        let reply = reply.to_string();
        EarlyHear::new(
            Some(Box::new(move |_| Some(Box::new(FakeModel { delay, reply, calls })))),
            Arc::new(OpenGate),
        )
    }

    #[test]
    fn slow_three_second_model_never_blocks_partials_or_end() {
        let open = apps();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut h = make_hear(std::time::Duration::from_secs(3), "window: right: Notes", calls.clone());
        let partials = [
            "keep",
            "keep Notes",
            "keep Notes over",
            "keep Notes over on",
            "keep Notes over on the",
            "keep Notes over on the right",
            "keep Notes over on the right side",
            "keep Notes over on the right side while",
            "keep Notes over on the right side while I",
            "keep Notes over on the right side while I talk",
        ];
        let began = std::time::Instant::now();
        for p in partials {
            let ready = h.hear(p, &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
            assert!(ready.places.is_empty() && ready.open.is_none());
        }
        let end = h.finish(
            "keep Notes over on the right side while I talk",
            &open,
            Some("Notes"),
            Some("Notes"),
            &[],
            true,
            false,
        );
        let elapsed = began.elapsed();
        assert!(elapsed < std::time::Duration::from_millis(100), "took {elapsed:?}, expected < 100ms");
        assert!(end.places.is_empty() && end.open.is_none());
        // Late answer after finish() does nothing.
        assert!(h.placed().is_empty());
        assert!(h.questions() <= EarlyHear::MOST_QUESTIONS);
    }

    #[test]
    fn answer_in_time_places_window_once_and_late_or_changed_does_nothing() {
        let open = apps();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut h = make_hear(std::time::Duration::from_millis(10), "window: right: Notes\nother: keep going", calls.clone());
        let p1 = "keep Notes over on the right side while I talk";
        let r1 = h.hear(p1, &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        assert!(r1.places.is_empty());
        // Give the fast fake model time to answer.
        thread::sleep(std::time::Duration::from_millis(60));
        let p2 = "keep Notes over on the right side while I talk more";
        let r2 = h.hear(p2, &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        assert_eq!(r2.places, [WindowPlace { app: "Notes".into(), place: Place::Right }]);
        // Subsequent partial and finish do not place it again.
        let r3 = h.hear("keep Notes over on the right side while I talk more please", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        assert!(r3.places.is_empty());
        let end = h.finish("keep Notes over on the right side while I talk more please", &open, Some("Notes"), Some("Notes"), &[], true, false);
        assert!(end.places.is_empty());
        assert_eq!(h.placed().len(), 1);

        // Changed words discard an answer that arrived in time.
        let calls2 = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut h2 = make_hear(std::time::Duration::from_millis(10), "window: right: Notes", calls2);
        let _ = h2.hear("keep Notes over on the right side while I talk", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        thread::sleep(std::time::Duration::from_millis(60));
        let changed = h2.hear("move Calendar over to the left side", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        assert!(changed.places.is_empty());
        assert!(h2.placed().is_empty());

        // Blocked / busy / step_begun at answer time all discard the answer.
        let calls3 = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut h3 = make_hear(std::time::Duration::from_millis(10), "window: right: Notes", calls3);
        let _ = h3.hear("keep Notes over on the right side while I talk", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        thread::sleep(std::time::Duration::from_millis(60));
        let busy_res = h3.finish("keep Notes over on the right side while I talk", &open, Some("Notes"), Some("Notes"), &[], true, true);
        assert!(busy_res.places.is_empty());

        let calls4 = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut h4 = make_hear(std::time::Duration::from_millis(10), "window: right: Notes", calls4);
        let _ = h4.hear("keep Notes over on the right side while I talk", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        thread::sleep(std::time::Duration::from_millis(60));
        let begun = [Certain::App("Notes".into())];
        let begun_res = h4.finish("keep Notes over on the right side while I talk", &open, Some("Notes"), Some("Notes"), &begun, true, false);
        assert!(begun_res.places.is_empty());

        // Late answer arriving after finish() does nothing.
        let calls5 = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut h5 = make_hear(std::time::Duration::from_millis(25), "window: right: Notes", calls5);
        let _ = h5.hear("keep Notes over on the right side while I talk", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        let early_end = h5.finish("keep Notes over on the right side while I talk", &open, Some("Notes"), Some("Notes"), &[], true, false);
        assert!(early_end.places.is_empty());
        thread::sleep(std::time::Duration::from_millis(60));
        assert!(h5.placed().is_empty());
    }

    #[test]
    fn asks_far_less_and_never_when_local() {
        let open = apps();
        let cases: &[(&str, Option<&str>, bool)] = &[
            // Fewer than 3 words: no question.
            ("Notes right", None, false),
            // Question about an app: no question.
            ("what is new in Notes", None, false),
            // No open app and no place: no question.
            ("send an email about dinner tonight", None, false),
            // Open app without place (with Notes in front so EarlyAsk skips too): no question.
            ("keep Notes open while I write a letter", Some("Notes"), false),
            // Place without open app: no question.
            ("move something over to the right side please", None, false),
            // Code already took the clause: no question.
            ("open Notes and write something here", None, true),
        ];
        for &(text, front, code_took) in cases {
            let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let mut h = make_hear(std::time::Duration::ZERO, "none", calls.clone());
            let _ = h.hear(text, &open, front, front, &TestNames, &[], true, code_took, false);
            assert_eq!(h.questions(), 0, "unexpected question for: {text}");
            assert_eq!(calls.load(SeqCst), 0, "unexpected model call for: {text}");
        }

        // At most 2 questions total across arrange + open combined.
        let calls2 = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut h2 = make_hear(std::time::Duration::ZERO, "none", calls2.clone());
        let _ = h2.hear("keep Notes over on the right side while I talk", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        let _ = h2.hear("keep Notes over on the right side while I talk and Calendar on the left side", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        let _ = h2.hear("keep Notes over on the right side while I talk and Calendar on the left side and Terminal top", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        assert!(h2.questions() <= EarlyHear::MOST_QUESTIONS);

        // Provider "local" (None connector): never asks the model, but code-only still works.
        let mut local = EarlyHear::new(None, Arc::new(OpenGate));
        let _ = local.hear("keep Notes over on the right side while I talk", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        assert_eq!(local.questions(), 0);
        let mut local2 = EarlyHear::new(None, Arc::new(OpenGate));
        let placed = local2.hear("put Notes left and", &open, Some("Notes"), Some("Notes"), &TestNames, &[], true, false, false);
        assert_eq!(placed.places, [WindowPlace { app: "Notes".into(), place: Place::Left }]);
        assert_eq!(local2.questions(), 0);
    }
}
