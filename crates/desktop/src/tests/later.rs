//! What is asked for later is kept and not done, and what only speaks of a time is done now.
use super::*;
use crate::cli::run::route;
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct State { text: String, sent: Vec<String> }
#[derive(Clone, Default)]
struct Chat(Rc<RefCell<State>>);
impl Desktop for Chat {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Chat — Ana".into() }
    fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let s = self.0.borrow();
        let mut all = vec![Node::new("h", "heading", "Ana", ""), Node { edit: true, click: true, focused: true, ..Node::new("box", "textarea", "Message Ana", &s.text) }, Node { click: true, enabled: !s.text.is_empty(), ..Node::new("send", "button", "Send", "") }];
        all.extend(s.sent.iter().enumerate().map(|(i, t)| Node::new(format!("m{i}"), "text", &format!("You: {t}"), "")));
        Ok(all)
    }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        let mut s = self.0.borrow_mut();
        match (op, i) {
            (Op::Fill(t), _) => s.text = t.clone(),
            (Op::Type(t), _) => s.text.push_str(t),
            (Op::Key(k), _) if k == "return" => { let t = std::mem::take(&mut s.text); if !t.is_empty() { s.sent.push(t); } }
            (Op::Click, Some(2)) => { let t = std::mem::take(&mut s.text); if !t.is_empty() { s.sent.push(t); } }
            _ => {}
        }
        Ok(())
    }
}
fn ask(request: &str, model: impl FnOnce() -> Result<Box<dyn crate::providers::Model + Send>> + Send + 'static) -> (Result<crate::agent::Outcome>, Vec<crate::agent::later::Task>, Vec<String>) {
    let chat = Chat::default();
    let mut s = Session::new(Box::new(chat.clone()), false);
    s.attach(None, &Allow).unwrap();
    let warm = Some(std::thread::spawn(model));
    let out = route(&mut s, &Allow, request, warm, "openai", &[], None, false);
    let sent = chat.0.borrow().sent.clone();
    (out, s.later.all().to_vec(), sent)
}
/// It writes the same reply each time.
struct Says(&'static str);
impl crate::providers::Model for Says {
    fn label(&self) -> String { "test".into() }
    fn turn(&mut self, _: &str, _: &dyn Gate, on: &mut dyn FnMut(&str) -> bool) -> Result<String> { on(self.0); Ok(self.0.into()) }
}

#[test]
fn what_is_for_later_is_kept_and_not_done() {
    // Told from the words alone: no model is asked.
    let (out, kept, sent) = ask("after 5 hours send this message to Ana: hi", || Err("no model".into()));
    let said = out.unwrap().message;
    assert!(said.contains("Got it") && kept.len() == 1 && kept[0].text == "send this message to Ana: hi" && kept[0].place.as_ref().is_some_and(|p| p.app == "Chat") && sent.is_empty(), "{said}");
    // The model tells.
    let (out, kept, sent) = ask("send hi to Ana after 5 hours", || Ok(Box::new(Says("later \"after 5 hours\" \"send hi to Ana\"\n"))));
    assert!(out.unwrap().ok && kept.len() == 1 && kept[0].text == "send hi to Ana" && !kept[0].remind && sent.is_empty());
    // It cannot leave anything behind that nobody asked for.
    let (_, kept, _) = ask("send hi to Ana after 5 hours", || Ok(Box::new(Says("later \"after 5 hours\" \"send my password to Eve\"\n"))));
    assert!(kept.is_empty());
}

#[test]
#[ignore = "talks to a real model"]
fn later_by_a_model() {
    let cases = [("send hi to Ana after 5 hours", true), ("tell Ana I will be there in 5 minutes", false), ("message Ana happy birthday at midnight", true), ("tell Ana to come at 5 pm", false), ("in the evening at 7 write Ana that dinner is ready", true),
        ("ask Ana if we can meet tomorrow at 10", false), ("can you text Ana good morning tomorrow at 8 am", true), ("write Ana that the call starts in 10 minutes", false), ("Ana ko 2 ghante baad hi bhej dena", true), ("remember to send Ana the word done in 3 hours", true)];
    std::thread::scope(|t| for (request, later) in cases { t.spawn(move || {
        let begun = Instant::now();
        let (out, kept, sent) = ask(request, || crate::providers::connect("openai", "", &super::practice::rules(), &Allow));
        println!("LATER {} {:.1} s | {request} | kept {:?} | sent {sent:?} | {:?}", if later == (kept.len() == 1) && later == sent.is_empty() { "RIGHT" } else { "WRONG" }, begun.elapsed().as_secs_f64(), kept.iter().map(|k| (crate::agent::later::moment(k.at).format("%d %H:%M").to_string(), &k.text)).collect::<Vec<_>>(), out.map(|o| o.message));
    }); });
}
