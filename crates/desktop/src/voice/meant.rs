#![cfg_attr(target_os = "macos", allow(dead_code))]
//! Is a sentence said to Openfall, or to someone in the room?
//! Ports the Mac bar's local classifier (`Meant.swift`) and utterance rules (`Meaning.swift`)
//! so Windows and Linux share the exact same behavior with zero extra model calls.

use std::collections::HashSet;
use std::sync::OnceLock;

const SIZE: usize = 1 << 18;
static MEANT_BYTES: &[u8] = include_bytes!("../../../../native/macos/meant/meant.bin");

struct Head {
    scale: f32,
    bias: f32,
    weights: Vec<i8>,
}

/// Linear classifier over hashed word/character pieces, trained on open data in 51 languages.
pub struct Meant {
    heads: Vec<Head>,
}

impl Meant {
    pub fn shared() -> &'static Self {
        static SHARED: OnceLock<Meant> = OnceLock::new();
        SHARED.get_or_init(|| Self::from_bytes(MEANT_BYTES))
    }

    /// Parse `meant.bin`. Damaged or truncated data yields an empty model instead of failing.
    pub fn from_bytes(data: &[u8]) -> Self {
        let part = 8 + SIZE;
        if data.len() != 2 * part {
            return Self { heads: Vec::new() };
        }
        let heads = [0, part]
            .into_iter()
            .map(|at| {
                let scale = f32::from_le_bytes(data[at..at + 4].try_into().unwrap());
                let bias = f32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap());
                let weights = data[at + 8..at + part].iter().map(|&b| b as i8).collect();
                Head { scale, bias, weights }
            })
            .collect();
        Self { heads }
    }

    /// 0 (talk) to 1 (a request); `None` without a valid model.
    pub fn score(&self, text: &str, after: bool) -> Option<f64> {
        let pieces = Self::pieces(text);
        if self.heads.is_empty() || pieces.is_empty() {
            return None;
        }
        let head = &self.heads[usize::from(after)];
        let sum: i64 = pieces.iter().map(|&p| head.weights[p as usize] as i64).sum();
        let x = head.bias as f64 + (head.scale as f64) * (sum as f64) / (pieces.len() as f64).sqrt();
        Some(1.0 / (1.0 + (-x).exp()))
    }

    /// Words, pairs of words with start/end, and 2..=4-letter runs. Each hashes below `SIZE`.
    pub fn pieces(text: &str) -> Vec<u32> {
        let mut plain: Vec<u32> = vec![32];
        for ch in text.to_lowercase().chars() {
            if ch.is_numeric() {
                plain.push(if ch.is_ascii_digit() { 48 } else { ch as u32 });
            } else if ch.is_alphabetic() || is_combining_mark(ch) {
                plain.push(ch as u32);
            } else if ch == '\'' || ch == '’' {
                plain.push(39);
            } else if plain.last() != Some(&32) {
                plain.push(32);
            }
        }
        if plain.last() != Some(&32) {
            plain.push(32);
        }
        if plain.len() <= 2 {
            return Vec::new();
        }
        let mut found = HashSet::new();
        let mut add = |kind: u32, part: &[u32]| {
            let mut h: u32 = 2_166_136_261 ^ kind;
            for &v in part {
                h = (h ^ v).wrapping_mul(16_777_619);
                h ^= h >> 15;
            }
            found.insert(h & (SIZE as u32 - 1));
        };
        for i in 0..plain.len() {
            for n in 2..=4 {
                if i + n <= plain.len() {
                    add(n as u32, &plain[i..i + n]);
                }
            }
        }
        let gaps: Vec<usize> = plain
            .iter()
            .enumerate()
            .filter_map(|(i, &v)| (v == 32).then_some(i))
            .collect();
        if gaps.len() < 2 {
            return Vec::new();
        }
        for k in 0..gaps.len() - 1 {
            add(10, &plain[gaps[k]..=gaps[k + 1]]);
            if k + 2 < gaps.len() {
                add(11, &plain[gaps[k]..=gaps[k + 2]]);
            }
        }
        add(12, &plain[0..=gaps[1]]);
        add(13, &plain[gaps[gaps.len() - 2]..]);
        if gaps.len() > 2 {
            add(14, &plain[0..=gaps[2]]);
        }
        found.into_iter().collect()
    }
}

fn is_combining_mark(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0300..=0x036F | 0x0900..=0x0903 | 0x093A..=0x094F | 0x0951..=0x0957 | 0x0962..=0x0963
    )
}

/// Lowercased words, preserving apostrophes.
pub fn words(text: &str) -> Vec<String> {
    text.replace('’', "'")
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn plain_name(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Strip leading "Openfall" (and common recognition mishearings) from a sentence.
/// Returns `(called, rest)`.
pub fn strip_name(text: &str) -> (bool, &str) {
    let s = text.trim();
    if s.is_empty() {
        return (false, "");
    }
    let lower = s.to_lowercase();
    let mut off = 0usize;
    for greet in ["hey, ", "hey ", "hi ", "okay ", "ok ", "he "] {
        if lower[off..].starts_with(greet) {
            off += greet.len();
            break;
        }
    }
    let rest_low = &lower[off..];
    // Direct name and close mishearings: "openfall", "open fall", "aapan fall", "upon fall", etc.
    for lead in ["open", "aapan", "apan", "aap", "upon", "up and", "up"] {
        if let Some(after_lead) = rest_low.strip_prefix(lead) {
            let after_space = after_lead.strip_prefix(' ').unwrap_or(after_lead);
            for tail in ["falls", "fault", "fall", "fold", "foal", "fowl", "fal"] {
                if let Some(after_tail) = after_space.strip_prefix(tail) {
                    if after_tail.is_empty() || !after_tail.chars().next().unwrap().is_alphanumeric() {
                        let used = lower.len() - after_tail.len();
                        if s.is_char_boundary(used) {
                            let rem = s[used..].trim_start_matches(|c: char| c.is_whitespace() || ",.!?".contains(c));
                            return (true, rem);
                        }
                    }
                }
            }
        }
    }
    // "aapan/apan phone|fone|full|for|fell|fault|call"
    for lead in ["aapan ", "apan "] {
        if let Some(after_lead) = rest_low.strip_prefix(lead) {
            for tail in ["phone", "fone", "full", "for", "fell", "fault", "call"] {
                if let Some(after_tail) = after_lead.strip_prefix(tail) {
                    if after_tail.is_empty() || !after_tail.chars().next().unwrap().is_alphanumeric() {
                        let used = lower.len() - after_tail.len();
                        if s.is_char_boundary(used) {
                            let rem = s[used..].trim_start_matches(|c: char| c.is_whitespace() || ",.!?".contains(c));
                            return (true, rem);
                        }
                    }
                }
            }
        }
    }
    // Alone: "open full|for|four|file|ball|fell"
    if let Some(after_open) = rest_low.strip_prefix("open ") {
        let trimmed = after_open.trim_end_matches(|c: char| c.is_whitespace() || ",.!?".contains(c));
        if matches!(trimmed, "full" | "for" | "four" | "file" | "ball" | "fell") {
            return (true, "");
        }
    }
    // Misheard name followed by a clear command/question word ("open phone open notes", "often fall stop").
    for phrase in [
        "open phone", "open fone", "open full", "open call",
        "aap phone", "aap fone", "aap full", "aap call",
        "upon phone", "upon fone", "upon full", "upon call",
        "up and phone", "up and fone", "up and full", "up and call",
        "often fall", "often full", "often phone",
        "i fall", "i full", "i phone",
        "top fall", "top full", "top phone",
        "top and fall", "top and full", "top and phone",
    ] {
        if let Some(after) = rest_low.strip_prefix(phrase) {
            let after_punct = after.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
            if after.len() != after_punct.len() && follows_command(after_punct) {
                let used = lower.len() - after_punct.len();
                if s.is_char_boundary(used) {
                    return (true, s[used..].trim_start());
                }
            }
        }
    }
    // Doubled "open open <word>"
    if let Some(after) = rest_low.strip_prefix("open ") {
        if after.starts_with("open ") && after.len() > 5 {
            let used = off + 5;
            if s.is_char_boundary(used) {
                return (true, s[used..].trim_start());
            }
        }
    }
    (false, s)
}

fn follows_command(after: &str) -> bool {
    let mut parts = after.split_whitespace();
    let Some(first) = parts.next() else { return false };
    let first = first.trim_matches(|c: char| !c.is_alphanumeric());
    if matches!(first, "stop" | "cancel" | "wait") {
        return true;
    }
    let Some(second) = parts.next() else { return false };
    let second = second.trim_matches(|c: char| !c.is_alphanumeric());
    if second.is_empty() {
        return false;
    }
    if matches!((first, second), ("go", "to") | ("can", "you")) {
        return parts.next().is_some();
    }
    matches!(
        first,
        "open" | "close" | "click" | "search" | "find" | "add" | "remove" | "play" | "send"
            | "message" | "reply" | "order" | "buy" | "book" | "write" | "type" | "create"
            | "scroll" | "show" | "turn" | "what" | "how" | "where" | "when" | "who" | "why"
            | "please"
    )
}

pub fn named(text: &str) -> bool {
    strip_name(text).0
}

pub fn bare(text: &str) -> &str {
    strip_name(text).1
}

/// The moment a sentence is said in.
#[derive(Clone, Debug)]
pub struct Moment {
    pub running: bool,
    pub stands: bool,
    pub since: f64,
    pub asked: bool,
    pub first: bool,
    pub called: bool,
    pub busy: bool,
    pub aside: bool,
    pub sure: Option<f64>,
    pub about: String,
    pub playing: bool,
}

impl Default for Moment {
    fn default() -> Self {
        Self {
            running: false,
            stands: false,
            since: f64::INFINITY,
            asked: false,
            first: false,
            called: false,
            busy: false,
            aside: false,
            sure: None,
            about: String::new(),
            playing: false,
        }
    }
}

impl Moment {
    pub const ATTENTION: f64 = 45.0;
    pub const SESSION: f64 = 300.0;
    pub const MAYBE: f64 = 0.15;
    pub const CLEAR: f64 = 0.7;

    fn works(&self) -> bool {
        self.running && !self.stands
    }

    pub fn recent(&self) -> bool {
        !self.running && !self.aside && !self.playing && self.since < 90.0 && self.sure.unwrap_or(0.0) >= Self::CLEAR
    }

    pub fn near(&self) -> bool {
        self.works() || self.first || self.called || self.since < Self::ATTENTION
    }

    pub fn together(&self) -> bool {
        (self.works() || self.since < Self::SESSION) && !self.busy && !self.aside
    }

    pub fn remark(&self, w: &[String]) -> bool {
        if !(self.works() || self.recent()) || self.aside {
            return false;
        }
        if self.sure.unwrap_or(1.0) < if self.busy { 0.85 } else { 0.8 } {
            return false;
        }
        if !(3..=60).contains(&w.len()) {
            return false;
        }
        const POINTS: &[&str] = &[
            "it's", "its", "that's", "you", "your", "you're", "our", "we", "we're", "my", "not",
            "don't", "isn't", "doesn't", "didn't", "wrong", "why", "instead", "should", "can",
            "could", "please", "now", "close", "leave", "exit", "stop", "play", "just", "try",
            "skip", "no", "let's",
        ];
        if !w.iter().any(|x| POINTS.contains(&x.as_str())) {
            return false;
        }
        const DOING: &[&str] = &[
            "clic", "draw", "gues", "type", "typi", "scro", "curs", "mous", "butt", "scre",
            "pres", "drag", "pain", "colo", "answ", "turn", "clos", "exit", "play", "word",
            "lett", "hint", "roun", "skip", "spel", "pict", "wind", "page",
        ];
        const SMALL: &[&str] = &[
            "that", "this", "with", "have", "from", "what", "then", "them", "they", "when",
            "some", "your", "plea", "just", "like", "keep", "open", "make", "want", "will",
            "ther", "tell", "abou", "it's",
        ];
        let root = |s: &str| -> String { s.chars().take(4).collect() };
        let said: HashSet<String> = w.iter().filter(|x| x.chars().count() > 3).map(|x| root(x)).collect();
        if said.iter().any(|r| DOING.contains(&r.as_str())) {
            return true;
        }
        let about_roots: HashSet<String> = words(&self.about)
            .into_iter()
            .filter(|x| x.chars().count() > 3)
            .map(|x| root(&x))
            .collect();
        said.iter().any(|r| !SMALL.contains(&r.as_str()) && about_roots.contains(r))
    }

    pub fn limit(&self, text: &str) -> f64 {
        let base = if self.works() {
            if steps_in(text) { 0.3 } else { 0.5 }
        } else if self.near() {
            (0.5 + (self.since - 15.0).max(0.0) / 120.0).min(0.75)
        } else if self.busy {
            0.9
        } else {
            0.75
        };
        match self.sure {
            Some(sure) if sure < Self::CLEAR => {
                if sure < 0.55 { 0.99 } else { base.max(0.85) }
            }
            _ => base,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Meaning {
    Ignore,
    Stop,
    Sleep,
    Wake,
    Unclear,
    Request(String),
}

pub const HALFWAY: &[&str] = &[
    "para", "pare", "alto", "dur", "halt", "停", "取消", "cancelar", "annuler", "abbrechen",
    "إلغاء", "취소",
];

const STOP_NEGATIONS: &[&str] = &[
    "don't", "dont", "not", "never", "until", "till", "mat", "मत", "नहीं", "nahi", "nahin", "no",
    "ne", "pas", "nicht", "não", "nao",
];

pub fn negated_stop(text: &str) -> bool {
    if crate::agent::words::is_stop(text) {
        return false;
    }
    let lowered = text.replace('’', "'").to_lowercase();
    let last_clause = lowered
        .split(|c: char| ".,;!?।".contains(c))
        .map(|c| {
            c.split(|ch: char| ch.is_whitespace() || ".,;!?।-¡¿".contains(ch))
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|c| !c.is_empty())
        .last();
    last_clause.is_some_and(|c| c.iter().any(|w| STOP_NEGATIONS.contains(w)))
}

pub fn is_stop(text: &str) -> bool {
    crate::agent::words::is_stop(text)
}

pub fn meaning(text: &str, moment: &Moment) -> Meaning {
    let (called, mut rest) = strip_name(text);
    let owned_rest;
    let all = words(rest);
    if all.is_empty() {
        return if called { Meaning::Wake } else { Meaning::Ignore };
    }
    // "Open Amazon and ..." is sometimes heard as "Openfall Amazon and ...".
    if called {
        let first = all[0].as_str();
        if !VERBS.contains(&first)
            && !text.contains('?')
            && !is_stop(rest)
            && !matches!(
                first,
                "stop" | "cancel" | "wait" | "yes" | "no" | "never" | "please" | "what" | "how"
                    | "why" | "can" | "go" | "mic"
            )
            && bare_name_before_join(rest)
        {
            owned_rest = Some(format!("open {rest}"));
            rest = owned_rest.as_deref().unwrap();
        }
    }
    let all = words(rest);
    let plain = all.join(" ");
    if matches!(plain.as_str(), "stop listening" | "mic off" | "microphone off") && !moment.aside
        || matches!(plain.as_str(), "stop listening" | "go to sleep" | "mic off" | "microphone off") && called
    {
        return Meaning::Sleep;
    }
    if moment.running && !called {
        if is_misheard_name_alone(&plain) {
            return Meaning::Wake;
        }
        let few = all.len() <= if matches!(all[0].as_str(), "hey" | "he" | "ok" | "okay") { 4 } else { 3 };
        if few
            && all.last().map(String::as_str) == Some("stop")
            && (all[0] == "open" || !VERBS.contains(&all[0].as_str()))
            && !negated_stop(rest)
            && !all.iter().any(|w| matches!(w.as_str(), "bus" | "non" | "next" | "last" | "first"))
        {
            return Meaning::Stop;
        }
    }
    if is_stop(rest) {
        if moment.running {
            return Meaning::Stop;
        }
        return if called || (moment.since > 3.0 && moment.near() && !moment.aside) {
            Meaning::Request(rest.to_owned())
        } else {
            Meaning::Ignore
        };
    }
    if called {
        return Meaning::Request(rest.to_owned());
    }
    if moment.aside && !moment.called {
        return Meaning::Ignore;
    }
    if (moment.asked && !moment.running && moment.since < 30.0)
        || ((moment.first || (moment.called && !moment.aside))
            && (!FILLERS.contains(&plain.as_str()) || GREETINGS.contains(&plain.as_str())))
    {
        return if moment.sure.unwrap_or(1.0) < 0.45 && !certain(rest) {
            Meaning::Unclear
        } else {
            Meaning::Request(rest.to_owned())
        };
    }
    if GREETINGS.contains(&plain.as_str()) && moment.together() && moment.sure.unwrap_or(1.0) >= 0.55 {
        return Meaning::Request(rest.to_owned());
    }
    if all.len() == 1 && all[0].is_ascii() {
        return if moment.near() && ALONE.contains(&all[0].as_str()) {
            Meaning::Request(rest.to_owned())
        } else {
            Meaning::Ignore
        };
    }
    let score = likely(rest, moment.near());
    if score >= 0.75 && score >= moment.limit(rest) {
        return Meaning::Request(rest.to_owned());
    }
    let near = if moment.near() || !moment.together() { score } else { likely(rest, true) };
    if moment.together() || (moment.running && !moment.stands) {
        if near < 0.75
            && all.len() >= 4
            && (all.iter().any(|w| w == "you") || all.iter().any(|w| w == "me"))
            && !all.iter().any(|w| VERBS.contains(&w.as_str()))
            && !matches!(all[0].as_str(), "can" | "could" | "would" | "will" | "please")
            && !steps_in(rest)
            && likely(rest, false) < 0.1
            && !moment.remark(&all)
        {
            return Meaning::Ignore;
        }
        if (moment.recent() || (moment.running && !moment.stands && !moment.busy && !moment.playing))
            && moment.sure.unwrap_or(0.0) >= Moment::CLEAR
            && !all.iter().all(|w| is_polite(w))
            && (near >= Moment::MAYBE || adjustment(&all))
        {
            return Meaning::Request(rest.to_owned());
        }
    }
    if score >= moment.limit(rest) {
        return Meaning::Request(rest.to_owned());
    }
    if moment.running && !moment.stands && !all.iter().all(|w| is_polite(w)) {
        let sure = moment.sure.unwrap_or(1.0);
        if (sure >= Moment::CLEAR && near >= 0.1) || (sure >= 0.4 && near >= 0.6 && all.len() > 1) {
            return Meaning::Request(rest.to_owned());
        }
    }
    if (moment.together() && moment.sure.unwrap_or(1.0) >= Moment::CLEAR && !all.iter().all(|w| is_polite(w)) && near >= Moment::MAYBE)
        || moment.remark(&all)
    {
        Meaning::Request(rest.to_owned())
    } else {
        Meaning::Ignore
    }
}

fn bare_name_before_join(rest: &str) -> bool {
    let lower = rest.to_lowercase();
    let head = lower
        .split(" and ")
        .next()
        .unwrap_or(&lower)
        .split(" then ")
        .next()
        .unwrap_or(&lower)
        .split([',', '.'])
        .next()
        .unwrap_or(&lower)
        .trim();
    let parts: Vec<&str> = head.split_whitespace().collect();
    (1..=2).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
}

fn is_misheard_name_alone(plain: &str) -> bool {
    let mut parts = plain.split_whitespace();
    let Some(a) = parts.next() else { return false };
    let Some(b) = parts.next() else { return false };
    if a == "up" && b == "and" {
        let Some(c) = parts.next() else { return false };
        return parts.next().is_none() && matches!(c, "phone" | "fone" | "full" | "fall" | "call");
    }
    parts.next().is_none()
        && matches!(a, "open" | "aap" | "upon" | "often" | "top" | "i")
        && matches!(b, "phone" | "fone" | "full" | "fall" | "call")
}

fn adjustment(w: &[String]) -> bool {
    let Some(last) = w.last() else { return false };
    if !matches!(last.as_str(), "up" | "down" | "left" | "right" | "higher" | "lower" | "faster" | "slower") {
        return false;
    }
    w.len() <= 6
        && w[..w.len() - 1].iter().all(|x| {
            matches!(
                x.as_str(),
                "a" | "little" | "bit" | "more" | "much" | "further" | "farther" | "slightly" | "just" | "please"
            )
        })
}

fn strip_leading_fillers(text: &str) -> &str {
    let mut s = text.trim();
    loop {
        let lower = s.to_lowercase();
        let mut cut = None;
        for f in ["hey", "hi", "okay", "ok", "so", "well", "um", "uh", "now", "and", "then", "please", "also"] {
            if let Some(after) = lower.strip_prefix(f) {
                if after.starts_with(|c: char| c.is_whitespace() || c == ',') {
                    let rem = s.get(f.len()..).unwrap_or("").trim_start_matches(|c: char| c.is_whitespace() || c == ',');
                    if !rem.is_empty() {
                        cut = Some(rem);
                        break;
                    }
                }
            }
        }
        match cut {
            Some(rem) => s = rem,
            None => return s,
        }
    }
}

/// 0 to 1: how much a sentence sounds like something said to a computer.
pub fn likely(text: &str, near: bool) -> f64 {
    let text = strip_leading_fillers(text);
    if certain(text) {
        return 1.0;
    }
    let Some(score) = Meant::shared().score(text, false) else {
        return if words(text).first().is_some_and(|w| VERBS.contains(&w.as_str())) {
            1.0
        } else if near {
            0.4
        } else {
            0.0
        };
    };
    if near {
        score.max(Meant::shared().score(text, true).unwrap_or(0.0))
    } else {
        score
    }
}

/// "Open ..." with a well-known site or domain: nothing to guess.
pub fn certain(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let mut s = lower.as_str();
    loop {
        if let Some(r) = ["can you ", "could you ", "would you ", "please ", "just "]
            .iter()
            .find_map(|p| s.strip_prefix(p))
        {
            s = r;
        } else {
            break;
        }
    }
    let Some(mut after) = [
        "open ", "launch ", "start ", "close ", "quit ", "switch to ", "go to ", "go back to ",
        "bring up ", "hide ", "minimize ", "minimise ",
    ]
    .iter()
    .find_map(|p| s.strip_prefix(p)) else {
        return false;
    };
    if let Some(r) = after.strip_prefix("up ") {
        after = r;
    }
    if let Some(r) = after.strip_prefix("the ").or_else(|| after.strip_prefix("my ")) {
        after = r;
    }
    let rest: Vec<&str> = after.split_whitespace().collect();
    for i in 0..rest.len().min(4) {
        let last = rest[i];
        let next = rest.get(i + 1).copied().unwrap_or("");
        let boundary = next.is_empty()
            || last.ends_with(|c: char| ",.!?".contains(c))
            || matches!(next, "and" | "then" | "in" | "on" | "app" | "website" | "window" | "again" | "now" | "please");
        if !boundary {
            continue;
        }
        let joined = plain_name(&rest[..=i].join(""));
        if KNOWN_SITES.contains(&joined.as_str()) {
            return true;
        }
        if i == 0 && looks_like_domain(last) {
            return true;
        }
    }
    false
}

fn looks_like_domain(token: &str) -> bool {
    let clean = token.trim_end_matches(|c: char| ",.!?".contains(c));
    let Some((host, tld)) = clean.rsplit_once('.') else { return false };
    !host.is_empty()
        && tld.len() >= 2
        && tld.chars().all(|c| c.is_ascii_alphabetic())
        && host.split('.').all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

/// Plainly said to someone else (used to detect room conversation).
pub fn talk(text: &str) -> bool {
    let b = bare(text);
    let said = words(b);
    said.len() >= 3 && !VERBS.contains(&said[0].as_str()) && likely(b, false) < 0.45
}

/// Does this sound like someone stepping in ("no, ...", "wait", "why are you ...")?
pub fn steps_in(text: &str) -> bool {
    named(text)
        || words(text).first().is_some_and(|w| {
            matches!(
                w.as_str(),
                "no" | "not" | "don't" | "wait" | "hold" | "actually" | "instead" | "stop" | "why" | "wrong" | "hey" | "openfall"
            )
        })
}

/// It may have been said to someone else: only the agent decides.
pub fn doubts(text: &str, words_only: &str, moment: &Moment) -> bool {
    !named(text)
        && !(moment.asked && !moment.running && moment.since < 30.0)
        && !moment.first
        && !moment.called
        && (likely(words_only, moment.near()) < 0.75 || moment.sure.unwrap_or(1.0) < Moment::CLEAR)
}

/// Plainly a new request to Openfall, and not an answer to its question.
pub fn surely_mine(text: &str, words_only: &str, moment: &Moment) -> bool {
    !moment.asked && (named(text) || likely(words_only, moment.first) >= 0.75)
}

/// Does the last word ask for another one?
#[allow(dead_code)]
pub fn unfinished(text: &str, finished_prob: Option<f64>) -> bool {
    const HANGING: &[&str] = &[
        "and", "then", "also", "or", "but", "to", "the", "a", "an", "for", "with", "of", "from",
        "my", "under", "into", "by", "at", "open", "search", "find", "add", "buy", "order", "new",
        "some", "launch", "go",
    ];
    const EITHER: &[&str] = &["up", "this", "that", "me", "something"];
    let w = words(text);
    let Some(last) = w.last() else { return false };
    HANGING.contains(&last.as_str()) || (EITHER.contains(&last.as_str()) && finished_prob.unwrap_or(0.0) < 0.8)
}

/// Only "open something": people often pause here to watch it open, then go on.
#[allow(dead_code)]
pub fn bare_open(said: &str) -> bool {
    let text = bare(said).trim_end_matches(|c: char| ".?! ".contains(c));
    let lower = text.to_lowercase();
    let mut s = lower.as_str();
    loop {
        if let Some(r) = ["hey ", "okay ", "ok ", "please ", "can you ", "could you "]
            .iter()
            .find_map(|p| s.strip_prefix(p))
        {
            s = r;
        } else {
            break;
        }
    }
    let Some(after) = ["open ", "launch ", "go to "].iter().find_map(|p| s.strip_prefix(p)) else {
        return false;
    };
    if after.contains(',') {
        return false;
    }
    let parts: Vec<&str> = after.split_whitespace().collect();
    (1..=3).contains(&parts.len()) && !parts.iter().any(|&w| w == "and" || w == "then")
}

/// Seconds of silence before a sentence counts as finished.
#[allow(dead_code)]
pub fn patience(text: &str, finished_prob: Option<f64>) -> f64 {
    if unfinished(text, finished_prob) || bare_open(text) {
        return 2.5;
    }
    if let Some(p) = finished_prob {
        if p >= 0.8 {
            return 0.35;
        }
        if p < 0.2 {
            return 1.2;
        }
    }
    if words(text).len() >= 3 { 0.5 } else { 0.8 }
}

/// "Yes, but make it two": sentence after a yes/no in front.
pub fn goes_on(said: &str) -> Option<String> {
    let b = bare(said).trim();
    let mut s = b;
    let mut matched = false;
    loop {
        let lower = s.to_lowercase();
        let mut cut = None;
        for lead in ["yes", "yeah", "yep", "no", "nope", "nah", "wait", "okay", "ok", "sure", "haan", "nahin", "nahi"] {
            if let Some(after) = lower.strip_prefix(lead) {
                if after.starts_with(|c: char| c.is_whitespace() || c == ',' || c == '.') {
                    let rem = s.get(lead.len()..).unwrap_or("").trim_start_matches(|c: char| c.is_whitespace() || c == ',' || c == '.');
                    cut = Some(rem);
                    break;
                }
            }
        }
        match cut {
            Some(rem) if !rem.is_empty() => {
                matched = true;
                s = rem;
            }
            _ => break,
        }
    }
    if matched && s.chars().next().is_some_and(|c| c.is_alphanumeric()) {
        Some(s.to_owned())
    } else {
        None
    }
}

/// Whether a partial transcript during silence/pause should trigger early work on a warm runner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EarlyFeed {
    /// Start certain deterministic step only (`\u{1}early `).
    Early(String),
    /// Begin first step even when it takes a model (`\u{1}begin `).
    Begin(String),
}

pub fn early_feed(text: &str, words_only: &str, moment: &Moment) -> Option<EarlyFeed> {
    if words_only.len() > 4000 || words_only.contains(['\n', '\r']) || doubts(text, words_only, moment) {
        return None;
    }
    let lower = words_only.to_lowercase();
    let begins = (lower.contains(" and ") || lower.contains(" then ") || words_only.contains(", "))
        && surely_mine(text, words_only, moment);
    if begins {
        Some(EarlyFeed::Begin(words_only.to_owned()))
    } else {
        Some(EarlyFeed::Early(words_only.to_owned()))
    }
}

fn is_polite(w: &str) -> bool {
    FILLERS.contains(&w)
        || matches!(
            w,
            "thank" | "you" | "i" | "see" | "very" | "much" | "nice" | "good" | "great" | "cool"
                | "wow" | "haha" | "it's" | "that's" | "is" | "it" | "that" | "fine" | "sure"
        )
}

const KNOWN_SITES: &[&str] = &[
    "youtube", "google", "gmail", "amazon", "flipkart", "swiggy", "zomato", "netflix", "spotify",
    "whatsapp", "instagram", "facebook", "linkedin", "reddit", "github", "chatgpt", "wikipedia",
    "googlemaps", "googledocs", "googlesheets", "googledrive", "googlecalendar", "uber", "airbnb",
    "bookingcom", "ebay", "etsy", "walmart", "ikea", "myntra", "blinkit", "zepto", "makemytrip",
    "chesscom", "figma", "notion", "slack", "discord", "telegram", "zoom", "twitter", "xcom",
    "pinterest", "twitch", "stackoverflow", "canva", "trello", "jira",
];

const FILLERS: &[&str] = &[
    "um", "uh", "er", "hm", "hmm", "mm", "mhm", "ah", "oh", "okay", "ok", "yeah", "yes", "yep",
    "no", "nope", "well", "so", "right", "hello", "hi", "hey", "thanks", "thank you",
];

const GREETINGS: &[&str] = &[
    "hello", "hi", "hey", "hello hello", "hi there", "hey there", "hello there", "namaste",
    "नमस्ते", "हेलो", "हैलो", "can you hear me", "are you there", "do you hear me",
    "are you listening", "hello can you hear me",
];

const ALONE: &[&str] = &[
    "pause", "play", "resume", "continue", "next", "previous", "back", "skip", "mute", "unmute",
    "undo", "redo", "refresh", "reload", "louder", "quieter", "faster", "slower", "bigger",
    "smaller", "again", "submit", "enter", "send", "save", "wait", "wrong", "close", "scroll",
    "more", "less", "lower", "higher",
];

const VERBS: &[&str] = &[
    "open", "close", "click", "press", "tap", "search", "find", "add", "remove", "delete", "buy",
    "order", "play", "pause", "type", "write", "send", "go", "scroll", "select", "choose", "pick",
    "show", "change", "set", "turn", "book", "create", "make", "copy", "paste", "save", "undo",
    "redo", "try", "skip", "launch", "start", "draw", "use", "fill", "switch", "move", "read",
    "reply", "download", "get", "give", "tell", "ask", "help", "check", "look", "continue", "do",
    "bring", "put", "watch", "listen", "call", "email", "message", "text", "remind", "translate",
    "summarize", "summarise", "explain", "compare", "describe", "calculate", "convert", "count",
    "list", "rename", "sort", "filter", "point", "circle", "where", "where's", "highlight",
    "insert", "replace", "edit", "fix", "format", "draft", "compose", "attach", "forward", "share",
    "post", "upload", "install", "uninstall", "update", "export", "import", "print", "merge",
    "drag", "resize", "crop", "rotate", "zoom", "archive", "clear", "empty", "pin", "unpin",
    "schedule", "reschedule", "cancel", "reserve", "track", "join", "subscribe", "unsubscribe",
    "mute", "unmute", "increase", "decrease", "raise", "lower", "enable", "disable", "connect",
    "disconnect", "hide", "minimize", "minimise", "maximize", "maximise", "quit", "restart",
    "refresh", "reload", "navigate", "visit", "browse", "google", "rewind", "stream",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meant_classifier_separates_requests_from_room_talk() {
        let m = Meant::shared();
        let req = m.score("open the browser and search for weather", false).unwrap();
        let room = m.score("so we went to the park yesterday and had dinner", false).unwrap();
        assert!(req > 0.7, "expected high request score, got {req}");
        assert!(room < 0.3, "expected low talk score, got {room}");
        // Damaged model bytes degrade gracefully without panicking.
        assert_eq!(Meant::from_bytes(&[1, 2, 3]).score("open notes", false), None);
    }

    #[test]
    fn name_detection_and_first_window_need_no_name() {
        assert_eq!(strip_name("Openfall, open Notes"), (true, "open Notes"));
        assert_eq!(strip_name("hey openfall stop"), (true, "stop"));
        assert_eq!(strip_name("open phone open Notes"), (true, "open Notes"));
        assert_eq!(strip_name("open Notes"), (false, "open Notes"));

        // Right after switching on (first = true), no name is needed.
        let first = Moment { first: true, ..Default::default() };
        assert_eq!(meaning("what is the capital of France", &first), Meaning::Request("what is the capital of France".into()));
        // Ambient room talk later is ignored.
        let idle = Moment::default();
        assert_eq!(meaning("we had dinner with my brother yesterday", &idle), Meaning::Ignore);
        // In a call (aside = true), only its name counts.
        let call = Moment { aside: true, ..Default::default() };
        assert_eq!(meaning("open calculator", &call), Meaning::Ignore);
        assert_eq!(meaning("Openfall, open calculator", &call), Meaning::Request("open calculator".into()));
    }

    #[test]
    fn stop_sleep_wake_and_negated_stop() {
        let running = Moment { running: true, ..Default::default() };
        assert_eq!(meaning("stop", &running), Meaning::Stop);
        assert_eq!(meaning("ruko", &running), Meaning::Stop);
        assert_ne!(meaning("don't stop", &running), Meaning::Stop);
        assert_eq!(meaning("stop listening", &Moment::default()), Meaning::Sleep);
        assert_eq!(meaning("Openfall, go to sleep", &Moment::default()), Meaning::Sleep);
        assert_eq!(meaning("go to sleep", &Moment::default()), Meaning::Ignore);
        assert_eq!(meaning("Openfall", &Moment::default()), Meaning::Wake);
    }

    #[test]
    fn early_start_and_patience_match_mac_rules() {
        assert!(unfinished("open Notes and", None));
        assert!(bare_open("open Notes"));
        assert!(!bare_open("open Notes and write hi"));
        assert_eq!(patience("open Notes", None), 2.5);
        assert_eq!(patience("open Notes and write hi", None), 0.5);

        let first = Moment { first: true, ..Default::default() };
        assert_eq!(
            early_feed("open Notes", "open Notes", &first),
            Some(EarlyFeed::Early("open Notes".into()))
        );
        assert_eq!(
            early_feed("open Notes and write hello", "open Notes and write hello", &first),
            Some(EarlyFeed::Begin("open Notes and write hello".into()))
        );
        assert_eq!(goes_on("yes, but make it two").as_deref(), Some("but make it two"));
        assert_eq!(goes_on("yes"), None);
    }
}
