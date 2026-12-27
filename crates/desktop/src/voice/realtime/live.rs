use super::*;

/// Stops the current task when the person starts talking or says "stop".
struct Voice<'a> {
    inner: &'a dyn Gate,
    barge: Arc<AtomicBool>,
}
impl Gate for Voice<'_> {
    fn check(&self) -> Result<()> {
        self.inner.check()?;
        if self.barge.load(SeqCst) {
            return Err("Interrupted: you started speaking".into());
        }
        Ok(())
    }
    fn ask(&self, title: &str, detail: &str) -> Result<()> {
        self.check()?;
        self.inner.ask(title, detail)
    }
}

#[derive(Default)]
struct Speech {
    id: Option<String>,
    words: Option<String>,
}
impl Speech {
    fn observe(&mut self, ev: &Value) -> bool {
        let id = ev["item_id"].as_str();
        match ev["type"].as_str() {
            Some("input_audio_buffer.speech_started" | "input_audio_buffer.speech_stopped" | "input_audio_buffer.committed") => {
                if self.id.as_deref() != id || ev["type"] == "input_audio_buffer.speech_started" {
                    *self = Self { id: id.map(String::from), words: None };
                }
            }
            Some("conversation.item.input_audio_transcription.completed" | "conversation.item.input_audio_transcription.failed") => {
                if id.is_some() && id == self.id.as_deref() {
                    let words = (ev["type"] == "conversation.item.input_audio_transcription.completed").then(|| ev["transcript"].as_str()).flatten();
                    self.words = Some(words.unwrap_or_default().trim().into());
                }
                return true;
            }
            _ => {}
        }
        false
    }
    // The server is already generating. Keep its calls in order until consent can be assessed.
    fn resolve(mut self, events: &mpsc::Receiver<Value>, buffered: &mut std::collections::VecDeque<Value>, gate: &dyn Gate) -> Result<String> {
        let start = Instant::now();
        while self.words.is_none() && start.elapsed() < Duration::from_secs(2) {
            gate.check()?;
            match events.recv_timeout(Duration::from_millis(30)) {
                Ok(v) if v["type"] == "openfall.closed" => return Err("Realtime disconnected.".into()),
                Ok(v) if v["type"] == "input_audio_buffer.speech_started" => return Err("Interrupted: you started speaking".into()),
                Ok(v) if !self.observe(&v) => buffered.push_back(v),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err("Realtime disconnected.".into()),
                _ => {}
            }
        }
        self.words.filter(|w| self.id.is_some() && !w.trim().is_empty()).ok_or_else(|| "Could not hear the request.".into())
    }
}

/// The live loop: listen, and each time the person finishes speaking, run
/// the reply through the normal engine. Typed requests share the session.
/// Ends when `gate` closes (the bar stopped the session).
pub fn live(session: &mut Session, gate: &dyn Gate, rt: &mut Realtime, typed: mpsc::Receiver<String>) -> Result<()> {
    rt.refresh_screen(session, gate)?;
    session.show.status("Listening");
    emit(json!({"ev":"ready"}));
    let mut speech = Speech::default();
    loop {
        gate.check()?;
        if rt.speech.load(SeqCst) && rt.screen.due(Instant::now()) {
            rt.refresh_screen(session, gate)?;
            session.show.status("Listening…");
        }
        let typed_request = typed.try_recv().ok();
        let ev = match typed_request {
            Some(_) => Value::Null,
            None => match rt.events.recv_timeout(Duration::from_millis(30)) {
                Ok(v) if v["type"] == "openfall.closed" => return Err(crate::providers::redact::scrub(v["why"].as_str().unwrap_or("OpenAI Realtime closed the session."))),
                Ok(v) => v,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err("OpenAI Realtime closed the session.".into()),
            },
        };
        speech.observe(&ev);
        let mut request = match (&typed_request, ev["type"].as_str()) {
            (Some(t), _) => t.clone(),
            (None, Some("input_audio_buffer.speech_started")) => {
                if rt.screen.due(Instant::now()) {
                    rt.refresh_screen(session, gate)?;
                }
                session.show.status("Listening…");
                continue;
            }
            (None, Some("response.created")) => {
                rt.server_started = true;
                String::new()
            }
            (None, Some("conversation.item.input_audio_transcription.completed")) => {
                let heard = ev["transcript"].as_str().unwrap_or_default();
                session.show.say(&crate::engine::session::clip(heard, 120));
                continue;
            }
            (None, Some("error")) if ev["error"]["code"] == "response_cancel_not_active" => continue,
            (None, Some("error")) => {
                emit(json!({"ev":"error","text":error_text(&ev)}));
                continue;
            }
            _ => continue,
        };
        rt.barge.store(false, SeqCst);
        rt.busy.store(true, SeqCst);
        let voice = Voice { inner: gate, barge: rt.barge.clone() };
        let result = (|| {
            if typed_request.is_none() {
                request = std::mem::take(&mut speech).resolve(&rt.events, &mut rt.buffered, &voice)?;
                if is_stop(&request) { return Err("Interrupted".into()); }
            }
            voice.check()?;
            let previous = std::mem::replace(&mut session.user_request, request.clone());
            let hearings = std::mem::take(&mut session.hearings);
            let history = request.is_empty().then(|| std::mem::take(&mut session.history));
            let result = {
                let _privacy = crate::agent::Privacy::enter(&session.private, false);
                let result = crate::agent::run(session, &voice, &request, rt);
                if let Err(e) = &result {
                    if gate.check().is_ok() { session.show.end(e); }
                }
                result
            };
            if let Some(history) = history { session.history = history; }
            session.hearings = hearings;
            session.user_request = previous;
            result
        })();
        if rt.server_started { rt.cancel(); }
        rt.server_started = false;
        rt.buffered.clear();
        rt.busy.store(false, SeqCst);
        let _ = rt.close_pending("Finished.");
        match result {
            Ok(o) => {
                emit(json!({"ev":"done","text":o.message,"ok":o.ok}));
                rt.refresh_screen(session, gate)?;
            }
            Err(e) => {
                gate.check()?;
                emit(json!({"ev":"stopped","text":e}));
            }
        }
        crate::ui::show::reset();
        session.show.status("Listening");
    }
}

#[test]
fn calls_wait_for_the_matching_words() {
    struct Listening;
    impl Gate for Listening {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { panic!() }
    }
    let mut failed = Speech { id: Some("new".into()), words: None };
    failed.observe(&json!({"type":"conversation.item.input_audio_transcription.failed","item_id":"new","transcript":"go"}));
    assert!(failed.resolve(&mpsc::channel().1, &mut Default::default(), &Listening).is_err());
    for heard in ["show me where", ""] {
        let mut speech = Speech::default();
        speech.observe(&json!({"type":"input_audio_buffer.committed","item_id":"new"}));
        let (tx, rx) = mpsc::channel();
        tx.send(json!({"type":"response.output_item.done"})).unwrap();
        for (id, words) in [("old", "send it"), ("new", heard)] {
            tx.send(json!({"type":"conversation.item.input_audio_transcription.completed","item_id":id,"transcript":words})).unwrap();
        }
        let mut kept = Default::default();
        assert_eq!(speech.resolve(&rx, &mut kept, &Listening).ok(), (!heard.is_empty()).then(|| heard.to_owned()));
        assert_eq!(kept[0]["type"], "response.output_item.done");
    }
}
