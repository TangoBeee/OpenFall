//! End-of-turn detector (Smart Turn v3.2) for Windows and Linux.
//! Matches `native/macos/Turn.swift` and Hugging Face `WhisperFeatureExtractor(chunk_length=8)`
//! with `do_normalize=True`.

use rten::{Model, NodeId};
use rten_tensor::{NdTensor, Tensor, prelude::*};
use std::f64::consts::PI;
use std::sync::OnceLock;

pub(crate) const WINDOW: usize = 128_000; // 8 s at 16 kHz
pub(crate) const MIN_SAMPLES: usize = 8_000; // 0.5 s at 16 kHz
const N_FFT: usize = 400;
const HOP: usize = 160;
const N_FREQ: usize = N_FFT / 2 + 1;
pub(crate) const N_MELS: usize = 80;
pub(crate) const N_FRAMES: usize = 800;

#[cfg(all(feature = "mic", any(windows, target_os = "linux")))]
static MODEL_BYTES: &[u8] = include_bytes!("../../models/turn.onnx");

/// Smart Turn v3.2 classifier over the last 8 seconds of 16 kHz mono audio.
pub(crate) struct Turn {
    model: Model,
    input_id: NodeId,
    output_id: NodeId,
}

impl Turn {
    /// Cap rten's internal thread pool to at most 2 threads so a weak machine stays responsive.
    fn cap_threads() {
        static INIT: OnceLock<()> = OnceLock::new();
        INIT.get_or_init(|| {
            if std::env::var_os("RTEN_NUM_THREADS").is_none() {
                std::env::set_var("RTEN_NUM_THREADS", "2");
            }
        });
    }

    /// Load the bundled ONNX model.
    #[cfg(all(feature = "mic", any(windows, target_os = "linux")))]
    pub(crate) fn load() -> Result<Self, String> {
        Self::cap_threads();
        let model = Model::load_static_slice(MODEL_BYTES).map_err(|e| e.to_string())?;
        Self::from_model(model)
    }

    /// On macOS, `turn.rs` is compiled for tests only; read the model from the repo without
    /// embedding it in the binary.
    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn load() -> Result<Self, String> {
        Self::cap_threads();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("models/turn.onnx");
        let model = Model::load_file(&path).map_err(|e| e.to_string())?;
        Self::from_model(model)
    }

    fn from_model(model: Model) -> Result<Self, String> {
        let input_id = *model.input_ids().first().ok_or("turn model has no inputs")?;
        let output_id = *model.output_ids().first().ok_or("turn model has no outputs")?;
        Ok(Self { model, input_id, output_id })
    }

    /// Probability from 0 (more is coming) to 1 (finished), or `None` when the audio is too short.
    pub(crate) fn finished(&self, samples: &[f32]) -> Option<f64> {
        let features = mel_features(samples)?;
        self.predict(features)
    }

    /// Same as `finished`, taking 16 kHz mono `i16` PCM directly.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn finished_i16(&self, samples: &[i16]) -> Option<f64> {
        if samples.len() < MIN_SAMPLES {
            return None;
        }
        let tail = &samples[samples.len().saturating_sub(WINDOW)..];
        let float: Vec<f32> = tail.iter().map(|&s| s as f32 / 32768.0).collect();
        self.finished(&float)
    }

    pub(crate) fn predict(&self, features: Vec<f32>) -> Option<f64> {
        let input = NdTensor::from_data([1usize, N_MELS, N_FRAMES], features);
        let outputs = self
            .model
            .run(vec![(self.input_id, input.into())], &[self.output_id], None)
            .ok()?;
        let out: Tensor<f32> = outputs.into_iter().next()?.try_into().ok()?;
        out.item().map(|&v| v as f64)
    }
}

struct MelTables {
    hann: [f32; N_FFT],
    // 20x20 Cooley-Tukey DFT tables for N_FFT = 400.
    c20: [[f32; 20]; 20],
    s20: [[f32; 20]; 20],
    tw_re: [[f32; 20]; 20],
    tw_im: [[f32; 20]; 20],
    // Sparse Slaney mel filterbank: (start_bin, weights) for each of the 80 mel bands.
    filters: Vec<(usize, Vec<f32>)>,
}

fn tables() -> &'static MelTables {
    static TABLES: OnceLock<MelTables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut hann = [0.0f32; N_FFT];
        for (n, w) in hann.iter_mut().enumerate() {
            *w = (0.5 * (1.0 - (2.0 * PI * n as f64 / N_FFT as f64).cos())) as f32;
        }
        let mut c20 = [[0.0f32; 20]; 20];
        let mut s20 = [[0.0f32; 20]; 20];
        let mut tw_re = [[0.0f32; 20]; 20];
        let mut tw_im = [[0.0f32; 20]; 20];
        for k in 0..20 {
            for n in 0..20 {
                let a20 = -2.0 * PI * (k * n) as f64 / 20.0;
                c20[k][n] = a20.cos() as f32;
                s20[k][n] = a20.sin() as f32;
                let a400 = -2.0 * PI * (k * n) as f64 / N_FFT as f64;
                tw_re[k][n] = a400.cos() as f32;
                tw_im[k][n] = a400.sin() as f32;
            }
        }
        let filters = slaney_mel_filters();
        MelTables { hann, c20, s20, tw_re, tw_im, filters }
    })
}

fn hz_to_mel_slaney(hz: f64) -> f64 {
    const MIN_LOG_HZ: f64 = 1000.0;
    const MIN_LOG_MEL: f64 = 15.0;
    if hz < MIN_LOG_HZ {
        3.0 * hz / 200.0
    } else {
        let logstep = 6.4_f64.ln() / 27.0;
        MIN_LOG_MEL + (hz / MIN_LOG_HZ).ln() / logstep
    }
}

fn mel_to_hz_slaney(mel: f64) -> f64 {
    const MIN_LOG_HZ: f64 = 1000.0;
    const MIN_LOG_MEL: f64 = 15.0;
    if mel < MIN_LOG_MEL {
        200.0 * mel / 3.0
    } else {
        let logstep = 6.4_f64.ln() / 27.0;
        MIN_LOG_HZ * ((mel - MIN_LOG_MEL) * logstep).exp()
    }
}

/// 80 Slaney-scale, Slaney-normalized triangular mel filters over 0..=8000 Hz (201 FFT bins).
fn slaney_mel_filters() -> Vec<(usize, Vec<f32>)> {
    let mel_min = hz_to_mel_slaney(0.0);
    let mel_max = hz_to_mel_slaney(8000.0);
    let mut freqs = [0.0f64; N_MELS + 2];
    for (i, f) in freqs.iter_mut().enumerate() {
        let m = mel_min + (mel_max - mel_min) * (i as f64) / ((N_MELS + 1) as f64);
        *f = mel_to_hz_slaney(m);
    }
    let mut filters = Vec::with_capacity(N_MELS);
    for m in 0..N_MELS {
        let (f_left, f_center, f_right) = (freqs[m], freqs[m + 1], freqs[m + 2]);
        let enorm = 2.0 / (f_right - f_left);
        let mut start = N_FREQ;
        let mut weights = Vec::new();
        for k in 0..N_FREQ {
            let hz = k as f64 * (8000.0 / (N_FREQ - 1) as f64);
            let down = (hz - f_left) / (f_center - f_left);
            let up = (f_right - hz) / (f_right - f_center);
            let w = down.min(up).max(0.0) * enorm;
            if w > 0.0 {
                if start == N_FREQ {
                    start = k;
                }
                weights.push(w as f32);
            } else if start != N_FREQ {
                break;
            }
        }
        filters.push((if start == N_FREQ { 0 } else { start }, weights));
    }
    filters
}

/// Power spectrum of one 400-sample frame using a 20x20 Cooley-Tukey real DFT.
fn frame_power(frame: &[f32], t: &MelTables, power: &mut [f32; N_FREQ]) {
    let mut w = [0.0f32; N_FFT];
    for i in 0..N_FFT {
        w[i] = frame[i] * t.hann[i];
    }
    // Stage 1: 20 real-to-complex 20-point DFTs across n1, then multiply by W_400^(k1 * n2).
    // Real input gives conjugate symmetry G[20 - k1] = conj(G[k1]), so only k1 = 0..=10 are summed.
    let mut mid_re = [[0.0f32; 20]; 20];
    let mut mid_im = [[0.0f32; 20]; 20];
    for n2 in 0..20 {
        let mut col = [0.0f32; 20];
        for n1 in 0..20 {
            col[n1] = w[20 * n1 + n2];
        }
        for k1 in 0..=10 {
            let mut re = 0.0f32;
            let mut im = 0.0f32;
            let c = &t.c20[k1];
            let s = &t.s20[k1];
            for n1 in 0..20 {
                let v = col[n1];
                re += v * c[n1];
                im += v * s[n1];
            }
            let wr = t.tw_re[k1][n2];
            let wi = t.tw_im[k1][n2];
            mid_re[k1][n2] = re * wr - im * wi;
            mid_im[k1][n2] = re * wi + im * wr;
            if k1 > 0 && k1 < 10 {
                let k_conj = 20 - k1;
                let wr2 = t.tw_re[k_conj][n2];
                let wi2 = t.tw_im[k_conj][n2];
                // conj(re + i*im) * (wr2 + i*wi2)
                mid_re[k_conj][n2] = re * wr2 + im * wi2;
                mid_im[k_conj][n2] = re * wi2 - im * wr2;
            }
        }
    }
    // Stage 2: 20-point complex DFT across n2 for k = k1 + 20 * k2 <= 200.
    for k2 in 0..=10 {
        let c = &t.c20[k2];
        let s = &t.s20[k2];
        let k1_limit = if k2 == 10 { 1 } else { 20 };
        for k1 in 0..k1_limit {
            let mr = &mid_re[k1];
            let mi = &mid_im[k1];
            let mut re = 0.0f32;
            let mut im = 0.0f32;
            for n2 in 0..20 {
                let a = mr[n2];
                let b = mi[n2];
                re += a * c[n2] - b * s[n2];
                im += a * s[n2] + b * c[n2];
            }
            power[k1 + 20 * k2] = re * re + im * im;
        }
    }
}

/// Extract `[80, 800]` Whisper log-mel features matching Smart Turn v3.2:
/// left zero-pad to 8 s, zero-mean/unit-variance normalize over the full 8 s window,
/// reflect-pad by 200 on each side, 400-point STFT (hop 160, periodic Hann, drop last frame),
/// 80 Slaney mel bands, log10 clamp, max-8 dynamic range clamp, `(x + 4) / 4`.
pub(crate) fn mel_features(samples: &[f32]) -> Option<Vec<f32>> {
    if samples.len() < MIN_SAMPLES {
        return None;
    }
    let tail = &samples[samples.len().saturating_sub(WINDOW)..];
    let pad_front = WINDOW - tail.len();

    // Pad with zeros in front first, then normalize over all 128,000 samples (matching Smart Turn's
    // truncate_audio_to_last_n_seconds -> WhisperFeatureExtractor(do_normalize=True) and Mac model.mil).
    let mut padded = vec![0.0f32; WINDOW + N_FFT];
    let half = N_FFT / 2;
    let body = &mut padded[half..half + WINDOW];
    body[pad_front..].copy_from_slice(tail);

    let mean = body.iter().map(|&x| x as f64).sum::<f64>() / WINDOW as f64;
    let var = body
        .iter()
        .map(|&x| {
            let d = x as f64 - mean;
            d * d
        })
        .sum::<f64>()
        / WINDOW as f64;
    let inv_std = (1.0 / (var + 1e-7).sqrt()) as f32;
    let mean_f = mean as f32;
    for x in body.iter_mut() {
        *x = (*x - mean_f) * inv_std;
    }

    // Center STFT with reflect padding of N_FFT / 2 = 200 samples on both ends.
    for i in 0..half {
        padded[i] = padded[half + (half - i)];
        padded[half + WINDOW + i] = padded[half + WINDOW - 2 - i];
    }

    let t = tables();
    let mut out = vec![0.0f32; N_MELS * N_FRAMES];
    let mut power = [0.0f32; N_FREQ];
    let mut peak = f32::NEG_INFINITY;

    for frame_idx in 0..N_FRAMES {
        let start = frame_idx * HOP;
        frame_power(&padded[start..start + N_FFT], t, &mut power);
        for (m, (k0, weights)) in t.filters.iter().enumerate() {
            let mut sum = 0.0f32;
            for (i, &w) in weights.iter().enumerate() {
                sum += power[*k0 + i] * w;
            }
            let log_mel = sum.max(1e-10).log10();
            if log_mel > peak {
                peak = log_mel;
            }
            out[m * N_FRAMES + frame_idx] = log_mel;
        }
    }

    let floor = peak - 8.0;
    for v in &mut out {
        *v = (v.max(floor) + 4.0) * 0.25;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_audio_returns_none() {
        assert!(mel_features(&[]).is_none());
        assert!(mel_features(&vec![0.1; MIN_SAMPLES - 1]).is_none());
        let turn = Turn::load().unwrap();
        assert!(turn.finished(&vec![0.0; MIN_SAMPLES - 1]).is_none());
    }

    #[test]
    fn dft_matches_reference_formula() {
        let t = tables();
        let frame: Vec<f32> = (0..N_FFT)
            .map(|n| (n as f32 * 0.13).sin() + 0.5 * (n as f32 * 0.47).cos())
            .collect();
        let mut fast = [0.0f32; N_FREQ];
        frame_power(&frame, t, &mut fast);
        for k in 0..N_FREQ {
            let mut re = 0.0f64;
            let mut im = 0.0f64;
            for n in 0..N_FFT {
                let w = 0.5 * (1.0 - (2.0 * PI * n as f64 / N_FFT as f64).cos());
                let x = frame[n] as f64 * w;
                let angle = -2.0 * PI * (k * n) as f64 / N_FFT as f64;
                re += x * angle.cos();
                im += x * angle.sin();
            }
            let expected = (re * re + im * im) as f32;
            assert!(
                (fast[k] - expected).abs() <= expected.abs() * 1e-4 + 1e-3,
                "bin {k}: fast={} expected={expected}",
                fast[k]
            );
        }
    }

    #[test]
    fn pure_1khz_tone_peaks_in_expected_mel_band() {
        // 1 s of 1 kHz sine wave at 16 kHz.
        let tone: Vec<f32> = (0..16_000)
            .map(|n| (2.0 * PI * 1000.0 * n as f64 / 16_000.0).sin() as f32)
            .collect();
        let mel = mel_features(&tone).unwrap();
        // Check a frame squarely inside the active tone (near the end of the 800 frames).
        let frame = 750;
        let (peak_band, _) = (0..N_MELS)
            .map(|m| (m, mel[m * N_FRAMES + frame]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        // Slaney mel scale: 1000 Hz = 15.0 mel -> band 26 (center ~1005.6 Hz).
        assert_eq!(peak_band, 26, "1 kHz tone peaked in mel band {peak_band}");
    }

    #[test]
    fn model_scores_silence_noise_and_tone_in_unit_interval() {
        let t_load = std::time::Instant::now();
        let turn = Turn::load().unwrap();
        let load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
        let silence = vec![0.0f32; 16_000];
        let mut seed = 0x1234_5678u32;
        let noise: Vec<f32> = (0..16_000)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((seed >> 8) as f32 / (1u32 << 24) as f32) * 0.2 - 0.1
            })
            .collect();
        let tone: Vec<f32> = (0..16_000)
            .map(|n| 0.3 * (2.0 * PI * 300.0 * n as f64 / 16_000.0).sin() as f32)
            .collect();

        for (name, audio) in [("silence", &silence), ("noise", &noise), ("tone", &tone)] {
            let t0 = std::time::Instant::now();
            let features = mel_features(audio).expect(name);
            let mel_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let t1 = std::time::Instant::now();
            let p = turn.predict(features).expect(name);
            let model_ms = t1.elapsed().as_secs_f64() * 1000.0;
            println!("{name}: p={p:.4} load={load_ms:.1}ms mel={mel_ms:.1}ms model={model_ms:.1}ms");
            assert!(
                (0.0..=1.0).contains(&p) && p.is_finite(),
                "{name} probability out of range: {p}"
            );
        }
    }

    fn read_wav_16k_mono(path: &std::path::Path) -> Result<Vec<f32>, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err(format!("{}: not a WAV file", path.display()));
        }
        let mut off = 12;
        let mut fmt: Option<(u16, u16, u32, u16)> = None;
        let mut data: Option<&[u8]> = None;
        while off + 8 <= bytes.len() {
            let id = &bytes[off..off + 4];
            let len = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap()) as usize;
            let end = (off + 8 + len).min(bytes.len());
            let chunk = &bytes[off + 8..end];
            if id == b"fmt " && chunk.len() >= 16 {
                let tag = u16::from_le_bytes([chunk[0], chunk[1]]);
                let ch = u16::from_le_bytes([chunk[2], chunk[3]]);
                let sr = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
                let bits = u16::from_le_bytes([chunk[14], chunk[15]]);
                fmt = Some((tag, ch, sr, bits));
            } else if id == b"data" {
                data = Some(chunk);
            }
            off = end + (len & 1);
        }
        let (tag, ch, sr, bits) = fmt.ok_or("missing fmt chunk")?;
        if sr != 16_000 || ch == 0 {
            return Err(format!("{}: expected 16 kHz WAV, got {sr} Hz {ch} ch", path.display()));
        }
        let raw = data.ok_or("missing data chunk")?;
        let ch = ch as usize;
        let samples = match (tag, bits) {
            (1, 16) => raw
                .chunks_exact(2 * ch)
                .map(|frame| {
                    let sum: f32 = frame
                        .chunks_exact(2)
                        .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
                        .sum();
                    sum / ch as f32
                })
                .collect(),
            (3, 32) => raw
                .chunks_exact(4 * ch)
                .map(|frame| {
                    let sum: f32 = frame
                        .chunks_exact(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                        .sum();
                    sum / ch as f32
                })
                .collect(),
            _ => return Err(format!("{}: unsupported WAV format tag={tag} bits={bits}", path.display())),
        };
        Ok(samples)
    }

    #[test]
    #[ignore]
    fn check_turn_wavs() {
        let paths = std::env::var("TURN_WAVS").expect("set TURN_WAVS to :-separated 16 kHz WAV paths");
        let turn = Turn::load().expect("load turn.onnx");
        for path_str in paths.split(':').filter(|s| !s.is_empty()) {
            let path = std::path::Path::new(path_str);
            let samples = read_wav_16k_mono(path).expect("read wav");
            let t0 = std::time::Instant::now();
            let features = mel_features(&samples);
            let mel_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let t1 = std::time::Instant::now();
            let prob = features.and_then(|f| turn.predict(f));
            let model_ms = t1.elapsed().as_secs_f64() * 1000.0;
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or(path_str);
            println!(
                "{:.2} {:.1} ms (mel {:.1} ms, model {:.1} ms) {}",
                prob.unwrap_or(-1.0),
                mel_ms + model_ms,
                mel_ms,
                model_ms,
                name
            );
        }
    }
}
