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
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            device.build_input_stream(&config.into(), move |d: &[f32], _: &_| drop(tx.send(d.to_vec())), fail, None)
        }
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
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rx, To24k::with_rate(rate, 16_000), channels, name, err_flag))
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

/// Convert to mono PCM at the requested sample rate until the receiver stops.
pub fn capture(output: u32, mut send: impl FnMut(Vec<i16>) -> bool + Send + 'static) -> Result<cpal::Stream> {
    let device = cpal::default_host().default_input_device().ok_or("No microphone found. Plug one in or allow microphone access, then try again.")?;
    let config = device.default_input_config().map_err(|e| format!("The microphone is unavailable: {e}"))?;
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
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            device.build_input_stream(&config.into(), move |d: &[f32], _: &_| drop(tx.send(d.to_vec())), fail, None)
        }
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
        other => return Err(format!("The microphone uses an unsupported sample format ({other:?}).")),
    }
    .map_err(|e| format!("Could not open the microphone: {e}"))?;
    stream.play().map_err(|e| format!("Could not start the microphone: {e}"))?;
    Ok(stream)
}
