use super::*;
use crate::agent::{self, later, Outcome};

fn live_request(s: &mut Session, gate: &dyn Gate, request: &str, model: &mut dyn Model) -> Result<Outcome> {
    if s.direct_bar() && !s.demo && !s.unconfirmed && s.mode == crate::engine::session::Mode::Run && !s.show_only() && !s.coaching() {
        let now = chrono::Local::now();
        if let Some(plan) = later::plan(request, now) {
            return agent::with_history(s, request, |s| {
                gate.settle()?;
                if s.private_task || s.private_place() { return Err("Private work cannot be scheduled.".into()); }
                let bar = s.direct_bar();
                if !s.starts.allows(bar, &plan) {
                    if let Some(msg) = later::ensure_automatic(s, gate)? {
                        s.finish(&msg);
                        return Ok(Outcome { message: msg, ok: true });
                    }
                }
                s.claim()?;
                let place = later::here(s);
                let message = s.later.requested(plan, Some(place), now, bar)?;
                s.finish(&message);
                Ok(Outcome { message, ok: true })
            });
        }
        if later::event_words(request) {
            gate.settle()?;
            if let Some(message) = later::control(s, gate, request, |_| None)? {
                return agent::with_history(s, request, |s| {
                    s.finish(&message);
                    Ok(Outcome { message, ok: true })
                });
            }
        }
    }
    agent::run(s, gate, request, model)
}

fn fire(s: &mut Session, gate: &dyn Gate, task: later::Task, model: &mut dyn Model) -> Result<Outcome> {
    if task.remind { return Ok(Outcome { message: format!("⏰ {}", task.text), ok: true }); }
    if chrono::Local::now().timestamp() - task.at > 1800 { return Err("That task is over 30 minutes late, so I left it out.".into()); }
    s.starts = later::Starts::Fired;
    s.yield_to_user = true;
    s.user_request = task.text.clone();
    agent::with_history(s, &task.text, |s| {
        if let Some(place) = task.place { later::go_back(s, gate, place)?; }
        agent::plan(s, gate, &task.text, model, &mut Default::default())
    })
}

const SPEECH_HOLD: Duration = Duration::from_millis(200);

#[derive(Default)]
struct Interruption {
    active: bool,
    task: u64,
    stopped: bool,
    onset: Option<(String, Instant)>,
}

#[derive(Default)]
pub(super) struct Interruptions(Mutex<Interruption>, std::sync::Condvar);
impl Interruptions {
    pub(super) fn active(&self) -> bool { self.0.lock().unwrap().active }

    pub(super) fn working(&self, active: bool) {
        let mut state = self.0.lock().unwrap();
        *state = Interruption { active, task: state.task + u64::from(active), ..Default::default() };
    }

    pub(super) fn onset(&self, id: &str) -> Option<u64> {
        let mut state = self.0.lock().unwrap();
        if !state.active { return None; }
        state.onset = Some((id.into(), Instant::now() + SPEECH_HOLD));
        Some(state.task)
    }

    pub(super) fn understood(&self, id: &str, words: &str, task: Option<u64>) {
        let mut state = self.0.lock().unwrap();
        if !state.active || task.is_some_and(|task| task != state.task) { return; }
        state.stopped |= is_stop(words);
        if state.onset.as_ref().is_some_and(|(heard, _)| heard == id) { state.onset = None; }
        self.1.notify_all();
    }

    /// Stop was pressed: only the task ends, not the talk.
    pub(super) fn stop(&self) {
        let mut state = self.0.lock().unwrap();
        state.stopped |= state.active;
        self.1.notify_all();
    }

    pub(super) fn check(&self) -> Result<()> {
        if self.0.lock().unwrap().stopped { Err("Interrupted".into()) } else { Ok(()) }
    }

    fn settle(&self, gate: &dyn Gate) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        loop {
            gate.check()?;
            if state.stopped { return Err("Interrupted".into()); }
            let Some(left) = state.onset.as_ref().and_then(|(_, end)| end.checked_duration_since(Instant::now())) else {
                return Ok(());
            };
            state = self.1.wait_timeout(state, left.min(Duration::from_millis(20))).unwrap().0;
        }
    }
}

struct Voice<'a> {
    inner: &'a dyn Gate,
    interruptions: Arc<Interruptions>,
}
impl Gate for Voice<'_> {
    fn check(&self) -> Result<()> {
        self.inner.check()?;
        self.interruptions.check()
    }
    fn settle(&self) -> Result<()> { self.interruptions.settle(self.inner) }
    fn waiting(&self) -> bool { self.inner.waiting() }
    fn murmur(&self) -> bool { self.inner.murmur() }
    fn added(&self) -> Vec<String> { self.inner.added() }
    fn confirm(&self, question: &str, about: &str, detail: &str) -> Result<bool> {
        self.settle()?;
        self.inner.confirm(question, about, detail)
    }
    fn ask(&self, title: &str, detail: &str) -> Result<()> {
        self.settle()?;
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
                Ok(v) if matches!(v["type"].as_str(), Some("input_audio_buffer.speech_started" | "input_audio_buffer.speech_stopped" | "input_audio_buffer.committed")) => {}
                Ok(v) if !self.observe(&v) => buffered.push_back(v),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err("Realtime disconnected.".into()),
                _ => {}
            }
        }
        self.words.filter(|w| self.id.is_some() && !w.trim().is_empty()).ok_or_else(|| "Could not hear the request.".into())
    }
}

const NOT_MEANT: &str = "Not meant for this";

/// What was said, if it was said to the phone. Right after the microphone was turned on it is.
fn meant(said: &str, open: Duration, last: Option<Duration>) -> Option<String> {
    use crate::voice::meant::{meaning, Meaning, Moment};
    let moment = Moment { first: open < Duration::from_secs(20) && last.is_none(), since: last.map_or(f64::INFINITY, |t| t.as_secs_f64()), ..Default::default() };
    match meaning(said, &moment) { Meaning::Request(words) => Some(words), _ => None }
}

#[test]
fn room_talk_starts_nothing_on_the_phone() {
    let (long, soon) = (Duration::from_secs(600), Some(Duration::from_secs(5)));
    assert_eq!(meant("open the calendar", long, None).as_deref(), Some("open the calendar"));
    assert_eq!(meant("Openfall, what is on my list?", long, None).as_deref(), Some("what is on my list?"));
    assert!(meant("she said that she would come later with her brother", long, None).is_none());
    assert!(meant("okay", long, soon).is_none());
}

/// The live loop: listen, and each time the person finishes speaking, run
/// the reply through the normal engine. Typed requests share the session.
/// Ends when `gate` closes (the bar stopped the session).
pub fn live(session: &mut Session, gate: &dyn Gate, rt: &mut Realtime, typed: mpsc::Receiver<String>) -> Result<()> {
    rt.refresh_screen(session, gate)?;
    session.show.status("Listening");
    emit(json!({"ev":"ready"}));
    if !session.demo { session.later = later::Later::load(); }
    let mut speech = Speech::default();
    let (opened, mut last) = (Instant::now(), None::<Instant>);
    loop {
        gate.check()?;
        if rt.speech.load(SeqCst) && rt.screen.due(Instant::now()) {
            rt.refresh_screen(session, gate)?;
            session.show.status("Listening…");
        }
        let typed_request = typed.try_recv().ok();
        let mut due = None;
        let ev = match typed_request {
            Some(_) => Value::Null,
            None => match rt.events.recv_timeout(Duration::from_millis(30)) {
                Ok(v) if v["type"] == "openfall.closed" => return Err(crate::providers::redact::scrub(v["why"].as_str().unwrap_or(&format!("{} closed the session.", rt.provider_name())))),
                Ok(v) => v,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // The Mac bar owns its clock. Elsewhere use an idle gap in the live loop.
                    if cfg!(target_os = "macos") || speech.id.is_some() || rt.speech.load(SeqCst) || session.later.all().is_empty() { continue; }
                    let now = chrono::Local::now();
                    if !session.later.all().iter().any(|t| t.timer() && !t.paused && t.at <= now.timestamp()) { continue; }
                    due = session.later.take_timer(now);
                    if due.is_none() { continue; }
                    Value::Null
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(format!("{} closed the session.", rt.provider_name())),
            },
        };
        speech.observe(&ev);
        let mut request = match (&typed_request, ev["type"].as_str()) {
            _ if due.is_some() => String::new(),
            (Some(t), _) => t.clone(),
            (None, Some("input_audio_buffer.speech_started")) => {
                if rt.screen.due(Instant::now()) {
                    rt.refresh_screen(session, gate)?;
                }
                session.show.status("Listening…");
                continue;
            }
            (None, Some("input_audio_buffer.committed")) => String::new(),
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
        rt.interruptions.working(true);
        if typed_request.is_some() || due.is_some() { emit(json!({"ev":"working"})); }
        let voice = Voice { inner: gate, interruptions: rt.interruptions.clone() };
        let result = (|| {
            if let Some(task) = due {
                let mut fresh = Session::new(crate::cli::desktop(false), false);
                fresh.show.mirror = session.show.mirror;
                return fire(&mut fresh, &voice, task, rt);
            }
            if typed_request.is_none() {
                rt.start_spoken_reply(&voice)?;
                request = std::mem::take(&mut speech).resolve(&rt.events, &mut rt.buffered, &voice)?;
                if is_stop(&request) { return Err("Interrupted".into()); }
                if cfg!(target_os = "android") {
                    request = meant(&request, opened.elapsed(), last.map(|t| t.elapsed())).ok_or(NOT_MEANT)?;
                }
                emit(json!({"ev":"working"}));
            }
            voice.check()?;
            let previous = std::mem::replace(&mut session.user_request, request.clone());
            let hearings = std::mem::take(&mut session.hearings);
            let history = request.is_empty().then(|| std::mem::take(&mut session.history));
            let result = {
                let _privacy = crate::agent::Privacy::enter(&session.private, false);
                session.spoken = typed_request.is_none();
                let result = live_request(session, &voice, &request, rt);
                if cfg!(target_os = "macos") && session.later.all().iter().any(|t| t.timer()) { emit(json!({"ev":"timer"})); }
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
        if rt.spoken_reply.take().is_some() { rt.cancel(); }
        rt.buffered.clear();
        rt.interruptions.working(false);
        // Too late for this task: the next one starts without it.
        if gate.murmur() { let _ = gate.added(); }
        let _ = rt.close_pending("Finished.");
        match result {
            Ok(o) => {
                last = Some(Instant::now());
                emit(json!({"ev":"done","text":o.message,"ok":o.ok}));
                rt.refresh_screen(session, gate)?;
            }
            Err(e) if e == NOT_MEANT => { emit(json!({"ev":"ignored"})); }
            Err(e) => {
                gate.check()?;
                last = Some(Instant::now());
                emit(json!({"ev":"stopped","text":e}));
            }
        }
        crate::ui::show::reset();
        session.show.status("Listening");
    }
}

#[test]
fn live_timer_reminds_once_without_a_model() {
    struct Fake;
    impl Gate for Fake {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { panic!() }
    }
    impl Model for Fake {
        fn label(&self) -> String { "fake".into() }
        fn turn(&mut self, _: &str, _: &dyn Gate, _: &mut dyn FnMut(&str) -> bool) -> Result<String> { panic!() }
    }
    let mut s = Session::new(Box::<crate::platform::Notes>::default(), false);
    s.spoken = true;
    s.user_request = "in ten minutes remind me to stretch".into();
    let text = s.user_request.clone();
    assert!(live_request(&mut s, &Fake, &text, &mut Fake).unwrap().ok);
    let now = later::moment(s.later.all()[0].at);
    let task = s.later.take_timer(now).unwrap();
    assert!(fire(&mut s, &Fake, task, &mut Fake).unwrap().message.contains("stretch"));
    assert!(s.later.take_timer(now).is_none());
}

#[test]
fn live_voice_typed_timer_and_automatic_prompt() {
    struct Answer(Result<bool>, Mutex<Vec<String>>);
    impl Gate for Answer {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, q: &str, _: &str) -> Result<()> { self.1.lock().unwrap().push(q.into()); self.0.clone().map(|_| ()) }
        fn confirm(&self, q: &str, _: &str, _: &str) -> Result<bool> { self.1.lock().unwrap().push(q.into()); self.0.clone() }
    }
    struct NoModel;
    impl Model for NoModel {
        fn label(&self) -> String { "none".into() }
        fn turn(&mut self, _: &str, _: &dyn Gate, _: &mut dyn FnMut(&str) -> bool) -> Result<String> { panic!() }
    }
    // Typed one-time reminder in live voice works without switch or question.
    let mut s = Session::new(Box::<crate::platform::Notes>::default(), false);
    s.from_bar = true;
    let gate = Answer(Err("should not ask".into()), Default::default());
    let out = live_request(&mut s, &gate, "remind me in 5 hours to call the bank", &mut NoModel).unwrap();
    assert!(out.ok && out.message.contains("Got it") && gate.1.lock().unwrap().is_empty() && s.later.all().len() == 1);

    // Repeating task in live voice asks once and saves on yes.
    let mut s = Session::new(Box::<crate::platform::Notes>::default(), false);
    s.from_bar = true;
    s.can_enable_starts = true;
    let gate = Answer(Ok(false), Default::default());
    let out = live_request(&mut s, &gate, "every morning at 9 open the news", &mut NoModel).unwrap();
    assert_eq!(*gate.1.lock().unwrap(), vec![later::ASK_AUTOMATIC]);
    assert_eq!(s.starts, later::Starts::On);
    assert!(out.message.contains("Got it") && s.later.all().len() == 1);

    // Repeating task in live voice leaves switch off on no.
    let mut s = Session::new(Box::<crate::platform::Notes>::default(), false);
    s.from_bar = true;
    s.can_enable_starts = true;
    let gate = Answer(Err(crate::mcp::NO.into()), Default::default());
    let out = live_request(&mut s, &gate, "every morning at 9 open the news", &mut NoModel).unwrap();
    assert_eq!(out.message, later::LEFT_OFF);
    assert_eq!(s.starts, later::Starts::Off);
    assert!(s.later.all().is_empty());

    // Event in live voice asks once and saves on yes.
    let mut s = Session::new(Box::<crate::platform::Notes>::default(), false);
    s.from_bar = true;
    s.can_enable_starts = true;
    let gate = Answer(Ok(false), Default::default());
    let out = live_request(&mut s, &gate, "when a PDF lands in Downloads, tell me", &mut NoModel).unwrap();
    assert_eq!(*gate.1.lock().unwrap(), vec![later::ASK_AUTOMATIC]);
    assert_eq!(s.starts, later::Starts::On);
    assert!(out.message.contains("tell you") && s.later.all().len() == 1);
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
        tx.send(json!({"type":"input_audio_buffer.speech_started","item_id":"later"})).unwrap();
        for (id, words) in [("old", "send it"), ("new", heard)] {
            tx.send(json!({"type":"conversation.item.input_audio_transcription.completed","item_id":id,"transcript":words})).unwrap();
        }
        let mut kept = Default::default();
        assert_eq!(speech.resolve(&rx, &mut kept, &Listening).ok(), (!heard.is_empty()).then(|| heard.to_owned()));
        assert_eq!(kept[0]["type"], "response.output_item.done");
    }
}

#[test]
fn realtime_negated_stops_release_the_step_and_stop_words_interrupt() {
    struct Listening;
    impl Gate for Listening {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { panic!() }
    }
    let interruptions = Arc::new(Interruptions::default());
    let voice = Voice { inner: &Listening, interruptions: interruptions.clone() };
    for (words, stops) in [
        ("don't stop", false), ("no pares", false), ("ne t’arrête pas", false),
        ("nicht stoppen", false), ("não pare", false), ("मत रोको", false),
        ("stop", true), ("¡Para!", true), ("arrête", true), ("stopp", true),
        ("pare", true), ("रुको", true),
    ] {
        interruptions.working(true);
        let onset = Instant::now();
        let task = interruptions.onset("speech");
        assert!(task.is_some());
        assert!(voice.check().is_ok(), "{words}: onset alone interrupted the task");
        let heard = thread::scope(|scope| {
            let reading = scope.spawn(|| {
                thread::sleep(Duration::from_millis(15));
                let heard = Instant::now();
                interruptions.understood("speech", words, task);
                heard
            });
            let result = voice.settle();
            let settled = Instant::now();
            let heard = reading.join().unwrap();
            assert_eq!(result.is_err(), stops, "{words}");
            assert!(settled >= heard, "{words}: the next step did not wait");
            assert!(settled.duration_since(heard) < SPEECH_HOLD, "{words}: resolution missed its deadline");
            settled.duration_since(heard)
        });
        eprintln!("{words}: onset to settlement {:?}, understood to settlement {heard:?}", onset.elapsed());
    }
    interruptions.working(true);
    let task = interruptions.onset("noise");
    assert!(task.is_some());
    let began = Instant::now();
    assert!(voice.settle().is_ok());
    assert!(began.elapsed() >= SPEECH_HOLD - Duration::from_millis(5));
    interruptions.working(false);
    interruptions.working(true);
    interruptions.understood("noise", "stop", task);
    assert!(voice.check().is_ok(), "an earlier task's transcript interrupted the new task");
}
