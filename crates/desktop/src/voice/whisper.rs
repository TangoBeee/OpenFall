//! Local dictation. Only the WAV path and model path go to the local executable.

use crate::engine::session::Result;
#[cfg(all(feature = "mic", not(target_os = "android")))]
use std::{env, fs, io::Write, path::PathBuf, process::Command, sync::mpsc, time::{Duration, Instant}};

#[cfg(not(all(feature = "mic", not(target_os = "android"))))]
#[allow(dead_code)] // CLI and bar entry points are wired separately.
pub fn dictate() -> Result<String> {
    Err("This build has no microphone support. Enable the mic feature.".into())
}

/// Blocking, for the CLI or a worker thread in the bar.
#[cfg(all(feature = "mic", not(target_os = "android")))]
#[allow(dead_code)] // CLI and bar entry points are wired separately.
pub fn dictate() -> Result<String> {
    let cli = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| ["whisper-cli", "whisper-cpp"].map(|name| dir.join(format!("{name}{}", env::consts::EXE_SUFFIX))))
        .find(|path| path.is_file())
        .ok_or("Install whisper.cpp and put whisper-cli or whisper-cpp on PATH.")?;
    let model = env::var_os("OPENFALL_WHISPER_MODEL").map(PathBuf::from)
        .or_else(|| crate::providers::config_dir().map(|dir| dir.join("ggml-base.bin")))
        .filter(|path| path.is_file())
        .ok_or("Set OPENFALL_WHISPER_MODEL to a local whisper.cpp model or install ggml-base.bin in the config directory.")?;
    let samples = record()?;
    let wav = Wav::create(&samples)?;
    let output = Command::new(cli).arg("-m").arg(model).arg("-f").arg(&wav.0)
        .args(["-nt", "-np"]).output().map_err(|e| format!("Cannot start whisper.cpp: {e}"))?;
    if !output.status.success() {
        return Err("whisper.cpp failed. Check the installed model and CLI.".into());
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if text.is_empty() {
        return Err("No speech recognized.".into());
    }
    Ok(text)
}

#[cfg(all(feature = "mic", not(target_os = "android")))]
fn record() -> Result<Vec<i16>> {
    let (tx, rx) = mpsc::channel();
    #[cfg(not(target_os = "macos"))]
    let _stream = crate::voice::mic::capture(16_000, move |chunk| tx.send(chunk).is_ok())?;
    #[cfg(target_os = "macos")]
    let _stream = mac::capture(tx)?;
    let mut vad = super::vad::Vad::default();
    let deadline = Instant::now() + Duration::from_secs(60);
    while let Some(wait) = deadline.checked_duration_since(Instant::now()) {
        let chunk = rx.recv_timeout(wait.min(Duration::from_secs(3)))
            .map_err(|_| "No microphone audio. Check the input device and microphone permissions.")?;
        if let Some(samples) = vad.push(&chunk) {
            return Ok(samples);
        }
        if vad.silent_start() { return Err("No speech heard in eight seconds.".into()); }
    }
    Err("No complete utterance in 60 seconds. Speak and pause to finish.".into())
}

#[cfg(all(feature = "mic", not(target_os = "android")))]
struct Wav(PathBuf);

#[cfg(all(feature = "mic", not(target_os = "android")))]
impl Wav {
    fn create(samples: &[i16]) -> Result<Self> {
        let id = getrandom::u64().map_err(|_| "Cannot generate a temporary filename.")?;
        let path = env::temp_dir().join(format!("openfall-{id:016x}.wav"));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path).map_err(|e| format!("Cannot create temporary WAV: {e}"))?;
        let wav = Self(path);
        let len = (samples.len() * 2) as u32;
        let mut data = b"RIFF".to_vec();
        data.extend((36 + len).to_le_bytes());
        data.extend(b"WAVEfmt ");
        data.extend(16u32.to_le_bytes()); // format chunk size
        data.extend(1u16.to_le_bytes()); // PCM
        data.extend(1u16.to_le_bytes()); // mono
        data.extend(16_000u32.to_le_bytes());
        data.extend(32_000u32.to_le_bytes());
        data.extend(2u16.to_le_bytes()); // bytes per frame
        data.extend(16u16.to_le_bytes());
        data.extend(b"data");
        data.extend(len.to_le_bytes());
        data.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        let result = file.write_all(&data);
        drop(file);
        result.map_err(|e| format!("Cannot write temporary WAV: {e}"))?;
        Ok(wav)
    }
}

#[cfg(all(feature = "mic", not(target_os = "android")))]
impl Drop for Wav {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(all(test, feature = "mic", not(target_os = "android")))]
mod tests {
    use super::*;

    #[test]
    fn private_pcm_wav_is_removed_on_drop() {
        let wav = Wav::create(&[1, -2]).unwrap();
        let path = wav.0.clone();
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[..12], b"RIFF(\0\0\0WAVE");
        assert_eq!(&bytes[20..28], &[1, 0, 1, 0, 128, 62, 0, 0]);
        assert_eq!(&bytes[32..], b"\x02\0\x10\0data\x04\0\0\0\x01\0\xfe\xff");
        drop(wav);
        assert!(!path.exists());
    }
}

// The CLI has no menu bar audio stream. Request mono PCM directly from Core Audio.
#[cfg(all(target_os = "macos", feature = "mic"))]
mod mac {
    use super::*;
    use std::{ffi::c_void, ptr};

    type Queue = *mut c_void;
    type Sender = mpsc::Sender<Vec<i16>>;

    #[repr(C)]
    struct Format {
        rate: f64,
        format: u32,
        flags: u32,
        packet_bytes: u32,
        packet_frames: u32,
        frame_bytes: u32,
        channels: u32,
        bits: u32,
        reserved: u32,
    }

    // Only the leading fields of AudioQueueBuffer are accessed.
    #[repr(C)]
    struct Buffer {
        capacity: u32,
        data: *const i16,
        bytes: u32,
    }

    type Callback = unsafe extern "C" fn(*mut c_void, Queue, *mut Buffer, *const c_void, u32, *const c_void);

    #[link(name = "AudioToolbox", kind = "framework")]
    extern "C" {
        fn AudioQueueNewInput(format: *const Format, callback: Callback, user: *mut c_void, run_loop: *const c_void,
            mode: *const c_void, flags: u32, queue: *mut Queue) -> i32;
        fn AudioQueueAllocateBuffer(queue: Queue, size: u32, buffer: *mut *mut Buffer) -> i32;
        fn AudioQueueEnqueueBuffer(queue: Queue, buffer: *mut Buffer, count: u32, packets: *const c_void) -> i32;
        fn AudioQueueStart(queue: Queue, time: *const c_void) -> i32;
        fn AudioQueueDispose(queue: Queue, immediate: u8) -> i32;
    }

    unsafe extern "C" fn input(user: *mut c_void, queue: Queue, buffer: *mut Buffer, _: *const c_void, _: u32, _: *const c_void) {
        let b = &*buffer;
        if b.bytes > 0 && b.bytes <= b.capacity {
            let samples = std::slice::from_raw_parts(b.data, b.bytes as usize / 2);
            let _ = (*(user as *const Sender)).send(samples.to_vec());
        }
        AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null());
    }

    pub struct Stream(Queue, *mut Sender);
    impl Drop for Stream {
        fn drop(&mut self) {
            // Synchronous disposal ends callbacks before freeing their context.
            unsafe {
                if AudioQueueDispose(self.0, 1) == 0 {
                    drop(Box::from_raw(self.1));
                }
            }
        }
    }

    pub fn capture(tx: Sender) -> Result<Stream> {
        let format = Format {
            rate: 16_000., format: u32::from_be_bytes(*b"lpcm"), flags: 4 | 8, // signed, packed
            packet_bytes: 2, packet_frames: 1, frame_bytes: 2, channels: 1, bits: 16, reserved: 0,
        };
        let mut queue = ptr::null_mut();
        let user = Box::into_raw(Box::new(tx));
        unsafe {
            if AudioQueueNewInput(&format, input, user.cast(), ptr::null(), ptr::null(), 0, &mut queue) != 0 {
                drop(Box::from_raw(user));
                return Err("Cannot open the default microphone.".into());
            }
            let stream = Stream(queue, user);
            for _ in 0..3 {
                let mut buffer = ptr::null_mut();
                if AudioQueueAllocateBuffer(queue, 1280, &mut buffer) != 0 ||
                    AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null()) != 0 {
                    return Err("Cannot prepare microphone buffers.".into());
                }
            }
            if AudioQueueStart(queue, ptr::null()) != 0 {
                return Err("Cannot start the microphone. Check microphone permissions.".into());
            }
            Ok(stream)
        }
    }
}
