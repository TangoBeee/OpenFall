#![cfg_attr(target_os = "macos", allow(dead_code))]
//! Continuous listening state machine, microphone recovery watchdog, and background worker
//! for the Windows and Linux bar (matching Mac's `Ear.swift` + `Listening.swift` + `Mic.swift`).

use super::meant::{self, EarlyFeed, Meaning, Moment};
use crate::ui::tasks::{Answer, Destination};

/// Pure watchdog state machine for self-healing microphone recovery.
#[derive(Clone, Debug)]
pub struct Watchdog {
    has_stream: bool,
    opened_at: f64,
    sound_at: f64,
    signal_at: f64,
    backoff: f64,
    error_seen: bool,
    device_name: Option<String>,
    last_trouble: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchdogStep {
    pub reopen: bool,
    pub trouble_changed: Option<Option<&'static str>>,
    pub poll_ms: u64,
}

impl Watchdog {
    pub fn new(now: f64) -> Self {
        Self {
            has_stream: false,
            opened_at: now - 10.0,
            sound_at: now,
            signal_at: now,
            backoff: 0.2,
            error_seen: false,
            device_name: None,
            last_trouble: None,
        }
    }

    pub fn on_open(&mut self, now: f64, device: Option<String>) {
        self.has_stream = true;
        self.opened_at = now;
        self.error_seen = false;
        self.device_name = device;
    }

    pub fn on_open_failed(&mut self, now: f64) {
        self.has_stream = false;
        self.opened_at = now;
        self.backoff = (self.backoff * 2.0).min(5.0);
    }

    pub fn on_audio(&mut self, now: f64, has_signal: bool) {
        self.sound_at = now;
        if has_signal {
            self.signal_at = now;
            if now - self.opened_at > 1.0 {
                self.backoff = 0.2;
            }
        }
    }

    pub fn on_stream_error(&mut self) {
        self.error_seen = true;
    }

    pub fn tick(&mut self, now: f64, default_device: Option<&str>) -> WatchdogStep {
        let still = now - self.sound_at.max(self.opened_at);
        let mute = now - self.signal_at.max(self.opened_at);
        let switched = default_device.is_some() && default_device != self.device_name.as_deref();
        let reopen = if self.error_seen {
            self.error_seen = false;
            self.has_stream = false;
            self.backoff = (self.backoff * 2.0).min(5.0);
            true
        } else if switched {
            self.backoff = 0.2;
            true
        } else if !self.has_stream {
            now - self.opened_at >= self.backoff
        } else if still > 1.0 + self.backoff || mute > 3.0 + self.backoff {
            self.backoff = (self.backoff * 2.0).min(5.0);
            true
        } else {
            false
        };

        let trouble = if !self.has_stream || mute > 4.0 {
            Some("Waiting for the microphone…")
        } else {
            None
        };
        let trouble_changed = if trouble != self.last_trouble {
            self.last_trouble = trouble;
            Some(trouble)
        } else {
            None
        };
        let healthy = self.has_stream && !reopen && still <= 0.4 && mute <= 0.5;
        WatchdogStep {
            reopen,
            trouble_changed,
            poll_ms: if healthy { 250 } else { 100 },
        }
    }
}

/// Events produced by the background audio + whisper worker.
#[derive(Clone, Debug, PartialEq)]
pub enum EarEvent {
    Drained,
    SpeechStarted,
    UnverifiedSpeech(u64),
    CheckedSpeech(u64, String),
    #[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
    VoiceSample(super::print::Sample, i32),
    #[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
    VoiceNotice(&'static str),
    Level(f32),
    Partial(String),
    Final(String),
    Trouble(Option<String>),
}

/// Snapshot of bar state needed to decide what a spoken sentence means.
#[derive(Clone, Debug, Default)]
pub struct BarVoiceContext {
    pub recording: bool,
    pub running_count: usize,
    pub single_running_id: Option<String>,
    pub stands: bool,
    pub asking: Option<(String, usize, String)>,
    pub typing: bool,
    pub in_call: bool,
    pub inside: bool,
    pub about: String,
}

/// Actions the bar executes in response to continuous listening events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BarVoiceAction {
    /// Ambient talk not meant for Openfall: ignored with no trace of its words.
    Ignore,
    Dictate,
    Prewarm,
    Early { line: String, begin: bool },
    DropWarm,
    Hold,
    Go,
    Submit { text: String, spoken: bool, doubtful: bool, doubtful_ago: Option<u64> },
    Steer { id: String, line: String, perhaps: bool },
    StopAll,
    Answer { id: String, n: usize, answer: Answer },
    AskAgain(String),
    Status(String),
    Sleep,
}

/// Continuous listening controller used directly by the Windows and Linux bar.
pub struct Listener {
    pub active: bool,
    clicked_at: f64,
    called_at: f64,
    last_exchange: f64,
    /// Timestamps of ignored ambient talk (never the words).
    talk: Vec<f64>,
    held: bool,
    /// The question that was open when the present words began.
    spoke_to: Option<(String, usize)>,
    checked_question: Option<(u64, Option<(String, usize)>)>,
    fed_warm: bool,
    pub trouble: Option<String>,
    #[allow(dead_code)]
    pub level: f32,
    pub status: String,
}

impl Default for Listener {
    fn default() -> Self {
        Self {
            active: false,
            clicked_at: -1000.0,
            called_at: -1000.0,
            last_exchange: -1000.0,
            talk: Vec::new(),
            held: false,
            spoke_to: None,
            checked_question: None,
            fed_warm: false,
            trouble: None,
            level: 0.0,
            status: String::new(),
        }
    }
}

impl Listener {
    pub fn turn_on(&mut self, now: f64) -> Vec<BarVoiceAction> {
        self.active = true;
        self.checked_question = None;
        self.clicked_at = now;
        self.called_at = -1000.0;
        self.held = false;
        self.fed_warm = false;
        self.trouble = None;
        self.status = "Listening…".into();
        vec![BarVoiceAction::Prewarm, BarVoiceAction::Status("Listening…".into())]
    }

    pub fn turn_off(&mut self) -> Vec<BarVoiceAction> {
        let mut out = Vec::new();
        if self.fed_warm {
            self.fed_warm = false;
            out.push(BarVoiceAction::DropWarm);
        }
        if self.held {
            self.held = false;
            out.push(BarVoiceAction::Go);
        }
        self.active = false;
        self.trouble = None;
        self.level = 0.0;
        self.status.clear();
        out
    }

    pub fn note_exchange(&mut self, now: f64) {
        self.last_exchange = now;
    }

    pub fn moment(&self, now: f64, ctx: &BarVoiceContext) -> Moment {
        let busy = self.talk.iter().filter(|&&t| now - t < 60.0).count() > 2;
        let running = ctx.running_count > 0;
        let last = self.last_exchange.max(self.clicked_at);
        let since = if last < -500.0 { f64::INFINITY } else { (now - last).max(0.0) };
        Moment {
            running,
            stands: ctx.stands,
            since,
            asked: ctx.asking.is_some(),
            first: now - self.clicked_at < 15.0,
            called: now - self.called_at < 6.0,
            busy,
            aside: ctx.in_call,
            sure: None,
            about: ctx.about.clone(),
            playing: false,
        }
    }

    pub fn on_event(&mut self, event: EarEvent, now: f64, ctx: &BarVoiceContext) -> Vec<BarVoiceAction> {
        if !self.active {
            return Vec::new();
        }
        match event {
            #[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
            EarEvent::VoiceNotice(msg) => vec![BarVoiceAction::Status(msg.into())],
            #[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
            EarEvent::VoiceSample(..) => Vec::new(),
            EarEvent::Drained => Vec::new(),
            EarEvent::Level(l) => {
                self.level = l;
                Vec::new()
            }
            EarEvent::Trouble(t) => {
                self.trouble = t.clone();
                let msg = t.unwrap_or_else(|| "Listening…".into());
                self.status = msg.clone();
                vec![BarVoiceAction::Status(msg)]
            }
            EarEvent::SpeechStarted | EarEvent::UnverifiedSpeech(_) => {
                let question = ctx.asking.as_ref().map(|(id, n, _)| (id.clone(), *n));
                if let EarEvent::UnverifiedSpeech(number) = event {
                    self.checked_question = Some((number, question));
                } else {
                    self.spoke_to = question;
                }
                let moment = self.moment(now, ctx);
                let mut out = Vec::new();
                if ctx.running_count == 0 && (moment.together() || moment.first) {
                    out.push(BarVoiceAction::Prewarm);
                } else if matches!(event, EarEvent::SpeechStarted) && ctx.running_count == 1 && !self.held && now - self.last_exchange < 3.0 {
                    self.held = true;
                    out.push(BarVoiceAction::Hold);
                }
                out
            }
            EarEvent::Partial(text) => self.on_partial(&text, now, ctx),
            EarEvent::Final(text) => self.on_final(&text, now, ctx),
            EarEvent::CheckedSpeech(number, text) => {
                self.spoke_to = self.checked_question.as_ref()
                    .filter(|(started, _)| *started == number).and_then(|(_, question)| question.clone());
                self.on_final(&text, now, ctx)
            }
        }
    }

    fn on_partial(&mut self, text: &str, now: f64, ctx: &BarVoiceContext) -> Vec<BarVoiceAction> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let moment = self.moment(now, ctx);
        if ctx.recording && "stop recording".starts_with(&meant::bare(trimmed).to_lowercase()) { return vec![]; }
        let mut out = Vec::new();
        if ctx.running_count == 1 && !self.held && (meant::steps_in(trimmed) || now - self.last_exchange < 3.0) {
            self.held = true;
            out.push(BarVoiceAction::Hold);
        }
        if ctx.running_count == 0 && (moment.together() || meant::named(trimmed)) {
            out.push(BarVoiceAction::Prewarm);
        }
        #[cfg(any(test,windows,target_os="linux"))]
        if super::typing::command(meant::bare(trimmed)) == Some(super::typing::Command::Start) { return out; }
        match meant::meaning(trimmed, &moment) {
            Meaning::Stop => {
                let plain = meant::words(trimmed).join(" ");
                if meant::HALFWAY.contains(&plain.as_str()) || ctx.running_count > 1 {
                    return out;
                }
                if self.fed_warm {
                    self.fed_warm = false;
                    out.push(BarVoiceAction::DropWarm);
                }
                self.held = false;
                out.push(BarVoiceAction::StopAll);
            }
            Meaning::Request(words) if ctx.running_count == 0 && ctx.inside && !ctx.typing => {
                if Destination::split(&words).len() == 1 {
                    if let Some(feed) = meant::early_feed(trimmed, &words, &moment) {
                        self.fed_warm = true;
                        match feed {
                            EarlyFeed::Early(line) => out.push(BarVoiceAction::Early { line, begin: false }),
                            EarlyFeed::Begin(line) => out.push(BarVoiceAction::Early { line, begin: true }),
                        }
                    }
                }
            }
            _ => {}
        }
        out
    }

    fn on_final(&mut self, text: &str, now: f64, ctx: &BarVoiceContext) -> Vec<BarVoiceAction> {
        let trimmed = text.trim();
        let mut out = Vec::new();
        let spoke_to = self.spoke_to.take();
        if trimmed.is_empty() {
            if self.held {
                self.held = false;
                out.push(BarVoiceAction::Go);
            }
            return out;
        }
        let moment = self.moment(now, ctx);

        if ctx.recording && (!moment.aside || meant::named(trimmed))
            && crate::record_words::read(meant::bare(trimmed)) == Some(crate::record_words::Command::Stop) {
            if self.held { self.held = false; out.push(BarVoiceAction::Go); }
            out.push(BarVoiceAction::Submit { text: "stop recording".into(), spoken: true, doubtful: false, doubtful_ago: None });
            return out;
        }

        #[cfg(any(test,windows,target_os="linux"))]
        if super::typing::command(meant::bare(trimmed)) == Some(super::typing::Command::Start) {
            if self.held { self.held = false; out.push(BarVoiceAction::Go); }
            if self.fed_warm { self.fed_warm = false; out.push(BarVoiceAction::DropWarm); }
            out.push(BarVoiceAction::Dictate);
            return out;
        }

        // Confirmation question open: plain yes/no/all answers it; in a call, name is required.
        if let Some((owner_id, n, question)) = &ctx.asking {
            let bare = meant::bare(trimmed);
            if meant::is_stop(bare) && !meant::negated_stop(trimmed) {
                self.held = false;
                return vec![BarVoiceAction::StopAll];
            }
            if moment.aside && !meant::named(trimmed) {
                if self.held {
                    self.held = false;
                    out.push(BarVoiceAction::Go);
                }
                out.push(BarVoiceAction::Ignore);
                return out;
            }
            if let Some(ans) = Answer::of(trimmed, question, false) {
                self.held = false;
                self.last_exchange = now;
                return match ans {
                    Answer::Unclear => vec![BarVoiceAction::AskAgain("Please answer yes or no.".into())],
                    // A yes that began before this question was there was said to something else.
                    Answer::Yes { .. } | Answer::All if spoke_to != Some((owner_id.clone(), *n)) => vec![BarVoiceAction::AskAgain("Please answer yes or no.".into())],
                    other => vec![BarVoiceAction::Answer { id: owner_id.clone(), n: *n, answer: other }],
                };
            }
            // "Yes, but make it two" steers the task instead of approving blindly.
            if let Some(more) = meant::goes_on(trimmed) {
                if meant::named(trimmed) || meant::likely(&more, true) >= 0.3 || more.to_lowercase().starts_with("but ") {
                    self.held = false;
                    self.last_exchange = now;
                    return vec![BarVoiceAction::Steer { id: owner_id.clone(), line: one_line(bare, 1000), perhaps: false }];
                }
            }
        }

        let meaning = meant::meaning(trimmed, &moment);
        if self.fed_warm && ctx.running_count == 0 && !matches!(meaning, Meaning::Request(_)) {
            self.fed_warm = false;
            out.push(BarVoiceAction::DropWarm);
        }

        match meaning {
            Meaning::Ignore => {
                if meant::talk(trimmed) {
                    self.record_talk(now);
                }
                if self.held {
                    self.held = false;
                    out.push(BarVoiceAction::Go);
                }
                out.push(BarVoiceAction::Ignore);
            }
            Meaning::Unclear => {
                if moment.first {
                    self.clicked_at = now;
                }
                if self.held {
                    self.held = false;
                    out.push(BarVoiceAction::Go);
                }
                let msg = "I didn't catch that. Say it again?".to_owned();
                self.status = msg.clone();
                out.push(BarVoiceAction::Status(msg));
            }
            Meaning::Wake => {
                if !moment.aside {
                    self.clicked_at = now;
                }
                self.called_at = now;
                if ctx.running_count == 1 && !self.held {
                    self.held = true;
                    out.push(BarVoiceAction::Hold);
                }
                self.status = "Yes?".into();
                out.push(BarVoiceAction::Status("Yes?".into()));
            }
            Meaning::Sleep => {
                out.extend(self.turn_off());
                out.push(BarVoiceAction::Sleep);
            }
            Meaning::Stop => {
                self.held = false;
                out.push(BarVoiceAction::StopAll);
            }
            Meaning::Request(words) => {
                let unsure = meant::doubts(trimmed, &words, &moment);
                self.clicked_at = -1000.0;
                self.called_at = -1000.0;
                let line = one_line(&words, 1000);
                if ctx.running_count == 0 {
                    if unsure && (ctx.typing || !ctx.inside) {
                        if self.fed_warm {
                            self.fed_warm = false;
                            out.push(BarVoiceAction::DropWarm);
                        }
                        out.push(BarVoiceAction::Ignore);
                        return out;
                    }
                    if unsure && self.fed_warm {
                        self.fed_warm = false;
                        out.push(BarVoiceAction::DropWarm);
                    }
                    self.fed_warm = false;
                    self.last_exchange = now;
                    let doubtful_ago = unsure
                        .then(|| moment.since.is_finite().then_some(moment.since.max(0.0) as u64))
                        .flatten();
                    out.push(BarVoiceAction::Submit {
                        text: line,
                        spoken: true,
                        doubtful: unsure,
                        doubtful_ago,
                    });
                } else {
                    if unsure && meant::talk(&words) {
                        self.record_talk(now);
                    }
                    self.last_exchange = now;
                    if unsure {
                        if self.held {
                            self.held = false;
                            out.push(BarVoiceAction::Go);
                        }
                        if let Some(id) = &ctx.single_running_id {
                            out.push(BarVoiceAction::Steer { id: id.clone(), line, perhaps: true });
                        }
                    } else {
                        if self.held {
                            self.held = false;
                            out.push(BarVoiceAction::Go);
                        }
                        out.push(BarVoiceAction::Submit {
                            text: line,
                            spoken: true,
                            doubtful: false,
                            doubtful_ago: None,
                        });
                    }
                }
            }
        }
        out
    }

    fn record_talk(&mut self, now: f64) {
        self.talk.push(now);
        if self.talk.len() > 10 {
            self.talk.drain(..self.talk.len() - 10);
        }
    }
}

fn one_line(s: &str, most: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

/// Background audio + energy gate + whisper.cpp (+ Silero VAD) pipeline for Windows and Linux.
/// Nothing runs while silent except the cheap energy check in `vad::Gate`.
#[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
pub struct Worker {
    pub events: std::sync::mpsc::Receiver<EarEvent>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    finish: std::sync::mpsc::Sender<Vec<i16>>,
    _mic: super::mic::ContinuousMic,
}

#[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
impl Worker {
    pub fn finish(&self) { let _ = self.finish.send(Vec::new()); }

    pub fn start(
        cli: std::path::PathBuf,
        model: std::path::PathBuf,
        silero: Option<std::path::PathBuf>,
        profile: Option<super::print::Profile>,
        enrolling: bool,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        use super::vad::{Gate, GateEvent};
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc,
        };

        let stop = Arc::new(AtomicBool::new(false));
        let (ev_tx, ev_rx) = mpsc::channel::<EarEvent>();
        let (audio_tx, audio_rx) = mpsc::channel::<Vec<i16>>();
        let finish = audio_tx.clone();
        let (job_tx, job_rx) = mpsc::channel::<(Option<u64>, bool, Vec<i16>)>();
        let wake = Arc::new(wake);

        // Self-healing microphone thread (recovers automatically on unplug / stall).
        let trouble_tx = ev_tx.clone();
        let trouble_wake = Arc::clone(&wake);
        let mic = super::mic::ContinuousMic::start(
            move |chunk| chunk.is_empty() || audio_tx.send(chunk).is_ok(),
            move |trouble| {
                let _ = trouble_tx.send(EarEvent::Trouble(trouble.map(str::to_owned)));
                trouble_wake();
            },
        );

        // Energy gate thread: while silent, ONLY runs the energy check.
        let gate_stop = Arc::clone(&stop);
        let gate_ev = ev_tx.clone();
        let gate_wake = Arc::clone(&wake);
        std::thread::spawn(move || {
            let mut gate = Gate::default();
            let mut last_level = 0.0f32;
            let mut utterance = 0;
            while !gate_stop.load(Ordering::Relaxed) {
                match audio_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(chunk) => {
                        let finishing = chunk.is_empty();
                        let events = if finishing { gate.push(&[0; 16000]) } else { gate.push(&chunk) };
                        if (gate.level - last_level).abs() > 0.08 || (gate.level == 0.0 && last_level > 0.0) {
                            last_level = gate.level;
                            let _ = gate_ev.send(EarEvent::Level(gate.level));
                        }
                        for ev in events {
                            match ev {
                                GateEvent::SpeechStarted if !enrolling => {
                                    let event = if profile.is_some() {
                                        utterance += 1;
                                        EarEvent::UnverifiedSpeech(utterance)
                                    } else { EarEvent::SpeechStarted };
                                    let _ = gate_ev.send(event);
                                    gate_wake();
                                }
                                GateEvent::SpeechStarted => {}
                                GateEvent::Pause(_) if enrolling || profile.is_some() => {}
                                GateEvent::Pause(samples) => {
                                    let _ = job_tx.send((None, false, samples));
                                }
                                GateEvent::Utterance(samples) => {
                                    if enrolling || profile.is_some() {
                                        let (sample, frames) = super::print::features(&samples);
                                        if enrolling {
                                            let _ = gate_ev.send(EarEvent::VoiceSample(sample, frames));
                                            gate_wake();
                                            continue;
                                        }
                                        if let Some(profile) = &profile {
                                            match super::print::compare(profile, &sample, frames) {
                                                -1 => {
                                                    let _ = gate_ev.send(EarEvent::VoiceNotice(super::print::DIFFERENT));
                                                    gate_wake();
                                                    continue;
                                                }
                                                0 => {
                                                    let _ = gate_ev.send(EarEvent::VoiceNotice(super::print::UNCERTAIN));
                                                    gate_wake();
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                    let _ = job_tx.send((profile.map(|_| utterance), true, samples));
                                }
                            }
                        }
                        if finishing {
                            let _ = job_tx.send((None, true, Vec::new()));
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });

        // Transcription thread: runs whisper.cpp (+ Silero VAD) ONLY on speech segments.
        let tx_stop = Arc::clone(&stop);
        let tx_ev = ev_tx;
        let tx_wake = wake;
        std::thread::spawn(move || {
            use std::time::Instant;
            let start = || super::whisper::server::Server::start(&cli,&model,silero.as_deref());
            let mut server = start();
            let mut failed = Instant::now();
            while !tx_stop.load(Ordering::Relaxed) {
                match job_rx.recv_timeout(std::time::Duration::from_millis(150)) {
                    Ok((mut number, mut is_final, mut samples)) => {
                        // Only a partial can be superseded. Every finished sentence matters.
                        while !is_final {
                            let Ok(next) = job_rx.try_recv() else { break };
                            (number, is_final, samples) = next;
                        }
                        if samples.is_empty() {
                            let _ = tx_ev.send(EarEvent::Drained);
                            tx_wake();
                            break;
                        }
                        if tx_stop.load(Ordering::Relaxed) {
                            break;
                        }
                        if server.is_none() && super::whisper::server::retry(failed,Instant::now()) {
                            server = start();
                            failed = Instant::now();
                        }
                        let heard = server.as_mut().and_then(|s| s.hear(&samples,&tx_stop));
                        if tx_stop.load(Ordering::Relaxed) { break; }
                        match heard.map(Ok).unwrap_or_else(|| {
                            if server.take().is_some() { failed = Instant::now(); }
                            super::whisper::transcribe_samples(&cli,&model,silero.as_deref(),&samples,"Openfall")
                        }) {
                            Ok(text) if !text.is_empty() => {
                                let ev = if let Some(number) = number {
                                    EarEvent::CheckedSpeech(number, text)
                                } else if is_final {
                                    EarEvent::Final(text)
                                } else {
                                    EarEvent::Partial(text)
                                };
                                let _ = tx_ev.send(ev);
                                tx_wake();
                            }
                            Ok(_) if is_final => {
                                let _ = tx_ev.send(EarEvent::Final(String::new()));
                                tx_wake();
                            }
                            _ => {}
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });

        Self { events: ev_rx, stop, finish, _mic: mic }
    }
}

#[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watchdog_recovers_from_unplug_silence_and_device_switch() {
        let mut wd = Watchdog::new(0.0);
        // Initial open fails -> backs off and reports trouble after 4s.
        assert!(wd.tick(0.0, None).reopen);
        wd.on_open_failed(0.0);
        assert!(!wd.tick(0.1, None).reopen);
        assert!(wd.tick(0.5, None).reopen);

        // Device appears and opens -> healthy audio clears trouble and resets backoff.
        wd.on_open(1.0, Some("Built-in Mic".into()));
        wd.on_audio(1.2, true);
        let step = wd.tick(1.3, Some("Built-in Mic"));
        assert!(!step.reopen);
        assert_eq!(step.poll_ms, 250);

        // Stream error (unplugged) -> triggers immediate reopen.
        wd.on_stream_error();
        let unplugged = wd.tick(2.0, Some("Built-in Mic"));
        assert!(unplugged.reopen);
        assert_eq!(unplugged.poll_ms, 100);

        // Reopens on new headset device -> recovers cleanly.
        wd.on_open(2.1, Some("USB Headset".into()));
        wd.on_audio(2.2, true);
        assert!(!wd.tick(2.3, Some("USB Headset")).reopen);

        // Default device switches -> reopens automatically on the new device.
        assert!(wd.tick(3.0, Some("Desk Mic")).reopen);
        wd.on_open(3.0, Some("Desk Mic".into()));
        wd.on_audio(3.1, true);

        // Dead mic emitting only zeros for > 4s -> reports trouble and reopens.
        let dead = wd.tick(8.0, Some("Desk Mic"));
        assert!(dead.reopen);
        assert_eq!(dead.trouble_changed, Some(Some("Waiting for the microphone…")));

        // Signal returns -> clears trouble.
        wd.on_open(8.1, Some("Desk Mic".into()));
        wd.on_audio(8.2, true);
        let back = wd.tick(8.3, Some("Desk Mic"));
        assert!(!back.reopen);
        assert_eq!(back.trouble_changed, Some(None));
    }

    #[test]
    fn unverified_voice_prewarms_but_does_not_pause_a_task() {
        let mut ear = Listener::default();
        ear.turn_on(10.0);
        let idle = BarVoiceContext { inside: true, ..Default::default() };
        assert_eq!(ear.on_event(EarEvent::UnverifiedSpeech(1), 10.5, &idle), vec![BarVoiceAction::Prewarm]);
        ear.note_exchange(10.5);
        let busy = BarVoiceContext { running_count: 1, single_running_id: Some("task".into()), ..idle };
        assert!(ear.on_event(EarEvent::UnverifiedSpeech(2), 11.0, &busy).is_empty());
        assert_eq!(ear.on_event(EarEvent::SpeechStarted, 11.5, &busy), vec![BarVoiceAction::Hold]);
    }

    #[test]
    fn recording_stop_does_not_answer_a_question_or_cancel_work() {
        let mut ear = Listener::default();
        ear.turn_on(10.);
        let ctx = BarVoiceContext { recording: true, inside: true, running_count: 1,
            asking: Some(("job".into(), 2, "Send this?".into())), ..Default::default() };
        assert_eq!(ear.on_event(EarEvent::Final("stop recording".into()), 12., &ctx),
            vec![BarVoiceAction::Submit { text: "stop recording".into(), spoken: true, doubtful: false, doubtful_ago: None }]);
    }

    #[test]
    fn checked_voice_cannot_use_the_next_utterances_approval_context() {
        let mut ear = Listener::default();
        ear.turn_on(10.0);
        let mut ctx = BarVoiceContext { inside: true, running_count: 1, ..Default::default() };
        ear.on_event(EarEvent::UnverifiedSpeech(1), 11.0, &ctx);
        ctx.asking = Some(("task".into(), 1, "Send this?".into()));
        ear.on_event(EarEvent::UnverifiedSpeech(2), 12.0, &ctx);
        let late = ear.on_event(EarEvent::CheckedSpeech(1, "yes".into()), 13.0, &ctx);
        assert_eq!(late, vec![BarVoiceAction::AskAgain("Please answer yes or no.".into())]);
        let current = ear.on_event(EarEvent::CheckedSpeech(2, "yes".into()), 14.0, &ctx);
        assert!(matches!(current.as_slice(), [BarVoiceAction::Answer { id, n: 1, .. }] if id == "task"));
    }

    #[test]
    fn dictation_reserves_only_the_command() {
        let mut ear = Listener::default();
        let ctx = BarVoiceContext { inside: true, recording: true, ..Default::default() };
        ear.turn_on(10.0);
        let start = "Type what I say.";
        assert!(ear.on_event(EarEvent::Partial(start.into()),11.,&ctx).iter().all(|a| *a == BarVoiceAction::Prewarm));
        assert_eq!(ear.on_event(EarEvent::Final(start.into()),12.,&ctx),[BarVoiceAction::Dictate]);
        let line = "type what is on the list into the note";
        let early = ear.on_event(EarEvent::Partial(line.into()),13.,&ctx);
        assert!(early.contains(&BarVoiceAction::Early { line: line.into(), begin: false }), "{early:?}");
    }

    #[test]
    fn continuous_listener_handles_first_window_steering_stop_yes_no_and_ignores_talk() {
        let mut ear = Listener::default();
        let idle = BarVoiceContext { inside: true, ..Default::default() };

        // 1. One click turns on and prewarms; no name needed right after switching on.
        let on = ear.turn_on(10.0);
        assert!(ear.active);
        assert!(on.contains(&BarVoiceAction::Prewarm));
        let req = ear.on_event(EarEvent::Final("open Notes and write hello".into()), 12.0, &idle);
        assert_eq!(
            req,
            vec![BarVoiceAction::Submit {
                text: "open Notes and write hello".into(),
                spoken: true,
                doubtful: false,
                doubtful_ago: None,
            }]
        );

        // 2. Partial speech starts early work on warm runner.
        let early = ear.on_event(EarEvent::Partial("open Notes and write a list".into()), 15.0, &idle);
        assert!(early.contains(&BarVoiceAction::Early {
            line: "open Notes and write a list".into(),
            begin: true,
        }));

        // 3. During a task, words steer it and "stop" stops at once.
        let running = BarVoiceContext {
            running_count: 1,
            single_running_id: Some("t001".into()),
            inside: true,
            about: "open Notes and write hello".into(),
            ..Default::default()
        };
        let steer = ear.on_event(EarEvent::Final("make it two lines".into()), 18.0, &running);
        assert!(matches!(
            steer.as_slice(),
            [BarVoiceAction::Submit { text, .. }] | [BarVoiceAction::Steer { line: text, .. }]
                if text == "make it two lines"
        ));
        let stop_now = ear.on_event(EarEvent::Partial("stop".into()), 19.0, &running);
        assert!(stop_now.contains(&BarVoiceAction::StopAll));

        // 4. Spoken yes/no answers an open confirmation question; in a call requires name.
        let asking = BarVoiceContext {
            running_count: 1,
            single_running_id: Some("t001".into()),
            asking: Some(("t001".into(), 3, "Send this message?".into())),
            inside: true,
            ..Default::default()
        };
        // It began before the question was there.
        ear.on_event(EarEvent::SpeechStarted, 21.0, &running);
        assert!(matches!(ear.on_event(EarEvent::Final("yes".into()), 21.5, &asking)[..], [BarVoiceAction::AskAgain(_)]));
        ear.on_event(EarEvent::SpeechStarted, 21.8, &asking);
        assert_eq!(
            ear.on_event(EarEvent::Final("yes".into()), 22.0, &asking),
            vec![BarVoiceAction::Answer {
                id: "t001".into(),
                n: 3,
                answer: Answer::Yes { softly: false },
            }]
        );
        let asking_in_call = BarVoiceContext { in_call: true, ..asking.clone() };
        assert_eq!(
            ear.on_event(EarEvent::Final("yes".into()), 23.0, &asking_in_call),
            vec![BarVoiceAction::Ignore]
        );
        assert_eq!(
            ear.on_event(EarEvent::Final("Openfall, no".into()), 24.0, &asking_in_call),
            vec![BarVoiceAction::Answer { id: "t001".into(), n: 3, answer: Answer::No }]
        );

        // 5. Talk not meant for Openfall is ignored with zero trace of its words.
        let ignored = ear.on_event(
            EarEvent::Final("we had lunch with my sister yesterday at noon".into()),
            400.0,
            &idle,
        );
        assert_eq!(ignored, vec![BarVoiceAction::Ignore]);
        assert!(!ear.status.contains("sister"));
        assert!(!ear.status.contains("lunch"));

        // 6. "stop listening" switches the microphone off.
        let sleep = ear.on_event(EarEvent::Final("stop listening".into()), 405.0, &idle);
        assert!(!ear.active);
        assert!(sleep.contains(&BarVoiceAction::Sleep));
    }
}
