#![cfg_attr(target_os = "macos", allow(dead_code))]
//! Multi-task routing, confirmation answers, and task-list state shared by the Windows and Linux bar.
use std::collections::HashSet;
mod group;

pub const MAX_RUNNING: usize = 3;

/// Strip an optional "hey/ok openfall" address prefix.
pub fn bare(text: &str) -> &str {
    let mut s = text.trim();
    let lower = s.to_lowercase();
    for prefix in ["hey openfall", "ok openfall", "okay openfall", "openfall"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with(|c: char| !c.is_alphanumeric()) {
                let cut = prefix.len();
                if s.is_char_boundary(cut) {
                    s = s[cut..].trim_start_matches(|c: char| c.is_whitespace() || ",:;!".contains(c));
                }
                break;
            }
        }
    }
    s
}

/// "Open an article on tides in the background": that page is wanted afterwards, only not in front now.
/// It belongs in the person's own browser, not in a hidden one that closes with the task.
pub fn opens_behind(text: &str) -> bool { behind_target(text).is_some() }

pub(crate) fn behind_target(text: &str) -> Option<&str> {
    let text = text.trim().trim_end_matches(['.', '!']);
    let lower = text.to_ascii_lowercase();
    let mut low = lower.as_str();
    for p in ["please ", "can you ", "could you ", "also "] { low = low.strip_prefix(p).unwrap_or(low); }
    let low = low.strip_suffix(" please").unwrap_or(low);
    let rest = ["open up ", "open ", "load ", "pull up ", "bring up "].iter().find_map(|v| low.strip_prefix(v))?;
    let what = [" in the background", " in background", " in a background tab", " in the bg"].iter().find_map(|e| rest.strip_suffix(e))?;
    if what.is_empty() || [" and ", " then ", ", ", ". ", "\n"].iter().any(|w| what.contains(w)) { return None; }
    let at = what.as_ptr() as usize - lower.as_ptr() as usize;
    Some(&text[at..at + what.len()])
}

/// True when a request asks to run in the background without taking the front window.
/// "What time is it in Tokyo?" while a game is played: a question of its own, answered beside it.
/// Anything that may be about the task goes to the task. The Mac's bar has the same rule in Tasks.swift.
pub fn asks_aside(line: &str, jobs: &[&str]) -> bool {
    const OWN: &str = "win winning won lose losing lost score move moves turn round level stuck doing going progress left done status next last this that these those them there here he she they his her their another other you your cart total page tab window about if instead openfall";
    let mut raw: Vec<&str> = line.split(|c: char| !c.is_alphanumeric() && !matches!(c, '\'' | '’')).filter(|w| !w.is_empty()).collect();
    for lead in [&["please"][..], &["hey"], &["and"], &["by", "the", "way"], &["can", "you", "tell", "me"], &["tell", "me"]] {
        if raw.len() >= lead.len() && raw.iter().zip(lead).all(|(a, b)| a.eq_ignore_ascii_case(b)) { raw.drain(..lead.len()); }
    }
    let w: Vec<String> = raw.iter().map(|w| w.to_lowercase()).collect();
    if w.len() < 3 || !matches!(w[0].as_str(), "what" | "what's" | "what’s" | "whats" | "when" | "where" | "who" | "who's" | "who’s" | "why" | "how") { return false; }
    if w.iter().any(|w| OWN.split(' ').any(|o| o == w)) || !Destination::matches(line, jobs).is_empty() { return false; }
    let s = format!(" {} ", w.join(" "));
    if [" what time is it ", " what day is ", " what date is ", " weather ", " the capital of ", " the meaning of ", " who invented ", " who wrote ", " who discovered "].iter().any(|k| s.contains(k)) { return true; }
    if w.iter().any(|w| w == "it") { return false; }
    // A name or a number says what it is about.
    raw[1..].iter().any(|w| *w != "I" && !w.starts_with("I'") && !w.starts_with("I’") && w.starts_with(|c: char| c.is_uppercase() || c.is_numeric()))
}
pub fn is_background_text(text: &str) -> bool {
    let low = text.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // Music that plays in the background and things in the background of a picture are not web errands.
    const OTHER: &[&str] = &[
        "play", "listen", "put", "remove", "blur", "change", "replace", "erase", "crop", "set", "make", "add", "keep", "leave", "edit", "draw",
    ];
    if words.iter().take(4).any(|w| OTHER.contains(w)) { return false; }
    if opens_behind(text) { return false; }
    let padded = format!(" {} ", words.join(" "));
    [" in the background ", " in background ", " background research ", " in the bg "].iter().any(|p| padded.contains(p))
}

/// Safe short label for a task in the bar list and confirmation prompts.
pub fn label(id: &str, last_text: &str) -> String {
    let lower = last_text.to_lowercase();
    if ["incognito", "private", "inprivate"].iter().any(|w| lower.contains(w)) {
        return "Private task".into();
    }
    let words: Vec<&str> = last_text
        .split_whitespace()
        .skip_while(|w| matches!(w.to_lowercase().as_str(), "also" | "meanwhile"))
        .take(3)
        .take_while(|w| w.chars().all(|c| c.is_alphabetic() || c == '-'))
        .collect();
    if words.is_empty() {
        format!("Task {}", id.chars().take(3).collect::<String>())
    } else {
        words.join(" ").chars().take(23).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Start,
    All,
    Stop(usize),
    More(usize),
    Which,
}

impl Destination {
    /// Split "keep X and keep Y" into separate tasks (not inside quotes).
    pub fn split(line: &str) -> Vec<String> {
        let low = line.to_lowercase();
        let trimmed = low.trim_start();
        if !trimmed.starts_with("keep ") {
            return vec![line.to_owned()];
        }
        let mut parts = Vec::new();
        let mut rest = line;
        loop {
            let rlow = rest.to_ascii_lowercase();
            let mut found = None;
            let mut offset = 0;
            while let Some(pos) = rlow[offset..].find(" and ") {
                let idx = offset + pos;
                let before = &rest[..idx];
                let after = rest[idx + 5..].trim_start();
                if !before.contains(['"', '“']) && after.to_lowercase().starts_with("keep ") {
                    found = Some((idx, rest.len() - after.len()));
                    break;
                }
                offset = idx + 5;
            }
            if let Some((end_first, start_next)) = found {
                parts.push(rest[..end_first].trim().to_owned());
                rest = &rest[start_next..];
            } else {
                parts.push(rest.trim().to_owned());
                break;
            }
        }
        parts
    }

    pub fn words(line: &str) -> Vec<String> {
        line.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    }

    pub fn matches(line: &str, jobs: &[&str]) -> Vec<usize> {
        const SKIP: &[&str] = &[
            "a", "an", "the", "in", "on", "at", "to", "of", "it", "that", "one", "this", "my",
            "for", "please", "and", "keep", "stop", "with", "from", "open", "search", "find",
            "write", "say", "send", "start", "do", "more",
        ];
        let tags = |s: &str| -> HashSet<String> {
            Self::words(s)
                .into_iter()
                .map(|w| match w.as_str() {
                    "play" | "playing" | "games" | "game" => "game".into(),
                    "chatting" | "chat" | "chats" => "chat".into(),
                    "scrolling" => "scroll".into(),
                    _ if w.len()>4 && w.ends_with('s') && !w.ends_with("ss") => w[..w.len()-1].into(),
                    _ => w,
                })
                .filter(|w| !SKIP.contains(&w.as_str()))
                .collect()
        };
        let want = tags(line);
        jobs.iter()
            .enumerate()
            .filter(|(_, job)| !tags(job).is_disjoint(&want))
            .map(|(i, _)| i)
            .collect()
    }

    /// Newest action first. Never break a tie between two named tasks by recency.
    pub fn route(line: &str, jobs: &[&str]) -> Self {
        let mut w = Self::words(line);
        if w.first().is_some_and(|s| s == "please") {
            w.remove(0);
        }
        let s = w.join(" ");
        if matches!(s.as_str(), "stop" | "stop all" | "stop everything" | "please stop" | "stop please") {
            return Self::All;
        }
        let Some(first) = w.first().map(String::as_str) else {
            return Self::Start;
        };
        if jobs.is_empty() {
            return Self::Start;
        }
        if matches!(first, "meanwhile" | "separately") || is_background_text(line) {
            return Self::Start;
        }
        if asks_aside(line, jobs) { return Self::Start; }
        if jobs.len() == 1 && first != "stop" {
            if first != "also" && !matches!(first,"find"|"check"|"research"|"compare"|"calculate")
                && is_background_text(jobs[0]) && Self::matches(line, jobs).is_empty() {
                return Self::Start;
            }
            return Self::More(0);
        }
        if first == "also" { return Self::Start; }
        let address = if first == "in" {
            w.iter()
                .take_while(|x| !matches!(x.as_str(), "say" | "send" | "type" | "write" | "reply"))
                .cloned()
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            line.to_owned()
        };
        let hits = Self::matches(&address, jobs);
        if matches!(s.as_str(), "stop both" | "stop them all") {
            return Self::All;
        }
        if first == "stop" {
            return if hits.len() == 1 { Self::Stop(hits[0]) } else { Self::Which };
        }
        if first == "in" && address == "in" {
            return Self::Which;
        }
        if hits.len() == 1 {
            return Self::More(hits[0]);
        }
        if hits.len() > 1 || first == "in" {
            return Self::Which;
        }
        if matches!(s.as_str(), "faster" | "slower") {
            let moves: Vec<usize> = jobs
                .iter()
                .enumerate()
                .filter(|(_, job)| {
                    Self::words(job)
                        .iter()
                        .any(|x| matches!(x.as_str(), "play" | "playing" | "game" | "scrolling" | "scroll" | "move" | "moving"))
                })
                .map(|(i, _)| i)
                .collect();
            if moves.len() == 1 {
                return Self::More(moves[0]);
            }
        }
        if matches!(
            s.as_str(),
            "faster" | "slower" | "the other one" | "again" | "a little more" | "more" | "keep going" | "do it again"
        ) || first == "scroll"
        {
            return Self::More(0);
        }
        let refers = w
            .iter()
            .any(|x| matches!(x.as_str(), "it" | "that" | "there" | "those" | "this" | "them" | "another" | "other"));
        if !refers
            && w.len() > 1
            && matches!(
                first,
                "open"
                    | "find"
                    | "search"
                    | "show"
                    | "start"
                    | "play"
                    | "keep"
                    | "create"
                    | "look"
                    | "check"
                    | "calculate"
                    | "read"
                    | "set"
                    | "write"
                    | "what"
                    | "when"
                    | "where"
                    | "how"
            )
        {
            return Self::Start;
        }
        if jobs.len() == 1 { Self::More(0) } else { Self::Which }
    }
}

/// What the person says to a confirmation question. Only a plain yes is a yes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes { softly: bool },
    All,
    No,
    Unclear,
}

impl Answer {
    fn words(text: &str) -> Vec<String> {
        text.replace('’', "'")
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    }

    pub fn of(said: &str, asked: &str, echo: bool) -> Option<Self> {
        let own = Self::words(asked);
        let question = format!(" {} ", own.join(" "));
        let mine: HashSet<&str> = own.iter().map(String::as_str).collect();
        let raw = Self::words(bare(said));
        let mut rest = Vec::with_capacity(raw.len());
        for w in raw {
            if rest.last() != Some(&w) {
                rest.push(w);
            }
        }
        if rest.is_empty() || rest.len() > 12 {
            return None;
        }
        let deal = own.iter().any(|w| BUYS.contains(&w.as_str()));
        let (mut yes, mut soft, mut no, mut all, mut other) = (0usize, 0usize, 0usize, false, 0usize);
        let mut at = 0;
        while at < rest.len() {
            let mut length = 0;
            for n in (1..=5.min(rest.len() - at)).rev() {
                let part = rest[at..at + n].join(" ");
                if echo && question.contains(&format!(" {part} ")) {
                    continue;
                }
                if EVERY.contains(&part.as_str()) {
                    all = true;
                } else if DIRECT_NO.contains(&part.as_str()) || NOS.contains(&part.as_str()) {
                    no += 1;
                } else if DIRECT_YES.contains(&part.as_str()) || YESES.contains(&part.as_str()) {
                    yes += 1;
                } else if SOFTER.contains(&part.as_str()) {
                    soft += 1;
                } else {
                    continue;
                }
                length = n;
                break;
            }
            if length == 0
                && !SMALL.contains(&rest[at].as_str())
                && !mine.contains(rest[at].as_str())
                && !(deal && BUYS.contains(&rest[at].as_str()))
            {
                other += 1;
            }
            at += length.max(1);
        }
        if other > 0 {
            return None;
        }
        if no > 0 {
            return Some(if yes + soft > 0 || all { Self::Unclear } else { Self::No });
        }
        if all {
            return Some(Self::All);
        }
        if yes > 0 || (!echo && Self::names(&rest, &own, &question)) {
            return Some(Self::Yes { softly: false });
        }
        (soft > 0).then_some(Self::Yes { softly: true })
    }

    fn names(said: &[String], own: &[String], question: &str) -> bool {
        let asks: HashSet<&str> = own
            .iter()
            .map(String::as_str)
            .filter(|w| *w != "cancel" && DEEDS.contains(w))
            .collect();
        let Some(at) = said.iter().position(|w| !SMALL.contains(&w.as_str())) else {
            return false;
        };
        if at + 1 >= said.len()
            || !matches!(said[at + 1].as_str(), "it" | "them" | "that" | "the" | "all" | "now" | "please")
        {
            return false;
        }
        let verb = said[at].as_str();
        let matches_ask = asks.contains(verb) || (BUYS.contains(&verb) && asks.iter().any(|w| BUYS.contains(w)));
        let echoed = question.contains(&format!(" {} {} ", said[at], said[at + 1]));
        let overlap = said.iter().filter(|w| own.contains(w) && !SMALL.contains(&w.as_str())).count();
        matches_ask && !echoed && overlap <= 2
    }

    pub fn wire(self, n: usize) -> Option<String> {
        match self {
            Self::Yes { .. } => Some(format!("\u{1}yes {n}")),
            Self::All => Some(format!("\u{1}yes {n} all")),
            Self::No => Some(format!("\u{1}no {n}")),
            Self::Unclear => None,
        }
    }
}

const BUYS: &[&str] = &["order", "buy", "pay", "book", "place", "purchase"];
const DIRECT_YES: &[&str] = &["yes", "sí", "oui", "ja", "sim", "हाँ", "हां", "haan"];
const DIRECT_NO: &[&str] = &["no", "non", "nein", "não", "nao", "नहीं", "नही", "nahi", "nahin"];
const YESES: &[&str] = &[
    "yes", "yeah", "yep", "yup", "yea", "yes please", "yes sir", "sure thing", "go ahead",
    "go for it", "do it", "do that", "do so", "of course", "please do", "confirm", "confirmed",
    "i confirm", "approve", "approved", "i approve", "proceed", "absolutely", "definitely",
    "affirmative", "allow", "allowed", "i do", "let's do it", "let's go", "you can", "you may",
    "haan", "haan ji", "ji haan", "theek hai", "kar do", "kardo", "karo", "bilkul", "zaroor",
    "हाँ", "हां", "हाँ जी", "हां जी", "ठीक है", "कर दो", "करो", "बिल्कुल",
    "sí", "si", "claro", "dale", "vale", "adelante", "hazlo", "por supuesto", "de acuerdo",
    "oui", "ouais", "d'accord", "vas y", "allez y", "bien sûr",
    "ja", "ja bitte", "jawohl", "klar", "gerne", "mach das", "einverstanden",
    "sim", "pode", "faz isso", "sì", "certo", "va bene", "да", "давай", "конечно",
    "evet", "olur", "onayla", "نعم", "موافق", "כן", "ya", "iya", "có", "vâng", "ใช่",
    "はい", "お願いします", "いいよ", "是", "是的", "好", "好的", "可以", "确认", "네", "예", "좋아",
];
const SOFTER: &[&str] = &[
    "okay", "ok", "sure", "fine", "good", "sounds good", "looks good", "alright", "all right",
    "correct", "that's right", "that's fine", "that's okay", "go on", "continue", "no problem",
    "perfect", "great", "tamam", "хорошо", "ладно", "dobrze", "accha", "acha", "अच्छा",
];
const NOS: &[&str] = &[
    "no", "nope", "nah", "no no", "no thanks", "no thank you", "don't", "do not", "don't do it",
    "don't do that", "do not do it", "do not do that", "please don't", "not now", "not yet",
    "not really", "never", "not", "leave it", "leave that", "skip", "skip it", "skip that",
    "forget it", "no way", "of course not", "better not", "rather not", "i don't", "reject",
    "deny", "decline", "denied", "negative", "nahi", "nahin", "mat karo", "mat kar", "rehne do",
    "chhodo", "नहीं", "नही", "ना", "मत करो", "रहने दो", "छोड़ो",
    "no gracias", "mejor no", "non", "non merci", "nein", "nein danke", "nicht",
    "não", "nao", "no grazie", "nee", "нет", "не надо", "nie", "hayır", "لا", "לא",
    "tidak", "không", "ไม่", "nej", "いいえ", "だめ", "不", "不要", "不行", "아니", "아니요",
];
const EVERY: &[&str] = &[
    "yes to all", "yes for all", "yes to everything", "yes to all of them", "yes all",
    "yes all of them", "approve all", "approve them all", "all of them", "all of these",
    "them all", "do them all", "do all of them", "allow all", "always allow", "don't ask again",
    "do not ask again", "don't ask", "stop asking", "sab", "sab kar do", "सब", "todo", "todos",
    "tous", "alle", "tutti",
];
const SMALL: &[&str] = &[
    "it", "that", "that's", "this", "the", "them", "these", "one", "please", "just", "now", "then",
    "for", "me", "to", "all", "do", "i", "i'm", "i've", "want", "wanna", "said", "told", "already",
    "you", "can", "may", "should", "will", "would", "is", "are", "am", "of", "and", "so", "um",
    "uh", "er", "hm", "hmm", "oh", "ah", "well", "hey", "openfall", "my", "like", "really", "with",
    "in", "on", "a", "an", "thanks", "thank", "again", "rupees", "rupee", "dollars", "euros",
    "pounds", "na", "ji", "yaar", "bhai", "bitte", "danke", "gracias", "por", "favor", "merci",
];
const DEEDS: &[&str] = &[
    "place", "pay", "approve", "allow", "accept", "confirm", "submit", "run", "sign", "leave",
    "end", "overwrite", "purchase", "shut", "throw", "follow", "deploy", "log", "erase", "reset",
    "trash", "discard", "send", "delete", "remove", "order", "buy", "book", "open", "close",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub n: usize,
    pub question: String,
    pub about: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    pub owner: String,
    pub confirm: Confirm,
}

#[derive(Clone, Debug)]
pub struct Work {
    slot: Option<group::Slot>,
    pub plan: Option<crate::agent::parts::Plan>,
    pub success: bool,
    pub asks: bool,
    /// The AI has to be set right first; and whether nothing was done yet, so that all of it can be asked again.
    pub needs_ai: Option<bool>,
    pub question: Option<String>,
    reply: Option<String>,
    pub colour: usize,
    pub id: String,
    pub last_text: String,
    pub progress: String,
    pub spoken: bool,
    pub cancelled: bool,
    pub shared: bool,
    pub watches: bool,
    pub automatic: bool,
    pub acted_seq: u64,
    pub confirmation: Option<Confirm>,
}

impl Work {
    pub fn new(id: String, text: String, spoken: bool) -> Self {
        Self {
            id,
            last_text: text, slot:None, plan:None, success:false, colour:0, asks:false, needs_ai:None, question:None, reply:None,
            progress: "Working…".into(),
            spoken,
            cancelled: false,
            shared: false,
            watches: false,
            automatic: false,
            acted_seq: 0,
            confirmation: None,
        }
    }

    pub fn label(&self) -> String {
        if let Some(name) = self.part_label() { return name; }
        label(&self.id, &self.last_text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskCmd {
    Share(String),
    Start { id: String, line: String, spoken: bool, shared: bool },
    More { id: String, line: String },
    Stop(String),
    Answer { id: String, n: usize, answer: Answer },
    Say(String),
}

#[derive(Default)]
pub struct Tasks {
    pub running: Vec<Work>,
    pub backlog: Vec<Work>,
    pub choice: Option<(String, Vec<String>)>,
    pub asking: Option<Asking>,
    next_id: u64,
    seq: u64,
}

impl Tasks {
    fn make_id(&mut self) -> String {
        self.next_id += 1;
        format!("t{:03}", self.next_id)
    }

    #[cfg(test)]
    pub fn active_count(&self) -> usize {
        self.running.iter().filter(|w| !w.cancelled).count()
    }

    pub fn display_question(&self) -> Option<(&Asking, String)> {
        let q = self.asking.as_ref()?;
        let text = if self.running.len() > 1 || self.running.iter().any(|w| w.id==q.owner && w.grouped()) {
            self.running
                .iter()
                .find(|w| w.id == q.owner)
                .map(|w| format!("{}. {}", w.label(), q.confirm.question))
                .unwrap_or_else(|| q.confirm.question.clone())
        } else {
            q.confirm.question.clone()
        };
        Some((q, text))
    }

    pub fn on_acted(&mut self, id: &str) {
        self.seq += 1;
        if let Some(w) = self.running.iter_mut().find(|w| w.id == id) {
            w.acted_seq = self.seq;
        }
    }

    pub fn on_confirm(&mut self, id: &str, confirm: Confirm) {
        if let Some(w) = self.running.iter_mut().find(|w| w.id == id && !w.cancelled) {
            w.confirmation = Some(confirm);
            self.next_question();
        }
    }

    pub fn on_settled(&mut self, id: &str, n: usize) {
        if let Some(w) = self.running.iter_mut().find(|w| w.id == id) {
            if w.confirmation.as_ref().is_some_and(|c| c.n == n) {
                w.confirmation = None;
            }
        }
        if self.asking.as_ref().is_some_and(|a| a.owner == id && a.confirm.n == n) {
            self.asking = None;
            self.next_question();
        }
    }

    pub fn next_question(&mut self) {
        if self.asking.is_some() {
            return;
        }
        for w in &mut self.running {
            if !w.cancelled {
                if let Some(confirm) = w.confirmation.take() {
                    self.choice = None;
                    self.asking = Some(Asking { owner: w.id.clone(), confirm });
                    return;
                }
            }
        }
    }

    pub fn stop_all(&mut self) -> Vec<TaskCmd> {
        self.backlog.clear();
        self.choice = None;
        self.asking = None;
        let mut out = Vec::new();
        for w in &mut self.running {
            if !w.cancelled {
                w.cancelled = true;
                w.confirmation = None;
                out.push(TaskCmd::Stop(w.id.clone()));
            }
        }
        out
    }

    pub fn stop_one(&mut self, id: &str) -> Vec<TaskCmd> {
        if let Some(pos) = self.backlog.iter().position(|w| w.id == id) {
            return self.drop_waiting(pos);
        }
        let mut out = Vec::new();
        if let Some(w) = self.running.iter_mut().find(|w| w.id == id) {
            if !w.cancelled {
                w.cancelled = true;
                w.confirmation = None;
                out.push(TaskCmd::Stop(w.id.clone()));
            }
        }
        if self.asking.as_ref().is_some_and(|a| a.owner == id) {
            self.asking = None;
            self.next_question();
        }
        out
    }

    pub fn on_finished(&mut self, id: &str) -> Vec<TaskCmd> {
        self.running.retain(|w| w.id != id);
        if self.asking.as_ref().is_some_and(|a| a.owner == id) {
            self.asking = None;
        }
        self.resume()
    }

    fn resume(&mut self) -> Vec<TaskCmd> {
        let mut out = Vec::new();
        while self.running.len() < MAX_RUNNING && !self.backlog.is_empty() && (self.running.is_empty() || self.running.iter().any(|w| !w.cancelled)) {
            let Some(pos) = self.backlog.iter().position(|w| (w.question.is_none() || w.reply.is_some()) && w.slot.as_ref().is_none_or(group::Slot::ready)) else { break };
            let mut next = self.backlog.remove(pos);
            next.colour = self.free_colour();
            for other in &mut self.running {
                if !other.shared {
                    other.shared = true;
                    out.push(TaskCmd::Share(other.id.clone()));
                }
            }
            next.shared = next.grouped() || !self.running.is_empty();
            let cmd = TaskCmd::Start {
                id: next.id.clone(),
                line: next.reply.take().unwrap_or_else(|| next.last_text.clone()),
                spoken: next.spoken,
                shared: next.shared,
            };
            self.running.push(next);
            out.push(cmd);
        }
        self.next_question();
        out
    }

    pub fn answer_active(&mut self, answer: Answer) -> Vec<TaskCmd> {
        let Some(asking) = self.asking.take() else {
            return vec![];
        };
        let cmd = TaskCmd::Answer { id: asking.owner, n: asking.confirm.n, answer };
        self.next_question();
        vec![cmd]
    }

    pub fn route(&mut self, text: &str, spoken: bool) -> Vec<TaskCmd> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return vec![];
        }
        if !self.running.is_empty() && crate::agent::words::is_stop(bare(trimmed)) {
            return self.stop_all();
        }
        // An open confirmation question takes plain yes/no/all answers for its owner task.
        if let Some(asking) = self.asking.clone() {
            if Destination::route(bare(trimmed), &[]) == Destination::All { return self.stop_all(); }
            let first = Destination::words(bare(trimmed)).into_iter().next().unwrap_or_default();
            if !matches!(first.as_str(), "meanwhile" | "separately" | "stop" | "also") {
                if let Some(ans) = Answer::of(trimmed, &asking.confirm.question, false) {
                    return match ans {
                        Answer::Unclear => vec![TaskCmd::Say("Please answer yes or no.".into())],
                        other => self.answer_active(other),
                    };
                }
                // Other words go on with the asking task ("yes, but make it two").
                if self.running.iter().any(|w| w.id == asking.owner && !w.cancelled) {
                    return vec![TaskCmd::More { id: asking.owner, line: trimmed.to_owned() }];
                }
            }
        }

        let parts = Destination::split(trimmed);
        if parts.len() > 1 && self.choice.is_none() {
            let mut out = self.route(&parts[0], spoken);
            for part in &parts[1..] {
                out.extend(self.start_task(part, spoken));
            }
            return out;
        }

        // Ordered newest-acted first, then backlog.
        let mut ordered = Vec::new();
        // Sort running portion by acted_seq descending.
        let mut active: Vec<&Work> = self.running.iter().filter(|w| !w.cancelled).collect();
        active.sort_by(|a, b| b.acted_seq.cmp(&a.acted_seq));
        for w in active {
            ordered.push((w.id.clone(), w.last_text.clone(), true));
        }
        for w in &self.backlog {
            ordered.push((w.id.clone(), w.last_text.clone(), false));
        }

        let job_texts: Vec<&str> = ordered.iter().map(|(_, t, _)| t.as_str()).collect();
        let mut line = trimmed.to_owned();
        let mut target = Destination::route(&line, &job_texts);
        if target == Destination::Which {
            let pending:Vec<_> = self.backlog.iter().filter(|w| w.question.is_some() && w.reply.is_none()).collect();
            if let [w] = pending[..] {
                if !trimmed.to_lowercase().starts_with("stop") && Destination::matches(trimmed,&job_texts).is_empty() {
                    target = Destination::More(ordered.iter().position(|(id,..)| id==&w.id).unwrap());
                }
            }
            let terms = Destination::words(&line);
            let hits:Vec<_> = ordered.iter().enumerate().filter(|(_, (id,..))| self.running.iter().chain(&self.backlog)
                .find(|w| w.id==*id).and_then(Work::part_label).is_some_and(|l| Destination::words(&l).iter().all(|v| terms.contains(v))))
                .map(|(n,_)|n).collect();
            if let [n] = hits[..] {
                target = if terms.iter().any(|w| w=="stop") { Destination::Stop(n) } else { Destination::More(n) };
            }
        }

        if target == Destination::All {
            return self.stop_all();
        }
        if ordered.is_empty() {
            return self.start_task(&line, spoken);
        }
        if matches!(target, Destination::Stop(_)) {
            self.choice = None;
        }
        if matches!(target, Destination::Start) && Destination::words(&line).len() > 1 {
            self.choice = None;
        }

        if let Some((pending_line, pending_ids)) = self.choice.take() {
            let reply: Vec<String> = Destination::words(&line)
                .into_iter()
                .filter(|w| !matches!(w.as_str(), "the" | "one" | "task"))
                .collect();
            let ordinal = ["first", "second", "third"]
                .iter()
                .position(|&ord| reply.len() == 1 && reply[0] == ord);
            let pending_texts: Vec<&str> = pending_ids
                .iter()
                // Keep the positions the person heard, even after a task ends.
                .map(|id| ordered.iter().find(|(oid, _, _)| oid == id).map_or("", |(_, t, _)| t.as_str()))
                .collect();
            let hits = ordinal
                .map(|o| vec![o])
                .unwrap_or_else(|| Destination::matches(&line, &pending_texts));
            let Some(&hit) = (hits.len() == 1).then(|| hits.first()).flatten() else {
                return vec![TaskCmd::Say("Please say the request again.".into())];
            };
            let Some(chosen_id) = pending_ids.get(hit) else {
                return vec![TaskCmd::Say("Please say the request again.".into())];
            };
            let Some(index) = ordered.iter().position(|(id, _, _)| id == chosen_id) else {
                return vec![TaskCmd::Say("Please say the request again.".into())];
            };
            line = pending_line;
            let first = Destination::words(&line)
                .into_iter()
                .find(|w| w != "please")
                .unwrap_or_default();
            target = if first == "stop" { Destination::Stop(index) } else { Destination::More(index) };
        }

        match target {
            Destination::All => self.stop_all(),
            Destination::Stop(n) => {
                let id = ordered[n].0.clone();
                self.stop_one(&id)
            }
            Destination::Which => {
                if self.asking.is_some() {
                    return vec![TaskCmd::Say("Name the task".into())];
                }
                let ids: Vec<String> = ordered.iter().map(|(id, _, _)| id.clone()).collect();
                let labels: Vec<String> = ordered.iter().map(|(id, t, _)| label(id, t)).collect();
                self.choice = Some((line, ids));
                vec![TaskCmd::Say(format!("Which task? {}?", labels.join(" or ")))]
            }
            Destination::More(n) => {
                let (id, _, is_running) = ordered[n].clone();
                if is_running {
                    vec![TaskCmd::More { id, line }]
                } else {
                    if let Some(w) = self.backlog.iter_mut().find(|w| w.id == id) {
                        if w.question.is_some() {
                            w.reply = Some(line);
                            return self.resume();
                        }
                        w.last_text.push_str(". ");
                        w.last_text.push_str(&line);
                    }
                    vec![]
                }
            }
            Destination::Start => self.start_task(&line, spoken),
        }
    }

    // A saved task is never a reply to a question or a continuation of someone else's work.
    pub fn start_due(&mut self, line: &str) -> Option<String> {
        if !self.running.is_empty() || self.asking.is_some() || !self.backlog.is_empty() { return None; }
        let id = self.make_id();
        let mut job = Work::new(id.clone(), line.to_owned(), false);
        job.automatic = true;
        self.running.push(job);
        Some(id)
    }

    fn free_colour(&self) -> usize {
        (0..MAX_RUNNING).find(|&c| self.running.iter().all(|w| w.colour!=c)).unwrap_or(0)
    }

    pub fn start_task(&mut self, line: &str, spoken: bool) -> Vec<TaskCmd> {
        let id = self.make_id();
        let mut job = Work::new(id.clone(), line.to_owned(), spoken);
        if self.running.len() >= MAX_RUNNING || (!self.running.is_empty() && self.running.iter().all(|w| w.cancelled)) {
            self.backlog.push(job);
            return vec![TaskCmd::Say(format!("Queued · {} waiting", self.backlog.len()))];
        }
        let mut out = Vec::new();
        for other in &mut self.running {
            if !other.shared {
                other.shared = true;
                out.push(TaskCmd::Share(other.id.clone()));
            }
        }
        job.colour = self.free_colour();
        job.shared = !self.running.is_empty();
        let shared = job.shared;
        self.running.push(job);
        out.push(TaskCmd::Start { id, line: line.to_owned(), spoken, shared });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_keeps_ids_when_a_task_finishes() {
        let mut t = Tasks::default();
        for line in ["read notes", "read books", "read maps"] { t.start_task(line, false); }
        let ids: Vec<_> = t.running.iter().map(|w| w.id.clone()).collect();
        t.choice = Some(("stop reading".into(), ids.clone()));
        t.on_finished(&ids[0]);
        assert!(matches!(&t.route("maps", false)[..], [TaskCmd::Stop(id)] if id == &ids[2]));
    }

    #[test]
    fn routing_matches_mac_rules() {
        let jobs = ["keep playing snake", "open notes and write a draft"];
        assert_eq!(Destination::route("stop snake", &jobs), Destination::Stop(0));
        assert_eq!(Destination::route("stop notes", &jobs), Destination::Stop(1));
        assert_eq!(Destination::route("stop all", &jobs), Destination::All);
        assert_eq!(Destination::route("faster", &jobs), Destination::More(0));
        assert_eq!(Destination::route("meanwhile open calculator", &jobs), Destination::Start);
        assert_eq!(Destination::route("also check weather", &jobs), Destination::Start);
        assert_eq!(Destination::route("stop it", &jobs), Destination::Which);
        assert_eq!(Destination::route("what time is it in Tokyo?", &jobs[..1]), Destination::Start);
        assert_eq!(Destination::route("What's the weather in Pune", &jobs[..1]), Destination::Start);
        assert_eq!(Destination::route("who invented gravity?", &jobs[..1]), Destination::Start);
        assert_eq!(Destination::route("hey, how far is Goa from Mumbai", &jobs[..1]), Destination::Start);
        assert_eq!(Destination::route("can you tell me what is 18% of 2340", &jobs[..1]), Destination::Start);
        for mine in ["what is the score?", "who is winning", "what move did you play", "how about Tuesday", "what is it doing", "why did you take the Queen", "how about 3 instead", "what does snake mean", "play faster", "what is the cheapest one", "who is this", "where is my cart"] { assert_eq!(Destination::route(mine, &jobs[..1]), Destination::More(0), "{mine}"); }
        assert_eq!(Destination::route("what time is it in Tokyo?", &jobs), Destination::Start);
        assert_eq!(Destination::split("keep scrolling news and keep playing snake"), vec!["keep scrolling news", "keep playing snake"]);
    }

    #[test]
    fn answer_recognizes_yes_no_all_and_rejects_ambiguous() {
        assert_eq!(Answer::of("yes", "Send this message?", false), Some(Answer::Yes { softly: false }));
        assert_eq!(Answer::of("haan ji", "Send this message?", false), Some(Answer::Yes { softly: false }));
        assert_eq!(Answer::of("no thanks", "Send this message?", false), Some(Answer::No));
        assert_eq!(Answer::of("yes to all", "Approve PR?", false), Some(Answer::All));
        assert_eq!(Answer::of("yes no", "Send this message?", false), Some(Answer::Unclear));
        assert_eq!(Answer::of("send it", "Send this message?", false), Some(Answer::Yes { softly: false }));
        assert_eq!(Answer::of("open calculator", "Send this message?", false), None);
    }

    #[test]
    fn split_preserves_non_ascii_text() {
        assert_eq!(Destination::split("keep İ open and keep counting"), ["keep İ open", "keep counting"]);
    }

    #[test]
    fn run_now_keeps_scheduled_text_out_of_answers() {
        let view = include_str!("bar/view.rs");
        let late = view.split_once("self.late_question.clone()").unwrap().1.split_once("self.late_question = None").unwrap().0;
        assert!(late.contains("\"Run now\"") && late.contains("run && self.start_due(text") && !late.contains("submit") && !late.contains("answer"));
        let mut tasks = Tasks::default();
        tasks.route("open notes", false);
        tasks.on_confirm("t001", Confirm { n: 1, question: "Send?".into(), about: String::new() });
        assert!(tasks.start_due("yes").is_none());
        assert!(tasks.asking.is_some());
        tasks.on_finished("t001");
        assert!(tasks.start_due("yes").is_some());
        assert!(tasks.running[0].automatic);
    }

    #[test]
    fn stop_all_preempts_confirmation() {
        let mut tasks = Tasks::default();
        tasks.route("open notes", false);
        tasks.on_confirm("t001", Confirm { n: 1, question: "Send?".into(), about: String::new() });
        assert_eq!(tasks.route("stop all", true), vec![TaskCmd::Stop("t001".into())]);
    }

    #[test]
    fn stop_preempts_confirmation_for_all_tasks() {
        let mut tasks = Tasks::default();
        tasks.route("open notes", false);
        tasks.route("meanwhile open clock", false);
        tasks.on_confirm("t001", Confirm { n: 1, question: "Send?".into(), about: String::new() });
        assert_eq!(tasks.route("stop", true), vec![TaskCmd::Stop("t001".into()), TaskCmd::Stop("t002".into())]);
        assert!(tasks.asking.is_none());
    }

    #[test]
    fn multi_task_shares_lock_routes_questions_and_stops_individually() {
        let mut tasks = Tasks::default();
        let c1 = tasks.route("open notes and write hello", false);
        assert_eq!(c1, vec![TaskCmd::Start { id: "t001".into(), line: "open notes and write hello".into(), spoken: false, shared: false }]);

        // Starting a second task marks the first shared and spawns the second as shared.
        let c2 = tasks.route("meanwhile open calculator", false);
        assert_eq!(c2, vec![
            TaskCmd::Share("t001".into()),
            TaskCmd::Start { id: "t002".into(), line: "meanwhile open calculator".into(), spoken: false, shared: true },
        ]);

        // Both tasks ask a confirmation question; first is shown with its label, second waits.
        tasks.on_acted("t002");
        tasks.on_confirm("t001", Confirm { n: 1, question: "Send draft?".into(), about: "Draft".into() });
        tasks.on_confirm("t002", Confirm { n: 2, question: "Clear history?".into(), about: "Calc".into() });
        let (q, shown) = tasks.display_question().unwrap();
        assert_eq!(q.owner, "t001");
        assert!(shown.contains("open notes and") && shown.contains("Send draft?"));

        // Answering goes to t001 and promotes t002's question.
        let ans = tasks.route("yes", true);
        assert_eq!(ans, vec![TaskCmd::Answer { id: "t001".into(), n: 1, answer: Answer::Yes { softly: false } }]);
        assert_eq!(Answer::Yes { softly: false }.wire(1).as_deref(), Some("\u{1}yes 1"));
        assert_eq!(Answer::All.wire(2).as_deref(), Some("\u{1}yes 2 all"));
        assert_eq!(Answer::No.wire(3).as_deref(), Some("\u{1}no 3"));
        assert_eq!(tasks.asking.as_ref().unwrap().owner, "t002");

        // Settling clears the question without needing another answer.
        tasks.on_settled("t002", 2);
        assert!(tasks.asking.is_none());

        // Stopping t002 stops only t002.
        let stop2 = tasks.stop_one("t002");
        assert_eq!(stop2, vec![TaskCmd::Stop("t002".into())]);
        assert_eq!(tasks.active_count(), 1);

        // Backlog queues 4th task and resumes when one finishes.
        tasks.route("meanwhile open calendar", false);
        assert_eq!(tasks.running.len(), 3);
        let q4 = tasks.route("meanwhile open clock", false);
        assert_eq!(q4, vec![TaskCmd::Say("Queued · 1 waiting".into())]);
        let resumed = tasks.on_finished("t002");
        assert!(resumed.iter().any(|c| matches!(c, TaskCmd::Start { line, shared: true, .. } if line == "meanwhile open clock")));
    }

    #[test]
    fn private_task_label_hides_words() {
        assert_eq!(label("abc123", "open incognito window"), "Private task");
        assert_eq!(label("abc123", "12345"), "Task abc");
    }

    #[test]
    fn background_tasks_get_own_processes_cap_at_three_and_never_hijack_foreground() {
        for other in ["Play lofi music in the background", "Can you blur the people in the background", "remove the tree in the background"] {
            assert!(!is_background_text(other), "{other}");
        }
        for said in ["Open an article about black holes in the background", "please open example.org in a background tab"] { assert!(opens_behind(said) && !is_background_text(said), "{said}"); }
        for other in ["open three shops and compare laptops in the background", "compare laptops in the background", "open example.org"] {
            assert!(!opens_behind(other), "{other}");
        }
        let mut tasks = Tasks::default();
        // 4 background requests: first 3 start immediately, 4th waits in line.
        let c1 = tasks.route("Compare these three laptops in the background", false);
        assert!(matches!(c1.as_slice(), [TaskCmd::Start { id, .. }] if id == "t001"));
        let c2 = tasks.route("Check train times in the background", false);
        assert!(c2.iter().any(|c| matches!(c, TaskCmd::Start { id, shared: true, .. } if id == "t002")));
        let c3 = tasks.route("Find hotel prices in the background", false);
        assert!(c3.iter().any(|c| matches!(c, TaskCmd::Start { id, shared: true, .. } if id == "t003")));
        assert_eq!(tasks.running.len(), 3);
        let c4 = tasks.route("Research solar panels in the background", false);
        assert_eq!(c4, vec![TaskCmd::Say("Queued · 1 waiting".into())]);
        assert_eq!(tasks.backlog.len(), 1);

        // Finishing one starts the waiting 4th task.
        let resumed = tasks.on_finished("t001");
        assert!(resumed.iter().any(|c| matches!(c, TaskCmd::Start { line, .. } if line == "Research solar panels in the background")));
        assert_eq!(tasks.running.len(), 3);
        assert!(tasks.backlog.is_empty());

        // Foreground request while 1 background task is running starts a new task, not More(0).
        let mut single = Tasks::default();
        single.route("Compare these three laptops in the background", false);
        let fg = single.route("Open Calculator", false);
        assert!(fg.iter().any(|c| matches!(c, TaskCmd::Start { line, .. } if line == "Open Calculator")));
    }
}
