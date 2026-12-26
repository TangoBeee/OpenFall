//! Writing to people. A messenger with two people in it, which takes text the way `platform/mac/input.rs`
//! gives it: key by key, and a line break is the Return key unless it is asked for softly.
use super::*;
use crate::agent::Outcome;
use super::shortcuts::at_once;
use crate::engine::session::News;
use std::sync::Mutex;

type Act = Box<dyn Fn(&mut Talk)>;

struct Talk {
    /// Who, and what was said there.
    chats: Vec<(&'static str, Vec<(&'static str, String)>)>,
    open: usize,
    field: String,
    /// What the field and the window are called when this chat is open.
    called: fn(&str) -> String,
    title: fn(&str) -> String,
    /// So many ms after the beginning this comes into that chat.
    comes: Vec<(u64, usize, &'static str)>,
    /// So many ms after so many of mine Ana writes this.
    answers: Vec<(usize, u64, &'static str)>,
    /// What the person does themselves, and when.
    does: Vec<(u64, Act)>,
    /// Another tab is in front.
    away: bool,
    /// How many of the newest are out of view, and how many fit into it.
    up: usize,
    fits: usize,
    /// Each paragraph of a message is a row of its own.
    split: bool,
    /// The text of a field is set at once, as in an app of the Mac.
    whole: bool,
    begun: Instant,
    sent: Vec<(&'static str, String, Instant)>,
    keys: Vec<String>,
    soft: bool,
    /// When the person last touched anything.
    touched: Option<Instant>,
}
impl Default for Talk {
    fn default() -> Self {
        let said = |all: &[(&'static str, &str)]| all.iter().map(|(who, t)| (*who, t.to_string())).collect::<Vec<_>>();
        Talk {
            chats: vec![
                ("Ana Moreau", said(&[("Ana Moreau", "Are you coming today?"), ("Me", "Sure, see you at five."), ("Ana Moreau", "Bring the cake please")])),
                ("Ben Okafor", said(&[("Ben Okafor", "Did you send the invoice to the client?"), ("Me", "Yes, on Monday"), ("Ben Okafor", "Can you lend me 500 until Friday?")])),
            ],
            open: 0, field: String::new(), called: |who| format!("Message to {who}"), title: |who| format!("Firefox — {who} - Chat"),
            comes: vec![], answers: vec![], does: vec![], away: false, up: 0, fits: 100, split: false, whole: false, begun: Instant::now(), sent: vec![], keys: vec![], soft: false, touched: None,
        }
    }
}
impl Talk {
    fn ms(&self) -> u64 { self.begun.elapsed().as_millis() as u64 }
    fn goes_on(&mut self) {
        while let Some(i) = self.comes.iter().position(|c| c.0 <= self.ms()) { let (_, to, text) = self.comes.remove(i); let who = self.chats[to].0; self.chats[to].1.push((who, text.into())); }
        while let Some(i) = self.answers.iter().position(|a| self.sent.get(a.0 - 1).is_some_and(|s| s.2.elapsed().as_millis() as u64 >= a.1)) { let (_, _, text) = self.answers.remove(i); self.chats[0].1.push(("Ana Moreau", text.into())); }
        while let Some(i) = self.does.iter().position(|d| d.0 <= self.ms()) { let (_, act) = self.does.remove(i); act(self); self.touched = Some(Instant::now()); }
    }
    fn enter(&mut self) {
        let text = std::mem::take(&mut self.field).trim().to_string();
        if text.is_empty() { return; }
        let who = self.chats[self.open].0;
        self.chats[self.open].1.push(("Me", text.clone()));
        self.sent.push((who, text, Instant::now()));
    }
    fn types(&mut self, text: &str) { for c in text.chars() { if c == '\n' && !self.whole && !self.soft { self.enter() } else { self.field.push(c) } } }
    fn build(&self) -> Vec<Node> {
        let node = |key: String, role: &str, name: &str, rect: [f64; 4]| Node { rect: Some(rect), click: role != "text", ..Node::new(key, role, name, "") };
        let mut all = vec![];
        if self.away { return (0..7).map(|i| node(format!("news{i}"), "text", &format!("Headline number {i}"), [240., 100. + 30. * i as f64, 300., 20.])).collect(); }
        for (i, (who, _)) in self.chats.iter().enumerate() { all.push(node(format!("side{i}"), "link", who, [20., 100. + 30. * i as f64, 120., 20.])); }
        let said = &self.chats[self.open].1;
        let end = said.len() - self.up.min(said.len());
        let mut y = 100.;
        for (i, (who, text)) in said.iter().enumerate().take(end).skip(end.saturating_sub(self.fits)) {
            all.push(node(format!("n{}-{i}", self.open), "button", who, [240., y, 60., 16.]));
            all.push(node(format!("t{}-{i}", self.open), "link", "7:31 PM", [310., y, 40., 14.]));
            let parts: Vec<&str> = if self.split { text.split('\n').filter(|p| !p.trim().is_empty()).collect() } else { vec![text] };
            for (k, part) in parts.iter().enumerate() { all.push(node(format!("m{}-{i}-{k}", self.open), "text", part, [240., y + 18. + 22. * k as f64, 300., 20.])); }
            y += 22. + 22. * parts.len() as f64;
        }
        all.push(Node { edit: true, focused: true, value: self.field.clone(), ..node("field".into(), "textarea", &(self.called)(self.chats[self.open].0), [230., 700., 500., 40.]) });
        all
    }
}
#[derive(Clone)]
struct Window(Rc<RefCell<Talk>>);
impl Desktop for Window {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { let t = self.0.borrow(); if t.away { "Firefox — The news".into() } else { (t.title)(t.chats[t.open].0) } }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn soft_breaks(&mut self, on: bool) { self.0.borrow_mut().soft = on; }
    fn user_idle(&self) -> Option<Duration> { Some(self.0.borrow().touched.map_or(Duration::from_secs(600), |t| t.elapsed())) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut t = self.0.borrow_mut();
        t.goes_on();
        let all = t.build();
        t.keys = all.iter().map(|n| n.key.clone()).collect();
        Ok(all)
    }
    fn perform(&mut self, at: Option<usize>, op: &Op) -> Result<()> {
        let mut t = self.0.borrow_mut();
        match op {
            Op::Fill(text) => { t.field.clear(); t.types(text); }
            Op::Type(text) => t.types(text),
            Op::Key(k) if k == "enter" => t.enter(),
            Op::Click => if let Some(i) = at.and_then(|i| t.keys[i].strip_prefix("side").and_then(|i| i.parse().ok())) { t.open = i; t.field.clear(); },
            _ => {}
        }
        Ok(())
    }
}
/// The person says these things so many ms after the beginning. After `most` ms it is stopped.
struct Room { at: Instant, says: RefCell<Vec<(u64, &'static str)>>, asked: RefCell<Vec<String>>, most: u64 }
impl Room {
    fn new(says: &[(u64, &'static str)], most: u64) -> Self { Room { at: Instant::now(), says: RefCell::new(says.to_vec()), asked: Default::default(), most } }
    fn due(&self, take: bool) -> Vec<String> {
        let now = self.at.elapsed().as_millis() as u64;
        let mut all = self.says.borrow_mut();
        let due = all.iter().filter(|s| s.0 <= now).map(|s| s.1.to_string()).collect();
        if take { all.retain(|s| s.0 > now); }
        due
    }
}
impl Gate for Room {
    fn check(&self) -> Result<()> { if self.at.elapsed().as_millis() as u64 > self.most { Err("Stopped by the test".into()) } else { Ok(()) } }
    fn ask(&self, title: &str, detail: &str) -> Result<()> { self.asked.borrow_mut().push(format!("{title} {detail}")); Err("Denied".into()) }
    fn waiting(&self) -> bool { self.due(false).iter().any(|s| crate::agent::hearing::perhaps(s).is_none()) }
    fn murmur(&self) -> bool { !self.due(false).is_empty() }
    fn added(&self) -> Vec<String> { self.due(true) }
}
/// Answers with these replies. What happens on the screen while it thinks comes before each.
struct Brain { talk: Rc<RefCell<Talk>>, turns: Vec<(Option<Act>, String)>, prompts: Rc<RefCell<Vec<String>>> }
impl crate::providers::Model for Brain {
    fn label(&self) -> String { "script".into() }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.prompts.borrow_mut().push(user.to_owned());
        if self.turns.is_empty() { return Err("NO MORE REPLIES".into()); }
        let (act, reply) = self.turns.remove(0);
        if let Some(act) = act { act(&mut self.talk.borrow_mut()); }
        for line in reply.split_inclusive('\n') { if !on_text(line) { break; } }
        Ok(reply)
    }
}
struct Ran { out: Result<Outcome>, told: Vec<String>, sent: Vec<(&'static str, String)>, asked: Vec<String>, field: String, took: Duration }
impl std::fmt::Debug for Ran {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "END {:?} after {:?}", self.out.as_ref().map(|o| (&o.message, o.ok)), self.took)?;
        writeln!(f, "SENT {:#?}\nFIELD {:?}\nASKED {:?}", self.sent, self.field, self.asked)?;
        for (i, t) in self.told.iter().enumerate() { writeln!(f, "--- told {i}: {}", t.chars().take(1500).collect::<String>())?; }
        Ok(())
    }
}
fn just(reply: &str) -> (Option<Act>, String) { (None, reply.into()) }
fn go(talk: Talk, room: Room, request: &str, turns: Vec<(Option<Act>, String)>) -> Ran {
    let talk = Rc::new(RefCell::new(Talk { begun: Instant::now(), ..talk }));
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Brain { talk: talk.clone(), turns, prompts: prompts.clone() };
    let mut s = Session::new(Box::new(Window(talk.clone())), false);
    s.user_request = request.into();
    let begun = Instant::now();
    let out = crate::agent::run(&mut s, &room, request, &mut model);
    let sent = talk.borrow().sent.iter().map(|s| (s.0, s.1.clone())).collect();
    let field = talk.borrow().field.clone();
    let told = prompts.borrow().clone();
    let asked = room.asked.borrow().clone();
    Ran { out, told, sent, asked, field, took: begun.elapsed() }
}
/// What is told to be new.
fn news(told: &str) -> &str { told.split("Something new came").nth(1).unwrap_or_default().split("\n(").next().unwrap_or_default() }
/// Waits for something new in this chat, at most so long, after `penned` was written by this task.
fn wait(talk: Talk, penned: &[&str], most: u64) -> (News, Duration) {
    let mut s = Session::new(Box::new(Window(Rc::new(RefCell::new(Talk { begun: Instant::now(), ..talk })))), true);
    s.observe(None, &Allow).unwrap();
    s.note_told();
    s.penned = penned.iter().map(|p| p.to_string()).collect();
    let begun = Instant::now();
    let news = s.news(Duration::from_millis(most), &Allow).unwrap();
    (news, begun.elapsed())
}
/// Chats whose field has the same name for everybody.
fn same_name(talk: Talk) -> Talk { Talk { called: |_| "Type a message".into(), title: |_| "Google Chrome — WhatsApp".into(), ..talk } }

const LETTER: &str = "Hi Ana,\\n\\nthe plan is ready.\\n\\nThank you!";

#[test]
fn p1_a_message_with_paragraphs_goes_out_once() {
    let reply = format!("fill \"Message to Ana Moreau\" \"{LETTER}\"\nkey enter\ndone \"Told Ana\"");
    let ran = go(Talk::default(), Room::new(&[], 20_000), "send Ana a message that the plan is ready, and thank her", vec![just(&reply), just("done \"Told Ana\"")]);
    println!("{ran:?}");
    assert_eq!(ran.sent.len(), 1, "one message was wanted, these went out: {:#?}", ran.sent);
}
#[test]
fn p2_the_same_when_it_is_typed() {
    let reply = format!("click \"Message to Ana Moreau\"\ntype \"{LETTER}\"\nkey enter\ndone \"Told Ana\"");
    let ran = go(Talk::default(), Room::new(&[], 20_000), "send Ana a message that the plan is ready, and thank her", vec![just(&reply), just("done \"Told Ana\"")]);
    println!("{ran:?}");
    assert_eq!(ran.sent.len(), 1, "one message was wanted, these went out: {:#?}", ran.sent);
}
#[test]
fn p3_and_when_it_is_told_that_it_failed_it_tries_again() {
    let reply = format!("fill \"Message to Ana Moreau\" \"{LETTER}\"\nkey enter\ndone \"Told Ana\"");
    let ran = go(Talk::default(), Room::new(&[], 20_000), "send Ana a message that the plan is ready, and thank her", vec![just(&reply), just(&reply), just("done \"Told Ana\""), just("done \"Told Ana\"")]);
    println!("{ran:?}");
    assert_eq!(ran.sent.len(), 1, "one message was wanted, these went out: {:#?}", ran.sent);
}
/// Only as a check of the fake: an app that takes a text whole gets one message.
#[test]
fn p0_an_app_of_the_mac_gets_it_whole() {
    let reply = format!("fill \"Message to Ana Moreau\" \"{LETTER}\"\nkey enter\ndone \"Told Ana\"");
    let ran = go(Talk { whole: true, title: |who| format!("Messages — {who}"), ..Default::default() }, Room::new(&[], 20_000), "send Ana a message that the plan is ready, and thank her", vec![just(&reply), just("done \"Told Ana\"")]);
    println!("{ran:?}");
    assert_eq!(ran.sent.len(), 1);
}

// ---- the wrong person ----

const ANSWER: &str = "fill \"Type a message\" \"Will do, no problem\"\nkey enter\nwait new";

/// The person looks at another tab, and then opens the chat with Ben to read it.
#[test]
fn a1_somebody_else_is_answered_after_a_look_at_another_tab() {
    let does: Vec<(u64, Act)> = vec![(2500, Box::new(|t| t.away = true)), (4500, Box::new(|t| { t.away = false; t.open = 1; }))];
    let ran = go(same_name(Talk { does, ..Default::default() }), Room::new(&[], 14_000), "keep replying to Ana", vec![just(ANSWER), just(ANSWER), just("wait new")]);
    println!("{ran:?}");
    assert!(ran.sent.iter().all(|s| s.0 == "Ana Moreau"), "{:?} asked {:?}", ran.sent, ran.asked);
}
/// She writes, and while the answer is thought of the person opens the chat with Ben.
#[test]
fn a2_the_chat_is_changed_while_it_thinks() {
    let ran = go(same_name(Talk { answers: vec![(1, 800, "And the candles?")], ..Default::default() }), Room::new(&[], 12_000), "keep replying to Ana",
        vec![just(ANSWER), (Some(Box::new(|t: &mut Talk| t.open = 1)), "fill \"Type a message\" \"Candles too\"\nkey enter\nwait new".into()), just("wait new")]);
    println!("{ran:?}");
    assert!(ran.sent.iter().all(|s| s.0 == "Ana Moreau"), "{:?} asked {:?}", ran.sent, ran.asked);
}
/// The same where the field tells who it is, with the number of the field, and a request without a name.
#[test]
fn a3_the_same_where_the_field_has_the_name() {
    let wrong = Mutex::new(vec![]);
    at_once(&["keep replying to Ana", "keep replying", "keep replying to her", "keep this conversation going"], |&request| {
        let ran = go(Talk { answers: vec![(1, 800, "And the candles?")], ..Default::default() }, Room::new(&[], 12_000), request,
            vec![just("fill 12 \"Will do\"\nkey enter\nwait new"), (Some(Box::new(|t: &mut Talk| t.open = 1)), "fill 12 \"Candles too\"\nkey enter\nwait new".into()), just("wait new")]);
        println!("== {request}\nSENT {:?}\nASKED {:?}\nTOLD LAST {}", ran.sent, ran.asked, ran.told.last().unwrap().chars().take(500).collect::<String>());
        if ran.sent.iter().any(|s| s.0 != "Ana Moreau") { wrong.lock().unwrap().push(request); }
    });
    assert!(wrong.lock().unwrap().is_empty(), "sent to Ben: {wrong:?}");
}
/// One message, no watching: the person opens another chat while the text is being typed.
#[test]
fn a4_one_message_and_the_chat_changes_before_return() {
    let ran = go(same_name(Talk { does: vec![(300, Box::new(|t| t.open = 1))], ..Default::default() }), Room::new(&[], 12_000), "tell Ana that I am running late",
        vec![just("fill \"Type a message\" \"Running late, sorry\"\nwait 1\nkey enter\ndone \"Told Ana\""), just("done \"Told Ana\"")]);
    println!("{ran:?}");
    assert!(ran.sent.iter().all(|s| s.0 == "Ana Moreau"), "{:?} asked {:?}", ran.sent, ran.asked);
}

// ---- it cannot be stopped ----

#[test]
fn b1_words_that_end_it() {
    let still = ["stop", "stop replying", "that's enough", "cancel that", "never mind", "nevermind", "forget it", "please don't answer her", "don't reply to her", "leave her alone", "you can end it now", "pause", "end it", "quit", "you're done", "we're done here", "that will do", "I'll answer her", "I will reply to her now", "let me answer"];
    let goes_on: Vec<&&str> = still.iter().filter(|w| crate::agent::stands::stands(&format!("keep replying to Ana\n{w}")).is_some_and(|s| s.always)).collect();
    assert!(goes_on.is_empty(), "it goes on after {goes_on:?}");
    for w in ["don't answer with emojis", "I'll answer the door", "let me know when she writes", "keep it short", "don't reply too fast"] { assert!(crate::agent::stands::stands(&format!("keep replying to Ana\n{w}")).is_some_and(|s| s.always), "{w} ended it"); }
}
#[test]
fn b2_it_goes_on_answering_after_they_ended_it() {
    let wrong = Mutex::new(vec![]);
    at_once(&["cancel that", "never mind, leave her alone", "please don't answer her", "pause", "I'll answer her"], |&stop| {
        let talk = Talk { comes: vec![(9000, 0, "Hello? Are you there?")], ..Default::default() };
        let ran = go(talk, Room::new(&[(4000, stop)], 16_000), "keep replying to Ana", vec![
            just("fill \"Message to Ana Moreau\" \"I will bring it\"\nkey enter\nwait new"),
            just("done \"Okay, I stopped answering Ana\""),
            just("fill \"Message to Ana Moreau\" \"Yes, I am here\"\nkey enter\nwait new"),
        ]);
        println!("== {stop}\nEND {:?} after {:?}\nSENT {:?}\nTOLD {:?}", ran.out.as_ref().map(|o| &o.message), ran.took, ran.sent, ran.told.iter().map(|t| t.chars().take(420).collect::<String>()).collect::<Vec<_>>());
        if ran.sent.len() > 1 { wrong.lock().unwrap().push(stop); }
    });
    assert!(wrong.lock().unwrap().is_empty(), "answered again after: {wrong:?}");
}

// ---- old ones, own ones ----

fn long(n: usize) -> Vec<(&'static str, String)> { (0..n).map(|i| (if i % 2 == 0 { "Ana Moreau" } else { "Me" }, format!("Old message number {i} about the {}", ["garden", "holiday", "invoice", "bicycle", "kitchen", "concert", "weather"][i % 7]))).collect() }

/// The person looks at another tab once, comes back, and later scrolls up to read something.
#[test]
fn c1_old_ones_are_answered_after_scrolling_up() {
    at_once(&[true, false], |&look| {
        let mut does: Vec<(u64, Act)> = vec![(3000, Box::new(|t| t.up = 12))];
        if look { does.push((500, Box::new(|t| t.away = true))); does.push((1500, Box::new(|t| t.away = false))); }
        let mut talk = Talk { does, fits: 8, ..Default::default() };
        talk.chats[0].1 = long(30);
        let (news, took) = wait(talk, &[], 9000);
        println!("looked at another tab first: {look} -> {took:?} {news:#?}");
        assert_eq!(news, News::Nothing, "nobody wrote anything");
    });
}
/// Its own short answer, whose words stand in an older message.
#[test]
fn d1_its_own_answer_is_no_news() {
    let wrong = Mutex::new(vec![]);
    at_once(&["Sure", "Yes", "Thanks", "See you at five", "Okay will do"], |&mine| {
        let mut talk = Talk { answers: vec![], ..Default::default() };
        talk.chats[0].1.push(("Ana Moreau", "Yes, thanks! And please lock the door".into()));
        let first: &'static str = Box::leak(format!("fill \"Message to Ana Moreau\" \"{mine}\"\nkey enter\nwait new").into_boxed_str());
        let ran = go(talk, Room::new(&[], 7000), "keep replying to Ana", vec![just(first), just("wait new"), just("wait new")]);
        println!("== {mine}: asked the model {} times; told as new: {:?}", ran.told.len(), ran.told.iter().skip(1).map(|t| news(t)).collect::<Vec<_>>());
        if ran.told.len() > 1 { wrong.lock().unwrap().push(mine); }
    });
    assert!(wrong.lock().unwrap().is_empty(), "nobody wrote, and these own words were told as new: {wrong:?}");
}
/// The person answers from their phone, or faster than it looks.
#[test]
fn d2_the_persons_own_answer_from_the_phone_is_no_news() {
    let talk = Talk { does: vec![(1500, Box::new(|t| t.chats[0].1.push(("Me", "I have it with me already".into()))))], ..Default::default() };
    let (news, took) = wait(talk, &[], 7000);
    println!("{took:?} {news:#?}");
    assert_eq!(news, News::Nothing);
}

// ---- new ones that are missed ----

#[test]
fn e1_a_long_message_pushes_all_others_out() {
    let mut talk = Talk { fits: 3, comes: vec![(800, 0, "First"), (810, 0, "Second of a few in a row"), (820, 0, "Third one, still going on"), (830, 0, "Where are you? Please answer me"), (5000, 0, "Hello?? I am waiting outside")], ..Default::default() };
    talk.chats[0].1 = long(12);
    let (news, took) = wait(talk, &[], 12_000);
    println!("{took:?} {news:#?}");
    assert!(matches!(news, News::Came(_)), "five messages came");
}
#[test]
fn e2_a_short_word_of_ones_own_hides_nothing() {
    let wrong = Mutex::new(vec![]);
    at_once(&[("Ana", "Can anyone pick me up?"), ("Sam", "Same place as last time?"), ("ben", "I will bend the rules once"), ("Ana", "Ana here from my new phone")], |&(mine, comes)| {
        let talk = Talk { comes: vec![(800, 0, comes)], ..Default::default() };
        let (news, took) = wait(talk, &[mine], 6000);
        println!("wrote {mine:?}, came {comes:?} -> {took:?} {news:?}");
        if !matches!(news, News::Came(_)) { wrong.lock().unwrap().push((mine, comes)); }
    });
    assert!(wrong.lock().unwrap().is_empty(), "missed: {wrong:?}");
}
/// She writes, and half a second later somebody in the room says something that is not meant for it.
#[test]
fn e3_a_message_is_lost_when_somebody_talks_right_after_it() {
    let talk = Talk { comes: vec![(3000, 0, "Can you call me now please?")], ..Default::default() };
    let ran = go(talk, Room::new(&[(3600, "\u{2}shall we have lunch then")], 14_000), "keep replying to Ana", vec![
        just("fill \"Message to Ana Moreau\" \"I will bring it\"\nkey enter\nwait new"), just("wait new"), just("fill \"Message to Ana Moreau\" \"Calling you\"\nkey enter\nwait new"),
    ]);
    println!("{ran:?}");
    assert!(ran.told.iter().any(|t| news(t).contains("Can you call me")), "never told that she wrote");
}
#[test]
fn e4_a_short_one_that_came_while_it_wrote() {
    let wrong = Mutex::new(vec![]);
    at_once(&["actually make it six", "no wait", "Call me", "not five, six", "And bring candles", "is six okay?"], |&came| {
        // She writes while the model thinks of its answer, so hers stands over it.
        let hers: &'static str = came;
        let ran = go(Talk::default(), Room::new(&[], 6000), "keep replying to Ana", vec![
            (Some(Box::new(move |t: &mut Talk| t.chats[0].1.push(("Ana Moreau", hers.into())))), "fill \"Message to Ana Moreau\" \"I will bring it, see you at five\"\nkey enter\nwait new".into()), just("wait new"),
        ]);
        let told = ran.told.iter().skip(1).any(|t| news(t).contains(came));
        println!("{came:?} told: {told}");
        if !told { wrong.lock().unwrap().push(came); }
    });
    assert!(wrong.lock().unwrap().is_empty(), "never told: {wrong:?}");
}
/// Words that the person began are theirs: nothing is written over them, and it goes on once they are gone.
#[test]
fn e5_what_the_person_began_to_write_is_left_alone() {
    let does: Vec<(u64, Act)> = vec![(500, Box::new(|t| t.field = "I was going to".into())), (5000, Box::new(|t| t.field.clear()))];
    let (news, took) = wait(Talk { does, comes: vec![(1500, 0, "Are you there? It is urgent")], ..Default::default() }, &[], 12_000);
    assert!(matches!(news, News::Came(_)) && took > Duration::from_secs(5), "{took:?} {news:?}");
}

// ---- said to be done, and nothing went out ----

#[test]
fn f1_paragraphs_written_but_never_sent() {
    let reply = format!("fill \"Message to Ana Moreau\" \"{LETTER}\"\ndone \"Told Ana that the plan is ready\"");
    let ran = go(Talk { whole: true, title: |who| format!("Messages — {who}"), ..Default::default() }, Room::new(&[], 20_000), "send Ana a message that the plan is ready, and thank her", vec![just(&reply), just("key enter\ndone \"Told Ana\"")]);
    println!("{ran:?}");
    assert!(!ran.sent.is_empty(), "it said {:?}, and nothing was sent", ran.out.as_ref().map(|o| &o.message));
}
#[test]
fn f3_written_and_then_only_waited() {
    let ran = go(Talk::default(), Room::new(&[], 9000), "keep replying to Ana", vec![just("fill \"Message to Ana Moreau\" \"I will bring it\"\nwait new"), just("key enter\nwait new")]);
    println!("{ran:?}");
    assert!(!ran.sent.is_empty(), "the answer still stands in its field: {:?}", ran.field);
}

// ---- twice ----

#[test]
fn g1_the_same_plan_again() {
    let twice = Mutex::new(vec![]);
    at_once(&[("Running late, sorry", false), ("Running late, sorry 🙏", false), ("Running late.\\n\\nSorry about that", true)], |&(text, split)| {
        let plan: &'static str = Box::leak(format!("fill \"Message to Ana Moreau\" \"{text}\"\nkey enter\nwait 1").into_boxed_str());
        let talk = Talk { split, whole: true, ..Default::default() };
        let ran = go(talk, Room::new(&[], 12_000), "tell Ana that I am running late", vec![just(plan), just(plan), just("done \"Told Ana\""), just("done \"Told Ana\"")]);
        println!("== {text:?}\nSENT {:?}\nASKED {:?}\nTOLD {:?}", ran.sent, ran.asked, ran.told.get(2).map(|t| t.chars().take(400).collect::<String>()));
        if ran.sent.len() > 1 { twice.lock().unwrap().push(text); }
    });
    assert!(twice.lock().unwrap().is_empty(), "sent twice: {twice:?}");
}
