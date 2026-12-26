// Compile the production audio path in isolation. No microphone or transport.
#[path = "../crates/desktop/src/audio.rs"]
mod audio;
#[allow(dead_code)]
#[path = "../crates/desktop/src/shot.rs"]
mod shot;

use std::{
    hint::black_box,
    io::{self, Read},
    time::Instant,
};

fn replay(samples: &[f32], rate: u32, channels: usize) -> (u128, u128, usize) {
    let mut converter = audio::To24k::new(rate);
    let mut resample = 0;
    let mut encode = 0;
    let mut frames = 0;
    for chunk in samples.chunks((rate as usize / 50).max(1) * channels) {
        let mono = audio::mono(chunk, channels);
        let start = Instant::now();
        let pcm = converter.push(black_box(&mono));
        resample += start.elapsed().as_nanos();
        let start = Instant::now();
        black_box(audio::pcm16_base64(&pcm));
        encode += start.elapsed().as_nanos();
        frames += pcm.len();
    }
    (resample, encode, frames)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let rate = args.next().unwrap().parse().unwrap();
    let channels = args.next().unwrap().parse().unwrap();
    let runs: usize = args.next().unwrap().parse().unwrap();
    let mut bytes = Vec::new();
    io::stdin().read_to_end(&mut bytes).unwrap();
    let samples: Vec<_> = bytes
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.)
        .collect();
    for _ in 0..runs {
        let (resample, encode, _) = replay(&samples, rate, channels);
        println!("{resample} {encode}");
    }
}

#[test]
fn stereo_with_partial_last_chunk() {
    assert_eq!(replay(&vec![0.; 2 * 1100], 48_000, 2).2, 550);
}
