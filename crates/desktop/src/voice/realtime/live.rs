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

/// The live loop: listen, and each time the person finishes speaking, run
/// the reply through the normal engine. Typed requests share the session.
/// Ends when `gate` closes (the bar stopped the session).
pub fn live(session: &mut Session, gate: &dyn Gate, rt: &mut Realtime, typed: mpsc::Receiver<String>) -> Result<()> {
    rt.refresh_screen(session, gate)?;
    session.show.status("Listening");
    emit(json!({"ev":"ready"}));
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
        let request = match (&typed_request, ev["type"].as_str()) {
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
                "(spoken request)".to_owned()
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
        let result = crate::agent::run(session, &voice, &request, rt);
        rt.busy.store(false, SeqCst);
        let _ = rt.close_pending("Finished.");
        match result {
            Ok(o) => {
                emit(json!({"ev":"done","text":o.message,"ok":o.ok}));
                rt.refresh_screen(session, gate)?;
            }
            Err(e) => {
                gate.check()?;
                session.show.end(&e);
                emit(json!({"ev":"stopped","text":e}));
            }
        }
        crate::ui::show::reset();
        session.show.status("Listening");
    }
}
