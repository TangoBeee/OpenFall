//! Google Gemini Live over one WebSocket, translated to and from the OpenAI Realtime
//! events that `mod.rs` and `live.rs` already speak.
use super::{emit, io_timeout, live, tools, Socket};
use crate::engine::session::{Gate, Result};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    env,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tungstenite::{
    client::IntoClientRequest,
    protocol::frame::coding::CloseCode,
    stream::MaybeTlsStream,
    Message,
};

pub const DEFAULT_MODEL: &str = "gemini-live-1";

const ENDPOINT: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
const REJECT_NOTE: &str = "not for you, nothing was done";
const ROOM_TALK_NOTE: &str = "those words were not for you; go on with the task";
const ROOM_TALK_MAX_RETRIES: u8 = 2;
const DEFERRED_NOTE: &str = "See the results message that follows.";
const RECONNECT_LIMIT: usize = 3;
const RECONNECT_WINDOW: Duration = Duration::from_secs(60);
const AUDIO_PAUSE: Duration = Duration::from_secs(1);
const VIDEO_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
struct HeldCall {
    id: String,
    name: String,
    args: Value,
    synthetic: bool,
}

#[derive(Default, Debug)]
pub(crate) struct Step {
    /// Synthetic OpenAI-shaped events to deliver to `live.rs` / `turn_steps`.
    pub events: Vec<Value>,
    /// Gemini wire messages to write back to the WebSocket.
    pub wire: Vec<Value>,
    /// Server asked to reconnect within this duration (already minus 1 s safety margin).
    pub go_away: Option<Duration>,
}

fn parse_time_left(ga: &Value) -> Duration {
    let Some(s) = ga["timeLeft"].as_str() else {
        return Duration::ZERO;
    };
    let secs = s
        .trim()
        .strip_suffix('s')
        .and_then(|n| n.trim().parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
        .unwrap_or(0.0);
    Duration::from_secs_f64((secs - 1.0).max(0.0))
}

/// Remove JSON Schema keywords that Gemini's functionDeclarations reject.
pub(crate) fn clean_schema(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, val) in map {
                if matches!(k.as_str(), "additionalProperties" | "$ref" | "oneOf") {
                    continue;
                }
                if k == "type" {
                    if let Some(arr) = val.as_array() {
                        let chosen = arr
                            .iter()
                            .find(|t| t.as_str() == Some("string"))
                            .or_else(|| arr.first())
                            .cloned()
                            .unwrap_or_else(|| json!("string"));
                        out.insert(k.clone(), chosen);
                        continue;
                    }
                }
                out.insert(k.clone(), clean_schema(val));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(clean_schema).collect()),
        _ => v.clone(),
    }
}

pub(crate) fn function_declarations() -> Vec<Value> {
    tools()
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            json!({
                "name": t["name"],
                "description": t["description"],
                "parameters": clean_schema(&t["parameters"]),
                "behavior": "BLOCKING",
            })
        })
        .collect()
}

pub(crate) fn setup_message(model: &str, resume_handle: Option<&str>, thinking: bool, standing: &str) -> Value {
    let model = if model.is_empty() { DEFAULT_MODEL } else { model };
    let full_model = if model.starts_with("models/") {
        model.to_owned()
    } else {
        format!("models/{model}")
    };
    let mut gen_cfg = json!({"responseModalities": ["AUDIO"]});
    if thinking {
        gen_cfg["thinkingConfig"] = json!({"thinkingLevel": "MINIMAL"});
    }
    let resumption = match resume_handle {
        Some(h) if !h.is_empty() => json!({"handle": h}),
        _ => json!({}),
    };
    json!({
        "setup": {
            "model": full_model,
            "generationConfig": gen_cfg,
            "systemInstruction": {"parts": [{"text": tools::system_instructions(standing)}]},
            "tools": [{"functionDeclarations": function_declarations()}],
            "realtimeInputConfig": {
                "automaticActivityDetection": {
                    "silenceDurationMs": 500,
                    "prefixPaddingMs": 20
                },
                "activityHandling": "NO_INTERRUPTION"
            },
            "inputAudioTranscription": {},
            "outputAudioTranscription": {},
            "contextWindowCompression": {"slidingWindow": {}},
            "sessionResumption": resumption
        }
    })
}

/// Pure state machine translating between OpenAI Realtime events and Gemini Live frames.
pub(crate) struct Translator {
    turn_id: u64,
    response_id: u64,
    synth_id: u64,
    current_item_id: Option<String>,
    speech_started: bool,
    committed: bool,
    transcript_done: bool,
    saw_input_transcription: bool,
    input_transcript: String,
    output_transcript: String,
    had_tool_call: bool,
    typed_turn: bool,
    post_finish: bool,
    requested_reply: Option<String>,
    active_response: Option<String>,
    reply_had_call: bool,
    last_reply_text: Option<String>,
    note_pending_create: bool,
    /// The loop's message, kept back until it asks for the reply: the service answers at once, and
    /// an answer in between could not be told from one to words in the room.
    pending_note: Vec<Value>,
    saw_room_talk_in_reply: bool,
    room_talk_retries: u8,
    held_calls: Vec<HeldCall>,
    held_done: bool,
    turn_cancelled: bool,
    cancelled_call_ids: HashSet<String>,
    real_call_names: HashMap<String, String>,
    deferred_responses: Vec<(String, String)>,
    last_video: Option<Instant>,
    last_audio: Option<Instant>,
    audio_stream_ended: bool,
    pub resumption_handle: Option<String>,
}

impl Default for Translator {
    fn default() -> Self {
        Self {
            turn_id: 0,
            response_id: 0,
            synth_id: 0,
            current_item_id: None,
            speech_started: false,
            committed: false,
            transcript_done: false,
            saw_input_transcription: false,
            input_transcript: String::new(),
            output_transcript: String::new(),
            had_tool_call: false,
            typed_turn: false,
            post_finish: false,
            requested_reply: None,
            active_response: None,
            reply_had_call: false,
            last_reply_text: None,
            note_pending_create: false,
            pending_note: vec![],
            saw_room_talk_in_reply: false,
            room_talk_retries: 0,
            held_calls: vec![],
            held_done: false,
            turn_cancelled: false,
            cancelled_call_ids: HashSet::new(),
            real_call_names: HashMap::new(),
            deferred_responses: vec![],
            last_video: None,
            last_audio: None,
            audio_stream_ended: false,
            resumption_handle: None,
        }
    }
}

impl Translator {
    fn ensure_item_id(&mut self) -> String {
        if let Some(id) = &self.current_item_id {
            return id.clone();
        }
        self.turn_id += 1;
        let id = format!("gturn_{}", self.turn_id);
        self.current_item_id = Some(id.clone());
        id
    }

    fn reset_turn_for_speech(&mut self, wire: &mut Vec<Value>) {
        self.reject_held(wire);
        self.current_item_id = None;
        self.speech_started = false;
        self.committed = false;
        self.transcript_done = false;
        self.saw_input_transcription = false;
        self.input_transcript.clear();
        self.output_transcript.clear();
        self.had_tool_call = false;
        self.typed_turn = false;
        self.post_finish = false;
        self.held_done = false;
        self.turn_cancelled = false;
    }

    fn reject_held(&mut self, wire: &mut Vec<Value>) {
        let mut responses = vec![];
        for call in std::mem::take(&mut self.held_calls) {
            if !call.synthetic && !self.cancelled_call_ids.remove(&call.id) {
                self.real_call_names.remove(&call.id);
                responses.push(json!({
                    "id": call.id,
                    "name": call.name,
                    "response": {"result": REJECT_NOTE}
                }));
            }
        }
        if !responses.is_empty() {
            wire.push(json!({"toolResponse": {"functionResponses": responses}}));
        }
    }

    fn reject_call(&mut self, id: &str, name: &str, wire: &mut Vec<Value>) {
        if self.cancelled_call_ids.remove(id) {
            return;
        }
        self.real_call_names.remove(id);
        wire.push(json!({
            "toolResponse": {
                "functionResponses": [{
                    "id": id,
                    "name": name,
                    "response": {"result": REJECT_NOTE}
                }]
            }
        }));
    }

    fn emit_response_created(&mut self, openfall_num: &str, events: &mut Vec<Value>) -> String {
        if let Some(id) = &self.active_response {
            return id.clone();
        }
        self.response_id += 1;
        let id = format!("gresp_{}", self.response_id);
        self.active_response = Some(id.clone());
        events.push(json!({
            "type": "response.created",
            "response": {"id": id, "metadata": {"openfall": openfall_num}}
        }));
        id
    }

    fn emit_call(&mut self, resp_id: &str, call: &HeldCall, events: &mut Vec<Value>) {
        self.reply_had_call = true;
        events.push(json!({
            "type": "response.output_item.added",
            "response_id": resp_id,
            "item": {"call_id": call.id, "name": call.name}
        }));
        events.push(json!({
            "type": "response.function_call_arguments.done",
            "response_id": resp_id,
            "call_id": call.id,
            "name": call.name,
            "arguments": call.args.to_string()
        }));
    }

    fn finish_active_response(&mut self, status: &str, events: &mut Vec<Value>) {
        if let Some(resp_id) = self.active_response.take() {
            self.requested_reply = None;
            self.reply_had_call = false;
            self.saw_room_talk_in_reply = false;
            self.room_talk_retries = 0;
            self.last_reply_text = None;
            events.push(json!({
                "type": "response.done",
                "response": {"id": resp_id, "status": status}
            }));
        }
    }

    /// True when no reply or call bookkeeping is open, so reconnecting is seamless.
    pub(crate) fn quiet_for_reconnect(&self) -> bool {
        self.active_response.is_none()
            && self.requested_reply.is_none()
            && !self.note_pending_create
            && self.held_calls.is_empty()
            && self.deferred_responses.is_empty()
    }

    /// Reset connection-bound call ids and recover any open reply after a disconnect.
    pub(crate) fn on_reconnect(&mut self, text_in_outbox: bool) -> Step {
        let mut out = Step::default();
        self.real_call_names.clear();
        self.deferred_responses.clear();
        self.held_calls.clear();
        self.held_done = false;
        self.cancelled_call_ids.clear();
        self.output_transcript.clear();
        self.post_finish = false;
        self.turn_cancelled = false;
        self.saw_room_talk_in_reply = false;
        self.room_talk_retries = 0;
        if self.active_response.is_some() || self.requested_reply.is_some() {
            if self.reply_had_call {
                self.finish_active_response("completed", &mut out.events);
            } else if !text_in_outbox {
                if let Some(text) = &self.last_reply_text {
                    if !text.is_empty() {
                        out.wire.push(json!({"realtimeInput": {"text": text}}));
                    }
                }
            }
        } else if self.note_pending_create {
            // Not sent yet: it goes out with the request for the reply, as plain text, because the
            // new connection does not know the old calls.
            self.pending_note = self.last_reply_text.iter().map(|text| json!({"realtimeInput": {"text": text}})).collect();
        }
        out
    }

    fn finalize_transcript(&mut self, allow_empty_fail: bool, events: &mut Vec<Value>) {
        if self.typed_turn || self.transcript_done {
            return;
        }
        let text = self.input_transcript.trim().to_owned();
        if text.is_empty() && !allow_empty_fail {
            // Tool call arrived before any inputTranscription: commit the turn so
            // live.rs can wait in Speech::resolve for the late transcript.
            let id = self.ensure_item_id();
            if !self.speech_started {
                self.speech_started = true;
                events.push(json!({"type": "input_audio_buffer.speech_started", "item_id": id}));
            }
            if !self.committed {
                self.committed = true;
                events.push(json!({"type": "input_audio_buffer.speech_stopped", "item_id": id}));
                events.push(json!({"type": "input_audio_buffer.committed", "item_id": id}));
            }
            return;
        }
        if text.is_empty() && !self.saw_input_transcription && !self.speech_started && !self.had_tool_call {
            // Unsolicited model chatter (e.g. after "Finished.") with no user speech.
            return;
        }
        let id = self.ensure_item_id();
        if !self.speech_started {
            self.speech_started = true;
            events.push(json!({"type": "input_audio_buffer.speech_started", "item_id": id}));
        }
        if !self.committed {
            self.committed = true;
            events.push(json!({"type": "input_audio_buffer.speech_stopped", "item_id": id}));
            events.push(json!({"type": "input_audio_buffer.committed", "item_id": id}));
        }
        self.transcript_done = true;
        if text.is_empty() {
            events.push(json!({"type": "conversation.item.input_audio_transcription.failed", "item_id": id}));
        } else {
            if self.requested_reply.is_none() {
                self.last_reply_text = Some(text.clone());
            }
            events.push(json!({
                "type": "conversation.item.input_audio_transcription.completed",
                "item_id": id,
                "transcript": text
            }));
        }
    }

    fn flush_deferred(&mut self, result: &str, wire: &mut Vec<Value>) -> bool {
        let pending = std::mem::take(&mut self.deferred_responses);
        if pending.is_empty() {
            return false;
        }
        let responses: Vec<Value> = pending
            .into_iter()
            .map(|(id, name)| json!({"id": id, "name": name, "response": {"result": result}}))
            .collect();
        wire.push(json!({"toolResponse": {"functionResponses": responses}}));
        true
    }

    /// Translate one outgoing OpenAI-shaped message from `mod.rs` / `AudioSink`.
    pub(crate) fn translate_out(&mut self, msg: &Value, now: Instant) -> Step {
        let mut out = Step::default();
        match msg["type"].as_str().unwrap_or_default() {
            "input_audio_buffer.append" => {
                if let Some(audio) = msg["audio"].as_str() {
                    self.last_audio = Some(now);
                    self.audio_stream_ended = false;
                    out.wire.push(json!({
                        "realtimeInput": {
                            "audio": {"data": audio, "mimeType": "audio/pcm;rate=24000"}
                        }
                    }));
                }
            }
            "conversation.item.delete" => {}
            "conversation.item.create" => {
                let item = &msg["item"];
                match item["type"].as_str().unwrap_or_default() {
                    "function_call_output" => {
                        let id = item["call_id"].as_str().unwrap_or_default();
                        let output = item["output"].as_str().unwrap_or_default();
                        let Some(name) = self.real_call_names.remove(id) else {
                            // Synthetic call (from outputTranscription) or already cancelled.
                            return out;
                        };
                        if output == DEFERRED_NOTE {
                            self.deferred_responses.push((id.to_owned(), name));
                        } else {
                            if output == "Finished." {
                                self.post_finish = true;
                                self.typed_turn = false;
                            }
                            out.wire.push(json!({
                                "toolResponse": {
                                    "functionResponses": [{
                                        "id": id,
                                        "name": name,
                                        "response": {"result": output}
                                    }]
                                }
                            }));
                        }
                    }
                    "message" => {
                        let is_screen = item["id"].as_str().is_some_and(|id| id.starts_with("screen_"));
                        let content = item["content"].as_array();
                        if is_screen {
                            for part in content.into_iter().flatten() {
                                match part["type"].as_str().unwrap_or_default() {
                                    "input_text" => {
                                        if let Some(text) = part["text"].as_str() {
                                            let marked = format!("Screen now (replaces every earlier screen)\n{text}");
                                            out.wire.push(json!({"realtimeInput": {"text": marked}}));
                                        }
                                    }
                                    "input_image" => {
                                        if let Some(url) = part["image_url"].as_str() {
                                            let due = self.last_video.is_none_or(|t| now.duration_since(t) >= VIDEO_INTERVAL);
                                            if due {
                                                let data = url.split_once("base64,").map_or(url, |(_, b)| b);
                                                self.last_video = Some(now);
                                                out.wire.push(json!({
                                                    "realtimeInput": {
                                                        "video": {"data": data, "mimeType": "image/jpeg"}
                                                    }
                                                }));
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        } else {
                            let text: String = content
                                .into_iter()
                                .flatten()
                                .filter(|p| p["type"] == "input_text")
                                .filter_map(|p| p["text"].as_str())
                                .collect::<Vec<_>>()
                                .join("\n");
                            self.reject_held(&mut out.wire);
                            self.typed_turn = true;
                            self.post_finish = false;
                            self.had_tool_call = false;
                            self.turn_cancelled = false;
                            self.held_done = false;
                            self.output_transcript.clear();
                            if !text.is_empty() {
                                self.last_reply_text = Some(text.clone());
                                self.note_pending_create = true;
                            }
                            let mut note = vec![];
                            if !self.flush_deferred(&text, &mut note) && !text.is_empty() {
                                note.push(json!({"realtimeInput": {"text": text}}));
                            }
                            self.pending_note.append(&mut note);
                        }
                    }
                    _ => {}
                }
            }
            "response.create" => {
                out.wire.append(&mut self.pending_note);
                self.flush_deferred(DEFERRED_NOTE, &mut out.wire);
                let num = msg["response"]["metadata"]["openfall"]
                    .as_str()
                    .unwrap_or("0")
                    .to_owned();
                self.requested_reply = Some(num.clone());
                self.turn_cancelled = false;
                self.reply_had_call = false;
                self.note_pending_create = false;
                self.saw_room_talk_in_reply = false;
                self.room_talk_retries = 0;
                let resp_id = self.emit_response_created(&num, &mut out.events);
                let held = std::mem::take(&mut self.held_calls);
                for call in &held {
                    self.emit_call(&resp_id, call, &mut out.events);
                }
                if self.held_done {
                    self.held_done = false;
                    self.finish_active_response("completed", &mut out.events);
                }
            }
            "response.cancel" => {
                self.turn_cancelled = true;
                self.held_done = false;
                self.note_pending_create = false;
                self.pending_note.clear();
                self.reject_held(&mut out.wire);
                self.finish_active_response("cancelled", &mut out.events);
                self.requested_reply = None;
                self.reply_had_call = false;
                self.saw_room_talk_in_reply = false;
                self.room_talk_retries = 0;
                self.last_reply_text = None;
            }
            _ => {}
        }
        out
    }

    /// Emit `audioStreamEnd` once when microphone audio has paused longer than 1 s.
    pub(crate) fn check_audio_pause(&mut self, now: Instant) -> Option<Value> {
        let last = self.last_audio?;
        if !self.audio_stream_ended && now.duration_since(last) > AUDIO_PAUSE {
            self.audio_stream_ended = true;
            return Some(json!({"realtimeInput": {"audioStreamEnd": true}}));
        }
        None
    }

    /// Translate one incoming Gemini Live JSON message.
    pub(crate) fn translate_in(&mut self, raw: &Value) -> Step {
        let mut out = Step::default();
        if raw.get("setupComplete").is_some() {
            out.events.push(json!({"type": "session.updated"}));
            return out;
        }
        if let Some(upd) = raw.get("sessionResumptionUpdate") {
            if upd["resumable"].as_bool() != Some(false) {
                if let Some(h) = upd["newHandle"].as_str().filter(|h| !h.is_empty()) {
                    self.resumption_handle = Some(h.to_owned());
                }
            }
        }
        if let Some(ga) = raw.get("goAway") {
            out.go_away = Some(parse_time_left(ga));
        }
        if let Some(cancel) = raw.get("toolCallCancellation") {
            if let Some(ids) = cancel["ids"].as_array() {
                for id in ids.iter().filter_map(Value::as_str) {
                    self.cancelled_call_ids.insert(id.to_owned());
                    self.real_call_names.remove(id);
                    self.held_calls.retain(|c| c.id != id);
                    self.deferred_responses.retain(|(cid, _)| cid != id);
                }
                if self.active_response.is_some() {
                    self.finish_active_response("cancelled", &mut out.events);
                }
            }
        }
        if let Some(sc) = raw.get("serverContent") {
            if sc["interrupted"].as_bool() == Some(true) {
                self.turn_cancelled = true;
                self.held_calls.clear();
                self.held_done = false;
                self.output_transcript.clear();
                if self.active_response.is_some() {
                    self.finish_active_response("cancelled", &mut out.events);
                } else {
                    self.requested_reply = None;
                }
                // Treat interruption while a reply ran as speech onset for the new turn.
                self.reset_turn_for_speech(&mut out.wire);
                let id = self.ensure_item_id();
                self.speech_started = true;
                out.events.push(json!({"type": "input_audio_buffer.speech_started", "item_id": id}));
            }
            if let Some(it) = sc.get("inputTranscription") {
                if let Some(piece) = it["text"].as_str() {
                    // If the previous spoken turn already finished, this starts a new turn.
                    if self.transcript_done || self.typed_turn || self.post_finish {
                        self.reset_turn_for_speech(&mut out.wire);
                    }
                    self.saw_input_transcription = true;
                    if !self.speech_started && !piece.is_empty() {
                        let id = self.ensure_item_id();
                        self.speech_started = true;
                        out.events.push(json!({"type": "input_audio_buffer.speech_started", "item_id": id}));
                    }
                    self.input_transcript.push_str(piece);
                    if self.requested_reply.is_some() && !self.reply_had_call && !self.input_transcript.trim().is_empty() {
                        self.saw_room_talk_in_reply = true;
                    }
                    // Late transcript arriving after the tool call already committed the turn.
                    if self.committed && !self.transcript_done && self.had_tool_call && !self.input_transcript.trim().is_empty() {
                        let id = self.ensure_item_id();
                        self.transcript_done = true;
                        out.events.push(json!({
                            "type": "conversation.item.input_audio_transcription.completed",
                            "item_id": id,
                            "transcript": self.input_transcript.trim()
                        }));
                    }
                }
            }
            if let Some(ot) = sc.get("outputTranscription") {
                if let Some(piece) = ot["text"].as_str() {
                    if !self.turn_cancelled {
                        self.output_transcript.push_str(piece);
                    }
                }
            }
            let gen_done = sc["generationComplete"].as_bool() == Some(true);
            let turn_done = sc["turnComplete"].as_bool() == Some(true);
            if gen_done || turn_done {
                if self.requested_reply.is_some()
                    && !self.reply_had_call
                    && self.saw_room_talk_in_reply
                    && self.room_talk_retries < ROOM_TALK_MAX_RETRIES
                {
                    self.finalize_transcript(true, &mut out.events);
                    if turn_done {
                        self.output_transcript.clear();
                        self.saw_room_talk_in_reply = false;
                        self.room_talk_retries += 1;
                        self.typed_turn = false;
                        if let Some(text) = &self.last_reply_text {
                            if !text.is_empty() {
                                out.wire.push(json!({"realtimeInput": {"text": text}}));
                            }
                        }
                    }
                    return out;
                }
                if self.post_finish && !self.saw_input_transcription && self.requested_reply.is_none() {
                    self.post_finish = false;
                    self.output_transcript.clear();
                    return out;
                }
                self.finalize_transcript(true, &mut out.events);
                if !self.turn_cancelled && !self.had_tool_call {
                    let spoken = self.output_transcript.trim().to_owned();
                    self.output_transcript.clear();
                    if !spoken.is_empty() {
                        self.synth_id += 1;
                        let call = HeldCall {
                            id: format!("gsynth_{}", self.synth_id),
                            name: "act".into(),
                            args: json!({"steps": [], "done": spoken}),
                            synthetic: true,
                        };
                        if let Some(num) = self.requested_reply.clone() {
                            let resp_id = self.emit_response_created(&num, &mut out.events);
                            self.emit_call(&resp_id, &call, &mut out.events);
                            self.finish_active_response("completed", &mut out.events);
                        } else {
                            self.held_calls.push(call);
                            self.held_done = true;
                        }
                    } else if self.requested_reply.is_some() {
                        let num = self.requested_reply.clone().unwrap();
                        let _ = self.emit_response_created(&num, &mut out.events);
                        self.finish_active_response("completed", &mut out.events);
                    }
                } else if turn_done && self.requested_reply.is_some() && !self.had_tool_call {
                    self.finish_active_response("completed", &mut out.events);
                }
                if turn_done {
                    self.typed_turn = false;
                }
            }
        }
        if let Some(tc) = raw.get("toolCall") {
            let calls: Vec<(String, String, Value)> = tc["functionCalls"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| {
                    let id = c["id"].as_str()?.to_owned();
                    let name = c["name"].as_str()?.to_owned();
                    let args = c.get("args").cloned().unwrap_or_else(|| json!({}));
                    Some((id, name, args))
                })
                .collect();
            if !calls.is_empty() {
                if self.turn_cancelled || (self.post_finish && !self.saw_input_transcription && self.requested_reply.is_none()) {
                    for (id, name, _) in calls {
                        self.reject_call(&id, &name, &mut out.wire);
                    }
                    return out;
                }
                if self.requested_reply.is_some()
                    && !self.reply_had_call
                    && self.saw_room_talk_in_reply
                    && self.room_talk_retries < ROOM_TALK_MAX_RETRIES
                {
                    self.finalize_transcript(false, &mut out.events);
                    self.saw_room_talk_in_reply = false;
                    self.room_talk_retries += 1;
                    let mut responses = vec![];
                    for (id, name, _) in calls {
                        if !self.cancelled_call_ids.remove(&id) {
                            responses.push(json!({
                                "id": id,
                                "name": name,
                                "response": {"result": ROOM_TALK_NOTE}
                            }));
                        }
                    }
                    if !responses.is_empty() {
                        out.wire.push(json!({"toolResponse": {"functionResponses": responses}}));
                    }
                    if let Some(text) = &self.last_reply_text {
                        if !text.is_empty() {
                            out.wire.push(json!({"realtimeInput": {"text": text}}));
                        }
                    }
                    return out;
                }
                self.had_tool_call = true;
                self.finalize_transcript(false, &mut out.events);
                let mut accepted = vec![];
                for (id, name, args) in calls {
                    if self.cancelled_call_ids.remove(&id) {
                        continue;
                    }
                    self.real_call_names.insert(id.clone(), name.clone());
                    accepted.push(HeldCall { id, name, args, synthetic: false });
                }
                if !accepted.is_empty() {
                    if let Some(num) = self.requested_reply.clone() {
                        let resp_id = self.emit_response_created(&num, &mut out.events);
                        for call in &accepted {
                            self.emit_call(&resp_id, call, &mut out.events);
                        }
                        // Gemini pauses until toolResponse, so this response turn is complete.
                        self.finish_active_response("completed", &mut out.events);
                    } else {
                        self.held_calls.extend(accepted);
                        self.held_done = true;
                    }
                }
            }
        }
        out
    }
}

/// Shared socket + translator state for one Gemini Live connection.
pub(crate) struct Session {
    ws: Option<Socket>,
    translator: Translator,
    tx: mpsc::Sender<Value>,
    outbox: VecDeque<Value>,
    text_queued: bool,
    url: String,
    model: String,
    standing: String,
    thinking: bool,
    closed: bool,
}

pub(crate) type SharedGemini = Arc<Mutex<Session>>;

fn key() -> Result<String> {
    env::var("GEMINI_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
        .or_else(|| crate::providers::stored_key("gemini"))
        .ok_or_else(|| "Gemini Live needs an API key: run `openfall key gemini` or set GEMINI_API_KEY.".to_string())
}

fn build_url(base: &str, api_key: &str) -> String {
    crate::providers::redact::register(api_key);
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}key={api_key}")
}

fn set_timeout(ws: &mut Socket) {
    let _ = match ws.get_mut() {
        MaybeTlsStream::Plain(s) => s.set_read_timeout(Some(Duration::from_millis(8))),
        MaybeTlsStream::Rustls(s) => s.sock.set_read_timeout(Some(Duration::from_millis(8))),
        _ => Ok(()),
    };
}

fn open_ws(url: &str) -> Result<Socket> {
    let req = url
        .into_client_request()
        .map_err(|e| crate::providers::redact::scrub(format!("Cannot reach Gemini Live: {e}")))?;
    let (mut ws, _) = tungstenite::connect(req)
        .map_err(|e| match e {
            tungstenite::Error::Http(r) if matches!(r.status().as_u16(), 401 | 403) => "Gemini rejected the API key.".to_string(),
            tungstenite::Error::Http(r) if r.status().as_u16() == 404 => "That Gemini Live model is not available to this key.".to_string(),
            tungstenite::Error::Http(r) => format!("Gemini Live refused the connection ({}).", r.status()),
            other => format!("Cannot reach Gemini Live: {other}"),
        })
        .map_err(crate::providers::redact::scrub)?;
    set_timeout(&mut ws);
    Ok(ws)
}

fn parse_frame(msg: Message) -> Option<Value> {
    match msg {
        Message::Text(t) => serde_json::from_str(t.as_str()).ok(),
        Message::Binary(b) => serde_json::from_slice(&b).ok(),
        _ => None,
    }
}

fn close_reason(code: CloseCode, reason: &str, during_setup: bool) -> String {
    let detail = crate::providers::redact::scrub(reason);
    match u16::from(code) {
        1007 => if detail.is_empty() { "Gemini Live rejected the request (1007).".into() } else { format!("Gemini Live rejected the request (1007): {detail}") },
        1008 if during_setup => "Gemini rejected the API key (1008).".into(),
        1008 => "Gemini Live closed the session after silence (1008).".into(),
        1011 => "Gemini Live limit reached (1011).".into(),
        _ if !detail.is_empty() => format!("Gemini Live closed the session: {detail}"),
        _ => "Gemini Live closed the session.".into(),
    }
}

/// Connect and complete the `setup` handshake, retrying once without `thinkingConfig` on close 1007.
fn handshake(url: &str, model: &str, resume_handle: Option<&str>, thinking: bool, standing: &str, gate: &dyn Gate) -> Result<(Socket, bool)> {
    'attempt: for try_thinking in if thinking { vec![true, false] } else { vec![false] } {
        let mut ws = open_ws(url)?;
        let setup = setup_message(model, resume_handle, try_thinking, standing);
        ws.send(Message::text(setup.to_string()))
            .map_err(|e| crate::providers::redact::scrub(format!("Gemini Live setup failed: {e}")))?;
        let begun = Instant::now();
        loop {
            gate.check()?;
            if begun.elapsed() > Duration::from_secs(20) {
                return Err("Gemini Live stopped answering during setup.".into());
            }
            match ws.read() {
                Ok(Message::Close(frame)) => {
                    let code = frame.as_ref().map_or(CloseCode::Normal, |f| f.code);
                    let why = frame.as_ref().map_or("", |f| f.reason.as_str());
                    if u16::from(code) == 1007 && try_thinking {
                        continue 'attempt;
                    }
                    return Err(close_reason(code, why, true));
                }
                Ok(msg) => {
                    if let Some(v) = parse_frame(msg) {
                        if v.get("setupComplete").is_some() {
                            return Ok((ws, try_thinking));
                        }
                    }
                }
                Err(e) if io_timeout(&e) => thread::sleep(Duration::from_millis(1)),
                Err(e) => return Err(crate::providers::redact::scrub(format!("Gemini Live setup failed: {e}"))),
            }
        }
    }
    Err("Gemini Live setup was refused.".into())
}

pub(crate) fn connect(
    model: &str,
    standing: &str,
    gate: &dyn Gate,
    interruptions: Arc<live::Interruptions>,
    speech: Arc<AtomicBool>,
) -> Result<(SharedGemini, mpsc::Receiver<Value>, String)> {
    let api_key = key()?;
    let url = build_url(ENDPOINT, &api_key);
    connect_url(&url, model, standing, gate, interruptions, speech)
}

pub(crate) fn connect_url(
    url: &str,
    model: &str,
    standing: &str,
    gate: &dyn Gate,
    interruptions: Arc<live::Interruptions>,
    speech: Arc<AtomicBool>,
) -> Result<(SharedGemini, mpsc::Receiver<Value>, String)> {
    let model = if model.is_empty() { DEFAULT_MODEL } else { model }.to_owned();
    let (ws, thinking) = handshake(url, &model, None, true, standing, gate)?;
    let (tx, events) = mpsc::channel();
    let session = Arc::new(Mutex::new(Session {
        ws: Some(ws),
        translator: Translator::default(),
        tx: tx.clone(),
        outbox: VecDeque::new(),
        text_queued: false,
        url: url.to_owned(),
        model: model.clone(),
        standing: standing.to_owned(),
        thinking,
        closed: false,
    }));
    let reader_session = session.clone();
    let reader_model = model.clone();
    thread::spawn(move || reader(reader_session, tx, interruptions, speech, reader_model));
    Ok((session, events, model))
}

fn queue_wire(s: &mut Session, w: Value, note_text: Option<&str>) {
    if w.get("toolResponse").is_some() {
        // Old call ids are unknown after reconnect; preserve any deferred user text instead.
        if let Some(text) = note_text.filter(|t| !t.is_empty()) {
            s.outbox.push_back(json!({"realtimeInput": {"text": text}}));
            s.text_queued = true;
        }
        return;
    }
    s.outbox.push_back(w);
    if note_text.is_some() {
        s.text_queued = true;
    }
}

pub(crate) fn send_out(session: &SharedGemini, msg: Value) -> Result<()> {
    let mut s = session.lock().map_err(|_| "Gemini Live connection lost".to_string())?;
    if s.closed {
        return Err("Gemini Live connection lost".into());
    }
    if msg["type"] == "response.cancel" {
        s.outbox.clear();
        s.text_queued = false;
    }
    // What the loop said for this reply, should it have to wait for a new connection.
    let note_text = (msg["type"] == "response.create" && s.translator.note_pending_create)
        .then(|| s.translator.last_reply_text.clone()).flatten();
    let step = s.translator.translate_out(&msg, Instant::now());
    for ev in step.events {
        let _ = s.tx.send(ev);
    }
    for w in step.wire {
        if let Some(ws) = s.ws.as_mut() {
            if ws.send(Message::text(w.to_string())).is_err() {
                // Socket died before reader noticed: drop it so reader reconnects and flushes outbox.
                s.ws = None;
                queue_wire(&mut s, w, note_text.as_deref());
            }
        } else {
            queue_wire(&mut s, w, note_text.as_deref());
        }
    }
    Ok(())
}

pub(crate) fn send_audio(session: &SharedGemini, pcm16: &str) -> Result<()> {
    let mut s = session.lock().map_err(|_| "audio lock".to_string())?;
    if s.closed {
        return Err("Gemini Live connection lost".into());
    }
    // While reconnecting on goAway/idle close, drop audio quietly so the mic thread stays alive.
    if s.ws.is_none() {
        return Ok(());
    }
    let step = s.translator.translate_out(&json!({"type": "input_audio_buffer.append", "audio": pcm16}), Instant::now());
    for w in step.wire {
        if let Some(ws) = s.ws.as_mut() {
            ws.send(Message::text(w.to_string()))
                .map_err(|e| crate::providers::redact::scrub(format!("Gemini Live connection lost: {e}")))?;
        }
    }
    Ok(())
}

struct ReconnectGate<'a>(&'a SharedGemini);
impl Gate for ReconnectGate<'_> {
    fn check(&self) -> Result<()> {
        if Arc::strong_count(self.0) == 1 {
            Err("Session closed.".into())
        } else {
            Ok(())
        }
    }
    fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
}

fn close_session(session: &SharedGemini, tx: &mpsc::Sender<Value>, why: String) {
    if let Ok(mut s) = session.lock() {
        s.closed = true;
        s.ws = None;
        s.outbox.clear();
        s.text_queued = false;
    }
    let _ = tx.send(json!({"type": "openfall.closed", "why": why}));
}

fn try_reconnect(session: &SharedGemini, attempts: &mut VecDeque<Instant>) -> Result<()> {
    let now = Instant::now();
    while attempts.front().is_some_and(|t| now.duration_since(*t) >= RECONNECT_WINDOW) {
        attempts.pop_front();
    }
    if attempts.len() >= RECONNECT_LIMIT {
        return Err("Gemini Live disconnected and could not reconnect.".into());
    }
    attempts.push_back(now);
    let (url, model, standing, handle, thinking) = {
        let mut s = session.lock().map_err(|_| "Gemini Live connection lost".to_string())?;
        s.ws = None;
        s.outbox.retain(|w| w.get("toolResponse").is_none());
        let text_queued = s.text_queued;
        let step = s.translator.on_reconnect(text_queued);
        for ev in step.events {
            let _ = s.tx.send(ev);
        }
        for w in step.wire {
            s.outbox.push_back(w);
            s.text_queued = true;
        }
        (s.url.clone(), s.model.clone(), s.standing.clone(), s.translator.resumption_handle.clone(), s.thinking)
    };
    let gate = ReconnectGate(session);
    match handshake(&url, &model, handle.as_deref(), thinking, &standing, &gate) {
        Ok((ws, new_thinking)) => {
            let mut s = session.lock().map_err(|_| "Gemini Live connection lost".to_string())?;
            if s.closed {
                return Err("Gemini Live connection lost".into());
            }
            s.ws = Some(ws);
            s.thinking = new_thinking;
            s.text_queued = false;
            while let Some(w) = s.outbox.pop_front() {
                if let Err(e) = s.ws.as_mut().unwrap().send(Message::text(w.to_string())) {
                    s.outbox.push_front(w);
                    s.ws = None;
                    return Err(crate::providers::redact::scrub(format!("Gemini Live connection lost: {e}")));
                }
            }
            Ok(())
        }
        Err(e) => Err(crate::providers::redact::scrub(e)),
    }
}

fn reader(
    session: SharedGemini,
    tx: mpsc::Sender<Value>,
    interruptions: Arc<live::Interruptions>,
    speech: Arc<AtomicBool>,
    model: String,
) {
    let mut aside = HashMap::new();
    let mut reconnects = VecDeque::new();
    let mut go_away_deadline: Option<Instant> = None;
    loop {
        // Nobody uses this session any more: close it, or it would stay open and even reconnect.
        if Arc::strong_count(&session) == 1 {
            if let Ok(mut s) = session.lock() {
                if let Some(ws) = s.ws.as_mut() { let _ = ws.close(None); let _ = ws.flush(); }
            }
            return;
        }
        if let Some(deadline) = go_away_deadline {
            let quiet = session.lock().is_ok_and(|s| s.translator.quiet_for_reconnect());
            if quiet || Instant::now() >= deadline {
                go_away_deadline = None;
                if let Err(why) = try_reconnect(&session, &mut reconnects) {
                    close_session(&session, &tx, why);
                    return;
                }
                continue;
            }
        }
        let got = {
            let Ok(mut s) = session.lock() else { return };
            if s.closed {
                return;
            }
            if s.ws.is_none() {
                None
            } else {
                if let Some(end_msg) = s.translator.check_audio_pause(Instant::now()) {
                    if let Some(ws) = s.ws.as_mut() {
                        let _ = ws.send(Message::text(end_msg.to_string()));
                    }
                }
                Some(s.ws.as_mut().unwrap().read())
            }
        };
        let Some(got) = got else {
            go_away_deadline = None;
            if let Err(why) = try_reconnect(&session, &mut reconnects) {
                close_session(&session, &tx, why);
                return;
            }
            continue;
        };
        let raw: Value = match got {
            Ok(Message::Close(frame)) => {
                let code = frame.as_ref().map_or(CloseCode::Normal, |f| f.code);
                let why = frame.as_ref().map_or("", |f| f.reason.as_str());
                if u16::from(code) != 1007 {
                    go_away_deadline = None;
                    match try_reconnect(&session, &mut reconnects) {
                        Ok(()) => continue,
                        Err(why) => {
                            close_session(&session, &tx, why);
                            return;
                        }
                    }
                }
                close_session(&session, &tx, close_reason(code, why, false));
                return;
            }
            Ok(msg) => match parse_frame(msg) {
                Some(v) => v,
                None => continue,
            },
            Err(e) if io_timeout(&e) => {
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            Err(_) => {
                go_away_deadline = None;
                match try_reconnect(&session, &mut reconnects) {
                    Ok(()) => continue,
                    Err(why) => {
                        close_session(&session, &tx, why);
                        return;
                    }
                }
            }
        };
        if raw["usageMetadata"].is_object() {
            let mut usage = crate::providers::usage::Request::default();
            usage.observe(&raw);
            crate::providers::usage::record(&model, usage, true);
        }
        let step = {
            let Ok(mut s) = session.lock() else { return };
            let step = s.translator.translate_in(&raw);
            for w in &step.wire {
                if let Some(ws) = s.ws.as_mut() {
                    let _ = ws.send(Message::text(w.to_string()));
                }
            }
            step
        };
        if let Some(wait) = step.go_away {
            let deadline = Instant::now() + wait;
            go_away_deadline = Some(go_away_deadline.map_or(deadline, |d| d.min(deadline)));
        }
        for ev in step.events {
            let id = ev["item_id"].as_str().unwrap_or_default();
            let mut forward = !aside.contains_key(id);
            match ev["type"].as_str().unwrap_or_default() {
                "input_audio_buffer.speech_started" => {
                    speech.store(true, SeqCst);
                    if let Some(task) = interruptions.onset(id) {
                        aside.insert(id.to_owned(), task);
                        forward = false;
                    } else {
                        emit(json!({"ev": "listening"}));
                    }
                }
                "input_audio_buffer.speech_stopped" => speech.store(false, SeqCst),
                "conversation.item.input_audio_transcription.failed" => {
                    if let Some(task) = aside.remove(id) {
                        interruptions.understood(id, "", Some(task));
                    }
                }
                "conversation.item.input_audio_transcription.completed" => {
                    let heard = ev["transcript"].as_str().unwrap_or_default().trim();
                    let task = aside.remove(id);
                    interruptions.understood(id, heard, task);
                    if task.is_none() {
                        emit(json!({"ev": "heard", "text": heard}));
                    }
                }
                _ => {}
            }
            if forward && tx.send(ev).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::Model;
    use std::net::TcpListener;
    use tungstenite::protocol::CloseFrame;

    struct Open;
    impl Gate for Open {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }

    fn spawn_server(
        handler: impl FnOnce(TcpListener) + Send + 'static,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("ws://{addr}");
        let handle = thread::spawn(move || handler(listener));
        (url, handle)
    }

    fn read_json(ws: &mut tungstenite::WebSocket<std::net::TcpStream>) -> Value {
        loop {
            match ws.read().unwrap() {
                Message::Text(t) => return serde_json::from_str(t.as_str()).unwrap(),
                Message::Binary(b) => return serde_json::from_slice(&b).unwrap(),
                _ => {}
            }
        }
    }

    #[test]
    fn safety_nothing_runs_before_response_create() {
        let mut tr = Translator::default();
        let s1 = tr.translate_in(&json!({"serverContent":{"inputTranscription":{"text":"delete everything"}}}));
        assert!(s1.events.iter().all(|e| !e["type"].as_str().unwrap_or("").starts_with("response.")));
        let s2 = tr.translate_in(&json!({"toolCall":{"functionCalls":[{"id":"c1","name":"act","args":{"steps":[{"op":"click","id":1}]}}]}}));
        // Transcript committed, but NO response.* event may be emitted before response.create!
        assert!(s2.events.iter().any(|e| e["type"] == "input_audio_buffer.committed"));
        assert!(s2.events.iter().any(|e| e["type"] == "conversation.item.input_audio_transcription.completed"));
        assert!(s2.events.iter().all(|e| !e["type"].as_str().unwrap_or("").starts_with("response.")));
        // Room talk / cancel: held call dropped and answered with REJECT_NOTE.
        let cancel = tr.translate_out(&json!({"type":"response.cancel"}), Instant::now());
        assert!(cancel.events.iter().all(|e| e["type"] != "response.function_call_arguments.done"));
        assert_eq!(cancel.wire.len(), 1);
        let resp = &cancel.wire[0]["toolResponse"]["functionResponses"][0];
        assert_eq!(resp["id"], "c1");
        assert_eq!(resp["name"], "act");
        assert_eq!(resp["response"]["result"], REJECT_NOTE);
    }

    #[test]
    fn schema_cleaner_strips_unsupported_keywords_and_array_types() {
        let raw = json!({
            "type": "object",
            "additionalProperties": false,
            "$ref": "#/defs/x",
            "oneOf": [{"type": "string"}],
            "properties": {
                "id": {"type": ["integer", "string"], "description": "row id"},
                "nested": {"type": "object", "additionalProperties": true, "properties": {"a": {"type": "string"}}}
            }
        });
        let cleaned = clean_schema(&raw);
        let s = cleaned.to_string();
        assert!(!s.contains("additionalProperties") && !s.contains("$ref") && !s.contains("oneOf"), "{s}");
        assert_eq!(cleaned["properties"]["id"]["type"], "string");
        // Verify our real tool declarations are clean too.
        let decls = json!(function_declarations()).to_string();
        assert!(!decls.contains("additionalProperties") && !decls.contains("$ref") && !decls.contains("oneOf"));
        assert!(!decls.contains(r#"["integer","string"]"#));
    }

    #[test]
    fn setup_content_and_1007_thinking_fallback() {
        let (url, server) = spawn_server(|listener| {
            // First connection: verify setup fields, then refuse with 1007.
            let (stream1, _) = listener.accept().unwrap();
            let mut ws1 = tungstenite::accept(stream1).unwrap();
            let setup1 = read_json(&mut ws1);
            assert_eq!(setup1["setup"]["model"], "models/gemini-live-1");
            assert_eq!(setup1["setup"]["generationConfig"]["responseModalities"], json!(["AUDIO"]));
            assert_eq!(setup1["setup"]["generationConfig"]["thinkingConfig"]["thinkingLevel"], "MINIMAL");
            assert_eq!(setup1["setup"]["tools"][0]["functionDeclarations"][0]["behavior"], "BLOCKING");
            assert_eq!(setup1["setup"]["realtimeInputConfig"]["automaticActivityDetection"]["silenceDurationMs"], 500);
            assert_eq!(setup1["setup"]["realtimeInputConfig"]["automaticActivityDetection"]["prefixPaddingMs"], 20);
            assert_eq!(setup1["setup"]["realtimeInputConfig"]["activityHandling"], "NO_INTERRUPTION");
            assert!(setup1["setup"]["inputAudioTranscription"].is_object());
            assert!(setup1["setup"]["outputAudioTranscription"].is_object());
            assert!(setup1["setup"]["contextWindowCompression"]["slidingWindow"].is_object());
            assert!(setup1["setup"]["sessionResumption"].is_object());
            ws1.close(Some(CloseFrame { code: CloseCode::Invalid, reason: "thinkingConfig unsupported".into() })).unwrap();
            let _ = ws1.flush();

            // Second connection: verify thinkingConfig is omitted, reply with BINARY setupComplete.
            let (stream2, _) = listener.accept().unwrap();
            let mut ws2 = tungstenite::accept(stream2).unwrap();
            let setup2 = read_json(&mut ws2);
            assert!(setup2["setup"]["generationConfig"].get("thinkingConfig").is_none());
            ws2.send(Message::Binary(br#"{"setupComplete":{}}"#.to_vec().into())).unwrap();
            // Keep socket open briefly until client drops.
            let _ = ws2.read();
        });
        let rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        assert_eq!(rt.label(), "Gemini Live · gemini-live-1");
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn words_for_openfall_run_one_tool_call_once() {
        let (url, server) = spawn_server(|listener| {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let _ = read_json(&mut ws);
            ws.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            // Send transcript pieces and a tool call (as binary JSON frame too).
            ws.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"open "}}}"#)).unwrap();
            ws.send(Message::Binary(br#"{"serverContent":{"inputTranscription":{"text":"Notes"}}}"#.to_vec().into())).unwrap();
            ws.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"call_42","name":"act","args":{"steps":[{"op":"open","app":"Notes"}],"done":"Opened Notes"}}]}}"#)).unwrap();
            // Client must answer with toolResponse after closing pending.
            let resp = read_json(&mut ws);
            assert_eq!(resp["toolResponse"]["functionResponses"][0]["id"], "call_42");
            assert_eq!(resp["toolResponse"]["functionResponses"][0]["name"], "act");
            assert_eq!(resp["toolResponse"]["functionResponses"][0]["response"]["result"], "Finished.");
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        // Wait for committed + completed; verify no response.* arrived before start_spoken_reply.
        let mut saw_completed = None;
        for _ in 0..10 {
            let ev = rt.next(&Open).unwrap();
            assert!(!ev["type"].as_str().unwrap_or("").starts_with("response."), "tool call leaked before response.create: {ev}");
            if ev["type"] == "conversation.item.input_audio_transcription.completed" {
                saw_completed = ev["transcript"].as_str().map(str::to_owned);
                break;
            }
        }
        assert_eq!(saw_completed.as_deref(), Some("open Notes"));
        rt.start_spoken_reply(&Open).unwrap();
        let mut lines = vec![];
        let reply = rt.turn("open Notes", &Open, &mut |line| { lines.push(line.to_owned()); true }).unwrap();
        assert_eq!(lines, vec!["open \"Notes\"\n", "done \"Opened Notes\"\n"]);
        assert!(reply.contains("open \"Notes\""));
        rt.close_pending("Finished.").unwrap();
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn room_talk_with_tool_call_runs_nothing_and_answers_server() {
        let (url, server) = spawn_server(|listener| {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let _ = read_json(&mut ws);
            ws.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            ws.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"hey how are you"}}}"#)).unwrap();
            ws.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"room_1","name":"act","args":{"steps":[{"op":"click","id":5}]}}]}}"#)).unwrap();
            let resp = read_json(&mut ws);
            let fr = &resp["toolResponse"]["functionResponses"][0];
            assert_eq!(fr["id"], "room_1");
            assert_eq!(fr["name"], "act");
            assert_eq!(fr["response"]["result"], REJECT_NOTE);
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        loop {
            let ev = rt.next(&Open).unwrap();
            assert!(!ev["type"].as_str().unwrap_or("").starts_with("response."));
            if ev["type"] == "conversation.item.input_audio_transcription.completed" {
                break;
            }
        }
        // Loop decides it's room talk and cancels without asking for a reply.
        rt.cancel();
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn transcript_arriving_after_tool_call_still_completes() {
        let (url, server) = spawn_server(|listener| {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let _ = read_json(&mut ws);
            ws.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            // Tool call arrives FIRST, before inputTranscription.
            ws.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"late_tx","name":"act","args":{"steps":[{"op":"open","app":"Mail"}],"done":"Opened Mail"}}]}}"#)).unwrap();
            thread::sleep(Duration::from_millis(20));
            ws.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"open Mail"}}}"#)).unwrap();
            let resp = read_json(&mut ws);
            assert_eq!(resp["toolResponse"]["functionResponses"][0]["id"], "late_tx");
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        let mut saw_committed = false;
        let mut transcript = None;
        while transcript.is_none() {
            let ev = rt.next(&Open).unwrap();
            if ev["type"] == "input_audio_buffer.committed" {
                saw_committed = true;
            }
            if ev["type"] == "conversation.item.input_audio_transcription.completed" {
                transcript = ev["transcript"].as_str().map(str::to_owned);
            }
        }
        assert!(saw_committed);
        assert_eq!(transcript.as_deref(), Some("open Mail"));
        rt.start_spoken_reply(&Open).unwrap();
        let mut lines = vec![];
        rt.turn("open Mail", &Open, &mut |l| { lines.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines, vec!["open \"Mail\"\n", "done \"Opened Mail\"\n"]);
        rt.close_pending("Finished.").unwrap();
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn turn_without_tool_call_shows_output_transcription_and_discards_audio() {
        let (url, server) = spawn_server(|listener| {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let _ = read_json(&mut ws);
            ws.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            ws.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"what is 2 plus 2"}}}"#)).unwrap();
            ws.send(Message::text(r#"{"serverContent":{"modelTurn":{"parts":[{"inlineData":{"mimeType":"audio/pcm","data":"AAAA"}}]},"outputTranscription":{"text":"It is "}}}"#)).unwrap();
            ws.send(Message::text(r#"{"serverContent":{"outputTranscription":{"text":"four."},"turnComplete":true}}"#)).unwrap();
            let _ = ws.read();
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        loop {
            let ev = rt.next(&Open).unwrap();
            if ev["type"] == "conversation.item.input_audio_transcription.completed" {
                assert_eq!(ev["transcript"], "what is 2 plus 2");
                break;
            }
        }
        rt.start_spoken_reply(&Open).unwrap();
        let mut lines = vec![];
        rt.turn("what is 2 plus 2", &Open, &mut |l| { lines.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines, vec!["done \"It is four.\"\n"]);
        // Synthetic call_id must NOT send a bogus toolResponse to Gemini.
        rt.close_pending("Finished.").unwrap();
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn interrupted_turn_drops_late_tool_call() {
        let mut tr = Translator::default();
        let now = Instant::now();
        let _ = tr.translate_out(&json!({"type":"response.create","response":{"metadata":{"openfall":"1"}}}), now);
        let inter = tr.translate_in(&json!({"serverContent":{"interrupted":true}}));
        assert!(inter.events.iter().any(|e| e["type"] == "response.done" && e["response"]["status"] == "cancelled"));
        assert!(inter.events.iter().any(|e| e["type"] == "input_audio_buffer.speech_started"));
        // A toolCallCancellation for a specific id prevents a late call with that id from running.
        let _ = tr.translate_in(&json!({"toolCallCancellation":{"ids":["late_1"]}}));
        let _ = tr.translate_out(&json!({"type":"response.create","response":{"metadata":{"openfall":"2"}}}), now);
        let late = tr.translate_in(&json!({"toolCall":{"functionCalls":[{"id":"late_1","name":"act","args":{"steps":[{"op":"click","id":1}]}}]}}));
        assert!(late.events.iter().all(|e| e["type"] != "response.function_call_arguments.done"));
        // After response.cancel, any late call is rejected with REJECT_NOTE and never emitted.
        let _ = tr.translate_out(&json!({"type":"response.cancel"}), now);
        let late2 = tr.translate_in(&json!({"toolCall":{"functionCalls":[{"id":"late_2","name":"act","args":{"steps":[{"op":"click","id":2}]}}]}}));
        assert!(late2.events.iter().all(|e| e["type"] != "response.function_call_arguments.done"));
        assert_eq!(late2.wire[0]["toolResponse"]["functionResponses"][0]["id"], "late_2");
        assert_eq!(late2.wire[0]["toolResponse"]["functionResponses"][0]["response"]["result"], REJECT_NOTE);
    }

    #[test]
    fn go_away_while_idle_reconnects_with_resumption_handle() {
        let (url, server) = spawn_server(|listener| {
            // Connection 1: send resumption handle, then goAway.
            let (s1, _) = listener.accept().unwrap();
            let mut ws1 = tungstenite::accept(s1).unwrap();
            let setup1 = read_json(&mut ws1);
            assert_eq!(setup1["setup"]["sessionResumption"], json!({}));
            ws1.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            ws1.send(Message::text(r#"{"sessionResumptionUpdate":{"newHandle":"resume-tok-99","resumable":true}}"#)).unwrap();
            ws1.send(Message::text(r#"{"goAway":{"timeLeft":"5s"}}"#)).unwrap();

            // Connection 2: must carry the resumption handle!
            let (s2, _) = listener.accept().unwrap();
            let mut ws2 = tungstenite::accept(s2).unwrap();
            let setup2 = read_json(&mut ws2);
            assert_eq!(setup2["setup"]["sessionResumption"]["handle"], "resume-tok-99");
            ws2.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            ws2.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"still here"},"turnComplete":true}}"#)).unwrap();
            let _ = ws2.read();
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        // Should transparently reconnect and deliver the transcript from connection 2.
        let mut heard = None;
        for _ in 0..10 {
            let ev = rt.next(&Open).unwrap();
            assert_ne!(ev["type"], "openfall.closed");
            if ev["type"] == "conversation.item.input_audio_transcription.completed" {
                heard = ev["transcript"].as_str().map(str::to_owned);
                break;
            }
        }
        assert_eq!(heard.as_deref(), Some("still here"));
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn api_key_is_never_in_any_error() {
        let fake_key = "AIzaSyFakeTestKeyForRedactionCheck9876";
        let url = build_url("ws://127.0.0.1:1/bad", fake_key);
        assert!(url.contains(fake_key));
        let err = open_ws(&url).unwrap_err();
        assert!(!err.contains(fake_key), "key leaked into error: {err}");
        let err2 = close_reason(CloseCode::Invalid, &format!("bad url {url}"), false);
        assert!(!err2.contains(fake_key), "key leaked into close reason: {err2}");
    }

    #[test]
    fn screen_delete_audio_pause_and_usage_metadata() {
        let mut tr = Translator::default();
        let t0 = Instant::now();
        // Delete is swallowed.
        assert!(tr.translate_out(&json!({"type":"conversation.item.delete","item_id":"screen_1"}), t0).wire.is_empty());
        // Screen item is marked and video is rate-limited to 1/s.
        let scr = json!({"type":"conversation.item.create","item":{
            "id":"screen_2","type":"message","role":"user",
            "content":[
                {"type":"input_text","text":"App: Notes"},
                {"type":"input_image","image_url":"data:image/jpeg;base64,QUJD"}
            ]
        }});
        let s1 = tr.translate_out(&scr, t0);
        assert_eq!(s1.wire.len(), 2);
        assert!(s1.wire[0]["realtimeInput"]["text"].as_str().unwrap().starts_with("Screen now (replaces every earlier screen)"));
        assert_eq!(s1.wire[1]["realtimeInput"]["video"], json!({"data":"QUJD","mimeType":"image/jpeg"}));
        // Second screen within 500 ms skips video.
        let s2 = tr.translate_out(&scr, t0 + Duration::from_millis(500));
        assert_eq!(s2.wire.len(), 1);
        // After 1 s video is sent again.
        let s3 = tr.translate_out(&scr, t0 + Duration::from_secs(1));
        assert_eq!(s3.wire.len(), 2);
        // Audio pause > 1 s emits audioStreamEnd once.
        let a = tr.translate_out(&json!({"type":"input_audio_buffer.append","audio":"AAAA"}), t0);
        assert_eq!(a.wire[0]["realtimeInput"]["audio"], json!({"data":"AAAA","mimeType":"audio/pcm;rate=24000"}));
        assert!(tr.check_audio_pause(t0 + Duration::from_millis(900)).is_none());
        assert_eq!(tr.check_audio_pause(t0 + Duration::from_millis(1100)), Some(json!({"realtimeInput":{"audioStreamEnd":true}})));
        assert!(tr.check_audio_pause(t0 + Duration::from_secs(5)).is_none(), "audioStreamEnd must be sent only once per pause");
        // Empty transcript on turnComplete emits failed.
        let empty = tr.translate_in(&json!({"serverContent":{"inputTranscription":{"text":"   "},"turnComplete":true}}));
        assert!(empty.events.iter().any(|e| e["type"] == "conversation.item.input_audio_transcription.failed"));
        // usageMetadata with responseTokenCount goes into providers::usage::Request.
        let mut u = crate::providers::usage::Request::default();
        u.observe(&json!({"usageMetadata":{"promptTokenCount":120,"responseTokenCount":45,"thoughtsTokenCount":5,"cachedContentTokenCount":30}}));
        let v = serde_json::to_value(&u).unwrap();
        assert_eq!((&v["input"], &v["output"], &v["cached"]), (&json!(120), &json!(50), &json!(30)));
    }

    fn accept_bounded(listener: &TcpListener) -> tungstenite::WebSocket<std::net::TcpStream> {
        let (stream, _) = listener.accept().unwrap();
        let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));
        tungstenite::accept(stream).unwrap()
    }

    #[test]
    fn go_away_during_task_between_two_replies() {
        let (url, server) = spawn_server(|listener| {
            // Connection 1: answer turn 1, send resumption handle + goAway while task is active.
            let mut ws1 = accept_bounded(&listener);
            let _ = read_json(&mut ws1);
            ws1.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let req1 = read_json(&mut ws1);
            assert_eq!(req1["realtimeInput"]["text"], "step 1");
            ws1.send(Message::text(r#"{"sessionResumptionUpdate":{"newHandle":"task-tok-1","resumable":true}}"#)).unwrap();
            ws1.send(Message::text(r#"{"goAway":{"timeLeft":"5s"}}"#)).unwrap();
            ws1.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"old_1","name":"act","args":{"steps":[{"op":"click","id":1}]}}]}}"#)).unwrap();

            // Connection 2: must carry resumption handle and receive step 2 as realtimeInput.text (no old toolResponse).
            let mut ws2 = accept_bounded(&listener);
            let setup2 = read_json(&mut ws2);
            assert_eq!(setup2["setup"]["sessionResumption"]["handle"], "task-tok-1");
            ws2.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let req2 = read_json(&mut ws2);
            assert!(req2.get("toolResponse").is_none(), "old toolResponse leaked: {req2}");
            assert_eq!(req2["realtimeInput"]["text"], "step 2");
            ws2.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"new_2","name":"act","args":{"steps":[{"op":"click","id":2}],"done":"Done"}}]}}"#)).unwrap();
            let _ = ws2.read();
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        rt.interruptions.working(true);
        let mut lines1 = vec![];
        rt.turn("step 1", &Open, &mut |l| { lines1.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines1, vec!["click 1\n"]);
        // Pause briefly between replies so reader sees quiet_for_reconnect() and swaps connections.
        thread::sleep(Duration::from_millis(60));
        let mut lines2 = vec![];
        rt.turn("step 2", &Open, &mut |l| { lines2.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines2, vec!["click 2\n", "done \"Done\"\n"]);
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn close_while_reply_open_without_call_asks_again_and_runs_once() {
        let (url, server) = spawn_server(|listener| {
            // Connection 1: receive prompt, close abruptly before sending any toolCall.
            let mut ws1 = accept_bounded(&listener);
            let _ = read_json(&mut ws1);
            ws1.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let req1 = read_json(&mut ws1);
            assert_eq!(req1["realtimeInput"]["text"], "click blue");
            let _ = ws1.close(None);
            let _ = ws1.flush();

            // Connection 2: client re-sends the same prompt once, server answers with one call.
            let mut ws2 = accept_bounded(&listener);
            let _ = read_json(&mut ws2);
            ws2.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let req2 = read_json(&mut ws2);
            assert_eq!(req2["realtimeInput"]["text"], "click blue");
            ws2.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"retry_1","name":"act","args":{"steps":[{"op":"click","id":7}],"done":"Clicked"}}]}}"#)).unwrap();
            let _ = ws2.read();
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        rt.interruptions.working(true);
        let mut lines = vec![];
        rt.turn("click blue", &Open, &mut |l| { lines.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines, vec!["click 7\n", "done \"Clicked\"\n"]);
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn close_after_call_ran_does_not_run_twice() {
        // 1) Pure Translator: if a call already arrived on an open response, on_reconnect finishes it without re-asking.
        let mut tr = Translator::default();
        let now = Instant::now();
        let _ = tr.translate_out(&json!({"type":"conversation.item.create","item":{"type":"message","role":"user","content":[{"type":"input_text","text":"do once"}]}}), now);
        // Nothing leaves before the reply is asked for: an answer in between could be one to room talk.
        assert_eq!(tr.pending_note.len(), 1);
        assert_eq!(tr.translate_out(&json!({"type":"response.create","response":{"metadata":{"openfall":"1"}}}), now).wire.len(), 1);
        tr.reply_had_call = true;
        let rec = tr.on_reconnect(false);
        assert!(rec.wire.is_empty(), "must not re-ask after a call ran: {:?}", rec.wire);
        assert!(rec.events.iter().any(|e| e["type"] == "response.done" && e["response"]["status"] == "completed"));

        // 2) Over a real local socket: close right after toolCall finishes; turn 1 runs once, turn 2 proceeds cleanly.
        let (url, server) = spawn_server(|listener| {
            let mut ws1 = accept_bounded(&listener);
            let _ = read_json(&mut ws1);
            ws1.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let req1 = read_json(&mut ws1);
            assert_eq!(req1["realtimeInput"]["text"], "first step");
            ws1.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"once_1","name":"act","args":{"steps":[{"op":"click","id":3}]}}]}}"#)).unwrap();
            let _ = ws1.close(None);
            let _ = ws1.flush();

            // Connection 2: must NOT receive "first step" again; only "second step".
            let mut ws2 = accept_bounded(&listener);
            let _ = read_json(&mut ws2);
            ws2.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let req2 = read_json(&mut ws2);
            assert_eq!(req2["realtimeInput"]["text"], "second step");
            ws2.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"twice_2","name":"act","args":{"steps":[{"op":"click","id":4}],"done":"All set"}}]}}"#)).unwrap();
            let _ = ws2.read();
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        rt.interruptions.working(true);
        let mut lines1 = vec![];
        rt.turn("first step", &Open, &mut |l| { lines1.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines1, vec!["click 3\n"]);
        thread::sleep(Duration::from_millis(60));
        let mut lines2 = vec![];
        rt.turn("second step", &Open, &mut |l| { lines2.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines2, vec!["click 4\n", "done \"All set\"\n"]);
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn no_tool_response_with_old_id_after_reconnect() {
        let (url, server) = spawn_server(|listener| {
            let mut ws1 = accept_bounded(&listener);
            let _ = read_json(&mut ws1);
            ws1.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let _ = read_json(&mut ws1);
            ws1.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"stale_99","name":"act","args":{"steps":[{"op":"click","id":1}]}}]}}"#)).unwrap();
            let _ = ws1.close(None);
            let _ = ws1.flush();

            // Connection 2: first frame after setup must be realtimeInput.text, never toolResponse for stale_99.
            let mut ws2 = accept_bounded(&listener);
            let _ = read_json(&mut ws2);
            ws2.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let msg = read_json(&mut ws2);
            assert!(msg.get("toolResponse").is_none(), "unexpected toolResponse: {msg}");
            assert_eq!(msg["realtimeInput"]["text"], "fresh after reconnect");
            let _ = ws2.read();
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        rt.turn("start", &Open, &mut |_| true).unwrap();
        // Wait for reconnect to complete, then close_pending (for stale_99) + note.
        thread::sleep(Duration::from_millis(80));
        rt.close_pending("Finished.").unwrap();
        rt.note("fresh after reconnect").unwrap();
        rt.start_reply().unwrap();
        thread::sleep(Duration::from_millis(40));
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn message_sent_while_away_arrives() {
        let (tx_away, rx_away) = mpsc::channel();
        let (url, server) = spawn_server(move |listener| {
            let mut ws1 = accept_bounded(&listener);
            let _ = read_json(&mut ws1);
            ws1.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let _ = ws1.close(None);
            let _ = ws1.flush();

            // Connection 2: accept and read setup, signal client to send while setupComplete is still pending.
            let mut ws2 = accept_bounded(&listener);
            let _ = read_json(&mut ws2);
            let _ = tx_away.send(());
            thread::sleep(Duration::from_millis(60));
            ws2.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let msg = read_json(&mut ws2);
            assert_eq!(msg["realtimeInput"]["text"], "sent while away");
            let _ = ws2.read();
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        rx_away.recv_timeout(Duration::from_secs(3)).unwrap();
        // Socket is None right now during handshake; message must be queued and delivered after setup.
        rt.note("sent while away").unwrap();
        rt.start_reply().unwrap();
        thread::sleep(Duration::from_millis(120));
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn room_talk_before_call_is_rejected_and_stop_still_interrupts() {
        let (url, server) = spawn_server(|listener| {
            let mut ws = accept_bounded(&listener);
            let _ = read_json(&mut ws);
            ws.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();

            // Turn 1: room talk twice, then real tool call.
            let req = read_json(&mut ws);
            assert_eq!(req["realtimeInput"]["text"], "click row 1");
            // Room talk #1
            ws.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"pass the salt"}}}"#)).unwrap();
            ws.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"bogus_1","name":"act","args":{"steps":[{"op":"click","id":99}]}}]}}"#)).unwrap();
            let resp1 = read_json(&mut ws);
            assert_eq!(resp1["toolResponse"]["functionResponses"][0]["id"], "bogus_1");
            assert_eq!(resp1["toolResponse"]["functionResponses"][0]["response"]["result"], ROOM_TALK_NOTE);
            let reask1 = read_json(&mut ws);
            assert_eq!(reask1["realtimeInput"]["text"], "click row 1");

            // Room talk #2
            ws.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"thanks"}}}"#)).unwrap();
            ws.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"bogus_2","name":"act","args":{"steps":[{"op":"click","id":88}]}}]}}"#)).unwrap();
            let resp2 = read_json(&mut ws);
            assert_eq!(resp2["toolResponse"]["functionResponses"][0]["id"], "bogus_2");
            assert_eq!(resp2["toolResponse"]["functionResponses"][0]["response"]["result"], ROOM_TALK_NOTE);
            let reask2 = read_json(&mut ws);
            assert_eq!(reask2["realtimeInput"]["text"], "click row 1");

            // Real tool call for turn 1
            ws.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"real_1","name":"act","args":{"steps":[{"op":"click","id":1}]}}]}}"#)).unwrap();

            // Turn 2: 3rd room talk hits the 2-retry cap and is taken as-is.
            let _ = read_json(&mut ws); // toolResponse for real_1 with "click row 2"
            for i in 1..=2 {
                ws.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"chatter"}}}"#)).unwrap();
                ws.send(Message::text(format!(r#"{{"toolCall":{{"functionCalls":[{{"id":"cap_{i}","name":"act","args":{{"steps":[{{"op":"click","id":77}}]}}}}]}}}}"#))).unwrap();
                let r = read_json(&mut ws);
                assert_eq!(r["toolResponse"]["functionResponses"][0]["response"]["result"], ROOM_TALK_NOTE);
                let _ = read_json(&mut ws); // re-asked text
            }
            // 3rd time in the same reply: passes through!
            ws.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"chatter again"}}}"#)).unwrap();
            ws.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"cap_3","name":"act","args":{"steps":[{"op":"click","id":2}]}}]}}"#)).unwrap();

            // Finally send "stop" while task is active to prove interruptions.onset/understood still work.
            ws.send(Message::text(r#"{"serverContent":{"inputTranscription":{"text":"stop"},"turnComplete":true}}"#)).unwrap();
            let _ = ws.read();
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        rt.interruptions.working(true);
        let mut lines1 = vec![];
        rt.turn("click row 1", &Open, &mut |l| { lines1.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines1, vec!["click 1\n"]);
        assert!(rt.interruptions.check().is_ok(), "room talk must not stop the task");

        let mut lines2 = vec![];
        rt.turn("click row 2", &Open, &mut |l| { lines2.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines2, vec!["click 2\n"]);

        // Wait up to 1 s for "stop" to reach interruptions.understood.
        let begun = Instant::now();
        while rt.interruptions.check().is_ok() && begun.elapsed() < Duration::from_secs(1) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(rt.interruptions.check().is_err(), "\"stop\" did not reach interruptions.understood");
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn fourth_reconnect_within_minute_ends_with_plain_sentence() {
        let (url, server) = spawn_server(|listener| {
            // Initial connection + 3 allowed reconnects = 4 connections, each closed right after setup.
            for _ in 0..4 {
                let mut ws = accept_bounded(&listener);
                let _ = read_json(&mut ws);
                ws.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
                let _ = ws.close(None);
                let _ = ws.flush();
            }
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        let err = rt.next(&Open).unwrap_err();
        assert_eq!(err, "Gemini Live disconnected and could not reconnect.");
        drop(rt);
        server.join().unwrap();
    }

    #[test]
    fn go_away_time_left_forces_reconnect_before_expiry() {
        assert_eq!(parse_time_left(&json!({"timeLeft": "5s"})), Duration::from_secs(4));
        assert_eq!(parse_time_left(&json!({"timeLeft": "9.5s"})), Duration::from_millis(8500));
        assert_eq!(parse_time_left(&json!({"timeLeft": "0.5s"})), Duration::ZERO);
        assert_eq!(parse_time_left(&json!({})), Duration::ZERO);

        let (url, server) = spawn_server(|listener| {
            let mut ws1 = accept_bounded(&listener);
            let _ = read_json(&mut ws1);
            ws1.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let req1 = read_json(&mut ws1);
            assert_eq!(req1["realtimeInput"]["text"], "wait for deadline");
            // Open reply with no tool call; goAway timeLeft is 1.05s -> 50ms until forced reconnect.
            ws1.send(Message::text(r#"{"goAway":{"timeLeft":"1.05s"}}"#)).unwrap();

            let mut ws2 = accept_bounded(&listener);
            let _ = read_json(&mut ws2);
            ws2.send(Message::text(r#"{"setupComplete":{}}"#)).unwrap();
            let req2 = read_json(&mut ws2);
            assert_eq!(req2["realtimeInput"]["text"], "wait for deadline");
            ws2.send(Message::text(r#"{"toolCall":{"functionCalls":[{"id":"after_dl","name":"act","args":{"steps":[{"op":"click","id":5}]}}]}}"#)).unwrap();
            let _ = ws2.read();
        });
        let mut rt = super::super::Realtime::connect_gemini_url(&url, "", false, &Open).unwrap();
        rt.interruptions.working(true);
        let mut lines = vec![];
        rt.turn("wait for deadline", &Open, &mut |l| { lines.push(l.to_owned()); true }).unwrap();
        assert_eq!(lines, vec!["click 5\n"]);
        drop(rt);
        server.join().unwrap();
    }
}
