//! Microphone audio for live voice: any rate and channel count in, 24 kHz
//! mono 16-bit PCM out, the format the realtime session takes. On macOS the
//! menu bar app captures and converts audio itself.
#![cfg_attr(any(target_os = "macos", not(feature = "mic")), allow(dead_code))]

/// Linear resampler for live voice and dictation. Keeps its position across chunks, so audio
/// can arrive in any chunk size without clicks at the seams.
pub struct To24k {
    step: f64,
    pos: f64,
    last: f32,
}
impl To24k {
    pub fn new(rate: u32) -> Self {
        Self::with_rate(rate, 24_000)
    }
    pub fn with_rate(rate: u32, output: u32) -> Self {
        Self { step: rate.max(1) as f64 / output as f64, pos: 0., last: 0. }
    }
    /// Mono samples in [-1, 1] → 16-bit samples at the selected rate.
    pub fn push(&mut self, mono: &[f32]) -> Vec<i16> {
        let mut out = Vec::with_capacity((mono.len() as f64 / self.step) as usize + 1);
        // Position is measured from the sample before this chunk (`last`).
        while self.pos < mono.len() as f64 {
            let i = self.pos.floor() as usize;
            let frac = (self.pos - i as f64) as f32;
            let a = if i == 0 { self.last } else { mono[i - 1] };
            let b = mono[i];
            let v = (a + (b - a) * frac).clamp(-1., 1.);
            out.push((v * i16::MAX as f32) as i16);
            self.pos += self.step;
        }
        self.pos -= mono.len() as f64;
        if let Some(l) = mono.last() {
            self.last = *l;
        }
        out
    }
}

/// Average interleaved channels into mono.
pub fn mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    let c = channels.max(1);
    interleaved.chunks(c).map(|f| f.iter().sum::<f32>() / f.len() as f32).collect()
}

/// Base64 of little-endian 16-bit samples.
pub fn pcm16_base64(samples: &[i16]) -> String {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    crate::capture::shot::base64(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictation_has_the_same_duration_in_mono_and_stereo() {
        for rate in [44100, 48000, 96000] {
            for channels in [1, 2] {
                let mut r = To24k::with_rate(rate, 16000);
                let input = vec![0.5; rate as usize * channels];
                let out: Vec<_> = input.chunks(127 * channels).flat_map(|c| r.push(&mono(c, channels))).collect();
                assert!(out.len().abs_diff(16000) <= 1);
                assert!(out[1..].iter().all(|&v| v == 16383));
            }
        }
    }

    #[test]
    fn resamples_any_rate_to_24k_across_chunks() {
        for rate in [16_000u32, 24_000, 44_100, 48_000] {
            let mut r = To24k::new(rate);
            let tone: Vec<f32> = (0..rate).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
            let mut n = 0;
            for chunk in tone.chunks(441) {
                n += r.push(chunk).len();
            }
            assert!((n as i64 - 24_000).abs() <= 2, "{rate} Hz gave {n} samples for one second");
        }
        // 24 kHz passes through unchanged (after the one-sample delay).
        let mut r = To24k::new(24_000);
        assert_eq!(r.push(&[0., 0.5, -0.5]), vec![0, 0, 16383]);
    }

    #[test]
    fn dictation_resampling_is_independent_of_chunk_size() {
        let samples: Vec<_> = (0..44_100).map(|n| (n as f32 * 0.01).sin()).collect();
        let mut resampler = To24k::with_rate(44_100, 16_000);
        let out: Vec<_> = samples.chunks(127).flat_map(|chunk| resampler.push(chunk)).collect();
        assert!(out.len().abs_diff(16_000) <= 1);
        let whole = To24k::with_rate(44_100, 16_000).push(&samples);
        assert!(out.iter().zip(whole).all(|(a, b)| a.abs_diff(b) <= 1));
    }

    #[test]
    fn mono_and_encoding() {
        assert_eq!(mono(&[1., 0., 0.5, 0.5], 2), vec![0.5, 0.5]);
        assert_eq!(pcm16_base64(&[1, -1]), "AQD//w==");
    }
}
