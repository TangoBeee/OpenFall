//! The default microphone for live sessions and dictation (Windows and Linux;
//! the macOS menu bar app captures audio itself).
use crate::{
    voice::audio::{mono, pcm16_base64, To24k},
    voice::realtime::AudioSink,
    engine::session::Result,
};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{sync::mpsc, thread};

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
