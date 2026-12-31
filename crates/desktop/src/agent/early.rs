//! Parts of a request that code can do with certainty, so the model never waits on them.
//!
//! "can you open chrome and open example.com and buy something under 300" becomes two
//! certain actions (open Chrome, open example.com in it) and the rest, "buy something
//! under 300", for the model. Only the leading clauses are taken, in order, and only shapes with one
//! meaning: an app installed under that name, a website everybody knows by that name or its address,
//! or a fixed shortcut. "In Slack write …" and "… from my Amazon cart" name their place just as
//! plainly. The first clause that is not certain, and everything after it, goes to the model
//! unchanged. What a clause opens, and how that may be said, is in `opening`.
use super::opening::{self, Here, Names};
use crate::net::navigation;

#[derive(Debug, PartialEq, Clone)]
pub enum Certain {
    /// An installed app, as the person named it.
    App(String),
    /// A website, opened in `browser` when an earlier clause opened one.
    Site { host: String, browser: Option<String> },
    /// A fixed shortcut such as "new tab", in the person's words.
    Keys(String),
}

impl Certain {
    pub fn describe(&self) -> String {
        match self {
            Certain::App(a) => format!("opened {a}"),
            Certain::Site { host, .. } => format!("opened {host}"),
            Certain::Keys(said) => said.clone(),
        }
    }
}

#[derive(Debug, PartialEq, Default, Clone)]
pub struct Split {
    pub done: Vec<Certain>,
    /// What is left for the model, in the person's words. Empty when code did it all.
    pub rest: String,
}

const FILLERS: [&str; 16] = [
    "hey openfall ", "openfall ", "ok ", "okay ", "so ", "can you ", "could you ", "would you ",
    "will you ", "please ", "i want to ", "i want you to ", "let's ", "lets ", "go ahead and ", "just ",
];
const SEPARATORS: [&str; 6] = [" and then ", ", and ", " then ", " and ", ", ", "; "];

pub(crate) fn trim_fillers(s: &str) -> &str {
    let mut s = s.trim().trim_start_matches(|c: char| c == ',' || c.is_whitespace());
    loop {
        let lower = s.to_ascii_lowercase();
        // Speech is often written down as "Okay, open …".
        match FILLERS.iter().map(|f| f.trim_end()).find(|f| lower.strip_prefix(*f).is_some_and(|r| r.starts_with([' ', ',']))) {
            Some(f) => s = s[f.len()..].trim_start_matches([',', ' ']),
            None => break,
        }
    }
    let lower = s.to_ascii_lowercase();
    let s = [" please", " for me"].iter().find_map(|t| lower.strip_suffix(t).map(|k| &s[..k.len()])).unwrap_or(s);
    s.trim().trim_end_matches(['.', '!', '?', ',']).trim()
}

/// The clause up to the next separator, and where the text after it starts.
pub(super) fn next_clause(s: &str) -> (&str, usize, bool) {
    let lower = s.to_ascii_lowercase();
    let hit = SEPARATORS.iter().filter_map(|sep| lower.find(sep).map(|i| (i, sep.len()))).min_by_key(|&(i, len)| (i, usize::MAX - len));
    match hit {
        Some((i, len)) => (&s[..i], i + len, false),
        None => (s, s.len(), true),
    }
}

/// Where the first clause of an unfinished sentence ends, when it can be begun before the rest is
/// said: it only opens something, or looks for something where that is already open (`placed`), and
/// what follows is another thing to do.
pub fn leads(rest: &str, placed: bool) -> Option<usize> {
    let (clause, next, last) = next_clause(rest);
    let words = |s: &str| s.to_ascii_lowercase().split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'').to_string()).collect::<Vec<_>>();
    let light = opening::front(clause);
    let (first, then) = (words(light), words(rest.get(next..)?));
    // "Show me the news" may be answered without opening anything.
    let opens = opening::verb(light).is_some_and(|(_, sure)| sure || matches!(first[0].as_str(), "visit" | "go" | "navigate" | "head"));
    let looks = placed && matches!(first.first()?.as_str(), "search" | "find" | "look");
    let odd = first.iter().any(|w| matches!(w.as_str(), "not" | "don't" | "dont" | "never" | "if" | "when" | "whether" | "this" | "that" | "it" | "them" | "these" | "those"));
    // The last word may not be all there yet.
    let goes_on = then.len() > 1 && super::guard::DO.contains(&then[0].as_str());
    (!last && (opens || looks) && !odd && first.len() > 2 && goes_on).then_some(clause.len())
}

/// The installed app that a clause opens: "open chrome", "switch to the app Notes".
pub fn app(clause: &str, installed: &dyn Fn(&str) -> bool) -> Option<String> {
    let lower = clause.to_ascii_lowercase();
    // "Go to slack" is the app where there is one; "go to settings" may be a page of this one.
    let goes = navigation::parse(clause).is_some_and(|site| site.inferred);
    ["open the app ", "open app ", "open ", "launch ", "start ", "switch to ", "go to "].iter()
        .filter(|verb| lower.starts_with(**verb) && (goes || **verb != "go to "))
        .map(|verb| clause[verb.len()..].trim().trim_matches(['"', '“', '”']))
        .find(|name| !name.contains(['.', '/', ':', '"']) && !name.to_ascii_lowercase().contains(" and ")
            && (1..=5).contains(&name.split_whitespace().count()) && installed(name))
        .map(str::to_string)
}

/// App names that are everyday words as well: "in messages" may be a part of the window in front.
/// "In the Messages app" is not.
pub(super) const PLAIN: &[&str] = &["settings", "preferences", "messages", "mail", "music", "photos", "camera", "notes", "calendar", "contacts", "reminders", "home", "news", "books",
    "maps", "files", "preview", "weather", "clock", "stocks", "podcasts", "tv", "shortcuts", "tips", "console", "terminal", "term", "dictionary", "calculator", "calc", "code", "numbers", "pages",
    "teams", "word", "people", "store", "games", "chess", "stickies", "drafts", "things", "signal", "linear", "craft", "arc", "bear", "line", "paint", "passwords", "voice memos", "journal", "phone"];

/// "In Slack write …", "using the Notes app, add …": the app all the rest is to be done in, and
/// where that rest starts. It starts with a word that asks for something: "in Slack threads
/// people say …" does not.
fn place(text: &str, installed: &dyn Fn(&str) -> bool) -> Option<(String, usize)> {
    const ASK: &[&str] = &["tell", "message", "text", "dm", "ping", "show", "read", "check", "draft", "compose", "react", "mute", "pin", "ask", "list", "count", "summarize", "summarise",
        "translate", "run", "update", "edit", "insert", "see", "get", "give", "note", "record", "zoom", "rotate", "crop", "export", "import", "print", "format", "bold", "undo", "redo", "replace"];
    let s = opening::front(text);
    let rest = &s[["in ", "on ", "using ", "inside "].iter().find(|w| s.get(..w.len()).is_some_and(|h| h.eq_ignore_ascii_case(w)))?.len()..];
    // Each word with where it ends.
    let words: Vec<(&str, usize)> = rest.split(' ').scan(0, |at, w| { *at += w.len() + 1; Some((w, *at)) }).take(7).collect();
    let bare = |w: &str| w.trim_matches([',', ':', '"', '“', '”']).to_ascii_lowercase();
    let from = usize::from(words.first().is_some_and(|w| matches!(bare(w.0).as_str(), "the" | "my")));
    (1..=3).rev().find_map(|n| {
        let name = words.get(from..from + n)?;
        // A comma ends the name.
        if name[..n - 1].iter().any(|w| w.0.ends_with([',', ':'])) { return None; }
        let name = name.iter().map(|w| w.0).collect::<Vec<_>>().join(" ").trim_matches([',', ':', '"', '“', '”']).to_string();
        let said = words.get(from + n).is_some_and(|w| matches!(bare(w.0).as_str(), "app" | "application"));
        let end = words.get(from + n - usize::from(!said))?.1;
        let after = trim_fillers(rest.get(end..)?);
        let first = after.split(' ').next().map(bare)?;
        ((said || !PLAIN.contains(&name.to_ascii_lowercase().as_str())) && !name.contains(['.', '/']) && (super::guard::DO.contains(&first.as_str()) || ASK.contains(&first.as_str())) && installed(&name))
            .then(|| (name, after.as_ptr() as usize - text.as_ptr() as usize))
    })
}

/// Words that ask for something, besides those of `guard::DO`.
pub(super) const LOOK: &[&str] = &["show", "check", "read", "browse", "get", "take", "watch", "listen", "stream", "see", "what", "what's", "whats", "which", "compare", "track", "cancel", "return", "reorder", "rent",
    "follow", "subscribe", "like", "list", "count", "summarize", "summarise", "shop", "explore"];

/// "Take the pen out of my Amazon cart", "play jazz on YouTube", "search Amazon for a pen": the
/// site, or the app of that name, that a request is to be done on first. All of it is still to do
/// there. The words up to the name decide, so the rest of a sentence changes nothing: it must ask
/// for something, and not for something else before that. A message may only mention a site, and
/// "find this on Amazon" needs the screen as it is now.
fn site(text: &str, whole: bool, browser: Option<&str>, names: &dyn Names) -> Option<Certain> {
    const WRITES: &[&str] = &["tell", "message", "messages", "send", "write", "type", "email", "emails", "mail", "mails", "reply", "say", "saying", "says", "text", "texts", "post", "posts", "note", "notes", "remind", "remember",
        "translate", "ask", "draft", "comment", "comments", "call", "copy", "paste", "invite", "schedule", "notification", "notifications", "newsletter", "newsletters", "letter", "file", "files", "pdf", "tab", "app"];
    const HERE: &[&str] = &["this", "these", "those", "here", "it", "them", "that", "same", "selected", "highlighted", "current", "screen", "then", "about"];
    const AFTER: &[&str] = &["for", "and", "then", "under", "below", "over", "above", "with", "without", "that", "which", "please", "now", "but", "between", "within", "near", "again", "by", "or", "instead"];
    const OWN: &[&str] = &["cart", "basket", "bag", "wishlist", "order", "orders", "account", "inbox", "feed", "playlist", "playlists", "history", "profile", "library", "watchlist", "subscription", "subscriptions",
        "notifications", "page", "channel", "bookings", "trips", "address", "addresses", "list"];
    let plain = text.replace(['“', '”'], "\"").to_lowercase().replace(" dot ", ".");
    let own = plain.split('"').step_by(2).collect::<Vec<_>>().join(" ");
    // Each word, and whether a mark ends the phrase there.
    let w: Vec<(&str, bool)> = own.split_whitespace().map(|t| (t.trim_matches(|c: char| !c.is_alphanumeric()), t.ends_with([',', '.', ';', ':', '?', '!']))).filter(|w| !w.0.is_empty()).collect();
    let word = |i: usize| w.get(i).map_or("", |w| w.0);
    let joined = |i: usize, n: usize| (i + n <= w.len()).then(|| (i..i + n).map(word).collect::<Vec<_>>().join(" "));
    let asks = |w: &str| super::guard::DO.contains(&w) || LOOK.contains(&w);
    // The first name, the longest one there: "uber eats" is not "uber".
    let (at, n, name, host, spelled) = (0..w.len()).find_map(|i| {
        if word(i).contains('.') {
            let site = navigation::parse(&format!("open {}", word(i))).filter(|s| !s.inferred && !s.remainder && [".com", ".org", ".net", ".in", ".co", ".uk", ".de", ".fr", ".tv", ".gov", ".edu"].iter().any(|e| s.host.ends_with(e)))?;
            return Some((i, 1, site.host.clone(), site.host, true));
        }
        (1..=3).rev().find_map(|n| { let name = joined(i, n)?; navigation::known(&name).map(|host| (i, n, name, host, false)) })
    })?;
    // What may come between the preposition and the name.
    let mine = at > 0 && word(at - 1) == "my";
    let last = at - usize::from(mine);
    let (one, two) = (last.checked_sub(1).map_or("", word), last.checked_sub(2).map_or("", word));
    let mut next = at + n;
    let mut over = w[next - 1].1;
    if !over && matches!(word(next), "app" | "website" | "site") { over = w[next].1; next += 1; }
    // "On Amazon in Chrome": a browser that is named at the end counts just as much.
    let said = (next..w.len()).filter(|&i| matches!(word(i), "in" | "using")).find_map(|i| (1..=2).rev().find_map(|n| joined(i + 1, n).filter(|b| names.browser(b))));
    // "On example.com what is the …": the place comes first, and then what is wanted there.
    let begins = last == 1 && matches!(one, "on" | "in") && (asks(word(next)) || matches!(word(next), "what" | "what's" | "whats" | "who" | "which" | "how" | "when" | "where"));
    let ends = if next >= w.len() { whole } else { begins || over || AFTER.contains(&word(next)) || matches!(word(next), "in" | "using") && (whole || w.len() > next + 2) };
    let first = if last == 1 && matches!(one, "on" | "in" | "from") { word(next) } else { word(0) };
    let a_noun = |i: usize| i > 0 && matches!(word(i - 1), "a" | "an" | "the" | "my" | "first" | "last" | "latest" | "newest" | "next" | "top" | "new" | "recent");
    let elsewhere = (0..last).any(|i| HERE.contains(&word(i)) || WRITES.contains(&word(i)) && (one == "from" || !a_noun(i))
        || i > 0 && asks(word(i)) && (w[i - 1].1 || matches!(word(i - 1), "and" | "to")));
    // "The error" is one that is on the screen; "the cheapest pen" is not there yet.
    let one_of_these = last >= 3 && word(last - 3) == "the" && one != "from";
    let place = matches!(one, "on" | "in" | "using" | "via") && !one_of_these
        || one == "from" && ["order", "buy", "get", "take", "remove", "book", "add", "reorder", "cancel", "return", "play", "stream", "rent", "delete"].contains(&first);
    let looks = two.is_empty() && matches!(one, "search" | "check" | "browse");
    let own = OWN.contains(&word(next)) && (mine || matches!(word(next), "cart" | "basket" | "wishlist"));
    if !(asks(first) || begins) || elsewhere || !(ends && (place || looks) || own) { return None; }
    let browser = said.or_else(|| browser.map(str::to_string));
    let app = name.strip_prefix("the ").unwrap_or(&name);
    if browser.is_none() && !spelled && names.app(app) { return Some(Certain::App(app.to_string())); }
    Some(Certain::Site { host: if spelled { host } else { navigation::nearest(&host) }, browser })
}

/// One clause, if code alone can do it without guessing, and how surely it opens something. `list`:
/// that of the clause before it, whose verb may count for this one as well: "open Notes and Calculator".
fn certain(clause: &str, list: Option<bool>, here: &Here) -> Option<(Certain, Option<bool>)> {
    if let Some((step, sure)) = opening::opens(clause, here) { return Some((step, Some(sure))); }
    if let Some(step) = list.and_then(|sure| opening::named(clause, sure, here)) { return Some((step, list)); }
    let clause = trim_fillers(clause);
    let keys = super::local(clause)?;
    keys.iter().all(|k| k.starts_with("key ") || k.starts_with("scroll ")).then(|| (Certain::Keys(clause.to_string()), None))
}

/// The one thing that is named and nothing else: "YouTube", "calculator, please". It asks to be
/// opened when it is all that was said. "Zoom" is also a command of every window.
pub fn alone(text: &str, names: &dyn Names) -> Option<Certain> {
    let (mut at, mut name) = (0, None);
    while at < text.len() {
        let (clause, used, _) = next_clause(&text[at..]);
        at += used;
        if opening::courtesy(clause) { continue; }
        if name.replace(clause).is_some() { return None; }
    }
    let name = name.filter(|n| !opening::ends_with(n, "zoom"))?;
    // "Hey Calendar", "good notes": that is said to somebody, or of something.
    let low = text.trim().to_lowercase();
    if ["hey ", "hi ", "hello ", "ok ", "okay ", "good ", "nice ", "great "].iter().filter_map(|w| low.strip_prefix(w)).any(|rest| !rest.is_empty() && opening::front(rest) == rest) { return None; }
    opening::named(name, false, &Here { names, browser: None })
}

/// Is this to be done with what was in front before something else was opened?
fn of_before(clause: &str) -> bool {
    let low = opening::front(clause).to_lowercase();
    let w: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    matches!(w.first(), Some(&("close" | "quit" | "exit" | "copy" | "cut" | "save" | "undo" | "redo" | "reload" | "refresh" | "minimize" | "minimise" | "hide" | "delete" | "bookmark" | "duplicate" | "select"))) && w[1..].iter().any(|w| matches!(*w, "this" | "that" | "these" | "those"))
}
/// Is what comes after a step nothing at all, or something else to do?
fn goes_on(rest: &str, here: &Here) -> bool {
    if opening::courtesy(rest) { return true; }
    let low = rest.to_lowercase();
    if low.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "first" | "wait" | "actually" | "instead" | "before" | "unless")) { return false; }
    let mut at = 0;
    while at < rest.len() {
        let (clause, used, _) = next_clause(&rest[at..]);
        at += used;
        if opening::courtesy(clause) { continue; }
        // "No" is politeness to nobody.
        let front = opening::front(trim_fillers(clause)).to_lowercase();
        let first = front.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
        return super::guard::DO.contains(&first) || LOOK.contains(&first) || matches!(first, "mute" | "unmute" | "quit" | "tell" | "remind" | "reload" | "refresh") || certain(clause, None, here).is_some();
    }
    true
}

/// Take the certain leading clauses. With `whole` false the text is still being spoken:
/// the last clause may be unfinished ("open swig…"), so it is never taken.
pub fn split(text: &str, whole: bool, names: &dyn Names) -> Split {
    let show = super::guard::show_only(text);
    if show || super::guard::wants_preview(text) || whole && super::guard::gathers(text) || !whole && text.to_lowercase().contains("show me ") {
        return Split { done: vec![], rest: text.trim().to_string() };
    }
    // Speech so far ends at a word: "open chrome and" has said its separator already.
    let padded;
    let text = if whole { text } else { padded = format!("{} ", text.trim_end()); padded.as_str() };
    let mut out = Split::default();
    let mut browser: Option<String> = None;
    // Done up to `at`, and looked at up to `seen`: "Hey," is neither done nor left to do.
    let (mut at, mut seen) = (0, 0);
    if let Some((name, from)) = place(text, &|n| names.app(n)) {
        browser = Some(name.clone()).filter(|n| names.browser(n));
        out.done.push(Certain::App(name));
        (at, seen) = (from, from);
    }
    let mut list = None;
    // Something that was not in front when they began to speak is there now.
    let mut opened = false;
    while seen < text.len() {
        let (clause, used, last) = next_clause(&text[seen..]);
        if last && !whole {
            break;
        }
        // "Open YouTube and close this tab": this one is the tab they had before.
        if opened && of_before(clause) { return Split { done: vec![], rest: text.trim().to_string() }; }
        seen += used;
        if opening::courtesy(clause) { continue; }
        let Some((step, sure)) = certain(clause, list, &Here { names, browser: browser.as_deref() }) else { break };
        // "Close this tab, but save it first", "cut this, no, copy it": what follows may change it.
        if matches!(step, Certain::Keys(_)) && !goes_on(&text[seen..], &Here { names, browser: browser.as_deref() }) { break; }
        opened |= matches!(step, Certain::App(_) | Certain::Site { .. });
        if let Certain::App(a) = &step { if names.browser(a) { browser = Some(a.clone()); } }
        // On a page an everyday word is more likely a part of it: "open Gmail and calendar".
        list = sure.map(|sure| sure && !matches!(step, Certain::Site { .. }));
        out.done.push(step);
        at = seen;
    }
    let left = &text[at.min(text.len())..];
    // "…, please. Thank you" asks for nothing more.
    if !out.done.is_empty() && opening::courtesy(left) { return out; }
    out.rest = trim_fillers(left).to_string();
    if !out.rest.is_empty() && out.done.iter().all(|c| matches!(c, Certain::App(a) if names.browser(a))) {
        out.done.extend(site(opening::front(&out.rest), whole, browser.as_deref(), names));
    }
    out
}

/// Speech cut off after a joining word ("open notes and") asks for nothing more. The word is
/// dropped only when code can do all that is left, so text to type is never shortened.
pub fn tidy<'a>(text: &'a str, names: &dyn Names) -> &'a str {
    let mut cut = text.trim();
    loop {
        let bare = cut.trim_end_matches(|c: char| c.is_whitespace() || ",.;".contains(c));
        let lower = bare.to_ascii_lowercase();
        match [" and", " then", " also"].iter().find(|w| lower.ends_with(*w)) {
            Some(w) => cut = &bare[..bare.len() - w.len()],
            None => break,
        }
    }
    if cut.len() == text.trim().len() { return text; }
    let s = split(cut, true, names);
    if !s.done.is_empty() && s.rest.is_empty() { cut } else { text }
}

/// The end of the sentence may still say which window a site belongs in.
pub fn early_ok(c: &Certain) -> bool {
    matches!(c, Certain::App(_) | Certain::Site { .. })
}

/// A second foreground launch steals the first window. A browser and its address are one destination.
pub(crate) fn first_destination(done: &[Certain], step: &Certain, front: Option<&str>) -> bool {
    match (done, step) {
        ([], Certain::App(a)) => !front.is_some_and(|f| opening::called(f) == opening::called(a)),
        ([], Certain::Site { .. }) => true,
        ([Certain::App(a)], Certain::Site { browser: Some(b), .. }) => opening::called(a) == opening::called(b),
        _ => false,
    }
}

/// Known installed apps or sites named in `words` in order, without any single-language verb list.
/// The last word may still be unfinished ("google" of "google docs"), so a name counts only once
/// another word has begun.
pub fn mentions(words: &str, names: &dyn Names) -> Vec<Certain> {
    let tokens: Vec<String> = words.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '.').to_string())
        .filter(|w| !w.is_empty())
        .collect();
    if tokens.len() < 2 { return vec![]; }
    let mut out: Vec<Certain> = Vec::new();
    let mut at = 0;
    while at < tokens.len() - 1 {
        let max_len = 4.min(tokens.len() - 1 - at);
        let mut step = 1;
        for len in (1..=max_len).rev() {
            let cand = tokens[at..at + len].join(" ");
            let found = if cand.chars().count() > 2 && !cand.contains('.') && names.app(&cand) {
                Some(Certain::App(cand))
            } else if cand.chars().count() > 2 {
                navigation::known(&cand).map(|host| Certain::Site { host: navigation::nearest(&host), browser: None })
            } else {
                None
            };
            if let Some(m) = found {
                if !out.iter().any(|x| same(x, &m)) { out.push(m); }
                step = len;
                break;
            }
        }
        at += step;
    }
    out
}

/// Asks the model (no picture, at most 2 per sentence) whether a mentioned app/site should open now,
/// covering languages and phrasings where code has no verb list.
#[derive(Default)]
pub struct EarlyAsk {
    asked: Vec<Certain>,
    questions: usize,
}

impl EarlyAsk {
    pub const MOST_QUESTIONS: usize = 2;
    pub const INSTRUCTIONS: &'static str = "\
The person is speaking a request to their computer assistant. Answer only \"yes\" or \"no\": \
should the assistant open the named app or site right now as the first step? \
Answer \"no\" if it is only mentioned, negated, wanted later, or not the first thing to open.";

    pub(crate) fn next_question(
        &mut self,
        partial: &str,
        names: &dyn Names,
        done: &[Certain],
        front: Option<&str>,
    ) -> Option<(Certain, String)> {
        let trimmed = partial.trim();
        if trimmed.split_whitespace().count() < 3 { return None; }
        if super::guard::asks(trimmed) || super::guard::asks(trim_fillers(trimmed)) { return None; }
        for m in mentions(trimmed, names) {
            if self.questions >= Self::MOST_QUESTIONS { break; }
            if !first_destination(done, &m, front) || self.asked.iter().any(|x| same(x, &m)) { continue; }
            self.asked.push(m.clone());
            self.questions += 1;
            let name = match &m {
                Certain::App(a) => a.as_str(),
                Certain::Site { host, .. } => host.as_str(),
                Certain::Keys(_) => continue,
            };
            let q = format!("Target: {name}\nThey said so far: \"{}…\"", trimmed.chars().take(400).collect::<String>());
            return Some((m, q));
        }
        None
    }

    #[cfg(test)]
    pub fn hear(
        &mut self,
        partial: &str,
        names: &dyn Names,
        done: &[Certain],
        front: Option<&str>,
        ask: &mut dyn FnMut(&str) -> Option<bool>,
    ) -> Option<Certain> {
        while let Some((m, q)) = self.next_question(partial, names, done, front) {
            if ask(&q) == Some(true) { return Some(m); }
        }
        None
    }
}

#[test]
fn speech_prepares_only_the_first_destination() {
    let app = Certain::App("Birch".into());
    let site = Certain::Site { host: "tree.example".into(), browser: Some("Birch".into()) };
    assert!(first_destination(&[], &app, None));
    assert!(!first_destination(&[], &app, Some("birch")));
    assert!(!first_destination(std::slice::from_ref(&app), &app, None));
    assert!(first_destination(&[app], &site, None));
    assert!(!first_destination(&[site.clone()], &site, None));
}

#[test]
fn mentions_work_across_languages_and_cap_questions() {
    struct Apps;
    impl Names for Apps {
        fn app(&self, n: &str) -> bool { matches!(n.to_lowercase().as_str(), "notes" | "calendar" | "terminal" | "chrome") }
    }
    // Last word alone does not trigger; once another word follows, it is found without English verbs.
    assert!(mentions("Notes", &Apps).is_empty());
    assert_eq!(mentions("Notes खोलो और", &Apps), [Certain::App("Notes".into())]);
    assert_eq!(mentions("abre Notes y escribe", &Apps), [Certain::App("Notes".into())]);

    let mut asker = EarlyAsk::default();
    let mut calls = 0;
    // Already in front is skipped with zero model calls.
    assert_eq!(asker.hear("abre Notes y escribe", &Apps, &[], Some("Notes"), &mut |_| { calls += 1; Some(true) }), None);
    assert_eq!(calls, 0);
    // Caps at 3 questions per sentence.
    assert_eq!(asker.hear("Notes Calendar Terminal Chrome more", &Apps, &[], None, &mut |_| { calls += 1; Some(false) }), None);
    assert_eq!(calls, EarlyAsk::MOST_QUESTIONS);
}

pub(crate) fn place_words(text: &str) -> bool {
    crate::engine::session::place::private_words(text) || text.split(|c: char| !c.is_alphanumeric())
        .any(|w| matches!(w.to_ascii_lowercase().as_str(), "window" | "tab" | "profile"))
}

pub(crate) fn site_ready(text: &str, placed: bool) -> bool {
    if placed || place_words(text) { return false; }
    let low = text.to_lowercase();
    let clause = opening::front(trim_fillers(&low));
    let mut words = clause.split_whitespace();
    if !words.any(|w| matches!(w,"open" | "visit" | "launch" | "navigate" | "go" | "head" | "show")) {
        return !next_clause(&low).2;
    }
    let mut rest = words.peekable();
    if rest.peek() == Some(&"to") { rest.next(); }
    if rest.next().is_none() { return false; }
    while let Some(word) = rest.next() {
        if matches!(word,"in" | "on" | "with" | "using" | "inside") {
            let browser = rest.clone().take_while(|w| !matches!(*w, "and" | "then")).collect::<Vec<_>>().join(" ");
            if !crate::platform::is_browser(&browser) && !crate::platform::the_browser(&browser) { return false; }
        }
        if matches!(word, "and" | "then") || super::guard::DO.contains(&word) { return true; }
    }
    false
}

/// Are these the same step? How a name is written makes no other app of it.
pub fn same(a: &Certain, b: &Certain) -> bool {
    match (a, b) { (Certain::App(a), Certain::App(b)) => opening::called(a) == opening::called(b), _ => a == b }
}
/// Does the whole sentence still mean this step, though it says it in another way? "Can you open up
/// Chess and play" does; "open chess dot com" and "open Chess Club" are something else.
pub fn still(text: &str, step: &Certain) -> bool {
    match step {
        Certain::App(name) => {
            let mut rest = text;
            while !rest.is_empty() {
                let (clause, used, _) = next_clause(rest);
                if opening::ends_with(clause, name) { return true; }
                rest = &rest[used..];
            }
            false
        }
        Certain::Site { host, .. } => navigation::mentioned(text, host),
        Certain::Keys(_) => true,
    }
}

/// The request the model sees once some of it is done.
pub fn remaining(split: &Split) -> String {
    if split.done.is_empty() {
        return split.rest.clone();
    }
    let done: Vec<String> = split.done.iter().map(Certain::describe).collect();
    format!("{}\n(Already done: {}. Do only the rest.)", split.rest, done.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps(n: &str) -> bool {
        matches!(n.to_ascii_lowercase().as_str(), "chrome" | "notes" | "safari" | "textedit")
    }
    fn browsers(n: &str) -> bool {
        matches!(n.to_ascii_lowercase().as_str(), "chrome" | "safari")
    }
    struct Mine;
    impl Names for Mine { fn app(&self, name: &str) -> bool { apps(name) } fn browser(&self, name: &str) -> bool { browsers(name) } }
    struct Spotify;
    impl Names for Spotify { fn app(&self, name: &str) -> bool { name == "spotify" } }
    fn run(t: &str) -> Split {
        split(t, true, &Mine)
    }

    #[test]
    fn takes_only_certain_leading_clauses() {
        let s = run("can you open chrome and open swiggy and order any food under 300");
        assert_eq!(s.done, [Certain::App("chrome".into()), Certain::Site { host: "swiggy.com".into(), browser: Some("chrome".into()) }]);
        assert_eq!(s.rest, "order any food under 300");
        assert!(remaining(&s).starts_with("order any food under 300\n(Already done: opened chrome; opened swiggy.com."));

        let s = run("Open Swiggy, order any food under 300 please");
        assert_eq!(s.done, [Certain::Site { host: "swiggy.com".into(), browser: None }]);
        assert_eq!(s.rest, "order any food under 300");

        let s = run("open notes then new note");
        assert_eq!(s.done, [Certain::App("notes".into())]);
        assert_eq!(s.rest, "new note");
    }

    #[test]
    fn what_opens_something_begins_before_the_sentence_is_over() {
        for (t, placed, to) in [("open a drawing app on web and draw something", false, "open a drawing app on web"), ("search for jazz and play the first", true, "search for jazz"), ("go to a news site then find the weather", false, "go to a news site")] {
            assert_eq!(leads(t, placed).map(|n| &t[..n]), Some(to));
        }
        for t in ["open a drawing app on web and draw", "open a drawing app and a browser too", "search for jazz and play the first", "write to Sam and send it now", "open the file if it exists and print it", "open it and close the other", "open a drawing app on web"] {
            assert_eq!(leads(t, false), None, "{t}");
        }
    }
    #[test]
    fn what_was_begun_too_early_is_known() {
        let (app, site) = (|n: &str| Certain::App(n.into()), |h: &str| Certain::Site { host: h.into(), browser: None });
        for t in ["Open Chess.", "can you open up chess and play with the bot", "Open the Chess app, please", "open safari and open chess"] { assert!(still(t, &app("chess")), "{t}"); }
        for t in ["open chess.com", "Open chess dot com and play", "open chess club website", "play chess against a bot", "never mind"] { assert!(!still(t, &app("Chess")), "{t}"); }
        assert!(still("open amazon and find a pen", &site("amazon.com")) && !still("open flipkart and find a pen", &site("amazon.com")));
        assert!(same(&app("Notes"), &app("notes")) && !same(&app("notes"), &app("chess")) && !same(&site("a.com"), &app("a")));
    }
    #[test]
    fn all_certain_needs_no_model() {
        let s = run("open chrome and go to github.com");
        assert_eq!(s.done.len(), 2);
        assert!(s.rest.is_empty());
    }

    #[test]
    fn a_dangling_and_is_not_a_task() {
        for t in ["open amazon and", "open amazon, and then", "Open amazon and."] {
            assert!(run(tidy(t, &Mine)).rest.is_empty(), "{t}");
        }
        for t in ["type salt and", "open amazon and find a pen", "open amazon", "find a pen and"] {
            assert_eq!(tidy(t, &Mine), t);
        }
    }

    #[test]
    fn slow_speech_opens_the_site_first() {
        for t in ["open board.example and play", "open board.example then play", "open board.example play"] {
            let s = split(t,false,&Mine);
            assert!(site_ready(t,false), "{t}");
            if t.contains(" and ") { assert!(s.done.iter().any(|c| matches!(c, Certain::Site { .. }) && early_ok(c))); }
        }
        for t in ["open board.example", "open board.example in a private window", "open a private window and go to board.example", "open board.example and play there in incognito"] {
            assert!(!site_ready(t,false));
        }
        assert!(!site_ready("open board.example and play",true));
        assert!(site_ready("open youtube in chrome and play",false));
        for t in ["can you open board.example", "can you open board.example in", "can you open board.example and play in incognito"] {
            assert!(!site_ready(t,false));
        }
        let s = split("Open Amazon and", false, &Mine);
        assert_eq!(s.done.len(), 1);
        let whole = run("Open Amazon and order something for my Raspberry Pi for AI development");
        assert_eq!(whole.done, s.done);
        assert_eq!(whole.rest, "order something for my Raspberry Pi for AI development");
    }

    #[test]
    fn never_guesses() {
        // Not first: everything stays with the model, in order.
        for t in ["order food and open swiggy", "type \"open chrome\" in notes", "find the cart", "write a haiku"] {
            let s = run(t);
            assert!(s.done.is_empty(), "{t}");
        }
        // After a site, a one-word "open X" is part of the page.
        let s = run("open swiggy and open cart");
        assert_eq!(s.done.len(), 1);
        assert_eq!(s.rest, "open cart");
        // Numbers need labels on screen first; the model decides.
        assert!(run("open notes and click 3").rest == "click 3");
    }

    #[test]
    fn an_app_that_is_named_as_the_place_opens_first() {
        for (said, app, rest) in [
            ("in TextEdit write \"a and b\" but do not save it", "TextEdit", "write \"a and b\" but do not save it"),
            ("Please, in textedit, please type hello", "textedit", "type hello"),
            ("Hey Openfall, using the Notes app add milk to my list", "Notes", "add milk to my list"),
            ("Okay, on my textedit can you open the last file", "textedit", "open the last file"),
        ] {
            let s = run(said);
            assert_eq!((s.done, s.rest.as_str()), (vec![Certain::App(app.into())], rest), "{said}");
        }
        // A browser stays the one that a site opens in.
        let s = run("in chrome open github.com and find the issues");
        assert_eq!(s.done, [Certain::App("chrome".into()), Certain::Site { host: "github.com".into(), browser: Some("chrome".into()) }]);
        assert_eq!(s.rest, "find the issues");
        // While it is still being said, as soon as the next word is there.
        assert_eq!(split("in textedit write", false, &Mine).done.len(), 1);
        for t in ["in textedit", "in textedit wri", "on"] { assert!(split(t, false, &Mine).done.is_empty(), "{t}"); }
        // A part of the window in front, no place at all, or nothing to do there.
        for t in ["in notes write milk", "in textedit documents people write a lot", "in order to write", "in the search box type notes", "on screen click save",
            "in textedit's menu open file", "in this textedit, write hi", "in", "in ", "in textedit, notes write hi", "write hi in textedit"] {
            assert!(run(t).done.is_empty(), "{t}");
        }
    }

    #[test]
    fn the_site_a_request_is_to_be_done_on_opens_first() {
        let on = |host: &str| vec![Certain::Site { host: navigation::nearest(host), browser: None }];
        for (said, host) in [
            ("take the steel water bottle out of my amazon cart", "amazon.com"), ("remove the pen from my amazon cart", "amazon.com"), ("search amazon for a blue pen", "amazon.com"), ("search a pen in amazon", "amazon.com"),
            ("play some jazz on YouTube", "youtube.com"), ("order a biryani from swiggy under 300", "swiggy.com"), ("Openfall, what is in my Swiggy cart?", "swiggy.com"), ("empty the swiggy cart", "swiggy.com"),
            ("find a cab on the uber eats app and book it", "ubereats.com"), ("check my gmail", "mail.google.com"), ("on quotes.toscrape.com go to page 3 and tell me who said the last quote there", "quotes.toscrape.com"), ("on amazon what is the cheapest kettle", "amazon.com"), ("on amazon, find a pen and add it to my amazon cart", "amazon.com"),
            ("find a pen and a pencil on amazon and tell Ana", "amazon.com"), ("find a pen on amazon and the same on flipkart", "amazon.com"), ("read the last email in gmail", "mail.google.com"),
            ("start a game with a bot on chess dot com", "chess.com"), ("what's new on hacker news", "news.ycombinator.com"),
        ] {
            let s = run(said);
            assert_eq!(s.done, on(host), "{said}");
            assert_eq!(s.rest, trim_fillers(said), "all of it is still to do");
        }
        // The browser that was named, and the app where there is one.
        let chrome = Certain::Site { host: navigation::nearest("amazon.com"), browser: Some("chrome".into()) };
        assert_eq!(run("in chrome search for a pen on amazon").done, [Certain::App("chrome".into()), chrome.clone()]);
        assert_eq!(run("search for a pen on amazon under 100 in chrome").done, [chrome]);
        assert_eq!(split("play some jazz on spotify", true, &Spotify).done, [Certain::App("spotify".into())]);
        for t in ["tell Ana I bought it on amazon", "write \"get it on amazon\" in notes", "find the amazon link", "is there an outage on github", "find a documentary about the amazon",
            "how do I return a pen on amazon", "watch a film on amazon prime", "find \"on amazon\" here", "don't order the red pen on amazon", "find a pen", "fix the bug in main.rs", "open the notes in app.go",
            // Needs the screen as it is, or something else first.
            "find this on amazon", "search it on youtube", "search the error on google", "buy the same pen on amazon", "close the window and find a pen on amazon", "mute the sound, play jazz on youtube",
            // From somebody, not on a site.
            "open the email from amazon", "archive the newsletters from linkedin", "read the messages from github", "download the pdf from amazon",
            // People talking.
            "we got the sofa from amazon and it was cheap", "I saw a funny one on youtube and laughed", "he works on github and gitlab"] {
            assert!(run(t).done.is_empty(), "{t}: {:?}", run(t).done);
        }
        // Still being said: only when the name is surely over. Nothing that follows takes it back.
        for t in ["order a biryani from uber", "order a biryani from uber,", "search for a pen on amazon in", "search for a pen on amazon in google"] { assert!(split(t, false, &Mine).done.is_empty(), "{t}"); }
        for t in ["order a biryani from swiggy under", "order a biryani from swiggy, and", "order a biryani from swiggy and tell Ana that it is on"] { assert_eq!(split(t, false, &Mine).done, on("swiggy.com"), "{t}"); }
    }

    #[test]
    fn unfinished_speech_waits_for_the_next_clause() {
        let s = split("can you open swig", false, &Mine);
        assert!(s.done.is_empty());
        let s = split("can you open chrome and", false, &Mine);
        assert_eq!(s.done, [Certain::App("chrome".into())]);
        let s = split("can you open swiggy and order", false, &Mine);
        assert_eq!(s.done.len(), 1);
        assert_eq!(s.rest, "order");
    }
}
