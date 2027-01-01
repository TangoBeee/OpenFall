use super::*;
use crate::{engine::session::Desktop, voice::typing::{command, Command, Writer, WriteOutcome, COPIED_LINE}};
use std::sync::{Arc, atomic::{AtomicBool,Ordering}};

pub(super) fn tidy_enabled() -> bool {
    crate::providers::config_dir().and_then(|d| std::fs::metadata(d.join("tidy-dictation")).ok())
        .is_some_and(|m| m.is_file() && m.len() == 0)
}

fn identity(desk: &dyn Desktop) -> Option<u64> {
    use std::hash::{Hash,Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    desk.instance().ok()??.hash(&mut hash);
    Some(hash.finish())
}

pub(in crate::ui) fn typing_target() -> Option<u64> {
    let mut desk = crate::platform::Native::default();
    desk.attach(None).ok()?;
    if !desk.in_front() || super::screen_locked() { return None; }
    identity(&desk)
}

pub(super) struct Dictation {
    send: mpsc::Sender<String>,
    results: mpsc::Receiver<Result<WriteOutcome,String>>,
    cancel: Arc<AtomicBool>,
    pub line: String,
    copied: bool,
    down: Option<Instant>,
    pub(super) launch: Option<i64>,
    sound: Instant,
    finishing: bool,
    drained: bool,
    pending: usize,
    resume: bool,
}

impl Drop for Dictation {
    fn drop(&mut self) { self.cancel.store(true,Ordering::Release); }
}

impl Dictation {
    fn start(ctx: egui::Context, key: (String,String), resume: bool, down: bool, launch: Option<(i64,u64)>) -> Self {
        let (send, pieces) = mpsc::channel::<String>();
        let (reply,results) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        thread::spawn(move || {
            let run = || -> Result<(),String> {
                let rules = crate::keep_out::current();
                let mut desk = crate::keep_out::guarded(Box::<crate::platform::Native>::default(), &rules);
                desk.attach(None)?;
                if launch.is_some_and(|(_,target)| identity(&desk) != Some(target)) || super::screen_locked() {
                    return Err("Typing unavailable".into());
                }
                let mut writer = Writer::capture(&mut desk)?;
                for words in pieces {
                    if stopped.load(Ordering::Acquire) { break; }
                    if super::screen_locked() { return Err("Typing unavailable".into()); }
                    let words = if words.split_whitespace().nth(40).is_some() && tidy_enabled() {
                        if desk.focused_text().is_some_and(|f| f.secure) { return Err("Focus changed".into()); }
                        if desk.in_front() {
                            let cleaned = crate::voice::tidy::tidy(&words,key.0.clone(),key.1.clone());
                            if super::screen_locked() { return Err("Typing unavailable".into()); }
                            cleaned.unwrap_or(words)
                        } else { words }
                    } else { words };
                    // The words can be there while the keys are still held: with them each letter would be a shortcut.
                    crate::platform::keys_let_go();
                    let rules = crate::keep_out::current();
                    let app = desk.app();
                    let name = app.split(" — ").next().unwrap_or_default();
                    rules.app(name)?;
                    if rules.sites() { rules.document(name,desk.document_url())?; }
                    if stopped.load(Ordering::Acquire) { break; }
                    let outcome = writer.write_or_copy(&mut desk,&words)?;
                    if reply.send(Ok(outcome)).is_err() { break; }
                    ctx.request_repaint();
                }
                Ok(())
            };
            if run().is_err() {
                let _ = reply.send(Err("Typing unavailable".into()));
                ctx.request_repaint();
            }
        });
        Self { send,results,cancel,line:"Listening…".into(),copied:false,down:down.then(Instant::now),
            launch:launch.map(|v| v.0),sound:Instant::now(),finishing:false,drained:false,pending:0,resume }
    }
}

impl Bar {
    pub(super) fn bind_typing(&mut self) {
        let key = crate::ui::shortcut::typing_key(self.dictate,self.shortcut);
        self.typing_key.set(key);
    }

    pub(super) fn begin_typing(&mut self, ctx: &egui::Context, down: bool, launch: Option<(i64,u64)>) {
        if !self.dictate || self.request.is_some() || self.live.is_some() || self.dictation.is_some() { return; }
        #[cfg(feature = "mic")]
        if self.voice_enrollment.is_some() { return; }
        self.expanded = false;
        let resume = self.is_listening();
        if !resume && crate::ui::shortcut::in_call() { self.result = "Microphone in use".into(); return; }
        self.drop_check();
        self.dictation = Some(Dictation::start(ctx.clone(),self.key(),resume,down,launch));
        if resume {
            #[cfg(feature = "mic")]
            if let Some(worker) = &self.ear_worker { worker.set_dictating(true); }
            let actions = self.ear.turn_off();
            self.apply_voice_actions(actions,ctx);
            self.ear.turn_on(self.started.elapsed().as_secs_f64());
        } else {
            self.start_listening(ctx);
            if !self.is_listening() { self.dictation = None; }
        }
    }

    pub(super) fn finish_typing(&mut self) {
        let Some(mode) = &mut self.dictation else { return };
        if mode.finishing { return; }
        mode.finishing = true;
        #[cfg(feature = "mic")]
        if let Some(worker) = &self.ear_worker { worker.finish(); }
    }

    #[cfg(feature = "mic")]
    pub(super) fn typing_event(&mut self, ev: &crate::voice::ear::EarEvent) -> bool {
        use crate::voice::ear::EarEvent::*;
        let Some(mode) = &mut self.dictation else { return false };
        match ev {
            Drained => mode.drained = true,
            Level(l) => {
                self.ear.level = *l;
                if *l > 0.0 { mode.sound = Instant::now(); }
            }
            SpeechStarted | UnverifiedSpeech(_) => mode.sound = Instant::now(),
            Partial(text) => mode.line.clone_from(text),
            Final(text) | CheckedSpeech(_,text) => {
                mode.sound = Instant::now();
                if self.movie.capturing()
                    && crate::record_words::read(crate::voice::meant::bare(text)) == Some(crate::record_words::Command::Stop)
                {
                    self.movie.stop();
                } else if command(text) == Some(Command::Stop) {
                    mode.drained = true;
                    mode.finishing = true;
                } else if !mode.drained && !text.is_empty() && mode.send.send(text.clone()).is_ok() {
                    mode.pending += 1;
                    mode.line.clone_from(text);
                }
            }
            Trouble(Some(t)) => mode.line.clone_from(t),
            _ => {}
        }
        true
    }

    pub(super) fn poll_typing(&mut self, ctx: &egui::Context) {
        if self.request.is_some() { return; }
        if let Some((id,target)) = self.typing_launch.take() {
            if self.shortcut != "Ctrl-Alt-Space" && (0..10000).contains(&chrono::Utc::now().timestamp_millis().saturating_sub(id)) {
                self.begin_typing(ctx,true,Some((id,target)));
            }
            if self.dictation.is_none() { self.bind_typing(); }
        }
        for (down,at) in self.typing_key.changes() {
            if self.shortcut == "Ctrl-Alt-Space" { continue; }
            if down && self.dictation.is_none() {
                self.begin_typing(ctx,true,None);
                if let Some(mode) = &mut self.dictation { mode.down = Some(at); }
            }
            else if let Some(mode) = &mut self.dictation {
                if down || mode.down.take().is_some_and(|start| crate::ui::shortcut::held_for_typing(at.saturating_duration_since(start).as_millis())) { self.finish_typing(); }
            }
        }
        let Some(mode) = &mut self.dictation else { return };
        ctx.request_repaint_after(Duration::from_millis(50));
        let mut finish = false;
        if let Some(id) = mode.launch {
            let release = crate::providers::config_dir().and_then(|d| std::fs::read_to_string(d.join("dictation-up")).ok());
            let up = release.as_deref().and_then(|s| crate::ui::shortcut::release(id,s));
            if up.is_some() || chrono::Utc::now().timestamp_millis().saturating_sub(id) > 120000 {
                mode.down = None;
                mode.launch = None;
                finish = up.unwrap_or(true);
                self.typing_key.set(crate::ui::shortcut::typing_key(self.dictate,self.shortcut));
            }
        }
        for reply in mode.results.try_iter() {
            match reply {
                Ok(WriteOutcome::Wrote(text)) => { mode.pending -= 1; if !text.is_empty() { mode.line = text; } }
                Ok(WriteOutcome::Copied(text)) => {
                    mode.pending -= 1;
                    ctx.copy_text(text);
                    mode.line = COPIED_LINE.into();
                    mode.copied = true;
                }
                Err(reason) => {
                    self.result = reason;
                    ctx.request_repaint();
                    self.stop_listening();
                    return;
                }
            }
        }
        if mode.drained && mode.pending == 0 {
            let resume = mode.resume;
            let copied = mode.copied;
            self.stop_listening();
            if copied { self.result = COPIED_LINE.into(); }
            if resume { self.start_listening(ctx); }
        } else if finish || mode.down.is_none() && mode.sound.elapsed() >= Duration::from_secs(8) {
            self.finish_typing();
        }
    }
}
