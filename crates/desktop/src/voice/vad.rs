//! One utterance of 16 kHz mono PCM, analyzed in 20 ms frames.
#![cfg(any(feature = "mic", test))]
#![cfg_attr(target_os = "macos", allow(dead_code))]

const FRAME: usize = 320;

#[derive(Default)]
pub struct Vad {
    samples: Vec<i16>,
    cursor: usize,
    floor: f32,
    voiced: usize,
    start: Option<usize>,
    last_voice: usize,
}

impl Vad {
    pub fn silent_start(&self) -> bool { self.start.is_none() && self.voiced == 0 && self.cursor >= 400 * FRAME }

    /// Stop after 700 ms of quiet. Keep 200 ms on either side for soft consonants.
    pub fn push(&mut self, chunk: &[i16]) -> Option<Vec<i16>> {
        self.samples.extend_from_slice(chunk);
        while self.cursor + FRAME <= self.samples.len() {
            let frame = &self.samples[self.cursor..self.cursor + FRAME];
            let rms = (frame.iter().map(|&x| (x as f32).powi(2)).sum::<f32>() / FRAME as f32).sqrt();
            self.cursor += FRAME;
            // Use the quietest startup frame so an early syllable cannot raise the floor.
            if self.cursor <= 5 * FRAME {
                self.floor = if self.cursor == FRAME { rms } else { self.floor.min(rms) };
                continue;
            }
            let threshold = if self.start.is_some() { 1.6 } else { 2.5 };
            if rms > (self.floor * threshold).max(150.) {
                self.voiced += 1;
                if self.voiced == 3 {
                    self.start.get_or_insert(self.cursor.saturating_sub(13 * FRAME));
                }
                self.last_voice = self.cursor;
            } else {
                self.voiced = 0;
                self.floor += (rms - self.floor) * 0.05;
                if let Some(start) = self.start {
                    if self.cursor - self.last_voice >= 35 * FRAME {
                        return Some(self.samples[start..self.last_voice + 10 * FRAME].to_vec());
                    }
                }
            }
        }
        None
    }
}

/// Output of the cheap continuous energy gate (runs on every 20 ms frame; while silent,
/// nothing else runs). Whisper.cpp + Silero VAD handle exact speech bounds downstream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GateEvent {
    SpeechStarted,
    /// Brief pause mid-utterance: lets early start or immediate "stop" fire without waiting.
    Pause(Vec<i16>),
    /// Complete utterance ready for local transcription.
    Utterance(Vec<i16>),
}

/// Cheap continuous energy gate for always-on listening (16 kHz mono i16).
pub struct Gate {
    pending: Vec<i16>,
    preroll: Vec<i16>,
    utterance: Vec<i16>,
    before: f32,
    room: f32,
    pub busy: f32,
    pub level: f32,
    voiced_run: usize,
    speaking: bool,
    voiced_total: usize,
    silent_run: usize,
    pause_sent_at: usize,
    pause_id: u64,
    turn_asked: bool,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            pending: Vec::new(),
            preroll: Vec::new(),
            utterance: Vec::new(),
            before: 0.0,
            room: 0.002,
            busy: 0.0,
            level: 0.0,
            voiced_run: 0,
            speaking: false,
            voiced_total: 0,
            silent_run: 0,
            pause_sent_at: 0,
            pause_id: 0,
            turn_asked: false,
        }
    }
}

impl Gate {
    pub(crate) const FRAME_SAMPLES: usize = FRAME; // 20 ms at 16 kHz
    const PREROLL_SAMPLES: usize = 15 * FRAME; // 300 ms
    pub(crate) const TURN_FRAMES: usize = 8;   // 160 ms
    const PAUSE_FRAMES: usize = 12;            // 240 ms
    pub(crate) const END_FRAMES: usize = 30;   // 600 ms
    const MAX_UTT_SAMPLES: usize = 1250 * FRAME; // 25 s

    pub(crate) fn is_speaking(&self) -> bool {
        self.speaking
    }

    pub(crate) fn pause_id(&self) -> u64 {
        self.pause_id
    }

    #[cfg(test)]
    pub fn speaking(&self) -> bool {
        self.speaking
    }

    /// Feed 16 kHz mono PCM samples. Returns events (empty while silent).
    #[cfg(test)]
    pub fn push(&mut self, chunk: &[i16]) -> Vec<GateEvent> {
        self.push_with(chunk, Self::END_FRAMES)
    }

    /// Like `push`, ending the utterance after `end_frames` (20 ms each) of silence.
    pub(crate) fn push_with(&mut self, chunk: &[i16], end_frames: usize) -> Vec<GateEvent> {
        self.pending.extend_from_slice(chunk);
        let mut events = Vec::new();
        let mut off = 0;
        while off + FRAME <= self.pending.len() {
            let frame = &self.pending[off..off + FRAME];
            off += FRAME;
            // High-pass pre-emphasis: a fan is mostly low frequencies, a voice is not.
            let mut sum = 0.0f32;
            for &s in frame {
                let f = s as f32 / 32768.0;
                let high = f - 0.95 * self.before;
                self.before = f;
                sum += high * high;
            }
            let rms = (sum / FRAME as f32).sqrt();
            let secs = FRAME as f32 / 16_000.0;
            self.room = rms.min(self.room * (1.0 + secs / 8.0) + secs / 5000.0);
            let least = (self.room * 3.0).max(0.0012);
            let loud = rms > least;
            self.busy += ((if loud { 1.0 } else { 0.0 }) - self.busy) * (secs / 15.0).min(1.0);
            self.level = if loud && self.busy < 0.8 {
                (0.2 + (rms / least).log2() / 5.0).clamp(0.0, 1.0)
            } else {
                0.0
            };

            if !self.speaking {
                self.preroll.extend_from_slice(frame);
                if self.preroll.len() > Self::PREROLL_SAMPLES {
                    let cut = self.preroll.len() - Self::PREROLL_SAMPLES;
                    self.preroll.drain(..cut);
                }
                if loud {
                    self.voiced_run += 1;
                    if self.voiced_run >= 3 {
                        self.speaking = true;
                        self.voiced_total = self.voiced_run;
                        self.silent_run = 0;
                        self.pause_sent_at = 0;
                        self.pause_id += 1;
                        self.turn_asked = false;
                        self.utterance.clear();
                        self.utterance.extend_from_slice(&self.preroll);
                        events.push(GateEvent::SpeechStarted);
                    }
                } else {
                    self.voiced_run = 0;
                }
            } else {
                self.utterance.extend_from_slice(frame);
                if loud {
                    if self.silent_run > 0 {
                        self.pause_id += 1;
                        self.turn_asked = false;
                    }
                    self.voiced_total += 1;
                    self.silent_run = 0;
                } else {
                    self.silent_run += 1;
                    if self.silent_run == Self::PAUSE_FRAMES
                        && self.voiced_total >= 15
                        && self.utterance.len() >= self.pause_sent_at + 20 * FRAME
                    {
                        self.pause_sent_at = self.utterance.len();
                        events.push(GateEvent::Pause(self.utterance.clone()));
                    }
                }
                if let Some(ev) = self.finish_if_ready(end_frames) {
                    events.push(ev);
                }
            }
        }
        if off > 0 {
            self.pending.drain(..off);
        }
        events
    }

    /// Return the last 8 s of the current utterance once per pause to check end-of-turn.
    pub(crate) fn take_turn_audio(&mut self) -> Option<(u64, Vec<i16>)> {
        if !self.speaking || self.turn_asked || self.silent_run < Self::TURN_FRAMES || self.utterance.len() < 8_000 {
            return None;
        }
        self.turn_asked = true;
        let tail = &self.utterance[self.utterance.len().saturating_sub(128_000)..];
        Some((self.pause_id, tail.to_vec()))
    }

    /// End the current utterance immediately if silence has already reached `end_frames`.
    pub(crate) fn finish_if_ready(&mut self, end_frames: usize) -> Option<GateEvent> {
        if !self.speaking || (self.silent_run < end_frames && self.utterance.len() < Self::MAX_UTT_SAMPLES) {
            return None;
        }
        let mut out = std::mem::take(&mut self.utterance);
        // Keep at most 200 ms of trailing silence.
        if self.silent_run > 10 {
            let trim = (self.silent_run - 10) * FRAME;
            if out.len() > trim {
                out.truncate(out.len() - trim);
            }
        }
        self.speaking = false;
        self.voiced_run = 0;
        self.voiced_total = 0;
        self.silent_run = 0;
        self.pause_sent_at = 0;
        self.pause_id += 1;
        self.turn_asked = false;
        self.preroll.clear();
        Some(GateEvent::Utterance(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frames: usize, level: i16) -> Vec<i16> {
        (0..frames * FRAME).map(|i| if i % 40 < 20 { level } else { -level }).collect()
    }

    #[test]
    fn continuous_gate_stays_quiet_in_silence_and_segments_multiple_utterances() {
        let mut gate = Gate::default();
        // Pure silence and single click trigger nothing and keep memory tiny.
        assert!(gate.push(&tone(200, 0)).is_empty());
        assert!(!gate.speaking());
        assert!(gate.push(&tone(1, 12000)).is_empty());
        assert!(gate.push(&tone(20, 0)).is_empty());

        // First utterance: voice -> pause -> more voice -> silence end.
        let mut events = Vec::new();
        events.extend(gate.push(&tone(20, 4000)));
        assert!(events.contains(&GateEvent::SpeechStarted));
        events.extend(gate.push(&tone(13, 0)));
        assert!(events.iter().any(|e| matches!(e, GateEvent::Pause(_))));
        events.extend(gate.push(&tone(10, 4000)));
        events.extend(gate.push(&tone(31, 0)));
        assert!(events.iter().any(|e| matches!(e, GateEvent::Utterance(s) if !s.is_empty())));
        assert!(!gate.speaking());

        // Second utterance works right after without resetting the gate.
        let mut second = Vec::new();
        second.extend(gate.push(&tone(15, 4000)));
        second.extend(gate.push(&tone(31, 0)));
        assert!(second.iter().any(|e| matches!(e, GateEvent::Utterance(s) if !s.is_empty())));
    }

    #[test]
    fn trims_noise_but_keeps_short_pauses_across_chunks() {
        let mut vad = Vad::default();
        let audio = [tone(50, 500), tone(20, 3000), tone(25, 500), tone(10, 2500), tone(35, 500)].concat();
        let out = audio.chunks(137).find_map(|chunk| vad.push(chunk)).unwrap();
        assert_eq!(out, audio[40 * FRAME..115 * FRAME]);
    }

    #[test]
    fn early_speech_waits_for_a_full_hangover() {
        let mut vad = Vad::default();
        let audio = [tone(2, 100), tone(20, 3000), tone(34, 100)].concat();
        assert!(vad.push(&audio).is_none());
        assert_eq!(vad.push(&tone(1, 100)).unwrap(), audio[..32 * FRAME]);
    }

    #[test]
    fn silent_dictation_times_out_without_a_transcript() {
        let mut vad = Vad::default();
        assert!(vad.push(&tone(399,0)).is_none());
        assert!(!vad.silent_start());
        assert!(vad.push(&tone(1,0)).is_none());
        assert!(vad.silent_start());
    }

    #[test]
    fn changing_noise_and_a_click_do_not_trigger() {
        let mut vad = Vad::default();
        for level in (0..800).step_by(5) {
            assert!(vad.push(&tone(1, level)).is_none());
        }
        assert!(vad.push(&tone(1, 8000)).is_none());
        assert!(vad.push(&tone(50, 0)).is_none());
    }
}
