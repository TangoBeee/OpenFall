//! The default microphone for live sessions and dictation (Windows and Linux;
//! the macOS menu bar app captures audio itself).
use crate::{
    voice::audio::{mono, pcm16_base64, To24k},
    voice::realtime::AudioSink,
    engine::session::Result,
};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

/// Self-healing continuous 16 kHz mono microphone capture for Windows and Linux.
/// Runs off the bar's main thread and automatically recovers from unplugs, driver stalls,
/// or default input device switches.
pub struct ContinuousMic {
    stop: Arc<AtomicBool>,
}

impl ContinuousMic {
    pub fn start(
        mut on_pcm: impl FnMut(Vec<i16>) -> bool + Send + 'static,
        mut on_trouble: impl FnMut(Option<&'static str>) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let run_stop = Arc::clone(&stop);
        thread::spawn(move || {
            let born = Instant::now();
            let now = || born.elapsed().as_secs_f64();
            let mut wd = super::ear::Watchdog::new(now());
            let mut active: Option<(cpal::Stream, mpsc::Receiver<Vec<f32>>, To24k, usize, Arc<AtomicBool>)> = None;

            // Asking the system for its microphone is not free: once a second is enough.
            let (mut default_name, mut looked) = (None::<String>, f64::NEG_INFINITY);
            while !run_stop.load(Ordering::Relaxed) {
                let t = now();
                if let Some((_, ref rx, ref mut resampler, channels, ref err_flag)) = active {
                    if err_flag.load(Ordering::Relaxed) {
                        wd.on_stream_error();
                    }
                    while let Ok(raw) = rx.try_recv() {
                        let has_signal = raw.iter().any(|&s| s.abs() > 1e-6);
                        wd.on_audio(now(), has_signal);
                        let pcm = resampler.push(&mono(&raw, channels));
                        if !pcm.is_empty() && !on_pcm(pcm) {
                            run_stop.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                }
                if run_stop.load(Ordering::Relaxed) {
                    break;
                }
                if t - looked >= 1.0 {
                    looked = t;
                    default_name = cpal::default_host().default_input_device().and_then(|d| d.name().ok());
                }
                let step = wd.tick(t, default_name.as_deref());
                if let Some(trouble) = step.trouble_changed {
                    on_trouble(trouble);
                }
                if step.reopen {
                    active = None;
                    match open_16k_stream() {
                        Ok(opened) => {
                            wd.on_open(now(), opened.4);
                            active = Some((opened.0, opened.1, opened.2, opened.3, opened.5));
                        }
                        Err(e) if is_denied(&e) => wd.on_open_denied(now()),
                        Err(_) => wd.on_open_failed(now()),
                    }
                }
                thread::sleep(Duration::from_millis(step.poll_ms.min(50)));
            }
        });
        Self { stop }
    }
}

impl Drop for ContinuousMic {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn open_16k_stream() -> Result<(cpal::Stream, mpsc::Receiver<Vec<f32>>, To24k, usize, Option<String>, Arc<AtomicBool>)> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or("No microphone found.")?;
    let name = device.name().ok();
    let config = device.default_input_config().map_err(|e| e.to_string())?;
    let channels = config.channels() as usize;
    let rate = config.sample_rate().0;
    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    let err_flag = Arc::new(AtomicBool::new(false));
    let fail_flag = Arc::clone(&err_flag);
    let fail = move |_e: cpal::StreamError| {
        fail_flag.store(true, Ordering::Relaxed);
    };
    let stream = input(&device, config, tx, fail)?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rx, To24k::with_rate(rate, 16_000), channels, name, err_flag))
}

fn input(device: &cpal::Device, config: cpal::SupportedStreamConfig, tx: mpsc::Sender<Vec<f32>>,
         fail: impl FnMut(cpal::StreamError) + Send + 'static) -> Result<cpal::Stream> {
    match config.sample_format() {
        cpal::SampleFormat::F32 => {
            device.build_input_stream(&config.into(), move |d: &[f32], _: &_| drop(tx.send(d.to_vec())), fail, None)
        }
        cpal::SampleFormat::I24 => device.build_input_stream(
            &config.into(),
            move |d: &[cpal::I24], _: &_| drop(tx.send(d.iter().map(|s| cpal::Sample::to_sample::<f32>(*s)).collect())),
            fail, None,
        ),
        cpal::SampleFormat::I32 => device.build_input_stream(
            &config.into(),
            move |d: &[i32], _: &_| drop(tx.send(d.iter().map(|s| cpal::Sample::to_sample::<f32>(*s)).collect())),
            fail, None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &config.into(),
            move |d: &[i16], _: &_| drop(tx.send(d.iter().map(|s| *s as f32 / 32768.).collect())),
            fail,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_input_stream(
            &config.into(),
            move |d: &[u16], _: &_| drop(tx.send(d.iter().map(|s| (*s as f32 - 32768.) / 32768.).collect())),
            fail,
            None,
        ),
        other => return Err(format!("Unsupported sample format ({other:?}).")),
    }
    .map_err(|e| e.to_string())
}

/// Start capturing. Audio flows until the returned stream is dropped.
pub fn start(sink: AudioSink) -> Result<cpal::Stream> {
    let mut pending = vec![];
    capture(24_000, move |samples| {
        pending.extend(samples);
        if pending.len() >= 960 {
            if sink.append(&pcm16_base64(&pending)).is_err() {
                return false;
            }
            pending.clear();
        }
        true
    })
}

/// Whether an audio backend error indicates OS microphone permission denial.
fn is_denied(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    low.contains("access denied") || low.contains("-2147024891") || low.contains("access is denied") || low.contains("e_accessdenied") || low.contains("0x80070005") || low.contains("permission denied")
}

fn plain_mic_error(err: &str) -> String {
    if is_denied(err) {
        if cfg!(windows) {
            "Microphone access is off. Allow desktop apps in Settings → Privacy & security → Microphone, then try again.".into()
        } else {
            "Microphone access is off. Allow Openfall in your system settings, then try again.".into()
        }
    } else {
        "Could not open the microphone. Check your microphone settings and try again.".into()
    }
}

/// Convert to mono PCM at the requested sample rate until the receiver stops.
pub fn capture(output: u32, mut send: impl FnMut(Vec<i16>) -> bool + Send + 'static) -> Result<cpal::Stream> {
    let device = cpal::default_host().default_input_device().ok_or("No microphone found. Plug one in or allow microphone access, then try again.")?;
    let config = device.default_input_config().map_err(|e| plain_mic_error(&e.to_string()))?;
    let channels = config.channels() as usize;
    let rate = config.sample_rate().0;
    // The audio callback only hands samples over; conversion and sending run elsewhere.
    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    thread::spawn(move || {
        let mut resample = if output == 24_000 { To24k::new(rate) } else { To24k::with_rate(rate, output) };
        for chunk in rx {
            if !send(resample.push(&mono(&chunk, channels))) {
                break;
            }
        }
    });
    let fail = |e: cpal::StreamError| eprintln!("Microphone: {e}");
    let stream = input(&device, config, tx, fail).map_err(|e| plain_mic_error(&e))?;
    stream.play().map_err(|e| plain_mic_error(&e.to_string()))?;
    Ok(stream)
}

#[test]
fn denied_microphone_error_is_plain() {
    assert!(is_denied("A backend-specific error has occurred: Access is denied. (0x80070005)"));
    assert!(is_denied("Permission denied"));
    assert!(!is_denied("Device disconnected"));
    let denied = plain_mic_error("0x80070005");
    assert!(denied.contains("Microphone access is off") && !denied.contains("0x80070005"));
    let other = plain_mic_error("AUDCLNT_E_DEVICE_INVALIDATED");
    assert!(other.contains("Could not open the microphone") && !other.contains("AUDCLNT"));
}
