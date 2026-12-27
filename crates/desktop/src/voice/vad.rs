//! One utterance of 16 kHz mono PCM, analyzed in 20 ms frames.
#![cfg(any(feature = "mic", test))]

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

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frames: usize, level: i16) -> Vec<i16> {
        (0..frames * FRAME).map(|i| if i % 40 < 20 { level } else { -level }).collect()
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
