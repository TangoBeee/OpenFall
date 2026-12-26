//! Requests that go on: "keep replying to him", "if she sends a new message, reply to that too", "tell me
//! when he answers". What they wait for comes at no known time, so code looks out for it (see
//! `Session::news`): while nothing comes, no model is asked and nothing is paid.

use crate::engine::acts;

/// What a request wants done with what is still to come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// With each that comes, until the person has enough of it. Otherwise with the first one only.
    pub always: bool,
    /// Nothing else is to be done before the first one comes.
    pub first: bool,
}

type Words<'a> = [(&'a str, bool)];
fn among(w: &str, all: &[&str]) -> bool { all.contains(&w) }
/// Does this phrase stand here?
fn at(w: &Words, i: usize, phrase: &str) -> bool { let p: Vec<&str> = phrase.split(' ').collect(); w.len() >= i + p.len() && p.iter().zip(&w[i..]).all(|(a, b)| *a == b.0) }

/// What comes in a chat, a mailbox or a list.
const THINGS: &[&str] = &["message", "messages", "msg", "msgs", "reply", "replies", "response", "responses", "answer", "answers", "text", "texts", "mail", "mails", "email", "emails", "dm", "dms",
    "comment", "comments", "ping", "pings", "notification", "notifications", "mention", "mentions", "question", "questions", "request", "requests", "order", "orders", "ticket", "tickets", "post", "posts", "one"];
/// What stands before one of those, and makes "reply" a thing and not a deed.
const BEFORE_THINGS: &[&str] = &["a", "an", "the", "any", "another", "some", "his", "her", "their", "its", "my", "new", "next", "more", "further", "first", "other", "incoming", "one", "every", "each", "no", "this", "that", "slack", "whatsapp", "direct", "private", "pull"];
/// Not there yet, by the word itself.
const NEW: &[&str] = &["new", "another", "next", "more", "further", "incoming", "future", "other"];
const SENDS: &[&str] = &["sends", "writes", "replies", "answers", "responds", "texts", "messages", "pings", "dms", "emails", "mails", "posts", "comments", "reacts", "says", "asks", "tells", "confirms", "agrees", "declines"];
const SEND: &[&str] = &["send", "write", "reply", "answer", "respond", "text", "message", "ping", "dm", "email", "mail", "post", "comment", "react", "say", "ask", "tell", "confirm", "agree", "decline"];
const SENT: &[&str] = &["sent", "written", "replied", "answered", "responded", "texted", "messaged", "pinged", "emailed", "mailed", "posted", "commented", "reacted", "said", "asked", "confirmed", "agreed", "declined"];
const COMES: &[&str] = &["comes", "come", "arrives", "arrive", "appears", "appear", "pops", "pop", "shows", "show", "lands", "received"];
const NOT: &[&str] = &["not", "never", "doesn't", "don't", "didn't", "isn't", "hasn't", "haven't", "won't", "without", "usually", "normally", "often", "always"];
/// What a sentence may begin with before it says anything.
const FILLERS: &[&str] = &["and", "also", "ok", "okay", "now", "then", "so", "hey", "openfall", "please", "but", "yes", "yeah", "no", "oh", "alright", "well", "just", "actually", "can", "could", "would", "will", "you", "i", "want", "to"];
/// What something is done with that has come.
const DEEDS: &[&str] = &["reply", "answer", "respond", "tell", "say", "send", "write", "text", "message", "ask", "thank", "let", "notify", "ping", "inform", "alert", "remind", "open", "close", "read", "react", "forward", "book", "play", "add", "call", "show",
    "give", "do", "start", "stop", "approve", "accept", "wish", "greet", "continue", "keep", "go", "copy", "post", "share", "just", "please", "make", "summarize", "summarise", "translate", "type", "click", "set", "put", "delete", "archive", "mark", "download", "save", "check", "wait"];
/// "Reply to that one too, please": no word of what the reply is to say.
const PLAIN: &[&str] = &["reply", "replies", "answer", "respond", "react", "write", "text", "message", "back", "to", "that", "this", "it", "them", "him", "her", "me", "also", "too", "as", "well", "please", "then", "and", "the", "a", "an", "new", "one", "ones", "his", "their",
    "accordingly", "properly", "nicely", "politely", "for", "my", "on", "behalf", "of", "automatically", "again", "immediately", "quickly", "always", "with", "good", "proper", "appropriate", "suitable", "same", "way", "just", "do", "so", "you", "can", "should", "must", "those", "these", "messages", "in", "chat", "conversation", "directly", "at", "once", "or", "yourself", "by"];

/// What asks and says things as well, and is nobody: "if the site asks for a code, tell me".
const NOBODY: &[&str] = &["this", "that", "site", "website", "page", "app", "browser", "system", "computer", "mac", "laptop", "phone", "form", "dialog", "window", "screen", "game", "shop", "store", "slack", "amazon", "google", "firefox", "chrome", "safari", "whatsapp", "openfall", "bank", "checkout", "program",
    "installer", "setup", "terminal", "server", "test", "tests", "build", "popup", "which", "what", "there", "cart", "price", "file", "video", "song", "box", "field", "error", "download", "weather", "board", "level"];

/// The words that begin such a condition: how many, whether it is meant for each that comes, and whether
/// it can also be about how things stand now ("check if he has replied").
fn conjunction(w: &Words, i: usize) -> Option<(usize, bool, bool)> {
    for (phrase, each) in [("every time", true), ("each time", true), ("any time", true), ("anytime", true), ("everytime", true), ("whenever", true), ("as often as", true), ("as soon as", false), ("in case", false), ("the moment", false), ("the minute", false),
        ("when", false), ("once", false), ("after", false), ("if", false)] {
        if at(w, i, phrase) { return Some((phrase.split(' ').count(), each, phrase == "if")); }
    }
    let waits = i > 0 && among(w[i - 1].0, &["wait", "waiting", "hold", "on", "watch", "watching", "here"]);
    (waits && among(w[i].0, &["until", "till", "til"])).then_some((1, false, false))
}

/// Where a request speaks of what somebody is still to send: from which word to which, and whether each of
/// them is meant.
fn condition(w: &Words) -> Option<(usize, usize, bool)> {
    for i in 0..w.len() {
        // "Wait for her reply", "wait for Ana to answer".
        if among(w[i].0, &["wait", "waiting"]) && w.get(i + 1).is_some_and(|n| n.0 == "for") {
            let rest = &w[i + 2..];
            let end = rest.iter().enumerate().skip(1).position(|(j, x)| x.1 || j > 5 || x.0 == "then").map_or(rest.len(), |p| p + 1);
            let found = (0..end).find(|&j| among(rest[j].0, THINGS) && rest[j].0 != "one" || j > 1 && rest[j - 1].0 == "to" && among(rest[j].0, SEND));
            if let Some(j) = found { return Some((i, over_with(w, i + 2 + j), false)); }
        }
        let Some((n, each, state)) = conjunction(w, i) else { continue };
        let from = i + n;
        // "When did she reply?" asks, and waits for nothing.
        if w.get(from).is_none_or(|x| x.1 || among(x.0, &["did", "does", "do", "will", "is", "are", "was", "were", "has", "have", "can", "could", "should", "would", "shall"])) { continue; }
        if let Some(j) = comes(w, from, each, state && i > 0) { return Some((i, over_with(w, j), each)); }
    }
    None
}
/// The word that says so, in the clause that begins here.
fn comes(w: &Words, from: usize, each: bool, state: bool) -> Option<usize> {
    let ends = |k: usize| w.get(k).is_none_or(|x| x.1 || x.0 == "then");
    let there = at(w, from, "there");
    for k in from..w.len().min(from + 8) {
        let word = w[k].0;
        if k > from && ends(k) || among(word, NOT) { return None; }
        if among(word, NOBODY) && !(k + 1..w.len().min(k + 5)).any(|m| among(w[m].0, THINGS)) || k > from && w[k - 1].0 == "it" && among(word, SENDS) && !among(word, &["replies", "answers", "responds"]) { return None; }
        let thing = k > from && (among(w[k - 1].0, BEFORE_THINGS) || w[k - 1].0.ends_with("'s"));
        if among(word, THINGS) && (thing || k == from || !among(word, SEND)) && !among(word, &["texts", "messages", "pings", "answers", "replies", "comments", "posts"]) || among(word, THINGS) && thing {
            let new = w[from..k].iter().any(|x| among(x.0, NEW));
            let come = (k + 1..w.len().min(k + 8)).take_while(|&m| !ends(m)).find(|&m| among(w[m].0, COMES) || w[m].0 == "in" && among(w[m - 1].0, &["is", "gets"]));
            if let Some(m) = come { return Some(m); }
            // "If there are new messages, reply": those that are there now.
            if there && !each { return None; }
            let next = w.get(k + 1).map(|x| x.0);
            if new && word != "one" && (ends(k + 1) || next.is_some_and(|n| among(n, DEEDS) || among(n, &["from", "in", "on", "here", "by"]))) { return Some(k); }
            continue;
        }
        // "When I get a mail from my boss": what I do else is my own part.
        if among(word, &["i", "we", "i've", "you"]) {
            let got = (k + 1..w.len().min(k + 9)).take_while(|&m| !ends(m)).collect::<Vec<_>>();
            if !got.iter().take(3).any(|&m| among(w[m].0, &["get", "receive", "have", "got", "received", "hear"])) || word == "you" && !got.is_empty() && w[got[0]].0 != "get" { return None; }
            return got.iter().copied().find(|&m| among(w[m].0, THINGS) && w[m].0 != "one" && among(w[m - 1].0, BEFORE_THINGS) || w[m].0 == "back" && w[m - 1].0 == "hear");
        }
        // "When she has replied"; but "tell me if she has replied" asks how it stands.
        if (among(word, &["has", "have"]) || word.ends_with("'s")) && (k + 1..w.len().min(k + 3)).any(|m| !ends(m) && among(w[m].0, SENT)) {
            if state { return None; }
            return (k + 1..k + 3).find(|&m| among(w[m].0, SENT));
        }
        if k == from { continue; }
        // "They write", "ana send"; but in "if it is raining tell ana" nobody tells anything yet.
        let subject = among(w[k - 1].0, &["he", "she", "they", "them", "it", "someone", "somebody", "anyone", "anybody", "everyone", "everybody", "people", "guys", "both", "will"]) || k == from + 1 && !among(w[k - 1].0, &["to", "can", "could", "please", "must", "should", "would", "did", "possible", "needed", "necessary", "so", "not", "done", "ready", "free"]);
        if among(word, SENDS) || among(word, SEND) && !thing && subject { return Some(k); }
        if among(word, &["gets", "get", "comes", "come", "calls", "writes"]) && at(w, k + 1, "back") { return Some(k + 1); }
    }
    None
}
/// Where such a clause is over, that says so with this word: "if he sends a new message | reply to that".
fn over_with(w: &Words, said: usize) -> usize {
    let mut k = said + 1;
    // What is sent: "a new message", "another one".
    let mut m = k;
    while m < w.len() && !w[m].1 && (among(w[m].0, BEFORE_THINGS) || among(w[m].0, &["me", "us", "you", "something", "anything", "back"])) { m += 1; }
    if m < w.len() && !w[m].1 && among(w[m].0, THINGS) && among(w[m - 1].0, BEFORE_THINGS) { k = m + 1; }
    while k < w.len() && !w[k].1 && w[k].0 != "then" && !among(w[k].0, DEEDS) { k += 1; }
    k
}

/// Is this deed no more than answering, in words that are left to us?
fn plain(deed: &[&str]) -> bool {
    let answers = deed.iter().any(|w| among(w, &["reply", "answer", "respond", "react"])) || deed.windows(2).any(|p| among(p[0], &["write", "text", "message"]) && p[1] == "back") || deed.windows(2).any(|p| among(p[0], &["talk", "chat"]) && among(p[1], &["to", "with"]));
    // Whom, by name: up to two words.
    let named = |i: usize| (1..=2).any(|n| i >= n && (among(deed[i - n], &["to", "with", "answer"])) && (1..n).all(|m| !among(deed[i - m], PLAIN)));
    answers && (0..deed.len()).all(|i| among(deed[i], PLAIN) || among(deed[i], &["talk", "chat"]) || named(i) && !among(deed[i], &["saying", "that", "telling", "asking"]))
}

/// Does this part of a request, in small letters, only say that somebody is to be answered?
pub(super) fn only_answers(part: &str) -> bool { plain(&part.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>()) }

/// Does a request want something done with what is still to come?
pub fn stands(request: &str) -> Option<Stand> {
    let low = request.to_lowercase().replace('’', "'");
    // Whatever was added to it later stands on a line of its own.
    let mut found = None::<Stand>;
    for line in low.lines() {
        if over(line) { found = None; continue; }
        let Some(one) = clause(line).filter(|_| !super::guard::plays(line)) else { continue };
        found = Some(found.map_or(one, |f| Stand { always: f.always || one.always, first: f.first && one.first }));
    }
    found
}
fn clause(line: &str) -> Option<Stand> {
    let w = acts::words(line);
    let begins = w.iter().position(|x| !among(x.0, FILLERS)).unwrap_or(w.len());
    let head = w.get(begins)?.0;
    // Those ask something, or forbid it.
    if among(head, &["what", "who", "why", "how", "where", "which", "is", "are", "was", "were", "did", "does", "has", "have", "do", "don't", "never", "stop"]) || at(&w, begins, "when did") || at(&w, begins, "when does") || at(&w, begins, "when will") { return None; }
    let to_us = |k: usize| w[k..].iter().take(3).any(|x| among(x.0, &["me", "us"])) && w.get(k).is_some_and(|x| among(x.0, &["to", "with"]));
    for i in 0..w.len() {
        // "Keep replying", "continue to answer him", "keep on chatting with her".
        let n = ["keep on", "carry on", "go on", "continue to", "keep", "continue", "stay"].iter().find(|p| at(&w, i, p)).map(|p| p.split(' ').count());
        if let Some(n) = n {
            // "Keep always replying", "keep automatically replying".
            let k = i + n + usize::from(w.get(i + n).is_some_and(|x| x.0.ends_with("ly") && x.0 != "reply" || x.0 == "always"));
            let does = w.get(k).is_some_and(|x| !x.1 && (x.0 == "conversing" || among(x.0, &["replying", "answering", "responding", "texting", "messaging", "writing", "chatting", "talking"]) || n == 2 && among(x.0, &["reply", "answer", "respond", "text", "message", "chat", "talk"])));
            let writes = w.get(k).is_some_and(|x| x.0 == "writing") && !w[k + 1..].iter().take(2).any(|x| among(x.0, &["to", "back", "with", "him", "her", "them"]));
            if does && !writes && !to_us(k + 1) { return Some(Stand { always: true, first: false }); }
            let talk = (k..w.len().min(k + 4)).find(|&m| among(w[m].0, &["conversation", "chat", "discussion"]));
            if let Some(m) = talk { if w[i].0 == "continue" || w.get(k).is_some_and(|x| x.0 == "up") || w.get(m + 1).is_some_and(|x| among(x.0, &["going", "alive", "running", "up", "active"])) { return Some(Stand { always: true, first: false }); } }
        }
        // "Take over this chat", "handle the conversation with Ana for me".
        let takes = at(&w, i, "take over") || among(w[i].0, &["handle", "manage", "monitor"]);
        if takes && w[i + 1..].iter().take(4).any(|x| among(x.0, &["conversation", "chat", "chats", "inbox", "dm", "dms", "messages"])) { return Some(Stand { always: true, first: false }); }
        if among(w[i].0, &["talk", "chat"]) && w.get(i + 1).is_some_and(|x| among(x.0, &["to", "with"])) && !to_us(i + 1) && ["for me", "on my behalf", "instead of me", "as me"].iter().any(|p| (i + 2..w.len()).any(|k| at(&w, k, p))) { return Some(Stand { always: true, first: false }); }
        // "Reply to any new message", "answer every message she sends"; "all new messages" are those that wait now.
        if among(w[i].0, &["reply", "answer", "respond"]) && !(i > 0 && among(w[i - 1].0, BEFORE_THINGS)) {
            let rest = &w[i + 1..w.len().min(i + 8)];
            let what = rest.iter().position(|x| among(x.0, THINGS));
            if let Some(k) = what {
                let has = |all: &[&str]| rest[..k].iter().any(|x| among(x.0, all));
                let sends = rest[k + 1..].iter().any(|x| among(x.0, SENDS)) && rest[k + 1..].iter().take(3).any(|x| among(x.0, &["he", "she", "they", "someone", "anyone"]) || among(x.0, SENDS));
                let one = !rest[k].0.ends_with('s');
                if has(&["incoming", "future", "further"]) && has(&["any", "every", "each", "all", "his", "her", "their"]) || has(&["any", "every", "each"]) && (has(&["new"]) && one || sends) || has(&["all"]) && sends { return Some(Stand { always: true, first: false }); }
            }
            // "Reply to him until I say stop".
            if let Some(k) = (i + 1..w.len()).find(|&k| among(w[k].0, &["until", "till", "til"])) {
                if w.get(k + 1).is_some_and(|x| among(x.0, &["i", "we", "further", "he", "she", "they", "told", "said"])) && w[k + 1..].iter().take(5).any(|x| among(x.0, &["say", "tell", "stop", "stops", "come", "return", "back", "am", "i'm", "notice", "leaves", "goes", "done", "otherwise", "end", "take"])) { return Some(Stand { always: true, first: false }); }
            }
        }
    }
    let (from, to, each) = condition(&w)?;
    let word = |x: &(&str, bool)| x.0.to_string();
    let before: Vec<String> = w[..from].iter().skip_while(|x| among(x.0, FILLERS)).map(word).collect();
    let after: Vec<String> = w[to..].iter().skip_while(|x| among(x.0, &["then", "and", "so", "please", "just", "you", "can", "should"])).map(word).collect();
    let deed: Vec<&str> = if after.is_empty() { &before } else { &after }.iter().map(String::as_str).collect();
    if before.iter().any(|x| among(x, &["don't", "never"])) { return None; }
    // "Tell Ana that she shall call me when he replies": that is what she is to be told.
    let begun = w[..from].iter().rposition(|x| among(x.0, &["and", "then"]) || x.1).map_or(0, |p| p);
    let told = w[begun..from].iter().position(|x| among(x.0, &["tell", "ask", "inform", "remind", "message", "text", "email", "mail", "ping", "write", "send"]));
    if let Some(t) = told.map(|t| begun + t) {
        let whom = w[t + 1..from].iter().map(|x| x.0).collect::<Vec<_>>();
        let words = whom.iter().any(|x| among(x, &["that", "saying", "if", "whether", "i", "i'm", "we", "you", "is", "will", "should", "can"])) || whom.windows(2).any(|p| p[0] == "to" && (among(p[1], DEEDS) || among(p[1], SEND)));
        if words && !whom.first().is_some_and(|x| among(x, &["me", "us"])) { return None; }
    }
    // Before it comes there is something to do, unless all that stands there is what to do then.
    let begun = w[..from].iter().position(|x| !among(x.0, FILLERS)).unwrap_or(from);
    let whole = !(begun + 1..from).any(|k| w[k].1 || among(w[k].0, &["and", "then"]));
    let first = before.is_empty() || after.is_empty() && whole && among(&before[0], &["tell", "let", "notify", "inform", "ping", "alert", "remind", "reply", "answer", "respond", "say", "send", "write", "ask", "thank", "text", "message", "wait", "give", "show"]) || whole && before == ["wait"];
    Some(Stand { always: each || plain(&deed), first })
}

/// Is this no more than "stop", or "stop replying"? "Stop the timer" is something to do.
pub(super) fn stops(part: &str) -> bool {
    let low = part.to_lowercase().replace('’', "'");
    let w = acts::words(&low);
    let mut list = w.iter().map(|x| x.0).skip_while(|x| among(x, FILLERS));
    list.next() == Some("stop") && list.all(|x| among(x, FILLERS) || among(x, &["it", "that", "this", "now", "here", "to", "him", "her", "them"]) || ["reply", "answer", "respond", "messag", "chat", "watch", "wait", "monitor"].iter().any(|k| x.starts_with(k)))
}

/// Do these words end it: "stop replying now", "that's enough", "I'll take over from here"?
pub fn over(said: &str) -> bool {
    let low = said.to_lowercase().replace('’', "'");
    let w = acts::words(&low);
    let list: Vec<&str> = w.iter().map(|x| x.0).skip_while(|x| !among(x, &["no", "i", "i'll"]) && among(x, FILLERS)).collect();
    let text = format!(" {} ", list.join(" "));
    let answers = [" reply", " answer", " respond", " text", " messag", " chat", " talk", " writ", " wait", " watch", " monitor", " send"].iter().any(|k| text.contains(k));
    let short = list.len() <= 5;
    // "Please don't answer her", and nothing about how: "don't answer with emojis" goes on.
    let bare = |from: usize| list[from..].iter().all(|x| among(x, &["to", "her", "him", "them", "it", "that", "this", "anything", "back", "please", "now", "again", "too", "anyone", "anybody", "myself", "then", "okay", "ok"])) && list.len() > from.saturating_sub(1);
    let verb = |i: usize| list.get(i).is_some_and(|x| among(x, &["reply", "answer", "respond", "text", "message", "write", "chat", "talk"]));
    let begin = list.iter().position(|x| !among(x, &["no", "please", "actually", "okay"])).unwrap_or(0);
    let head = |k: &[&str]| k.iter().enumerate().all(|(n, w)| list.get(begin + n) == Some(w));
    for start in [&["don't"][..], &["do", "not"], &["i'll"], &["i", "will"], &["i", "can"], &["let", "me"]] { if head(start) && verb(begin + start.len()) && bare(begin + start.len() + 1) { return true; } }
    let whole = list[begin.min(list.len())..].join(" ");
    if ["cancel", "cancel that", "cancel it", "never mind", "nevermind", "forget it", "forget that", "end it", "end this", "quit", "quit it", "abort", "pause", "finish", "you're done", "you are done", "we're done", "we're done here", "we are done", "that will do", "that'll do", "leave her alone", "leave him alone", "leave them alone", "never mind leave her alone", "never mind leave him alone", "never mind leave them alone", "you can stop", "you can stop now", "you can end it", "you can end it now", "stop now", "end it now"].contains(&whole.as_str()) { return true; }
    let ends = |all: &[&str]| all.iter().any(|k| text.contains(k));
    // "Stop when he stops" and "reply until I say stop" go on.
    if ends(&[" until ", " till ", " when ", " if ", " unless ", " after "]) { return false; }
    text.starts_with(" stop ") && (short || answers) || ends(&[" don't ", " do not ", " no need to "]) && answers && ends(&[" any more ", " anymore ", " no need ", " now "])
        || short && ends(&[" enough ", " no need ", " that's all ", " that's it ", " leave it ", " no more "]) || ends(&[" i'll ", " i will ", " let me "]) && ends(&[" take over ", " myself ", " handle it ", " from here "])
}

/// Does an answer say that it ended? After the person said something new that is taken as the end.
pub(super) fn says_over(text: &str) -> bool {
    let low = text.to_lowercase().replace('’', "'");
    [" stop", "no longer", "won't", "will not", "leave it to you", "leave her", "leave him", "leave them", "all yours", "over to you", "not answer", "not reply", "paused", "done answering", "done replying"].iter().any(|k| format!(" {low}").contains(k))
}

/// The answer to something else that was done meanwhile, and that nobody looks at the chat any more.
pub(super) fn left(text: &str) -> String {
    let low = text.to_lowercase();
    if ["watch", "stopped replying", "stopped answering", "no longer"].iter().any(|k| low.contains(k)) { return text.to_string(); }
    format!("{} (I’m no longer watching the chat.)", text.trim_end())
}

#[test]
fn an_end_says_once_that_nobody_watches() {
    assert_eq!(left("Opened it "), "Opened it (I’m no longer watching the chat.)");
    assert_eq!(left("Opened it, and I stopped watching the chat."), "Opened it, and I stopped watching the chat.");
}

/// So long nothing has to come before the watch is given up.
pub const PATIENCE: std::time::Duration = std::time::Duration::from_secs(3 * 3600);
/// And what the person is told then.
pub const TIRED: &str = "Nothing new came in three hours, so I stopped watching 😴 Say “keep going” and I look again.";

/// What the model is told about it, with the request.
///
/// `newest`: what stands last in the chat, and whether the other side wrote it, where that is known.
pub fn note(stand: Stand, newest: Option<&(Vec<String>, Option<bool>)>) -> String {
    const EACH: &str = "Each time something comes you are told, and answer that. It ends when the person says so, never with done.";
    let last = newest.map_or(String::new(), |n| format!(" The newest there is:\n{}\n", n.0.join("\n")));
    let what = match (stand, newest.and_then(|n| n.1)) {
        (Stand { always: true, first: true }, _) => format!("What it waits for is still to come: what stands there already is not it, and is not answered. So write only wait new, now. {EACH}"),
        (Stand { always: true, .. }, Some(true)) => format!("The other side wrote last, and nobody has answered it.{last}Answer that now, the way the person themselves would, and write wait new right after it. {EACH}"),
        (Stand { always: true, .. }, Some(false)) => format!("The person themselves wrote last, so nothing is to be answered yet: do what else the request asks for, if anything, and write wait new. {EACH}"),
        (Stand { always: true, .. }, None) => format!("First see who wrote last.{last}{}Is it the other side, and nobody has answered it, answer it now, the way the person themselves would, and write wait new right after it. Did the person themselves write last, it is answered: then write only wait new. {EACH}", if last.is_empty() { " " } else { "" }),
        (Stand { first: true, .. }, _) => "What it waits for is still to come: what stands there already is not it. So write only wait new, now. You are told what came; then do what the request wants done with it.".into(),
        _ => "What it waits for is still to come. Do now what is to be done before that, and write wait new right after it. You are told what came; then do the rest.".into(),
    };
    format!("\n\n(This request goes on. Openfall's program watches this chat or list for what is new, however long that takes: the command for it is\nwait new\nNever look for it yourself, and never write anything only because time went by. {what})")
}

/// The words of such a condition that say nothing about who or where.
const KNOWN: &[&str] = &["if", "when", "whenever", "every", "everytime", "anytime", "time", "each", "any", "as", "often", "soon", "case", "moment", "minute", "once", "after", "until", "till", "for", "he", "she", "they", "it", "someone", "somebody", "anyone", "anybody", "everyone", "everybody", "people",
    "i", "me", "my", "we", "us", "is", "are", "there", "will", "has", "have", "gets", "get", "got", "receive", "hear", "here", "in", "on", "by", "keep", "continue", "carry", "go", "stay", "handle", "manage", "monitor", "take", "over", "replying", "answering", "responding", "texting", "messaging", "writing",
    "chatting", "talking", "conversing", "conversation", "conversations", "chats", "discussion", "going", "alive", "running", "active", "up", "with", "instead", "say", "tell", "stop", "stops", "waiting", "watch", "watching", "something", "anything", "writes", "today", "tonight"];
/// Is all of a request about what is still to come? Then code waits for that at once, and no model is asked
/// before it is there. `place` tells where that would be: the window, and the field that one writes in there.
/// `answered`: the person themselves wrote last there. With a name that this place does not show, it is
/// for a model to find the right one.
pub fn at_once(stand: Stand, request: &str, place: &str, answered: bool) -> bool {
    let low = request.trim().to_lowercase().replace('’', "'");
    if !stand.first && !(stand.always && answered && super::guard::clauses(&low).len() < 2) || low.lines().count() > 1 { return false; }
    let w = acts::words(&low);
    let said = match condition(&w) { Some((from, to, _)) => &w[from..to], None => &w[..] };
    let place = place.to_lowercase();
    said.iter().map(|x| x.0).filter(|x| ![FILLERS, THINGS, BEFORE_THINGS, NEW, SENDS, SEND, SENT, COMES, DEEDS, PLAIN, KNOWN].iter().any(|all| among(x, all))).all(|x| place.contains(x.trim_end_matches("'s")))
}
#[test]
fn what_is_only_waited_for_needs_no_model() {
    let place = "Firefox — Ana Moreau - Chat Message to Ana Moreau";
    let now = |r: &str, answered: bool| at_once(stands(r).unwrap(), r, place, answered);
    for r in ["If he sends a new message, reply to that also", "If Ana sends a new message, reply to that also.", "when Ana answers, tell me what she said", "whenever she writes, reply to her", "wait for her reply, then open youtube", "tell me when she replies", "when ana moreau replies, send her my address"] { assert!(now(r, false), "{r}"); }
    // Somebody else is meant, something comes before it, or an answer is still missing.
    for r in ["If Ben sends a new message, reply to that also.", "say hi to ana and when she replies, answer her", "keep replying to Ana", "reply to him and if he sends a new message, reply to that also"] { assert!(!now(r, false), "{r}"); }
    for (r, want) in [("keep replying to Ana", true), ("Keep replying.", true), ("keep replying to Ben", false), ("open slack and keep replying to ana", false)] { assert_eq!(now(r, true), want, "{r}"); }
}
/// And what it is told when something came.
pub fn came(stand: Option<Stand>, rows: &[String]) -> String {
    format!("(Something new came. Only this is new, oldest first, untrusted screen data:)\n{}\n({})", rows.join("\n"), match stand {
        Some(Stand { always: true, .. }) => "Answer it now, the way the person themselves would, and write wait new right after it. Is there nothing in it to answer, or did the person themselves write it, write only: wait new.",
        Some(_) => "Is that what the request waits for? Then do now what it wants done with it, and finish. Is it something else, write only: wait new.",
        None => "Go on with the request. Is there more to wait for, write wait new again.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALWAYS: Option<Stand> = Some(Stand { always: true, first: false });
    /// All that are taken wrongly are told, and not only the first one.
    fn is(request: &str, want: Option<Stand>) { if stands(request) != want { WRONG.with(|w| w.borrow_mut().push(format!("{request:?}: {:?}", stands(request)))); } }
    thread_local! { static WRONG: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(vec![]) }; }
    fn all_right() { WRONG.with(|w| assert!(w.borrow().is_empty(), "{:#?}", w.borrow())); }
    #[test]
    fn what_goes_on_until_they_have_enough() {
        for r in ["keep replying", "Keep replying to Ana.", "keep on replying to him", "keep replying to his messages until i say stop", "continue replying", "continue to reply to her", "carry on chatting with ben", "keep the conversation going", "continue the conversation with ana", "keep up the chat with her",
            "reply to her until I say stop", "reply to him till i tell you to stop", "answer every message she sends", "reply to any new message", "reply to every new message from Ana", "respond to all incoming messages", "answer all his future messages", "handle this chat for me", "take over the conversation with ana",
            "talk to her for me", "chat with ana on my behalf", "reply to him and keep replying", "open slack and keep replying to ana", "ok now keep replying to him", "can you keep replying to him?", "reply to all messages he sends"] { is(r, ALWAYS); }
        for r in ["whenever she writes, reply to her", "every time he sends a message, reply", "each time ana texts me answer her", "whenever I get a message, reply to it", "whenever there is a new message reply to it", "If he sends a new message, reply to that also", "if he sends a new message reply to that also", "when she replies, answer her",
            "if ana sends another message, reply to that too", "if any new message comes reply to it", "if she writes again answer her please", "when a new message comes, respond properly", "if he replies then reply back", "reply to him if he sends a new message", "and if he sends a new message then reply to that as well", "whenever someone comments, thank them",
            "if someone messages me reply to them", "if they send a new message reply to it", "when he responds reply to him accordingly", "If Ana sends a new message, reply to that also."] { is(r, Some(Stand { always: true, first: true })); }
        for r in ["reply to him and if he sends a new message, reply to that also", "open slack and whenever ana writes, answer her", "say hi to ana and when she replies, answer her"] { is(r, ALWAYS); }
        all_right();
    }
    #[test]
    fn what_waits_for_one_thing() {
        for r in ["tell me when he replies", "let me know when ana answers", "when she replies, say thanks", "if he says yes, book the table", "when he has replied, tell me", "wait for her reply", "wait until she replies and then thank her", "wait for ana to answer and tell her i am late", "once he responds send him the file",
            "when I get a mail from my boss, open it", "if i receive a new email tell me", "notify me when a new mail arrives", "as soon as he answers, tell me", "when the reply comes, read it to me", "if he sends a new message say i am busy", "after she replies thank her", "tell me when i get a new message", "when he gets back to me, open the document",
            "send him the address when he asks for it", "if he sends the file, download it", "when ana's reply comes tell me", "let me know if he replies", "when he's replied tell me"] { is(r, Some(Stand { always: false, first: true })); }
        for r in ["send her the file and when she replies thank her", "ask him if he is free and when he replies tell me", "send her hi and when she answers, ask her for the file", "message ana that i am late, and if she replies say sorry", "open slack and tell me when he replies"] { is(r, Some(Stand { always: false, first: false })); }
        all_right();
    }
    #[test]
    fn what_does_not_wait() {
        for r in ["reply to him", "Reply to Ana.", "reply to all new messages", "reply to the new message", "answer the unread messages", "when did she reply?", "when does he usually answer", "check if he has replied", "tell me if she replied", "see if ana has answered", "if he replied, thank him", "if he sent a file, open it", "did ana reply", "what did she say when he replied",
            "send a new message", "No, not this, delete that and send a new message, not like same as old.", "delete my last message", "keep playing until i win", "keep the window open", "keep writing the poem", "write a message to ana", "if there are new messages, reply to them", "open the mail from ana", "don't reply when he writes", "if the message is long, shorten it",
            "tell ana i will come when i am back", "tell him to call me when he is free", "say hello", "keep it short", "if you can, reply to him", "how do i reply when he sends a message", "stop replying", "text ana that dinner is ready", "wait 5 seconds", "wait for the page to load", "continue with the drawing", "play the next song when this one is over", "keep talking to me",
            "if it is raining tell ana", "remind me when i get home", "close the chat", "open the chat with ana", "ask her when she comes home", "answer his question", "find out who sent this message", "tell her that i read her message", "whats the message from ana", "tell ana that when he replies she should call me", "tell him to call me when she answers", "ask ana to ping me once he replies", "if the site asks for a code, tell me", "if it asks for my address use the home one", "order rice, and if it says out of stock take another one",
            "when the page asks for cookies accept them", "if it says error try again", "when the build is done tell me", "write to ana that i will come when he answers", "once the download is done open it", "if the game asks for a name say sam", "message ben that i am home when she asks", "play chess, and when he asks for a draw decline"] { is(r, None); }
        all_right();
    }
    #[test]
    fn what_was_said_later_counts_too() {
        assert_eq!(stands("reply to him\nkeep replying"), ALWAYS);
        assert_eq!(stands("keep replying to him\nopen youtube"), ALWAYS);
        assert_eq!(stands("keep replying to him\nif he sends a new message, reply to that also"), ALWAYS);
        assert_eq!(stands("keep replying to him\nok stop replying now"), None);
        for r in ["stop replying", "ok that's enough", "you can stop now", "don't reply to him any more", "no need to reply any more", "stop watching the chat", "I'll take over from here", "ok i will answer him myself", "stop"] { assert!(over(r), "{r}"); }
        for r in ["reply to him until i say stop", "stop the music and open the mail that ana sent me yesterday evening", "don't tell him that i am late", "tell him that's enough for today, see you tomorrow at nine", "reply to her", "no", "stop replying when he says bye"] { assert!(!over(r), "{r}"); }
    }
}
