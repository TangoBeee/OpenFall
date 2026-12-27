//! What a request says to look up on the site it opened, when its words leave no doubt.
//!
//! "Search Amazon for a blue pen and add the cheapest one to my cart" starts with looking for
//! "blue pen" there. Code types that into the site's one search field and presses Return, so the
//! model starts at the results instead of spending a turn on getting there. What has to be judged
//! first ("the one I bought last week", "another one", "something nice") is left to the model.
use super::{early::{split, trim_fillers, LOOK}, guard, Ahead, Outcome};
use crate::{engine::session::{Gate, Mode, Result, Results, Session, Step}, net::navigation};
use std::time::Instant;

#[derive(Debug, PartialEq)]
pub struct Lookup {
    /// What to type.
    pub text: String,
    /// The request asked for nothing else.
    pub all: bool,
}

struct Word<'a> { said: &'a str, low: String, stop: bool }

/// Words that point at something, or describe what only the person or the screen can tell.
pub(super) const VAGUE: &[&str] = &["my", "your", "our", "his", "her", "their", "its", "it", "this", "that", "these", "those", "them", "one", "ones", "same", "other", "another", "similar", "else", "more", "again",
    "something", "anything", "everything", "someone", "whatever", "somewhere", "next", "previous", "last", "first", "second", "third", "all", "every", "each", "both", "me", "us", "i", "you", "we",
    "cheaper", "better", "selected", "highlighted", "page", "screen", "cart", "basket", "recommended", "usual", "not", "no"];
/// "Find out …", "find where …": to be answered, not typed.
const ASKED: &[&str] = &["out", "where", "when", "who", "how", "what", "why", "if", "whether", "way", "ways"];
/// Alone, these leave open what is wanted.
const OPEN: &[&str] = &["food", "lunch", "dinner", "breakfast", "snacks", "groceries", "stuff", "things", "items", "clothes", "gift", "music", "song", "songs", "video", "videos", "movie", "movies", "film", "show"];
const ARTICLES: &[&str] = &["a", "an", "some", "any", "the"];
/// Said about the price of what is found; no shop lists anything under these words.
const PRICED: &[&str] = &["cheapest", "costliest", "priciest", "affordable"];

/// How many words from here on name a site, or the browser it is to be opened in.
fn site(w: &[Word], at: usize) -> usize {
    let browser = |s: &str| crate::platform::is_browser(s) && s.split(' ').all(|w| crate::platform::is_browser(w) || matches!(w, "google" | "microsoft" | "mozilla" | "browser"));
    let from = at + usize::from(w.get(at).is_some_and(|w| w.low == "the"));
    let name = |n: usize| w.get(from..from + n).filter(|name| name[..n - 1].iter().all(|w| !w.stop)).map(|name| name.iter().map(|w| w.low.as_str()).collect::<Vec<_>>().join(" "));
    let Some(n) = (1..=3).rev().find(|&n| name(n).is_some_and(|s| navigation::known(&s).is_some() || browser(&s) || n == 1 && navigation::parse(&format!("open {s}")).is_some_and(|s| !s.inferred))) else { return 0 };
    let end = from + n;
    let kind = !w[end - 1].stop && w.get(end).is_some_and(|w| matches!(w.low.as_str(), "app" | "website" | "site"));
    end + usize::from(kind) - at
}

/// How many words from here on are a limit on the price: "under 300 rupees".
fn price(w: &[Word], at: usize) -> usize {
    let low = |i: usize| w.get(i).map_or("", |w| w.low.as_str());
    let number = |s: &str| s.chars().any(|c| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '₹' | '$' | '€' | '£' | 'k'));
    let money = |s: &str| matches!(s, "rs" | "inr" | "usd" | "eur" | "rupees" | "rupee" | "dollars" | "dollar" | "euros" | "euro" | "pounds" | "bucks" | "₹" | "$" | "€" | "£");
    let mut i = at + match (low(at), low(at + 1)) {
        ("under" | "below" | "within" | "upto" | "max" | "maximum" | "over" | "above" | "between", _) => 1,
        ("less" | "cheaper" | "more", "than") | ("up", "to") => 2,
        _ => return 0,
    };
    let mut seen = false;
    while i < w.len() && (number(low(i)) || money(low(i)) || seen && matches!(low(i), "and" | "to") && number(low(i + 1))) {
        seen |= number(low(i));
        i += 1;
        if w[i - 1].stop { break; }
    }
    if seen { i - at } else { 0 }
}

pub fn lookup(request: &str) -> Option<Lookup> {
    // Quotes, and what was added while it worked, are for the model.
    let request = trim_fillers(request);
    if request.contains(['"', '“', '”', '\n']) || guard::goes_on(request) { return None; }
    let w: Vec<Word> = request.split_whitespace().map(|t| (t.trim_matches([',', '.', ';', ':', '?', '!', '(', ')']), t.ends_with([',', '.', ';', ':', '?', '!'])))
        .filter(|(said, _)| !said.is_empty()).map(|(said, stop)| Word { said, low: said.to_lowercase(), stop }).collect();
    let low = |i: usize| w.get(i).map_or("", |w| w.low.as_str());
    let begins = usize::from(matches!(low(0), "now" | "then" | "and" | "also"));
    // "On YouTube, play …"
    let mut at = begins + if matches!(low(begins), "on" | "in" | "from") { match site(&w, begins + 1) { 0 => return None, n => 1 + n } } else { 0 };
    // Whether what follows is meant word for word, and whether several things are several searches.
    let (literal, apart, n) = match (low(at), low(at + 1)) {
        ("search", "for" | "up") | ("look", "up") => (true, false, 2),
        ("search", _) => (true, false, 1),
        ("look", "for") => (false, false, 2),
        ("shop", "for") => (false, true, 2),
        ("find" | "play" | "watch", _) => (false, false, 1),
        ("buy" | "order" | "add" | "put", _) => (false, true, 1),
        _ => return None,
    };
    let adds = matches!(low(at), "add" | "put");
    at += n;
    if !literal && low(at) == "me" { at += 1; }
    // "Search Amazon for …", "search on Amazon for …"
    if literal && n == 1 {
        let on = usize::from(matches!(low(at), "on" | "in"));
        let named = site(&w, at + on);
        if named > 0 {
            at += on + named;
            if low(at) == "for" { at += 1; } else if at < w.len() { return None; }
        }
    }
    let (mut text, mut all, mut placed): (Vec<&str>, bool, bool) = (vec![], literal, !adds);
    while at < w.len() {
        let named = if matches!(low(at), "on" | "in" | "from" | "at" | "using" | "via") { site(&w, at + 1) } else { 0 };
        let skipped = if named > 0 { 1 + named } else if literal { 0 } else { price(&w, at) };
        // "… to my cart" is where it goes, and the end of what it is.
        if adds && matches!(low(at), "to" | "in" | "into") && (1..5).any(|n| matches!(low(at + n), "cart" | "basket" | "bag")) { placed = true; break; }
        match low(at) {
            _ if skipped > 0 => at += skipped,
            "then" => { all = false; break; }
            "that" | "which" | "who" | "where" | "but" | "so" | "because" | "without" if !literal && !text.is_empty() => break,
            "and" if next(&w, at + 1, apart)? => {
                // "How to copy and paste it" is one question.
                if text.first().is_some_and(|t| ASKED.contains(&t.to_lowercase().as_str())) { return None; }
                all = false;
                break;
            }
            _ => { text.push(w[at].said); at += 1; }
        }
        if w[at - 1].stop && at < w.len() {
            // A comma goes on with the next thing to do, or lists more of what is wanted.
            if low(at) != "and" && low(at) != "then" && !next(&w, at, true)? { return None; }
            all = false;
            break;
        }
    }
    // "Add a task" and "put on some music" are about something else.
    if !placed { return None; }
    let mut words: Vec<String> = text.iter().map(|t| t.to_lowercase()).collect();
    // "The cheapest pen" is looked for as "pen"; "the red pen" is one that the person knows.
    let the = words.first()? == "the";
    let priced = words.iter().take(3).position(|w| PRICED.contains(&w.as_str()));
    if the && !literal && priced.is_none() && !matches!(words.get(1).map(String::as_str), Some("best" | "top" | "latest" | "newest" | "new")) { return None; }
    let drop = priced.map_or(usize::from(ARTICLES.contains(&words[0].as_str())), |i| i + 1);
    words.drain(..drop);
    let text = text[drop..].join(" ");
    let counted = words.first()?.chars().next()?.is_ascii_digit() || matches!(words[0].as_str(), "two" | "three" | "four" | "five" | "six" | "ten" | "few" | "couple" | "dozen");
    let open = counted || ASKED.contains(&words[0].as_str()) || words.len() == 1 && OPEN.contains(&words[0].as_str());
    if words.len() > 8 || !literal && open || words.iter().any(|w| VAGUE.contains(&w.as_str())) { return None; }
    Some(Lookup { text, all })
}

/// Does something else to do start here? None when it could be read either way: "copy and
/// paste", "stop and shop".
fn next(w: &[Word], at: usize, apart: bool) -> Option<bool> {
    let low = |i: usize| w.get(i).map_or("", |w| w.low.as_str());
    if matches!(low(at), "then" | "also") { return Some(true); }
    let does = guard::DO.contains(&low(at)) || LOOK.contains(&low(at)) || matches!(low(at), "tell" | "let" | "give" | "use" | "try" | "pay");
    let object = matches!(low(at + 1), "the" | "a" | "an" | "my" | "it" | "one" | "them" | "me" | "some" | "two" | "this" | "that" | "those" | "these" | "first" | "all" | "every" | "any" | "whatever" | "cheapest" | "best")
        || matches!((low(at), low(at + 1)), ("add" | "go" | "send" | "save", "to") | ("look" | "search", "for") | ("sort" | "filter", "by") | ("turn", "on" | "off"));
    if does { return object.then_some(true); }
    // "A pen and a pencil", "buy salt and pepper": two things to look for, or one?
    if apart || ARTICLES.contains(&low(at)) || VAGUE.contains(&low(at)) { return None; }
    Some(false)
}

/// Is the page in front the site that is meant? This request or one just before it named it.
fn there(session: &Session) -> bool {
    session.arrived || session.history.still_there(session)
}

/// What to look up, unless it was heard in two ways: then the model settles which.
fn agreed(session: &Session, request: &str) -> Option<Lookup> {
    let found = lookup(request)?;
    let same = |heard: &String| lookup(&split(heard, true, &*session).rest).is_none_or(|other| other.text.eq_ignore_ascii_case(&found.text));
    session.hearings.iter().all(same).then_some(found)
}

/// Where the results of this request are on that site, when an earlier search there has shown how
/// it writes their address. Then its front page needs no loading.
pub fn straight(session: &Session, host: &str, request: &str) -> Option<Results> {
    let Lookup { text, all } = agreed(session, request)?;
    let own = navigation::nearest(host);
    let host = if navigation::spelled_out(&session.user_request, host) { host } else { &own };
    session.memory.results(host, &text).map(|url| Results { url, text, all })
}

/// Are these the results for that text? The page says so itself, in its search field or its title,
/// and lists some. Waits for them, but not for long, and not when all of the page is there and
/// holds still. Whether it says so, and whether it lists them.
fn came(session: &mut Session, text: &str, gate: &dyn Gate) -> Result<(bool, bool)> {
    let (begun, mut still) = (Instant::now(), Instant::now());
    loop {
        let found = (session.names(text), session.lists(text) > 2);
        let over = begun.elapsed().as_millis() > 2500 || !session.is_loading() && still.elapsed().as_millis() > 900;
        if found == (true, true) || over { return Ok(found); }
        gate.sleep(std::time::Duration::from_millis(60))?;
        if session.catch_up(false, gate)?.moved { still = Instant::now(); }
    }
}

/// Look up what the request asks for, when that is certain, before any model is there. The
/// outcome when it was all there was to do. Otherwise the model goes on: from the results, with
/// `ahead` set, or from the start when it did not work.
pub fn run(session: &mut Session, gate: &dyn Gate, localized: Option<&str>) -> Result<Option<Outcome>> {
    let started = Instant::now();
    if session.mode != Mode::Run { return Ok(None); }
    let request = localized.unwrap_or(&session.user_request);
    if !session.arrived {
        // Not opened by this request, so nobody has looked at the window yet.
        if lookup(request).is_none() || session.observe(None, gate).is_err() { gate.check()?; return Ok(None); }
    }
    let found = if let Some(request) = localized {
        lookup(request).filter(|found| session.hearings.iter().all(|h| {
            let other = super::words::normalize(h);
            lookup(other.as_deref().unwrap_or(h)).is_some_and(|q| q.text.eq_ignore_ascii_case(&found.text))
        }))
    } else { agreed(session, &session.user_request) };
    let Some(Lookup { text, all }) = found.filter(|_| there(session)) else { return Ok(None) };
    if session.retry_page(gate)? { return Ok(None); }
    // The search field may lie under a question about cookies.
    if session.clear_way(gate)?.is_some() { super::trace(started, "a notice sent away without a model"); }
    // The results themselves, where their address is known: opened just now, in the tab that was
    // opened while the person was still speaking, or because the search field is out of view.
    let boxed = session.search_box().is_some();
    let here = |s: &Session| navigation::normalize_url(&format!("https://{}", s.address()?.split("://").last()?)).ok().and_then(|at| straight(s, &at.host, &s.user_request));
    let to = session.results.take().or_else(|| if boxed { None } else { here(session) });
    if let Some(to) = to.filter(|to| session.at_results.is_none() && (!boxed || session.ours(&to.url))) { session.to_results(to, gate)?; }
    if let Some(Results { url, .. }) = session.at_results.take() {
        let (named, lists) = came(session, &text, gate)?;
        super::trace(started, if named { "results opened by their address" } else { "no results at that address" });
        if let Ok(site) = navigation::normalize_url(&url) { session.memory.results_came(&site.host, named); }
        if named { return finish(session, text, all && lists, 1, gate, started); }
    }
    let mut at = session.back_to_search(gate)?;
    // One that is only drawn opens the real one.
    if let Some((id, true)) = at {
        let _ = session.run(&Step::Click { id, expect: None }, gate);
        gate.check()?;
        session.catch_up(session.on_the_way(), gate)?;
        at = session.search_box().filter(|(_, drawn)| !drawn);
    }
    let Some((id, _)) = at else { return Ok(None) };
    for step in [Step::Fill { id, text: text.clone() }, Step::Key { keys: "enter".into() }] {
        let result = session.run(&step, gate);
        super::trace(started, &format!("{} step returned", super::kind(&step)));
        match result {
            // Return tells nothing by itself; the page that comes does.
            Ok(v) if v["verified"] == true || matches!(step, Step::Key { .. }) => {}
            Err(e) if super::over(&e) => return Err(e),
            _ => { gate.check()?; return Ok(None); }
        }
    }
    let came = !session.catch_up(true, gate)?.missing;
    // Results name what was looked for.
    let done = all && came && session.lists(&text) > 2;
    finish(session, text, done, 2, gate, started)
}

fn finish(session: &mut Session, text: String, done: bool, steps: usize, gate: &dyn Gate, started: Instant) -> Result<Option<Outcome>> {
    // Sites send the head of the page first. The rest is about what comes below it.
    if !done { session.fill(gate)?; }
    super::trace(started, &format!("looked up without a model: {}", if done { "all of it" } else { "the rest follows" }));
    if !done {
        session.ahead = Some(Ahead { done: format!("searched for {text:?} here"), shows: "what came", step: format!("Search for {text:?}"), steps, useful: 1, typed: true });
        return Ok(None);
    }
    let message = super::summary(&format!("Here is what came up for “{}” 🔎", super::clip(&text, 80)), steps, 0, super::since(session, started));
    session.finish(&message);
    Ok(Some(Outcome { message, ok: true }))
}

/// Where prices are to be compared, the model starts at the best one of the whole page, or else at
/// the results: shops put adverts before them. On a page that has just come (`fresh`) more of
/// them may still be on their way. True when it scrolled.
pub fn down_to_results(session: &mut Session, fresh: bool, gate: &dyn Gate) -> Result<bool> {
    let (own, before) = (session.user_request.clone(), session.rows());
    if !crate::engine::session::compares(&own) { return Ok(false); }
    if fresh { session.fill(gate)?; }
    if session.best_of_page(&own, gate)? {
        // The rest has come meanwhile.
        if fresh && session.is_loading() { session.best_of_page(&own, gate)?; }
        return Ok(session.rows() != before);
    }
    let mut turned = false;
    for _ in 0..3 {
        if !session.ranked(&own).is_some_and(|r| r.below()) { break; }
        let down = session.run(&Step::Scroll { id: None, down: true, pages: 1 }, gate);
        gate.check()?;
        turned = true;
        if !down.is_ok_and(|v| v["verified"] == true) { break; }
        if fresh { session.fill(gate)?; }
    }
    Ok(turned)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_to_type_is_plain() {
        for (said, text, all) in [
            ("search amazon for a blue pen and add the cheapest one to my cart", "blue pen", false), ("search for a steel water bottle", "steel water bottle", true), ("Now search for a red pen", "red pen", true), ("Search on YouTube for cat videos", "cat videos", true),
            ("search for a blue pen under 100 rupees on amazon", "blue pen under 100 rupees", true), ("search for salt and pepper", "salt and pepper", true), ("Okay, search for iPhone 15 Pro please", "iPhone 15 Pro", true),
            ("search how to tie a tie on youtube", "how to tie a tie", true), ("find a blue pen on amazon under ₹100 and add it to my cart", "blue pen", false), ("find me the cheapest blue pen", "blue pen", false),
            ("find the best wireless earbuds between 1000 and 2000 rupees", "best wireless earbuds", false), ("play tum hi ho on youtube", "tum hi ho", false), ("On YouTube, play some relaxing piano music", "relaxing piano music", false),
            ("order a biryani from swiggy under 300", "biryani", false), ("order biryani", "biryani", false), ("play tum hi ho on youtube in google chrome", "tum hi ho", false), ("add a veg sandwich under 300 to my cart", "veg sandwich", false), ("buy a usb c cable that is longer than two metres", "usb c cable", false),
            ("search for running shoes, then open the first one", "running shoes", false), ("search for running shoes, open the first one", "running shoes", false), ("look up alan turing on wikipedia and read the summary", "alan turing", false),
            ("search for rock and roll", "rock and roll", true), ("add bread to my bigbasket cart", "bread", false), ("search for usb hubs and sort by price", "usb hubs", false), ("search google maps for petrol pumps", "petrol pumps", true),
        ] {
            assert_eq!(lookup(said), Some(Lookup { text: text.into(), all }), "{said}");
        }
    }
    #[test]
    fn what_has_to_be_judged_is_left_to_the_model() {
        for said in ["find the next episode", "find my order from last week", "play the next song", "search for it", "find another one", "add the cheapest one to my cart", "play something relaxing", "buy the red one",
            "find out when it opens", "find where I can change my address", "buy milk, eggs and bread", "buy salt and pepper", "find a pen and a pencil", "find a way to cook rice", "put on some music", "order lunch from swiggy", "play music", "add a task called milk", "search for pen and book", "search for stop and shop", "search for how to copy and paste", "search for how to cut a tie and wear it", "search for wash and go", "order two biryanis", "order 2 pizzas",
            "play a game of chess with the easiest bot", "start playing with a bot", "search for \"blue pen\"", "check my gmail", "open cart", "message mum", "search amazon", "search", "find a pen\nThen the person said: a red one", ""] {
            assert_eq!(lookup(said), None, "{said}");
        }
    }
}
