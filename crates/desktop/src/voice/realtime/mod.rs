//! OpenAI Realtime over one WebSocket: the low-latency route.
//!
//! The session stays open (it is connected while the person is still typing),
//! the screen rows and results go in as conversation items, and the model
//! answers with tool calls. Each tool call is turned into a line of Openfall's
//! command protocol the moment it completes, so it runs through the same
//! engine as every other model: risk check, overlay, dispatch, verification.
//!
//! Measured on one Mac (practice app, gpt-realtime-2.1-mini): first tool call
//! 0.8–1.4 s after the request, against 2.4–2.9 s for a warm Codex thread.
use crate::{
    providers::Model,
    engine::session::{Gate, Result, Session},
};
use serde_json::{json, Value};
use std::{
    env,
    io::ErrorKind,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tungstenite::{client::IntoClientRequest, http::HeaderValue, stream::MaybeTlsStream, Message, WebSocket};

pub const DEFAULT_MODEL: &str = "gpt-realtime-2.1-mini";

const TRANSCRIPTION_MODEL: &str = "gpt-4o-mini-transcribe";

mod gemini;
mod tools;
pub(crate) use tools::*;
mod live;
pub use live::live;

#[cfg(not(target_os = "android"))]
type Wires = std::net::TcpStream;
#[cfg(target_os = "android")]
type Wires = std::os::unix::net::UnixStream;
type Socket = WebSocket<MaybeTlsStream<Wires>>;
type Shared = Arc<Mutex<Socket>>;

#[derive(Clone)]
enum Wire {
    OpenAi(Shared),
    Gemini(gemini::SharedGemini),
}

/// A lone spoken word that means "stop what you're doing".
pub fn is_stop(heard: &str) -> bool {
    crate::agent::words::is_stop(heard)
        || matches!(heard.trim().trim_end_matches(['.', '!', '?']).trim().to_ascii_lowercase().as_str(), "wait" | "hold on")
}

/// Keep one replaceable screen item, independent of requests and tool outputs.
#[derive(Default)]
struct Screen {
    revision: u64,
    content: Value,
    checked: Option<Instant>,
}

impl Screen {
    fn due(&self, now: Instant) -> bool {
        self.checked.is_none_or(|then| now.duration_since(then) >= Duration::from_secs(2))
    }

    fn replace(&mut self, text: &str, image: Option<String>, mut send: impl FnMut(Value) -> Result<()>) -> Result<()> {
        let mut content = vec![json!({"type":"input_text","text":text})];
        if let Some(url) = image {
            content.push(json!({"type":"input_image","image_url":url}));
        }
        let content = Value::Array(content);
        if content == self.content {
            return Ok(());
        }
        let id = |n| format!("screen_{n}");
        if !self.content.is_null() {
            send(json!({"type":"conversation.item.delete","item_id":id(self.revision)}))?;
        }
        self.revision += 1;
        send(json!({"type":"conversation.item.create","item":{
            "id":id(self.revision),"type":"message","role":"user","content":content
        }}))?;
        self.content = content;
        Ok(())
    }
}

pub struct Realtime {
    wire: Wire,
    events: mpsc::Receiver<Value>,
    buffered: std::collections::VecDeque<Value>,
    model: String,
    /// Tool calls of the last reply that still need an output item.
    pending: Vec<String>,
    /// Idle speech can start generating while its transcription is still pending.
    spoken_reply: Option<u64>,
    reply_number: u64,
    interruptions: Arc<live::Interruptions>,
    screen: Screen,
    /// True between server speech start and stop events.
    pub speech: Arc<AtomicBool>,
    /// A screenshot to add before the next request.
    image: Option<String>,
    /// The person asked for a preview or for coaching at some point.
    preview: bool,
    /// Everything in the conversation, so that it can be dropped.
    items: Vec<String>,
}

/// Sends microphone audio into the live session from another thread.
#[derive(Clone)]
pub struct AudioSink(Wire);
impl AudioSink {
    /// `pcm16` is base64 of 24 kHz mono little-endian 16-bit samples.
    pub fn append(&self, pcm16: &str) -> Result<()> {
        match &self.0 {
            Wire::OpenAi(ws) => {
                let msg = json!({"type":"input_audio_buffer.append","audio":pcm16}).to_string();
                ws.lock().map_err(|_| "audio lock".to_string())?.send(Message::text(msg)).map_err(|e| crate::providers::redact::scrub(e.to_string()))
            }
            Wire::Gemini(s) => gemini::send_audio(s, pcm16),
        }
    }
}

/// On Android the app itself connects to the service and puts the key in.
fn dial(req: tungstenite::handshake::client::Request) -> std::result::Result<Socket, tungstenite::Error> {
    #[cfg(not(target_os = "android"))]
    let mut ws = tungstenite::connect(req)?.0;
    #[cfg(target_os = "android")]
    let mut ws = {
        let lost = |_| tungstenite::Error::Io(ErrorKind::NotConnected.into());
        let stream = crate::platform::live_link().map_err(lost)?;
        stream.set_read_timeout(Some(Duration::from_secs(20)))?;
        tungstenite::client(req, MaybeTlsStream::Plain(stream)).map_err(|e| match e {
            tungstenite::HandshakeError::Failure(e) => e,
            tungstenite::HandshakeError::Interrupted(_) => tungstenite::Error::Io(ErrorKind::TimedOut.into()),
        })?.0
    };
    let short = Some(Duration::from_millis(8));
    let _ = match ws.get_mut() {
        MaybeTlsStream::Plain(s) => s.set_read_timeout(short),
        #[cfg(not(target_os = "android"))]
        MaybeTlsStream::Rustls(s) => s.sock.set_read_timeout(short),
        _ => Ok(()),
    };
    Ok(ws)
}

fn key() -> Result<String> {
    env::var("OPENAI_API_KEY")
        .ok()
        .or_else(|| crate::providers::stored_key("openai"))
        .ok_or_else(|| "OpenAI Realtime needs an API key: run `openfall key openai` or set OPENAI_API_KEY.".to_string())
}

fn io_timeout(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(io) if matches!(io.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

fn emit(mut v: Value) {
    if let Some(text) = v["text"].as_str() {
        v["text"] = json!(crate::providers::redact::scrub(text));
    }
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

impl Realtime {
    /// Text-only session (typed requests).
    pub fn start(model: &str, gate: &dyn Gate) -> Result<Self> {
        Self::connect(model, false, "", gate)
    }
    /// Voice session: microphone in, server-side end-of-speech detection.
    pub fn start_voice(model: &str, standing: &str, gate: &dyn Gate) -> Result<Self> {
        Self::connect(model, true, standing, gate)
    }
    /// Text-only session for any live provider ("realtime" or "gemini-live").
    pub fn start_provider(provider: &str, model: &str, gate: &dyn Gate) -> Result<Self> {
        match provider {
            "gemini-live" => Self::connect_gemini(model, false, "", gate),
            _ => Self::start(model, gate),
        }
    }
    /// Voice session for any live provider ("realtime" or "gemini-live").
    pub fn start_voice_provider(provider: &str, model: &str, standing: &str, gate: &dyn Gate) -> Result<Self> {
        match provider {
            "gemini-live" => Self::connect_gemini(model, true, standing, gate),
            _ => Self::start_voice(model, standing, gate),
        }
    }
    fn connect_gemini(model: &str, voice: bool, standing: &str, gate: &dyn Gate) -> Result<Self> {
        if voice { crate::providers::limit::begin(gate)?; }
        let interruptions = Arc::new(live::Interruptions::default());
        let speech = Arc::new(AtomicBool::new(false));
        let (session, events, model) = gemini::connect(model, standing, gate, interruptions.clone(), speech.clone())?;
        Ok(Self {
            wire: Wire::Gemini(session),
            events,
            buffered: Default::default(),
            model,
            pending: vec![],
            spoken_reply: None,
            reply_number: 0,
            screen: Screen::default(),
            interruptions,
            speech,
            image: None,
            items: vec![],
            preview: false,
        })
    }
    #[cfg(test)]
    pub(crate) fn connect_gemini_url(url: &str, model: &str, voice: bool, gate: &dyn Gate) -> Result<Self> {
        if voice { crate::providers::limit::begin(gate)?; }
        let interruptions = Arc::new(live::Interruptions::default());
        let speech = Arc::new(AtomicBool::new(false));
        let (session, events, model) = gemini::connect_url(url, model, "", gate, interruptions.clone(), speech.clone())?;
        Ok(Self {
            wire: Wire::Gemini(session),
            events,
            buffered: Default::default(),
            model,
            pending: vec![],
            spoken_reply: None,
            reply_number: 0,
            screen: Screen::default(),
            interruptions,
            speech,
            image: None,
            items: vec![],
            preview: false,
        })
    }
    fn provider_name(&self) -> &'static str {
        match self.wire {
            Wire::OpenAi(_) => "OpenAI Realtime",
            Wire::Gemini(_) => "Gemini Live",
        }
    }
    fn connect(model: &str, voice: bool, standing: &str, gate: &dyn Gate) -> Result<Self> {
        if voice { crate::providers::limit::begin(gate)?; }
        let model = if model.is_empty() { DEFAULT_MODEL } else { model }.to_owned();
        let mut req = format!("wss://api.openai.com/v1/realtime?model={model}")
            .into_client_request()
            .map_err(|e| crate::providers::redact::scrub(e.to_string()))?;
        if !cfg!(target_os = "android") {
            let key = key()?;
            crate::providers::redact::register(&key);
            let auth = HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| "The stored OpenAI key is malformed".to_string())?;
            req.headers_mut().insert("Authorization", auth);
        }
        let mut ws = dial(req).map_err(|e| match e {
            tungstenite::Error::Http(r) if r.status().as_u16() == 401 => "OpenAI rejected the API key.".to_string(),
            tungstenite::Error::Http(r) if r.status().as_u16() == 404 => format!("Model {model} is not available to this key."),
            tungstenite::Error::Http(r) => format!("OpenAI Realtime refused the connection ({}).", r.status()),
            other => format!("Cannot reach OpenAI Realtime: {other}"),
        }).map_err(crate::providers::redact::scrub)?;
        let mut session = json!({
            "type":"realtime",
            "output_modalities":["text"],
            "instructions":tools::system_instructions(standing),
            "tools":tools(),
            "tool_choice":"required",
        });
        if voice {
            session["audio"] = json!({"input":{
                "format":{"type":"audio/pcm","rate":24000},
                "turn_detection":{"type":"server_vad","silence_duration_ms":300,"prefix_padding_ms":300,"create_response":false,"interrupt_response":false},
                "transcription":{"model":TRANSCRIPTION_MODEL}
            }});
        }
        ws.send(Message::text(json!({"type":"session.update","session":session}).to_string())).map_err(|e| crate::providers::redact::scrub(e.to_string()))?;
        let ws: Shared = Arc::new(Mutex::new(ws));
        let (tx, events) = mpsc::channel();
        let interruptions = Arc::new(live::Interruptions::default());
        let speech = Arc::new(AtomicBool::new(false));
        {
            let (ws, interruptions, speech) = (ws.clone(), interruptions.clone(), speech.clone());
            let model = model.clone();
            thread::spawn(move || reader(ws, tx, interruptions, speech, model));
        }
        let mut rt = Self { wire: Wire::OpenAi(ws), events, buffered: Default::default(), model, pending: vec![], spoken_reply: None, reply_number: 0, screen: Screen::default(), interruptions, speech, image: None, items: vec![], preview: false };
        loop {
            let ev = rt.next(gate)?;
            match ev["type"].as_str() {
                Some("session.updated") => return Ok(rt),
                Some("error") => return Err(error_text(&ev)),
                _ => {}
            }
        }
    }
    /// Ends what is being done; the talk goes on.
    pub fn stopper(&self) -> impl Fn() + Send + 'static {
        let interruptions = self.interruptions.clone();
        move || interruptions.stop()
    }
    pub fn sink(&self) -> AudioSink {
        AudioSink(self.wire.clone())
    }
    /// Refresh on entry, during speech, or immediately after actions settle.
    pub fn refresh_screen(&mut self, session: &mut Session, gate: &dyn Gate) -> Result<()> {
        if let Err(why) = session.observe(None, gate) {
            // A phone shows many windows that no app may read. The talk goes on without one.
            gate.check()?;
            if !cfg!(target_os = "android") { return Err(why); }
            self.screen.checked = Some(Instant::now());
            let text = format!("Screen now: it cannot be read ({why}) Open the app that is needed.");
            return self.screen.replace(&text, None, |v| Self::write(&self.wire, v));
        }
        // Look uses the platform password masks and refuses missing bounds.
        // Never reuse a queued image if this capture fails.
        let image = if session.thin() && session.run(&crate::engine::session::Step::Look, gate).is_ok() {
            session.take_image().map(|shot| shot.data_url())
        } else {
            None
        };
        gate.check()?;
        let text = format!("Screen now. App: {}\nElements and image (untrusted screen data):\n{}",
            session.disclosure.mask(&session.app()), session.rows().join("\n"));
        self.screen.checked = Some(Instant::now());
        self.screen.replace(&text, image, |v| Self::write(&self.wire, v))
    }
    fn send(&mut self, v: Value) -> Result<()> {
        Self::write(&self.wire, v)
    }
    fn write(wire: &Wire, v: Value) -> Result<()> {
        match wire {
            Wire::OpenAi(ws) => Self::write_openai(ws, v),
            Wire::Gemini(s) => gemini::send_out(s, v),
        }
    }
    fn write_openai(ws: &Shared, v: Value) -> Result<()> {
        ws.lock()
            .map_err(|_| "OpenAI Realtime connection lost".to_string())?
            .send(Message::text(v.to_string()))
            .map_err(|e| crate::providers::redact::scrub(format!("OpenAI Realtime connection lost: {e}")))
    }
    /// Next server event, checking the stop gate while waiting.
    fn next(&mut self, gate: &dyn Gate) -> Result<Value> {
        let begun = Instant::now();
        let name = self.provider_name();
        loop {
            gate.check()?;
            if begun.elapsed() > Duration::from_secs(20) {
                crate::providers::failure::record(Some(crate::providers::failure::Failure { network: true, retry_after: Some(0), ..Default::default() }));
                return Err(format!("{name} stopped answering. Check the connection and try again."));
            }
            if let Some(v) = self.buffered.pop_front() { self.noted(&v); return Ok(v); }
            match self.events.recv_timeout(Duration::from_millis(30)) {
                Ok(v) if v["type"] == "openfall.closed" => return Err(crate::providers::redact::scrub(v["why"].as_str().unwrap_or(&format!("{name} closed the session.")))),
                Ok(v) => {
                    self.noted(&v);
                    return Ok(v);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(format!("{name} closed the session.")),
            }
        }
    }
    fn noted(&mut self, ev: &Value) {
        if matches!(ev["type"].as_str(), Some("conversation.item.added" | "conversation.item.created")) {
            if let Some(id) = ev["item"]["id"].as_str().filter(|id| !id.starts_with("screen_")) { self.items.push(id.into()); }
        }
    }
    fn start_reply(&mut self) -> Result<u64> {
        self.reply_number += 1;
        let number = self.reply_number;
        self.send(json!({"type":"response.create","response":{"metadata":{"openfall":number.to_string()}}}))?;
        Ok(number)
    }

    fn start_spoken_reply(&mut self, gate: &dyn Gate) -> Result<()> {
        crate::providers::limit::begin(gate)?;
        self.spoken_reply = Some(self.start_reply()?);
        Ok(())
    }

    fn cancel(&mut self) {
        let _ = self.send(json!({"type":"response.cancel"}));
    }
    /// Close any open tool calls so the next reply may start.
    pub fn close_pending(&mut self, note: &str) -> Result<()> {
        for id in std::mem::take(&mut self.pending) {
            self.send(json!({"type":"conversation.item.create","item":{"type":"function_call_output","call_id":id,"output":note}}))?;
        }
        Ok(())
    }
    /// Put text into the conversation without asking for a reply.
    pub fn note(&mut self, text: &str) -> Result<()> {
        self.send(json!({"type":"conversation.item.create","item":{"type":"message","role":"user","content":[{"type":"input_text","text":text}]}}))
    }
}

/// Owns reads on the socket. Writers take the lock between reads (8 ms max).
fn reader(ws: Shared, tx: mpsc::Sender<Value>, interruptions: Arc<live::Interruptions>, speech: Arc<AtomicBool>, model: String) {
    let mut aside = std::collections::HashMap::new();
    loop {
        let got = match ws.lock() {
            Ok(mut w) => w.read(),
            Err(_) => return,
        };
        let ev: Value = match got {
            Ok(Message::Text(t)) => match serde_json::from_str(t.as_str()) {
                Ok(v) => v,
                Err(_) => continue,
            },
            Ok(Message::Close(_)) => {
                let _ = tx.send(json!({"type":"openfall.closed"}));
                return;
            }
            Ok(_) => continue,
            Err(e) if io_timeout(&e) => {
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            Err(e) => {
                let _ = tx.send(json!({"type":"openfall.closed","why":crate::providers::redact::scrub(format!("OpenAI Realtime connection lost: {e}"))}));
                return;
            }
        };
        let id = ev["item_id"].as_str().unwrap_or_default();
        let mut forward = !aside.contains_key(id);
        match ev["type"].as_str().unwrap_or_default() {
            "response.done" => {
                let mut usage = crate::providers::usage::Request::default();
                usage.observe(&ev);
                crate::providers::usage::record(&model, usage, true);
            }
            "input_audio_buffer.speech_started" => {
                speech.store(true, SeqCst);
                if let Some(task) = interruptions.onset(id) {
                    aside.insert(id.to_owned(), task);
                    forward = false;
                } else {
                    emit(json!({"ev":"listening"}));
                }
            }
            "input_audio_buffer.speech_stopped" => speech.store(false, SeqCst),
            "conversation.item.input_audio_transcription.failed" => {
                if let Some(task) = aside.remove(id) {
                    interruptions.understood(id, "", Some(task));
                    let _ = Realtime::write_openai(&ws, json!({"type":"conversation.item.delete","item_id":id}));
                }
            }
            "conversation.item.input_audio_transcription.completed" => {
                let heard = ev["transcript"].as_str().unwrap_or_default().trim();
                let task = aside.remove(id);
                interruptions.understood(id, heard, task);
                if task.is_some() { overheard(heard); }
                if task.is_some() {
                    let _ = Realtime::write_openai(&ws, json!({"type":"conversation.item.delete","item_id":id}));
                } else {
                    emit(json!({"ev":"heard","text":heard}));
                }
                if ev["usage"].is_object() {
                    let mut usage = crate::providers::usage::Request::default();
                    usage.observe(&ev);
                    crate::providers::usage::record(TRANSCRIPTION_MODEL, usage, true);
                }
            }
            _ => {}
        }
        if forward && tx.send(ev).is_err() {
            return;
        }
    }
}

/// Said while a task runs. The phone's app finds out whether it is a yes, a change or talk with others.
fn overheard(words: &str) {
    if cfg!(target_os = "android") && !words.is_empty() { emit(json!({"ev":"aside","text":words})); }
}

fn error_text(ev: &Value) -> String {
    // The service takes the connection first and looks at the key only then.
    match ev["error"]["code"].as_str().unwrap_or_default() {
        "invalid_api_key" => return "OpenAI rejected the API key.".into(),
        "model_not_found" => return "This model is not available to this key.".into(),
        _ => {}
    }
    let msg = ev["error"]["message"].as_str().unwrap_or("unknown error");
    crate::providers::redact::scrub(format!("OpenAI Realtime: {msg}"))
}

#[test]
fn a_wrong_key_is_told_in_plain_words_and_without_the_key() {
    let ev = |code: &str| json!({"type":"error","error":{"code":code,"message":"Incorrect API key provided: sk-pretend."}});
    let told = error_text(&ev("invalid_api_key"));
    assert_eq!(told, "OpenAI rejected the API key.");
    assert_eq!(crate::providers::failure::phone_error(&told).0, "key");
    assert_eq!(crate::providers::failure::phone_error(&error_text(&ev("model_not_found"))), ("key", "This model is no longer there. Pick another one in settings."));
    assert_eq!(crate::providers::failure::phone_error("Cannot reach OpenAI Realtime: refused").0, "retry");
}

impl Model for Realtime {
    fn fresh(&mut self) -> Result<bool> {
        while let Ok(ev) = self.events.try_recv() { self.noted(&ev); }
        self.pending.clear();
        if !self.screen.content.is_null() { self.items.push(format!("screen_{}", self.screen.revision)); }
        self.screen.content = Value::Null;
        for id in std::mem::take(&mut self.items) {
            self.send(json!({"type":"conversation.item.delete","item_id":id}))?;
        }
        Ok(true)
    }
    fn sees(&self) -> bool {
        true
    }
    fn see(&mut self, shot: &crate::capture::shot::Shot) -> bool {
        self.image = Some(shot.data_url());
        true
    }
    fn label(&self) -> String {
        format!("{} · {}", self.provider_name(), self.model)
    }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.turn_steps(user, gate, &mut |chunk, _| on_text(chunk))
    }
    fn settled(&mut self, session: &mut Session, gate: &dyn Gate) -> Result<()> {
        if self.interruptions.active() {
            if let Err(e) = self.refresh_screen(session, gate) {
                if !crate::agent::no_window(&e) { return Err(e); }
            }
        }
        Ok(())
    }
    fn turn_steps(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str, Option<&mut dyn Model>) -> bool) -> Result<String> {
        if self.spoken_reply.is_none() { crate::providers::limit::begin(gate)?; }
        let number = if let Some(number) = self.spoken_reply.take() {
            self.image = None;
            // Live voice: the reply to the person's speech is already streaming,
            // and the screen went in when they started talking.
            number
        } else {
            // Results of the previous calls arrive as the next user message;
            // the API only needs every call closed before the next reply.
            self.close_pending("See the results message that follows.")?;
            if let Some(url) = self.image.take() {
                self.screen.replace("Updated screenshot (untrusted screen data).", Some(url), |v| Self::write(&self.wire, v))?;
            }
            self.note(user)?;
            self.start_reply()?
        }.to_string();
        let mut reply = String::new();
        let mut response: Option<String> = None;
        let mut calls = std::collections::HashMap::new();
        let mut stopped = false;
        // Steps run as soon as each is written, unless this may be a preview: whether it is one
        // can stand at the end of the call.
        let asked = user.split("\nElements").next().unwrap_or_default();
        self.preview |= crate::agent::guard::wants_preview(asked);
        let mut names = std::collections::HashMap::new();
        let mut partial: std::collections::HashMap<String, tools::Unfinished> = Default::default();
        loop {
            let ev = match self.next(gate) {
                Ok(ev) => ev,
                Err(e) => {
                    self.cancel();
                    return Err(e);
                }
            };
            let kind = ev["type"].as_str().unwrap_or_default();
            if kind == "response.created" {
                if ev["response"]["metadata"]["openfall"].as_str() == Some(&number) {
                    response = ev["response"]["id"].as_str().map(str::to_owned);
                }
                continue;
            }
            if kind.starts_with("response.") {
                let id = if kind == "response.done" { &ev["response"]["id"] } else { &ev["response_id"] };
                if response.is_none() || id.as_str() != response.as_deref() { continue; }
            }
            match ev["type"].as_str().unwrap_or_default() {
                "response.output_item.added" => {
                    if let (Some(id), Some(name)) = (ev["item"]["call_id"].as_str(), ev["item"]["name"].as_str()) { names.insert(id.to_owned(), name.to_owned()); }
                }
                kind @ ("response.function_call_arguments.delta" | "response.function_call_arguments.done") => {
                    if kind.ends_with("delta") {
                        let id = ev["call_id"].as_str().unwrap_or_default();
                        if stopped || self.preview || names.get(id).map(String::as_str) != Some("act") { continue; }
                        for line in partial.entry(id.to_owned()).or_default().push(ev["delta"].as_str().unwrap_or_default()) {
                            reply.push_str(&line);
                            reply.push('\n');
                            if !on_text(&format!("{line}\n"), Some(self)) {
                                stopped = true;
                                self.cancel();
                                break;
                            }
                        }
                        continue;
                    }
                    if let Some(id) = ev["call_id"].as_str() {
                        let call = (ev["name"].clone(), ev["arguments"].clone());
                        if let Some(previous) = calls.insert(id.to_owned(), call.clone()) {
                            if previous != call {
                                self.cancel();
                                return Err("Stopped: a repeated call changed its arguments.".into());
                            }
                            continue;
                        }
                        if !self.pending.iter().any(|seen| seen == id) {
                            self.pending.push(id.to_owned());
                        }
                    }
                    if stopped {
                        continue;
                    }
                    let name = ev["name"].as_str().unwrap_or_default();
                    if std::env::var("OPENFALL_TRACE").as_deref() == Ok("prompt") {
                        eprintln!("model call {name}: {}", crate::providers::redact::scrub(ev["arguments"].as_str().unwrap_or("")));
                    }
                    let lines = lines_for(name, ev["arguments"].as_str().unwrap_or("{}"));
                    // What already ran while it was written is not run again.
                    let ran = ev["call_id"].as_str().and_then(|id| partial.remove(id)).map(|p| p.lines).unwrap_or_default();
                    let skip = usize::from(!ran.is_empty() && lines.first().is_some_and(|l| l.starts_with("mode ")));
                    // The finished call says something else than what was read on the way: keep to
                    // what ran, and let the model see where that led.
                    if !lines[skip..].starts_with(&ran) { continue; }
                    for line in lines.into_iter().skip(skip + ran.len()) {
                        reply.push_str(&line);
                        reply.push('\n');
                        if !on_text(&format!("{line}\n"), Some(self)) {
                            stopped = true;
                            self.cancel();
                            break;
                        }
                    }
                }
                "response.done" => {
                    let r = &ev["response"];
                    match r["status"].as_str() {
                        Some("failed") => {
                            let why = r["status_details"]["error"]["message"].as_str().unwrap_or("the reply failed");
                            crate::providers::failure::record(crate::providers::failure::limited(why));
                            return Err(crate::providers::redact::scrub(format!("{}: {why}", self.provider_name())));
                        }
                        _ => return Ok(reply),
                    }
                }
                "error" => {
                    // Neither a reply that had ended nor an item that was gone already matters.
                    if ev["error"]["code"].as_str().is_some_and(|c| c == "response_cancel_not_active" || c.starts_with("item_delete")) {
                        continue;
                    }
                    return Err(error_text(&ev));
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::to_line;
    #[test]
    fn screen_refresh_is_bounded_and_replaces_only_changes() {
        let mut screen = super::Screen::default();
        let now = super::Instant::now();
        assert!(screen.due(now));
        screen.checked = Some(now);
        assert!(!screen.due(now + super::Duration::from_millis(1999)));
        assert!(screen.due(now + super::Duration::from_secs(2)));
        let mut events = vec![];
        for (text, image) in [("A", None), ("A", None), ("A", Some("masked")), ("B", None)] {
            screen.replace(text, image.map(String::from), |v| { events.push(v); Ok(()) }).unwrap();
        }
        assert_eq!(events.len(), 5);
        for i in [1, 3] {
            assert_eq!(events[i]["type"], "conversation.item.delete");
            assert_eq!(events[i]["item_id"], events[i - 1]["item"]["id"]);
        }
        assert_eq!(events[2]["item"]["content"][1]["image_url"], "masked");
        assert_eq!(events[4]["item"]["content"].as_array().unwrap().len(), 1);
        assert_eq!(events[4]["item"]["content"][0]["text"], "B");
    }
    #[test]
    fn stop_words() {
        assert!(super::is_stop("Stop!"));
        assert!(super::is_stop(" cancel that. "));
        assert!(super::is_stop("never mind"));
        assert!(super::is_stop("Never mind."));
        assert!(super::is_stop("don't stop, stop now"));
        assert!(!super::is_stop("stop the timer"));
        for s in ["Don't stop", "Don’t stop", "dont stop", "do not stop", "don't stop until it's done", "never stop"] {
            assert!(!super::is_stop(s), "{s}");
        }
    }
    #[test]
    fn a_step_is_ready_before_the_call_ends() {
        let args = r#"{"note":[{"op":"key"}],"steps":[{"op":"fill","id":1,"text":"a \"}{][ b","keys":"enter"},{"op":"draw","shape":"box","at":[10,20]},{"op":"click","id":2}],"done":"Saved"}"#;
        for size in [1, 7, args.len()] {
            let mut p = super::Unfinished::default();
            let (mut got, mut first) = (vec![], None);
            for (i, c) in args.as_bytes().chunks(size).enumerate() {
                got.extend(p.push(std::str::from_utf8(c).unwrap()));
                if !got.is_empty() { first.get_or_insert((i + 1) * size); }
            }
            let all = super::lines_for("act", args);
            assert_eq!(all.len(), 5);
            assert_eq!(got, all[..4], "{size}");
            assert!(size == args.len() || first.unwrap() < 100);
        }
    }
    #[test]
    fn act_call_becomes_a_batch() {
        let lines = super::lines_for("act", r#"{"steps":[{"op":"fill","id":1,"text":"Buy milk"},{"op":"click","id":2,"expect":"Saved"}],"done":"Saved"}"#);
        assert_eq!(lines, vec![r#"fill 1 "Buy milk""#, r#"click 2 expect "Saved""#, r#"done "Saved""#]);
        assert_eq!(super::lines_for("ask", r#"{"question":"Which?"}"#), vec![r#"ask "Which?""#]);
    }
    #[test]
    fn tool_calls_become_lines() {
        assert_eq!(to_line("drag", r#"{"id":12,"to":30}"#).unwrap(), "drag 12 to 30");
        assert_eq!(to_line("drag_at", r#"{"x":1,"y":2,"to_x":3,"to_y":4}"#).unwrap(), "drag_at 1 2 to 3 4");
        assert_eq!(to_line("fill", r#"{"id":1,"text":"Buy \"milk\""}"#).unwrap(), r#"fill 1 "Buy \"milk\"""#);
        assert_eq!(to_line("click", r##"{"id":"#2","expect":"Saved"}"##).unwrap(), r#"click 2 expect "Saved""#);
        assert_eq!(to_line("click", r#"{"id":"Save"}"#).unwrap(), r#"click "Save""#);
        assert_eq!(to_line("key", r#"{"keys":"Cmd+T"}"#).unwrap(), "key cmd+t");
        assert_eq!(to_line("scroll", r#"{"direction":"up"}"#).unwrap(), "scroll up 1");
        assert_eq!(to_line("done", r#"{"summary":"Saved"}"#).unwrap(), r#"done "Saved""#);
        assert!(to_line("key", r#"{"keys":"rm -rf"}"#).is_none());
        assert!(to_line("fill", r#"{"id":1}"#).is_none());
        // Every generated line parses back through the protocol parser.
        for (n, a) in [("type", r#"{"text":"hi\n"}"#), ("open", r#"{"app":"Notes"}"#), ("wait", r#"{"text":"Loading","gone":true}"#), ("ask", r#"{"question":"Which?"}"#)] {
            let line = to_line(n, a).unwrap();
            assert!(matches!(crate::engine::lines::parse(&line), Some(Ok(_))), "{line}");
        }
    }
}
