//! Loop guards for the agent: spot a model that repeats itself, skip prose,
//! and notice when a step changed the screen so much that the rest of a batch
//! would aim at stale elements.
use super::each::Wants;
use crate::engine::session::Step;
use serde_json::Value;
use std::{collections::hash_map::DefaultHasher, hash::{Hash, Hasher}};

/// Every command word the line parser accepts. A line starting with any other
/// word is prose, not a failed command.
pub const VERBS: &[&str] = &[
    "click", "double_click", "right_click", "hover", "drag", "fill", "type", "key", "press", "scroll", "focus",
    "open", "launch", "switch", "wait", "look", "screenshot", "click_at", "clickat", "tap", "double_click_at",
    "right_click_at", "hover_at", "drag_at", "say", "done", "ask", "numbers", "select_number", "point", "zoom",
    "zoom_at", "hold", "release", "mode", "goto", "open_url", "find", "menu", "run", "web",
];

/// A parse error for a line that never was a command (the model chatted).
pub fn is_prose(line: &str, error: &str) -> bool {
    if line.starts_with("invalid_call ") { return false; }
    // "Click the cheapest one and look at its page.": a sentence, though it starts like a command.
    if !line.contains(['"', '#']) && !line.contains(char::is_numeric) && line.split_whitespace().count() > 4 { return true; }
    if !error.starts_with("Unknown command") {
        return false;
    }
    let word: String = line.trim().chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    !VERBS.contains(&word.to_lowercase().as_str())
}

/// A cheap fingerprint of what the model sees.
pub fn fingerprint(rows: &[String]) -> u64 {
    let mut h = DefaultHasher::new();
    rows.hash(&mut h);
    h.finish()
}

/// After a verified step, did the screen change so much that later lines of
/// the batch cannot be trusted? Scrolling, filling and typing never count.
pub fn big_change(step: &Step, result: &Value) -> bool {
    if matches!(step, Step::Scroll { .. } | Step::Fill { .. } | Step::Type { .. }) {
        return false;
    }
    let c = &result["changes"];
    let count = |k: &str| c[k].as_array().map_or(0, Vec::len);
    // Another page of similar size: many controls gone and many new ones.
    let swapped = count("removed") >= 8 && count("added") >= 4;
    c["replaced"] == true
        || swapped
        || result["switched"] == true
        || c["added"].as_array().is_some_and(|a| a.iter().filter_map(Value::as_str).any(|r| r.contains("(in open dialog)")))
}

/// Did this press lead somewhere else, however small that page is? Its name is another one, or it has
/// controls that were not there. Told by what is on the screen, never by words of one language.
pub fn new_place(was: &str, now: &str, result: &Value) -> bool {
    let control = |r: &&str| r.split_whitespace().nth(1).is_some_and(|role| !matches!(role, "text" | "heading" | "image" | "row" | "cell"));
    let count = |k: &str| result["changes"][k].as_array().map_or(0, |a| a.iter().filter_map(Value::as_str).filter(control).count());
    // The next page of a list keeps its buttons, and they belong to rows that are new. When a row goes, none is.
    let rows = result["changes"]["added"].as_array().map_or(0, Vec::len);
    was != now || result["changes"]["replaced"] == true || count("added") > 1 || rows > 1 && count("changed") > 2
}

/// Did something open on top of the page?
pub fn covers(result: &Value) -> bool {
    ["added", "untrusted_elements"].iter().filter_map(|k| result["changes"][k].as_array()).flatten()
        .filter_map(Value::as_str).any(|r| r.contains("(in open dialog)") || r.contains("(in menu)"))
}

/// The id a pointer or fill step names, when that is all it needs to run later.
pub fn by_id(line: &crate::engine::lines::Line) -> Option<usize> {
    use crate::engine::lines::{Line, Target};
    match line {
        Line::Act { verb, target: Some(Target::Id(id)), extra, .. }
            if extra.is_empty() && matches!(verb.as_str(), "click" | "double_click" | "hover" | "fill" | "focus" | "menu") => Some(*id),
        _ => None,
    }
}

/// Does this line press Return and nothing else?
pub fn is_return(line: &crate::engine::lines::Line) -> bool {
    matches!(line, crate::engine::lines::Line::Act { verb, text: Some(keys), .. } if verb == "key" && matches!(keys.to_lowercase().as_str(), "enter" | "return"))
}

pub enum Verdict {
    Fresh,
    /// Same step, same unchanged screen as last turn: run it, but say so.
    Warn,
    /// Third time: do not run this batch.
    Refuse,
}

/// Tracks the first action of each turn together with the screen it was
/// planned against. The same action on the same screen means nothing happened.
#[derive(Default)]
pub struct Repeats {
    prev: Option<(String, u64)>,
    count: u8,
}
impl Repeats {
    pub fn check(&mut self, action: &str, screen: u64) -> Verdict {
        let same = self.prev.as_ref().is_some_and(|(a, s)| a == action && *s == screen);
        self.count = if same { self.count + 1 } else { 0 };
        self.prev = Some((action.to_owned(), screen));
        match self.count {
            0 => Verdict::Fresh,
            1 => Verdict::Warn,
            _ => Verdict::Refuse,
        }
    }
}

/// A line that may still run after the screen changed under its batch: it names its
/// target by label (looked up fresh, unique matches only) or names none, and sends no
/// blind input. Ids, coordinates, typing into whatever has focus and keys are stale.
pub fn safe_after_change(line: &crate::engine::lines::Line) -> bool {
    use crate::engine::lines::{Line, Target};
    let Line::Act { verb, target, extra, text, .. } = line else { return true };
    match verb.as_str() {
        "wait" | "sleep" | "find" | "run" | "web" => true,
        // The download that was just begun: whatever the page shows now, that is the file.
        "open" => text.as_deref().is_some_and(|t| crate::platform::files::installer(std::path::Path::new(t))),
        "scroll" | "menu" => !matches!(target, Some(Target::Id(_))),
        "click" | "double_click" | "right_click" | "hover" | "fill" | "focus" =>
            matches!(target, Some(Target::Label(_))) && extra.iter().all(|w| !w.trim_start_matches('#').starts_with(|c: char| c.is_ascii_digit())),
        _ => false,
    }
}

/// The same click, focus or fill, again and again with nothing new in between.
/// The screen changes a little each time (focus, suggestions), so an exact-screen
/// check misses this kind of loop. Any step that was not done before is progress and starts
/// the count again: searching for a second thing in the same box is no loop. Paging on, and
/// requests that ask for the same thing many times, are counted for each screen instead:
/// "Next" on the next page is progress.
#[derive(Default)]
pub struct Loops { trail: std::collections::VecDeque<(u64, bool, u64)>, counts: std::collections::HashMap<(String, u64), u8>, known: std::collections::HashSet<String> }
impl Loops {
    #[cfg(test)]
    pub fn check(&mut self, step: &Step, label: &str, screen: u64, many: bool) -> Verdict { self.allow(step, label, screen, many, 1) }
    /// `times` is how often the request itself asks for this very step: "put 3 of them in the cart".
    pub fn allow(&mut self, step: &Step, label: &str, screen: u64, many: bool, times: usize) -> Verdict {
        let key = matches!(step, Step::Key { .. });
        if times == 1 && !(many && matches!(step, Step::ClickAt { .. })) && (key || matches!(step, Step::Click { .. } | Step::ClickAt { .. })) {
            let mut hash = DefaultHasher::new();
            label.hash(&mut hash);
            let here = (screen, key, hash.finish());
            let n = self.trail.len();
            for d in 2..=n / 2 {
                if self.trail[n-d] == here && (1..d).any(|i| self.trail[n-i].1 != key)
                    && (1..=d).all(|i| self.trail[n-i] == self.trail[n-d-i]) { return Verdict::Refuse; }
            }
            if n == 24 { self.trail.pop_front(); }
            self.trail.push_back(here);
        } else if !matches!(step, Step::Look | Step::Zoom(_) | Step::ZoomAt(_)) { self.trail.clear(); }
        if !matches!(step, Step::Click { .. } | Step::Focus { .. } | Step::Fill { .. }) {
            return Verdict::Fresh;
        }
        let what = match step { Step::Fill { text, .. } => format!("{label} {text}"), _ => label.to_owned() };
        // Focusing or clicking a field leads nowhere by itself, so a new one is no progress.
        if !matches!(step, Step::Focus { .. }) && self.known.insert(what.clone()) { self.counts.clear(); }
        let screen = if times < 2 && (many || goes_further(label)) { screen } else { 0 };
        let n = self.counts.entry((what, screen)).or_default();
        *n = n.saturating_add(1);
        match usize::from(*n) {
            n if n <= times => Verdict::Fresh,
            n if n == times + 1 => Verdict::Warn,
            _ => Verdict::Refuse,
        }
    }
}

/// Is this a control people press again and again to move on: the next page, more results, one more
/// of a thing?
fn goes_further(label: &str) -> bool {
    let name = label.split_once('“').map_or(label, |(_, n)| n.split('”').next().unwrap_or(n)).trim().to_lowercase();
    let first = name.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
    ["next", "more", "older", "newer", "load", "show", "continue", "skip", "forward", "previous", "back", "page", "increase", "decrease", "plus", "minus", "increment", "decrement"].contains(&first)
        || ["›", "»", "→", ">", "+", "＋", "-", "−", "–"].contains(&name.as_str())
}

/// Does the request ask for the same thing for many items?
pub fn many(request: &str) -> bool {
    let r = format!(" {} ", pointing_words(request));
    goes_on(request) || [" all ", " every ", " each ", " times ", " everything ", " rest "].iter().any(|k| r.contains(k))
}

/// Does the request mean every one of some things that stand together: "approve the PRs in that message",
/// "open all of these"? What it wants of each, and whether links of any kind are meant. Not where one
/// of them is looked for.
pub fn each(request: &str) -> (Wants, bool) {
    let r = format!(" {} ", pointing_words(request));
    let any = |k: &[&str]| k.iter().any(|k| r.contains(&format!(" {k} ")));
    let clearly = any(&["each", "every", "all of", "all the", "both", "sab", "saare", "sabhi", "सब", "सभी", "सारे"]);
    let several = clearly || any(&["all", "these", "those", "them", "everything", "the rest", "the others", "one by one", "links", "urls", "pages", "websites", "sites"]) || any(THINGS) || super::which::ids(request).len() > 1;
    // "Look up this and that, and write both into a document": those two are what was found, not things that stand here.
    let found = ["write", "put", "type", "note", "enter", "list", "paste", "copy", "save", "add"].iter().any(|v| ["both", "them", "all", "each", "everything"].iter().any(|t| ["down", "in", "into", "to", "on", "together"].iter().any(|i| r.contains(&format!(" {v} {t} {i} ")))));
    if found && from_reading(request) && !any(THINGS) && !any(&["link", "links", "urls", "pages", "sites", "websites", "tabs", "these", "those"]) { return (Wants::No, false); }
    if !several || !clearly && any(&["any of", "any one", "one of", "cheapest", "best", "top", "compare", "find some", "find me some", "some good", "a few", "couple of"]) { return (Wants::No, false); }
    // "Look through these and tell me which one is about the login": each is read for that.
    if !clearly && any(&["which"]) && !any(&["read", "review", "check", "look at", "look through", "go through", "look into"]) { return (Wants::No, false); }
    let picks = any(&["except", "but not", "only", "apart from", "other than", "excluding", "besides", "sirf", "chhodkar", "chhod ke"]);
    let wants = match DEEDS.iter().filter(|k| any(k)).count() {
        _ if any(READS) => Wants::Read,
        n if n > 0 && picks => Wants::Pick(n),
        0 if any(&["open", "opens", "open up", "bring up", "pull up", "show", "visit", "launch", "go to", "load", "kholo", "khol", "खोलो", "खोल"]) => Wants::Open,
        0 => Wants::Read,
        n => Wants::Do(n),
    };
    (wants, any(&["link", "links", "url", "urls", "websites", "sites", "everything"]) && !any(THINGS) && !any(&["pr", "pull", "mr", "issue", "ticket", "doc", "document", "form", "invite", "article", "video", "repo", "sheet"]))
}
/// Things that a request means by the lot, each with a page of its own.
const THINGS: &[&str] = &["prs", "pull requests", "mrs", "merge requests", "issues", "tickets", "docs", "documents", "forms", "invites", "invitations", "articles", "videos", "repos", "sheets", "requests"];
/// What only a model can do or tell: reading them, and choosing among them.
pub(super) const READS: &[&str] = &["read", "review", "check", "look at", "look through", "go through", "look into", "see", "summarize", "summarise", "summary", "tell", "compare", "find", "explain", "translate", "watch", "what", "who", "how", "why", "if", "unless", "whether", "count", "agar", "padho", "dekho"];
/// What can be done to a thing on its page, in the words for it.
pub(super) const DEEDS: &[&[&str]] = &[&["approve", "approved", "lgtm"], &["accept"], &["merge"], &["close"], &["reject", "decline"], &["delete", "remove", "trash"], &["archive"], &["resolve"], &["reopen"], &["comment", "reply", "respond", "write", "say"], &["submit"],
        &["sign"], &["confirm"], &["publish", "post"], &["cancel"], &["star"], &["like"], &["follow"], &["subscribe"], &["unsubscribe"], &["unfollow"], &["download", "save"], &["mark"], &["send"], &["share"], &["add"], &["join"], &["vote", "upvote"], &["assign"], &["label", "tag"],
        &["fill", "answer"], &["order", "buy", "book", "pay"]];
/// The words for what the request wants done to a thing, as a button for it may be called. And is that
/// something with a button of its own on the page of that thing, which can be looked for? "Who approved
/// these" asks for no button.
pub fn sought(request: &str) -> (Vec<&'static str>, bool) {
    const BUTTON: &[&str] = &["accept", "merge", "reopen", "resolve", "close", "star", "vote", "unsubscribe", "publish"];
    // "Merge these cells", "close the tab": those have no page of their own.
    const PAGED: &[&str] = &["pr", "prs", "pull", "mr", "mrs", "request", "requests", "issue", "issues", "ticket", "tickets", "branch", "repo", "repos", "repository", "invite", "invites", "invitation", "invitations", "review", "reviews", "comment", "comments", "thread", "threads", "discussion", "discussions",
        "post", "posts", "video", "videos", "channel", "newsletter", "article", "articles", "poll", "links", "form", "forms", "application", "applications"];
    let w = said(request);
    let words: Vec<&str> = DEEDS.iter().filter(|k| k.iter().any(|k| w.iter().any(|w| w == k))).flat_map(|k| k.iter().copied()).collect();
    let may = words.iter().any(|k| matches!(*k, "approve" | "reject") || BUTTON.contains(k) && w.iter().any(|w| PAGED.contains(&w.as_str())));
    (words, may && (DEEDS.iter().any(|k| crate::engine::stakes::orders(request, k)) || !reads(request)))
}
/// Does the request want something read or found out, before anything is done?
pub fn reads(request: &str) -> bool { let r = format!(" {} ", said(request).join(" ")); READS.iter().any(|k| r.contains(&format!(" {k} "))) }
/// How many different things does the request want done to each?
pub fn deeds(request: &str) -> usize { let w = said(request); DEEDS.iter().filter(|k| k.iter().any(|k| w.iter().any(|w| w == k))).count() }
/// Does an ending say of what was left why it was left, and not that it is still to come?
pub fn explains(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase().replace('’', "'"));
    ["because", "since ", "already", "n't ", " not ", "unsafe", "without", " left ", "skipped", " closed", " merged", "failed", "cannot"].iter().any(|k| t.contains(k)) && !["remaining", " next", "i'll ", " will ", " still ", "continue"].iter().any(|k| t.contains(k))
}
/// Is it the page in front that a request means: "approve this PR", and not "approve PR 14" while 12 is open?
pub fn this_one(request: &str, address: &str) -> bool {
    let w = said(request);
    w.iter().any(|w| matches!(w.as_str(), "this" | "it" | "current" | "isko" | "ise" | "yeh" | "ye" | "is")) && w.iter().filter(|w| w.starts_with(|c: char| c.is_ascii_digit())).all(|n| address.contains(n.as_str()))
}
/// Does it say that it sees no button for what is to be done? Then it may be out of sight.
pub fn no_button(text: &str) -> bool {
    let q = text.to_lowercase().replace('’', "'");
    gave_up(text) || ["control", "button", "option", "action", "placeholder"].iter().any(|k| q.contains(k)) && (q.contains("n't ") || words(&q).any(|w| matches!(w, "no" | "not" | "without" | "only" | "cannot")))
}

#[test]
fn doing_the_same_for_another_thing_is_no_loop() {
    for (r, wants, links) in [("open all PRs from Ana's latest message and approve them", Wants::Do(1), false), ("approve the PRs in Ana's last message", Wants::Do(1), false), ("open all the links from that message", Wants::Open, true), ("open all PR links in it", Wants::Open, false),
        ("go through these and close them", Wants::Read, false), ("approve and merge these pull requests", Wants::Do(2), false), ("review those PRs and approve them", Wants::Read, false), ("approve all of them if the checks pass", Wants::Read, false), ("accept both invites", Wants::Do(1), false), ("approve all the PRs from Ana except number 9", Wants::Pick(1), false), ("approve only those PRs that touch the docs", Wants::Pick(1), false), ("open all the links except the last", Wants::Open, true),
        ("saare PRs ko approve kar do", Wants::Do(1), false), ("open the last PR", Wants::No, false), ("find the cheapest of these pens", Wants::No, false), ("which of these links is about the login", Wants::No, false), ("look through Ana's PRs and tell me which one is about the login", Wants::Read, false), ("open one of the articles", Wants::No, false), ("send hi to Ana", Wants::No, false), ("approve PR 7 and 14", Wants::Do(1), false), ("approve PR 14", Wants::No, false)] {
        assert_eq!(each(r), (wants, links), "{r}");
    }
    let (click, mut l) = (Step::Click { id: 1, expect: None }, Loops::default());
    for thing in ["rice", "milk", "bread", "salt"] {
        assert!(matches!(l.check(&Step::Fill { id: 6, text: thing.into() }, "Fill “Search”", 0, false), Verdict::Fresh), "{thing}");
        assert!(matches!(l.check(&click, "Click “Go”", 0, false), Verdict::Fresh), "{thing}");
        assert!(matches!(l.check(&click, &format!("Click “Add” beside {thing}"), 0, false), Verdict::Fresh));
    }
    // Round and round over the same steps is one.
    for _ in 0..2 { for what in ["Click “Go”", "Click “Home”"] { l.check(&click, what, 0, false); } }
    l.check(&click, "Click “Go”", 0, false);
    assert!(matches!(l.check(&click, "Click “Go”", 0, false), Verdict::Refuse));
}

#[test]
fn the_next_page_is_no_loop() {
    let click = Step::Click { id: 1, expect: None };
    let mut l = Loops::default();
    for page in 1..9 { assert!(matches!(l.check(&click, "Click “Next page”", page, false), Verdict::Fresh)); }
    for _ in 0..2 { l.check(&click, "Click “Next page”", 1, false); }
    assert!(matches!(l.check(&click, "Click “Next page”", 1, false), Verdict::Refuse), "the same page over and over");
    for screen in 1..3 { l.check(&click, "Click “ADD”", screen, false); }
    assert!(matches!(l.check(&click, "Click “ADD”", 3, false), Verdict::Refuse));
    for screen in 11..20 { assert!(matches!(l.check(&click, "Click “Archive”", screen, many("archive every newsletter")), Verdict::Fresh)); }
    // Up to the number that is wanted, one press at a time.
    for name in ["+", "Increase quantity by one", "−"] {
        for screen in 1..6 { assert!(matches!(l.check(&click, &format!("Click “{name}”"), screen, false), Verdict::Fresh), "{name}"); }
        for _ in 0..2 { l.check(&click, &format!("Click “{name}”"), 5, false); }
        assert!(matches!(l.check(&click, &format!("Click “{name}”"), 5, false), Verdict::Refuse), "{name} does nothing");
    }
}

/// Whether a request asks for text to be entered (a note's content, a search, a message).
pub fn wants_text(request: &str) -> bool {
    let r = format!(" {} ", request.to_lowercase());
    let has = |k: &[&str]| k.iter().any(|k| r.contains(k));
    has(&[" write ", " type ", "with the items", "search for", " rename ", "fill in", " enter the ", " reply with ", " add the text", " note with "])
        // "Open the note called Groceries" only says which one.
        || has(&[" called ", " titled ", " named ", " saying ", "that says"]) && has(&[" create ", " add ", " new ", " make ", " save ", " set ", " send ", " message ", " reply ", " email ", " text ", " post ", " put ", " leave ", " draft ", " compose "])
}

/// Does this "result" say what is going on instead of what was done? "Searching for rice" is
/// no result; "Added rice" is.
pub fn unfinished(result: &str) -> bool {
    let first: String = result.trim().chars().take_while(|c| c.is_alphabetic()).collect::<String>().to_lowercase();
    first.len() > 4 && first.ends_with("ing") && !matches!(first.as_str(), "nothing" | "everything" | "something" | "anything" | "string" | "spring" | "morning" | "evening" | "meeting" | "building")
}
/// Does this only say that a page has not loaded or changed yet? That is no end: it may be there
/// a moment later.
pub fn not_loaded(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase().replace('’', "'"));
    let any = |k: &[&str]| k.iter().any(|k| t.contains(k));
    // "Your cart is still empty" tells what came of it, not that something is still on its way.
    let bare = t.replace(", which", " which").split(['.', '!', ';', ',', '\n']).any(|p| ["still blank", "still empty", "is blank"].iter().any(|k| p.contains(k))
        && !words(p).any(|w| CART.contains(&w) || matches!(w, "inbox" | "folder" | "calendar" | "list" | "trash" | "field" | "form" | "playlist" | "account")));
    bare || any(&["still loading", "not loaded", "n't loaded", "not load", "n't load", "finished loading", "to load"])
        || any(&["page", "results", "site"]) && any(&["not change", "n't change", "not appear", "n't appear", "not open yet", "not opened yet", "n't opened yet", "not updated", "n't updated"])
        || any(&[" still "]) && any(&[" show", " display", " on ", " at "])
            && any(&["homepage", "home page", "front page", "start page", "main page", "landing page", "search page", "previous page", "old page", "same page", "instead of", "rather than"])
}

/// Does this name a shop's cart? Speech recognition writes "car" or "card" for it: something is
/// put in a car only here, and in a card only where the rest is about buying.
fn cart(request: &str) -> bool {
    let r = request.to_lowercase();
    let said: Vec<&str> = words(&r).collect();
    let into = |what: &str| (1..said.len()).any(|i| {
        let mine = matches!(said[i - 1], "my" | "the" | "our" | "your");
        said[i] == what && matches!(said[(i - 1).saturating_sub(usize::from(mine))], "to" | "in" | "into")
    });
    let buys = || r.contains(['₹', '$', '€', '£']) || said.iter().any(|w| matches!(*w, "buy" | "order" | "price" | "cheap" | "cheaper" | "cheapest" | "rupees" | "rs" | "dollars" | "euros" | "pounds" | "shop" | "store"))
        || said.windows(2).any(|w| matches!(w[0], "under" | "below" | "than") && w[1].parse::<f64>().is_ok())
        || r.contains("my card") && said.iter().any(|w| matches!(*w, "search" | "find" | "it" | "them" | "one"));
    said.iter().any(|w| matches!(*w, "cart" | "kart" | "basket" | "bag" | "trolley")) || into("car") || into("card") && buys()
}

/// Whether the request ends with something in a cart, which is only true once the page shows it.
pub fn wants_cart(request: &str) -> bool {
    items(request) > 0
}
/// Was this step one that puts something in a cart?
pub fn buys(label: &str) -> bool {
    label.contains("“+”") || words(&label.to_lowercase()).any(|w| matches!(w, "add" | "added" | "buy" | "cart" | "basket" | "bag" | "trolley"))
}

/// How many things go into the cart: "add rice, milk and bread to my cart" is three. May count
/// one too many, never one too few.
pub fn items(request: &str) -> usize {
    let cart = cart(request);
    let clauses = clauses(request);
    let Some(at) = clauses.iter().position(|c| matches!(first(c).as_str(), "buy" | "order") || cart && matches!(first(c).as_str(), "add" | "put")) else { return 0 };
    1 + clauses[at + 1..].iter().filter(|c| !DO.contains(&first(c).as_str())
        && !matches!(first(c).as_str(), "whichever" | "whatever" | "any" | "anything" | "something" | "under" | "below" | "not" | "but" | "keep" | "with" | "without" | "it" | "i" | "you" | "make" | "cheap" | "tell")).count()
}

/// How many of one thing are to go into the cart: "add two cokes". A number may say something
/// else: "2 kg of rice", "2 pack".
pub fn copies(request: &str) -> Option<usize> {
    const UNITS: &[&str] = &["kg", "kgs", "g", "gm", "gms", "gram", "grams", "kilo", "kilos", "l", "lt", "ltr", "litre", "litres", "liter", "liters", "ml", "lb", "lbs", "oz", "pound", "pounds", "pack", "inch", "inches", "gb", "tb", "mah",
        "w", "watt", "watts", "m", "meter", "metre", "meters", "metres", "cm", "mm", "ft", "feet", "foot", "rupees", "rs", "dollars", "euros", "star", "stars", "ply", "in", "person", "seater", "door", "port", "way", "up"];
    if items(request) != 1 { return None; }
    let clauses = clauses(request);
    let w: Vec<&str> = words(clauses.iter().find(|c| matches!(first(c).as_str(), "buy" | "order" | "add" | "put"))?).skip(1).skip_while(|w| *w == "me").collect();
    let n = ["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].iter().position(|n| w.first() == Some(n)).map(|i| i + 2)
        .or_else(|| w.first()?.trim_end_matches('x').parse().ok()).filter(|n| (2..=20).contains(n))?;
    w.get(1).is_some_and(|w| !UNITS.contains(w)).then_some(n)
}
#[test]
fn how_many_of_one_thing() {
    for (r, n) in [("order two striped t-shirts", 2), ("add 3 cokes to my cart", 3), ("open amazon and buy me 2 usb cables", 2), ("put 4x aa batteries in the basket", 4)] { assert_eq!(copies(r), Some(n), "{r}"); }
    for r in ["add seven up to my cart", "add a coke to my cart", "add 2 kg rice to my cart", "add the first two to my cart", "add rice and two cokes to my cart", "buy a 2 pack of pens", "buy 2 pack pens", "add 500 pens to my cart", "write 2 letters", "order 2"] { assert_eq!(copies(r), None, "{r}"); }
}

/// What goes into the cart, in the person's own words, when the request ends with that: "the
/// cheapest blue pen". None when anything is left to do or to say once it is in there.
pub fn added(request: &str) -> Option<String> {
    if items(request) != 1 || wants_order(request) || again(request) || asks(request) { return None; }
    let clauses = clauses(request);
    let last = clauses.last()?.trim_end_matches(['.', '!', ' ']);
    let w: Vec<&str> = last.split_whitespace().collect();
    let at = w.iter().rposition(|w| matches!(*w, "cart" | "kart" | "basket" | "bag" | "trolley" | "car"))?;
    let to = w[..at].iter().rposition(|w| matches!(*w, "to" | "in" | "into"))?;
    let what = w.get(1..to)?;
    let what = what.strip_prefix(&["me"]).unwrap_or(what);
    let ends = w[at + 1..].iter().all(|w| matches!(*w, "please" | "now" | "for" | "me")) && at - to <= 3;
    (ends && matches!(w[0], "add" | "put") && !what.is_empty()).then(|| if matches!(what[0], "this" | "that") && what.len() == 1 { "it".into() } else { what.join(" ") })
}

/// The request is to buy, not only to pick: the last step before paying is where the person decides.
pub fn wants_order(request: &str) -> bool {
    clauses(request).iter().any(|c| matches!(first(c).as_str(), "buy" | "order") || c.starts_with("place the order") || c.starts_with("place an order") || c.starts_with("check out") || first(c) == "checkout")
}
/// Does this result speak of an order, and not only of a cart?
pub fn speaks_of_order(text: &str) -> bool {
    let t = text.to_lowercase();
    ["order", "checkout", "check out", "purchase", "bought", "pay"].iter().any(|k| t.contains(k)) && !undone(text)
}
/// "It is in your cart. I'll use the saved address at checkout.": the order is only still to come.
pub fn orders_later(text: &str) -> bool {
    let t = own(text);
    let mut told = t.split(['.', '!', ';', '\n']).filter(|s| ["order", "checkout", "check out", "purchas", "bought", "pay"].iter().any(|k| s.contains(k))).peekable();
    told.peek().is_some() && told.all(|s| ["i'll ", "i will ", "i'm going to ", "you can ", "you'll ", "ready ", "when you", "once you"].iter().any(|k| s.contains(k)))
}
#[test]
fn an_order_that_is_still_to_come_is_none() {
    for t in ["The size S Navy Cotton T-Shirt is in your cart. I’ll use the saved address at checkout 😊", "It is in the cart. You can check out whenever you like!", "In the cart, ready to order."] { assert!(orders_later(t), "{t}"); }
    for t in ["Ordered one Navy Cotton T-Shirt. You'll get a mail.", "The order is placed. I'll tell you when it ships.", "It is in the cart.", "Paid ₹699."] { assert!(!orders_later(t), "{t}"); }
}
/// A result without what it quotes: a message that was written says nothing about the task.
pub(super) fn own(text: &str) -> String {
    let plain = text.to_lowercase().replace('’', "'").replace(['“', '”'], "\"");
    let parts: Vec<&str> = plain.split('"').collect();
    if parts.len() % 2 == 1 { parts.iter().step_by(2).copied().collect::<Vec<_>>().join(" ") } else { plain }
}

/// Does this result say itself that a part was left undone?
pub fn undone(text: &str) -> bool {
    let t = format!(" {} ", own(text));
    ["not sent", "not send", "drafted", "haven't", "have not", "not placed", "not added", "not yet", "didn't", "did not", "stopped before", "without sending", "not submitted", "not saved", "still need", "needs to be", "remains to", "still pending", "yet to be"].iter().any(|k| t.contains(k))
}

/// The search field that was typed into last, when a search was asked for and nothing started it.
pub fn typed_only(request: &str, steps: &[String]) -> Option<String> {
    if !words(&request.to_lowercase()).any(|w| matches!(w, "search" | "searching" | "look")) { return None; }
    let i = steps.iter().rposition(|s| s.starts_with("✓ Fill “") && s.split(['“', '”']).nth(1).is_some_and(|n| n.to_lowercase().contains("search")))?;
    let typed = steps[i].split('"').nth(1).unwrap_or_default().to_lowercase();
    let started = steps[i + 1..].iter().any(|s| {
        let s = s.to_lowercase();
        ["press enter", "press return", "search", "“go”", "“find”"].iter().any(|k| s.contains(k)) || !typed.is_empty() && s.contains(&typed)
    });
    (!started).then(|| steps[i].split(['“', '”']).nth(1).unwrap_or_default().to_string())
}
#[test]
fn words_in_a_search_field_are_no_search_yet() {
    let steps = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let ask = "Reject cookies, dismiss the newsletter and search for hoodie.";
    let fill = "✓ Fill “Search products” with \"hoodie\" — verified";
    assert_eq!(typed_only(ask, &steps(&["✓ Click “No thanks” — verified", fill, "✓ Click “Reject all” — verified"])).as_deref(), Some("Search products"));
    for then in ["✓ Press enter — verified", "✓ Click “Search” — verified", "✓ Click “Navy Classic Hoodie” — verified", "· Press enter: sent; there is nothing to see from it by itself."] { assert!(typed_only(ask, &steps(&[fill, then])).is_none(), "{then}"); }
    assert!(typed_only("type hoodie into the first field", &steps(&[fill])).is_none());
    assert!(typed_only(ask, &steps(&["✓ Search for \"hoodie\" — verified"])).is_none());
}

/// Does this result say itself that it came out differently from what was asked: "but the split landed at 0.10
/// seconds rather than halfway"? Not where one thing instead of another is just what is wanted, and not where it
/// was put right already.
pub fn came_out_wrong(text: &str, request: &str) -> bool {
    let (mut t, r) = (format!(" {} ", own(text)), format!(" {} ", request.to_lowercase()));
    // "Tell me if you'd like it corrected" is an offer: it has not been put right.
    if let Some(i) = [" tell me if", " let me know", " if you'd like", " if you’d like", " if you want", " want me to", " should i "].iter().filter_map(|k| t.find(k)).min() { t.truncate(i + 1); }
    let any = |t: &str, all: &[&str]| all.iter().any(|k| t.contains(k));
    // A question may come with something to do: "how many are there? write it into a file".
    let slip = any(&t, &[" i typed ", " i clicked ", " i wrote ", " i entered ", " i pressed ", " i put ", " i saved "]) && any(&t, &[" by mistake", " by accident", " mistakenly ", " accidentally "]);
    if asks(request) && !slip || any(&t, &[" again", " undid", " undone", " fixed", " corrected", " reverted", " put back", " took it back", " put it right", " moved it back"]) { return false; }
    any(&t, &[" accidentally ", " by mistake", " by accident", " mistakenly ", " the wrong place", " the wrong position", " the wrong spot", " the wrong time"]) && !any(&r, &[" mistake", " wrong", " accident"])
        || t.split_once(" but ").is_some_and(|(_, but)| any(but, &[" rather than ", " instead of "])) && !any(&r, &[" rather", " instead"])
}
#[test]
fn what_came_out_differently_is_put_right() {
    let split = "Put Sunset.mp4 on Track 2 and split it in half.";
    for t in ["Sunset.mp4 is on Track 2, but the split landed at 0.10 seconds rather than halfway. I can’t call the requested halfway split complete.", "The clip is on Track 2 but starts at 4 s instead of 0.", "I accidentally deleted the clip.", "The title is there, but at the wrong place."] { assert!(came_out_wrong(t, split), "{t}"); }
    for t in ["Sunset.mp4 is on Track 2 and split in half.", "It landed at 0.10 seconds rather than halfway, but I undid that and cut it at 4 seconds.", "Split it at 4 seconds, but kept both halves.", "I accidentally opened Notes, but closed it again."] { assert!(!came_out_wrong(t, split), "{t}"); }
    assert!(!came_out_wrong("Added oat milk, but the large pack instead of the small one.", "add oat milk, the large pack instead of the small one"));
    let sum = "how many hours does a normal year have? work it out in the calculator app and write the number into hours.txt";
    assert!(came_out_wrong("A normal year has 8,760 hours, which the calculator shows as 840 after I typed 24 × 35 by mistake. I wrote 840 into hours.txt, so tell me if you'd like it corrected to 8760.", sum));
    assert!(!came_out_wrong("A normal year has 8,760 hours. I typed 24 × 35 by mistake first, then corrected it.", sum));
    assert!(!came_out_wrong("The shop opens at 9, but at 10 rather than 9 on Sundays.", "when does the shop open?"));
}

/// Does it say in other words that a part is still to come: "the second stroke remains", "the canvas
/// has not been filled"? Not where it is about paying or sending: nobody is to be pushed to that.
pub fn pending(text: &str) -> bool {
    let t = format!(" {} ", own(text));
    // The booking form is a page, and no booking.
    let all: Vec<&str> = words(&t).collect();
    let page = |w: Option<&&str>| w.is_some_and(|w| matches!(*w, "form" | "page" | "step" | "site" | "website" | "screen" | "section" | "details" | "calendar" | "history" | "list"));
    if all.iter().enumerate().any(|(i, w)| !page(all.get(i + 1)) && ["order", "pay", "paid", "send", "sent", "submi", "checkout", "purchas", "publish", "post", "book", "delet"].iter().any(|k| w.starts_with(k))) { return false; }
    // "It hasn't yet been moved"
    let w: Vec<&str> = t.split_whitespace().collect();
    let not = |x: &str| x == "not" || x.ends_with("n't");
    w.iter().enumerate().any(|(i, x)| not(x) && w[i + 1..].iter().take(3).any(|y| *y == "been")) || w.iter().any(|x| not(x)) && words(&t).any(|x| x == "yet")
        // "One stroke remains after the second was undone" is how it was wanted.
        || !words(&t).any(|w| matches!(w, "undid" | "undone" | "removed" | "deleted" | "erased" | "cleared")) && [" remain.", " remains.", " remain ", " remains; "].iter().any(|k| t.contains(k))
        || t.trim_end().trim_end_matches('.').ends_with(" so far") || t.contains(" so far;") || t.contains(" so far, ")
        || [" remains in ", " remains to ", " is still visible", " are still visible", " is still open", " still to do", " still to be "].iter().any(|k| t.contains(k))
        || !t.contains("already") && t.contains(" no changes made")
}
#[test]
fn what_is_still_to_come_is_no_end() {
    for t in ["The Fill tool is selected, but the canvas has not been filled yellow yet.", "The first pencil stroke is drawn; the second stroke and undo remain.", "Date selected; the form isn’t visible yet, so the phone-number validation hasn’t been checked.", "Searched for hoodie. The cookie banner is still visible.", "Lake.mp4 is on Track 1; it hasn’t yet been trimmed.", "The card remains in In progress.", "The form accepted 123 in the phone-number field so far; no rejection message is visible.",
        "I chose January 15, 2027, as the arrival date. The booking form is still on the stay step, so the phone-number check hasn’t happened yet. 📅"] { assert!(pending(t), "{t}"); }
    for t in ["In the cart. The order has not been placed.", "Drew a tree.", "Two items remained and were moved.", "Wrote the draft; it has not been sent.", "Two strokes were drawn and the second was undone; one stroke remains.", "The list has not only milk but eggs.", "The table is chosen. It has not been booked yet.", "All is filled in; the Send button has not been pressed yet."] { assert!(!pending(t), "{t}"); }
}

/// Does this result say that a message went out, or that something was posted?
pub fn says_sent(text: &str) -> bool {
    let claim = last_question(text).and_then(|q| text.trim_end().strip_suffix(q)).unwrap_or(text);
    !undone(text) && !claim.contains(['?', '？']) && words(&own(claim)).any(|w| matches!(w, "enviado" | "enviada" | "envié" | "respondí" | "sent" | "messaged" | "replied" | "emailed" | "texted" | "posted" | "published" | "tweeted" | "commented" | "forwarded"))
}
/// Is it to be written only, and sent by the person themselves?
pub fn only_drafts(request: &str) -> bool {
    let low = request.to_lowercase().replace('’', "'");
    ["don't send", "do not send", "dont send", "without sending", "not send", "draft", "borrador", "no enví", "sin enviar", "don't post", "do not post", "i'll send", "i will send", "let me send", "before sending", "before you send"].iter().any(|k| low.contains(k))
}
/// Does it say that something was ordered? A cart that waits for the order is no such thing.
pub fn says_ordered(text: &str) -> bool {
    !undone(text) && !text.contains('?') && words(&own(text)).any(|w| matches!(w, "ordered" | "bought" | "purchased" | "placed" | "booked"))
}
/// Does the request want a message to go out, or something to be posted?
pub fn wants_sent(request: &str) -> bool {
    let sends = |c: &String| matches!(first(c).as_str(), "send" | "message" | "text" | "reply" | "respond" | "email" | "mail" | "dm" | "tell" | "ping" | "forward" | "post" | "tweet" | "publish" | "comment" | "responde" | "envía" | "envia")
        || matches!(first(c).as_str(), "say" | "ask" | "wish" | "greet" | "inform") && !matches!(words(c).nth(1), Some("me" | "us") | None);
    !asks(request) && clauses(request).iter().any(sends)
}
/// Is to write to somebody the last thing it asks for, so that nothing is left once that went out? After
/// "tell Ana I am late and open the notes" there is.
pub fn sends_last(request: &str) -> bool {
    const WRITES: &[&str] = &["send", "message", "text", "reply", "answer", "respond", "email", "mail", "dm", "tell", "ping", "forward", "post", "tweet", "publish", "comment", "say", "write", "type", "ask", "wish", "greet", "thank", "congratulate", "inform", "let"];
    // What else may be asked for behind it, besides what is in `DO`.
    const MORE: &[&str] = &["remind", "check", "verify", "test", "review", "read", "show", "watch", "wait", "keep", "mute", "unmute", "pin", "unpin", "react", "log", "leave", "join", "translate", "summarize", "summarise", "list", "give", "count", "note", "continue", "proceed", "take", "bring", "get", "use", "do", "approve", "minimize", "maximize", "hide",
        "quit", "exit", "lock", "restart", "bookmark", "follow", "unfollow", "like", "star", "block", "report", "cancel", "install", "uninstall", "attach", "pause", "resume", "skip", "unmark", "tick", "untick", "zoom", "record", "scan", "see", "come", "let's"];
    // In the words of other languages that lead on to something else.
    const AND: &[&str] = &["aur", "और", "phir", "फिर", "uske", "y", "e", "luego", "después", "et", "puis", "ensuite", "und", "dann", "danach", "poi", "então", "depois", "и", "затем", "потом", "en", "dan", "och", "sedan", "og", "ve", "sonra", "dan", "lalu"];
    let mut last = None;
    for c in clauses(request) {
        let (verb, to_me) = (first(&c), matches!(words(&c).nth(1), Some("me" | "us")));
        if WRITES.contains(&verb.as_str()) { last = Some(!to_me); } else if DO.contains(&verb.as_str()) || MORE.contains(&verb.as_str()) { last = Some(false); }
    }
    last.unwrap_or_else(|| { let low = request.to_lowercase(); low.split_whitespace().count() <= 14 && !low.lines().nth(1).is_some_and(|l| !l.trim().is_empty()) && !low.contains(['.', ';', '।', '、', '，']) && !words(&low).any(|w| AND.contains(&w)) })
}
#[test]
fn nothing_is_left_once_it_went_out() {
    for r in ["tell Ana that I am running late", "open slack in the browser and say hello to Ana", "Reply to him.", "send hi to Ana and Ben", "no, not this, delete that and send a new message", "Tell Ana I am late, sorry, and that the plan is on her desk.", "ask Ben whether he is coming", "write to Ana that I will open the shop", "Ana ko bolo main late hoon", "Dis bonjour à Ana", "अना को बोलो मैं देर से आऊँगा"] { assert!(sends_last(r), "{r}"); }
    for r in ["tell Ana that I am running late and then open the notes", "say hello to Ana in slack. open it in the browser", "message Ana and tell me what she says", "Reply to Ana, mute the channel", "send it to Ana and let me know when she answers", "tell me the time", "Ana ko bolo main late hoon aur notes kholo", "Sag Ana hallo und öffne die Notizen", "reply to Ana\nThen the person said: and close the tab", "open the notes", "Ana ko hello bolo. Ben ko bhi"] { assert!(!sends_last(r), "{r}"); }
}

/// Does the request want something approved? And does this result say that it was? Only for approving is
/// the press on its button always counted: "Reject all" below a cookie notice is nothing that is sent.
pub fn wants_verdict(request: &str) -> bool { let (words, seeks) = sought(request); seeks && !asks(request) && words.contains(&"approve") }
pub fn says_verdict(text: &str) -> bool {
    let t = own(text);
    !undone(text) && !text.contains('?') && !t.contains("already") && words(&t).any(|w| w == "approved")
}
#[test]
fn a_verdict_is_known() {
    assert!(wants_verdict("approve this PR") && wants_verdict("check the PRs Ana sent and if they look fine approve them") && !wants_verdict("who approved these PRs") && !wants_verdict("open the PR"));
    assert!(!wants_verdict("reject the cookies and open the sale") && !wants_verdict("decline the invitation") && !says_verdict("Rejected the cookies and opened the sale"));
    assert!(says_verdict("Approved #12 ✅") && says_verdict("The PR is approved now") && !says_verdict("It was already approved by Ben.") && !says_verdict("I have not approved it yet.") && !says_verdict("Opened the PR"));
}

/// The same without what it says was left alone since it was not meant: that is no part undone.
pub fn spared(text: &str) -> String {
    let (mut t, mut kept) = (text.to_lowercase().replace('’', "'"), vec![]);
    let already = t.contains("already");
    for cut in [" and ", " but ", ";", ",", ". ", "! ", "—", "(", ")", "\n"] { t = t.replace(cut, "\n"); }
    let alone = |part: &str| {
        let has = |k: &[&str]| words(part).any(|w| k.contains(&w));
        let neg = part.contains("n't ") || has(&["not", "never", "no"]);
        has(&["untouched"])
            || has(&["touch", "touched"]) && neg
            || has(&["left", "leave", "leaving"]) && has(&["alone", "unchanged", "out"])
            || has(&["optional"]) && (neg || has(&["left", "blank", "empty", "skipped"]))
            // "The first is already on, but I could not change the second" leaves something undone.
            || already && neg && !has(&["could", "couldn't", "can", "can't", "cannot", "unable", "able", "failed"])
                && (has(&["need", "another"]) || part.contains("have to") || has(&["change", "changed", "toggle", "toggled", "click", "press"]) && has(&["it", "anything", "them"]))
    };
    for part in t.lines() { if !alone(part) { kept.push(part); } }
    if kept.len() == t.lines().count() { text.to_string() } else { kept.join(", ") }
}
/// Does this result only say that all was left as it is, although something was to be done?
pub fn untouched(text: &str, request: &str) -> bool {
    const DONE: &[&str] = &["removed", "deleted", "added", "moved", "renamed", "replaced", "set", "sent", "saved", "updated", "emptied", "cleared", "approved", "accepted", "merged", "closed", "rejected", "declined", "archived", "resolved", "reopened", "replied", "submitted", "signed", "confirmed", "published", "posted",
        "cancelled", "canceled", "starred", "liked", "followed", "unfollowed", "subscribed", "unsubscribed", "downloaded", "marked", "shared", "joined", "voted", "assigned", "tagged", "filled", "ordered", "booked"];
    let (t, r) = (own(text), request.to_lowercase());
    ["unchanged", "untouched", "left it", "left them", "as it is", "as they are", "no change"].iter().any(|k| t.contains(k)) && !t.contains("already") && !asks(request)
        && !words(&r).any(|w| matches!(w, "leave" | "keep" | "touch" | "unchanged"))
        && !{ let w: Vec<&str> = words(&t).collect(); (0..w.len()).any(|i| DONE.contains(&w[i]) && !w[i.saturating_sub(3)..i].iter().any(|x| matches!(*x, "not" | "nothing" | "no" | "never" | "none") || x.ends_with("n't"))) }
}
#[test]
fn what_was_not_meant_is_no_part_undone() {
    let all = "approve the PRs in Ana's last message";
    for t in ["Approved all 5 pull requests in the group. I left the separate #3 link untouched. ✅", "Approved API pull requests #12 and #14 from Ana’s message. I left the web PRs untouched 👍", "All five are approved; I didn’t touch Ben’s.", "All approved, and I left Ben’s alone."] {
        assert!(!undone(&spared(t)) && !pending(&spared(t)) && !untouched(t, all), "{t}");
    }
    for t in ["The PRs are untouched.", "I left them as they are; nothing was approved.", "Left it unchanged."] { assert!(untouched(t, all), "{t}"); }
    for t in ["I approved three, and haven’t approved the other two.", "Approved #12. I didn't touch the others, and the message was not sent."] { assert!(undone(&spared(t)), "{t}"); }
    assert_eq!(spared("All five are approved ✅"), "All five are approved ✅");
}

/// What a result says was left undone, without what the request itself said to leave: "written,
/// not sent" is all there is to do when the person said "but don't send it", or asked for a draft.
pub fn unheld(text: &str, request: &str) -> String {
    const DEEDS: &[&[&str]] = &[&["send", "sent", "sending", "deliver"], &["order", "ordered", "ordering", "place", "placed", "placing", "buy", "bought", "buying", "purchase", "purchased", "pay", "paid", "paying", "checkout", "check"],
        &["submit", "submitted", "submitting"], &["save", "saved", "saving"], &["post", "posted", "posting", "publish", "published", "publishing"], &["add", "added", "adding"],
        &["delete", "deleted", "deleting", "remove", "removed", "removing"], &["book", "booked", "booking"], &["share", "shared", "sharing"], &["close", "closed", "closing"], &["open", "opened", "opening"]];
    let r = request.to_lowercase().replace('’', "'");
    let said = r.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let draft = said.split(' ').take(6).any(|w| matches!(w, "draft" | "drafting")) && !crate::engine::risk::wanted(&said, &["send"]);
    let left: Vec<&str> = DEEDS.iter().enumerate()
        .filter(|(i, deed)| *i == 0 && draft || deed.iter().any(|d| crate::engine::risk::forbidden(&said, &[*d])))
        .flat_map(|(_, deed)| deed.iter().copied()).collect();
    // "I haven't exported it", after "rotate it and flip it": nobody asked for that. These are always named
    // when they are wanted, and none of them is done unasked.
    const NAMED: &[(&[&str], &[&str])] = &[
        (&["export", "exported", "exporting", "download", "downloaded", "downloading"], &["export", "download", "sav", "stor", "keep", "convert", "file", "pdf", "png", "jpg", "jpeg", "gif", "mp3", "mp4", "mov", "wav", "csv", "doc", "copy", "render", "record", "turn"]),
        (&["print", "printed", "printing"], &["print", "paper"]), (&["share", "shared", "sharing"], &["shar", "send", "invit", "post", "publish", "give", "show"]),
        (&["publish", "published", "publishing", "posted"], &["publish", "post", "releas", "launch", "live", "shar", "upload", "tweet", "comment"]),
        (&["commit", "committed", "push", "pushed", "deploy", "deployed", "merged"], &["commit", "push", "deploy", "merg", "ship", "releas", "live", "pr", "pull"]),
    ];
    let unasked: Vec<&str> = NAMED.iter().filter(|(_, by)| !words(&said).any(|w| by.iter().any(|b| w.starts_with(b)))).flat_map(|(deed, _)| deed.iter().copied()).collect();
    if left.is_empty() && unasked.is_empty() { return text.to_string(); }
    let mut t = text.to_lowercase().replace('’', "'");
    for cut in [" and ", " but ", ";", ",", ". ", "! ", "—", "(", ")", "\n"] { t = t.replace(cut, "\n"); }
    let (all, kept) = (t.lines().count(), t.lines().filter(|part| !(undone(part) && words(part).any(|w| left.contains(&w) || unasked.contains(&w) || w == "drafted" && left.contains(&"send")))).collect::<Vec<_>>());
    if kept.len() == all { text.to_string() } else { kept.join(", ") }
}

/// The full stop at the end of "… and add the description Check annual discounts." ends the sentence of the
/// request, and is no part of what is to be written. The text without it; None where it belongs there: the text is
/// marked off ("type: Hello."), it holds more than one sentence, or it ends with "etc." or "5 p.m.".
pub fn without_stop(text: &str, request: &str) -> Option<String> {
    let t = text.trim_end();
    let body = t.strip_suffix('.').filter(|b| !b.trim().is_empty() && !b.ends_with(['.', '…']))?;
    let last = body.rsplit(char::is_whitespace).next().unwrap_or_default().to_lowercase();
    let short = last.contains('.') && last.split('.').all(|p| p.chars().count() == 1) && last.parse::<f64>().is_err()
        || matches!(last.as_str(), "etc" | "inc" | "ltd" | "jr" | "sr" | "co" | "corp" | "vs" | "st" | "ave" | "rd" | "dr" | "mr" | "mrs" | "ms" | "prof" | "approx" | "dept");
    if short || body.contains(['\n', '!', '?', ':']) || body.contains(". ") { return None; }
    let (r, t) = (request.to_lowercase(), t.to_lowercase());
    let (at, _) = r.match_indices(&t).find(|(i, _)| r[i + t.len()..].chars().next().is_none_or(char::is_whitespace) && !r[..*i].ends_with(char::is_alphanumeric))?;
    let before = r[..at].trim_end();
    (!before.is_empty() && !before.ends_with([':', '"', '“', '\'', '‘', '«', '.'])).then(|| body.to_string())
}
#[test]
fn the_full_stop_of_the_request_is_not_typed() {
    let r = "Set Review pricing due on 12 January and add the description Check annual discounts.";
    assert_eq!(without_stop("Check annual discounts.", r).as_deref(), Some("Check annual discounts"));
    assert_eq!(without_stop("Holiday.", "Rename it to Holiday. Then export it.").as_deref(), Some("Holiday"));
    assert_eq!(without_stop("notes.txt.", "save it as notes.txt.").as_deref(), Some("notes.txt"));
    assert_eq!(without_stop("3.5.", "set the margin to 3.5.").as_deref(), Some("3.5"));
    for (text, request) in [("Check annual discounts", r), ("Hello world.", "type: Hello world."), ("Hello world.", "type \"Hello world.\" in the box"), ("I am late. Wait for me.", "tell Ana I am late. Wait for me."), ("Acme Inc.", "search for Acme Inc."),
        ("5 p.m.", "set it to 5 p.m."), ("The sun is shining.", "write a sentence about the sun"), ("Hello world.", "Hello world."), ("Well...", "write Well...")] { assert_eq!(without_stop(text, request), None, "{text}"); }
}

/// Is something to be signed by hand: "sign and submit it", and not "sign in"?
pub fn signs(request: &str) -> bool {
    let r = request.to_lowercase();
    let w: Vec<&str> = words(&r).collect();
    w.iter().enumerate().any(|(i, x)| matches!(*x, "signature") || *x == "sign" && !matches!(w.get(i + 1).copied(), Some("in" | "up" | "out" | "off" | "on" | "into" | "language" | "language's" | "me" | "of"))
        && !i.checked_sub(1).is_some_and(|b| matches!(w[b], "a" | "the" | "no" | "stop" | "star" | "plus" | "minus" | "dollar")))
}
#[test]
fn signing_is_not_signing_in() {
    for r in ["Book it for Sam. Sign and submit the booking.", "sign the form", "Please sign here with my name", "add my signature and send it"] { assert!(signs(r), "{r}"); }
    for r in ["sign in to my account", "sign up for the newsletter", "sign me out", "draw a stop sign", "put a plus sign there", "assign it to Priya"] { assert!(!signs(r), "{r}"); }
}

/// A step that only clears the way, such as closing a cookie notice.
pub fn chore(label: &str) -> bool {
    let l = label.to_lowercase();
    ["cookie", "accept all", "dismiss", "not now", "no thanks", "got it", "maybe later", "close"].iter().any(|k| l.contains(k))
}

/// What a request asks for, one thing after another: "open x and search for y" is two.
pub(super) fn clauses(request: &str) -> Vec<String> {
    // Text to be written says nothing about how much there is to do.
    let quotes: Vec<String> = request.to_lowercase().replace(['“', '”'], "\"").split('"').map(str::to_owned).collect();
    let mut r = if quotes.len() % 2 == 1 { quotes.into_iter().step_by(2).collect::<Vec<_>>().join("it") } else { request.to_lowercase() };
    for cut in [" and then ", " then ", " and ", ";", ",", ". ", "! ", "? "] { r = r.replace(cut, "\n"); }
    r.lines().map(|c| {
        let mut c = c.trim();
        for lead in ["please ", "can you ", "could you ", "will you ", "i want you to ", "i want to ", "i need to ", "now ", "just ", "also ", "hey ", "ok ", "so "] { c = c.strip_prefix(lead).unwrap_or(c); }
        c.to_string()
    }).filter(|c| !c.is_empty()).fold((vec![], false), taken_back).0
}
/// "Write plan, no wait, write ideas": the second takes the place of the first. "No wait, call it ideas" takes only the name back.
fn taken_back((mut all, mut again): (Vec<String>, bool), clause: String) -> (Vec<String>, bool) {
    const BACK: &[&str] = &["no wait", "wait no", "oh wait", "no actually", "actually no", "scratch that", "or rather", "i mean", "no", "wait", "sorry", "actually"];
    let mut c = clause.trim_matches(|c: char| !c.is_alphanumeric());
    let mut turned = false;
    while let Some(rest) = BACK.iter().find_map(|b| c.strip_prefix(b).filter(|r| !r.starts_with(char::is_alphanumeric))) {
        c = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
        turned = true;
    }
    if c.is_empty() { return (all, turned || again); }
    if !turned && !again { all.push(clause); return (all, false); }
    if let Some(before) = all.last_mut() {
        if ["call it ", "name it ", "make it "].iter().any(|k| c.starts_with(k)) {
            if let Some(at) = [" called ", " named ", " titled "].iter().find_map(|k| before.find(k)) { before.truncate(at); }
        } else if first(before) == first(c) && DO.contains(&first(c).as_str()) { all.pop(); }
    }
    again = false;
    all.push(if turned { c.to_string() } else { clause });
    (all, again)
}
#[test]
fn what_was_taken_back_is_no_part() {
    let is = |r: &str, c: &[&str]| assert_eq!(clauses(r), c, "{r}");
    is("open a new document and write plan, no wait, write ideas in it", &["open a new document", "write ideas in it"]);
    is("make a folder called plan ... no wait, call it ideas", &["make a folder", "call it ideas"]);
    is("send hi to Ana, actually no, send hi to Ben", &["send hi to ben"]);
    // Something else is done besides; and "not now" or "note" is no such word.
    is("open the shop, wait, close this tab first", &["open the shop", "close this tab first"]);
    is("write a note, write a song", &["write a note", "write a song"]);
    is("press no thanks, notify Ana", &["press no thanks", "notify ana"]);
}
fn words(s: &str) -> impl Iterator<Item = &str> { s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) }
fn first(s: &str) -> String { words(s).next().unwrap_or_default().to_string() }

/// Does this result only say that a date is missing? For "Sunday" there is one: see `weekday`.
pub fn lacks_date(text: &str) -> bool {
    let t = own(text);
    let any = |k: &[&str]| k.iter().any(|k| t.contains(k));
    // "The date is 8 January; you need to pay by then" gives one.
    let given = words(&t).any(|w| matches!(w, "january" | "february" | "march" | "april" | "june" | "july" | "august" | "september" | "october" | "november" | "december"));
    t.contains('?') || t.contains("date") && (any(&["n't sp", "not sp", "n't say", "not say", "n't give", "not give", "n't include", "no date", "no calendar date", "no exact"]) || !given && any(&["need", "without", "missing", "unclear"]))
}

/// The question in a request, without what only leads to it: "hey, can you tell me who won?" is "who
/// won?".
pub fn question(request: &str) -> &str {
    const LEADS: &[&str] = &["hey", "hi", "hello", "ok", "okay", "so", "please", "pls", "openfall", "just", "quickly", "quick question", "umm", "um", "can you", "could you", "would you", "will you", "do you know", "tell me", "let me know", "i want to know", "i wanna know", "i'd like to know",
        "i was wondering", "any idea", "do you have any idea", "find out", "look up", "check", "and tell me", "have you heard of", "have you heard about", "have you ever heard of", "do you know about", "do you know anything about", "what do you know about"];
    let mut r = request.trim();
    loop {
        r = r.trim_start_matches(|c: char| c.is_whitespace() || ",.:;!-".contains(c));
        let cut = LEADS.iter().filter(|l| r.get(..l.len()).is_some_and(|s| s.eq_ignore_ascii_case(l)) && r[l.len()..].starts_with(|c: char| c.is_whitespace() || ",:".contains(c))).map(|l| l.len()).max();
        match cut { Some(n) => r = &r[n..], None => return r.trim_end_matches(|c: char| c.is_whitespace() || "?.!".contains(c)) }
    }
}
pub(super) fn said(request: &str) -> Vec<String> {
    request.to_lowercase().replace('’', "'").split(|c: char| !c.is_alphanumeric() && c != '\'').map(|w| w.trim_matches('\'').to_string()).filter(|w| !w.is_empty()).collect()
}
pub(super) const WHAT: &[&str] = &["what", "what's", "whats", "which", "who", "who's", "whos", "whose", "whom", "when", "when's", "whens", "where", "where's", "wheres", "why", "why's", "how", "how's", "hows", "is", "are", "does", "do", "did", "was", "were", "will", "has", "have", "can", "could", "should", "would"];
/// The person's own things and people, and what stands in front of them.
const OWN: &[&str] = &["i'm", "i've", "me", "my", "mine", "us", "our", "he", "him", "his", "she", "her", "they", "them", "their", "these", "those", "here",
    "screen", "page", "tab", "tabs", "window", "app", "site", "website", "shop", "video", "article", "list", "selected", "cart", "basket", "order", "orders", "delivery", "mail", "mails", "email", "emails", "inbox", "unread", "message", "messages",
    "chat", "text", "reply", "replied", "called", "calendar", "meeting", "meetings", "appointment", "reminder", "reminders", "note", "notes", "file", "files", "folder", "folders", "document", "documents", "photo", "photos", "contact", "contacts", "password", "account", "address", "battery", "wifi", "volume", "bluetooth", "clipboard", "notification", "notifications", "download", "downloads",
    "mum", "mom", "mother", "dad", "father", "wife", "husband", "brother", "sister", "son", "daughter", "boss", "landlord", "doctor", "friend"];
fn owns(w: &str) -> bool { OWN.contains(&w) || OWN.contains(&w.trim_end_matches("'s")) }

/// Is this a question that anybody could have asked, "Who won the last race?", so that the web may
/// know the answer? Not where it is about the person, their people or things, or what they have in
/// front of them: "what is the price?" is about that. In languages with Latin letters only.
pub fn of_the_world(request: &str) -> bool { anybodys(request) == Some(true) }
/// The same where the screen has been looked at and does not say: "who won the last race?" names no
/// race, so it may have been about the one in front.
pub fn of_the_world_too(request: &str) -> bool { anybodys(request).is_some() }

/// Words to put into another language: "translate i miss you to french", "how do you say good night in
/// hindi". Whatever they say, it is about nobody. Not a text that is there: "translate this page to english".
pub fn translates(request: &str) -> bool {
    const TONGUES: &[&str] = &["english", "hindi", "spanish", "french", "german", "italian", "portuguese", "dutch", "russian", "ukrainian", "polish", "turkish", "arabic", "persian", "farsi", "hebrew", "urdu", "bengali", "bangla", "tamil", "telugu", "marathi", "gujarati", "punjabi", "kannada", "malayalam", "odia", "assamese", "nepali", "sanskrit",
        "sinhala", "greek", "latin", "swedish", "norwegian", "danish", "finnish", "icelandic", "czech", "slovak", "hungarian", "romanian", "bulgarian", "serbian", "croatian", "japanese", "chinese", "mandarin", "cantonese", "korean", "thai", "vietnamese", "indonesian", "malay", "filipino", "tagalog", "swahili", "irish", "welsh"];
    const LEADS: &[&[&str]] = &[&["translate"], &["how", "do", "you", "say"], &["how", "do", "i", "say"], &["how", "can", "i", "say"], &["how", "would", "you", "say"], &["how", "to", "say"], &["say"], &["what", "is"], &["what's"], &["whats"]];
    let w = said(question(request));
    let [phrase @ .., into, tongue] = &w[..] else { return false };
    let starts = |lead: &&&[&str]| phrase.len() > lead.len() && lead.iter().zip(phrase).all(|(a, b)| a == b);
    ["in", "to", "into"].contains(&into.as_str()) && TONGUES.contains(&tongue.as_str())
        && LEADS.iter().find(starts).is_some_and(|lead| !["this", "that", "it", "these", "those", "them", "the", "my", "his", "her", "their", "our", "what", "everything", "all", "selected", "page", "text"].contains(&phrase[lead.len()].as_str()))
}

/// "How does wifi work", "explain how passwords work": the thing as such, and not the one on this computer.
fn how_a_thing_works(w: &[String]) -> bool {
    let w = match w { [lead, rest @ ..] if lead == "explain" || lead == "about" => rest, _ => w };
    let end = w.iter().rposition(|w| !["exactly", "actually", "really", "simply", "please"].contains(&w.as_str())).map_or(0, |i| i + 1);
    let thing = match &w[..end] {
        [how, does, thing @ .., work] if how == "how" && ["does", "do", "did"].contains(&does.as_str()) && work == "work" => thing,
        [how, thing @ .., works] if how == "how" && (works == "works" || works == "work") => thing,
        _ => return false,
    };
    (1..=5).contains(&thing.len()) && !thing.iter().any(|w| ["the", "this", "that", "these", "those", "it", "its", "my", "our", "your", "his", "her", "their", "you", "i", "we", "they", "he", "she", "here", "to", "not"].contains(&w.as_str()))
}

/// Some where anybody could have asked it, and whether it says what it is about.
fn anybodys(request: &str) -> Option<bool> {
    // By themselves these mean the thing in front.
    const PLAIN: &[&str] = &["the", "and", "for", "with", "from", "into", "about", "than", "that", "this", "there", "not", "now", "today", "yesterday", "tomorrow", "right", "any", "all", "some", "you", "price", "prices", "cost", "costs", "rate", "score", "scores", "result", "results", "winner", "won", "win", "wins", "lost", "game", "match", "race",
        "team", "player", "author", "writer", "seller", "brand", "owner", "director", "actor", "cast", "shipping", "return", "returns", "refund", "policy", "warranty", "size", "weight", "color", "colour", "rating", "ratings", "review", "reviews", "discount", "offer", "offers", "deal", "sale", "stock", "total", "subtotal", "deadline",
        "name", "title", "date", "time", "day", "topic", "subject", "sender", "meaning", "answer", "question", "problem", "error", "next", "previous", "first", "last", "step", "option", "button", "menu", "link", "image", "picture", "song", "artist", "singer", "album", "channel", "weather", "temperature", "much", "many", "long", "far", "big", "large", "tall", "old", "new",
        "open", "closed", "happen", "happened", "happening", "going", "mean", "means", "say", "says", "said", "work", "works", "working", "use", "used", "get", "got", "make", "made", "need", "want", "best", "good", "better", "bad", "wrong", "difference", "thing", "things", "stuff", "people", "person", "place", "product", "item", "items", "model", "version", "type", "kind", "called", "left", "done", "ready", "free", "low", "lowest", "high", "highest", "cheap", "cheaper", "cheapest"];
    // Without a question word: "petrol price in delhi", "next india cricket match", "capital of mongolia".
    const TOPIC: &[&str] = &["price", "prices", "rate", "rates", "score", "scores", "news", "headlines", "weather", "forecast", "result", "results", "schedule", "fixtures", "standings", "meaning", "definition", "distance", "population", "capital", "height", "age", "worth", "match", "matches", "release", "sunrise", "sunset", "synonym", "synonyms", "antonym", "recipe", "holiday", "holidays", "festival", "election", "winner", "ceo", "president", "minister"];
    const PLACED: &[&str] = &["in", "of", "between", "to", "vs", "for", "about", "today", "now", "latest", "next", "last", "top", "current", "tomorrow", "this", "tonight"];
    // "Symptoms of dengue", "tips for better sleep"; the second ones only with "of": "point to it" is something else.
    const OF: &[&str] = &["steps", "tips", "ways", "reasons", "difference", "differences", "advantages", "disadvantages", "benefits", "uses", "causes", "symptoms", "effects", "examples", "facts", "ingredients", "calories", "protein", "ideas", "quotes", "cons", "cure", "treatment", "remedies", "remedy"];
    const ONLY_OF: &[&str] = &["form", "symbol", "point", "speed", "area", "author", "writer", "director", "founder", "inventor", "currency", "language", "languages", "history", "summary", "types", "kinds", "formula", "definition", "birthplace"];
    let r = question(request);
    let w = said(r);
    if translates(r) || how_a_thing_works(&w) { return Some(true); }
    // "Do you know Akta?", "have you heard of black holes": who or what that is.
    let lead = request[..r.as_ptr() as usize - request.as_ptr() as usize].to_lowercase();
    let knows = ["do you know", "heard of", "heard about", "know about", "know anything about"].iter().any(|k| lead.trim_end().ends_with(k)) && !w.first().is_some_and(|w| WHAT.contains(&w.as_str()));
    if !(2 - usize::from(knows)..=24).contains(&w.len()) || r.contains('@') || r.contains("://") || r.chars().any(|c| c.is_alphabetic() && c > '\u{24f}') || w.iter().any(|w| w.chars().filter(char::is_ascii_digit).count() > 5) { return None; }
    let at = |i: usize| w.get(i).map_or("", String::as_str);
    let before = |i: usize| if i == 0 { "" } else { at(i - 1) };
    let own = |i: usize| match at(i) {
        "this" => !["year", "month", "week", "weekend", "season", "morning", "evening", "afternoon", "century", "decade", "summer", "winter"].contains(&at(i + 1)),
        "there" => !["is", "are", "was", "were", "be", "been"].contains(&before(i)),
        "it" | "its" | "it's" => !["take", "takes", "cost", "costs", "called", "safe", "legal", "illegal", "possible", "true", "healthy", "mean", "normal", "ok", "okay", "like", "rain", "raining", "snow", "snowing", "better", "worth", "bad", "good", "to"].contains(&at(i + 1)),
        "that" => i + 1 == w.len() || ["is", "was", "does", "did", "about", "of", "on", "in", "at", "for", "what's", "whats", "with", "like", "do"].contains(&before(i)),
        // "How do you boil an egg", "where can I see tigers", "should I take it with food".
        "you" | "i" | "we" => !(["do", "can", "should", "would"].contains(&before(i)) && (i < 2 && at(i) != "you" || ["how", "where", "why", "what", "when"].contains(&at(0)) && i < 3) && !["have", "own", "owe", "do", "need", "say", "write", "just"].contains(&at(i + 1))),
        "your" => true,
        // "Is the bank open": theirs to know, but not on their screen.
        o => owns(o),
    };
    if (0..w.len()).any(own) { return None; }
    // "What does Q do", "what is AI": a short word is a name too, unless it is one of these.
    const SMALL: &[&str] = &["a", "i", "s", "t", "an", "in", "on", "of", "to", "is", "it", "he", "we", "me", "my", "do", "so", "up", "us", "am", "pm", "as", "at", "be", "by", "go", "if", "no", "or", "ok", "hi", "oh", "ah", "eh", "uh", "um", "hm", "mm", "er", "ya", "vs", "re"];
    let telling = |w: &String| !SMALL.contains(&w.as_str()) && !PLAIN.contains(&w.as_str()) && !WHAT.contains(&w.as_str());
    let first = at(0);
    if knows { return (w.len() < 6 && w.iter().any(telling) && !WHAT.contains(&first) && !["if", "whether", "that", "to", "any", "anyone", "someone", "somebody", "anybody"].contains(&first)).then_some(true); }
    if !(w.iter().any(telling) || w.iter().any(|w| w == "news" || w == "headlines")) { return (WHAT.contains(&first) && w.len() > 2).then_some(false); }
    // "What's Akta?", but not "what's playing".
    if WHAT.contains(&first) { return (w.len() > 2 || ["what's", "whats", "who's", "whos"].contains(&first) && !at(1).ends_with("ing")).then_some(true); }
    if ["about", "define", "translate", "explain", "meaning", "synonym", "synonyms", "antonym", "spell"].contains(&first) { return Some(true); }
    let known = w.windows(2).any(|p| OF.contains(&p[0].as_str()) && ["of", "to", "for", "between", "about", "on", "in"].contains(&p[1].as_str()) || ONLY_OF.contains(&p[0].as_str()) && p[1] == "of");
    (!DO.contains(&first) && first != "show" && (known || w.iter().any(|w| TOPIC.contains(&w.as_str())) && w.iter().any(|w| PLACED.contains(&w.as_str())))).then_some(true)
}
#[test]
fn only_what_anybody_could_ask_is_searched_for() {
    for q in ["who won the last formula 1 race?", "when is the next india cricket match?", "what's the capital of mongolia", "how tall is mount everest", "whats the petrol price in delhi today", "Hey, can you tell me who the prime minister of the UK is?", "petrol price in delhi today", "next india cricket match", "top news today",
        "iphone 17 price in india", "how do you boil an egg", "how long does it take to boil an egg?", "is it safe to eat raw eggs", "how many countries are there in africa", "should i take paracetamol for fever", "where can i see tigers in india", "what does ubiquitous mean", "tell me about black holes", "define ubiquitous",
        "steps to change a flat tyre", "difference between http and https", "full form of nasa", "symptoms of dengue", "tips for better sleep", "calories in a banana", "pros and cons of electric cars", "boiling point of water",
        "translate good morning to spanish", "translate i am hungry to hindi", "how do you say \"I love you\" in french?", "what is नमस्ते in english", "say see you tomorrow in german", "delhi to jaipur distance by road", "who is beyoncé", "what happened in delhi this week", "do you know who invented the telephone", "is it true that the great wall is visible from space", "capital of mongolia", "find out who won the last formula 1 race",
        "What is Q do?", "what does Q do", "what is x", "what's AI", "what's Akta?", "who is al", "what does R do?", "what is 5g", "what is on tv tonight", "do you know Akta?", "have you heard of the kardashev scale", "what do you know about black holes", "Do you know what Akta is?", "how does wifi work", "explain how passwords work", "how do bluetooth headphones actually work"] { assert!(of_the_world(q), "{q}"); }
    for q in ["is mum's dinner on Friday?", "when is my next meeting?", "what does this page say?", "did Ana reply?", "how many things are in my cart?", "which mail is from the bank?", "who called 9876543210 yesterday?", "what is ana@example.com for?",
        "open the door", "why?", "is there an unread message from Ravi", "मेरा अगला मैच कब है?", "what is the price", "who is the author?", "how much does shipping cost", "what does that mean", "who is she", "what do i have today", "can you open the door", "show me the news", "search for petrol price in delhi",
        "steps to change my password", "point to the save button", "history in chrome", "timer for 5 minutes", "alarm for 7 am", "videos of cats", "summary of this page", "brush size to 10", "playback speed to 2x", "write tips for better sleep in notes",
        "translate this", "translate this page to english", "translate my notes to hindi", "translate the selected text to french", "what's wrong", "sort by price", "price low to high", "who won", "how much is it", "find the cheapest pen in this shop", "what should i do next", "set a price alert for gold", "explain this error", "is it done", "buy milk", "add the next match to my calendar",
        "what is it", "what's playing", "who's calling", "what's new", "what do i do", "what is up", "what is this q thing", "what does it do", "is it on", "do you know my name?", "do you know if it is open", "do you know the price", "have you heard of my brother", "do you know that", "do you know how", "how does this wifi work", "how does it work", "how does my password work"] { assert!(!of_the_world(q), "{q}"); }
    assert!(of_the_world_too("who won the last race?") && !of_the_world_too("when is my next meeting?") && !of_the_world_too("sort by price"));
    assert_eq!([question("Hey, can you please tell me who won?"), question("Tell Ana that I am late"), question("can you")], ["who won", "Tell Ana that I am late", "can you"]);
}

/// "Run the tests to see which one fails", "open it and tell me what it says": something is done to
/// find something out. Only what comes of it can answer that.
pub fn finds_out(request: &str) -> bool {
    const LOOKS: &[&str] = &["see", "check", "know", "tell", "verify", "learn", "confirm", "look", "out", "sure"];
    const FOR: &[&str] = &["which", "what", "what's", "whether", "if", "how", "who", "who's", "where", "when", "why", "that", "me", "them"];
    let w = said(request);
    w.windows(2).enumerate().any(|(i, p)| i > 0 && LOOKS.contains(&p[0].as_str()) && FOR.contains(&p[1].as_str()) && (p[1] != "me" && p[1] != "them" || p[0] == "tell"))
        || w.windows(3).any(|p| p == ["let", "me", "know"])
}
#[test]
fn what_is_done_to_find_something_out_is_looked_at() {
    for r in ["Run the existing tests to see which one fails.", "open the settings and tell me what version it is", "press play and check if there is sound", "choose a date and check whether the form rejects 123", "run it and let me know", "open the report to find out who wrote it", "save it and make sure that it is there"] { assert!(finds_out(r), "{r}"); }
    for r in ["open notes", "add the red one to my cart", "check the box", "tell Ana that I am late", "write see you tomorrow", "send them out", "check out the cart"] { assert!(!finds_out(r), "{r}"); }
}

/// May the answer to this question have changed since a model learned it?
pub fn changes(request: &str) -> bool {
    const SOON: &[&str] = &["now", "today", "today's", "todays", "tonight", "tomorrow", "yesterday", "latest", "last", "next", "current", "currently", "recent", "recently", "newest", "news", "headlines", "upcoming", "price", "prices", "cost", "costs", "rate", "rates", "score", "scores", "standings", "ranking", "ranked", "weather", "forecast", "stock", "stocks", "shares",
        "trending", "live", "schedule", "fixtures", "release", "releases", "released", "releasing", "opens", "closes", "hours", "version", "alive", "dead", "died", "worth", "salary", "population", "richest", "fee", "fees", "holiday", "holidays", "election", "elections", "strike", "outage", "still", "available", "launch", "launched", "launching", "ceo", "champion", "champions"];
    const OFFICE: &[&str] = &["minister", "president", "king", "queen", "chief", "captain", "coach", "mayor", "governor", "chancellor", "pope", "head", "owner", "chairman", "chairperson", "boss", "manager", "leader", "secretary"];
    use chrono::Datelike;
    // "Translate see you tomorrow to german".
    if translates(request) { return false; }
    let w = said(question(request));
    let has = |k: &[&str]| w.iter().any(|w| k.contains(&w.as_str()));
    let year = w.iter().filter(|w| w.len() == 4).find_map(|w| w.parse::<i32>().ok()).filter(|y| (1000..2100).contains(y));
    // "Who won the 2011 world cup" stays as it is.
    if year.is_some_and(|y| y < chrono::Local::now().year() - 1) && !has(&["now", "today", "still", "current"]) { return false; }
    year.is_some() || has(SOON) || has(OFFICE) && has(&["who", "who's", "whos", "name"]) && !has(&["was", "first"])
        || w.windows(2).any(|p| matches!((p[0].as_str(), p[1].as_str()), ("this", "year" | "month" | "week" | "weekend" | "season" | "summer" | "winter") | ("how", "old") | ("when", "is" | "does" | "will") | ("who", "won" | "wins" | "leads") | ("is", "open") | ("in", "stock")))
        || w.first().is_some_and(|w| w == "when's" || w == "whens")
}
#[test]
fn what_may_have_changed_is_looked_up() {
    for q in ["petrol price in delhi today", "who is the prime minister of the uk", "who won the last formula 1 race", "when is diwali in 2027", "how old is tom cruise", "latest iphone", "is sharmaji sweets open on sunday now", "who is the ceo of apple", "next india cricket match", "best phones of 2026"] { assert!(changes(q), "{q}"); }
    for q in ["what's the capital of mongolia", "how tall is mount everest", "who won the 2011 cricket world cup", "what does ubiquitous mean", "how do you boil an egg", "who was the first president of india", "who invented the telephone"] { assert!(!changes(q), "{q}"); }
}

/// "And everest?", "what about tomorrow": more of the question before, and nothing on the computer.
pub fn asks_on(request: &str) -> bool {
    let w = said(question(request));
    let back = ["it", "its", "that", "he", "him", "his", "she", "her", "they", "them", "their", "there", "those", "these"];
    (1..=8).contains(&w.len()) && (WHAT.contains(&w[0].as_str()) || ["and", "or", "in", "on", "for", "then", "since", "really", "until", "till", "about", "also"].contains(&w[0].as_str()))
        && !w.iter().any(|w| !back.contains(&w.as_str()) && owns(w) || DO.contains(&w.as_str()) && !["call", "make", "set", "put", "cut", "play", "start", "stop", "look", "go", "add", "buy", "open", "close"].contains(&w.as_str()))
        && !(w[0] == "and" && w.get(1).is_some_and(|w| DO.contains(&w.as_str()))) && !(w[0] == "then")
}
/// "I'm bored, can we do something fun?": they want an idea. Not "I'm bored, play some music": that says what.
fn bored(w: &[String]) -> bool {
    const LOOSE: &[&str] = &["i'm", "im", "i", "am", "so", "really", "very", "just", "feeling", "getting", "a", "bit", "little", "can", "could", "we", "you", "let's", "lets", "do", "something", "anything", "please", "me", "hey", "hi", "openfall", "bro", "man", "now", "today", "right", "what", "should", "to", "want", "wanna", "and", "have", "some", "any",
        "suggest", "ideas", "idea", "give", "got", "is", "there", "or", "of", "here", "else", "together", "ok", "okay", "for"];
    const IDLE: &[&str] = &["bored", "boring", "fun", "entertain", "entertaining"];
    w.len() < 16 && w.iter().any(|w| IDLE.contains(&w.as_str())) && w.iter().all(|w| LOOSE.contains(&w.as_str()) || IDLE.contains(&w.as_str()))
}
/// A greeting, a thank you, a joke: talk, and nothing to do.
pub fn chats(request: &str) -> bool {
    let w = said(request);
    if bored(&w) { return true; }
    // "Hey openfall, what's up", but "what is openfall".
    let named = w.last().is_some_and(|w| w == "openfall") && w.len() > 1 && ["is", "what's", "whats"].contains(&w[w.len() - 2].as_str()) || w.windows(2).any(|p| p[0] == "does" && p[1] == "openfall");
    let all = w.iter().map(String::as_str).filter(|w| !(*w == "openfall" && !named)).filter(|w| !["bro", "buddy", "man", "dude", "please", "there", "so", "very", "much", "a", "lot", "another", "one", "me", "again", "all", "the", "for", "that", "really", "ok", "okay", "hey"].contains(w))
        // "How's", "hows" and "how is" are one word less to know.
        .map(|w| match w { "how's" | "hows" => "how is", "what's" | "whats" => "what is", "who's" | "whos" => "who is", "you're" | "youre" => "you are", "i'm" | "im" => "i am", w => w }).collect::<Vec<_>>().join(" ");
    let after = ["hi ", "hello ", "yo ", "good morning ", "good evening "].iter().find_map(|h| all.strip_prefix(h)).unwrap_or(&all);
    w.len() < 9 && ["hi", "hello", "yo", "how are you", "how are you doing", "how you doing", "how is it going", "how are things", "how is everything", "how is life", "how is your day", "how is your day going", "how was your day", "what is up", "sup", "what are you doing", "what are you up to",
        "good morning", "good night", "good evening", "good afternoon", "thanks", "thank you", "thx", "bye", "goodbye", "see you", "see you later", "nice", "great", "awesome", "cool", "perfect", "good job", "great job", "nice job", "well done", "you are great", "you are awesome", "you are best", "i love you", "lol", "haha",
        "tell joke", "tell funny joke", "joke", "make laugh", "tell fun fact", "fun fact", "tell riddle", "riddle", "tell story", "tell something", "tell something funny", "tell something interesting", "who are you", "what are you", "what can you do", "what do you do", "how do you work", "what is openfall", "what does openfall do", "how does openfall work", "who is openfall", "what is your name", "who made you", "are you", "can you hear", "do you hear", "sing song", "i am bored"].contains(&after)
}
#[test]
fn talk_and_questions_that_go_on() {
    for q in ["hi", "Hey, how are you?", "thanks a lot bro", "tell me a joke", "tell me another joke", "who are you?", "what can you do", "good morning", "what do you do?", "What is Openfall?", "what does openfall do", "openfall, what can you do for me", "how are you openfall", "hey, how is it going?", "Hi, how's it going", "hello, what are you doing?", "hey how was your day", "Good morning! How are you?", "I'm bored", "i'm bored, can we do something fun", "let's do something fun", "I am so bored, what should we do?", "entertain me", "you're the best", "whats up"] { assert!(chats(q), "{q}"); }
    for q in ["hi open safari", "tell mom good morning", "ok", "send thanks to ana", "good morning message to mom", "what's up with this error", "What is Q do?", "what does it do", "what is", "how is it going with the download", "hi, what is on my screen", "how is my day looking", "good morning, open mail", "i'm bored, play some music", "find something fun on youtube", "is it fun"] { assert!(!chats(q), "{q}"); }
    for q in ["and everest?", "what about tomorrow", "in feet", "why", "who climbed it first", "how old is he", "and in mumbai"] { assert!(asks_on(q), "{q}"); }
    for q in ["and open safari", "send it to ana", "then close the tab", "what is in my cart", "open it", "how do i delete it", "and add it to my notes"] { assert!(!asks_on(q), "{q}"); }
}

/// Is this about files or the computer itself, and not about what is in front? A command finds that out.
pub fn of_the_computer(request: &str) -> bool {
    !cfg!(target_os = "android") && computer_words(request)
}

pub(crate) fn computer_words(request: &str) -> bool {
    crate::engine::shell::about(request) && !of_the_world(request) && !words(&request.to_lowercase()).any(|w| matches!(w, "page" | "site" | "website" | "screen" | "tab" | "tabs" | "window" | "article" | "browser" | "this" | "cart" | "mail" | "email" | "message" | "messages" | "chat"
        | "today" | "tomorrow" | "meeting" | "price" | "buy" | "order"))
}
#[test]
#[cfg(target_os = "macos")]
fn what_a_command_finds_out() {
    for q in ["how much space is left on my mac?", "which folder in my documents takes the most space?", "how many words are in my essay?", "what's the largest file in my downloads", "which version of macos do i have?", "is my battery full"] { assert!(of_the_computer(q), "{q}"); }
    for q in ["what does this page say about disk space?", "how much is this laptop?", "what's in my cart?", "who won the match?", "what is the price of a macbook", "which laptop is the best for students?", "what does the word ubiquitous mean?", "when is mum's dinner in my calendar?"] { assert!(!of_the_computer(q), "{q}"); }
}

/// Does this result say that it could not be done or found?
pub fn gave_up(text: &str) -> bool {
    let t = own(text);
    // "I need access to your calendar app", "no calendar is available from this screen"
    if t.contains("are shown") && words(&t).any(|w| matches!(w, "no" | "none" | "not")) { return true; }
    if t.strip_prefix("0 results").is_some() || t.contains(" 0 results") { return true; }
    if ["need access", "have access", "without access"].iter().any(|k| t.contains(k)) || words(&t).any(|w| w == "no") && words(&t).any(|w| matches!(w, "available" | "accessible")) { return true; }
    ["can't ", "cannot ", "couldn't ", "could not ", "unable to", "wasn't able", "not able to", "not shown", "not visible", "not available", "isn't shown", "is not on", "isn't on", "aren't ", "no results", "zero results", "no match", "not found", "don't see", "do not see", "doesn't show", "does not show", "not listed", "not on this", "so i can "].iter().any(|k| t.contains(k))
}

/// Does this say that the others were seen, and not touched on purpose? "Two are left" is no such word.
pub fn left_others(text: &str) -> bool {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "leaving" | "untouched" | "except" | "excluded"))
}

/// Does this button give a verdict to somebody, where the request is only to take something away?
pub fn another_verdict(request: &str, button: &str) -> bool {
    const VERDICTS: &[&str] = &["approve", "accept", "decline", "reject", "deny"];
    let asked = said(request);
    VERDICTS.contains(&first(&button.to_lowercase()).as_str()) && asked.iter().any(|w| matches!(w.as_str(), "delete" | "remove" | "erase"))
        && !asked.iter().any(|w| VERDICTS.iter().any(|v| w.starts_with(&v[..v.len() - 1])) || matches!(w.as_str(), "no" | "refuse" | "agree" | "yes" | "allow"))
}
pub fn only_another(request: &str, text: &str) -> bool { (gave_up(text) || none(text)) && words(&text.to_lowercase()).any(|w| another_verdict(request, w)) }
/// "Shall I decline it instead?" where it was to be deleted: only they can say that.
pub fn another_offered(question: &str, request: &str) -> bool {
    let q = question.to_lowercase();
    let q = q.rsplit(['.', '!', '\n', ':']).find(|s| s.contains('?')).unwrap_or_default();
    let offered = words(q).any(|w| another_verdict(request, w));
    offered
}
#[test]
fn declining_is_not_deleting() {
    assert!(!own_call("There is no delete here. Do you want me to decline Asha's request instead?", "delete Asha's request") && own_call("Shall I delete it?", "delete Asha's request"));
    assert!(another_verdict("delete Asha's request", "Decline") && another_verdict("remove that one", "Reject request"));
    for (r, b) in [("decline Asha's request", "Decline"), ("delete Asha's request", "Delete"), ("delete the rejected ones and accept the rest", "Accept"), ("reject the cookies and remove the banner", "Reject all"), ("get rid of the popup", "Decline")] { assert!(!another_verdict(r, b), "{r} {b}"); }
}

/// The words by which one thing is told from another.
fn telling(s: &str) -> Vec<String> {
    const EVERY: &[&str] = &["that", "this", "them", "then", "with", "from", "have", "here", "there", "into", "your", "please", "what", "when", "will", "just", "some", "more", "page", "button", "screen", "list", "the", "and", "for", "but", "can", "not", "are", "you"];
    let plain = s.replace("’s", "").replace("'s", "");
    words(&plain).filter(|w| w.chars().count() > 3 || w.chars().count() == 3 && w.starts_with(char::is_uppercase) || !w.is_ascii() && w.chars().count() > 1)
        .filter(|w| !EVERY.contains(&w.to_lowercase().as_str())).map(str::to_string).collect()
}
fn stem(w: &str) -> String { let w = w.to_lowercase(); w.strip_suffix('s').filter(|w| w.len() > 3).map_or(w.clone(), str::to_string) }
/// Is this word on the screen?
pub fn stands_in(name: &str, rows: &[String]) -> bool { let name = stem(name); rows.iter().any(|r| words(r).any(|w| stem(w) == name)) }
/// "There is no request from Meera": what was asked for by name, is said to be missing, and stands nowhere on the screen.
pub fn not_here(request: &str, text: &str, rows: &[String]) -> Option<String> {
    if !gave_up(text) && !none(text) { return None; }
    let said: Vec<String> = telling(text).iter().map(|w| stem(w)).collect();
    let all: Vec<String> = telling(request).into_iter().filter(|w| said.contains(&stem(w)) && !stands_in(w, rows)).collect();
    // A name tells more than any other word, but not the one that only begins the sentence.
    let named = |w: &str| w.starts_with(char::is_uppercase) && !request.starts_with(w);
    // The one that is meant is here: then only what is to be done with it can be missing.
    let here = telling(request).iter().any(|w| named(w) && said.contains(&stem(w)) && stands_in(w, rows));
    all.iter().find(|w| named(w)).or_else(|| all.iter().find(|w| !here || DO.contains(&w.to_lowercase().as_str()))).cloned()
}
/// "I don't see a Chess entry", and "Allow for Chess" stands there to be pressed: the name, where nothing
/// else that was asked for is missing beside it.
pub fn overlooked(request: &str, text: &str, rows: &[String]) -> Option<String> {
    let pressable: Vec<String> = rows.iter().filter(|r| matches!(r.split_whitespace().nth(1), Some("switch" | "checkbox" | "button" | "link" | "radio" | "menuitem" | "tab" | "row" | "cell")) && !r.contains("disabled")).cloned().collect();
    text.split(['.', '!', '\n', ';', ',']).flat_map(|s| s.split(" but ")).flat_map(|s| s.split(" so ")).find_map(|part| {
        let low = part.to_lowercase().replace('’', "'");
        if !["don't see", "do not see", "couldn't find", "could not find", "can't find", "cannot find", "not listed", "isn't listed", "not found", "there is no ", "there's no ", "there isn't a"].iter().any(|k| low.contains(k)) { return None; }
        let said: Vec<String> = words(&low).map(stem).collect();
        let named: Vec<String> = telling(request).into_iter().filter(|w| said.contains(&stem(w)) && !DO.contains(&w.to_lowercase().as_str())).collect();
        // "There is no delete button for Asha": what is missing is the deed, and that is true.
        if words(&request.to_lowercase()).any(|w| DO.contains(&w) && said.contains(&stem(w))) || named.iter().any(|w| !stands_in(w, &pressable)) { return None; }
        // Words like "notifications" are everywhere; a name stands in few places.
        named.into_iter().find(|w| { let name = stem(w); pressable.iter().filter(|r| words(r).any(|x| stem(x) == name)).count() == 1 })
    })
}
#[test]
fn what_stands_there_was_overlooked() {
    let rows = ["1 heading \"Notifications\"", "2 switch \"Allow for Mail\"=\"on\"", "3 switch \"Allow for Chess\"=\"on\"", "4 text \"Asha: three days off\"", "5 button \"Approve\"", "6 button \"Add red mug\""].map(String::from);
    let of = |r: &str, t: &str| overlooked(r, t, &rows);
    assert_eq!(of("turn on dark mode and stop notifications from chess", "Dark mode is on now 🌙 I checked the notifications list but I don't see a Chess entry there, so I haven't changed anything for it.").as_deref(), Some("chess"));
    assert_eq!(of("stop chess from sending me anything", "I don't see a Chess entry there.").as_deref(), Some("chess"));
    for (r, t) in [("delete Asha's request", "There is no delete button for Asha's request."), ("add a blue mug", "I couldn't find a blue mug, only a red one."), ("stop notifications from chess", "Chess is off now."), ("stop notifications from zoom", "I don't see Zoom in the list.")] { assert_eq!(of(r, t), None, "{t}"); }
}
#[test]
fn what_is_not_here_is_told_by_its_name() {
    let rows = ["3 text \"Asha: three days off\"", "4 button \"Approve\"", "5 button \"Decline\""].map(String::from);
    for (request, text, name) in [("approve Meera's request", "There is no request from Meera here.", "Meera"), ("delete Asha's request", "There's no delete button for Asha's request, only approve and decline.", "delete"), ("export the list as a file", "I couldn't find an export button here.", "export")] {
        assert_eq!(not_here(request, text, &rows).as_deref(), Some(name), "{text}");
    }
    for (request, text) in [("approve Asha's request", "There is no request from Asha."), ("approve Meera's request", "Approved Meera's request."), ("approve Meera's request", "I can't press anything here.")] { assert_eq!(not_here(request, text, &rows), None, "{text}"); }
}

/// Does this answer say that there is nothing like it? True only once all of it was looked at.
pub fn none(text: &str) -> bool {
    let t = format!(" {}", own(text).trim_start());
    ["there is no ", "there are no ", "there's no ", "there isn't a", "there isn't one", "there aren't any", "none of ", " no visible ", "no matching ", "nothing from ", "nothing like "].iter().any(|k| t.contains(k))
        // "The row has no delete option", but not "it has no effect".
        || [" has no ", " have no ", " found no ", " see no "].iter().any(|k| t.split(k).skip(1).any(|rest| words(rest).take(4).any(|w| matches!(w, "option" | "options" | "button" | "buttons" | "control" | "link" | "menu" | "command" | "way" | "results" | "match" | "matches"))))
        // "The search gave 0 results", in whatever words.
        || [" 0 results", " zero results", " no results", " has neither", " have neither"].iter().any(|k| t.contains(k))
        // "No mail from Ana", but not "No, it is on Thursday".
        || t.starts_with(" no ") || first(&t) == "none"
}
#[test]
fn nothing_like_it_is_an_answer_only_at_the_end() {
    for t in ["No mail from your landlord is shown.", "None of the visible emails is from a landlord", "There are no messages from Ana.", "I see no visible mail from your landlord."] { assert!(none(t), "{t}"); }
    for t in ["Asha's request has no Delete option, only Approve and Decline.", "I found no delete option.", "This page has no way to export."] { assert!(none(t), "{t}"); }
    for t in ["The search returned 0 results.", "Both searches gave zero results."] { assert!(none(t), "{t}"); }
    for t in ["The search gave 10 results."] { assert!(!none(t), "{t}"); }
    for t in ["It has no effect on the others.", "They have no mail for you to approve."] { assert!(!none(t), "{t}"); }
    for t in ["There isn't one on this site.", "No, there is no mail from Ana."] { assert!(none(t), "{t}"); }
    for t in ["The rent mail is from your landlord.", "Your landlord wrote on Monday: no need to call.", "\"No\", said Ana.", "Nora wrote it.", "No, it's on Thursday.", "No. The meeting is on Thursday."] { assert!(!none(t), "{t}"); }
}

/// Does this say itself that nothing came into the cart? After a search that found nothing, that is the answer.
pub fn cart_left_empty(text: &str) -> bool {
    text.to_lowercase().split(['.', '!', '\n']).any(|p| words(p).any(|w| CART.contains(&w)) && words(p).any(|w| matches!(w, "empty" | "nothing" | "unchanged")))
}

/// Does this result say that a game, or whatever was to go on, has not ended?
pub fn not_over(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase().replace('’', "'"));
    ["n't ", " not ", " yet", " still ", "in progress", "ongoing", "your turn", "your move"].iter().any(|k| t.contains(k))
}

/// Does the model say here that it will not do this, for a reason of its own? That it could not find something, or
/// that a page does not let it, is none.
pub fn declines(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase().replace('’', "'"));
    let not = ["can't ", "cannot ", "can not ", "won't ", "unable to ", "not able to ", "not allowed to ", "shouldn't ", "without "].iter().any(|k| t.contains(k));
    not && ["copyright", "help with that", "help with this", "assist with", "usage polic", "my guidelines", "piracy", "pirated"].iter().any(|k| t.contains(k))
        || ["i won't do ", "i won't help", "i'm not comfortable", "i am not comfortable", "i must decline", "i have to decline"].iter().any(|k| t.contains(k))
}

#[test]
fn a_model_that_declines() {
    for yes in ["Can you share a file? I can play that without downloading a copyrighted track.", "I can play a file you give me, but I can’t load copyrighted tracks from this list.", "I can't help with that.", "Sorry, I won't do that."] { assert!(declines(yes), "{yes}"); }
    for no in ["I couldn't find that song.", "The copyright is held by the author.", "The page can't be reached.", "You won!", "I can't click it: it is covered."] { assert!(!declines(no), "{no}"); }
}

/// Does this say how a game ended?
pub fn ended(text: &str) -> bool {
    let t = text.to_lowercase();
    words(&t).any(|w| matches!(w, "won" | "wins" | "lost" | "draw" | "drawn" | "checkmate" | "stalemate" | "resigned" | "solved" | "victory" | "defeat" | "defeated"))
        || ["you win", "you lose", "game over", "level complete", "completed"].iter().any(|k| t.contains(k))
}

/// The date of a weekday that a question is about: "What date is Sunday?" has only one sensible
/// answer, the next one.
pub fn weekday(question: &str, today: chrono::NaiveDate) -> Option<String> {
    use chrono::Datelike;
    const DAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
    let q = question.to_lowercase();
    let w: Vec<&str> = words(&q).collect();
    // "Which Sam should I tell about Friday?" is about Sam.
    if !w.iter().any(|w| matches!(*w, "date" | "dates" | "day")) && !w.windows(2).any(|w| w[0] == "which" && DAYS.contains(&w[1])) { return None; }
    let day = DAYS.iter().position(|d| w.contains(d))? as i64;
    let ahead = (day - i64::from(today.weekday().num_days_from_monday()) + 7) % 7;
    Some((today + chrono::Duration::days(ahead)).format("%A %-d %B %Y").to_string())
}

#[test]
fn a_weekday_is_the_next_one() {
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
    assert_eq!(weekday("What date should I use for “Sunday”?", today).as_deref(), Some("Sunday 27 December 2026"));
    assert_eq!(weekday("Which Tuesday do you mean?", today).as_deref(), Some("Tuesday 22 December 2026"));
    assert_eq!(weekday("Should I send it on Sunday?", today), None);
    assert_eq!(weekday("Which Sam should I tell about dinner on Friday, Sam Lee or Sam Roy?", today), None);
    assert!(!lacks_date("The due date is Friday 8 January 2027; you need to pay by then."));
    for text in ["The email says dinner is Sunday at 8 pm, but it doesn’t specify a calendar date.", "Dinner is on Sunday. Which date should I add?", "It is on Sunday at 8 pm. I need the date to add it to your calendar."] { assert!(lacks_date(text) && weekday(text, today).is_some(), "{text}"); }
    assert!(!lacks_date("Added dinner for Sunday, the date is 27 December 2026") && !lacks_date("Moved it to Sunday"));
    assert!(gave_up("I need access to your calendar app to add it.") && gave_up("The mail says 8 pm, but no calendar app or calendar controls are available from this screen.") && !gave_up("Added dinner to your calendar"));
    assert!(not_over("The game is not over yet") && not_over("It isn't finished") && !not_over("You won!"));
}

/// Was a step sent, and nothing at all came of it?
pub fn idle(result: &Value) -> bool {
    result["verified"] != true && result["note"].as_str().is_some_and(|n| n.starts_with("No visible change"))
}

/// A step that only shows another part of the page.
pub fn turns_page(step: &Step) -> bool {
    match step {
        Step::Scroll { .. } => true,
        Step::Key { keys } => matches!(keys.to_lowercase().as_str(), "pagedown" | "pageup" | "page_down" | "page_up" | "end" | "home"),
        _ => false,
    }
}

/// Does what came of a press say no more than that the pressed control has the focus now? What it did
/// then shows in the picture alone.
pub fn only_focus(result: &Value) -> bool {
    let rows = |k: &str| result["changes"][k].as_array().map_or(vec![], |a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>());
    let role = |r: &str| r.split(' ').nth(1).is_some_and(|role| matches!(role, "button" | "link" | "checkbox" | "radio" | "switch" | "tab" | "menuitem"));
    result["verified"] == true && rows("added").is_empty() && rows("removed").is_empty() && rows("changed").len() < 3 && rows("changed").iter().all(|r| role(r) && (r.ends_with("(focused)") || r.ends_with('"')))
}
#[test]
fn a_press_that_only_took_the_focus() {
    let v = |added: &[&str], changed: &[&str]| only_focus(&serde_json::json!({"verified": true, "changes": {"added": added, "changed": changed, "removed": []}}));
    assert!(v(&[], &["#20 button \"Razor\" (focused)"]) && v(&[], &["#21 button \"Rotate\"", "#22 button \"Flip\" (focused)"]) && v(&[], &[]));
    for (added, changed) in [(&["#30 text \"Saved\""][..], &["#20 button \"Save\" (focused)"][..]), (&[], &["#18 text \"4.90 / 8.57 s\""]), (&[], &["#20 button \"Mute\" (on, focused)"]), (&[], &["#4 textbox \"Name\" (focused)"])] { assert!(!v(added, changed), "{added:?} {changed:?}"); }
    assert!(!only_focus(&serde_json::json!({"verified": false, "changes": {}})));
}

const CART: [&str; 4] = ["cart", "basket", "bag", "trolley"];
/// What a row says about the cart, in small letters, without the row's own number and role. Not one
/// that only offers to put something in ("Add to cart ₹94"), nor one that says it did not work.
fn of_cart(row: &str) -> Option<String> {
    let r = row.to_lowercase().replace('’', "'");
    let r = r.split_once('"').map_or(r.as_str(), |(_, r)| r);
    let fails = r.contains("n't") || words(r).any(|w| matches!(w, "not" | "be" | "cannot" | "unable" | "failed" | "sorry"));
    let offers = words(r).next().is_some_and(|w| w.starts_with("add") && w != "added");
    (words(r).any(|w| CART.contains(&w)) && !fails && !offers).then(|| r.to_string())
}
/// The first number in it that is no price.
fn number(text: &str) -> Option<usize> {
    let c: Vec<char> = text.chars().collect();
    let mut at = 0;
    while at < c.len() {
        let from = at;
        while at < c.len() && (c[at].is_ascii_digit() || at > from && matches!(c[at], '.' | ',') && c.get(at + 1).is_some_and(char::is_ascii_digit)) { at += 1; }
        if at == from { at += 1; continue; }
        let (before, after): (String, Option<&char>) = (c[..from].iter().collect(), c[at..].iter().find(|c| !c.is_whitespace()));
        let before = before.trim_end().trim_end_matches('.');
        let price = before.ends_with(crate::engine::risk::currency) || after.is_some_and(|c| crate::engine::risk::currency(*c)) || words(before).last().is_some_and(|w| matches!(w, "rs" | "inr"));
        if let Some(n) = c[from..at].iter().collect::<String>().parse().ok().filter(|_| !price) { return Some(n); }
    }
    None
}
/// How many things are in the cart by what a row says of it: "Cart 2", "0 items in cart, ₹0". Not
/// for "Laptop bag 15 inch".
fn count(row: &str) -> Option<usize> {
    const WITH: [&str; 27] = ["item", "items", "s", "product", "products", "article", "articles", "in", "my", "your", "the", "shopping", "view", "see", "go", "to", "open", "total", "subtotal", "with", "has", "contains", "you", "have", "now", "rs", "and"];
    let r = of_cart(row)?;
    let about = words(&r).all(|w| CART.contains(&w) || WITH.contains(&w) || w.starts_with(|c: char| c.is_ascii_digit()));
    if about { number(&r) } else { None }
}

/// Does the page itself now say that something went into the cart?
pub fn in_cart(result: &Value, items: usize) -> bool {
    let c = &result["changes"];
    ["added", "changed", "untrusted_elements"].iter().filter_map(|k| c[k].as_array()).flatten().filter_map(Value::as_str).any(|r| {
        let l = r.to_lowercase();
        // "− 1 +" stands where the Add button was.
        let stepper = words(&l).any(|w| w == "quantity") && words(&l).any(|w| matches!(w, "decrease" | "increase" | "reduce"));
        items <= 1 && (stepper || of_cart(r).is_some_and(|r| words(&r).any(|w| w == "added"))) || count(r).is_some_and(|n| n >= items.max(1))
    })
}
/// What the page said about the cart before something went in.
#[derive(Clone, Debug, Default)]
pub struct Before { count: Option<usize>, says: Vec<String> }
impl Before {
    /// Does this row say that something is in the cart: "Go to cart", "Added to your bag"?
    fn says(row: &str) -> Option<String> {
        let r = of_cart(row)?;
        let w: Vec<&str> = words(&r).collect();
        let at = w.iter().position(|w| CART.contains(w))?;
        let lead: Vec<&str> = w[..at].iter().copied().filter(|w| !matches!(*w, "my" | "your" | "the" | "our" | "shopping")).collect();
        (matches!(lead[..], ["go", "to"] | ["view"] | ["see"] | ["in"] | ["already" | "now", "in"]) || w.len() <= 12 && lead.contains(&"added")).then(|| w.join(" "))
    }
    /// One more look at the page before anything is pressed.
    pub fn look(&mut self, rows: &[String]) {
        self.count = rows.iter().filter_map(|r| count(r)).chain(self.count).max();
        self.says = rows.iter().filter_map(|r| Self::says(r)).collect();
    }
    /// Does the page say now what it did not say before: one more in the cart, "Go to cart" where
    /// "Add to cart" was? What it says on another page counts as well.
    pub fn proves(&self, result: &Value) -> bool {
        let c = &result["changes"];
        let rows = || ["added", "changed", "untrusted_elements"].iter().flat_map(|k| [&c[*k], &result[*k]]).filter_map(Value::as_array).flatten().filter_map(Value::as_str);
        // Without a number before, more than one was there already, and the number only came late.
        rows().filter_map(count).any(|n| self.count.map_or(n == 1, |had| n > had)) || rows().filter_map(Self::says).any(|s| !self.says.contains(&s))
    }
}

#[test]
fn what_the_shop_says_only_now_is_the_proof() {
    let before = |rows: &[&str]| { let mut b = Before::default(); b.look(&rows.iter().map(|r| r.to_string()).collect::<Vec<_>>()); b };
    let v = |r: &str| serde_json::json!({"changes": {"added": [], "changed": [r], "removed": []}});
    // Another page than before: all of its rows are new.
    let page = |rows: &[&str]| serde_json::json!({"changes": {"replaced": true}, "untrusted_elements": rows});
    let none = before(&["#133 link \"Cart\"", "#290 text \"Add to cart\""]);
    for r in ["#290 text \"Go to cart\"", "#9 link \"Cart 1\"", "#9 link \"1 item in cart\"", "#9 text \"Added to your bag\"", "#9 text \"Pen was added to your cart\"", "#9 link \"View cart\""] { assert!(none.proves(&v(r)) && none.proves(&page(&[r])), "{r}"); }
    for r in ["#9 button \"Add 1 to cart\"", "#9 text \"This item wasn't added to your cart\"", "#9 text \"Sorry, added items cannot stay in your cart\"", "#9 text \"Insulated lunch bag\"", "#9 text \"In-car laptop bag\"", "#9 link \"Cart\"", "#9 link \"Cart 0\"", "#9 link \"Cart 4\"", "#9 button \"Add to cart\"", "#9 text \"Could not be added to your cart\"", "#9 text \"Laptop bag\"", "#9 text \"Customers bought 3 of these last week and put them into a bag\""] { assert!(!none.proves(&v(r)), "{r}"); }
    let empty = before(&["#1 link \"Cart 0\""]);
    assert!(empty.proves(&v("#1 link \"Cart 1\"")) && empty.proves(&v("#1 link \"Cart 2 items ₹94\"")));
    for r in ["#31 button \"Add to cart ₹94\"", "#31 text \"Cart total from ₹94\"", "#31 text \"Laptop bag 15 inch\""] { assert!(!empty.proves(&v(r)), "{r}"); }
    let two = before(&["#1 link \"2 items in cart\"", "#2 link \"View cart\""]);
    assert!(two.proves(&page(&["#7 link \"3 items in cart\""])) && two.proves(&v("#7 text \"Added to cart\"")) && !two.proves(&page(&["#7 link \"2 items in cart\"", "#8 link \"View cart\""])) && !two.proves(&page(&["#7 link \"Cart\""])));
}

/// Did the page answer that a size, a colour or the like has to be chosen first? Then nothing went
/// into the cart, and the same button has to be pressed again after that.
pub fn wants_choice(result: &Value) -> bool {
    const CHOOSE: [&str; 20] = ["select", "choose", "pick", "requir", "wähl", "sélectionn", "choisi", "selecc", "elige", "elija", "selecion", "escolh", "selezion", "scegli", "выбер", "चुन", "選択", "选择", "選擇", "선택"];
    const OF: [&str; 34] = ["size", "colour", "color", "option", "variant", "variation", "flavour", "flavor", "style", "weight", "pack", "storage", "größe", "farbe", "taille", "couleur", "talla", "tamaño", "opción", "tamanho", "opção", "taglia", "opzion", "размер", "цвет", "вариант", "साइज", "रंग", "विकल्प", "サイズ", "カラー", "尺码", "颜色", "사이즈"];
    let c = &result["changes"];
    ["added", "changed", "untrusted_elements"].iter().filter_map(|k| c[k].as_array()).flatten().filter_map(Value::as_str).any(|r| {
        let r = r.to_lowercase();
        // A wish is short. What describes a thing goes on for longer.
        r.chars().count() < 120 && CHOOSE.iter().any(|w| r.contains(w)) && OF.iter().any(|w| r.contains(w))
    })
}

#[test]
fn a_size_to_choose_means_nothing_was_added() {
    let v = |r: &str| serde_json::json!({"changes": {"added": [r], "changed": [], "removed": []}});
    for r in ["#19 text \"Please choose a size first\"", "#19 text \"Please select a Size to proceed\"", "#4 button \"SELECT SIZE\"", "#7 text \"Please select some product options before adding this product to your cart.\"", "#7 text \"Bitte wählen Sie eine Größe\"", "#7 text \"Veuillez sélectionner une taille\"", "#7 text \"サイズを選択してください\"", "#7 text \"Size is required\""] {
        assert!(wants_choice(&v(r)), "{r}");
    }
    for r in ["#9 link \"Cart, 1 items\"", "#9 text \"Added to your basket\"", "#9 button \"Go to cart\"", "#9 text \"Size: Medium\"", "#9 link \"Choose a delivery slot\"", "#9 checkbox \"Select all\""] {
        assert!(!wants_choice(&v(r)), "{r}");
    }
}

#[test]
fn the_cart_itself_is_the_proof() {
    let v = |r: &str| serde_json::json!({"changes": {"added": [], "changed": [r], "removed": []}});
    assert!(in_cart(&v("#9 link \"Cart, 1 items\""), 1) && in_cart(&v("#9 text \"Added to your basket\""), 1));
    assert!(!in_cart(&v("#9 link \"Cart, 1 items\""), 3) && in_cart(&v("#9 link \"Cart, 3 items\""), 3));
    assert!(in_cart(&v("#9 text \"2 in cart\""), 1) && in_cart(&v("#9 button \"Decrease quantity by one\""), 1) && !in_cart(&v("#9 button \"Decrease quantity by one\""), 2) && !in_cart(&v("#9 popup \"Quantity:\" =\"1\""), 1));
    assert_eq!(items("add the plain black t-shirt, the 1 metre usb-c cable and a chicken sandwich to my cart"), 3);
    assert_eq!((items("open amazon and add a cable under 500 to the cart"), items("add a veg sandwich to my cart, whichever you like"), items("add milk and eggs to my list")), (1, 1, 0));
    for (said, what) in [("add the cheapest blue pen to my cart", Some("the cheapest blue pen")), ("open amazon and add a cable under 500 to the cart.", Some("a cable under 500")), ("search for a pen and add the cheapest one to my amazon cart please", Some("the cheapest one")), ("add this to my cart", Some("it")),
        // More to do, more to say, more of it, or something that the shop's proof says nothing about.
        ("add a pen to my cart and tell me the total", None), ("add a pen to my cart, under 100 rupees", None), ("add two pens to my cart", None), ("add a pen and a pencil to my cart", None), ("add a pen to my cart and check out", None), ("buy a pen", None), ("add a task to my list", None), ("add a pen to my cart\nThen the person said: a red one", None)] {
        assert_eq!(added(said).as_deref(), what, "{said}");
    }
    assert!(wants_order("buy the red one") && !wants_order("add it to my cart") && speaks_of_order("Should I place the order for 280?") && !speaks_of_order("Added to cart. I have not placed the order"));
    for r in ["#9 link \"Cart, 0 items\"", "#31 button \"Add to cart\"", "#31 button \"Add to cart - $10.99\"", "#31 button \"Adding 1 to cart\"", "#9 text \"3 people like this\"",
        "#9 text \"Sorry, this item could not be added to your cart\"", "#9 text \"This can't be added to your bag\"", "#9 text \"$25 minimum cart value\""] { assert!(!in_cart(&v(r), 1), "{r}"); }
    assert!(gave_up("The store shows 0 results for “pineapple pizza.” Should I try a different store?") && gave_up("0 results for pizza") && !gave_up("There are 10 results"));
    assert!(gave_up("I can’t determine the price; no sandwiches are shown") && !gave_up("The cheapest is ₹180") && !gave_up("Searched for hoodie; 6 results are shown."));
    assert!(gave_up("This is a shop, not your mail. Open your mail app so I can check the message."));
}

/// How many separate things a request asks to have done. Counts only clauses that start with
/// something to do, so it is never more than what was asked; 0 for other languages and questions.
pub fn parts(request: &str) -> usize {
    clauses(request).iter().filter(|c| DO.contains(&first(c).as_str())).count().max(items(request))
}
pub(super) const DO: &[&str] = &["open", "go", "goto", "visit", "search", "find", "look", "add", "put", "buy", "order", "play", "click", "press", "fill", "type", "write", "send",
        "save", "create", "make", "set", "turn", "delete", "remove", "archive", "move", "copy", "paste", "rename", "download", "upload", "reply", "book", "select", "choose",
        "pick", "close", "scroll", "sort", "filter", "change", "switch", "enable", "disable", "mark", "submit", "post", "share", "start", "stop", "schedule", "invite", "call", "enter", "clear", "empty",
        "rotate", "flip", "crop", "trim", "split", "cut", "resize", "draw", "paint", "undo", "redo", "export", "convert", "increase", "decrease", "raise", "lower", "reject", "accept", "dismiss", "run", "rerun", "fix", "calculate", "sign", "replace", "insert", "merge", "print", "update"];

/// The first part of a request that nothing was done for: "flip it" where only "Rotate" was pressed.
/// `steps` are those that worked, `said` is what the model says of its work, `shown` is what stands on
/// the screen now, and `seen`: those that the request is about were opened, one after the other.
pub fn left_out(request: &str, steps: &[String], said: &str, shown: &[String], seen: bool) -> Option<String> {
    const SMALL: &[&str] = &["the", "and", "for", "with", "from", "into", "onto", "then", "this", "that", "them", "its", "one", "two", "all", "any", "new", "called", "named", "saying", "once", "again", "about", "some", "make", "please", "open", "goto", "find", "look", "press", "click", "select", "choose", "pick"];
    let clauses = clauses(request);
    if clauses.len() < 2 { return None; }
    // By how a word begins: "horizontally" is on a button as "Flip horizontal".
    let stem = |w: &str| w.chars().take(5).collect::<String>();
    let stems = |all: &[String]| all.iter().flat_map(|l| words(&l.to_lowercase()).map(stem).collect::<Vec<_>>()).collect::<std::collections::HashSet<_>>();
    // A button that could do it is no sign that it was done, unless it is on.
    let control = |l: &String| ["button", "link", "menuitem", "checkbox", "radio", "tab", "popup", "slider"].iter().any(|r| l.split_whitespace().nth(1) == Some(r)) && !l.contains("=\"on\"") && !l.contains("=\"selected\"");
    let (pressed, all) = (stems(steps), stems(shown));
    let did = &pressed | &stems(&[said.to_string()]);
    let keys = steps.iter().any(|s| s.contains("cmd+") || s.contains("ctrl+"));
    let there = stems(&shown.iter().filter(|l| !control(l)).cloned().collect::<Vec<_>>());
    clauses.into_iter().find(|c| {
        let verb = first(c);
        // "Continue" is no part of its own.
        if words(c).all(|w| matches!(w, "continue" | "go" | "on" | "carry" | "keep" | "going" | "please" | "ok" | "okay" | "yes" | "proceed" | "and" | "then" | "now")) { return false; }
        // What was opened is in front, whatever it calls itself.
        if matches!(verb.as_str(), "open" | "go" | "goto" | "visit" | "start") { return false; }
        // To stop answering takes no step.
        if super::stands::stops(c) { return false; }
        let own = |w: &&str| w.chars().count() > 2 && !SMALL.contains(w);
        let things: Vec<String> = words(c).skip(1).filter(own).map(stem).collect();
        // "Export it as an MP4 named Holiday": what is to have a name of its own has it, or was not made.
        let name: Vec<String> = [" named ", " called ", " titled "].iter().find_map(|k| c.split_once(k)).map_or(vec![], |(_, n)| words(n).filter(own).map(stem).collect());
        if !name.is_empty() && !matches!(verb.as_str(), "find" | "look" | "search" | "check" | "close" | "delete" | "remove" | "dismiss") && !name.iter().any(|w| pressed.contains(w) || there.contains(w)) { return true; }
        // These are called the same everywhere. A model may say "undone" and have pressed nothing for it.
        if matches!(verb.as_str(), "undo" | "redo" | "rotate" | "flip" | "crop" | "export" | "print") { return !keys && ![&pressed, &there].iter().any(|all| all.contains(&stem(&verb)) || things.iter().any(|w| all.contains(w))); }
        // "Check the PRs Ana sent": that was done with each of them.
        if seen && matches!(verb.as_str(), "check" | "verify" | "test" | "review") && words(c).any(|w| THINGS.contains(&w)) { return false; }
        // To look at something is no more than that it stands there.
        if matches!(verb.as_str(), "check" | "verify" | "test") { return !things.is_empty() && !things.iter().any(|w| did.contains(w)); }
        // What was to go away is gone when nothing of it is to be seen.
        if matches!(verb.as_str(), "dismiss" | "close" | "remove" | "delete" | "clear" | "reject") {
            return !did.contains(&stem(&verb)) && !things.iter().any(|w| did.contains(w)) && things.iter().any(|w| all.contains(w));
        }
        (DO.contains(&verb.as_str()) || matches!(verb.as_str(), "continue" | "proceed" | "check" | "verify" | "test")) && !(own(&verb.as_str()) && did.contains(&stem(&verb))) && !things.iter().any(|w| did.contains(w) || there.contains(w)) && (own(&verb.as_str()) || !things.is_empty())
    })
}
#[test]
fn a_part_that_was_forgotten() {
    let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let left = |r: &str, done: &[&str], shown: &[&str]| {
        let (steps, said): (Vec<&str>, Vec<&str>) = done.iter().partition(|d| d.starts_with('✓'));
        left_out(r, &v(&steps), &said.join(" "), &v(shown), r.starts_with("check the PRs"))
    };
    assert_eq!(left("Rotate the picture clockwise once and flip it horizontally.", &["✓ Click “Rotate” — verified"], &["#1 button \"Undo\""]).as_deref(), Some("flip it horizontally."));
    assert_eq!(left("Rotate the picture clockwise once and flip it horizontally.", &["✓ Click “Rotate” — verified", "✓ Click “Flip horizontal” — verified"], &[]), None);
    assert_eq!(left("Choose a date and check whether the form rejects 123 as a phone number.", &["✓ Fill “Check-in date” with \"2027-01-15\" — verified", "Selected January 15 as the date."], &["#4 textfield \"Nights\""]).as_deref(), Some("check whether the form rejects 123 as a phone number."));
    assert_eq!(left("Choose a room and continue to guest details.", &["✓ Click “Deluxe” — verified", "Chose Deluxe."], &["#1 heading \"Your room\""]).as_deref(), Some("continue to guest details."));
    // Each of them was opened, whatever it says of that. The answer to Ana is still missing.
    assert_eq!(left("check the PRs Ana sent and if they look fine approve them", &["✓ Click “Approve” — verified", "Approved four of them"], &[]), None);
    assert_eq!(left("check the PRs Ana sent, approve them and then reply to her", &["✓ Click “Approve” — verified", "Approved four of them"], &[]).as_deref(), Some("reply to her"));
    for more in ["stop replying", "ok stop", "Stop it now please."] { assert_eq!(left(&format!("keep replying to Ana\nThen the person said: {more}"), &["✓ Fill “Message to Ana” with \"Yes\" — verified", "I stopped"], &[]), None, "{more}"); }
    assert_eq!(left("Mark the first one as done and stop the timer.", &["✓ Click “Done” — verified", "Marked it"], &[]).as_deref(), Some("stop the timer."));
    // What it only says is no step.
    let r = "Draw two pencil strokes, then undo the second.";
    assert_eq!(left(r, &["✓ Draw line 15 20 45 25; line 55 65 85 70 — verified", "Two strokes are there and the second one is undone."], &["#2 button \"↶ Undo\""]).as_deref(), Some("undo the second."));
    for step in ["✓ Click “↶ Undo” — verified", "✓ Press cmd+z — verified"] { assert_eq!(left(r, &["✓ Draw line 15 20 45 25 — verified", step, "Done"], &[]), None); }
    // A name that something was to get, and that is nowhere; other files that end the same are no sign of it.
    let r = "Add an opening title saying Mountain Days and export as an MP4 named Holiday.";
    assert_eq!(left(r, &["✓ Fill “Title” with \"Mountain Days\" — verified", "Added the opening title."], &["#8 text \"Lake.mp4 00:12\""]).as_deref(), Some("export as an mp4 named holiday."));
    assert_eq!(left(r, &["✓ Fill “Title” with \"Mountain Days\" — verified", "✓ Fill “File name” with \"Holiday\" — verified", "✓ Click “Export” — verified"], &[]), None);
    assert_eq!(left("open the notes and make a folder called Trips", &["✓ Click “New folder” — verified"], &["#4 text \"Trips\""]), None);
    // It stands on the screen, or there is only one part.
    assert_eq!(left("open the settings and turn on dark mode", &["✓ Click “Dark mode” — verified"], &["#1 heading \"Settings\""]), None);
    assert_eq!(left("flip the picture", &[], &[]), None);
    // A button for it is no sign that it was done; one that is on is.
    let r = "rotate the picture and flip it horizontally";
    assert_eq!(left(r, &["✓ Click “Rotate” — verified"], &["#5 button \"Flip horizontal\""]).as_deref(), Some("flip it horizontally"));
    assert_eq!(left(r, &["✓ Click “Rotate” — verified"], &["#5 button \"Flip horizontal\" =\"on\""]), None);
    assert_eq!(left("reject cookies, dismiss the newsletter and search for hoodie", &["✓ Click “Reject all” — verified", "✓ Click “No thanks” — verified", "✓ Fill “Search” with \"hoodie\" — verified"], &["#1 text \"24 results\""]), None);
    assert_eq!(left("reject cookies, dismiss the newsletter and search for hoodie", &["✓ Click “Reject all” — verified", "✓ Fill “Search” with \"hoodie\" — verified"], &["#4 heading \"Join our newsletter\""]).as_deref(), Some("dismiss the newsletter"));
}

/// Is this a button that people press again and again: digits, the next page, one step back, larger?
pub fn presses_on(name: &str) -> bool {
    let l = name.trim().to_lowercase();
    l.chars().count() < 3 || goes_further(&l) || words(&l).next().is_some_and(|w| w.parse::<f64>().is_ok()
        || matches!(w, "undo" | "redo" | "zoom" | "up" | "down" | "left" | "right" | "in" | "out" | "larger" | "smaller" | "bigger" | "faster" | "slower" | "louder" | "quieter" | "roll" | "spin" | "hit" | "deal" | "draw" | "try" | "retry" | "refresh" | "reload" | "add"))
}

/// Does it say that something is to be done once: "rotate it once and flip it"?
pub fn once(request: &str) -> bool {
    let r = request.to_lowercase();
    let w: Vec<&str> = words(&r).collect();
    w.iter().enumerate().any(|(i, x)| *x == "once" && (i == 0 || w[i - 1] != "at") && w.get(i + 1).is_none_or(|n| matches!(*n, "and" | "then" | "please")))
}

/// Is `new` the text that already stands in a field, written out again with changes? Only where most
/// of the old one comes back: a part typed into a long text must never replace all of it.
pub fn rewrites(old: &str, new: &str) -> bool {
    let lines = |t: &str| t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect::<std::collections::HashSet<_>>();
    let (o, n) = (lines(old), lines(new));
    o.len() > 1 && n.len() > 1 && old.chars().count() < 1500 && o.intersection(&n).count() * 2 >= o.len()
}
#[test]
fn a_text_written_again_replaces_the_old_one() {
    let old = "// Largest.\nfunction maximum(n) {\n  let l = 0;\n\n  for (const x of n) {\n    if (x > l) l = x;\n  }\n  return l;\n}\n";
    assert!(rewrites(old, &old.replace("= 0", "= n[0]")));
    assert!(!rewrites(old, "\nfunction minimum(n) {\n  return Math.min(...n);\n}") && !rewrites("", old) && !rewrites("Dear Ana,", "Dear Ana,\nsee you."));
    let long: String = (0..40).map(|i| format!("line {i}\n")).collect();
    assert!(!rewrites(&long, "line 3\nline 4\nline five"));
    assert!(once("rotate it once and flip it") && once("press it once") && !once("do it at once") && !once("once it is open, press play"));
}

/// Is there a number that says how many: "add 3 pens", "press it 4 times", "2x"? The one in a name is none: "add the
/// Nexus 6 to the cart".
fn quantity(request: &str) -> bool {
    let w: Vec<&str> = words(request).collect();
    let n = |s: &str| s.parse::<u32>().is_ok_and(|n| (2..=20).contains(&n));
    w.iter().enumerate().any(|(i, x)| {
        let times = x.strip_suffix('x').or_else(|| x.strip_prefix('x')).is_some_and(n);
        times || n(x) && (i == 0 || matches!(w.get(i + 1), Some(&("times" | "x" | "of" | "pieces" | "copies")))
            || matches!(w[i - 1], "add" | "buy" | "order" | "put" | "get" | "me" | "need" | "want" | "take" | "press" | "click" | "tap" | "hit" | "roll" | "and" | "with" | "by" | "to" | "it" | "them" | "quantity" | "all" | "first" | "next" | "last" | "x"))
    })
}
#[test]
fn a_number_in_a_name_is_no_quantity() {
    for r in ["go to demoblaze.com and add the nexus 6 to the cart", "add a raspberry pi 5 to my cart", "put the iphone 6 in the basket", "add the window seat of row 4 cushion"] { assert!(!again(r), "{r}"); }
    for r in ["add 3 pens to my cart", "press it 4 times", "add 2 of them", "add the pen 2x", "change the quantity to 3", "add two pens", "add another one"] { assert!(again(r), "{r}"); }
}

/// Does the request want something more than once: "two of them", "twice", "3x"?
pub fn again(request: &str) -> bool {
    let r = request.to_lowercase();
    goes_on(request) || copies(request).is_some() || quantity(&r) || words(&r).any(|w| matches!(w, "two" | "three" | "four" | "five" | "six" | "seven" | "eight" | "nine" | "ten" | "dozen" | "twice" | "both" | "couple" | "again" | "another" | "more"))
}

/// Do the elements already show the setting in the state the request asks for?
pub fn already_set(request: &str, text: &str, rows: &[String]) -> bool {
    if parts(request) > 1 || wants_text(request) || wants_cart(request) || wants_order(request) || wants_sent(request) { return false; }
    let r = request.to_lowercase();
    let off = words(&r).any(|w| matches!(w, "off" | "disable" | "stop" | "mute" | "desactiva" | "apaga" | "बंद"));
    let on = !off && words(&r).any(|w| matches!(w, "on" | "enable" | "allow" | "activa" | "enciende" | "चालू"));
    if !on && !off { return false; }
    let translated = words(&r).any(|w| matches!(w, "activa" | "enciende" | "desactiva" | "apaga" | "चालू" | "बंद"));
    let want: Vec<String> = words(&r).chain(words(text).filter(|_| translated)).map(stem).collect();
    if rows.iter().any(|row| row.split_whitespace().nth(1) == Some("tab") && !row.contains("=\"selected\"")
        && row.split('"').nth(1).is_some_and(|name| !name.is_empty() && r.contains(&name.to_lowercase()))) { return false; }
    let mut matched = false;
    for row in rows {
        let Some(role) = row.split_whitespace().nth(1) else { continue };
        if !matches!(role, "switch" | "checkbox" | "radio") { continue; }
        let Some(name) = row.split('"').nth(1) else { continue };
        let named: Vec<String> = telling(name).into_iter().map(|w| stem(&w)).collect();
        if named.is_empty() || !named.iter().all(|w| want.contains(w)) { continue; }
        let is_on = row.contains("=\"on\"") || row.contains("=\"true\"") || row.contains("=\"checked\"") || row.contains("=\"selected\"");
        let is_off = row.contains("=\"off\"") || row.contains("=\"false\"") || row.contains("=\"unchecked\"");
        if on && !is_on || off && !is_off { return false; }
        matched = true;
    }
    matched
}

/// Do the elements already show the requested item in the cart?
pub fn already_in_cart(request: &str, rows: &[String], items: usize) -> bool {
    if items != 1 || wants_order(request) { return false; }
    let has_count = rows.iter().filter_map(|r| count(r)).any(|n| n >= 1);
    let on_cart = rows.iter().any(|r| {
        let l = r.to_lowercase();
        l.contains("heading \"your cart\"") || l.contains("heading \"shopping cart\"") || l.contains("heading \"cart\"")
            || Before::says(r).is_some()
    });
    if !has_count && !on_cart { return false; }
    let r = request.to_lowercase();
    let want: Vec<_> = words(&r).map(stem).filter(|w| !matches!(w.as_str(),
        "a" | "an" | "the" | "my" | "your" | "to" | "into" | "in" | "on" | "me" | "for" | "one" | "please" | "this" | "that" | "from" | "and"
        | "cart" | "kart" | "basket" | "bag" | "trolley" | "item" | "already" | "shop" | "store" | "add" | "put")).collect();
    if want.is_empty() { return false; }
    let in_cart_page = rows.iter().any(|r| {
        let l = r.to_lowercase();
        matches!(l.split_whitespace().nth(1), Some("button" | "link")) && (l.contains("\"remove\"") || l.contains("\"proceed to buy\"") || l.contains("\"checkout\""))
    });
    if !in_cart_page && !rows.iter().any(|r| Before::says(r).is_some()) { return false; }
    // All that was asked for in one line: a red mug is no blue one.
    rows.iter().any(|r| {
        let Some(role) = r.split_whitespace().nth(1) else { return false };
        if !matches!(role, "text" | "link" | "heading") { return false; }
        let name = r.split('"').nth(1).unwrap_or_default();
        let low = name.to_lowercase();
        if low.starts_with("cart") || low == "your cart" || low.contains("search") { return false; }
        let there: Vec<_> = words(&low).map(stem).collect();
        want.iter().all(|w| there.contains(w))
    })
}

/// Does the page show a cart count lower than the number of items requested? Only where all it asks for is
/// to put several things in: "... and then take it out again" and what was said later count otherwise.
pub fn cart_short(request: &str, rows: &[String], items: usize) -> bool {
    items > 1 && !request.trim().contains('\n') && clauses(request).len() <= items
        && !words(&request.to_lowercase()).any(|w| matches!(w, "take" | "remove" | "delete" | "out" | "back" | "again" | "instead" | "then" | "or" | "empty"))
        && rows.iter().filter_map(|r| count(r)).max().is_some_and(|n| n < items)
}

/// Is what it calls done in the same breath to be seen on the screen, as it is now? Then nobody has to look again.
/// `was` are the rows from before its steps, all of which worked; `sent` says that something went out with them.
pub fn stands_done(request: &str, text: &str, was: &[String], rows: &[String], sent: bool, whole: bool) -> bool {
    let low = text.to_lowercase().replace('’', "'");
    // "Opening it now, I'll look for the price" is on the way, not at the end.
    if request.trim().contains('\n') || asks(request) || unfinished(text) || next_step(text) || none(text) || gave_up(text) || undone(text) || pending(text) || text.contains('?')
        || ["i'll ", "i will ", "i'm ", "let me ", " next", "ready to", " before ", " still ", " yet"].iter().any(|k| low.contains(k)) { return false; }
    let fresh = |r: &&String| !was.contains(r) && matches!(r.split_whitespace().nth(1), Some("text" | "heading" | "alert" | "status"));
    let told = |r: &String| r.split('"').nth(1).unwrap_or_default().trim_end_matches(['.', '!']).to_lowercase();
    if sent && parts(request) < 2 {
        let says = |list: &[&str]| rows.iter().filter(fresh).map(told).any(|t| t.chars().count() < 60 && list.iter().any(|k| t.starts_with(k)));
        if wants_order(request) && says_ordered(text) { return says(&["order placed", "order confirmed", "your order is placed", "your order has been placed", "your order is confirmed", "order received", "thank you for your order", "thanks for your order", "pedido realizado", "pedido confirmado", "commande confirmée", "bestellung aufgegeben", "bestellung bestätigt", "ऑर्डर हो गया"]); }
        if sends_last(request) && says_sent(text) { return says(&["message sent", "your message was sent", "your message has been sent", "reply sent", "email sent", "mail sent", "mensaje enviado", "message envoyé", "nachricht gesendet", "मैसेज भेजा गया"]); }
    }
    // Three were to go in, and the shop counts three where there were fewer.
    if let Some(n) = copies(request).filter(|_| wants_cart(request) && !wants_order(request) && parts(request) < 2) {
        let holds = |rows: &[String]| rows.iter().filter_map(|r| count(r)).max();
        return holds(rows) == Some(n) && holds(was).unwrap_or(0) == 0;
    }
    all_switched(request, was, rows, whole)
}
/// "Turn off everything under appearance": each switch there is off now, and at least one of them was not.
fn all_switched(request: &str, was: &[String], rows: &[String], whole: bool) -> bool {
    let r = request.to_lowercase();
    if !whole || !many(request) || parts(request) > 1 || words(&r).any(|w| matches!(w, "except" | "but" | "besides" | "only" | "unless" | "without" | "not")) { return false; }
    let off = words(&r).any(|w| matches!(w, "off" | "disable"));
    if !off && !words(&r).any(|w| matches!(w, "on" | "enable")) { return false; }
    let kind = |r: &String| r.split_whitespace().nth(1).unwrap_or_default().to_string();
    let state = |r: &String| if r.contains("=\"on\"") { Some(true) } else if r.contains("=\"off\"") { Some(false) } else { None };
    let switches: Vec<&String> = rows.iter().filter(|r| matches!(kind(r).as_str(), "switch" | "checkbox")).collect();
    // What it is about is the heading of this page, or the tab that is chosen: "Notifications", "Appearance".
    let named = telling(request).iter().map(|w| stem(w)).filter(|w| !matches!(w.as_str(), "turn" | "switch" | "disable" | "enable" | "off" | "everything" | "every" | "all" | "each" | "under" | "setting")).collect::<Vec<_>>();
    !switches.is_empty() && switches.iter().all(|r| state(r) == Some(!off)) && was.iter().any(|r| kind(r) == "switch" && state(r) == Some(off))
        && !named.is_empty() && named.iter().all(|w| rows.iter().any(|r| (kind(r) == "heading" || matches!(kind(r).as_str(), "tab" | "row" | "listitem" | "treeitem") && r.contains("selected")) && words(r).any(|h| stem(h) == *w)))
}

/// Is this a question about the screen, which is answered without doing anything?
pub fn asks(request: &str) -> bool {
    let r = request.trim().to_lowercase();
    let hi_q = ["क्या", "कौन", "कब", "कहाँ", "क्यों", "कैसे", "कितना", "कितने", "कितनी"].iter().any(|k| r.contains(k))
        && !["करो", "दो", "खोलो", "डालो", "भेजो", "हटाओ"].iter().any(|k| r.ends_with(k));
    r.ends_with('?') || r.starts_with('¿') || hi_q
        || ["what", "which", "who", "when", "where", "why", "how", "is", "are", "does", "do", "did", "tell", "read", "summarize", "summarise", "explain", "describe", "list", "show",
            "qué", "cuál", "cuáles", "cuánto", "cuánta", "cuántos", "cuántas", "quién", "quiénes", "cuándo", "dónde", "cómo"]
            .contains(&first(&r).as_str()) && !(first(&r) == "tell" && contacts(&r))
}

#[test]
fn a_question_for_a_place_and_a_form_that_is_told() {
    for yes in ["can you tell me where is search box here", "where's the export button", "tell me where I can change the font"] { assert!(asks_where(yes), "{yes}"); }
    for no in ["open the settings where the font is", "find where it says total and click it", "where is the cart and add the milk to it", "play this game"] { assert!(!asks_where(no), "{no}"); }
    assert!(tells_enough("fill this form for me: Asha Rao, developer in Pune, 4 years") && !tells_enough("fill this form for me") && !tells_enough("fill the form at https://a.com, please"));
}

#[test]
fn what_was_asked_is_counted() {
    assert_eq!(parts("open amazon and add a cable under 500 to the cart"), 2);
    assert_eq!(parts("open notes"), 1);
    assert_eq!(parts("fill in the form: Asha Rao from Pune, she wants express delivery. then save it"), 2);
    assert_eq!(parts("add bread and butter to my list"), 1);
    assert_eq!(parts("write \"go home, open the door and call me\" in notes but do not save it"), 1);
    assert_eq!(parts("¿qué hora es?"), 0);
    assert!(asks("what does this page say") && asks("tell me what this page says") && !asks("open notes") && !asks("tell Ana that I am late"));
    assert!(wants_cart("open amazon and add a cable to the cart") && !wants_cart("empty my cart") && !wants_cart("open my bag"));
}

#[test]
fn progress_is_not_a_result() {
    assert!(unfinished("Searching for veg sandwich") && unfinished("opening the menu"));
    assert!(!unfinished("Added veg sandwich") && !unfinished("Nothing found") && !unfinished("Meeting saved") && !unfinished("ok"));
    assert!(wants_cart("add rice to my cart") && wants_cart("order a pizza") && !wants_cart("find the opening hours"));
}

/// Whether the person asked for time to pass.
pub fn wants_wait(request: &str) -> bool {
    let r = request.to_lowercase();
    ["wait", "second", "minute", "pause", "delay", "timed", "timer", "countdown"].iter().any(|k| r.contains(k))
}

/// Whether the first thing to do on a site is to look something up there.
pub fn looks_up(request: &str) -> bool {
    let r = request.to_lowercase();
    let r = r.trim_start();
    // "Play any of them", "play this game": that names nothing to search for.
    if let Some(what) = ["play ", "watch "].iter().find_map(|v| r.strip_prefix(v)) {
        return !words(what).next().is_none_or(|w| matches!(w, "any" | "anything" | "some" | "something" | "one" | "random" | "whatever" | "this" | "that" | "these" | "it" | "here" | "with" | "against" | "again" | "until"))
            && !words(what).any(|w| matches!(w, "random" | "game" | "games" | "round" | "level"));
    }
    ["search ", "find ", "look for ", "look up ", "buy ", "order ", "shop for "].iter().any(|v| r.starts_with(v))
        || (r.starts_with("add ") || r.starts_with("put ")) && cart(r)
}

#[test]
fn what_starts_with_a_search() {
    assert!(looks_up("add a veg sandwich under 300 to my cart\n(Already done: opened x)"));
    assert!(looks_up("Find running shoes"));
    assert!(looks_up("play Bohemian Rhapsody") && looks_up("watch the new trailer"));
    for no in ["play any beat and play it na", "play this web game as fast as possible", "play a random one", "play it", "play", "add a task called milk", "empty my cart", "write to order support", "log in"] { assert!(!looks_up(no), "{no}"); }
}

/// Whether the person asked to preview or be coached instead of having it done.
pub fn wants_preview(request: &str) -> bool {
    let r = request.to_lowercase().replace('’', "'");
    let w: Vec<&str> = words(&r).collect();
    // "In Preview", "open the Preview app": that is the name of a program.
    // "Preview on the right half" too: only what is to be looked at first, or "a preview", asks for one.
    let shown = w.iter().enumerate().any(|(i, x)| *x == "preview" && (w.get(i + 1) == Some(&"mode")
        || !(i > 0 && matches!(w[i - 1], "in" | "with" | "using" | "use" | "open" | "launch" | "start" | "quit" | "close" | "from" | "into" | "via" | "to"))
        && (w.get(i + 1).is_some_and(|n| matches!(*n, "the" | "it" | "this" | "that" | "these" | "those" | "my" | "a" | "all" | "each" | "every" | "what" | "how" | "first" | "only" | "please" | "changes" | "before" | "of"))
            || i > 0 && matches!(w[i - 1], "a" | "just" | "only" | "quick" | "me" | "first" | "please") && w.get(i + 1) != Some(&"app") || w.len() == 1)));
    shown || ["dry run", "dry-run", "guide me", "show me how", "teach me", "walk me through", "don't do it", "dont do it"]
        .iter().any(|k| r.contains(k))
        || (r.contains("how do i ") || r.contains("how can i ")) && (r.contains("show me") || r.contains("guide"))
}

#[test]
fn preview_is_a_program_too() {
    for r in ["open the picture in preview, turn it and save it", "open preview", "quit the Preview app", "open a.pdf with Preview", "open a.png in preview and b.txt in textedit, preview on the right half and textedit on the left", "textedit left, preview right"] { assert!(!wants_preview(r), "{r}"); }
    for r in ["preview the changes first", "do it in preview mode", "just a preview please", "preview", "show me a preview of the mail", "show me how to rename a file", "dry run"] { assert!(wants_preview(r), "{r}"); }
}

pub(crate) fn pointing_words(request: &str) -> String {
    words(&request.to_lowercase().replace(['’', '\''], "")).collect::<Vec<_>>().join(" ")
}

/// Whether the request explicitly forbids acting ("don't open it", "without clicking", "just point").
pub(super) fn forbids_acting(simple: &str) -> bool {
    let r = format!(" {simple} ");
    if [" dont ", " do not ", " never ", " without "].iter().any(|prefix| r.match_indices(prefix).any(|(i,_)| {
        let rest = &r[i + prefix.len()..];
        let mut it = rest.split_whitespace();
        let verb = it.find(|w| !matches!(*w, "actually" | "please" | "even" | "right" | "double" | "left"));
        // A draft can be requested while pressing its send button is forbidden.
        if verb == Some("press") && !matches!(it.next(), Some("it" | "anything")) && !r.contains(" show ") && !r.contains(" point ") {
            return false;
        }
        matches!(verb, Some("click" | "clicking" | "open" | "opening" | "press" | "pressing" | "tap" | "tapping"
            | "launch" | "launching" | "activate" | "activating" | "touch" | "touching" | "interact" | "interacting"
            | "toggle" | "toggling" | "change" | "changing" | "run" | "running" | "act" | "acting"))
    })) { return true; }
    [
        " dont do it ", " do not do it ", " just show me where ",
        " just point ", " only point ", " just highlight ", " just circle ",
    ].iter().any(|k| r.contains(k))
}

/// Whether the request names a surface or location on the screen (Dock, menu bar, desktop, window behind, etc.).
pub fn names_screen_place(request: &str) -> bool {
    let r = format!(" {} ", pointing_words(request));
    [
        " dock ", " menu bar ", " menubar ", " status bar ", " desktop ", " window behind ", " other window ",
        " on screen ", " on the screen ", " on my screen ", " up top ", " at the top ", " at the bottom ",
        " in the menu ", " on the menu ", " toolbar ", " this window ", " this app ", " dialog ", " notice ",
    ].iter().any(|k| r.contains(k))
}

/// Whether the request only asks to show, point at, or draw on something without acting on the desktop.
/// Plain "show me <file/folder/search>" ("show me the latest screenshot", "show me my downloads",
/// "show me flights to Delhi") stays false unless it forbids acting, names a screen place, or names a UI control.
pub fn show_only(request: &str) -> bool {
    let simple = pointing_words(request);
    if forbids_acting(&simple) || simple.ends_with(" then point") || simple.ends_with(" then point it") { return true; }
    let Some(&s) = super::opening::less_and_less(&simple).last() else { return false };
    if matches!(s, "show me that" | "show me it") && simple.ends_with(" again") { return true; }
    const UI: &[&str] = &[
        " button ", " link ", " icon ", " icons ", " switch ", " toggle ", " checkbox ", " slider ",
        " field ", " box ", " bar ", " tab ", " menu ", " symbol ", " badge ", " arrow ", " cursor ", " caret ",
    ];
    let has_ui = |t: &str| {
        let padded = format!(" {t} ");
        UI.iter().any(|w| padded.ends_with(w) || padded.split_once(w).is_some_and(|(_, tail)| {
            matches!(tail.split_whitespace().next(), Some("for" | "called" | "labeled" | "labelled" | "named" | "next" | "beside" | "on" | "in" | "that"))
        }))
    };
    const EXPLICIT: &[&str] = &[
        "point ", "highlight ", "circle ", "underline ", "show where ",
        "put an arrow ", "box ", "mark where ",
    ];
    let has_explicit = |t: &str| {
        if EXPLICIT.iter().any(|p| t.starts_with(p)) { return true; }
        let Some(draw) = t.strip_prefix("draw ") else { return false };
        let shape = draw.split(" and ").next().unwrap_or(draw);
        shape.split_whitespace().any(|w| matches!(w, "arrow" | "line" | "circle" | "box" | "rectangle" | "square" | "ellipse" | "oval"))
            && (super::craft::at_a_thing(shape) || [" at ", " to ", " from ", " pointing "].iter().any(|w| shape.contains(w)))
    };
    if has_explicit(s) || s.starts_with("which one ") && (names_screen_place(request) || has_ui(s)) { return true; }
    let leading_place = s.starts_with("in ") || s.starts_with("on ");
    if leading_place && s.match_indices(' ').any(|(i, _)| has_explicit(&s[i + 1..])) {
        return true;
    }
    for wh in ["where is ", "wheres ", "where are ", "where can i find "] {
        if leading_place && names_screen_place(request) && s.contains(&format!(" {wh}")) { return true; }
        if let Some(rest) = s.strip_prefix(wh) {
            if names_screen_place(request) || has_ui(rest) { return true; }
            let Some((head, _)) = rest.split_once(" and ") else { return false };
            if !head.is_empty() && !head.contains(' ') && !matches!(head, "it" | "this" | "that" | "he" | "she" | "they") {
                return true;
            }
            return false;
        }
    }
    let after_show = s.strip_prefix("show me ").or_else(|| {
        (leading_place && names_screen_place(request))
            .then(|| s.match_indices(" show me ").next().map(|(i, _)| &s[i + 9..]))
            .flatten()
    });
    let Some(rest) = after_show else { return false };
    if rest.starts_with("how ") { return false; } // Coaching, handled by wants_preview.
    if rest.starts_with("where ") || names_screen_place(request) {
        return true;
    }
    has_ui(rest)
}

/// "Can you tell me where the search box is": to point at it answers that.
pub fn asks_where(request: &str) -> bool {
    let r = request.to_lowercase();
    let w: Vec<&str> = words(&r).collect();
    let at = w.iter().position(|w| matches!(*w, "where" | "where's" | "wheres"));
    at.is_some_and(|i| i < 7 && !w[..i].iter().any(|w| matches!(*w, "open" | "go" | "click" | "press" | "fill" | "type" | "write" | "add" | "delete" | "find" | "search" | "send" | "and" | "then"))
        && !w[i..].iter().any(|w| matches!(*w, "and" | "then")))
}

/// Does it name something to press, and not a game to play: "click Play Demo World"?
pub fn names_a_press(request: &str) -> bool {
    let r = request.to_lowercase();
    let named = words(&r).any(|w| matches!(w, "click" | "press" | "tap" | "choose" | "select"));
    named
}

/// Whether a request is about a right-click menu. On a web page nothing else needs one: the
/// menu belongs to the browser, and a model that opens it is usually lost.
pub fn wants_menu(request: &str) -> bool {
    let r = request.to_lowercase().replace('-', " ");
    ["right click", "rightclick", "context menu", "shortcut menu", "save image", "save the image", "save picture", "copy image", "copy link", "copy the link",
     "new tab", "new window", "inspect", "view source"].iter().any(|k| r.contains(k))
}

/// "May I go ahead and archive them?" when that is what was asked for. Money is never settled here, and
/// the engine itself still asks before it pays or destroys.
fn leave(question: &str, request: &str) -> bool {
    let q = question.to_lowercase().replace('’', "'");
    let confirms = go_ahead(&q);
    let costs = |q: &str| words(q).any(|w| matches!(w, "pay" | "payment" | "buy" | "purchase" | "order" | "checkout" | "place" | "card" | "subscribe" | "transfer" | "sign" | "login" | "log" | "password" | "code" | "account"));
    let money = costs(&q);
    // How each deed is asked about, and how it is asked for: "take it out of my cart" is "remove".
    const SAME: &[(&[&str], &[&str])] = &[
        (&["dele", "remo", "eras", "clear", "empt", "disc", "tras"], &["delete", "remove", "erase", "clear", "empty", "discard", "trash", "drop", "throw away", "get rid of", "take"]),
        (&["send", "mess", "repl", "forw"], &["send", "message", "reply", "forward", "email"]),
        (&["post", "publ", "twee"], &["post", "publish", "tweet"]), (&["shar"], &["share"]), (&["arch"], &["archive"]), (&["subm"], &["submit"]), (&["canc"], &["cancel"]),
        (&["inst"], &["install"]), (&["move", "movi", "drag"], &["move", "drag"]),
    ];
    let r = request.to_lowercase().replace('’', "'");
    let said = r.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect::<Vec<_>>();
    let near = |w: &str, next: &[&str]| said.iter().position(|s| *s == w).is_some_and(|i| said[i + 1..].iter().any(|s| next.contains(s)));
    // "Take a photo" removes nothing.
    let told = |ways: &[&str]| crate::engine::risk::wanted(&said.join(" "), &ways.iter().copied().filter(|w| *w != "take" || near(w, &["out", "off", "away"])).collect::<Vec<_>>());
    // "What should I send?" asks for more than a go-ahead.
    let open = words(&q).any(|w| matches!(w, "which" | "who" | "whom" | "whose" | "what" | "where" | "when" | "how" | "identify"));
    // "To all 40 people?" says more than the request did.
    let every = |s: &str| words(s).any(|w| matches!(w, "all" | "every" | "everything" | "everyone" | "everybody" | "whole"));
    let reach = words(&q).any(|w| ["dele", "remo", "eras", "clear", "empt", "disc", "tras", "send", "forw", "invi", "post", "publ", "shar", "mess", "mail"].iter().any(|k| w.starts_with(k)));
    // "All 40 requests" is a number of things, "PR 1240" is one of them.
    let all: Vec<&str> = words(&q).collect();
    let many = (0..all.len()).filter(|&i| !r.contains(all[i]) && all.get(i + 1..all.len().min(i + 3)).is_some_and(|next| next.iter().any(|w| w.ends_with('s')))
        && !(i > 0 && matches!(all[i - 1], "pr" | "prs" | "pull" | "request" | "requests" | "mr" | "issue" | "ticket" | "number" | "no" | "and"))).filter_map(|i| all[i].parse::<u32>().ok()).max().unwrap_or(0);
    let wide = reach && (every(&q) && !every(&r) || many > 1) || many >= 20 || all.iter().any(|w| *w == "permanently" && !r.contains(w));
    // "It touches the login. Shall I approve it anyway?" asks about approving it. "Approving is a big step.
    // Should I proceed?" does as well.
    let last = last_question(&q).or(Some(q.as_str()).filter(|_| confirms));
    let bare = |l: &str| go_ahead(l) && !words(l).any(|w| matches!(w, "or" | "else" | "also" | "instead")) && ["proceed", "go ahead", "continue", "confirm", "do that", "do it", "do this", "is that ok", "is it ok", "are you sure"].iter().any(|k| l.contains(k));
    last.is_some_and(|l| !costs(l) && (crate::engine::stakes::settled(l, request) || bare(l) && !money && crate::engine::stakes::settled(&q, request))) && !open && !wide
        || confirms && !open && !wide && !money && SAME.iter().any(|(ask, ways)| words(&q).any(|w| ask.iter().any(|a| w.starts_with(a))) && told(ways))
}
/// Does this ask for a go-ahead, with a question mark or without one?
fn go_ahead(q: &str) -> bool {
    ["may i", "should i", "shall i", "can i ", "do you want me", "would you like me", "want me to", "is it ok", "is that ok", "are you sure", "proceed", "go ahead",
        "please confirm", "need your confirmation", "need your approval", "need your permission", "need your go", "need your ok", "need you to confirm", "waiting for your", "confirm you want", "confirm that you want", "confirm i should", "confirm that i", "confirm before", "once you confirm", "if you confirm", "after you confirm", "ok to ", "okay to "].iter().any(|k| q.contains(k))
}
/// The sentence that asks for it, without what else is told.
fn asks_for_it(text: &str) -> Option<&str> {
    text.split_inclusive(['.', '!', '?', '？', '\n', ':', ';']).map(str::trim).filter(|s| s.chars().any(char::is_alphanumeric)).rfind(|s| go_ahead(&s.to_lowercase().replace('’', "'")))
}
/// A question whose answer changes nothing that cannot be undone, such as "Should I switch to
/// the other site?". The agent settles those itself. Anything about money, sending, deleting,
/// signing in or accounts is the person's to answer.
pub fn own_call(question: &str, request: &str) -> bool {
    if for_the_computer(question) || starts_anew(question) || another_offered(question, request) { return false; }
    if leave(question, request) || asks_leave(question, request) || own_words(question, request) || told_which(question, request) { return true; }
    if whom(question, request) { return false; }
    let q = question.to_lowercase().replace('’', "'");
    if how_to(&q) { return true; }
    if hands_back(&q) || given_back(&q, request) || next_step(question) || the_rest(&q, request) { return true; }
    if theirs(question) { return false; }
    // Saying that it is stuck is no question: the person should hear that.
    if !q.contains('?') && !["which", "tell me", "please", "let me know", "choose", "confirm"].iter().any(|k| q.contains(k)) { return false; }
    let free = open_to_any(request);
    // What was asked for is gone: something else in its place is for the person to want.
    if !free && ["sold out", "out of stock", "currently unavailable", "no longer available", "is left", "are left", "one left"].iter().any(|k| q.contains(k)) { return false; }
    // A price that was given, and a field that may stay empty, need no words from the person.
    let settled = q.contains("optional") || q.contains("budget") && request.chars().any(|c| c.is_ascii_digit()) && !personal(&q.replace("budget", ""));
    free || settled || !personal(&q)
}

/// Does it tell the person to press or type something that the computer itself keeps for them: its password,
/// a switch among the privacy settings, whether an app may be opened? No site's sign-in, and no question of ours.
pub fn for_the_computer(text: &str) -> bool {
    let q = text.to_lowercase().replace('’', "'");
    let w: Vec<&str> = words(&q).collect();
    let its = ["system settings", "privacy & security", "privacy and security", "touch id", "mac password", "mac's password", "administrator", "admin password", "system extension", "camera extension", "login items", "macos ", "user account control"].iter().any(|k| q.contains(k));
    let does = w.iter().any(|w| matches!(*w, "press" | "click" | "allow" | "enter" | "type" | "approve" | "enable" | "turn" | "switch" | "open" | "confirm" | "authenticate"));
    its && does && !w.iter().any(|w| matches!(*w, "should" | "shall" | "which"))
}
/// Does it say that the computer has to be started anew, or they to sign out and in? That closes all they have
/// open, so it is theirs to do, in auto mode as well. It ends the task: nothing goes on until then.
pub fn starts_anew(text: &str) -> bool {
    let q = text.to_lowercase().replace('’', "'");
    let w: Vec<&str> = words(&q).collect();
    let again = w.iter().any(|w| matches!(*w, "restart" | "restarting" | "reboot" | "rebooting")) || ["log out", "logging out", "sign out and", "sign back in", "log back in"].iter().any(|k| q.contains(k));
    again && (w.iter().any(|w| matches!(*w, "mac" | "macos" | "computer" | "pc" | "windows" | "laptop" | "machine" | "session")))
}
/// "Try again", "once more please": nothing but the request before, another time.
pub fn once_more(request: &str) -> bool {
    let r = request.to_lowercase();
    let w: Vec<&str> = words(&r).filter(|w| !matches!(*w, "please" | "ok" | "okay" | "now" | "just" | "can" | "you" | "and" | "then" | "hey" | "openfall" | "so" | "no")).collect();
    matches!(w.join(" ").as_str(), "try again" | "try it again" | "try that again" | "try once more" | "try one more time" | "retry" | "again" | "once more" | "one more time" | "do it again" | "do that again" | "continue" | "go on" | "keep going" | "carry on" | "phir se" | "phir se karo" | "dobara" | "dobara karo" | "फिर से" | "फिर से करो")
}
/// Does it ask what to write, where the request leaves the words to it: "reply to him", "delete that and send
/// another one", "write something nice"? "Send a message to Ana" does not say what about: that is asked.
pub fn own_words(question: &str, request: &str) -> bool {
    let q = question.to_lowercase().replace('’', "'");
    let writes = |w: &str| matches!(w, "say" | "write" | "send" | "reply" | "respond" | "answer" | "type" | "message" | "text" | "words" | "wording" | "phrase" | "word" | "post" | "read");
    let asks = q.split_inclusive(['.', '?', '!', '\n']).any(|part| {
        let w: Vec<&str> = words(part).collect();
        let near = |i: usize, n: usize, is: &dyn Fn(&str) -> bool| w[i + 1..].iter().take(n).any(|x| is(x));
        let should = |x: &str| matches!(x, "should" | "shall" | "would" | "do" | "to" | "can" | "want" | "like" | "will" | "message" | "text" | "reply");
        (0..w.len()).any(|i| matches!(w[i], "what" | "how") && part.contains('?') && near(i, 3, &should) && near(i, 10, &writes) && !w.iter().any(|x| matches!(*x, "name" | "time" | "day" | "date" | "address" | "number" | "price" | "much" | "many" | "code"))
            || matches!(w[i], "tell" | "give" | "provide" | "share" | "specify" | "dictate" | "need" | "know" | "missing") && near(i, 9, &|x| matches!(x, "text" | "wording" | "words" | "content" | "contents")) && !part.contains("text field"))
            || ["what to write", "what to say", "what to send", "what to reply", "what you want to say", "what you'd like to say", "what it should say", "what the message should"].iter().any(|k| part.contains(k))
    });
    if !asks || words(&q).any(|w| matches!(w, "who" | "whom" | "whose")) { return false; }
    let r = request.to_lowercase().replace('’', "'");
    let w: Vec<&str> = words(&r).collect();
    let has = |all: &[&str]| w.iter().any(|x| all.contains(x));
    // One that was there and is not to stay as it is.
    let old = has(&["delete", "remove", "undo", "unsend", "replace", "instead", "different", "differently", "same", "old", "better", "nicer", "funnier", "shorter", "longer", "rewrite", "reword", "rephrase", "previous"]);
    let another = w.windows(2).any(|p| matches!(p[0], "another" | "new" | "different" | "other" | "better" | "nicer" | "funnier" | "shorter" | "longer") && matches!(p[1], "one" | "message" | "msg" | "reply" | "text" | "version" | "greeting" | "mail" | "email" | "comment" | "wording" | "answer"));
    let some = w.windows(2).any(|p| p[0] == "something" && !matches!(p[1], "to" | "for" | "from" | "in" | "on" | "about" | "that" | "i" | "we"));
    another && old || some && contacts(&r) || super::stands::stands(&r).is_some_and(|s| s.always) || clauses(&r).iter().any(|c| super::stands::only_answers(c) || some && first(c) == "say" || matches!(first(c).as_str(), "greet" | "wish" | "thank" | "congratulate" | "apologise" | "apologize" | "compliment" | "welcome" | "reword" | "rephrase" | "rewrite"))
}
/// Does it ask which one is meant, where that was said: "my last message", "delete that"?
fn told_which(question: &str, request: &str) -> bool {
    let q = question.to_lowercase();
    if words(&q).any(|w| matches!(w, "who" | "whom" | "whose")) || !["which message", "which one", "which of your", "which of my", "which of the", "which of these", "which of those", "which reply", "which comment", "which text", "which mail", "which email"].iter().any(|k| q.contains(k)) { return false; }
    let r = request.to_lowercase();
    let w: Vec<&str> = words(&r).collect();
    // "The last 3 messages" are not one, and "the last message from Ana" may be from any Ana.
    w.windows(2).any(|p| matches!(p[0], "last" | "latest" | "newest" | "previous" | "first" | "oldest" | "recent") && matches!(p[1], "message" | "one" | "reply" | "comment" | "text" | "mail" | "email" | "msg"))
        || w.windows(2).any(|p| matches!(p[0], "delete" | "remove" | "edit" | "change" | "undo" | "unsend" | "fix" | "correct" | "rewrite" | "take") && matches!(p[1], "that" | "this" | "it"))
}
#[test]
fn the_words_of_a_message_are_written_where_they_were_left_to_it() {
    let anew = "No, not this, delete that and send a new message, not like same as old.";
    for q in ["What should the replacement message say? I can remove your latest “Sure, see you at five.” message, but I don’t want to invent what you meant to send instead.", "What should the new message say?", "What would you like me to write instead?", "I can delete it. Please tell me the text of the new message.",
        "What do you want to say to Ana?", "I need the wording of the new one first.", "Which message should I delete, and what should the new message say?", "Tell me what to write and I'll send it.", "What text should I send?"] { assert!(own_call(q, anew), "{q}"); }
    for r in ["reply to Ana", "Reply to him", "keep replying to her", "open the chat and answer Ben", "write something nice to mom", "say something funny to him", "delete my last message and send a different one", "that sounds rude, rewrite it", "send another message, a shorter one, not the same", "wish Ben a happy birthday", "thank him"] {
        assert!(own_call("What should I write?", r) || own_words("What should I write?", r), "{r}");
    }
    assert!(own_call("How should I reply to Ben?", "reply to Ben") && own_call("How would you like me to respond?", "respond to his message"));
    // Nothing says what it is to be about, or it asks for something that only they know.
    for r in ["send a message to Ana", "send a new message to Ana", "write to the team", "text mom", "post on the channel", "send something to Ben", "email my boss about the meeting"] { assert!(!own_words("What should the message say?", r), "{r}"); }
    for q in ["What is your address? He asks for it.", "Who should I send it to?", "What time should I write?", "Which Ana do you mean?", "What is the code?", "How much should I say it costs?"] { assert!(!own_words(q, "reply to Ana"), "{q}"); }
    // Which one it is was said as well.
    for r in ["delete my last message", "delete that and send a new message", "edit my latest message, five instead of six", "remove this message"] { assert!(own_call("Which message should I delete?", r) && !whom("Which message do you mean?", &format!("{r} and send hi to Ana")), "{r}"); }
    for r in ["delete the message to Ana", "delete one of my messages and send hi", "delete my last 3 messages and send hi"] { assert!(!told_which("Which message do you mean?", r), "{r}"); }
    assert!(whom("Which Ana should I send it to?", "delete my last message and send hi to Ana"));
}

/// Does it ask how it is to find something out or to judge it: "How should I determine whether each one is
/// fine to approve?" That is its own work, whatever is approved after it. How to pay, or what to write to
/// someone, is not.
fn how_to(question: &str) -> bool {
    // To verify that they are safe is one thing, to verify an account another.
    let q = ["that", "whether", "if", "each", "them", "these"].iter().fold(question.replace('’', "'"), |q, k| q.replace(&format!("verify {k} "), &format!("check {k} ")));
    let Some(last) = last_question(&q) else { return false };
    let w: Vec<&str> = words(last).collect();
    if w.iter().any(|w| private(w) || matches!(*w, "reply" | "respond" | "say" | "write" | "word" | "phrase" | "sign" | "deliver")) { return false; }
    let judges = |w: &&str| matches!(*w, "determine" | "decide" | "judge" | "tell" | "know" | "evaluate" | "verify" | "assess" | "check" | "review" | "find" | "figure" | "identify" | "recognize" | "recognise" | "inspect");
    let asks = |first: &str, then: &dyn Fn(&&str) -> bool| w.iter().enumerate().any(|(i, x)| *x == first && w[i + 1..].iter().take(6).any(then));
    asks("how", &judges) && !asks("how", &|w| matches!(*w, "many" | "much" | "long" | "often"))
        || asks("what", &|w| matches!(*w, "criteria" | "criterion" | "counts" | "standard" | "standards")) || asks("which", &|w| matches!(*w, "criteria" | "standard" | "standards"))
        || asks("what", &|w| *w == "i") && asks("i", &|w| matches!(*w, "check" | "look" | "verify" | "review" | "inspect"))
}
#[test]
fn how_to_find_out_is_not_asked() {
    let request = "get all of Ana's PRs approved if they are fine";
    for q in ["I found Ana’s PR links. How should I determine whether each one is fine to approve?", "What should I check before I approve them?", "What criteria should I use to approve them?", "How can I tell which PRs are from Ana?", "How do you want me to verify that they are safe to approve?", "What counts as fine here?"] { assert!(own_call(q, request), "{q}"); }
    for q in ["How would you like to pay?", "How should I reply to Ben?", "How many should I order?", "What should I write to Ana?", "How do I know the code that was sent to your phone?", "How should I verify your account?", "Which card should I use?"] { assert!(!how_to(&q.to_lowercase()), "{q}"); }
}

/// The question that a text ends with, if it does. What comes after its mark, such as a smiley, has
/// no letters.
fn last_question(text: &str) -> Option<&str> {
    let text = text.trim_end_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '?' | '？'));
    let body = text.strip_suffix(['?', '？'])?;
    Some(text[body.rfind(['.', '!', '?', '\n', ':', ';']).map_or(0, |i| i + 1)..].trim())
}
/// "Reviewed it, looks fine. Should I approve it?" is no end where that is what was asked for.
pub fn asks_leave(text: &str, request: &str) -> bool {
    // What it offers on top of that is a friendly end.
    let more = |q: &str| words(&q.to_lowercase()).any(|w| matches!(w, "else" | "anything" | "next" | "also" | "too") || !many(request) && !again(request) && matches!(w, "another" | "other" | "others"));
    !another_offered(text, request) && (goes_to_checkout(text, request) || last_question(text).is_some_and(|q| leave(q, request) && !more(q))
        || asks_for_it(text).is_some_and(|q| !more(q) && (leave(q, request) || leave(&format!("{} {q}", text.split(q).next().unwrap_or_default()), request))))
}
/// "Two are in the cart. Shall I proceed to checkout?", when it is to be ordered. The button that places the
/// order asks the person itself: one question is enough.
fn goes_to_checkout(text: &str, request: &str) -> bool {
    wants_order(request) && last_question(text).is_some_and(|q| {
        let q = q.to_lowercase();
        ["to checkout", "to the checkout", "to check out", "with checkout", "with the checkout"].iter().any(|k| q.contains(k))
            && !words(&q).any(|w| matches!(w, "pay" | "payment" | "place" | "card" | "address" | "deliver" | "delivery" | "which" | "or" | "sign" | "login" | "log"))
    })
}
#[test]
fn the_checkout_is_a_part_of_ordering() {
    let asks = "Your cart has two Striped t-shirts at ₹349 each (₹698 total). Shall I proceed to checkout?";
    assert!(asks_leave(asks, "order two striped t-shirts") && !asks_leave(asks, "add two striped t-shirts to my cart"));
    for q in ["Shall I go to checkout and pay with the saved card?", "Shall I place the order?", "Proceed to checkout, or keep looking?", "Which address should I take to checkout?"] { assert!(!goes_to_checkout(q, "order two striped t-shirts"), "{q}"); }
    assert!(!asks_leave("Only Approve and Decline are here, no Delete. Should I Decline it instead? Declining notifies her, and I can't remove it outright.", "delete Asha's request"));
}

/// "Two are in the cart. Shall I place the order?", while the checkout is still to come.
pub fn asks_too_early(text: &str, request: &str, rows: &[String]) -> bool {
    asks_to_pay(text, request)
        && !last_question(text).is_some_and(|q| words(&q.to_lowercase()).any(|w| matches!(w, "card" | "address" | "deliver" | "delivery" | "which" | "or" | "sign" | "login" | "log" | "instead")))
        && rows.iter().any(|r| matches!(r.split_whitespace().nth(1), Some("button" | "link")) && r.split('"').nth(1).is_some_and(|n| {
            let n = n.to_lowercase();
            n.len() < 40 && ["checkout", "check out", "proceed to buy"].iter().any(|k| n.contains(k))
        }))
}
#[test]
fn the_order_is_asked_about_once() {
    let cart = vec!["#5 button \"Proceed to buy\"".to_string()];
    let asks = "Your cart has 2 striped t-shirts at ₹349 each (₹698 total). Should I go ahead and place the order?";
    assert!(asks_too_early(asks, "order two striped t-shirts", &cart) && !asks_too_early(asks, "order two striped t-shirts", &[]));
    assert!(!asks_too_early(asks, "add two striped t-shirts to my cart", &cart));
    assert!(!asks_too_early("It is ₹900 more than you said. Should I order the blue one instead?", "order two striped t-shirts", &cart));
}
/// "It is in the cart for ₹349. Shall I place the order?", when it is to be ordered. Auto mode takes the
/// request for the yes to that, too.
pub fn asks_to_pay(text: &str, request: &str) -> bool {
    let more = |q: &str| words(&q.to_lowercase()).any(|w| matches!(w, "else" | "anything" | "next" | "also" | "too" | "another"));
    wants_order(request) && speaks_of_order(text) && asks_for_it(text).is_some_and(|q| !more(q))
}
#[test]
fn a_question_about_the_order_itself_is_told_from_an_offer() {
    for t in ["It is in the cart for ₹349. Shall I place the order?", "Everything is ready at checkout, total ₹349. Do you want me to order it now?", "Ready to order: 1 Margherita, ₹349. Should I go ahead?"] { assert!(asks_to_pay(t, "order a margherita from swiggy"), "{t}"); }
    for t in ["Ordered it! Shall I order something else too?", "The order is placed 🍕", "Pizza Hut is closed now."] { assert!(!asks_to_pay(t, "order a margherita from swiggy"), "{t}"); }
    assert!(!asks_to_pay("It is in the cart. Shall I place the order?", "put a margherita in my cart"));
}

/// A login, a code, a payment: nobody but the person gets past these.
fn private(q: &str) -> bool {
    words(q).any(|w| matches!(w, "pay" | "payment" | "card" | "password" | "passcode" | "code" | "otp" | "captcha" | "human" | "robot" | "sign" | "signed" | "login" | "log" | "logged" | "account" | "verify" | "verification" | "permission" | "permissions" | "allow"))
}
/// Handing the work back: opening and reading things is what it is here for, and so is moving them about:
/// "I couldn't add it. Could you place it on Track 2 so I can split it?" What only the person has, knows or can
/// reach stays theirs ("please add your number", "please insert the disc"), and so does an order.
fn hands_back(q: &str) -> bool {
    if private(q) { return false; }
    let after = |asks: &[&str], is: &dyn Fn(&str) -> bool| asks.iter().any(|ask| q.match_indices(ask).any(|(i, _)| is(&q[i + ask.len()..])));
    after(&["could you ", "can you ", "please ", "you need to ", "you can "], &|rest| ["open", "click", "scroll", "go to", "navigate", "switch to", "return to", "search"].iter().any(|k| rest.starts_with(k)))
        || after(&["could you ", "can you ", "would you ", "please ", "you need to ", "you'll need to ", "you will need to ", "you have to ", "need you to "], &|rest| {
            // Only what is to be done, not what is to come after it.
            let part = rest.split(['.', ',', '?', '!', ';', '\n']).next().unwrap_or_default();
            let part = [" so ", " then ", " and tell ", " and let me ", " and say ", " and i", " when ", " once ", " before ", " after "].iter().fold(part, |p, k| p.split(k).next().unwrap_or(p));
            let mut w = words(part).skip_while(|w| matches!(*w, "just" | "manually" | "first" | "now" | "also" | "kindly" | "quickly" | "please"));
            w.next().is_some_and(|w| matches!(w, "place" | "drag" | "drop" | "put" | "move" | "add" | "insert" | "press" | "tap" | "hit" | "paste" | "close" | "resize" | "zoom" | "trim" | "split" | "cut" | "crop" | "rotate" | "adjust" | "position" | "align" | "draw" | "refresh" | "reload"))
                && { let what = w.collect::<Vec<_>>().join(" "); !personal(&what) && !words(&what).any(theirs_alone) }
        })
}
/// What is in the room or in the person's head, and money: nothing that can be done on the screen for them.
fn theirs_alone(w: &str) -> bool {
    matches!(w, "you" | "your" | "yours" | "order" | "orders" | "bid" | "bet" | "stake" | "wager" | "money" | "funds" | "cash" | "balance" | "deposit" | "amount" | "detail" | "details" | "information" | "info" | "context"
        | "usb" | "stick" | "disc" | "disk" | "paper" | "printer" | "cable" | "plug" | "charger" | "battery" | "phone" | "router" | "device" | "lid" | "finger" | "camera" | "microphone" | "mic" | "headphones" | "dongle" | "call")
}
/// "Please sign in the signature area" is no answer to "sign and submit the booking": the request says
/// who is to do it. Not where only the person can: signing in, paying, a code.
fn given_back(q: &str, request: &str) -> bool {
    let signature = q.contains("signature");
    if private(&if signature { q.replace("sign ", " ") } else { q.to_string() }) { return false; }
    let told: Vec<String> = clauses(request).iter().map(|c| first(c)).filter(|w| w.len() > 2 && !matches!(w.as_str(), "tell" | "ask" | "say" | "show" | "find" | "get" | "let" | "make" | "choose" | "pick" | "select" | "enter" | "log" | "login" | "buy" | "order" | "send")).collect();
    ["could you ", "can you ", "please ", "you need to ", "you'll need to "].iter().any(|ask| q.match_indices(ask).any(|(i, _)| words(&q[i + ask.len()..]).next().is_some_and(|w| told.iter().any(|t| t == w) && (w != "sign" || signature))))
}
/// "I need to inspect more listings.": what it says it would do next is its own to do, and no end.
pub fn next_step(text: &str) -> bool {
    let q = text.to_lowercase().replace('’', "'");
    if private(&q) || q.contains('?') || ["which", "tell me", "please", "let me know"].iter().any(|k| q.contains(k)) { return false; }
    // "I haven't checked the result yet." Then that is what to do now.
    if ["i haven't ", "i have not ", "i've not "].iter().find_map(|k| q.trim_start().strip_prefix(k)).is_some_and(|rest| {
        words(rest).find(|w| !matches!(*w, "yet" | "actually" | "been" | "able" | "to")).is_some_and(|w| ["check", "look", "search", "verif", "read", "open", "visit"].iter().any(|k| w.starts_with(k)))
    }) { return true; }
    // "It fails for negative numbers. I'll fix it by starting from the first one, then run the tests again."
    if q.contains(", then ") && ["i'll ", "i will ", "i'm going to "].iter().any(|k| q.match_indices(k).any(|(i, _)| q[i + k.len()..].split(". ").next().is_some_and(|rest| rest.contains(", then ") && !["remind", "wait", "be ", "leave", "stop"].iter().any(|w| rest.starts_with(w))))) { return true; }
    // "All is filled in. I'm ready to continue to guest details."
    if ["i'm ready to continue", "i'm ready to proceed", "i am ready to continue", "ready to continue to ", "ready to proceed to "].iter().any(|k| q.contains(k)) && !["order", "pay", "purchase", "checkout", "when you", "whenever", "once you", "if you"].iter().any(|k| q.contains(k)) { return true; }
    // "I'll count its words now.": whatever that is, it is to come. "I'll leave it to you now" is an end.
    if ["i'll ", "i will ", "let me ", "i'm going to ", "i am going to "].iter().any(|k| q.match_indices(k).any(|(i, _)| {
        let rest = q[i + k.len()..].split(". ").next().unwrap_or_default();
        words(rest).last().is_some_and(|w| matches!(w, "now" | "next")) && !words(rest).next().is_some_and(|w| matches!(w, "be" | "leave" | "let" | "stop" | "rest" | "wait" | "take" | "go"))
    })) { return true; }
    // "I'm trimming it to six seconds next.", "I'm cutting it now." Not what runs by itself, like a song or a download.
    if ["i'm ", "i am "].iter().any(|k| q.match_indices(k).any(|(i, _)| {
        let rest = q[i + k.len()..].split(". ").next().unwrap_or_default();
        let (doing, end) = (words(rest).find(|w| !matches!(*w, "now" | "just" | "still" | "also")).unwrap_or_default(), words(rest).last().unwrap_or_default());
        doing.ends_with("ing") && (end == "next" || end == "now" && !["wait", "leav", "stop", "rest", "play", "listen", "watch", "remind", "download", "upload", "install", "export", "copy", "sav", "go", "keep", "tak", "do", "be", "show", "look"].iter().any(|w| doing.starts_with(w)))
    })) { return true; }
    ["i'm ", "i am ", "i need to ", "i still need to ", "i have to ", "i'd need to ", "i would need to ", "i'd have to ", "i would have to ", "i'll ", "i will ", "let me ", "i should ", "i must ", "i am going to ", "i'm going to "].iter().any(|k| q.match_indices(k).any(|(i, _)| {
        let doing = words(&q[i + k.len()..]).find(|w| !matches!(*w, "now" | "first" | "also" | "still" | "just" | "next" | "then" | "keep" | "continue" | "start" | "to" | "need" | "have"));
        doing.is_some_and(|w| matches!(w, "see" | "go" | "going" | "read" | "reading" | "try" | "press") || ["inspect", "look", "check", "open", "scroll", "search", "find", "review", "compar", "brows", "load", "view", "navigat", "explor", "examin", "scan", "visit", "click", "select", "locat", "identif"].iter().any(|k| w.starts_with(k)))
    }))
}

#[test]
fn what_it_is_about_to_do_is_no_end() {
    for t in ["Lake.mp4 is at the beginning of Track 1. I’m trimming it to about six seconds next. ⏱️", "I'm cutting it in half now.", "The title is there, I am also moving it next"] { assert!(next_step(t), "{t}"); }
    for t in ["Your song is on. I'm playing it now 🎵", "I'm downloading it now.", "Trimmed it. I'm leaving it there now.", "I'm done now.", "It is trimmed, and Lake.mp4 comes next."] { assert!(!next_step(t), "{t}"); }
}

/// "You asked for two and one is in the cart. Should I add another?": the request has said so. Not
/// where something stands in the way of it, and never paying, sending or deleting.
fn the_rest(q: &str, request: &str) -> bool {
    let any = |s: &str, k: &[&str]| k.iter().any(|k| s.contains(k));
    let Some(act) = ["should i ", "shall i ", "want me to ", "like me to "].iter().find_map(|k| q.split_once(k)).map(|(_, act)| act.split(" before ").next().unwrap_or(act)) else { return false };
    (again(request) || many(request) || any(q, &["you requested", "you asked for", "you wanted", "your request"]))
        && any(act, &["another", "one more", "second", "quantity", "the other", "the rest", "remaining", "missing", "continue", "go on"])
        && !theirs(act) && !act.contains(" or ") && !any(q, &["out of stock", "sold out", "available", "only one", "left", "limit", "maximum", "minimum", "more expensive"])
}

/// Did the person leave the choice open?
fn open_to_any(request: &str) -> bool {
    let r = request.to_lowercase();
    words(&r).any(|w| w == "any") || ["whatever", "anything", "your choice", "you decide", "you choose", "you pick", "up to you", "don't ask", "do not ask", "stop asking", "just do", "go ahead", "surprise me"]
        .iter().any(|k| r.contains(k))
}

/// Does the request send something to someone?
pub(super) fn contacts(request: &str) -> bool {
    clauses(request).iter().any(|c| matches!(first(c).as_str(), "message" | "text" | "send" | "write" | "reply" | "call" | "email" | "mail" | "dm" | "tell" | "ping" | "invite" | "share" | "forward")
        && !matches!(words(c).nth(1), Some("me" | "us")))
}
/// Is this about whom to write to, or what goes to them? That is never picked for the person, nor
/// taken from what they said another time.
pub fn whom(question: &str, request: &str) -> bool {
    let q = question.to_lowercase();
    contacts(request) && !told_which(question, request) && words(&q).any(|w| matches!(w, "which" | "who" | "whom" | "identify" | "mean" | "meant" | "intended"))
        && !["which app", "which browser", "which site", "which website", "which service", "which date", "which day"].iter().any(|k| q.contains(k))
}
#[test]
fn what_was_sent_or_ordered_by_its_own_words() {
    for t in ["Sent hi to Ana", "Message sent.", "Replied to Bob", "Posted it."] { assert!(says_sent(t), "{t}"); }
    for t in ["Wrote “I sent it” into the note", "Not sent yet", "Drafted the mail", "Should it be sent?", "Hi is in the message field"] { assert!(!says_sent(t), "{t}"); }
    for t in ["Ordered a pizza.", "Your order was placed", "Bought it"] { assert!(says_ordered(t), "{t}"); }
    for t in ["The pizza is in the cart, ready to order", "The order is not placed yet", "Checkout is open"] { assert!(!says_ordered(t), "{t}"); }
    assert!(wants_sent("say hello to Ana") && wants_sent("ask Ben if he is coming") && !wants_sent("ask me again") && !wants_sent("say us"));
    assert!(wants_sent("send hi to Ana") && wants_sent("open slack and message Ana that I am late") && !wants_sent("did Ana reply?") && !wants_sent("open the message from Ana") && !wants_sent("tell me the time"));
}

/// Is this the human check of a page that they are asked to do?
pub fn for_a_person(question: &str) -> bool {
    let q = question.to_lowercase();
    ["captcha", "human check", "robot check", "you're human", "you are human", "not a robot"].iter().any(|k| q.contains(k))
}
/// Does it ask them to type their password? They do that themselves, and the task goes on by itself then.
pub fn for_their_password(question: &str) -> bool {
    let q = question.to_lowercase();
    let w: Vec<&str> = words(&q).collect();
    w.iter().any(|w| matches!(*w, "password" | "passwort" | "passcode")) && w.iter().any(|w| matches!(*w, "type" | "enter" | "fill" | "put")) && !w.iter().any(|w| matches!(*w, "typed" | "entered" | "which" | "what"))
}
#[test]
fn a_password_is_theirs_to_type() {
    for t in ["Please type the password and press Login, then I'll go on.", "Enter your password in the field and I'll continue."] { assert!(for_their_password(t), "{t}"); }
    for t in ["What is the password?", "You are signed in.", "Which password should I enter?"] { assert!(!for_their_password(t), "{t}"); }
}
/// Is a form to be filled in?
pub fn fills_form(request: &str) -> bool {
    let r = request.to_lowercase();
    let w: Vec<&str> = words(&r).collect();
    let any = |k: &[&str]| w.iter().any(|w| k.contains(w));
    any(&["form", "forms", "application", "applications"]) && any(&["fill", "complete", "finish", "apply", "submit"])
        || any(&["apply"]) && any(&["job", "jobs", "role", "roles", "position", "internship"])
        || any(&["resume", "cv"]) && any(&["attach", "upload", "submit"])
}
/// Do they say themselves what is to stand in the form: "fill this in: Asha Rao, Pune, 4 years"?
pub fn tells_enough(request: &str) -> bool {
    request.split_once(':').is_some_and(|(_, told)| !told.starts_with("//") && told.split([',', ';', '\n']).filter(|p| !p.trim().is_empty()).count() >= 2)
}
/// Is a new document, note or the like asked for, and not something in the one that is open?
pub fn wants_new(request: &str) -> bool {
    let r = request.to_lowercase();
    let w: Vec<&str> = words(&r).collect();
    let thing = |w: &str| matches!(w, "document" | "doc" | "note" | "file" | "sheet" | "spreadsheet" | "presentation" | "drawing" | "canvas" | "page" | "email" | "mail");
    w.iter().enumerate().any(|(i, x)| *x == "new" && w[i + 1..].iter().take(2).any(|x| thing(x)) && !w[..i].iter().rev().take(2).any(|x| matches!(*x, "the" | "this" | "my")))
}
/// The key that opens a new document.
pub fn opens_new(line: &str) -> bool {
    matches!(line.trim().to_lowercase().replace(' ', "").as_str(), "keycmd+n" | "keyctrl+n" | "keycommand+n" | "keycontrol+n")
}
/// A step that makes something new: that key, a menu command or a button that says so.
pub fn makes_new(line: &str) -> bool {
    let low = line.trim().to_lowercase();
    opens_new(line) || (low.starts_with("menu") || low.starts_with("click")) && words(&low).any(|w| matches!(w, "new" | "blank" | "compose" | "create"))
}
/// Is something to be looked up, so that what is known by heart will not do?
pub fn from_reading(request: &str) -> bool {
    let low = format!(" {} ", words(&request.to_lowercase()).collect::<Vec<_>>().join(" "));
    [" look up ", " look it up ", " look them up ", " looked up ", " find out ", " research ", " google "].iter().any(|k| low.contains(k)) || crate::net::navigation::looked_up_on(request).is_some()
}
/// Are facts looked up only to be written down somewhere else, or compared? Then no page has to be opened for them.
pub fn gathers(request: &str) -> bool {
    let low = format!(" {} ", words(&request.to_lowercase()).collect::<Vec<_>>().join(" "));
    let any = |k: &[&str]| k.iter().any(|k| low.contains(&format!(" {k} ")));
    let compares = any(&["compare", "comparison", "by how much", "difference between", "which is the largest", "which is larger", "which is bigger", "which is older"])
        && !any(&["price", "prices", "cost", "costs", "cheap", "cheaper", "cheapest", "buy", "shop", "product", "products", "open", "go to", "visit", "show", "tab", "tabs"]);
    from_reading(request) && compares || from_reading(request) && any(&["write", "put", "note", "type", "make", "create", "save", "list"]) && any(&["document", "doc", "note", "notes", "file", "textedit", "notepad", "table", "sheet", "list", "word", "pages"]) && !any(&["open", "go to", "visit", "show", "screenshot", "copy"])
}
/// The numbers of a text that are too exact to be said by heart, and stand nowhere in what was read.
pub fn by_heart(text: &str, read: &std::collections::HashSet<String>, request: &str) -> Vec<String> {
    let asked = crate::net::read::numbers(request);
    crate::net::read::numbers(text).into_iter().filter(|n| n.len() > 2 && !read.contains(n) && !asked.contains(n) && !n.parse::<u32>().is_ok_and(|y| (1900..2100).contains(&y))).collect()
}
/// Are figures to be read off a page or a window, and told? Sums and the like stand nowhere.
pub fn reads_off(request: &str) -> bool {
    let low = format!(" {} ", words(&request.to_lowercase()).collect::<Vec<_>>().join(" "));
    let any = |k: &[&str]| k.iter().any(|k| low.contains(&format!(" {k} ")));
    any(&["here", "this page", "this site", "this list", "this window", "on screen", "on the screen", "open", "go to", "visit"])
        && any(&["points", "price", "prices", "cost", "costs", "votes", "stars", "comments", "views", "score", "scores", "how many", "how much", "downloads", "likes", "rating", "ratings", "reviews", "number", "numbers"])
        && !any(&["total", "sum", "average", "altogether", "together", "in all", "difference", "convert", "percent", "count", "add", "more than", "calculate", "words"])
}
/// Are words of a page to be put into something else: "paste a quote from there into a new document"?
pub fn carries_words(request: &str) -> bool {
    let low = format!(" {} ", words(&request.to_lowercase()).collect::<Vec<_>>().join(" "));
    let any = |k: &[&str]| k.iter().any(|k| low.contains(&format!(" {k} ")));
    any(&["copy", "paste"]) && any(&["quote", "sentence", "paragraph", "line", "title", "titles", "headline", "headlines", "name", "names", "address", "number", "price", "words", "text", "answer"])
        && any(&["document", "doc", "note", "notes", "textedit", "notepad", "word", "email", "mail", "message", "field", "search"]) && !any(&["image", "picture", "file", "files", "clipboard", "whole", "entire", "all of it"])
}
/// What has to be seen of a page before this can be told: its end, or all of it. What came last in time is no matter of place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reach { End, All }
pub fn reaches(request: &str) -> Option<Reach> {
    let low = request.to_lowercase();
    let w: Vec<&str> = words(&low).collect();
    let has = |k: &[&str]| w.iter().any(|w| k.contains(w));
    let things = &["quote", "comment", "item", "entry", "row", "line", "link", "paragraph", "section", "book", "product", "result", "name", "word", "sentence", "answer", "question", "reply", "step", "chapter", "picture", "image", "heading", "one"];
    let here = has(&["here", "there", "page", "list", "category", "table", "site"]);
    let asks = has(&["tell", "what", "what's", "which", "who", "who's", "how", "read", "find"]);
    if !here || !asks { return None; }
    if w.windows(2).any(|p| matches!(p[0], "last" | "final" | "bottom") && things.contains(&p[1])) || low.contains("at the bottom") || low.contains("at the end of the") { return Some(Reach::End); }
    let most = has(&["cheapest", "dearest", "highest", "lowest", "longest", "shortest", "biggest", "largest", "oldest", "newest", "fewest"]) || low.contains("most expensive") || low.contains("least expensive");
    let count = low.contains("how many") && w.windows(3).any(|p| matches!(p, ["on", "this", "page"] | ["in", "this", "list"] | ["on", "the", "page"] | ["in", "this", "category"] | ["in", "this", "table"]));
    (most && !has(&["price", "prices"]) || most && has(&["this", "category", "list", "page"]) || count).then_some(Reach::All)
}
/// Is it asked for that something is kept in a file?
pub fn keeps(request: &str) -> bool {
    words(&request.to_lowercase()).any(|w| ["save", "saving", "export", "store", "keep", "file", "folder", "call", "name", "desktop", "documents", "pdf", "docx", "txt", "csv"].contains(&w) || w.starts_with("saved") || w.starts_with("called") || w.starts_with("named"))
}
/// A step that saves what stands in front.
pub fn saves(line: &str) -> bool {
    let low = line.trim().to_lowercase();
    matches!(low.replace([' ', '"', '\''], "").as_str(), "keycmd+s" | "keyctrl+s" | "keycommand+s" | "keycontrol+s") || low.starts_with("menu") && low.trim_end_matches(['"', '…', '.']).rsplit('>').next().is_some_and(|l| matches!(l.trim(), "save" | "save as"))
}
#[test]
fn what_is_known_by_heart_is_not_looked_up() {
    assert_eq!(each("look up the population of Iceland and of Malta on Wikipedia and write both into a new TextEdit document").0, Wants::No);
    assert_ne!(each("look up the links in Ana's message and write them down").0, Wants::No);
    let read = crate::net::read::numbers("Population 394,324 in 2026, area 103125").into_iter().collect();
    assert!(gathers("look up the population of Malta on Wikipedia and write it into a new document") && !gathers("open Wikipedia and look up Malta") && !gathers("look up a pen on Amazon"));
    assert!(from_reading("look up the population of Iceland") && from_reading("get it from wikipedia") && !from_reading("write a list of three fruits"));
    assert_eq!(by_heart("Iceland: about 395,000 (2026)", &read, "look it up"), ["395000"]);
    assert!(by_heart("Iceland: 394,324 (2026), 12 towns, 250 g", &read, "250 g").is_empty());
    assert!(gathers("compare the populations of Norway, Sweden and Denmark on Wikipedia and tell me which is the largest") && !gathers("compare the prices of kettles on Amazon") && !gathers("open Wikipedia and compare Norway and Sweden"));
    assert!(carries_words("find a quote by Albert Einstein and paste it into a new TextEdit document") && !carries_words("copy the picture into the document") && !carries_words("copy this text"));
    assert_eq!(reaches("on quotes.toscrape.com go to page 3 and tell me who said the last quote there"), Some(Reach::End));
    assert_eq!(reaches("what is the cheapest book on this page?"), Some(Reach::All));
    assert_eq!(reaches("how many books are on this page"), Some(Reach::All));
    for r in ["who won the last race", "read my last email", "open the last link here", "what was the last word of the king", "what is the oldest city in Europe", "play the last game here"] { assert_eq!(reaches(r), None, "{r}"); }
    assert!(reads_off("open Hacker News and tell me the title and points of the top three stories") && reads_off("how many comments does the third story here have"));
    assert!(!reads_off("what is the total price of the things here") && !reads_off("how many people live in Malta") && !reads_off("open the calculator"));
    assert!(missing_from_result("make a small table with both in a new document", &[], "Made the table.", None, true).is_empty());
    assert!(saves("key \"cmd+s\"") && saves("key cmd+s") && saves("menu \"File > Save…\"") && !saves("menu \"File > New\"") && !saves("click \"Save\""));
    assert!(keeps("write a list and save it") && keeps("in a new file called plan") && !keeps("make a small table in a new TextEdit document"));
}
/// Text for where the cursor is.
pub fn types_on(line: &crate::engine::lines::Line) -> bool {
    matches!(line, crate::engine::lines::Line::Act { verb, target: None, .. } if verb == "type")
}
#[test]
fn a_new_document_is_not_the_one_that_is_open() {
    for r in ["open textedit, make a new document and write a list", "create a new google doc about cats", "start a new blank page", "new note: buy milk"] { assert!(wants_new(r), "{r}"); }
    for r in ["write in the new document", "what is new in this file", "open a new tab", "add milk to the note"] { assert!(!wants_new(r), "{r}"); }
    assert!(makes_new("menu \"File > New\"") && makes_new("click \"New note\"") && makes_new("key cmd+n") && !makes_new("type \"new\"") && !makes_new("open \"TextEdit\""));
    assert!(opens_new("key cmd+n") && opens_new("key Ctrl+N") && !opens_new("key cmd+t"));
}
/// A form that wants a resume, not just an address.
pub fn wants_resume(request: &str) -> bool {
    let r = request.to_lowercase();
    let found = words(&r).any(|w| matches!(w, "resume" | "cv" | "job" | "jobs" | "apply" | "career" | "careers" | "internship" | "vacancy"));
    found
}
/// "Fill the form but don't submit": the end is a form that is filled in and stays there.
pub fn never_submits(request: &str) -> bool {
    let r = request.to_lowercase().replace(['’', '\''], "");
    ["dont submit", "do not submit", "without submitting", "not submit", "never submit", "dont send", "do not send", "without sending", "dont apply", "do not apply", "without applying"].iter().any(|k| r.contains(k))
}
/// Can nobody but the person do this: sign in, a code, the number of a card, a human check? In auto mode
/// nothing else is asked.
pub fn by_hand(question: &str) -> bool {
    if for_the_computer(question) || starts_anew(question) { return true; }
    let q = question.to_lowercase();
    let all: Vec<&str> = words(&q).collect();
    let has = |k: &[&str]| all.iter().any(|w| k.contains(w));
    has(&["password", "passwords", "passcode", "otp", "captcha", "pin", "cvv", "cvc", "2fa", "login", "signin", "robot", "fingerprint", "passkey", "authenticator"])
        || all.windows(2).any(|p| matches!(p, ["sign", "in"] | ["log", "in"] | ["signed", "in" | "out"] | ["logged", "in" | "out"] | ["touch" | "face", "id"] | ["card", "number" | "details"] | ["human", "check"] | ["you're" | "are", "human"]))
        || has(&["code", "codes"]) && !has(&["source", "review", "merge", "write", "run", "file", "function", "change", "changes", "commit", "push", "test", "tests", "editor", "coupon", "promo", "discount"])
}
#[test]
fn what_only_they_can_do_is_told_from_the_rest() {
    for q in ["Please sign in to Swiggy first, then say continue.", "What's the code that was sent to your phone?", "Enter the OTP and I'll go on", "The site wants your password.", "It needs Touch ID. Can you confirm?", "Please do the human check", "I need your card number to pay."] { assert!(by_hand(q), "{q}"); }
    for q in ["Should I place the order for ₹349?", "Should I merge the code?", "Shall I pay now?", "Do you want me to delete all 12?", "Which pizza should I order?", "Is there a coupon code I should use?", "Shall I run the code?"] { assert!(!by_hand(q), "{q}"); }
}

/// Can only the person answer this: money, a login, a code, or a go-ahead for what cannot be
/// undone? "Who should I send it to?" is not one of these yet: that can be looked up first.
pub fn needed(question: &str) -> bool {
    let q = question.to_lowercase();
    let has = |k: &[&str]| words(&q).any(|w| k.contains(&w));
    theirs(question) && (has(&["pay", "payment", "card", "password", "passcode", "code", "otp", "captcha", "human", "account", "login", "log", "logged", "sign", "signed"])
        || !has(&["which", "who", "whom", "identify"]))
}

/// Does the screen show what such a question is about: a place to sign in, a payment, a code? Asked
/// before anything was opened, it is a guess of what may come. An order or a message to many is no such thing.
pub fn shown(question: &str, rows: &[String]) -> bool {
    let q = question.to_lowercase();
    let about: Vec<&str> = words(&q).filter(|w| private(w)).collect();
    about.is_empty() || rows.iter().any(|r| { let r = r.to_lowercase(); let shown = words(&r).any(|w| about.contains(&w)); shown })
}

/// Does the question name two things on the screen that both fit a word of the request, such as
/// "Sam Lee or Sam Roy"? Then only the person can tell. What to buy or to play is a free choice.
pub fn between(question: &str, request: &str, rows: &[String]) -> bool {
    if open_to_any(request) || looks_up(request) || wants_cart(request) || told_which(question, request) { return false; }
    let plain = |s: &str| format!(" {} ", words(&s.to_lowercase()).collect::<Vec<_>>().join(" "));
    let (question, request) = (plain(question), plain(request));
    let small = |w: &str| w.len() < 3 || DO.contains(&w) || super::memory::topic(w).is_empty();
    let r: Vec<&str> = request.split_whitespace().collect();
    // "Send a message": not one of the messages that are there.
    let meant = |w: &str| !small(w) && (0..r.len()).any(|i| r[i] == w && (i == 0 || !matches!(r[i - 1], "a" | "an" | "some")));
    let rows: Vec<String> = rows.iter().map(|r| plain(r)).collect();
    let q: Vec<&str> = question.split_whitespace().collect();
    let shown: Vec<_> = q.windows(2).filter(|w| (meant(w[0]) || meant(w[1])) && !small(w[0]) && !small(w[1])
        && rows.iter().any(|r| r.contains(&format!(" {} {} ", w[0], w[1])))).collect();
    shown.iter().any(|a| shown.iter().any(|b| meant(a[0]) && a[0] == b[0] && a[1] != b[1] || meant(a[1]) && a[1] == b[1] && a[0] != b[0]))
}

/// Something only the person knows: whom they mean, what they want to spend, their own details,
/// the words of a message, or a time.
fn personal(q: &str) -> bool {
    ["budget", "price range", "how much", "spend", "your name", "full name", "phone", "email", "e-mail", "address", "your number", "size", "birth", "how old", "your age",
     "what time", "which time", "which day", "what day", "which date", "what date", "when ", "which file", "which document", "which photo", "which folder", "which account",
     "should i write", "should i say", "should it say", "should i type", "should i call it", "like me to write", "like me to say", "want to say", "subject", "title", "how many"].iter().any(|k| q.contains(k))
        || words(q).any(|w| matches!(w, "who" | "whom" | "whose"))
        || q.contains("message") && words(q).any(|w| matches!(w, "what" | "say" | "saying" | "write" | "words" | "wording"))
}

/// Is this question about money, sending, deleting, signing in or an account?
pub fn theirs(question: &str) -> bool {
    let q = question.to_lowercase();
    // "Which one should I order?" picks a thing; "Should I order it?" spends money.
    let picks = ["which", "what kind", "what type", "what sort", "what flavour", "what flavor", "what colour", "what color"].iter().any(|k| q.trim_start().starts_with(k));
    if picks && !words(&q).any(|w| matches!(w, "pay" | "payment" | "delete" | "remove" | "cancel" | "send" | "post" | "account" | "card" | "password" | "code" | "otp" | "share")) { return false; }
    let theirs = ["pay", "payment", "place", "order", "checkout", "buy", "purchase", "delete", "remove", "cancel", "send", "post", "publish", "submit", "approve", "reject", "merge", "deploy",
        "password", "passcode", "code", "otp", "captcha", "human", "sign", "signed", "login", "log", "logged", "account", "subscribe", "card", "install", "share", "permission", "allow"];
    q.split(|c: char| !c.is_alphanumeric()).any(|w| theirs.contains(&w))
}

#[test]
fn some_good_ones_are_not_all_of_them() {
    for r in ["check my profile and based on it find some good jobs for me and fill their job forms but dont apply", "find me some links about rust"] { assert!(matches!(each(r).0, Wants::No), "{r}"); }
    assert!(!matches!(each("approve all the PRs in that message").0, Wants::No));
    assert!(wants_resume("apply for this role") && fills_form("attach my resume here") && !wants_resume("fill this form with my address") && !fills_form("add my new job to my resume"));
    assert!(fills_form("find some good jobs and fill their job forms but dont apply") && never_submits("fill the form but don't submit") && !fills_form("what is this form about"));
}
#[test]
fn once_more_is_the_request_before() {
    for yes in ["Try again.", "try again please", "Okay, once more", "Continue"] { assert!(once_more(yes), "{yes}"); }
    for no in ["try again with Chrome", "play again", "again the second one", "open Notes"] { assert!(!once_more(no), "{no}"); }
}
#[test]
fn continue_is_no_work_of_its_own() {
    let did = ["Click “Start Virtual Camera”".to_string(), "Open obsproject.com/download".into(), "Download installer".into()];
    assert_eq!(left_out("Download OBS and set up the virtual camera.\nContinue", &did, "OBS is set up", &[], false), None);
    let line = |l: &str| crate::engine::lines::parse(l).unwrap().unwrap();
    assert!(safe_after_change(&line("open \"obs-studio-33.dmg\"")) && !safe_after_change(&line("open \"Notes\"")));
}
#[test]
fn what_was_asked_for_is_not_asked_again() {
    let all = "open all the pull requests from Ana's last message and approve them";
    for q in ["Should I approve PR 1240?", "Should I approve the PRs 12, 31 and 1240?", "Should I approve this pull request?", "The change looks fine. Approve it?", "Do you want me to submit the review with Approve?", "This one touches the login. Shall I go ahead and approve it anyway?", "Would you like me to approve the other two as well?"] { assert!(own_call(q, all), "{q}"); }
    for text in ["I looked at both. Should I approve them?", "PR 14 changes the login code. Do you want me to approve it? 🙂",
        "Approving PRs is a consequential action. Please confirm you want me to approve all three PRs from Ana: acme/api#12, acme/web#9, and acme/web#31.", "I can approve these, but I need your confirmation first.", "This will submit an approval on GitHub. Should I proceed?", "Ready to approve all of them. Is that ok?", "Before I approve them, please confirm.", "I’m about to approve 5 pull requests. Do you want me to go ahead?"] { assert!(asks_leave(text, all) || own_call(text, all), "{text}"); }
    // More than was asked for, or a real question, is the person's.
    for q in ["Should I merge it?", "Should I delete the branch?", "Which account should I use?", "Should I approve all 40 requests?"] { assert!(!own_call(q, all), "{q}"); }
    for text in ["All five are approved ✅", "Approved all five. Should I merge them too?", "Approved. Anything else?", "Is the login meant to change?"] { assert!(!asks_leave(text, all), "{text}"); }
    assert!(own_call("Should I accept the invitation?", "accept Ana's invite") && own_call("Shall I merge it?", "merge the release branch") && own_call("Should I call Ana now?", "call Ana"));
    assert!(!own_call("Should I approve it?", "what does this pull request change") && !own_call("Should I approve it?", "review it but don't approve it"));
}

#[test]
fn small_choices_are_not_questions() {
    assert!(own_call("Amazon.com is showing items that cannot ship to India. Should I switch to Amazon.in and search there under 20,000?", "find a monitor"));
    assert!(own_call("Which colour do you prefer?", "get me a pen, whatever you like"));
    assert!(!own_call("Which size are your shoes?", "find my size"));
    for q in ["Which cable type do you need?", "Which restaurant should I order from?", "What kind of rice would you like?", "Do you prefer red or blue?"] { assert!(own_call(q, "get me one"), "{q}"); }
    assert!(own_call("Archiving will remove all newsletter emails from your inbox. May I proceed?", "archive every newsletter"));
    assert!(own_call("Should I remove the cable from the cart?", "take that cable out of my cart again") && own_call("Do you want me to send it now?", "send hi to Ana"));
    assert!(!own_call("Should I send it to all 40 people?", "send the notes to the team") && !own_call("Should I delete all 12 files?", "delete the old report"));
    assert!(!own_call("What should I send?", "send a message to Ana"));
    assert!(own_call("Please sign in the signature area, then tell me when it's ready to submit.", "Book a stay in Goa for Sam Lee. Sign and submit the booking.") && own_call("Please crop the photo first.", "crop the photo and export it"));
    for (q, r) in [("Please sign in to your account.", "sign in and book a room"), ("Please sign in to the site to continue.", "sign the form and submit it"), ("Please pay in the app.", "pay the bill"), ("Please enter the code.", "enter the code and go on")] { assert!(!own_call(q, r), "{q}"); }
    assert!(!own_call("Should I send it?", "write hi to Ana but don't send it") && !own_call("Should I remove it?", "find the cable"));
    assert!(!own_call("Should I delete it?", "take a photo") && !own_call("Should I send it?", "tell me what is on the screen"));
    assert!(!own_call("May I proceed to delete the account?", "delete my account") && !own_call("Should I delete it?", "clean this up"));
    assert!(own_call("Could you open Mum's email or provide its date?", "put mum's dinner in my calendar"));
    assert!(own_call("Which Amazon marketplace should I use? The 500 budget depends on the currency.", "a cable under 500") && own_call("What phone number should I enter? It is optional.", "fill it in"));
    assert!(!own_call("I cannot find a button for that.", "do it"), "being stuck is not a question");
    // The request says how many. What stands in the way, and what costs money, is for the person.
    let two = "order two striped t-shirts";
    for q in ["The checkout currently shows one striped t-shirt, but you requested two. Should I go back and add another before placing the order?", "One is in the cart. Do you want me to increase the quantity?", "One of them is in. Shall I add the second one?"] { assert!(own_call(q, two), "{q}"); }
    for q in ["You requested two, but only one is left. Should I add another colour?", "Both are in. Should I continue and place the order?", "The second one is sold out. Should I continue with one?", "You asked for red, but it is sold out. Should I take the blue one?"] { assert!(!own_call(q, two), "{q}"); }
    assert!(!the_rest("one shirt is in the cart. should i add another?", "add a shirt to my cart"));
    // What it would do next, and what it wants done for it, is its own work.
    for q in ["The visible blue-pen listings start at ₹94, but the results are incomplete. I need to inspect more listings to identify the cheapest one.", "I’m on the search filters, not the cart. Please navigate to your cart so I can remove the pen.",
        "I still need to scroll down.", "Let me now check the other tab.", "I have to keep looking.", "You need to open the cart first."] { assert!(own_call(q, "take the pen out of my cart"), "{q}"); }
    for q in ["I couldn’t add Sunset.mp4 to the timeline. Could you place it on Track 2 so I can split it?", "Please drag the clip onto the track, then tell me when you’re done.", "The drag did not work. Could you manually move it to Track 2?", "Please press Export and let me know when you see the dialog.",
        "I need you to put the photo on the page first.", "You’ll need to close the other window before I can go on.", "Could you please resize the picture?", "Can you add it to the board? I will name it then."] { assert!(own_call(q, "put Sunset.mp4 on Track 2 and split it in half"), "{q}"); }
    for q in ["Please place the order in the app.", "Could you place the bid?", "Please add your phone number.", "Please insert the USB stick.", "Could you put the disc into the drive?", "Can you add more detail?", "Please add the one you want.", "Would you like me to place the order?", "Please add money to the wallet.",
        "Please press Allow in the system window.", "Please close the lid.", "Could you add a title for it?", "Please move closer to the camera.", "Please tap your card."] { assert!(!hands_back(&q.to_lowercase()), "{q}"); }
    for q in ["Please go to the payment page and enter your card.", "Please open the app and enter the code you got.", "I need to sign in first. Please log in.", "Please solve the captcha, then I'll continue.", "I need to know your size.", "Which size? I'll look for it then.", "I will wait for you."] {
        assert!(!own_call(q, "get me my usual shoes"), "{q}");
    }
    for end in ["The cheapest one is ₹10.", "I'll keep that in mind.", "I will remind you at 9.", "You can check it in your cart.", "I looked at all of them: the first is best.", "I need your password to go on.", "I'd check the reviews before buying it."] { assert!(!next_step(end), "{end}"); }
    assert!(next_step("Your cart has 3 items. I’ll need to open the cart to see what they are and the total.") && next_step("To tell, I would need to open each listing."));
    assert!(next_step("I found `~/Documents/essay.txt`. I’ll count its words now.") && next_step("Let me convert photo.heic now. 📷") && !next_step("All tidy! I'll leave you to it now 😄") && !next_step("Done. I should make a career of this now 😄"));
    assert!(next_step("It starts at 0, so it fails for all-negative arrays. I’ll fix it by initializing from the first number, then rerun the tests.") && next_step("Deluxe is selected for Manali. I’m ready to continue to guest details. 🏔️"));
    assert!(!next_step("I'll wait until 6, then remind you.") && !next_step("All filled in. I'm ready to continue when you are.") && !next_step("The pizza is in the cart, ready to continue to payment."));
    assert!(next_step("I haven’t checked the latest Formula 1 race result yet.") && next_step("I have not yet looked that up."));
    assert!(!next_step("I haven't sent it, as you asked.") && !next_step("The pen is ₹10. I haven't checked other shops."));
    for q in ["What is your budget?", "Who should I send it to?", "What should I write?", "Which card should I use?", "What is your phone number?", "What time suits you?"] { assert!(!own_call(q, "get me one"), "{q}"); }
    for q in ["Should I place the order for 280?", "Should I pay now?", "Please sign in, then tell me", "Should I delete it?", "Should I send it?"] {
        assert!(!own_call(q, "do whatever you want"), "{q}");
    }
}

#[test]
fn whom_to_write_to_is_never_picked() {
    let request = "open slack and send hi to Sam";
    for q in ["Which Sam should I message?", "I can’t safely tell which Sam to message from the current screen. Please identify the intended Sam.", "Which chat do you mean?"] {
        assert!(!own_call(q, request) && !needed(q), "looked for first, then asked: {q}");
    }
    // Handing the work back does not make it a free choice, nor does "any" inside a word.
    assert!(!own_call("I can't tell which Sam you mean. Please open the right chat.", request));
    assert!(!own_call("What is your phone number?", "fill in the company form") && own_call("Which one do you prefer?", "open any of them"));
    assert!(whom("Which Ravi should I message, Ravi Rao or Ravi Shah?", "tell Ravi I am late") && whom("Who should I send it to?", "send the photo"));
    assert!(!whom("Which app should I use for the message?", request) && !whom("Which one do you want?", "tell me which pen is the best"));
    assert!(own_call("Which app should I use for the message?", request));
    // The word alone makes nothing personal.
    assert!(own_call("There is a message about cookies. Which option do you prefer?", "find the opening hours"));
    for q in ["What should the message say?", "What message should I write?"] { assert!(!own_call(q, "write to the team"), "{q}"); }
    for q in ["Should I place the order for 280?", "Which card should I pay with?", "Please sign in to the account you want, then tell me.", "What is the one-time code?", "There is a captcha. Can you solve it?", "Should I send it to Sam Lee?", "Should I delete all 12 files?"] {
        assert!(needed(q), "{q}");
    }
    for q in ["Who should I send it to?", "Which file should I delete?", "What size do you want?"] { assert!(!needed(q), "{q}"); }
}

#[test]
fn two_real_candidates_are_worth_a_question() {
    let rows = |names: &[&str]| names.iter().enumerate().map(|(i, n)| format!("#{i} link {n:?}")).collect::<Vec<_>>();
    let team = rows(&["Sam Lee", "Sam Roy, away", "March report.pdf", "May report.pdf", "Send message", "New message"]);
    let which = "Do you mean Sam Lee or Sam Roy?";
    assert!(between(which, "send hi to sam", &team));
    assert!(between("Should I open the March report or the May report?", "open the report", &team));
    assert!(!between(which, "send hi to sam", &rows(&["Sam Lee", "Search"])), "one of them was made up");
    assert!(!between("Do you mean Sam Lee?", "send hi to sam", &team), "one is no choice");
    assert!(!between("Should I open the March report or the May report?", "open any report", &team));
    assert!(!between("Should I press Send message or New message?", "send a message to the team", &team), "its own business");
    assert!(!between("The red cable or the blue cable?", "add a cable to my cart", &rows(&["Red cable", "Blue cable"])), "free to choose");
}

#[test]
fn a_page_that_has_not_changed_yet_is_no_end() {
    for no_end in ["The search was entered, but the shop is still showing the homepage rather than search results.", "The page is still loading", "The results haven’t loaded yet.",
        "The video page has not opened yet", "The page did not change after the search", "Still on the home page", "Waiting for the page to load"] { assert!(not_loaded(no_end), "{no_end}"); }
    for end in ["Added the cable to your cart", "The cheapest is 280", "Your order is still on its way", "Opened the homepage", "Your cart still shows 2 items", "Dark mode is on"] { assert!(!not_loaded(end), "{end}"); }
}

#[test]
fn a_cart_is_heard_in_many_ways() {
    for r in ["find a usb c cable under 500 and add it to my car", "search for a phone case and add it to my card", "add the cheapest one to the card", "add rice to the kart", "put two of them in the car", "order rice"] {
        assert!(wants_cart(r), "{r}");
    }
    assert!(looks_up("add rice to my car"));
    for r in ["add a comment to the card", "find the launch card and add a label to the card", "add the photo to the birthday card", "book a car to the airport", "add a card to my wallet", "search for a car"] {
        assert!(!wants_cart(r), "{r}");
    }
    assert!(buys("Click “ADD” beside “Rice”") && buys("Click “Add to Cart”") && buys("Click “+”") && !buys("Click “Address”"));
}

/// A game or a "keep going until" request needs many small steps: no fixed count fits it.
pub fn goes_on(request: &str) -> bool {
    let r = format!(" {} ", pointing_words(request));
    plays(request) || [" keep going ", " until "].iter().any(|k| r.contains(k))
}
/// They ask for playing something, and it is no song: then what is called Start begins a game.
pub fn to_play(request: &str) -> bool {
    let r = format!(" {} ", pointing_words(request));
    let any = |k: &[&str]| k.iter().any(|k| r.contains(k));
    live(request) || any(&[" play ", " playing "]) && !any(&[" song", " music ", " video", " playlist", " movie", " film ", " episode", " podcast", " album ", " trailer", " radio ", " spotify ", " audio ", " netflix ", " youtube "])
}
/// Nothing but that is asked for, besides the way to it.
pub fn only_plays(request: &str) -> bool {
    to_play(request) && clauses(request).iter().all(|c| { let c = format!(" {} ", c.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " ")); [" play ", " playing ", " open ", " go to ", " goto ", " start ", " do ", " take ", " draw "].iter().any(|k| c.contains(k)) })
}
/// Is what is to be played somewhere else, and has to be opened first?
pub fn opens_first(request: &str) -> bool {
    let r = request.to_lowercase();
    let first = words(&r).any(|w| matches!(w, "open" | "launch" | "goto" | "visit" | "com" | "io" | "org")) || r.contains("go to ");
    first
}
/// "Play this test", "play it", "can you play this game for me": what is to be played is what is in front, and
/// nothing else is asked for. Any word that could name something else, and it is not that.
pub fn plays_here(request: &str) -> bool {
    let r = request.to_lowercase();
    let w: Vec<&str> = words(&r).collect();
    let small = |w: &str| matches!(w, "play" | "playing" | "start" | "begin" | "this" | "that" | "it" | "the" | "one" | "test" | "game" | "round" | "level" | "here" | "for" | "me" | "please" | "now" | "again" | "can" | "could" | "you" | "just" | "and" | "win" | "openfall" | "hey" | "ok" | "okay" | "keep" | "until" | "then" | "try" | "to" | "a" | "good" | "score" | "well" | "fast" | "as" | "possible" | "best" | "your");
    w.iter().any(|w| matches!(*w, "play" | "playing")) && w.iter().any(|w| matches!(*w, "this" | "it" | "here" | "test" | "game")) && w.iter().all(|w| small(w))
}
/// "Keep playing", and nothing that says what: that is what was played before.
pub fn plays_on(request: &str) -> bool {
    let w = request.to_lowercase();
    let w: Vec<&str> = words(&w).collect();
    w.iter().any(|w| matches!(*w, "playing" | "play")) && w.iter().any(|w| matches!(*w, "keep" | "continue" | "go" | "resume" | "again"))
        && w.iter().all(|w| matches!(*w, "keep" | "continue" | "go" | "on" | "resume" | "again" | "play" | "playing" | "it" | "this" | "that" | "the" | "game" | "please" | "now" | "and" | "until" | "till" | "you" | "we" | "i" | "win" | "ok" | "okay" | "openfall" | "hey" | "just" | "yes" | "to"))
}
/// The button that begins a game or a test ("Start", "Click anywhere to start"): not a link to somewhere, and
/// nothing else that is started.
pub fn starts(n: &crate::engine::session::Node) -> bool {
    let words: Vec<String> = n.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    n.role != "link" && !n.edit && !n.toolbar && words.len() < 7 && words.iter().any(|w| ["start", "begin"].contains(&w.as_str()))
        && !words.iter().any(|w| ["menu", "date", "time", "trial", "free", "chat", "meeting", "download", "call", "subscription", "page", "from"].contains(&w.as_str()))
}
/// "Play!", "Play now": with what they asked to play in front, that is where it begins.
pub fn play_button(n: &crate::engine::session::Node) -> bool {
    let name = n.name.to_lowercase();
    let name = words(&name).collect::<Vec<_>>().join(" ");
    n.role == "button" && !n.toolbar && matches!(name.as_str(), "play" | "play now" | "play game" | "play the game" | "play as guest" | "play as a guest" | "new game" | "quick play")
}
/// Words that ask for playing a game, for drawing or for a typing test: the things that quick hands
/// are for. Playing music or a film is something else.
pub fn live(request: &str) -> bool {
    let r = format!(" {} ", pointing_words(request));
    let any = |k: &[&str]| k.iter().any(|k| r.contains(k));
    // A game that is to be fetched is not there to be played yet.
    if any(&[" download ", " install ", " set up ", " setup ", " uninstall "]) && !any(&[" play ", " playing "]) { return false; }
    let media = any(&[" song", " music ", " video", " playlist", " movie", " film ", " episode", " podcast", " album ", " trailer", " radio ", " spotify ", " audio ", " netflix "]);
    // What one does with a body of one's own, or to the things of such a world.
    let said = any(&[" walk me ", " walk us ", " walk through ", " jump to ", " fight for ", " climb the "]);
    let web = any(&[" buy ", " order ", " website ", " shop ", " store ", " cart ", " price ", " com ", " online ", " search ", " file ", " files ", " text ", " server "]);
    let body = !said && any(&[" walk ", " walking ", " jump ", " jumping ", " dig ", " digging ", " chop ", " shoot ", " shooting ", " dodge ", " climb ", " swim ", " steer ", " punch ", " fight "]);
    let does = any(&[" mine ", " break ", " place ", " put ", " collect ", " gather ", " build ", " craft ", " kill ", " hit ", " drive ", " fly ", " catch ", " go to ", " run to ", " get "]);
    let there = any(&[" block ", " blocks ", " tree ", " trees ", " wood ", " dirt ", " cobblestone ", " zombie ", " zombies ", " monster ", " monsters ", " enemy ", " enemies ", " coins ", " cave ", " lap ", " laps ", " pickaxe ", " targets ", " bricks "]);
    // The same words elsewhere.
    let other = request.to_lowercase();
    let abroad = !media && (any(&[" spiel ", " spiele ", " juega ", " jugar ", " joue ", " jouer ", " gioca ", " giocare ", " joga ", " jogar ", " speel ", " spela ", " oyna "])
        || ["खेल", "玩", "遊", "ゲーム", "게임", "игра", "العب"].iter().any(|k| other.contains(k)))
        || any(&[" zeichne ", " zeichnen ", " male ", " dibuja ", " dibujar ", " dessine ", " dessiner ", " disegna ", " desenhe ", " desenhar ", " teken ", " rita ", " çiz "])
        || ["बनाओ चित्र", "चित्र", "画", "畫", "描い", "그려", "нарис", "ارسم"].iter().any(|k| other.contains(k));
    plays(request) || !media && (body && !web || does && there && !web || any(&[" play ", " playing ", " game ", " games ", " race ", " high score "])) || abroad || any(&[" draw ", " drawing ", " paint ", " sketch ", " doodle ", " typing test ", " monkeytype ", " minecraft "])
}
#[test]
fn what_begins_a_game() {
    let n = |role: &str, name: &str| crate::engine::session::Node::new("a", role, name, "");
    for t in ["Start", "START", "Click anywhere to start.", "Begin test", "Start game"] { assert!(starts(&n("button", t)), "{t}"); }
    for t in ["Get started", "Start menu", "Start free trial", "Restart", "Next", "Start date", "Start a chat"] { assert!(!starts(&n("button", t)), "{t}"); }
    for r in ["play this test", "Play it!", "Can you play this game for me please", "keep playing this until you win"] { assert!(plays_here(r), "{r}"); }
    assert!(plays_on("Keep playing.") && plays_on("continue playing until you win") && !plays_on("keep playing the song") && !plays_on("play chess"));
    for r in ["play chess", "play all the tests", "play it on spotify", "play this song", "play", "open that site and play it", "play this test and send the score to Anna", "play the reaction time test"] { assert!(!plays_here(r), "{r}"); }
    assert!(only_plays("play this test") && only_plays("open that site and play it") && !only_plays("play it and send the score to Anna"));
    assert!(offers_another("53ms\nSave score\nTry again") && offers_another("GAME OVER") && !offers_another("Too soon! Click to try again.") && !offers_another("Wait for green"));
    assert!(!starts(&n("link", "Start here")) && to_play("play this test") && to_play("open that and play it") && !to_play("open the song on spotify and play it") && !to_play("start the build"));
}
#[test]
fn what_quick_hands_are_for() {
    for r in ["play minecraft", "Play the dino game", "open pong and play a match", "draw a cat in paint", "take a typing test on monkeytype", "start a new game of tetris"] { assert!(live(r), "{r}"); }
    for r in ["walk to the nearest tree, break three logs and then place one block", "jump over the red ones", "mine some wood", "collect all coins", "spiele tetris", "एक खेल खेलो", "dibuja un gato"] { assert!(live(r), "{r}"); }
    for r in ["play some music", "play despacito video on youtube", "order a pizza", "what is the weather", "display settings", "play the next song", "break the text into lines", "get the logs of the server", "put this in my cart", "go to the dollar tree website", "walk me through this page", "jump to line 40", "buy walking shoes", "spiele das nächste video"] { assert!(!live(r), "{r}"); }
}

/// A game: it ends when somebody has won, and not because something was not found.
pub fn plays(request: &str) -> bool {
    let r = format!(" {} ", pointing_words(request));
    let any = |k: &[&str]| k.iter().any(|k| r.contains(k));
    any(&[" keep playing "]) || any(&[" play ", " playing ", " win ", " beat "]) && any(&[" game ", " games ", " chess ", " checkers ", " puzzle ", " sudoku ", " solitaire ", " bot ", " level ", " match ", " win ", " opponent "])
}

/// Whether a request, or the name of a window, is about a game that waits for one's move.
pub fn by_turns(text: &str) -> bool {
    let t = text.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " ");
    let w: Vec<&str> = t.split_whitespace().collect();
    w.iter().any(|w| matches!(*w, "chess" | "schach" | "ajedrez" | "échecs" | "scacchi" | "xadrez" | "шахматы" | "शतरंज" | "checkers" | "draughts" | "reversi" | "othello" | "backgammon" | "sudoku" | "wordle" | "crossword" | "minesweeper" | "solitaire" | "patience" | "freecell" | "mahjong"
        | "2048" | "nonogram" | "hangman" | "battleship" | "battleships" | "ludo" | "uno" | "poker" | "blackjack" | "rummy" | "cards" | "puzzle" | "puzzles" | "quiz" | "gomoku" | "connect4" | "tictactoe" | "xiangqi" | "shogi" | "bot"))
        || [["tic", "tac"], ["connect", "four"], ["connect", "4"], ["board", "game"], ["card", "game"], ["noughts", "and"], ["memory", "game"], ["my", "move"], ["best", "move"], ["next", "move"], ["one", "move"]].iter().any(|p| w.windows(2).any(|q| q == p))
        || w.windows(4).any(|q| matches!(q, ["4" | "four" | "5" | "five", "in", "a", "row" | "line"]))
}
/// Whether it is surely one, whatever else moves on the page: snow that falls, an advert, a talking face.
pub fn surely_by_turns(text: &str) -> bool {
    let t = text.to_lowercase().replace(|c: char| !c.is_alphanumeric() && !('\u{900}'..='\u{97f}').contains(&c), " ");
    t.split_whitespace().any(|w| !matches!(w, "patience" | "cards" | "puzzle" | "puzzles" | "quiz" | "bot" | "uno") && by_turns(w)) || ["tic tac", "connect four", "connect 4", "board game", "noughts and"].iter().any(|p| t.split_whitespace().collect::<Vec<_>>().join(" ").contains(p))
}
/// Words at the end of a game that name who won by a colour or a name: "Red wins!" does not say whether that was
/// oneself, as "You win" does.
pub fn names_a_winner(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase().replace('’', "'").replace(|c: char| !c.is_alphanumeric() && c != '\'', " ").split_whitespace().collect::<Vec<_>>().join(" "));
    [" wins ", " won ", " has won ", " is the winner "].iter().any(|k| t.contains(k)) && ![" you win ", " you won ", " you lost ", " you lose ", " you have won ", " you've won ", " your win "].iter().any(|k| t.contains(k))
}
#[test]
fn who_has_won_is_not_always_oneself() {
    for t in ["Red wins!", "BLUE WON", "The winner: White has won", "Computer wins"] { assert!(names_a_winner(t), "{t}"); }
    for t in ["You win!", "You lost. Red wins", "Game over", "Your turn", "It's a draw"] { assert!(!names_a_winner(t), "{t}"); }
    for t in ["play connect4.html", "Play 4 In A Line!", "five in a row"] { assert!(by_turns(t), "{t}"); }
    assert!(!by_turns("play level 4 in this game"));
}
/// Whether it is one with another side that moves after every own move, on a board of eight by eight.
pub fn against(text: &str) -> bool {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric() && !('\u{900}'..='\u{97f}').contains(&c)).any(|w| matches!(w, "chess" | "schach" | "ajedrez" | "échecs" | "scacchi" | "xadrez" | "шахматы" | "शतरंज" | "checkers" | "draughts" | "reversi" | "othello" | "bot" | "bots" | "opponent"))
}
/// "Play chess with me", "your turn now": the other side is the person, on the same screen. They take the time they need,
/// and their hand on the mouse is their move.
pub fn with_person(request: &str) -> bool {
    let r = format!(" {} ", request.to_lowercase().replace(['’', '\''], "").replace(|c: char| !c.is_alphanumeric(), " ").split_whitespace().collect::<Vec<_>>().join(" "));
    let any = |k: &[&str]| k.iter().any(|k| r.contains(k));
    if [" against ", " vs ", " versus "].iter().any(|side| r.rsplit_once(side).is_some_and(|(_, who)|
        matches!(who.trim_start_matches("the ").trim_start_matches("a ").split_whitespace().next(), Some("computer" | "bot" | "ai" | "cpu")))) { return false; }
    (any(&[" play ", " playing ", " game ", " match "]) && any(&[" with me ", " against me ", " vs me ", " versus me ", " me vs ", " me versus ", " me against you ", " you and me ", " you and i ", " me and you ",
        " with us ", " against us ", " both of us ", " the two of us ", " i am white ", " im white ", " i am black ", " im black ", " i play white ", " i play black ", " ill play white ", " ill play black ", " ill be ", " i go first ", " ill go first ", " ill start ", " i start ", " you go first ", " you start ", " take turns ", " my turn ", " your turn "]))
        || any(&[" lets play ", " let us play "]) && (by_turns(&r) || against(&r))
}
#[test]
fn a_game_with_the_person() {
    for r in ["play chess with me", "let's play chess", "open chess and play against me", "Let’s play tic tac toe", "play checkers, I'll go first", "play this game, me vs you", "play chess, you are black and I am white"] { assert!(with_person(r), "{r}"); }
    for r in ["play chess", "play chess and try to win", "play chess against the computer", "play the song you and me", "play 2048 until you get 512", "let's play some music", "message Ana to play with me"] { assert_eq!(with_person(r), r.contains("Ana") || r.contains("song"), "{r}"); }
}
/// "Keep playing", "until you win": then nothing but a win is its end, and nothing in between stops it.
pub fn keeps_on(request: &str) -> bool {
    let plain = |s: &str| format!(" {} ", s.to_lowercase().replace(['’', '\''], "").replace(|c: char| !c.is_alphanumeric(), " ").split_whitespace().collect::<Vec<_>>().join(" "));
    let any = |r: &str, k: &[&str]| k.iter().any(|k| r.contains(k));
    let whole = plain(request);
    if some_of_it(request.lines().last().unwrap_or_default()) || several_games(request) || enough_of_it(request) { return false; }
    any(&whole, &[" keep playing ", " keep on playing ", " keep going and win ", " continue playing ", " go on playing ", " never stop playing ", " dont stop playing ", " play nonstop ", " play non stop "])
        || any(&whole, &[" play ", " playing ", " game "]) && any(&whole, &[" until you win ", " till you win ", " until we win ", " till we win ", " until i win ", " till i win ", " until it wins ", " until you have won ", " dont stop ", " never stop ", " do not stop "])
}
/// Does it say that the own side has won?
pub fn won(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase().replace('’', "'").replace(|c: char| !c.is_alphanumeric() && c != '\'', " ").split_whitespace().collect::<Vec<_>>().join(" "));
    let not = [" not won ", " haven't won ", " didn't win ", " did not win ", " not win ", " not yet won ", " lost ", " bot won ", " they won ", " opponent won ", " someone else ", " second place ", " third place ", " winning "].iter().any(|k| t.contains(k));
    !not && [" i won ", " we won ", " you won ", " you win ", " won the ", " won it ", " won with ", " won by ", " won against ", " first place ", " the winner ", " i win ", " victory ", " checkmated ", " won "].iter().any(|k| t.contains(k))
}
#[test]
fn keep_playing_means_until_it_is_won() {
    for r in ["keep playing", "keep playing...", "keep playing and chat with people also", "Keep on playing please", "play skribbl until you win", "play this game and never stop", "don't stop playing"] { assert!(keeps_on(r), "{r}"); }
    for r in ["close the game", "Okay now close it.", "leave the game", "can you close this tab", "exit", "quit the game please", "I don't want to play anymore", "stop playing", "I'm done playing, close Firefox", "Let's leave this room"] {
        assert!(gives_up(r) && !keeps_on(&format!("keep playing until you win\n{r}")) && !to_the_end(&format!("play chess and win\n{r}")), "{r}");
        assert!(enough_of_it(&format!("keep playing\n{r}\nwhy is it still open")) && keeps_on(&format!("keep playing\n{r}\nno, keep playing")), "{r}");
    }
    for r in ["close the popup", "it's not our turn to draw", "don't close it", "don't leave the game", "that was close", "guess the word", "why did you leave the game", "draw faster", "close that ad", "leave a message in the chat", "skip this word"] { assert!(!gives_up(r) && keeps_on(&format!("keep playing until you win\n{r}")), "{r}"); }
    for r in ["play skribbl", "play...", "keep playing for 5 minutes", "keep the music playing", "keep going", "play one round", "don't stop the video", "keep playing all the games on this site"] { assert!(!keeps_on(r), "{r}"); }
    for t in ["I won the match with 2300 points!", "Won! First place", "You are the winner"] { assert!(won(t), "{t}"); }
    for t in ["Guessed “root” correctly!", "The game is over, Bot B won it and I lost", "I'm in second place", "I did not win", "Currently winning"] { assert!(!won(t), "{t}"); }
}
/// Has the person had enough of the game, by what they said since? The newest of it counts: "close the game", and
/// then "why is it still open" changes nothing, "no, keep playing" does.
pub fn enough_of_it(request: &str) -> bool {
    request.lines().skip(1).fold(false, |over, said| if gives_up(said) { true } else { over && !["play", "continue", "keep"].iter().any(|k| said.to_lowercase().contains(k)) })
}
/// One sentence said during a game: does it end that? "Close it", "leave the game", "I'm done playing".
pub fn gives_up(last: &str) -> bool {
    if super::words::is_stop(last) { return true; }
    let plain = format!(" {} ", last.to_lowercase().replace(['’', '\''], "").replace(|c: char| !c.is_alphanumeric(), " ").split_whitespace().collect::<Vec<_>>().join(" "));
    let any = |k: &[&str]| k.iter().any(|k| plain.contains(k));
    if any(&[" dont play anymore ", " dont play any more ", " dont want to play ", " dont wanna play ", " not play anymore ", " no more playing ", " no more games ", " dont keep playing "]) { return true; }
    let kept = any(&[" dont ", " do not ", " not ", " never ", " until ", " till ", " if ", " when ", " after ", " before ", " did ", " why ", " popup ", " pop up ", " banner ", " ad ", " advert ", " cookie ", " cookies ", " dialog ", " message ", " chat "]);
    // The verb, and right after it what it is about: "that was close" is none.
    let w: Vec<&str> = plain.split_whitespace().collect();
    let of_it = |w: &&str| matches!(*w, "game" | "games" | "tab" | "tabs" | "it" | "this" | "that" | "page" | "site" | "website" | "window" | "browser" | "firefox" | "chrome" | "safari" | "room" | "lobby" | "test" | "match" | "everything");
    let goes = (0..w.len()).any(|i| {
        let verb = matches!(w[i], "close" | "exit" | "leave" | "quit" | "shut") || w[i] == "out" && i > 0 && matches!(w[i - 1], "get" | "go") && w.get(i + 1) == Some(&"of");
        let before = i > 0 && matches!(w[i - 1], "was" | "is" | "so" | "very" | "too" | "thats" | "its" | "really" | "pretty" | "you" | "they" | "he" | "she" | "i") && !(i > 1 && matches!(w[i - 2], "can" | "could" | "would" | "will"));
        verb && !before && (w[i + 1..].iter().take(4).any(of_it) || w.len() <= 3 && i + 1 == w.len())
    });
    let done = any(&[" im done playing ", " i am done playing ", " were done playing ", " we are done playing ", " done with the game ", " done with this game ", " lets stop ", " lets leave ", " lets quit "]);
    if !kept && (done || goes) { return true; }
    let low = format!(" {} ", last.to_lowercase().replace('’', "'").replace(|c: char| !c.is_alphanumeric() && c != '\'', " "));
    super::stands::over(last) || [" quit ", " stop playing ", " stop the game ", " stop this game ", " stop here ", " finish the game now ", " end the game ", " end this game ", " resign ", " i give up ", " leave it ", " do it later ", " play later ", " continue later ", " enough "].iter().any(|k| low.contains(k)) && ![" don't ", " not ", " never ", " until ", " if ", " when "].iter().any(|k| low.contains(k))
}
/// "Close the game", "can you close this now please", and nothing else with it: that much code does itself.
/// "Leave it" may mean let it be, and "close the browser" is more than the one tab.
pub fn closes(said: &str) -> bool {
    let plain = said.to_lowercase().replace(['’', '\''], "").replace(|c: char| !c.is_alphanumeric(), " ").split_whitespace().collect::<Vec<_>>().join(" ").replace("browser tab", "tab").replace("i dont want to play anymore", "stop playing").replace("i dont want to play", "stop playing");
    let w: Vec<&str> = plain.split_whitespace().collect();
    let Some(i) = w.iter().position(|x| matches!(*x, "close" | "exit" | "quit" | "leave")) else { return false };
    let thing = w[i + 1..].iter().find(|x| matches!(**x, "game" | "tab" | "page" | "site" | "website" | "it" | "this"));
    let filler = |x: &str| matches!(x, "game" | "tab" | "page" | "site" | "website" | "it" | "this" | "that" | "the" | "my" | "a" | "please" | "pls" | "now" | "ok" | "okay" | "just" | "can" | "could" | "would" | "will" | "you" | "hey" | "openfall" | "right" | "away" | "then" | "so" | "well"
        | "yes" | "no" | "stop" | "playing" | "and" | "im" | "done" | "enough" | "thanks" | "thank" | "for" | "me" | "current" | "skribbl" | "down" | "already" | "lets" | "i" | "said" | "want" | "to" | "am" | "bro" | "dude" | "immediately" | "quickly");
    gives_up(said) && thing.is_some_and(|t| w[i] != "leave" || *t == "game") && w.iter().enumerate().all(|(k, x)| k == i || filler(x) || matches!(*x, "close" | "exit" | "quit" | "leave"))
}
#[test]
fn a_plain_close_needs_no_model() {
    for s in ["Close the game.", "Can you close this now?", "stop playing and close the tab", "Okay now close it", "I said close the game!", "leave the game", "quit the game please", "I don't want to play anymore, exit the browser tab and stop."] { assert!(closes(s), "{s}"); }
    for s in ["close it and open youtube", "leave it", "leave this", "close the browser", "close all tabs", "don't close the game", "close the popup", "close the game when you have won", "stop playing", "exit fullscreen", "close the other tab", "that was close", "why did you close the game", "close the game after this round"] { assert!(!closes(s), "{s}"); }
}
/// Are several games or tests asked for, one after the other: "play all the games on this website"? Not
/// several rounds of one: "three games of chess".
pub fn several_games(request: &str) -> bool {
    let r = request.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " ");
    let w: Vec<&str> = r.split_whitespace().collect();
    if !live(request) { return false; }
    (0..w.len()).any(|i| {
        let many = matches!(w[i], "all" | "every" | "each" | "both" | "some" | "few" | "several" | "different" | "various" | "two" | "three" | "four" | "five" | "six" | "these" | "those" | "other" | "remaining" | "rest") || w[i].parse::<usize>().is_ok_and(|n| (2..50).contains(&n));
        many && w[i + 1..].iter().take(4).position(|x| matches!(*x, "games" | "tests" | "minigames" | "challenges" | "puzzles") || matches!(w[i], "all" | "every" | "each") && matches!(*x, "game" | "test" | "challenge" | "minigame"))
            .is_some_and(|k| !(w.get(i + k + 2) == Some(&"of") || w.get(i + k + 2) == Some(&"against") || w.get(i + k + 2) == Some(&"with")))
    })
}
/// All there are, not some.
pub fn wants_all_games(request: &str) -> bool {
    let r = format!(" {} ", pointing_words(request));
    several_games(request) && [" all ", " every ", " each ", " rest ", " remaining "].iter().any(|k| r.contains(k))
}
#[test]
fn many_games_or_many_rounds_of_one() {
    assert!(wants_all_games("play all the games and test on this website") && wants_all_games("play the rest of the games") && !wants_all_games("play a few games on this site") && !wants_all_games("play all of chess"));
    for r in ["play all the games and test on this website", "play every game here", "do all these tests and play them", "play a few games on this site", "play some different games", "play the other games too"] { assert!(several_games(r) && !to_the_end(r), "{r}"); }
    for r in ["play chess with a bot", "play three games of chess", "play 5 games against the computer", "play the dino game", "run all the tests in this project", "play this game"] { assert!(!several_games(r), "{r}"); }
}
/// Whether it is to be played until somebody has won: not one move of it, nor some minutes. "Wow, that move was
/// good" on the way changes nothing about that.
pub fn to_the_end(request: &str) -> bool {
    let plain = |s: &str| s.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " ");
    let whole = plain(request);
    let plays = plays(request) || whole.split_whitespace().any(|w| matches!(w, "play" | "playing"));
    let mut all = true;
    for (i, line) in request.lines().enumerate() {
        let r = plain(line);
        let w: Vec<&str> = r.split_whitespace().skip_while(|w| matches!(*w, "ok" | "okay" | "and" | "now" | "please" | "then" | "no" | "so" | "well")).collect();
        let asks = i == 0 || w.contains(&"play") || matches!(w.first(), Some(&("make" | "just" | "only" | "do" | "stop" | "one")));
        if some_of_it(line) { if asks { all = false; } } else if i > 0 && w.contains(&"play") { all = true; }
    }
    plays && all && !several_games(request) && !enough_of_it(request)
}
/// How many moves of a game they want, where they say so: "about 15 moves".
pub fn moves_asked(request: &str) -> Option<usize> {
    let r = request.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " ");
    let w: Vec<&str> = r.split_whitespace().filter(|w| !matches!(*w, "more" | "other" | "further" | "quick")).collect();
    let n = |s: &str| s.parse().ok().or_else(|| ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].iter().position(|k| *k == s).map(|i| i + 1)).or((s == "twenty").then_some(20));
    w.windows(2).filter(|p| matches!(p[1], "move" | "moves" | "swipe" | "swipes")).find_map(|p| n(p[0])).filter(|n| (1..1000).contains(n))
}
/// One move of a game that is played with keys.
pub fn key_move(line: &str) -> bool {
    line.trim().to_lowercase().strip_prefix("key ").is_some_and(|k| matches!(k.trim(), "left" | "right" | "up" | "down" | "w" | "a" | "s" | "d" | "space"))
}
/// Does it name a part of a game: one move, ten minutes?
fn some_of_it(request: &str) -> bool {
    let r = request.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " ");
    let w: Vec<&str> = r.split_whitespace().filter(|w| !matches!(*w, "more" | "other" | "further" | "quick")).collect();
    let some = |s: &str| s.bytes().all(|b| b.is_ascii_digit()) || matches!(s, "one" | "two" | "three" | "four" | "five" | "six" | "ten" | "few" | "some" | "a" | "an" | "single" | "first" | "next" | "another" | "best" | "this" | "that" | "my" | "half" | "couple" | "of");
    let part = |s: &str| matches!(s, "move" | "moves" | "turn" | "turns" | "minute" | "minutes" | "min" | "mins" | "second" | "seconds" | "hour" | "hours" | "round" | "rounds" | "while" | "bit");
    w.windows(2).any(|p| some(p[0]) && part(p[1])) || w.contains(&"once") || names_moves(request)
}
/// Moves of chess that they say themselves, and no more than those: "play e4, then e5", "knight to f3".
fn names_moves(request: &str) -> bool {
    let square = |b: &[u8]| b.len() == 2 && (b'a'..=b'h').contains(&b[0]) && (b'1'..=b'8').contains(&b[1]);
    let r = request.to_lowercase();
    let w: Vec<&str> = r.split(|c: char| !c.is_alphanumeric()).collect();
    let more = |w: &&str| matches!(*w, "win" | "wins" | "beat" | "keep" | "until" | "till" | "finish" | "end" | "game" | "games" | "against" | "bot" | "computer" | "start" | "begin" | "opening" | "first" | "continue" | "rest");
    !w.iter().any(more) && w.iter().map(|w| w.as_bytes()).any(|b| square(b) || b.len() == 3 && b"nbrqk".contains(&b[0]) && square(&b[1..]))
}
/// What stands on a page when a test or a round is through: one may begin again, or keep the result.
pub fn offers_another(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " ").split_whitespace().collect::<Vec<_>>().join(" "));
    [" play again ", " save score ", " save your score ", " final score ", " your score ", " your result ", " your results ", " new game ", " rematch ", " game over ", " test complete ", " restart test ", " next test "].iter().any(|k| t.contains(k))
        || t.contains(" try again ") && !t.contains(" to try again ")
}
/// Does the screen itself say that a game is over? Only asked when the model says so, too: a button
/// that offers a draw says nothing.
pub fn shows_the_end(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase().replace('’', "'"));
    // The title of a window puts it in brackets.
    if ["(draw)", "(draw!)", "(remis)", "(remis!)"].iter().any(|k| t.contains(k)) { return true; }
    let t = t.replace(['(', ')'], " ");
    ["checkmate", "stalemate", "game over", "you win", "you won", "you lost", "you lose", " won ", " won!", " won.", " wins ", " wins!", "victory", "defeat", "resigned", "the winner", "draw by", "drawn by", "it's a draw", "game drawn",
     "1-0", "0-1", "1–0", "0–1", "½", "1/2-1/2", "solved", "congratulations", "well done", "level complete", "puzzle complete",
     "schachmatt", "gewonnen", "verloren", "unentschieden", "jaque mate", "has ganado", "has perdido", "échec et mat", "vous avez gagné", "vous avez perdu", "scacco matto", "hai vinto", "hai perso", "xeque-mate", "você venceu", "você perdeu",
     "вы выиграли", "вы проиграли", "ничья", "шах и мат", "जीत गए", "हार गए", "शह और मात", "チェックメイト", "체크메이트", "将死", "將死"].iter().any(|k| t.contains(k))
}

#[test]
fn as_many_moves_as_they_say() {
    assert_eq!(moves_asked("open 2048 and play for a bit, about 15 moves"), Some(15));
    assert_eq!((moves_asked("make three more moves"), moves_asked("play one move"), moves_asked("play 2048"), moves_asked("play 2048 and win"), moves_asked("play for 5 minutes")), (Some(3), Some(1), None, None, None));
    assert!(key_move("key left") && key_move("key W") && !key_move("key cmd+w") && !key_move("key enter") && !key_move("click 4"));
}
#[test]
fn played_until_somebody_has_won() {
    for r in ["play a chess game with a bot", "Play with a bot on chess", "Keep playing.", "You play whatever?", "Open chess.com and play with it.", "play tic tac toe and win"] { assert!(to_the_end(r), "{r}"); }
    for r in ["play one move in the chess game", "make the best move", "play for 5 minutes", "play the chess game for a while", "play a round of the game", "open chess.com", "open lichess.org/analysis and play e4 for white, then e5 for black", "play knight to f3", "open chess and play e4"] { assert!(!to_the_end(r), "{r}"); }
    for r in ["play chess against the computer, start with e4", "play chess and win, e4 first", "play é4 €"] { assert!(!names_moves(r), "{r}"); }
    assert!(by_turns("Play Chess vs Computer") && by_turns("play tic-tac-toe") && by_turns("make the best move") && by_turns("Play with a bot"));
    assert!(surely_by_turns("Play Chess vs Computer") && surely_by_turns("play tic-tac-toe") && surely_by_turns("शतरंज खेलो") && surely_by_turns("solve the sudoku") && !surely_by_turns("Play with a bot") && !surely_by_turns("solve the puzzle") && !surely_by_turns("have patience"));
    assert!(against("play chess on chess.com") && against("Checkers | Play it online") && against("play against a bot") && !against("solve the sudoku") && !against("play minesweeper"));
    assert!(!by_turns("play the dino game") && !by_turns("Snake — Google") && !by_turns("play minecraft and build a house"));
    assert!(shows_the_end("You Won! by checkmate New Game") && shows_the_end("White wins") && shows_the_end("12. Qh7# 1-0"));
    assert!(shows_the_end("Game 2 | Me - Computer (White wins!)") && shows_the_end("Chess (Black wins)") && shows_the_end("Game 2 (Draw!)"));
    assert!(!shows_the_end("Draw Resign Your turn") && !shows_the_end("e4 e5 Nf3 thinking") && !shows_the_end("Game 2 (White to Move)"));
}

#[test]
fn games_go_on() {
    assert!(goes_on("Play the chess") && goes_on("I mean you play and try to win the game") && goes_on("scroll until you see it"));
    assert!(goes_on("open chess.com and start playing with a bot"));
    assert!(!plays("scroll until you see it") && plays("open chess.com and start playing with a bot") && plays("keep playing"));
    assert!(!goes_on("play some music") && !goes_on("open youtube and start playing lofi music") && !goes_on("order a cable"));
}

/// Whether a request asks for something drawn on screen.
pub fn wants_draw(request: &str) -> bool {
    let r = format!(" {} ", request.to_lowercase());
    [" draw ", " circle ", " arrow ", " underline ", " highlight ", " annotate ", " sketch ", " mark up "].iter().any(|k| r.contains(k))
}

#[test]
fn guessed_steps_after_a_change() {
    let ok = |l: &str| safe_after_change(&crate::engine::lines::parse(l).unwrap().unwrap());
    assert!(ok("wait \"Filters\""));
    assert!(ok("click \"Filters\""));
    assert!(ok("fill \"Search\" \"pizza\""));
    assert!(!ok("click 12"));
    assert!(!ok("type \"hello\""));
    assert!(!ok("key enter"));
    assert!(!ok("click_at 10 20 \"x\""));
}

#[test]
fn loops_are_caught_across_changing_screens() {
    let step = Step::Focus { id: 4 };
    let mut l = Loops::default();
    assert!(matches!(l.check(&step, "Focus #4 textfield \"Search\"", 0, false), Verdict::Fresh));
    assert!(matches!(l.check(&step, "Focus #4 textfield \"Search\"", 0, false), Verdict::Warn));
    assert!(matches!(l.check(&step, "Focus #4 textfield \"Search\"", 0, false), Verdict::Refuse));
    assert!(matches!(l.check(&Step::Scroll { id: None, down: true, pages: 1 }, "Scroll", 0, false), Verdict::Fresh));
}

#[test]
fn text_requests() {
    assert!(wants_draw("draw a red arrow pointing at Bold"));
    assert!(wants_draw("circle the total"));
    assert!(!wants_draw("open notes"));
    assert!(wants_preview("show me how to bold text") && !wants_preview("draw an arrow at Bold"));
    assert!(wants_text("create a new note called Groceries with milk") && wants_text("add a task called milk"));
    assert!(!wants_text("open the note called Groceries") && !wants_text("play the song named Yellow"));
    assert!(wants_text("open swiggy and search for biryani"));
    assert!(!wants_text("click the Save button"));
    assert!(!wants_text("open notes"));
}

pub fn method(step: &Step) -> &'static str {
    match step {
        Step::Key { .. } => "shortcut",
        Step::Menu { .. } => "menu command",
        Step::ClickAt { .. } | Step::GestureAt { .. } => "picture",
        Step::Click { .. } | Step::Focus { .. } | Step::Gesture { .. } => "controls",
        _ => "another place",
    }
}

#[derive(Default)]
pub struct Attempts {
    // Everything up to this index failed in an earlier round.
    spent: usize,
    pub tried: Vec<&'static str>,
    pub count: usize,
}
impl Attempts {
    pub fn exhausted(&self, method: &str) -> bool { self.tried[..self.spent].contains(&method) }
    pub fn failed(&mut self, method: &'static str) {
        if !self.tried.contains(&method) {
            self.tried.push(method);
            if self.count >= 3 { self.count = 0; }
        }
        self.count += 1;
        if self.count == 3 { self.spent = self.tried.len(); }
    }
    pub fn choices(&self, menu: bool, sees: bool) -> String {
        [("menu command", menu), ("shortcut", true), ("picture", sees), ("controls", true), ("another place", true)]
            .into_iter().filter_map(|(way, available)| (available && !self.tried.contains(&way)).then_some(way)).collect::<Vec<_>>().join(" or ")
    }
}

#[test]
fn change_approach_after_three_misses() {
    let mut a = Attempts::default();
    for _ in 0..3 { a.failed("controls"); }
    assert!(a.exhausted("controls"));
    assert_eq!(a.choices(false, false), "shortcut or another place");
    a.failed("controls");
    assert_eq!(a.count, 4);
    a.failed("shortcut");
    assert_eq!(a.count, 1);
    assert!(a.exhausted("controls"));
    a.failed("controls");
    a.failed("shortcut");
    assert!(a.exhausted("controls"));
    a.failed("another place");
    assert!(a.choices(false, false).is_empty());
}

#[test]
fn keys_and_clicks_must_return_to_the_same_screens() {
    let mut loops = Loops::default();
    let key = Step::Key { keys: "enter".into() };
    let click = Step::Click { id: 1, expect: None };
    for page in 1..8 {
        assert!(matches!(loops.check(&key, "enter", page, true), Verdict::Fresh));
        loops.check(&click, "next", page + 1, true);
    }
    for _ in 0..2 {
        loops.check(&key, "enter", 20, true);
        loops.check(&click, "next", 21, true);
    }
    assert!(matches!(loops.check(&key, "enter", 20, true), Verdict::Refuse));
}

#[test]
fn many_picture_steps() {
    let mut loops = Loops::default();
    for _ in 0..4 {
        assert!(matches!(loops.check(&Step::ClickAt { x: 30, y: 40, label: "slide".into() }, "slide", 1, true), Verdict::Fresh));
        assert!(matches!(loops.check(&Step::Key { keys: "right".into() }, "right", 1, true), Verdict::Fresh));
    }
}

/// Compare what was done and what `done` claims against the request (tool used, requested length,
/// requested features after "with ..."). Returns what is still missing or unconfirmed.
pub fn missing_from_result(request: &str, did: &[String], done_text: &str, bound_tool: Option<&str>, used_tool: bool) -> Vec<String> {
    let mut missing = vec![];
    let done_low = done_text.to_lowercase().replace('’', "'");
    let did_low = did.join("\n").to_lowercase();
    let honest_gap = |item: &str| {
        let stem: String = item.chars().take(4).collect();
        ["missing", "without", "not added", "couldn't", "could not", "unable to", "no ", "instead", "skipped", "outside", "different app", "not in "]
            .iter().any(|k| done_low.contains(k)) && (stem.len() < 3 || done_low.contains(&stem))
    };
    if let Some(tool) = bound_tool.filter(|_| !used_tool) {
        let tool_low = tool.to_lowercase();
        let confessed = ["instead", "not in ", "couldn't use", "could not use", "outside", "different app", "did not open", "has not shown", "missing"]
            .iter().any(|k| done_low.contains(k)) && (done_low.contains(&tool_low) || done_low.contains("tool") || done_low.contains("editor") || done_low.contains("app"));
        if !confessed {
            missing.push(format!("made in {tool}"));
        }
    }
    let req_low = request.to_lowercase().replace('’', "'");
    let creates = creates_work(&req_low);
    if !creates { return missing; }
    // Check explicit requested duration (e.g. "15-second", "15 seconds", "2-minute").
    let tokens: Vec<&str> = req_low.split(|c: char| !c.is_alphanumeric() && c != '-').filter(|t| !t.is_empty()).collect();
    for i in 0..tokens.len() {
        let (num, unit) = if let Some((a, b)) = tokens[i].split_once('-') {
            (a, b)
        } else if i + 1 < tokens.len() {
            (tokens[i], tokens[i + 1])
        } else { continue };
        if num.chars().all(|c| c.is_ascii_digit()) && !num.is_empty() && matches!(unit, "second" | "seconds" | "sec" | "secs" | "minute" | "minutes" | "min" | "mins") {
            let short_unit = if unit.starts_with('m') { "minute" } else { "second" };
            let confirmed_in_did = did_low.contains(num) && (did_low.contains(short_unit) || did_low.contains(&format!("{num}s")));
            let confirmed_in_done = done_low.contains(num) && (done_low.contains(short_unit) || done_low.contains(&format!("{num}s")) || done_low.contains("sec") || done_low.contains("min"));
            if !confirmed_in_did && !confirmed_in_done && !honest_gap("length") && !honest_gap("duration") && !honest_gap(short_unit) {
                missing.push(format!("{num}-{short_unit} length"));
            }
            break;
        }
    }
    // Check explicit additions after "with " (e.g. "with music, animations and effects").
    if !wants_shell_task(request) {
        if let Some((_, after_with)) = req_low.split_once(" with ") {
            let cut = after_with.split(['.', '!', '?', ';', '\n']).next().unwrap_or(after_with);
            let cut = [" that ", " which ", " in ", " on ", " to ", " for ", " from ", " using ", " about "]
                .iter().filter_map(|sep| cut.find(sep)).min().map_or(cut, |i| &cut[..i]);
            let stop_words = ["it", "both", "all", "each", "these", "those", "two", "three", "one", "everything", "me", "them", "my", "this", "that", "you", "your", "our", "their", "a", "an", "the", "some", "any", "nothing", "no"];
            for raw in cut.split(',').flat_map(|p| p.split(" and ")) {
                let mut item = raw.trim();
                for art in ["a ", "an ", "the ", "some ", "good ", "nice ", "cool "] {
                    if let Some(rest) = item.strip_prefix(art) { item = rest.trim(); }
                }
                let item = item.trim_matches(|c: char| !c.is_alphanumeric() && c != ' ' && c != '-');
                let wc = item.split_whitespace().count();
                if item.len() < 3 || wc == 0 || wc > 3 || stop_words.contains(&item) { continue; }
                let main = item.split_whitespace().last().unwrap_or(item);
                let stem: String = main.chars().take(4).collect();
                if stem.len() < 3 { continue; }
                let in_did = did_low.contains(&stem);
                let in_done = done_low.contains(&stem);
                if !in_did && !in_done && !honest_gap(main) {
                    missing.push(item.to_string());
                }
            }
        }
    }
    missing
}

/// Does the request ask to create, edit, or produce creative work?
pub fn creates_work(request: &str) -> bool {
    let low = request.to_lowercase().replace('’', "'");
    let found = words(&low).any(|w| matches!(w, "create" | "make" | "edit" | "build" | "design" | "generate" | "export" | "render" | "produce" | "compose" | "draw"));
    found
}

/// "Draw a house in the paint website", "make a table with the numbers app": the work has a place of its own.
fn names_another_place(low: &str) -> bool {
    let w: Vec<&str> = words(low).collect();
    w.iter().enumerate().any(|(i, x)| matches!(*x, "in" | "on" | "at" | "with" | "using" | "into")
        && w[i + 1..].iter().take(6).position(|e| matches!(*e, "app" | "application" | "program" | "website" | "site" | "webpage"))
            .is_some_and(|n| n > 0 && !matches!(w[i + 1], "this" | "that" | "same" | "it") && !w[i + 1..i + 1 + n].iter().any(|m| matches!(*m, "this" | "that" | "same" | "current"))))
}

/// Does this follow-up request belong inside the previously opened `tool`?
/// When in doubt it is unrelated: file/shell/sum/volume/lookup/other-app requests go on at once.
pub fn belongs_in_tool(request: &str, tool: &str) -> bool {
    if wants_shell_task(request) || asks(request) { return false; }
    let low = request.to_lowercase().replace('’', "'");
    let tool_low = tool.trim().to_lowercase();
    let tool_bare = tool_low.strip_prefix("www.").unwrap_or(&tool_low);
    let tool_stem = tool_bare.split('.').next().unwrap_or(tool_bare);
    let names_tool = (!tool_low.is_empty() && low.contains(&tool_low))
        || (tool_stem.len() >= 3 && words(&low).any(|w| w == tool_stem));
    let trimmed = super::early::trim_fillers(&low);
    let starts_other = ["open ", "go to ", "visit ", "switch to ", "look up ", "search ", "google "]
        .iter().any(|p| trimmed.starts_with(p))
        || super::opening::wish(request).is_some();
    if starts_other && !names_tool { return false; }
    if names_tool { return true; }
    if names_another_place(&low) { return false; }
    let refers_back = ["in it", "in there", "in this tool", "in this app", "in this editor", "using it", "with it"]
        .iter().any(|p| low.contains(p));
    refers_back || creates_work(&low)
}

/// Did the request explicitly name `target` (an app name or a URL/host) to switch to?
pub fn names_target(request: &str, target: &str, is_url: bool) -> bool {
    let req_low = request.to_lowercase().replace('’', "'");
    let tgt_low = target.trim().to_lowercase();
    if tgt_low.is_empty() { return false; }
    if req_low.contains(&tgt_low) { return true; }
    if is_url {
        let host = crate::net::navigation::normalize_url(&tgt_low).ok().map(|u| u.host).unwrap_or_else(|| tgt_low.clone());
        let host = host.strip_prefix("www.").unwrap_or(&host);
        if !host.is_empty() && req_low.contains(host) { return true; }
        let skip = ["com", "org", "net", "io", "co", "gov", "edu", "app", "dev", "www", "example"];
        host.split('.').any(|part| part.len() >= 3 && !skip.contains(&part) && words(&req_low).any(|w| w == part))
    } else {
        if crate::platform::is_browser(target) && (crate::platform::names_browser(&req_low) || words(&req_low).any(|w| w == "browser")) {
            return true;
        }
        tgt_low.split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 3 && !matches!(*w, "app" | "the" | "new" | "mac" | "for"))
            .any(|w| words(&req_low).any(|rw| rw == w))
    }
}

/// "Hey, so listen", "listen up": pure attention-getter with no task yet.
pub fn listening_cue(request: &str) -> bool {
    let low = request.to_lowercase().replace('’', "'");
    let w: Vec<&str> = words(&low)
        .filter(|w| !matches!(*w, "hey" | "hi" | "hello" | "openfall" | "ok" | "okay" | "so" | "well" | "um" | "uh" | "wait" | "yo" | "please" | "there" | "just" | "actually"))
        .collect();
    matches!(w.join(" ").as_str(), "listen" | "listen up" | "listen to me" | "hear me out" | "are you listening")
}

/// Bare "continue", "go on", "keep going", "resume" with no target of its own.
pub fn bare_continue(request: &str) -> bool {
    let low = request.to_lowercase().replace('’', "'");
    let w: Vec<&str> = words(&low)
        .filter(|w| !matches!(*w, "hey" | "hi" | "openfall" | "ok" | "okay" | "so" | "please" | "just" | "now" | "can" | "you"))
        .collect();
    matches!(w.join(" ").as_str(), "continue" | "go on" | "keep going" | "carry on" | "resume")
}

/// Did the request explicitly ask for a computer/file/shell task (not creative work inside an open tool)?
pub fn wants_shell_task(request: &str) -> bool {
    if asks(request) && of_the_computer(request) { return true; }
    let low = request.to_lowercase();
    let explicit = words(&low).any(|w| matches!(w, "folder" | "folders" | "directory" | "disk" | "storage" | "battery" | "volume" | "terminal" | "script" | "shell" | "command" | "trash" | "zip" | "unzip" | "archive" | "desktop" | "downloads" | "documents"));
    let file_task = words(&low).any(|w| matches!(w, "find" | "locate" | "list" | "newest" | "largest" | "oldest" | "recent" | "rename" | "move" | "delete" | "count"))
        && words(&low).any(|w| matches!(w, "file" | "files"));
    explicit || file_task
}

/// Did the request ask to write, type, send, or reply in a chat or message box?
pub fn asks_to_write_in_chat(request: &str) -> bool {
    if wants_text(request) || wants_sent(request) || sends_last(request) || super::stands::stands(request).is_some() { return true; }
    let low = request.to_lowercase().replace('’', "'");
    let asked = words(&low).any(|w| matches!(w, "type" | "write" | "send" | "reply" | "respond" | "answer" | "message" | "text" | "chat" | "tell" | "say" | "ask" | "draft" | "comment" | "post" | "dm" | "ping" | "prompt" | "thank" | "greet" | "wish" | "inform" | "congratulate"));
    asked
}
#[test]
fn already_so_does_not_hide_what_failed() {
    let kept = |t: &str| spared(t).contains("second") || spared(t).contains("bluetooth") || spared(t).contains("Bluetooth");
    assert!(kept("The first is already on, but I could not change the second."));
    assert!(kept("Wi-Fi is already on, but I didn't change Bluetooth."));
    assert!(!spared("Dark mode is already on, so I didn't need to toggle it.").contains("need"));
}
#[test]
fn what_stands_there_needs_no_second_look() {
    let v = |r: &[&str]| r.iter().map(|r| r.to_string()).collect::<Vec<_>>();
    let done = |req: &str, say: &str, was: &[&str], now: &[&str], sent: bool| stands_done(req, say, &v(was), &v(now), sent, true);
    let on = ["#1 heading \"Notifications\"", "#2 switch \"Mail\" =\"on\"", "#3 switch \"Chess\" =\"on\""];
    let off = ["#1 heading \"Notifications\"", "#2 switch \"Mail\" =\"off\"", "#3 switch \"Chess\" =\"off\""];
    let half = ["#1 heading \"Notifications\"", "#2 switch \"Mail\" =\"off\"", "#3 switch \"Chess\" =\"on\""];
    let said = "All notifications are off now.";
    assert!(done("turn off all notifications", said, &on, &off, false));
    assert!(!done("turn off all notifications", said, &on, &half, false));
    assert!(!done("turn off all notifications except chess", said, &on, &off, false));
    assert!(!done("turn off all notifications", "Turning them off now.", &on, &off, false));
    // Another page than the one that was meant, one that goes on below, and what was so all along.
    assert!(!done("turn off everything under appearance", "All off.", &on, &off, false));
    assert!(!stands_done("turn off all notifications", said, &v(&on), &v(&off), false, false));
    assert!(!done("turn off all notifications", said, &off, &off, false));
    let paid = ["#4 text \"Order placed\""];
    assert!(done("buy the raspberry pi board", "Your board is ordered.", &["#1 button \"Place order\""], &paid, true));
    // Nothing went out, it stood there before, it only says that it is on its way, or more was asked for.
    assert!(!done("buy the raspberry pi board", "Your board is ordered.", &["#1 button \"Place order\""], &paid, false));
    assert!(!done("buy the raspberry pi board", "Your board is ordered.", &paid, &paid, true));
    assert!(!done("buy the raspberry pi board", "Your board is ordered.", &["#1 button \"Place order\""], &["#4 text \"Processing your payment\""], true));
    assert!(!done("buy the raspberry pi board and send ana the receipt", "Your board is ordered.", &[], &paid, true));
    let (two, three) = (["#7 link \"Cart, 2 items\""], ["#7 link \"Cart, 3 items\""]);
    assert!(done("put 3 usb-c cables in my cart", "Added 3 cables.", &["#7 link \"Cart, 0 items\""], &three, false));
    assert!(!done("put 3 usb-c cables in my cart", "Added 3 cables.", &["#7 link \"Cart, 0 items\""], &two, false));
    // There was something else in it before: three may be one of that and two of these.
    assert!(!done("put 3 usb-c cables in my cart", "Added 3 cables.", &["#7 link \"Cart, 1 items\""], &three, false));
    let rows = v(&["#7 link \"Cart, 0 items\""]);
    assert!(cart_short("add a cable and a sandwich to my cart", &v(&["#7 link \"Cart, 1 items\""]), 2));
    assert!(!cart_short("put a chicken sandwich in my cart and then take it out again", &rows, 2) && !cart_short("put a t-shirt in my cart\nno wait, make it the black one", &rows, 2));
}
#[test]
fn a_cart_that_is_still_empty_is_no_page_that_loads() {
    for t in ["I couldn't add a pineapple pizza: the search returned 0 results. Your cart is still empty.", "Nothing was archived, so the trash folder is still empty.", "This shop has no food, so nothing went into your cart, which is still empty."] { assert!(!not_loaded(t), "{t}"); }
    for t in ["This store has neither, so nothing went into your cart.", "Your cart is still empty."] { assert!(cart_left_empty(t), "{t}"); }
    for t in ["The cable is in your cart.", "The page is empty.", "Nothing else was changed. The cart holds the cable."] { assert!(!cart_left_empty(t), "{t}"); }
    for t in ["The page is still empty.", "The window is blank.", "It is still loading; your cart is not shown."] { assert!(not_loaded(t), "{t}"); }
}
