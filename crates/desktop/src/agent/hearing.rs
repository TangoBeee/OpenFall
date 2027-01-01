//! Spoken words are written down by speech recognition, which mishears accents, names and short
//! words. The bar sends every way a sentence was written down; the model, which sees the screen
//! and knows the apps, takes the reading that makes sense. Nothing here needs another request.

/// Between the ways one sentence was written down.
const APART: char = '\u{1f}';
/// More than these only cost tokens.
const MOST: usize = 4;

fn plain(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The other hearings in a line of the bar.
pub fn others(line: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    line.trim().split(APART).map(|h| h.chars().filter(|c| !c.is_control()).take(400).collect::<String>().trim().to_string())
        .filter(|h| !h.is_empty() && seen.insert(plain(h))).take(MOST).collect()
}

/// What a sentence said during a task was heard as, and the other hearings of it.
pub fn apart(line: &str) -> (String, Vec<String>) {
    match line.split_once(APART) {
        Some((first, rest)) => { let first = first.trim().to_string(); let mut o = others(rest); o.retain(|h| plain(h) != plain(&first)); (first, o) }
        None => (line.trim().to_string(), vec![]),
    }
}

/// Before a sentence said during a task that may have been meant for someone else.
const DOUBT: char = '\u{2}';

/// What the person said during a task, out of a line of the bar. None when the line is something else.
pub fn more(line: &str) -> Option<String> {
    if let Some(sure) = line.strip_prefix("\u{1}more ") { return Some(sure.trim().into()); }
    let doubtful = line.strip_prefix("\u{1}perhaps ")?.trim();
    Some(if doubtful.is_empty() { String::new() } else { format!("{DOUBT}{doubtful}") })
}

/// The sentence, when it may have been meant for someone else. It interrupts nothing and is no part
/// of the request: the model sees it with the next step and takes it up, or does not.
pub fn perhaps(line: &str) -> Option<&str> { line.strip_prefix(DOUBT) }

/// What the model is told about one of those.
pub fn overheard(line: &str) -> String {
    let (said, others) = apart(line);
    let also = others.iter().map(|h| format!(" or {h:?}")).collect::<String>();
    format!("(The open microphone also heard: {said:?}{also}. Nobody knows whether they said it to you. Where it goes with their request, with what you are doing or with what is on the screen, they did: do as it says, the newest words win. Where it speaks to a person or of something else, go on as if nobody had said it, and do not speak of it.)")
}

/// "heard 12", out of a line of the bar: nobody knows whether the words that come next are a request.
/// They were said so many seconds after the last thing that was asked; without a number that is long ago.
pub fn in_doubt(line: &str) -> Option<Option<u64>> {
    let ago = line.trim_end().strip_prefix("\u{1}heard")?;
    (ago.is_empty() || ago.starts_with(' ')).then(|| ago.trim().parse().ok())
}

/// What the model is told about such words. It has to say first for whom they were, and why: that tells
/// talk from requests far better than the plain question whether there is something to do.
pub fn doubt(ago: Option<u64>) -> String {
    let (when, for_you) = match ago {
        Some(_) => (" soon after their last request", "it goes on with that request, is about what you did or what is on the screen, or asks for something that is done on a computer"),
        None => ("", "it asks for something that is done on a computer, asks you something, or is about what is on the screen"),
    };
    format!("\n(The open microphone heard this{when}. Nobody knows whether they said it to you or to somebody in the room or on the phone. Begin your reply with the line: think \"to me\" or think \"to somebody else\", with the reason in a few words.\nTo you: {for_you}. Then do it, however short it is.\nTo somebody else: it speaks to a person, about people, their day, their home or work, a thing no computer does, or tells them about you. Then the only other line is: done \"{NOTHING}\")")
}
/// What is written for words that were for somebody else.
pub const NOTHING: &str = "Nothing to do.";

/// Whether they were for it, where a line of its reply says so: think "to me" - it goes on with the drawing.
pub fn said_to(line: &str) -> Option<bool> {
    let words = plain(line);
    let to = words.strip_prefix("think ")?;
    let to = to.strip_prefix("this is ").or(to.strip_prefix("it is ")).or(to.strip_prefix("said ")).unwrap_or(to);
    let begins = |with: &[&str]| with.iter().any(|w| to.strip_prefix(w).is_some_and(|rest| rest.is_empty() || rest.starts_with(' ')));
    if begins(&["to me", "to you", "for me"]) { Some(true) }
    else if begins(&["to somebody", "to someone", "to a person", "to people", "to another", "to them", "for somebody", "for someone", "not to me", "not for me", "somebody else", "someone else"]) { Some(false) }
    else { None }
}

/// The agent says that they were for it: from here on this is a request like any other. What code does by itself
/// with such words, and had left alone until now, is done: the answer to it, if that is all of it.
pub(super) fn taken(session: &mut crate::engine::session::Session, gate: &dyn crate::engine::session::Gate) -> Result<Option<String>, String> {
    session.doubted = false;
    super::diary::meant();
    crate::ui::show::meant();
    if session.show_only() || session.coaching() { return Ok(None); }
    let said = session.user_request.clone();
    if session.mode == crate::engine::session::Mode::Run && !session.demo {
        if let Some(told) = super::later::control(session, gate, &said, |_| None)? { return Ok(Some(told)); }
        if session.starts.on() {
            if let Some(told) = session.later.command_with_ticket(&said, chrono::Local::now(), &mut session.ticket)? { return Ok(Some(told)); }
        }
    }
    if !session.private_task {
        if let Some(told) = session.memory.command_with_ticket(&said, &mut session.ticket)? { return Ok(Some(told)); }
        if !session.memory.notice_with_ticket(&said, &mut session.ticket)? {
            session.memory.corrected_with_ticket(&said, &mut session.ticket)?;
        }
    }
    if super::opening::refuses(&said) {
        if let Some((wish, _)) = session.history.last_request().and_then(super::opening::wish) { session.memory.not_that(&wish.name(), &mut session.ticket)?; }
    }
    Ok(None)
}

/// "Nothing to do.": what a model says about words that were not meant for it.
pub fn not_meant(text: &str) -> bool {
    let t = plain(text);
    t.split(' ').count() < 12 && (t == "nothing to do" || t.starts_with("nothing to do "))
}

/// How a word sounds, roughly: vowels alike, no doubled letters, and one letter for sounds that are
/// taken for each other.
fn sound(word: &str) -> Vec<char> {
    let mut s = word.to_lowercase();
    for (a, b) in [("ph", "f"), ("ck", "k"), ("sch", "s"), ("ch", "j"), ("sh", "s"), ("ce", "se"), ("ci", "si"), ("cy", "si"), ("x", "ks"), ("th", "t"), ("dh", "d"), ("bh", "b"), ("gh", "g"), ("kh", "k"), ("jh", "j"), ("wh", "v")] { s = s.replace(a, b); }
    let mut out: Vec<char> = s.chars().filter(|c| c.is_alphanumeric()).map(|c| match c { 'e' | 'i' | 'o' | 'u' | 'y' => 'a', 'c' | 'q' => 'k', 'w' => 'v', 'z' => 's', c => c }).collect();
    out.dedup();
    out
}
/// 1 for the same sound, 0 for nothing in common.
fn alike(a: &[char], b: &[char]) -> f64 {
    if a.is_empty() || b.is_empty() { return 0.; }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut corner = std::mem::replace(&mut row[0], i);
        for j in 1..=b.len() {
            let up = row[j];
            row[j] = (up + 1).min(row[j - 1] + 1).min(corner + usize::from(a[i - 1] != b[j - 1]));
            corner = up;
        }
    }
    1. - row[b.len()] as f64 / a.len().max(b.len()) as f64
}

/// How much two words sound alike: 1 for the same, 0 for nothing in common.
pub fn like(a: &str, b: &str) -> f64 { alike(&sound(a), &sound(b)) }

/// "Akta, not actor", "no, I said Akta": the request before it, with the word that was misheard put
/// right. None where this corrects nothing in it: "the blue one, not the red one" may choose anew.
pub fn corrected(said: &str, before: &str) -> Option<String> {
    let low = |w: &str| w.to_lowercase().replace('’', "'").trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let all: Vec<&str> = said.split_whitespace().filter(|w| !low(w).is_empty()).collect();
    if !(2..=9).contains(&all.len()) { return None; }
    // What only leads to the word, and whether it says that they said it before.
    const LEADS: &[(&str, bool)] = &[("no", false), ("nope", false), ("sorry", false), ("oh", false), ("hey", false), ("wait", false), ("well", false), ("actually", false), ("openfall", false), ("it's", false), ("its", false), ("it is", false), ("that's", false), ("that is", false), ("called", false), ("it should be", false), ("should be", false),
        ("i said", true), ("i did say", true), ("i meant", true), ("i mean", true), ("i was saying", true), ("i asked for", true), ("i asked about", true), ("i was asking about", true), ("i am asking about", true), ("i'm asking about", true), ("i was talking about", true), ("i am talking about", true), ("i'm talking about", true)];
    const SMALL: &[&str] = &["in", "on", "to", "for", "at", "with", "from", "about", "the", "a", "an"];
    let mut words = &all[..];
    let mut again = false;
    while let Some((n, said)) = LEADS.iter().filter_map(|(lead, said)| {
        let lead: Vec<&str> = lead.split(' ').collect();
        (words.len() > lead.len() && lead.iter().zip(words).all(|(a, b)| *a == low(b))).then_some((lead.len(), *said))
    }).max() { words = &words[n..]; again |= said; }
    let not = words.iter().position(|w| low(w) == "not");
    let (mut right, wrong) = match not {
        // "Not actor, Akta".
        Some(0) => { let cut = words.iter().skip(1).position(|w| w.ends_with(','))? + 2; (words.get(cut..)?, Some(&words[1..cut])) }
        Some(n) => (&words[..n], Some(&words[n + 1..])),
        None if again => (words, None),
        None => return None,
    };
    while right.first().is_some_and(|w| ["but", "it's"].contains(&low(w).as_str())) { right = &right[1..]; }
    let old: Vec<&str> = before.split_whitespace().collect();
    // Where these words stand in the request before.
    let places = |what: &[&str]| -> Vec<usize> { if what.is_empty() { return vec![]; } (0..old.len()).filter(|&i| old.get(i..i + what.len()).is_some_and(|o| o.iter().zip(what).all(|(a, b)| low(a) == low(b)))).collect() };
    let (mut at, mut n) = (vec![], 0);
    if let Some(mut wrong) = wrong {
        // "On Amazon, not Flipkart".
        if !wrong.first().is_some_and(|w| SMALL.contains(&low(w).as_str())) { while right.len() > 1 && SMALL.contains(&low(right[0]).as_str()) { right = &right[1..]; } }
        if places(wrong).is_empty() { while wrong.len() > 1 && SMALL.contains(&low(wrong[0]).as_str()) { wrong = &wrong[1..]; } }
        (at, n) = (places(wrong), wrong.len());
    }
    if right.is_empty() || right.len() > 4 { return None; }
    if at.is_empty() {
        // What was written instead sounds like it.
        let plain = ["stop", "wait", "no", "yes", "it", "that", "this", "one", "ones", "first", "second", "last", "other", "same", "again", "nothing", "you", "me"];
        while right.len() > 1 && SMALL.contains(&low(right[0]).as_str()) { right = &right[1..]; }
        let mine = sound(&right.concat());
        // Whole phrases are easily alike.
        if mine.len() < 3 || right.len() > 2 || right.iter().any(|w| plain.contains(&low(w).as_str())) || !places(right).is_empty() { return None; }
        let mut best = (0.7 - 1e-9, 0);
        for k in 1..=2 {
            for i in 0..old.len().saturating_sub(k - 1) {
                let like = alike(&mine, &sound(&old[i..i + k].concat()));
                if like > best.0 { best = (like, i); n = k; }
            }
        }
        if n == 0 { return None; }
        at = places(&old[best.1..best.1 + n]);
    }
    let new = right.iter().map(|w| w.trim_matches(|c: char| ",.!?".contains(c))).collect::<Vec<_>>().join(" ");
    let (mut out, mut i) = (vec![], 0);
    while i < old.len() {
        if at.contains(&i) {
            // Whatever stood behind the word stays there: "who is actor?".
            let end = old[i + n - 1].trim_start_matches(|c: char| !",.!?".contains(c) && c != '\'').trim_start_matches(char::is_alphanumeric);
            out.push(format!("{new}{}", if end.chars().all(|c| !c.is_alphanumeric()) { end } else { "" }));
            i += n;
        } else { out.push(old[i].to_string()); i += 1; }
    }
    Some(out.join(" "))
}

/// What the model is told about it, after the request.
pub fn note(spoken: bool, others: &[String]) -> String {
    if !spoken { return String::new(); }
    let also = others.iter().map(|h| format!("{h:?}")).collect::<Vec<_>>().join(", ");
    format!("\n(Spoken, and written down by speech recognition that mishears accents{}. A word that makes no sense here was probably another one that sounds like it: go by the apps, names and text on this computer. Never ask about it unless both readings are possible and the step cannot be undone.)",
        if also.is_empty() { String::new() } else { format!("; also heard as {also}") })
}

/// The same for a question that is answered without a look at the screen: there is nothing to go by.
pub fn note_on_question(spoken: bool, others: &[String]) -> String {
    if !spoken { return String::new(); }
    let also = others.iter().map(|h| format!("{h:?}")).collect::<Vec<_>>().join(", ");
    format!("\n(Spoken, and written down by speech recognition that mishears accents{}: a common word that makes no sense here was probably another one that sounds like it.)", if also.is_empty() { String::new() } else { format!("; also heard as {also}") })
}

/// Every hearing of the whole task, once more was said.
pub fn grow(all: &mut Vec<String>, before: &str, more: &str, others: &[String]) {
    if all.is_empty() && others.is_empty() { return; }
    *all = (0..all.len().max(others.len())).map(|i| format!("{}\n{}", all.get(i).map_or(before, |s| s), others.get(i).map_or(more, |s| s))).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hearings_are_told_apart() {
        assert_eq!(others("Open jis.com\u{1f}open jis com.\u{1f}Open chess.com\u{1f}\n"), ["Open jis.com", "Open chess.com"]);
        assert_eq!(apart("send hi to Akash\u{1f}Send hi to Akash.\u{1f}send hi to Ayush"), ("send hi to Akash".into(), vec!["send hi to Ayush".into()]));
        assert_eq!(apart("send hi"), ("send hi".into(), vec![]));
        assert_eq!(note(false, &[]), "");
        assert!(note(true, &["Open chess.com".into()]).contains("also heard as \"Open chess.com\""));
        assert!(!note(true, &[]).contains("also heard"));
    }
    #[test]
    fn what_may_be_talk_is_marked() {
        assert_eq!([more("\u{1}more to Priya\n"), more("\u{1}perhaps see you later\u{1f}see you lighter\n"), more("\u{1}go"), more("\u{1}perhaps \n")], [Some("to Priya".into()), Some("\u{2}see you later\u{1f}see you lighter".into()), None, Some(String::new())]);
        assert!(perhaps("to Priya").is_none());
        let told = overheard(perhaps("\u{2}see you later\u{1f}see you lighter").unwrap());
        assert!(told.contains("\"see you later\" or \"see you lighter\"") && !told.contains("Most likely"), "{told}");
        assert!(not_meant("Nothing to do.") && not_meant("nothing to do 🙂") && !not_meant("There is nothing to do on your list today") && !not_meant("Done"));
    }
    #[test]
    fn the_agent_says_for_whom_it_was() {
        assert_eq!(["\u{1}heard\n", "\u{1}heard 12\n", "\u{1}heard 0", "\u{1}hearddd", "heard 12", "\u{1}asked {}"].map(in_doubt), [Some(None), Some(Some(12)), Some(Some(0)), None, None, None]);
        let (soon, blue) = (doubt(Some(12)), doubt(None));
        assert!(soon.contains("soon after their last request") && soon.contains("goes on with that request") && !blue.contains("last request") && !blue.contains("goes on"), "{soon} {blue}");
        for said in ["think \"to me\"", "think \"to me\" — it refers to the cat they asked for", "Think \"to me, it goes on\"", "- think \"to me\": the reply", "think to me", "think \"it is to me\""] { assert_eq!(said_to(said), Some(true), "{said}"); }
        for said in ["think \"to somebody else\" — they talk about lunch", "think \"to someone else\"", "think \"not to me\"", "think \"to a person in the room\""] { assert_eq!(said_to(said), Some(false), "{said}"); }
        // A thought about something else is none, and nor is a step.
        for said in ["think \"the rook hangs\"", "think \"to menu first\"", "done \"to me\"", "I think to me it looks fine", "think", ""] { assert_eq!(said_to(said), None, "{said}"); }
        assert!(not_meant(NOTHING));
    }
    #[test]
    fn a_misheard_word_is_put_right() {
        let is = |said: &str, before: &str, want: &str| assert_eq!(corrected(said, before).as_deref(), Some(want), "{said}");
        let asked = "Can you tell me what is actor and who is actor?";
        is("Akta not actor", asked, "Can you tell me what is Akta and who is Akta?");
        is("No, I said Akta.", asked, "Can you tell me what is Akta and who is Akta?");
        is("I meant Akta, not actor", asked, "Can you tell me what is Akta and who is Akta?");
        is("not actor, Akta", asked, "Can you tell me what is Akta and who is Akta?");
        is("tomorrow, not today", "what is the weather today in Pune", "what is the weather tomorrow in Pune");
        is("on Amazon not Flipkart", "search for pens on Flipkart", "search for pens on Amazon");
        is("the blue one not the red one", "add the red one to my cart", "add the blue one to my cart");
        is("I said Aarav", "send hi to Arab", "send hi to Aarav");
        is("sorry I meant Blinkit", "open blanket and order milk", "open Blinkit and order milk");
        // These correct no word of it.
        for said in ["I said stop", "the blue one", "not that one", "no", "I meant the other one", "do not send it", "I said it is fine", "why not", "I said good morning to her", "it's not working", "that's not what I meant", "actually add two of them", "I mean the blue pen"] {
            assert_eq!(corrected(said, "open the shop and add a red pencil"), None, "{said}");
        }
    }
    #[test]
    fn what_is_added_belongs_to_every_hearing() {
        let mut all = vec![];
        grow(&mut all, "open Slack", "send hi to Ana", &[]);
        assert!(all.is_empty());
        grow(&mut all, "open Slack", "send hi to Ana", &["send hi to Anya".into()]);
        assert_eq!(all, ["open Slack\nsend hi to Anya"]);
        grow(&mut all, "open Slack\nsend hi to Ana", "and Ben", &[]);
        assert_eq!(all, ["open Slack\nsend hi to Anya\nand Ben"]);
    }
    #[test]
    fn private_task_never_saves_memory_command() {
        let mut s = crate::engine::session::Session::new(Box::<crate::platform::Notes>::default(), false);
        s.private_task = true;
        s.user_request = "remember that I like cedar".into();
        assert_eq!(taken(&mut s, &crate::mcp::Control::default()).unwrap(), None);
        assert!(s.memory.facts().is_empty());
    }
}

// Compare what would happen, even when the words differ. A second distinct match needs judgment.
pub(crate) fn agree<K: PartialEq, T>(best: &mut Option<(K, T)>, key: K, value: T) -> bool {
    if let Some((old, _)) = best { return *old == key; }
    *best = Some((key, value));
    true
}
