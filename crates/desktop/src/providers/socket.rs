//! One connection to OpenAI, kept open for the whole task. The server remembers the
//! conversation on it, so a turn sends only what is new and the answer starts sooner.
//! Nothing is stored there (`store: false`): when the connection ends, the next turn sends
//! everything again. Whatever goes wrong here, the plain request in `openai.rs` still works.
#![cfg_attr(target_os = "android", allow(dead_code))]
use super::{Result, EARLY, PATIENCE};
use crate::engine::session::Gate;
use serde_json::{json, Value};
use std::{net::TcpStream, time::{Duration, Instant}};
use tungstenite::{client::IntoClientRequest, http::HeaderValue, stream::MaybeTlsStream, Message, WebSocket};

/// The server closes a connection after an hour.
const LIFE: Duration = Duration::from_secs(55 * 60);
/// Earlier screenshots stay in the server's memory and cost time: start over after a few.
const PICTURES: usize = 4;

type Wire = WebSocket<MaybeTlsStream<TcpStream>>;

pub(super) struct Socket {
    url: String,
    key: String,
    wire: Option<(Wire, Instant)>,
    /// The last answer the server remembers, and how much of the history it covers.
    last: Option<(String, usize)>,
    /// A reply that was not read to its end.
    open: bool,
    pictures: usize,
    failed: bool,
}

fn quiet(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(io) if matches!(io.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut))
}

/// An answer that ended on the way. Asking again is worth it at once.
fn broke_off(why: &str) -> Result<bool> {
    crate::providers::failure::record(Some(crate::providers::failure::Failure { network: true, retry_after: Some(0), ..Default::default() }));
    Err(why.into())
}

/// A message of the chat history in the form this route takes.
pub(super) fn item(m: &Value) -> Value {
    let role = m["role"].as_str().unwrap_or("user");
    let kind = if role == "assistant" { "output_text" } else { "input_text" };
    let content = match &m["content"] {
        Value::Array(parts) => parts.iter().map(|p| match p["image_url"]["url"].as_str() {
            Some(url) => json!({"type":"input_image","image_url":url,"detail":p["image_url"]["detail"].as_str().unwrap_or("high")}),
            None => json!({"type":kind,"text":p["text"]}),
        }).collect(),
        text => vec![json!({"type":kind,"text":text})],
    };
    json!({"type":"message","role":role,"content":content})
}

impl Socket {
    pub(super) fn new(base: &str, key: &str) -> Self {
        Self { url: format!("{}/responses", base.trim_end_matches('/').replacen("http", "ws", 1)), key: key.into(),
            wire: None, last: None, open: false, pictures: 0, failed: false }
    }
    /// The permission changes every hour; the open connection keeps the one it began with.
    pub(super) fn with_key(&mut self, key: &str) { if self.key != key { self.key = key.into(); } }
    /// False once this route turned out not to work here.
    pub(super) fn usable(&self) -> bool { !self.failed }
    /// May earlier screenshots stay in the history? They are in the server's memory anyway,
    /// until there are too many: then the conversation is told again without them.
    pub(super) fn keeps_pictures(&mut self) -> bool {
        if self.failed || self.last.is_none() { return false; }
        if self.pictures >= PICTURES { self.forget(); return false; }
        true
    }
    /// The history was cut: the server's memory of it no longer fits.
    pub(super) fn forget(&mut self) { self.last = None; self.pictures = 0; }

    fn connect(&mut self) -> Result<()> {
        if self.wire.as_ref().is_some_and(|(_, born)| born.elapsed() < LIFE) { return Ok(()); }
        self.wire = None;
        self.forget();
        self.open = false;
        let mut req = self.url.as_str().into_client_request().map_err(|e| e.to_string())?;
        let mut auth = HeaderValue::from_str(&format!("Bearer {}", self.key)).map_err(|_| "The key has characters that cannot be sent".to_string())?;
        auth.set_sensitive(true);
        req.headers_mut().insert("authorization", auth);
        let (ws, _) = tungstenite::connect(req).map_err(|e| crate::providers::redact::scrub(e.to_string()))?;
        let _ = match ws.get_ref() {
            MaybeTlsStream::Plain(s) => s.set_read_timeout(Some(Duration::from_millis(10))),
            #[cfg(feature = "realtime")]
            MaybeTlsStream::Rustls(s) => { let _ = s.sock.set_nodelay(true); s.sock.set_read_timeout(Some(Duration::from_millis(10))) }
            _ => Ok(()),
        };
        self.wire = Some((ws, Instant::now()));
        Ok(())
    }
    fn send(&mut self, v: &Value) -> Result<()> {
        let (ws, _) = self.wire.as_mut().ok_or("not connected")?;
        ws.send(Message::text(v.to_string())).map_err(|e| crate::providers::redact::scrub(e.to_string()))
    }
    fn next(&mut self) -> Result<Option<Value>> {
        let (ws, _) = self.wire.as_mut().ok_or("not connected")?;
        match ws.read() {
            Ok(Message::Text(t)) => Ok(serde_json::from_str(&t).ok()),
            Ok(Message::Close(_)) => Err("The connection was closed".into()),
            Ok(_) => Ok(None),
            Err(e) if quiet(&e) => Ok(None),
            Err(e) => Err(crate::providers::redact::scrub(e.to_string())),
        }
    }
    /// Connect and hand over the instructions, before there is anything to ask.
    pub(super) fn warm(&mut self, base: &Value, history: &[Value]) {
        if self.failed || self.last.is_some() || super::limit::reached() || self.connect().is_err() { return; }
        let mut body = base.clone();
        body["type"] = json!("response.create");
        body["generate"] = json!(false);
        body["input"] = history.iter().map(item).collect();
        if self.send(&body).is_ok() { self.open = true; self.last = Some((String::new(), history.len())); }
    }
    /// Read a reply that nobody waited for to its end, so the next one can build on it.
    fn settle(&mut self, gate: &dyn Gate) -> Result<()> {
        let begun = Instant::now();
        while self.open {
            if let Err(e) = gate.check() { self.wire = None; self.open = false; self.forget(); return Err(e); }
            match self.next() {
                Ok(Some(ev)) => match ev["type"].as_str().unwrap_or_default() {
                    "response.completed" | "response.incomplete" => {
                        self.open = false;
                        let id = ev["response"]["id"].as_str().unwrap_or_default().to_owned();
                        if let Some(l) = self.last.as_mut() { l.0 = id; }
                    }
                    "error" | "response.failed" => { self.open = false; self.forget(); }
                    _ => {}
                },
                Ok(None) if begun.elapsed() < Duration::from_secs(4) => {}
                _ => { self.wire = None; self.open = false; self.forget(); }
            }
        }
        if self.last.as_ref().is_some_and(|l| l.0.is_empty()) { self.last = None; }
        Ok(())
    }

    /// Ask with this history. Ok(false): nothing was received, use the plain request.
    /// `on` gets every event and may return `EARLY` to stop reading.
    pub(super) fn ask(&mut self, base: &Value, history: &[Value], gate: &dyn Gate, on: &mut dyn FnMut(&Value) -> Result<()>) -> Result<bool> {
        for attempt in 0..2 {
            gate.check()?;
            if self.connect().is_err() { self.failed = attempt > 0; continue; }
            self.settle(gate)?;
            let has_picture = history.last().is_some_and(|m| m["content"].is_array());
            let from = self.last.as_ref().filter(|l| l.1 <= history.len());
            let mut body = base.clone();
            body["type"] = json!("response.create");
            body["input"] = history[from.map_or(0, |l| l.1)..].iter().map(item).collect();
            if let Some((id, _)) = from { body["previous_response_id"] = json!(id); }
            if self.wire.is_none() || self.send(&body).is_err() { self.wire = None; continue; }
            self.pictures += usize::from(has_picture);
            self.open = true;
            let (mut heard, mut any) = (Instant::now(), false);
            let limit = PATIENCE.lock().unwrap_or_else(|e| e.into_inner()).with(&body);
            // What a model says to itself before the answer comes as a message of its own: no command.
            let (mut aside, mut remarks) = (Value::Null, String::new());
            let again = loop {
                if let Err(e) = gate.check() { self.wire = None; self.forget(); return Err(e); }
                let ev = match self.next() {
                    Ok(Some(ev)) => ev,
                    Ok(None) if heard.elapsed() < limit => continue,
                    // Lost in the middle of a reply that already ran: that is for the caller.
                    r => { if r.is_ok() { PATIENCE.lock().unwrap_or_else(|e| e.into_inner()).lost(); } self.wire = None; self.forget(); if any { return broke_off("The AI provider stopped answering. Check the connection and try again."); } break true; }
                };
                let kind = ev["type"].as_str().unwrap_or_default();
                // "Created" and "in progress" come at once, also when nothing follows.
                if !["response.created", "response.in_progress", "response.queued"].contains(&kind) { PATIENCE.lock().unwrap_or_else(|e| e.into_inner()).heard(heard.elapsed()); }
                heard = Instant::now();
                match kind {
                    "error" | "response.failed" => {
                        self.open = false;
                        self.forget();
                        // Forgotten there, or something it does not take: say it all the plain way,
                        // which also explains limits and rejected keys properly.
                        if any { return broke_off("The AI provider stopped in the middle of its answer. Try again."); }
                        self.failed = attempt > 0;
                        break true;
                    }
                    "response.output_item.added" if ev["item"]["type"] == "message" => {
                        if ev["item"]["phase"] == "commentary" { aside = ev["output_index"].clone(); }
                        // Two answers are two lines.
                        else if any { let _ = on(&json!({"delta":"\n"})); }
                    }
                    "response.output_text.delta" if !aside.is_null() && ev["output_index"] == aside => {
                        remarks.push_str(ev["delta"].as_str().unwrap_or_default());
                        continue;
                    }
                    "response.completed" | "response.incomplete" => {
                        self.open = false;
                        // It said nothing else: then that was the answer.
                        if !any && !remarks.is_empty() { let _ = on(&json!({"delta":remarks})); }
                        // The reply itself is the next message of the history.
                        self.last = ev["response"]["id"].as_str().map(|id| (id.to_owned(), history.len() + 1));
                        on(&ev)?;
                        return Ok(true);
                    }
                    _ => {}
                }
                if kind == "response.output_text.delta" {
                    any = true;
                    if let Err(e) = on(&ev) {
                        if e == EARLY { self.last = Some((String::new(), history.len() + 1)); } else { self.wire = None; self.forget(); }
                        return Err(e);
                    }
                }
            };
            if again && self.failed { break; }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, sync::{Arc, Mutex}, thread};
    struct Go;
    impl Gate for Go {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }
    type Seen = Arc<Mutex<Vec<Value>>>;
    /// A server that answers each request with the next script: events, or "close".
    fn server(scripts: Vec<Vec<Value>>) -> (String, Seen) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen: Seen = Default::default();
        let log = seen.clone();
        thread::spawn(move || {
            let mut scripts = scripts.into_iter();
            for stream in listener.incoming() {
                let mut ws = tungstenite::accept(stream.unwrap()).unwrap();
                'talk: while let Ok(m) = ws.read() {
                    let Message::Text(t) = m else { continue };
                    log.lock().unwrap().push(serde_json::from_str(&t).unwrap());
                    let Some(script) = scripts.next() else { break };
                    for ev in script {
                        if ev == "close" { let _ = ws.close(None); let _ = ws.flush(); break 'talk; }
                        if ws.send(Message::text(ev.to_string())).is_err() { break 'talk; }
                    }
                }
            }
        });
        (base, seen)
    }
    fn reply(id: &str, text: &str) -> Vec<Value> {
        vec![json!({"type":"response.created"}), json!({"type":"response.output_text.delta","delta":text}), json!({"type":"response.completed","response":{"id":id}})]
    }
    fn said(role: &str, text: &str) -> Value { json!({"role":role,"content":text}) }
    fn turn(s: &mut Socket, history: &mut Vec<Value>, words: &str) -> Result<Option<String>> {
        history.push(said("user", words));
        let mut text = String::new();
        let got = s.ask(&json!({"model":"m","store":false}), history, &Go, &mut |ev| { text.push_str(ev["delta"].as_str().unwrap_or_default()); Ok(()) })?;
        if got { history.push(said("assistant", &text)); }
        Ok(got.then_some(text))
    }

    #[test]
    fn a_turn_sends_only_what_is_new() {
        let (base, seen) = server(vec![vec![json!({"type":"response.completed","response":{"id":"r0"}})], reply("r1", "click 1"), reply("r2", "done")]);
        let mut s = Socket::new(&base, "k");
        let mut h = vec![said("system", "rules")];
        s.warm(&json!({"model":"m"}), &h);
        assert_eq!(turn(&mut s, &mut h, "one").unwrap().unwrap(), "click 1");
        assert_eq!(turn(&mut s, &mut h, "two").unwrap().unwrap(), "done");
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0]["generate"], false);
        for (i, before, words) in [(1, "r0", "one"), (2, "r1", "two")] {
            assert_eq!(seen[i]["previous_response_id"], before);
            assert_eq!(seen[i]["input"].as_array().unwrap().len(), 1);
            assert_eq!(seen[i]["input"][0]["content"][0]["text"], words);
        }
    }
    /// "I'll open the first one." and then "click 1" are two messages, and only one of them is a command.
    #[test]
    fn what_it_says_to_itself_is_no_command() {
        let starts = |i: u64, phase: &str| json!({"type":"response.output_item.added","output_index":i,"item":{"type":"message","phase":phase}});
        let says = |i: u64, text: &str| json!({"type":"response.output_text.delta","output_index":i,"delta":text});
        let end = || json!({"type":"response.completed","response":{"id":"r"}});
        let (base, _) = server(vec![
            vec![starts(1, "commentary"), says(1, "Click the first one."), starts(2, "final_answer"), says(2, "click"), says(2, " 1"), end()],
            vec![starts(1, "commentary"), says(1, "click 2"), end()],
            vec![starts(1, "final_answer"), says(1, "click 3"), starts(2, "final_answer"), says(2, "done"), end()],
        ]);
        let mut s = Socket::new(&base, "k");
        let mut h = vec![said("system", "rules")];
        for answer in ["click 1", "click 2", "click 3\ndone"] { assert_eq!(turn(&mut s, &mut h, "go").unwrap().unwrap(), answer); }
    }
    #[test]
    fn a_forgotten_conversation_is_told_again() {
        let (base, seen) = server(vec![reply("r1", "a"), vec![json!({"type":"error","error":{"code":"previous_response_not_found"}})], reply("r2", "b")]);
        let mut s = Socket::new(&base, "k");
        let mut h = vec![said("system", "rules")];
        turn(&mut s, &mut h, "one").unwrap();
        assert_eq!(turn(&mut s, &mut h, "two").unwrap().unwrap(), "b");
        let seen = seen.lock().unwrap();
        assert!(seen[2]["previous_response_id"].is_null());
        assert_eq!(seen[2]["input"].as_array().unwrap().len(), 4);
        assert_eq!(seen[2]["input"][2]["content"][0]["type"], "output_text");
    }
    #[test]
    fn a_dropped_connection_is_made_again() {
        let (base, seen) = server(vec![reply("r1", "a"), vec![json!("close")], reply("r2", "b")]);
        let mut s = Socket::new(&base, "k");
        let mut h = vec![said("system", "rules")];
        turn(&mut s, &mut h, "one").unwrap();
        assert_eq!(turn(&mut s, &mut h, "two").unwrap().unwrap(), "b");
        assert_eq!(seen.lock().unwrap()[2]["input"].as_array().unwrap().len(), 4);
    }
    /// It took the request and says nothing more: asked again after a few seconds, not after twenty.
    #[test]
    fn a_request_that_got_lost_is_asked_again_soon() {
        let (base, seen) = server(vec![vec![json!({"type":"response.created"})], reply("r1", "click 1")]);
        let (mut s, begun, mut text) = (Socket::new(&base, "k"), Instant::now(), String::new());
        let got = s.ask(&json!({"model":"m","reasoning":{"effort":"none"}}), &[said("user", "one")], &Go, &mut |ev| { text.push_str(ev["delta"].as_str().unwrap_or_default()); Ok(()) });
        assert!(got.unwrap() && text == "click 1" && seen.lock().unwrap().len() == 2);
        assert!((3..14).contains(&begun.elapsed().as_secs()), "{:?}", begun.elapsed());
    }
    #[test]
    fn a_reply_left_early_is_built_on() {
        let (base, seen) = server(vec![vec![json!({"type":"response.output_text.delta","delta":"done"}), json!({"type":"response.output_text.delta","delta":" more"}), json!({"type":"response.completed","response":{"id":"r1"}})], reply("r2", "b")]);
        let mut s = Socket::new(&base, "k");
        let mut h = vec![said("system", "rules"), said("user", "one")];
        let r = s.ask(&json!({"model":"m"}), &h, &Go, &mut |_| Err(EARLY.into()));
        assert_eq!(r.unwrap_err(), EARLY);
        h.push(said("assistant", "done"));
        assert_eq!(turn(&mut s, &mut h, "two").unwrap().unwrap(), "b");
        assert_eq!(seen.lock().unwrap()[1]["previous_response_id"], "r1");
    }
    #[test]
    fn what_it_cannot_do_is_left_to_the_plain_request() {
        // Refused twice (a limit, a rejected key): the plain way explains why.
        let no = || vec![json!({"type":"error","error":{"code":"insufficient_quota"}})];
        let (base, _) = server(vec![no(), no()]);
        let mut s = Socket::new(&base, "k");
        assert_eq!(turn(&mut s, &mut vec![said("system", "rules")], "one").unwrap(), None);
        assert!(!s.usable());
        // Nobody there at all.
        let mut s = Socket::new("http://127.0.0.1:9/v1", "k");
        s.warm(&json!({}), &[]);
        assert_eq!(turn(&mut s, &mut vec![], "one").unwrap(), None);
        assert!(!s.usable());
        // Cut off in the middle of a reply whose first steps already ran: never run them twice.
        let (base, _) = server(vec![vec![json!({"type":"response.output_text.delta","delta":"click 1\n"}), json!("close")]]);
        let mut s = Socket::new(&base, "k");
        assert!(turn(&mut s, &mut vec![], "one").is_err());
    }
    #[test]
    fn a_few_pictures_are_kept_then_dropped() {
        let (base, seen) = server((0..9).map(|i| reply(&format!("r{i}"), "a")).collect());
        let mut s = Socket::new(&base, "k");
        let mut h = vec![said("system", "rules")];
        turn(&mut s, &mut h, "start").unwrap();
        for i in 0..PICTURES {
            assert!(s.keeps_pictures(), "{i}");
            h.push(json!({"role":"user","content":[{"type":"image_url","image_url":{"url":"data:x","detail":"high"}},{"type":"text","text":"look"}]}));
            assert!(s.ask(&json!({"model":"m"}), &h, &Go, &mut |_| Ok(())).unwrap());
            h.push(said("assistant", "a"));
        }
        assert_eq!(seen.lock().unwrap()[1]["input"][0]["content"][0]["type"], "input_image");
        assert!(!s.keeps_pictures());
        turn(&mut s, &mut h, "next").unwrap();
        assert!(seen.lock().unwrap().last().unwrap()["previous_response_id"].is_null());
    }
}
