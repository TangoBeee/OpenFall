//! Is there anything to say at the end? Often not: the app is open or the song plays, the person sees
//! or hears it, and a tick on the bar is all they need. Words are for answers, for what happened out of
//! sight, and for what somebody has to know before they go on. In doubt it is said.
use super::{guard::{self, said}, *};
use crate::net::read::numbers;

/// So long that they may have turned to something else.
const LONG: Duration = Duration::from_secs(20);

/// Does a tick say all of it? `message` is what there would be to read.
pub(super) fn a_tick_will_do(session: &Session, request: &str, message: &str) -> bool {
    let (text, sure) = bare(message);
    // All that was said for it: also later, before the question that this answers, and as it was heard.
    let asked = [request, &session.user_request].into_iter().chain(session.hearings.iter().map(String::as_str)).collect::<Vec<_>>().join("\n");
    if !sure || session.mode != Mode::Run || session.deeds > 0 || session.offhand || session.asking || session.began.is_some_and(|b| b.elapsed() > LONG) { return false; }
    // Kept for later: they have to see for when, or a time that was heard wrongly is found out too late.
    if text.starts_with("Got it ⏰") { return false; }
    if asked.lines().any(wants_words) || guard::wants_sent(&asked) || guard::wants_order(&asked) || remarks(text, &asked) || costs(text, &asked) { return false; }
    match kind(&asked) {
        Kind::Shows if session.plain_to_see() && guard::items(&asked) == 0 => true,
        Kind::Shows | Kind::Does => !names(text, &asked),
        Kind::Other => !news(text, &asked),
    }
}

/// The words without " · 3 steps verified · 2.5s", and whether every step had its effect.
pub(super) fn bare(message: &str) -> (&str, bool) {
    let (mut text, mut sure) = (message.trim_end(), true);
    while let Some((before, last)) = text.rsplit_once(" · ") {
        if !last.contains(" verified") && last.strip_suffix('s').is_none_or(|n| n.parse::<f64>().is_err()) { break; }
        sure &= !last.ends_with(" not");
        text = before;
    }
    (text, sure)
}

/// Replace internal engine errors ("No attached window", "Not attached") with plain words.
pub(crate) fn plain_error(e: &str) -> String {
    if e.contains("No attached window") || e.trim() == "Not attached" {
        "There is no open window in front right now. Tell me which app or site to open.".into()
    } else {
        // Who works with it in a terminal can use the error as it is.
        let bar = std::env::var_os("OPENFALL_BAR_STATUS").is_some();
        crate::providers::failure::told(e).filter(|_| bar).map_or_else(|| e.to_string(), |(_, words)| words)
    }
}

/// Stands before the site that an answer is from, in its last line, and is not to be seen: there it is written smaller.
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) const FROM: char = '\u{2063}';

/// How a task ended, as far as the person has to be told.
#[cfg(any(test, not(target_os = "macos")))]
#[derive(Debug, PartialEq)]
pub(crate) enum End { Tick, Words(String), Nothing }

/// Its words without how they were checked, and the site they are from. A tick where the result can be seen
/// anyway, and nothing when they stopped it themselves. Marked lines of the engine are for the bar only.
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) fn end(ok: bool, stopped: bool, out: &str, err: &str) -> End {
    let marks: Vec<&str> = err.lines().filter_map(|l| l.strip_prefix('\u{1}')).collect();
    let words = if ok { bare(out).0.trim().to_owned() } else {
        err.lines().filter(|l| !l.starts_with('\u{1}')).collect::<Vec<_>>().join("\n").trim().to_owned()
    };
    if stopped && !ok { return End::Nothing; }
    if ok && marks.contains(&"nothing") { return End::Nothing; }
    if ok && marks.contains(&"tick") { return End::Tick; }
    let site = marks.iter().rev().find_map(|m| m.strip_prefix("from ")).filter(|_| ok).map(|s| format!("\n{FROM}{s}")).unwrap_or_default();
    End::Words(if words.is_empty() { "No response from agent.".into() } else { words.chars().take(600).collect::<String>() + &site })
}
#[test]
fn a_small_thing_ends_with_a_tick_and_a_stop_with_nothing() {
    let words = |t: &str| End::Words(t.into());
    assert_eq!(end(true, false, "Notes is open 👍 · 1 step verified · 0.4s\n", "\u{1}status Opening Notes\n\u{1}tick\n"), End::Tick);
    assert_eq!(end(true, false, "8,611 m 🏔️ · 0.4s\n", "\u{1}status Thinking\n\u{1}from en.wikipedia.org\n"), words("8,611 m 🏔️\n\u{2063}en.wikipedia.org"));
    assert_eq!(end(false, false, "", "\u{1}status Working…\nNo app window to work in\n"), words("No app window to work in"));
    assert_eq!(end(false, true, "", "\u{1}status Working…\nCancelled or disconnected\n"), End::Nothing);
    assert_eq!(end(true, false, "Nothing to do. · 0.6s\n", "\u{1}status Working…\n\u{1}nothing\n"), End::Nothing);
    // What was done before the stop is told.
    assert_eq!(end(true, true, "Renamed 3 of 5 · 3 steps verified · 2.1s", ""), words("Renamed 3 of 5"));
    assert_eq!(end(false, false, "", ""), words("No response from agent."));
}

/// The parts of a request, each without the word that ties it to the one before.
fn parts(request: &str) -> Vec<String> {
    guard::clauses(request).into_iter().map(|c| {
        let mut c = c.as_str();
        while let Some(rest) = ["and ", "then ", "but ", "also ", "so "].iter().find_map(|l| c.strip_prefix(l)) { c = rest.trim_start(); }
        c.to_string()
    }).collect()
}

/// What a request is about: something that shows, something that is done out of sight, or neither, so
/// that whatever comes of it is told.
#[derive(Debug, PartialEq)]
enum Kind { Shows, Does, Other }
fn kind(request: &str) -> Kind {
    const SHOWS: &[&str] = &["open", "go", "goto", "visit", "play", "click", "press", "fill", "type", "write", "create", "make", "set", "turn", "move", "paste", "rename", "select", "choose", "pick", "close", "scroll", "sort", "filter",
        "change", "switch", "enable", "disable", "mark", "start", "stop", "enter", "clear", "empty", "rotate", "flip", "crop", "trim", "split", "cut", "resize", "draw", "paint", "undo", "redo", "increase", "decrease", "raise", "lower",
        "dismiss", "replace", "insert", "merge", "add", "put", "show", "bring", "take", "launch", "reopen", "restart", "mute", "unmute", "pause", "resume", "skip", "zoom", "maximize", "maximise", "minimize", "minimise", "hide", "watch",
        "listen", "refresh", "reload", "remind", "highlight", "underline", "bold", "center", "align", "drag", "drop", "swap", "hit", "tap", "tick", "untick", "uncheck", "expand", "collapse", "format", "quit", "exit", "leave", "use"];
    const DOES: &[&str] = &["search", "save", "copy", "export", "download", "upload", "print", "convert"];
    let mut kind = Kind::Other;
    for clause in parts(request) {
        match said(guard::question(&clause)).first().map(String::as_str) {
            Some(w) if SHOWS.contains(&w) => if kind == Kind::Other { kind = Kind::Shows },
            Some(w) if DOES.contains(&w) => kind = Kind::Does,
            // "Open my mail and find the code": that has to be told.
            Some(w) if guard::DO.contains(&w) || ["get", "give", "fetch", "grab", "see", "know", "learn", "install", "extract", "help"].contains(&w) => return Kind::Other,
            // The rest of the clause before it: "and bread to my list".
            _ => {}
        }
    }
    kind
}

/// Does the person want to be told something, and not only to have something done?
fn wants_words(request: &str) -> bool {
    const TELL: &[&str] = &["tell", "read", "summarize", "summarise", "sum", "explain", "describe", "list", "count", "compare", "translate", "recommend", "suggest", "check", "calculate", "define", "solve", "research", "verify", "estimate", "proofread",
        "review", "analyze", "analyse"];
    let asks = |w: &[String]| w.first().is_some_and(|f| guard::WHAT.contains(&f.as_str()) && !(matches!(f.as_str(), "do" | "can" | "could" | "would" | "will")
        && !w.get(1).is_some_and(|n| matches!(n.as_str(), "i" | "we" | "you" | "they" | "he" | "she" | "it" | "this" | "that" | "these" | "those" | "the" | "my" | "there"))));
    parts(request).iter().any(|c| {
        let (w, bare) = (said(c), said(guard::question(c)));
        let after = |leads: &[&str]| w.iter().position(|w| !leads.contains(&w.as_str())).filter(|n| *n > 0).is_some_and(|n| asks(&w[n..]) || matches!(w[n].as_str(), "if" | "whether"));
        w.first().is_some_and(|f| TELL.contains(&f.as_str())) && !guard::contacts(c) || asks(&bare) || after(&["see", "show", "me", "us"])
            || ["find out", "look up", "let me know", "figure out", "work out"].iter().any(|k| c.starts_with(k))
    }) || request.trim_end().ends_with('?') && kind(request) == Kind::Other
}

/// Does it say something they have to know: that it was so already, that a part is missing, that
/// something is theirs to do?
fn remarks(text: &str, request: &str) -> bool {
    const REMARKS: &[&str] = &["but", "however", "although", "though", "instead", "already", "only", "except", "unless", "until", "please", "need", "needs", "must", "should", "cannot", "not", "no", "none", "nothing", "never", "without", "unable",
        "fail", "failed", "fails", "error", "warning", "careful", "wait", "waiting", "missing", "unavailable", "login", "sign", "log", "password", "captcha", "permission", "approve", "approval", "allow", "confirm", "sorry", "unfortunately", "still",
        "yet", "similar", "closest", "nearest", "different", "want", "draft", "unsaved", "skipped", "partly", "partially", "almost", "nearly", "guess", "guessed", "assumed", "probably", "maybe", "might", "seems", "if", "escape"];
    let asked = said(request);
    text.contains(['?', '？', '؟']) || text.chars().count() > 160 || guard::gave_up(text) || guard::undone(text) || guard::pending(text) || guard::none(text)
        || said(&guard::own(text)).iter().any(|w| (REMARKS.contains(&w.as_str()) || w.ends_with("n't")) && !asked.contains(w))
}

/// Does it speak of money that the request did not name?
fn costs(text: &str, request: &str) -> bool {
    (text.contains(['₹', '$', '€', '£', '¥', '₩', '₽', '฿']) || said(text).iter().any(|w| matches!(w.as_str(), "rs" | "inr" | "usd" | "eur" | "gbp" | "rupees" | "dollars" | "euros" | "pounds")))
        && numbers(text).iter().any(|n| !numbers(request).contains(n))
}

/// Words that tell nothing by themselves.
const COMMON: &[&str] = &["a", "an", "the", "and", "of", "to", "in", "into", "on", "onto", "off", "out", "up", "down", "at", "by", "for", "from", "with", "as", "is", "are", "was", "were", "be", "been", "it", "it's", "its", "this", "that", "these", "those", "them",
    "here", "here's", "there", "now", "right", "just", "all", "both", "your", "you", "my", "me", "i", "i'll", "i've", "we", "so", "too", "also", "again", "back", "new", "one", "what", "done", "finished", "complete", "completed", "ready", "set", "made", "created",
    "added", "put", "took", "taken", "got", "opened", "open", "closed", "started", "stopped", "paused", "playing", "plays", "played", "turned", "switched", "changed", "moved", "renamed", "saved", "typed", "wrote", "written", "filled", "picked", "chose", "selected",
    "sorted", "filtered", "showing", "shown", "shows", "found", "searched", "results", "result", "went", "gone", "came", "comes", "called", "named", "folder", "file", "files", "document", "note", "notes", "list", "page", "site", "website", "web", "app", "window",
    "tab", "screen", "desktop", "mac", "computer", "browser", "video", "videos", "song", "music", "picture", "photo", "text", "line", "row", "cart", "enjoy", "good", "great", "nice", "perfect", "sure", "ok", "okay", "yes", "com", "org", "net", "www"];
fn known(word: &str, asked: &[String]) -> bool {
    // "photos" and "photo", "converted" and "convert".
    let same = |a: &str, b: &str| {
        let (short, both) = (a.chars().count().min(b.chars().count()), a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count());
        both >= if short > 4 { short - 1 } else { short }
    };
    COMMON.contains(&word) || asked.iter().any(|a| same(a, word))
}
/// Does it tell anything that the request did not say itself?
fn news(text: &str, request: &str) -> bool {
    let (asked, given) = (said(request), numbers(request));
    numbers(text).iter().any(|n| !given.contains(n)) || said(text).iter().any(|w| !w.starts_with(|c: char| c.is_ascii_digit()) && !known(w, &asked))
}
/// Does it name anything that the request did not: a number, a file, a person, a place? A friendly
/// word beside it is none.
fn names(text: &str, request: &str) -> bool {
    // Other letters have no capitals to tell a name by.
    if text.chars().any(|c| c.is_alphabetic() && !c.is_lowercase() && !c.is_uppercase()) { return news(text, request); }
    let (asked, given) = (said(request), numbers(request));
    let (mut first, mut quoted) = (true, false);
    numbers(text).iter().any(|n| !given.contains(n)) || text.split_whitespace().any(|raw| {
        let word = raw.trim_matches(|c: char| !c.is_alphanumeric());
        quoted |= raw.starts_with(['"', '“', '‘', '«']);
        let name = (quoted || !first && word.starts_with(char::is_uppercase) || word.contains(['.', '/', '_'])) && said(word).iter().any(|w| !known(w, &asked));
        quoted &= !raw.trim_end_matches(['.', ',', '!']).ends_with(['"', '”', '’', '»']);
        // What stands after a full stop or a smiley begins a sentence.
        first = word.is_empty() || raw.ends_with(['.', '!', ':', '…']);
        name
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_wants_to_be_told_something() {
        for r in ["what does this page say", "and what does it say", "open amazon and tell me the price of the first one", "read the first mail", "summarize this page", "how many unread mails do I have?", "check if Ana has replied", "find out when the store closes", "is it raining",
            "which of these is the cheapest", "open both and compare them", "translate this to hindi", "let me know when it is done", "see if there is an update", "show me how to crop a photo", "did the build pass", "do I have a meeting today",
            "list my downloads", "can you tell me who sent this", "and this one?", "will it fit", "could I use this one", "look up the word ephemeral", "search for flights to goa and see which is cheapest"] { assert!(wants_words(r), "{r}"); }
        for r in ["open safari", "can you open safari?", "could you please play some music?", "show me my downloads", "do a search for cats", "turn on dark mode", "go to youtube and play shape of you", "tell Ana that I'm late", "write \"what is this?\" in notes",
            "search youtube for what is love", "play what makes you beautiful", "mark it as read", "set a timer for 5 minutes", "next song", "find my resume"] { assert!(!wants_words(r), "{r}"); }
    }

    #[test]
    fn what_shows_and_what_does_not() {
        for (r, k) in [("open notes and write a poem", Kind::Shows), ("hey openfall, play something nice", Kind::Shows), ("add milk and bread to my list", Kind::Shows), ("make a folder called Atlas and save it there", Kind::Does), ("search amazon for red shoes", Kind::Does),
            ("open my mail and find the code from the bank", Kind::Other), ("find my resume", Kind::Other), ("get me the opening hours", Kind::Other), ("and the next one", Kind::Other), ("run the tests", Kind::Other)] { assert_eq!(kind(r), k, "{r}"); }
    }

    /// A computer that shows its window in front, or not.
    struct Desk(bool);
    impl crate::engine::session::Desktop for Desk {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Notes".into() }
        fn read(&mut self) -> Result<Vec<crate::engine::session::Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &crate::engine::session::Op) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn in_front(&self) -> bool { self.0 }
    }
    fn ends(front: bool, request: &str, message: &str, with: impl Fn(&mut Session)) -> bool {
        let mut s = Session::new(Box::new(Desk(front)), false);
        super::super::with_history(&mut s, request, |s| { with(s); Ok(Outcome { message: message.into(), ok: true }) }).unwrap();
        s.tick
    }

    #[test]
    fn small_things_end_with_a_tick() {
        for (request, message) in [("open safari", "Safari is open 👍 · 1 step verified · 0.4s"), ("can you open safari?", "Safari is open 👍 · 1 step verified · 0.4s"), ("safari kholo", "Safari is open 👍 · 1 step verified · 0.4s"),
            ("open youtube", "youtube.com is open 👍 · 1 step verified · 1.2s"), ("play shape of you on youtube", "Playing Shape of You by Ed Sheeran 🎶 Volume up! · 3 steps verified · 4.0s"), ("search youtube for cat videos", "Here is what came up for “cat videos” 🔎 · 2 steps verified · 2.0s"),
            ("turn on dark mode", "Dark mode is on. Your eyes will thank you 😎 · 2 steps verified · 2.1s"), ("write a poem about rain in notes", "Wrote you a rainy little poem ☔️ · 2 steps verified · 3.0s"), ("volume up", "Done 👍 · 1 step verified · 0.1s"),
            ("turn on do not disturb", "Do Not Disturb is on 🌙 · 1 step verified · 1.0s"), ("open my cart", "Your cart is open. · 1 step verified · 1.0s"), ("open notes", " · 1 step verified · 1.0s")] {
            assert!(ends(true, request, message, |_| {}), "{request}: {message}");
        }
        // Out of sight, or behind another window: when the words would only say the request again.
        for (request, message) in [("make a folder called Atlas on my desktop", "The folder Atlas is on your Desktop 📁"), ("set the volume to 30", "Volume is at 30 now. Easy on the ears 🎧"), ("copy the first paragraph", "Copied. Paste away ✌️")] {
            assert!(ends(true, request, message, |s| s.unseen = true) && ends(false, request, message, |_| {}), "{request}: {message}");
        }
    }

    #[test]
    fn words_are_for_what_they_do_not_know() {
        for (request, message) in [
            // An answer, a question, more than was asked for.
            ("open amazon and tell me the price of the first one", "It is a blue pen for 45 · 2 steps verified · 3.0s"), ("open the mail from Ana", "Which Ana do you mean?"), ("and the next one", "That one is about lunch"), ("find my resume", "It is in Downloads"), ("run the tests", "They passed ✅"),
            // For when it was kept.
            ("remind me in 2 hours to stretch", "Got it ⏰ 6:42 PM: stretch"), ("in 1 minute open the calculator", "Got it ⏰ in 1 minute: open the calculator"),
            // Something did not go as they think.
            ("open notes", "Notes is open · 1 verified, 1 not · 2.0s"), ("turn on dark mode", "Dark mode is already on 🌙"), ("open my calendar", "It is open, but you have to sign in first"), ("delete the first row", "I couldn't find it"), ("play shape of you", "Playing a cover instead 🎵"),
            // Money, and what went into the cart.
            ("open the cheapest blue pen", "Here is the Cello pen at ₹45 🖊️"), ("add milk to my cart", "Added Amul Taaza 🥛 · 3 steps verified · 9.0s"),
            // It went out.
            ("send hi to Ana", "Sent hi to Ana 👋"), ("order a pen", "Your pen is ordered 🖊️"),
        ] { assert!(!ends(true, request, message, |_| {}), "{request}: {message}"); }
        // Nobody saw it, and there is something to tell.
        for (request, message) in [("move the screenshots on my desktop into a folder", "All 12 screenshots are in one folder now 😌"), ("rename the budget file", "It is called budget_2026.xlsx now"), ("convert the photos on my desktop to jpg", "They are in a folder called Holiday"), ("save it", "Saved as “rainy day” 💾"),
            ("मेरे डेस्कटॉप पर एक फ़ोल्डर बनाओ", "फ़ोल्डर बन गया")] {
            assert!(!ends(true, request, message, |s| s.unseen = true) && !ends(false, request, message, |_| {}), "{request}: {message}");
        }
        let plain = ("open notes", "Notes is open 👍 · 1 step verified · 0.4s");
        assert!(ends(true, plain.0, plain.1, |_| {}));
        // Something was sent, posted or deleted; it asks; it took long; it was only shown; they added a question.
        let cases: [(&str, fn(&mut Session)); 5] = [("a deed", |s| s.deeds = 1), ("a question", |s| s.asks()), ("a long one", |s| s.began = Instant::now().checked_sub(LONG * 2)), ("a preview", |s| s.mode = Mode::DryRun), ("more", |s| s.user_request = "open notes\nand what does it say".into())];
        for (name, with) in cases { assert!(!ends(true, plain.0, plain.1, with), "{name}"); }
    }
}
