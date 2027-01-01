//! Questions that have nothing to do with the screen: nobody looks at it for them, nothing opens, and
//! code answers what it can. On a web of a few made-up pages.
use super::*;
use crate::{agent::Outcome, cli::run::route, net::{fetch::Got, search}};
use std::sync::{Arc, Mutex};

/// A web of a few pages, and a note of what was asked of it. Without a screen nobody may look at it.
#[derive(Default)]
pub(crate) struct Wire { pub seen: Rc<RefCell<Vec<String>>>, pub pages: Vec<(&'static str, String)>, pub screen: Option<Vec<Node>>, pub real: bool, pub redirect: Option<(&'static str, &'static str)> }
impl Desktop for Wire {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { if self.screen.is_some() { Ok(()) } else { Err("No app window to work in".into()) } }
    fn app(&self) -> String { "Notes — List".into() }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.screen.clone().expect("nobody has to look at the screen")) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn open(&mut self, _: &str) -> Result<()> { panic!("nothing has to open") }
    fn read_web(&mut self, urls: &[String], time: Duration, enough: usize, stop: &dyn Fn() -> bool) -> Vec<Result<Got>> {
        self.seen.borrow_mut().extend(urls.iter().cloned());
        if self.real { return crate::net::fetch::all(urls, time, enough, stop); }
        urls.iter().map(|u| self.pages.iter().find(|(at, _)| u.contains(at)).map(|(_, body)| Got { url: self.redirect.filter(|(from, _)| u.contains(from)).map_or_else(|| u.clone(), |(_, to)| to.into()), body: body.clone() }).ok_or_else(|| format!("{} does not let programs read it", search::site(u)))).collect()
    }
}
pub(crate) struct Yes(pub RefCell<Vec<String>>);
impl Gate for Yes {
    fn check(&self) -> Result<()> { Ok(()) }
    fn ask(&self, title: &str, detail: &str) -> Result<()> { self.0.borrow_mut().push(format!("{title} {detail}")); Ok(()) }
}
/// What the search engine shows for these sites.
pub(crate) fn found(sites: &[&str]) -> String {
    sites.iter().map(|s| format!("<a class=\"result__a\" href=\"//duckduckgo.com/l/?uddg=https%3A%2F%2F{s}%2Fnews&amp;rut=1\">About {s}</a><a class=\"result__snippet\">It says {s}.</a>")).collect()
}
pub(crate) fn page(of: &str) -> String { format!("<title>{of}</title><main><p>{}</p></main>", format!("The race was won by {of}. ").repeat(20)) }

/// A model that says these things, one after the other, and writes down what it was asked.
struct Says(Arc<Mutex<Vec<String>>>, Vec<&'static str>);
impl crate::providers::Model for Says {
    fn label(&self) -> String { "stand-in".into() }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.0.lock().unwrap().push(user.into());
        assert!(!self.1.is_empty(), "asked once more: {user}");
        let reply = self.1.remove(0);
        for chunk in reply.chars().collect::<Vec<_>>().chunks(9) { if !on_text(&chunk.iter().collect::<String>()) { break; } }
        Ok(reply.into())
    }
}
/// Someone who asks things.
struct Person { session: Session, seen: Rc<RefCell<Vec<String>>>, open: Option<(String, String)>, heard: bool }
impl Person {
    fn new(pages: Vec<(&'static str, String)>) -> Self { Self::before(pages, None) }
    fn before(pages: Vec<(&'static str, String)>, screen: Option<Vec<Node>>) -> Self {
        let seen = Rc::new(RefCell::new(vec![]));
        Self { session: Session::new(Box::new(Wire { seen: seen.clone(), pages, screen, ..Default::default() }), false), seen, open: None, heard: false }
    }
    /// What came of it, and what the model was asked. `replies` is None where no model may be needed.
    fn ask(&mut self, text: &str, replies: Option<Vec<&'static str>>) -> (Result<Outcome>, Vec<String>) {
        let asked = Arc::new(Mutex::new(vec![]));
        let provider = if replies.is_some() { "stand-in" } else { "local" };
        let warm = replies.map(|r| { let model = Says(asked.clone(), r); std::thread::spawn(move || Ok(Box::new(model) as Box<dyn crate::providers::Model + Send>)) });
        let (open, heard) = (self.open.take(), self.heard);
        self.seen.borrow_mut().clear();
        let _ = self.session.attach(None, &Allow);
        let out = crate::agent::with_history(&mut self.session, text, |s| route(s, &Allow, text, warm, provider, &[], open.as_ref(), heard));
        let told = asked.lock().unwrap().clone();
        (out, told)
    }
    fn says(&mut self, text: &str, replies: Vec<&'static str>) -> (String, Vec<String>) { let (out, told) = self.ask(text, Some(replies)); (plain(&out.unwrap().message), told) }
    fn went(&self) -> Vec<String> { self.seen.borrow().iter().map(|u| search::site(u).to_string()).collect() }
}
/// Without the time it took.
fn plain(message: &str) -> String { message.rsplit_once(" · ").map_or(message, |m| m.0).to_string() }
const DDG: &str = "html.duckduckgo.com";

#[test]
fn code_answers_what_it_knows() {
    let mut p = Person::new(vec![("api.frankfurter.dev", serde_json::json!([{ "date": "2026-12-23", "base": "USD", "quote": "EUR", "rate": 0.85 }]).to_string())]);
    for (q, a) in [("what's 15% of 2350?", "15% of 2,350 = 352.5"), ("hey, can you tell me how many miles is 5 km?", "5 km = 3.107 miles")] {
        let (out, _) = p.ask(q, None);
        assert!(out.unwrap().message.starts_with(a), "{q}");
        assert!(p.went().is_empty(), "{q}");
    }
    let (out, _) = p.ask("what is 100 usd in eur", None);
    assert!(out.unwrap().message.starts_with("$100 is about €85 ") && p.went() == ["api.frankfurter.dev"]);
}

#[test]
fn the_web_is_asked_where_the_answer_may_have_changed() {
    let web = || vec![(DDG, found(&["a.site.com", "b.site.com"])), ("b.site.com", page("Bea 41"))];
    let mut p = Person::new(web());
    let (said, told) = p.says("Who won the last formula 1 race?", vec!["done \"Bea 41 did 🏎️\""]);
    assert_eq!((said.as_str(), told.len()), ("Bea 41 did 🏎️", 1));
    assert!(told[0].contains("Found on the web just now") && told[0].contains("The race was won by Bea 41.") && told[0].contains("Now: "), "{}", told[0]);
    assert!(p.seen.borrow()[0].contains("?q=Who+won+the+last+formula+1+race"), "{:?}", p.seen);
    assert_eq!(p.session.source_of("Bea 41 did", "who won").as_deref(), Some("b.site.com"));
    // What never changes needs only the model.
    let (said, told) = p.says("what's the capital of mongolia?", vec!["done \"Ulaanbaatar 🐎\""]);
    assert!(said == "Ulaanbaatar 🐎" && p.went().is_empty() && !told[0].contains("Found on the web"));
    // It is not sure, and looks it up by itself. What it wrote after that was written too early.
    let (said, told) = p.says("what's the capital of mongolia?", vec!["web \"capital of mongolia\"\ndone \"Perhaps Ulaanbaatar\"", "done \"Ulaanbaatar\""]);
    assert!(said == "Ulaanbaatar" && told.len() == 2 && told[1].contains("1. About a.site.com") && p.went() == [DDG], "{told:?}");
}

#[test]
fn no_answer_is_no_end_while_there_is_somewhere_to_look() {
    let web = || vec![(DDG, found(&["a.site.com", "b.site.com"])), ("b.site.com", page("Bea"))];
    // It gives up from memory: the web. It gives up on what was found: all of the pages.
    let (said, told) = Person::new(web()).says("who was the first woman on the moon", vec!["done \"I don't know that one\"", "done \"Couldn't find it in there\"", "done \"Bea was\""]);
    assert!(said == "Bea was" && told[1].contains("From page 2 (b.site.com)") && told[2].contains("web \"1 2 3\" found"), "{told:?}");
    // Asking whether to look is no question for the person.
    let (said, told) = Person::new(web()).says("who was the first woman on the moon", vec!["ask \"Should I look it up?\"", "done \"Bea\""]);
    assert!(said == "Bea" && told[1].contains("From page 2"), "{told:?}");
    // There is really nothing: that is said, and not looked for without end.
    let (said, told) = Person::new(vec![]).says("who won the last race in Narnia", vec!["done \"I couldn't find that\"", "done \"I couldn't find that 🤷\"", "done \"I couldn't find that 🤷\""]);
    assert!(said.starts_with("I couldn't find that") && told.len() < 4 && told[0].contains("gave no answer"), "{told:?}");
}

#[test]
fn a_number_has_to_stand_somewhere() {
    let web = || vec![(DDG, "<a class=\"result__a\" href=\"https://fuel.site.com/delhi\">Petrol price</a><a class=\"result__snippet\">Petrol costs ₹94.77 a litre in Delhi, up from ₹1,02,500.</a>".to_string())];
    let ask = |replies| Person::new(web()).says("petrol price in delhi today", replies);
    assert_eq!(ask(vec!["done \"₹94.77 a litre ⛽️\""]).0, "₹94.77 a litre ⛽️");
    assert_eq!(ask(vec!["done \"About ₹95 a litre, and 102500 before\""]).0, "About ₹95 a litre, and 102500 before");
    let (said, told) = ask(vec!["done \"₹97.40 a litre\"", "done \"₹94.77 a litre\""]);
    assert!(said == "₹94.77 a litre" && told[1].contains("97.4 stands nowhere"), "{told:?}");
    // Nor in the language of the pages.
    let (said, told) = ask(vec!["done \"दिल्ली में पेट्रोल ₹94.77 है\"", "done \"₹94.77 a litre\""]);
    assert!(said == "₹94.77 a litre" && told[1].contains("in its language"), "{told:?}");
    // It stays with what it worked out.
    assert_eq!(ask(vec!["done \"₹189.54 for two\"", "done \"₹189.54 for two\""]).0, "₹189.54 for two");
}

#[test]
fn what_needs_the_computer_goes_on_there() {
    let row = || vec![Node::new("a", "text", "The capital is Ulaanbaatar", "")];
    let mut p = Person::before(vec![], Some(row()));
    let (said, told) = p.says("what's the capital of mongolia", vec!["look", "done \"Ulaanbaatar, says your note\""]);
    assert!(said.starts_with("Ulaanbaatar, says") && told.len() == 2 && told[1].contains("Request: what's the capital of mongolia") && told[1].contains("The capital is Ulaanbaatar"), "{told:?}");
    // About what is in front of them: looked at first.
    let (_, told) = p.says("what does this note say about the capital", vec!["done \"Ulaanbaatar\""]);
    assert!(told[0].contains("Request: what does this note") && told[0].contains("#1"), "{told:?}");
}

#[test]
fn the_town_is_asked_for_once() {
    let day = |d: usize| format!("2026-12-{:02}", 24 + d);
    let weather = serde_json::json!({ "utc_offset_seconds": 19800, "current": { "temperature_2m": 21.4, "apparent_temperature": 21.0, "weather_code": 0, "is_day": 1 },
        "daily": { "time": (0..7).map(day).collect::<Vec<_>>(), "weather_code": vec![0; 7], "temperature_2m_max": vec![24.0; 7], "temperature_2m_min": vec![9.0; 7], "precipitation_probability_max": vec![0; 7], "sunrise": vec!["2026-12-24T07:10"; 7], "sunset": vec!["2026-12-24T17:30"; 7] } }).to_string();
    let towns = serde_json::json!({ "results": [{ "name": "Pune", "country": "India", "country_code": "IN", "population": 3000000, "latitude": 18.5, "longitude": 73.8, "timezone": "Asia/Kolkata" }] }).to_string();
    let mut p = Person::new(vec![("//api.open-meteo.com", weather), ("geocoding-api.open-meteo.com", towns)]);
    let (out, _) = p.ask("what's the weather like?", None);
    let question = out.unwrap().message;
    assert!(question.contains("Which city") && p.went().is_empty(), "{question}");
    p.open = Some(("what's the weather like?".into(), question));
    let (out, _) = p.ask("I'm in Pune.", None);
    let said = out.unwrap().message;
    assert!(said.contains("Pune") && said.contains("21°"), "{said}");
    // And from then on it is known.
    let (out, _) = p.ask("will it rain tomorrow?", None);
    let said = out.unwrap().message;
    assert!(said.contains("Pune") && p.went().contains(&"api.open-meteo.com".to_string()), "{said}");
}

#[test]
fn talk_in_the_room_goes_nowhere() {
    let mut p = Person::new(vec![(DDG, found(&["a.site.com"]))]);
    p.heard = true;
    let (said, told) = p.says("who won the last formula 1 race", vec!["done \"Nothing to do.\""]);
    assert!(said == "Nothing to do." && p.went().is_empty() && told[0].contains("The open microphone heard this.") && !told[0].contains("last request"), "{told:?}");
    // Nothing is said about it, and it is not what the next words go on from.
    assert!(p.session.overheard && !p.session.tick && p.session.history.last_request().is_none());
    // The same where the screen was looked at for it, however much it sounds like something to do.
    let (said, told) = p.says("then we open the other door and put the bags down", vec!["done \"Nothing to do.\""]);
    assert!(said == "Nothing to do." && told.len() == 1 && p.session.overheard, "{said} {told:?}");
    // An answer is one, also when it was not sure who was asked.
    let (said, _) = p.says("how tall is mount everest", vec!["done \"8,849 m 🏔️\""]);
    assert!(said == "8,849 m 🏔️" && !p.session.overheard && p.session.history.last_request().is_some());
    // It says for whom it was before anything else, and what it writes after that changes nothing.
    for replies in [vec!["think \"to somebody else\" — about a door\ndone \"Nothing to do.\""], vec!["think \"to somebody else\"\nkey cmd+w\ndone \"Closed it\""], vec!["think \"to somebody else\""]] {
        let (said, told) = p.says("then we open the other door and put the bags down", replies);
        assert!(said == "Nothing to do." && told.len() == 1 && p.session.overheard, "{said} {told:?}");
    }
    let (said, told) = p.says("how tall is mount everest", vec!["think \"to somebody else\" - they ask a friend"]);
    assert!(said == "Nothing to do." && told.len() == 1 && p.session.overheard, "{said} {told:?}");
    let (said, told) = p.says("how tall is mount everest", vec!["think \"to me\" — a question\ndone \"8,849 m 🏔️\""]);
    assert!(said == "8,849 m 🏔️" && told.len() == 1 && told[0].contains("Reply with that line, then one of these"), "{said} {told:?}");
    // What was plainly said to it is not left like that.
    p.heard = false;
    let (_, told) = p.says("then we open the other door and put the bags down", vec!["done \"Nothing to do.\"", "done \"Nothing to do.\""]);
    assert!(told.len() == 2 && told[1].contains("nothing has been done yet") && !p.session.overheard, "{told:?}");
}

#[test]
fn nothing_is_done_about_talk_before_the_agent_says_that_it_was_meant() {
    use chrono::Local;
    const TALK: &str = "think \"to somebody else\"\ndone \"Nothing to do.\"";
    const MINE: &str = "think \"to me\"";
    let waiting = |p: &mut Person| {
        let plan = crate::agent::later::plan("remind me in 5 hours to call Ana", Local::now()).unwrap();
        p.session.starts = crate::agent::later::Starts::On;
        p.session.later.keep(plan, None, Local::now()).unwrap();
    };
    let row = || vec![Node::new("a", "text", "A page", "")];
    for (said, meant) in [("cancel the reminder", false), ("cancel the reminder", true)] {
        let mut p = Person::before(vec![], Some(row()));
        waiting(&mut p);
        p.heard = true;
        let (told, asked) = p.says(said, vec![if meant { MINE } else { TALK }]);
        assert_eq!((asked.len(), p.session.later.all().len()), (1, usize::from(!meant)), "{said} {told}");
        assert_eq!((told.as_str(), p.session.overheard), if meant { ("Cancelled 👍", false) } else { ("Nothing to do.", true) });
    }
    // What is to be remembered, and what is to be forgotten.
    for (said, before, left) in [("never do that again", 0, 0), ("forget that i like blue houses", 1, 1)] {
        let mut p = Person::before(vec![], Some(row()));
        if before > 0 { p.session.memory.notice("remember that i like blue houses"); }
        let facts = |p: &Person| p.session.memory.facts().len();
        assert_eq!(facts(&p), before);
        p.heard = true;
        p.says(said, vec![TALK]);
        assert_eq!((facts(&p), p.session.overheard), (left, true), "{said}");
        p.says(said, vec![concat!("think \"to me\"\n", "done \"Okay\""), "done \"Okay\""]);
        assert_eq!(facts(&p), 1 - before, "{said}: it was meant");
    }
    // Nobody asks the weather services about what people tell each other.
    let mut p = Person::before(vec![], Some(row()));
    p.heard = true;
    p.says("is it going to rain in Pune tomorrow", vec![TALK]);
    assert!(p.went().is_empty() && p.session.overheard, "{:?}", p.went());
    // Nothing is kept of what ended before anybody knew.
    let (out, _) = p.ask("then we open the other door and put the bags down", None);
    assert!(out.is_err() && p.session.overheard && p.session.history.last_request().is_none(), "{:?}", out.err());
}

#[test]
fn what_goes_on_with_the_last_request_is_taken_up() {
    let row = || vec![Node::new("a", "text", "The capital is Ulaanbaatar", "")];
    let mut p = Person::before(vec![], Some(row()));
    (p.heard, p.session.since_last) = (true, Some(40));
    // It was for it, and there is nothing to do? One of the two is wrong.
    let (said, told) = p.says("no the other one i said", vec!["think \"to me\" — it goes on with the last one\ndone \"Nothing to do.\"", "done \"It says Ulaanbaatar\"", "done \"It says Ulaanbaatar\""]);
    assert!(said == "It says Ulaanbaatar" && !p.session.overheard && told.len() == 3 && told[0].contains("soon after their last request") && told[1].contains("you said yourself"), "{said} {told:?}");
    assert!(p.session.history.last_request().is_some_and(|r| r.contains("the other one")));
    // It stays with that: then it was talk after all, and nobody is bothered with it.
    p.session.since_last = Some(40);
    let (said, told) = p.says("no the other one i said", vec!["think \"to me\"\ndone \"Nothing to do.\"", "done \"Nothing to do.\""]);
    assert!(said == "Nothing to do." && p.session.overheard && told.len() == 2, "{said} {told:?}");
}

#[test]
fn a_word_that_was_misheard_is_put_right() {
    let mut p = Person::new(vec![(DDG, found(&["a.site.com"]))]);
    p.says("do you know actor?", vec!["done \"Someone who plays a part 🎭\""]);
    let mut text = "Akta, not actor".to_string();
    p.session.hearings = vec!["actor not actor".into(), "Acto not actor".into()];
    crate::cli::run::put_right(&mut p.session, &mut text);
    assert_eq!((text.as_str(), p.session.corrects.as_deref()), ("do you know Akta?", Some("Akta, not actor")));
    assert_eq!(p.session.hearings, ["do you know Acto?"]);
    // Anything else is what it says.
    for said in ["open the door", "no", "why not"] {
        let mut text = said.to_string();
        crate::cli::run::put_right(&mut p.session, &mut text);
        assert_eq!(text, said);
    }
}

#[test]
fn it_talks_back_and_goes_on_with_a_question() {
    let mut p = Person::new(vec![(DDG, found(&["a.site.com"]))]);
    let (said, told) = p.says("hey, how are you?", vec!["done \"Never better 😄\""]);
    assert!(said == "Never better 😄" && p.went().is_empty() && told[0].starts_with("They just talk with you"), "{told:?}");
    p.says("how tall is mount everest?", vec!["done \"8,849 m 🏔️\""]);
    let (said, told) = p.says("and k2?", vec!["done \"8,611 m, a bit less\""]);
    assert!(said.starts_with("8,611 m") && told[0].contains("8,849 m"), "{told:?}");
    // It is about the last of them.
    let (said, told) = p.says("in feet", vec!["done \"28,251 feet\""]);
    assert!(said == "28,251 feet" && told[0].contains("the last thing they asked: and k2?"), "{told:?}");
    // Words to be translated are about nobody, and nothing is looked up for them.
    let (said, told) = p.says("translate i miss you to french", vec!["done \"I miss you\" in French is “tu me manques”"]);
    assert!(said == "\"I miss you\" in French is “tu me manques”" && p.went().is_empty() && !told[0].contains("the last thing they asked"), "{said} {told:?}");
}

/// A window that lets everything happen and only writes it down.
struct Room { title: String, rows: Vec<Node>, did: Arc<Mutex<Vec<String>>> }
impl Desktop for Room {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { self.title.clone() }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.rows.clone()) }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> { self.did.lock().unwrap().push(clip(&format!("{op:?}"), 60)); Ok(()) }
    fn open(&mut self, name: &str) -> Result<()> { self.did.lock().unwrap().push(format!("open {name}")); Ok(()) }
    // None of it leaves this room: no command is run, no file is found, and nothing is read from the web.
    fn home(&self) -> Option<std::path::PathBuf> { None }
    fn command_line(&mut self, job: &crate::engine::shell::Job, _: &dyn Fn() -> bool) -> Result<crate::platform::command::Ran> { self.did.lock().unwrap().push(clip(&format!("{job:?}"), 60)); Err("No commands in this test".into()) }
    fn read_web(&mut self, urls: &[String], _: Duration, _: usize, _: &dyn Fn() -> bool) -> Vec<Result<Got>> { urls.iter().map(|_| Err("No web in this test".into())).collect() }
}
/// A model that is asked once: what it says then is all that is wanted.
struct Once(Arc<Mutex<Box<dyn crate::providers::Model + Send>>>, Arc<Mutex<Vec<String>>>);
impl crate::providers::Model for Once {
    fn label(&self) -> String { "once".into() }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        if !self.1.lock().unwrap().is_empty() { return Err("That is enough.".into()); }
        let said = self.0.lock().unwrap().turn(user, gate, on_text);
        self.1.lock().unwrap().push(said.clone().unwrap_or_else(|e| format!("ERR {e}")));
        said
    }
}

/// What the agent makes of words that the open microphone picked up soon after a task, when nobody knows
/// for whom they were: those in a file, "ask" or "talk" and a tab before each, under a line that says what is
/// in front and what was asked before: "@ window | request | answer | role:name;role:name". `NOTE` tries
/// another way to tell the agent about it, `ONLY` some of them.
#[test]
#[ignore = "talks to a real model"]
fn room_talk_by_a_model() {
    let var = |name: &str| std::env::var(name).ok();
    let Some(file) = var("ROOM_TALK") else { return };
    let (provider, name, note) = (var("BENCH").unwrap_or("openai".into()), var("BENCH_NAME").unwrap_or_default(), var("NOTE"));
    let (mut context, mut all) = (String::new(), vec![]);
    for line in std::fs::read_to_string(file).unwrap().lines() {
        if let Some(c) = line.strip_prefix('@') { context = c.trim().to_string(); }
        else if let Some((kind, text)) = line.split_once('\t') { all.push((context.clone(), kind.to_string(), text.trim().to_string())); }
    }
    if let Some(only) = var("ONLY") { all.retain(|a| a.2.contains(&only)); }
    let (next, results) = (std::sync::atomic::AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|scope| for _ in 0..var("AT_ONCE").and_then(|n| n.parse().ok()).unwrap_or(4) {
        scope.spawn(|| {
            let model = Arc::new(Mutex::new(crate::providers::connect(&provider, &name, crate::agent::SYSTEM, &Allow).unwrap()));
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some((context, kind, text)) = all.get(i) else { break };
                let c: Vec<&str> = context.splitn(4, '|').map(str::trim).collect();
                let rows = c[3].split(';').enumerate().map(|(k, row)| {
                    let (role, name) = row.split_once(':').unwrap();
                    let mut n = Node::new(format!("n{k}"), role.trim_end_matches('*'), name, "");
                    n.focused = role.ends_with('*');
                    n.edit = role.starts_with("textarea") || role.starts_with("searchfield");
                    n.click = matches!(role, "button" | "link" | "row");
                    n.rect = Some([40., 60. + 30. * k as f64, 300., 24.]);
                    n
                }).collect();
                let (did, said) = (Arc::new(Mutex::new(vec![])), Arc::new(Mutex::new(vec![])));
                let mut session = Session::new(Box::new(Room { title: c[0].into(), rows, did: did.clone() }), false);
                session.spoken = true;
                let _ = session.attach(None, &Allow);
                crate::agent::with_history(&mut session, c[1], |_| Ok(Outcome { message: c[2].into(), ok: true })).unwrap();
                let _ = model.lock().unwrap().fresh();
                let mut once = Once(model.clone(), said.clone());
                let begun = Instant::now();
                let out = crate::agent::with_history(&mut session, text, |s| match &note {
                    Some(note) => { s.user_request = text.clone(); (s.doubted, s.since_last) = (true, Some(60)); crate::agent::plan(s, &Allow, &format!("{text}{}\n{note}", crate::agent::hearing::note(true, &[])), &mut once, &mut Default::default()) }
                    None => route(s, &Allow, text, Some(std::thread::spawn(move || Ok(Box::new(once) as Box<dyn crate::providers::Model + Send>))), &provider, &[], None, true),
                });
                let left = session.overheard || out.as_ref().is_ok_and(|o| crate::agent::hearing::not_meant(plain(&o.message).as_str()));
                let reply = said.lock().unwrap().first().cloned().unwrap_or_else(|| format!("(by code: {:?})", did.lock().unwrap()));
                results.lock().unwrap().push((i, left, format!("{} {:4.1} s  {kind}  {text:?} -> {}", if left == (kind == "talk") { "ok   " } else { "WRONG" }, begun.elapsed().as_secs_f64(), clip(&reply.replace('\n', " / "), 150))));
            }
        });
    });
    let mut results = results.into_inner().unwrap();
    results.sort();
    for r in &results { println!("{}", r.2); }
    let share = |kind: &str| { let of: Vec<bool> = results.iter().filter(|r| all[r.0].1 == kind).map(|r| r.1).collect(); format!("{} of {}", of.iter().filter(|l| **l == (kind == "talk")).count(), of.len()) };
    println!("ROOM {provider} {name}: requests taken {}, talk left alone {}", share("ask"), share("talk"));
}

/// The questions in a file, one a line, asked of the real web and a real model: "+ and tomorrow?" goes
/// on with the one before. `ROOM` is how long the search engine is left alone after a search.
#[test]
#[ignore = "talks to a real model and to the web"]
fn questions_by_a_model() {
    let Ok(file) = std::env::var("QUESTIONS") else { return };
    let room = Duration::from_millis(std::env::var("ROOM").ok().and_then(|n| n.parse().ok()).unwrap_or(2500));
    let mut last = None::<Instant>;
    let mut p = Person::new(vec![]);
    for line in std::fs::read_to_string(file).unwrap().lines().filter(|l| !l.trim().is_empty()) {
        let (text, on) = match line.strip_prefix('+') { Some(t) => (t.trim(), true), None => (line.trim(), false) };
        let seen = Rc::new(RefCell::new(vec![]));
        let (history, memory) = if on { (std::mem::take(&mut p.session.history), std::mem::take(&mut p.session.memory)) } else { Default::default() };
        p.session = Session::new(Box::new(Wire { seen: seen.clone(), real: true, ..Default::default() }), false);
        (p.session.history, p.session.memory) = (history, memory);
        // As said, and not typed.
        p.session.spoken = std::env::var("SPOKEN").is_ok();
        if let Some(t) = last { std::thread::sleep(room.saturating_sub(t.elapsed())); }
        let warm = std::thread::spawn(|| crate::providers::connect(&std::env::var("BENCH").unwrap_or("openai".into()), &std::env::var("BENCH_MODEL").unwrap_or_default(), crate::agent::SYSTEM, &Allow));
        while !warm.is_finished() { std::thread::sleep(Duration::from_millis(5)); }
        let begun = Instant::now();
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::agent::with_history(&mut p.session, text, |s| route(s, &Allow, text, Some(warm), "openai", &[], None, false))));
        let took = begun.elapsed().as_secs_f64();
        let said = match out { Ok(Ok(o)) => plain(&o.message), Ok(Err(e)) => format!("ERR {e}"), Err(_) => "NEEDS THE SCREEN".into() };
        let went: Vec<String> = seen.borrow().iter().map(|u| search::site(u).to_string()).collect();
        if went.iter().any(|w| w == DDG) { last = Some(Instant::now()); }
        println!("{took:4.1} s | {line} | {said} | {} | {}", p.session.source_of(&said, text).unwrap_or_default(), went.join(" "));
        // The pictures that came with them, for `scripts/check-mac-bar.sh film`.
        if let (Ok(to), Some(scene)) = (std::env::var("SCENES"), &p.session.pictured) {
            use std::io::Write;
            println!("  + {}", scene["pages"].as_array().unwrap().iter().map(|p| p["alt"].as_str().unwrap_or("")).collect::<Vec<_>>().join(" | "));
            writeln!(std::fs::OpenOptions::new().create(true).append(true).open(to).unwrap(), "{scene}").unwrap();
        }
    }
}

#[test]
fn what_is_explained_comes_with_a_picture() {
    let drawn = |p: &Person| p.session.pictured.as_ref().map_or(0, |s| s["pages"].as_array().unwrap().len());
    let mut p = Person::new(vec![]);
    let (done, asked) = p.ask("explain why and who invented gravity and how", Some(vec!["picture timeline \"Who found out about gravity\" \"1589: Galileo drops balls; 1687: Newton writes the law\"\npicture sketch \"The pull\" \"circle 25 30 14 blue Earth; circle 78 30 6 grey Moon; arrow 70 30 42 30 pull\"\ndone \"Nobody invented it: Newton explained it in 1687 \u{1f34e}\""]));
    assert!(done.unwrap().message.starts_with("Nobody invented it"));
    assert!(asked[0].contains("picture KIND") && asked.len() == 1);
    assert_eq!(drawn(&p), 2);
    // A plain question is asked as before, and the picture of the last one is gone.
    let (done, asked) = p.ask("who wrote the odyssey", Some(vec!["done \"Homer\""]));
    assert!(done.unwrap().message.starts_with("Homer") && !asked[0].contains("picture KIND"));
    assert_eq!(drawn(&p), 0);
    // One that cannot be read takes nothing from the answer.
    let (done, _) = p.ask("how does a fridge work", Some(vec!["picture sketch \"Fridge\" \"star 1 2\"\ndone \"It moves the heat out.\""]));
    assert!(done.unwrap().message.starts_with("It moves") && drawn(&p) == 0);
}

#[test]
fn a_chart_shows_only_numbers_that_were_found() {
    let pages = || vec![("duckduckgo", found(&["people.example"])), ("people.example", "<title>People</title><main><p>Russia has 17098 thousand square km and Canada has 9985 thousand square km. That is all of their land.</p></main>".repeat(3))];
    const RIGHT: &str = "picture bars \"People\" \"Russia 17098; Canada 9985\"\ndone \"Russia is larger.\"";
    const WRONG: &str = "picture bars \"People\" \"Russia 18777; Canada 9985\"\ndone \"Russia is larger.\"";
    // From memory: it looks first.
    let mut p = Person::new(pages());
    let (done, asked) = p.ask("difference in area between russia vs canada", Some(vec![WRONG, RIGHT]));
    assert!(done.unwrap().ok && asked.len() == 2 && asked[1].contains("17098"), "{asked:?}");
    assert!(p.session.pictured.is_some());
    // Told in millions, or asked for as something to draw: the same.
    let mut p = Person::new(vec![("duckduckgo", found(&["people.example"])), ("people.example", "<title>People</title><main><p>India has 1,476,625,576 people and China has 1.412 billion people. That is what was counted there.</p></main>".repeat(3))]);
    let (done, _) = p.ask("draw me a graph of the people in india and china", Some(vec!["bars \"Millions\" \"India 1477; China 1412\"\ndone \"India has more.\"", "bars \"Millions\" \"India 1477; China 1412\"\ndone \"India has more.\""]));
    assert!(done.unwrap().ok && p.session.pictured.is_some());
    // Still another number: the words come without it.
    let mut p = Person::new(pages());
    let (done, _) = p.ask("difference in area between russia vs canada", Some(vec![WRONG, WRONG]));
    assert!(done.unwrap().ok && p.session.pictured.is_none());
    // Numbers of the question itself need no web.
    let mut p = Person::new(vec![]);
    let (done, asked) = p.ask("show me a bar chart of apples 12 and pears 30", Some(vec!["picture bars \"Fruit\" \"Apples 12; Pears 30\"\ndone \"More pears.\""]));
    assert!(done.unwrap().ok && asked.len() == 1 && p.session.pictured.is_some());
}
