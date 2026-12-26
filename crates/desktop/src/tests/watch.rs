//! Requests that go on: "keep replying", "when she answers, tell me". On a made-up chat in which Ana writes when
//! it is her turn. What the model is asked, and when, is what counts here: nothing while nothing comes.
use super::*;
use crate::agent::Outcome;
use crate::engine::session::News;

/// A chat with somebody at the other end.
#[derive(Default)]
struct Chat {
    said: Vec<(&'static str, String)>,
    field: String,
    /// After so many messages of mine, so many ms later, she writes this.
    script: Vec<(usize, u64, &'static str)>,
    /// What the person types into the field themselves, from when to when; then they send it.
    draft: Option<(u64, u64, &'static str)>,
    /// "Ana Moreau is typing…" stands there from when to when.
    types: Option<(u64, u64)>,
    /// Another page is in front from when to when.
    away: Option<(u64, u64)>,
    /// When each of mine was sent; the first one is the beginning.
    sent: Vec<Instant>,
    /// Return does nothing here.
    dead: bool,
    /// After each of mine the whole list is made anew, and mine shows up in it so many ms later.
    redraws: Option<u64>,
    nodes: Vec<Node>,
}
#[derive(Clone)]
struct Window(Rc<RefCell<Chat>>);
impl Chat {
    fn ms(&self) -> u64 { self.sent[0].elapsed().as_millis() as u64 }
    /// What came until now.
    fn comes(&mut self) {
        while let Some(i) = self.script.iter().position(|(after, ms, _)| self.sent.get(*after).is_some_and(|t| t.elapsed() >= Duration::from_millis(*ms))) {
            let (_, _, text) = self.script.remove(i);
            self.said.push(("Ana Moreau", text.into()));
        }
        if let Some((from, to, text)) = self.draft {
            if (from..to).contains(&self.ms()) { self.field = text.into(); }
            if self.ms() >= to { self.draft = None; self.field.clear(); self.said.push(("Me", text.into())); }
        }
    }
    fn build(&self) -> Vec<Node> {
        let node = |key: String, role: &str, name: &str, rect: [f64; 4]| Node { rect: Some(rect), click: role != "text", ..Node::new(key, role, name, "") };
        let mut all = vec![node("nav".into(), "link", "# general", [20., 100., 120., 20.]), node("side".into(), "link", "Ben Okafor", [20., 130., 120., 20.])];
        if self.away.is_some_and(|(from, to)| (from..to).contains(&self.ms())) {
            all.extend((0..6).map(|i| node(format!("news{i}"), "text", &format!("Headline number {i}"), [240., 100. + 30. * i as f64, 300., 20.])));
            return all;
        }
        let mut y = 100.;
        let (anew, late) = (self.redraws.map_or(0, |_| self.sent.len()), self.sent.len() > 1 && self.redraws.is_some_and(|ms| self.sent.last().unwrap().elapsed() < Duration::from_millis(ms)));
        for (i, (who, text)) in self.said.iter().take(self.said.len() - usize::from(late)).enumerate() {
            all.push(node(format!("n{anew}-{i}"), "button", who, [240., y, 60., 16.]));
            all.push(node(format!("t{anew}-{i}"), "link", "7:31 PM", [310., y, 40., 14.]));
            all.push(node(format!("m{anew}-{i}"), "text", text, [240., y + 18., 300., 20.]));
            y += 44.;
        }
        if self.types.is_some_and(|(from, to)| (from..to).contains(&self.ms())) { all.push(node("types".into(), "text", "Ana Moreau is typing…", [240., 680., 140., 14.])); }
        all.push(Node { edit: true, focused: true, value: self.field.clone(), ..node("field".into(), "textarea", "Message to Ana Moreau", [230., 700., 500., 40.]) });
        all
    }
}
impl Desktop for Window {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Ana Moreau - Chat".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut c = self.0.borrow_mut();
        c.comes();
        c.nodes = c.build();
        Ok(c.nodes.clone())
    }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
        let mut c = self.0.borrow_mut();
        match op {
            Op::Fill(t) | Op::Type(t) => c.field = t.clone(),
            Op::Key(k) if k == "enter" && !c.dead && !c.field.is_empty() => { let text = std::mem::take(&mut c.field); c.said.push(("Me", text)); c.sent.push(Instant::now()); }
            _ => {}
        }
        Ok(())
    }
}
/// The person says these things so many ms after the beginning.
struct Room(Instant, RefCell<Vec<(u64, &'static str)>>, RefCell<Vec<String>>);
impl Room {
    fn new(says: &[(u64, &'static str)]) -> Self { Self(Instant::now(), RefCell::new(says.to_vec()), Default::default()) }
    fn due(&self, take: bool) -> Vec<String> {
        let now = self.0.elapsed().as_millis() as u64;
        let mut all = self.1.borrow_mut();
        let due = all.iter().filter(|s| s.0 <= now).map(|s| s.1.to_string()).collect();
        if take { all.retain(|s| s.0 > now); }
        due
    }
}
impl Gate for Room {
    fn check(&self) -> Result<()> { Ok(()) }
    fn ask(&self, title: &str, detail: &str) -> Result<()> { self.2.borrow_mut().push(format!("{title} {detail}")); Ok(()) }
    fn waiting(&self) -> bool { self.due(false).iter().any(|s| crate::agent::hearing::perhaps(s).is_none()) }
    fn murmur(&self) -> bool { !self.due(false).is_empty() }
    fn added(&self) -> Vec<String> { self.due(true) }
}

const OLD: &[(&str, &str)] = &[("Ana Moreau", "Are you coming today?"), ("Me", "Sure, see you at five."), ("Ana Moreau", "Bring the cake please")];
fn chat(old: &[(&'static str, &'static str)], script: &[(usize, u64, &'static str)]) -> Chat {
    Chat { said: old.iter().map(|(who, text)| (*who, text.to_string())).collect(), script: script.to_vec(), sent: vec![Instant::now()], ..Default::default() }
}
/// Runs a request with these replies: what came of it, what the model was told, what stands in the chat.
fn run(chat: Chat, room: Room, request: &str, replies: &[&'static str]) -> (Result<Outcome>, Vec<String>, Vec<(&'static str, String)>, Duration) {
    let chat = Rc::new(RefCell::new(chat));
    chat.borrow_mut().sent = vec![Instant::now()];
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: replies.to_vec(), prompts: prompts.clone() };
    let mut s = Session::new(Box::new(Window(chat.clone())), false);
    s.user_request = request.into();
    let begun = Instant::now();
    let out = crate::agent::run(&mut s, &room, request, &mut model);
    // Who wants to be answered for is not asked about each answer.
    assert!(room.2.borrow().is_empty(), "{:?}", room.2.borrow());
    let told = prompts.borrow().clone();
    let said = chat.borrow().said.clone();
    (out, told, said, begun.elapsed())
}
fn mine<'a>(said: &'a [(&'static str, String)]) -> Vec<&'a str> { said.iter().filter(|s| s.0 == "Me").map(|s| s.1.as_str()).collect() }
/// What is told to be new, without what the steps did and the list of the screen.
fn news(told: &str) -> &str { told.split("Something new came").nth(1).unwrap_or_default().split("\n(").next().unwrap_or_default() }

#[test]
fn a_chat_is_answered_as_long_as_somebody_writes() {
    // She answers each of the first two after a moment. Then the person has enough of it.
    let c = chat(OLD, &[(1, 900, "And the candles"), (2, 700, "Thank you so much")]);
    let (out, told, said, took) = run(c, Room::new(&[(11000, "stop replying")]), "keep replying to Ana", &[
        "fill \"Message to Ana Moreau\" \"I will bring it\"\nkey enter\nwait new",
        "fill \"Message to Ana Moreau\" \"Candles too, no worries\"\nkey enter\nwait new",
        "fill \"Message to Ana Moreau\" \"You are welcome\"\nkey enter\nwait new",
        "done \"I stopped\"",
    ]);
    assert!(out.as_ref().unwrap().message.starts_with("I stopped"), "{}", out.as_ref().unwrap().message);
    assert_eq!(mine(&said)[1..], ["I will bring it", "Candles too, no worries", "You are welcome"], "{told:#?}");
    // It was asked four times and no more: once for each that came, and when they said to stop.
    assert_eq!(told.len(), 4);
    assert!(told[0].contains("wait new") && news(&told[1]).contains("And the candles") && news(&told[2]).contains("Thank you so much") && told[3].contains("stop replying"), "{told:#?}");
    assert!(!news(&told[1]).contains("I will bring it"), "its own words are nothing new: {}", news(&told[1]));
    assert!(took >= Duration::from_secs(11), "it waited until they said so: {took:?}");
}

#[test]
fn an_end_is_none_while_there_is_more_to_come() {
    // The model says done after each answer: code waits on all the same.
    let c = chat(OLD, &[(1, 600, "And the candles")]);
    let (out, told, said, _) = run(c, Room::new(&[(6500, "that's enough, thanks")]), "keep replying to him", &[
        "fill \"Message to Ana Moreau\" \"I will bring it\"\nkey enter\ndone \"Replied to Ana\"",
        "fill \"Message to Ana Moreau\" \"Candles too\"\nkey enter\ndone \"Replied again\"",
        "done \"Okay\"",
    ]);
    assert!(out.unwrap().ok);
    assert_eq!(mine(&said)[1..], ["I will bring it", "Candles too"], "{told:#?}");
    assert_eq!(told.len(), 3, "{told:#?}");
}

#[test]
fn what_is_still_to_come_is_waited_for_and_not_what_stands_there() {
    let c = chat(OLD, &[(0, 1500, "Also, are you driving?")]);
    let (out, told, said, _) = run(c, Room::new(&[(6500, "ok stop")]), "if she sends a new message, reply to that also", &[
        "fill \"Message to Ana Moreau\" \"Yes, I am driving\"\nkey enter\nwait new",
        "done \"Okay\"",
    ]);
    assert!(out.unwrap().ok);
    // Nothing is to be done before it is there, so no model is asked before that.
    assert!(told.len() == 2 && told[0].contains("reply to that also") && news(&told[0]).contains("are you driving") && !news(&told[0]).contains("Bring the cake"), "{}", told[0]);
    assert_eq!(said.last().unwrap(), &("Me", "Yes, I am driving".to_string()));
    // Somebody else is meant than the one whose chat is open: that one has to be found first.
    let (_, told, _, _) = run(chat(OLD, &[]), Room::new(&[(2500, "stop")]), "if Ben sends a new message, reply to that also", &["wait new", "done \"Okay\""]);
    assert!(told[0].contains("write only wait new, now") && told.len() == 2, "{}", told[0]);
}

#[test]
fn one_answer_that_was_waited_for_ends_it() {
    let c = chat(OLD, &[(0, 900, "Five works for me")]);
    let (out, told, said, took) = run(c, Room::new(&[]), "when Ana answers, tell me what she said", &["done \"She says five works\""]);
    assert!(out.as_ref().unwrap().message.starts_with("She says five works"), "{}", out.as_ref().unwrap().message);
    assert!(told.len() == 1 && news(&told[0]).contains("Five works for me") && mine(&said).len() == 1);
    assert!(took < Duration::from_secs(5), "{took:?}");
    // Said to be over before anything came: it waits, and then it is.
    let c = chat(OLD, &[(0, 900, "Five works for me")]);
    let (out, told, _, _) = run(c, Room::new(&[]), "open the chat with Ana and when she answers, tell me what she said", &["done \"I will let you know\"", "done \"She says five works\""]);
    assert!(out.unwrap().message.starts_with("She says five works") && told.len() == 2);
}

#[test]
fn a_claim_that_it_was_sent_is_looked_at_once() {
    // Return did nothing, and the model believes it did.
    let c = Chat { dead: true, ..chat(OLD, &[]) };
    let (_, told, said, _) = run(c, Room::new(&[(5000, "stop")]), "keep replying to Ana", &["done \"Replied to Ana\"", "wait new", "done \"Okay\""]);
    assert!(told[1].contains("none of your steps sent anything"), "{}", told[1]);
    assert!(mine(&said).len() == 1 && told.len() == 3, "{told:#?}");
}

/// Sent, and the whole list was made anew: that it went out can be seen by code, and nobody has to look again.
#[test]
fn what_went_out_and_stands_there_is_the_end() {
    let send = &["fill \"Message to Ana Moreau\" \"Running late, sorry\"\nkey enter\ndone \"Told Ana\"", "done \"Told Ana, yes\""];
    for late in [0, 400] {
        let (out, told, said, took) = run(Chat { redraws: Some(late), ..chat(OLD, &[]) }, Room::new(&[]), "tell Ana that I am running late", send);
        assert!(told.len() == 1 && out.unwrap().message.starts_with("Told Ana ") && mine(&said).last() == Some(&"Running late, sorry"), "{told:#?}");
        assert!(took < Duration::from_millis(1500 + late), "{took:?}");
    }
    // It never shows up: that is looked at.
    let (_, told, _, _) = run(Chat { redraws: Some(60_000), ..chat(OLD, &[]) }, Room::new(&[]), "tell Ana that I am running late", send);
    assert!(told.len() == 2 && told[1].contains("the screen changed after your steps"), "{told:#?}");
    // The other half of the request is still to be done.
    let (_, told, _, _) = run(Chat { redraws: Some(0), ..chat(OLD, &[]) }, Room::new(&[]), "tell Ana that I am running late and then open the notes", &[send[0], "done \"Told Ana, the notes are open\"", "done \"Yes\""]);
    assert!(told.len() > 1 && told[1].contains("done ignored"), "{told:#?}");
}

#[test]
fn talk_in_the_room_does_not_end_it() {
    let c = chat(OLD, &[(0, 3500, "Are you there?")]);
    let (out, told, _, _) = run(c, Room::new(&[(900, "\u{2}shall we have lunch then"), (7500, "you can stop now")]), "if she writes again, answer her", &[
        // Asked because something was said: it goes back to waiting.
        "wait new",
        "fill \"Message to Ana Moreau\" \"I am here\"\nkey enter\nwait new",
        "done \"Okay\"",
    ]);
    assert!(out.unwrap().ok);
    assert!(told[0].contains("shall we have lunch then") && news(&told[1]).contains("Are you there?"), "{told:#?}");
}

#[test]
fn who_wrote_last_is_read_off_the_list() {
    let last = |old: &[(&'static str, &'static str)], field: &str| {
        let mut s = Session::new(Box::new(Window(Rc::new(RefCell::new(chat(old, &[]))))), true);
        s.observe(None, &Allow).unwrap();
        for n in &mut s.nodes { if n.edit { n.name = field.into(); } }
        s.newest().unwrap()
    };
    let (rows, theirs) = last(OLD, "Message to Ana Moreau");
    assert!(theirs == Some(true) && rows.len() == 3 && rows[0].contains("Ana Moreau") && rows[2].contains("Bring the cake"), "{rows:?} {theirs:?}");
    let (rows, theirs) = last(&OLD[..2], "Message to Ana Moreau");
    assert!(theirs == Some(false) && rows.last().unwrap().contains("Sure, see you"), "{rows:?}");
    // Several of them talk there: it is for the model to say.
    let (rows, theirs) = last(OLD, "Message to #general");
    assert!(theirs.is_none() && rows.last().unwrap().contains("Bring the cake"), "{rows:?}");
    // The person answered already: nothing is asked before she writes again.
    let (out, told, said, _) = run(chat(&OLD[..2], &[(0, 900, "And the candles?")]), Room::new(&[(5500, "stop")]), "keep replying to Ana", &["fill \"Message to Ana Moreau\" \"Those too\"\nkey enter\nwait new", "done \"Okay\""]);
    assert!(out.unwrap().ok && told.len() == 2 && news(&told[0]).contains("And the candles?") && mine(&said).len() == 2, "{told:#?}");
}

#[test]
fn another_request_that_leads_away_ends_it_and_says_so() {
    let c = Chat { away: Some((900, 600_000)), ..chat(OLD, &[]) };
    let (out, told, _, _) = run(c, Room::new(&[(1000, "show me the news")]), "keep replying to Ana", &[
        "fill \"Message to Ana Moreau\" \"I will bring it\"\nkey enter\nwait new",
        "say \"Here is the news\"\ndone \"Here is the news\"",
        "done \"Here is the news\"",
    ]);
    let out = out.unwrap();
    assert!(out.ok && out.message.contains("Here is the news (I’m no longer watching the chat.)"), "{} {told:#?}", out.message);
}

/// Waits for something new in this chat, that long at most.
fn wait(chat: Chat, most: u64) -> (News, Session, Duration) {
    let mut s = Session::new(Box::new(Window(Rc::new(RefCell::new(chat)))), true);
    s.observe(None, &Allow).unwrap();
    s.note_told();
    let begun = Instant::now();
    let news = s.news(Duration::from_millis(most), &Allow).unwrap();
    (news, s, begun.elapsed())
}
fn rows(news: &News) -> String { match news { News::Came(rows) => rows.join("\n"), other => format!("{other:?}") } }

#[test]
fn several_in_a_row_are_one_and_somebody_who_types_is_let_finish() {
    let (news, _, _) = wait(chat(OLD, &[(0, 300, "Oh and"), (0, 1100, "one more thing"), (0, 1900, "are you driving?")]), 8000);
    let told = rows(&news);
    assert!(["Oh and", "one more thing", "are you driving?"].iter().all(|t| told.contains(t)) && !told.contains("cake"), "{told}");
    // The sign that she types holds it up; it is none itself.
    let (news, _, took) = wait(Chat { types: Some((200, 3300)), ..chat(OLD, &[(0, 600, "One more thing"), (0, 3200, "are you driving?")]) }, 9000);
    assert!(rows(&news).contains("One more thing") && rows(&news).contains("driving") && !rows(&news).contains("typing"), "{news:?}");
    assert!(took > Duration::from_millis(3300));
    let (news, _, _) = wait(Chat { types: Some((200, 1800)), ..chat(OLD, &[]) }, 3000);
    assert_eq!(news, News::Nothing);
}

#[test]
fn what_the_person_writes_there_is_left_alone() {
    // They begin an answer, she writes, they send theirs: hers was answered.
    let (news, _, _) = wait(Chat { draft: Some((200, 2400, "Driving, yes")), ..chat(OLD, &[(0, 900, "Are you driving?")]) }, 5500);
    assert_eq!(news, News::Nothing);
    // Nothing is said while they write; what comes after it is new.
    let (news, _, took) = wait(Chat { draft: Some((200, 2400, "On my way")), ..chat(OLD, &[(0, 3000, "Hurry up")]) }, 8000);
    assert!(rows(&news).contains("Hurry up") && !rows(&news).contains("On my way") && took > Duration::from_millis(3000), "{news:?}");
}

#[test]
fn another_page_is_nothing_new_and_back_again_all_is_there() {
    let (news, _, took) = wait(Chat { away: Some((400, 3000)), ..chat(OLD, &[(0, 1500, "Are you driving?")]) }, 9000);
    assert!(rows(&news).contains("Are you driving?") && !rows(&news).contains("Headline"), "{news:?}");
    assert!(took >= Duration::from_millis(3000), "{took:?}");
}

#[test]
fn who_wrote_to_nobody_waits_for_nobody() {
    // It said something to them, and then looked at the chat in front for hours.
    let idea = "say \"How about a quick chess game?\"\nwait new";
    let (out, told, _, took) = run(chat(OLD, &[]), Room::new(&[(6000, "stop")]), "surprise me with a song or a game", &[idea, idea]);
    assert!(out.as_ref().unwrap().message.contains("quick chess game") && told.len() <= 2 && took < Duration::from_secs(4), "{told:#?}");
    // Without a word it is told so, and goes on.
    let (_, told, _, took) = run(chat(OLD, &[]), Room::new(&[(6000, "stop")]), "surprise me with a song or a game", &[&["wait new"][..], &["ask \"A song or a game?\""; 12]].concat());
    assert!(told[1].contains("nothing new will come") && took < Duration::from_secs(4), "{told:#?}");
}
