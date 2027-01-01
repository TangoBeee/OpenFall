#![cfg_attr(target_os = "macos", allow(dead_code))]
//! Local speech recognition via whisper.cpp (MIT) and Silero VAD (MIT).
//! PCM goes over stdin or a loopback connection.
mod release;
#[cfg(any(windows, target_os="linux", test))]
pub(crate) mod server;

use crate::engine::session::Result;
use std::{
    env,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
#[cfg(all(feature = "mic", not(target_os = "android")))]
use std::{sync::mpsc, time::{Duration, Instant}};

pub const MODEL_NAME: &str = "ggml-base.bin";
pub const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin";
pub const MODEL_SHA256: &str = "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe";
pub const MODEL_SIZE_LABEL: &str = "about 160 MB in all";
pub const SILERO_NAME: &str = "ggml-silero-v5.1.2.bin";

/// Cached flag: set to false if the installed `whisper-cli` rejects `--vad`.
static CLI_SUPPORTS_VAD: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelStatus {
    Ready,
    NeedsConsent,
    MissingCli,
}

pub fn find_cli() -> Option<PathBuf> {
    if let Some(cli) = crate::providers::config_dir().and_then(|dir| release::installed(&dir)) { return Some(cli); }
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| ["whisper-cli", "whisper-cpp"].map(|name| dir.join(format!("{name}{}", env::consts::EXE_SUFFIX))))
        .find(|path| path.is_file())
}

pub fn find_model() -> Option<PathBuf> {
    env::var_os("OPENFALL_WHISPER_MODEL")
        .map(PathBuf::from)
        .or_else(|| crate::providers::config_dir().map(|dir| dir.join(MODEL_NAME)))
        .filter(|path| path.is_file())
}

pub fn find_silero_model() -> Option<PathBuf> {
    if let Some(p) = env::var_os("OPENFALL_SILERO_MODEL").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    if let Some(p) = crate::providers::config_dir().map(|dir| dir.join(SILERO_NAME)).filter(|p| p.is_file()) {
        return Some(p);
    }
    find_cli()
        .and_then(|cli| cli.parent().map(|d| d.join("models").join(SILERO_NAME)))
        .filter(|p| p.is_file())
}

pub fn model_status() -> ModelStatus {
    if find_cli().is_none() {
        if release::available() { ModelStatus::NeedsConsent } else { ModelStatus::MissingCli }
    } else if find_model().is_some() {
        ModelStatus::Ready
    } else {
        ModelStatus::NeedsConsent
    }
}

/// Stream-hash a file with SHA-256 (`ring`) and compare against a lowercase hex digest.
pub fn verify_sha256(path: &Path, expected_hex: &str) -> Result<()> {
    let mut file = File::open(path).map_err(|e| format!("Cannot open downloaded model: {e}"))?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = [0u8; 65_536];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Cannot read downloaded model: {e}"))?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    let actual: String = ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected_hex.to_ascii_lowercase() {
        return Err("Downloaded model hash did not match; discarded for safety.".into());
    }
    Ok(())
}

/// Download a model only when `agreed == true`, verify its SHA-256, then rename into place.
pub fn install_verified(
    dest: &Path,
    expected_sha256: &str,
    agreed: bool,
    fetch: impl FnOnce(&Path) -> Result<()>,
) -> Result<PathBuf> {
    if !agreed {
        return Err("Model download requires your agreement first.".into());
    }
    if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("No verified release for this system.".into());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create model folder: {e}"))?;
    }
    let part = dest.with_extension("bin.part");
    let lock = File::options().write(true).create(true).truncate(false).open(dest.with_extension("download.lock"))
        .map_err(|_| "Cannot save local speech.")?;
    // A program that starts in this very moment holds the lock too, until it runs.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(1);
    while lock.try_lock().is_err() {
        if std::time::Instant::now() >= until { return Err("Local speech is already downloading.".into()); }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if part.is_symlink() { return Err("Cannot save local speech.".into()); }
    if !part.is_file() || verify_sha256(&part, expected_sha256).is_err() {
        fetch(&part)?;
    }
    if let Err(e) = verify_sha256(&part, expected_sha256) {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    fs::rename(&part, dest).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("Cannot install verified model: {e}")
    })?;
    Ok(dest.to_path_buf())
}

/// Fetch `ggml-base.bin` over HTTPS after explicit user agreement and check its SHA-256.
pub fn download_model_with_consent(config_dir: &Path, agreed: bool) -> Result<PathBuf> {
    if !agreed { return Err("Local voice needs permission to download.".into()); }
    if find_cli().is_none() { release::install(config_dir, agreed)?; }
    if let Some(model) = find_model() { return Ok(model); }
    install_verified(&config_dir.join(MODEL_NAME), MODEL_SHA256, agreed, |part| fetch(part,MODEL_URL))
}

fn system_tool(name: &str) -> Result<Command> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let root = env::var_os("SystemRoot").map(PathBuf::from).filter(|p| p.is_absolute()).ok_or("Cannot find Windows")?;
        let mut cmd = Command::new(root.join("System32").join(format!("{name}.exe")));
        cmd.creation_flags(0x08000000);
        Ok(cmd)
    }
    #[cfg(not(windows))]
    Ok(Command::new(name))
}

fn fetch(part: &Path, url: &str) -> Result<()> {
    let mut cmd = system_tool("curl")?;
    let status = cmd
        .args([
            "-q",
            "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "60",
            "--continue-at", "-",
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--output",
        ])
        .arg(part)
        .arg(url)
        .status()
        .map_err(|_| "Could not download local speech. Check your internet connection and try again.")?;
    if status.code() == Some(33) {
        let _ = fs::remove_file(part);
        return Err("The download could not resume. Try again to start over.".into());
    }
    if !status.success() {
        return Err("Could not download local speech. Check your internet connection and try again.".into());
    }
    Ok(())
}

/// How the name is written. Without it the model hears "open fall".
pub const NAME: &str = "Openfall";
/// The words most requests start with: with them "type" is no longer heard as "tight".
const WORDS: &str = "Openfall, tap, type, click, open, scroll, search, play.";

/// In loud noise the model says the hint itself. Nobody lists these words one after another.
fn echo(text: &str) -> bool {
    let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
    words(text).windows(4).any(|w| words(WORDS).windows(4).any(|hint| hint == w))
}

#[test]
fn the_hint_itself_is_no_request() {
    assert!(echo("Openfall, tap, click, open, scroll, search, play."));
    assert!(!echo("Openfall, open the search and play music.") && !echo("type open, scroll and click") && !echo(""));
}

pub fn build_args(model: &Path, wav: &Path, silero: Option<&Path>, prompt: &str, use_vad: bool) -> Vec<String> {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 4))
        .unwrap_or(2);
    let mut args = vec![
        "-m".into(),
        model.to_string_lossy().into_owned(),
        "-f".into(),
        wav.to_string_lossy().into_owned(),
        "-nt".into(),
        "-np".into(),
        "-l".into(),
        "auto".into(),
        "-t".into(),
        threads.to_string(),
    ];
    if !prompt.is_empty() {
        args.push("--prompt".into());
        args.push(prompt.to_owned());
    }
    if use_vad {
        if let Some(vad_model) = silero {
            args.push("--vad".into());
            args.push("--vad-model".into());
            args.push(vad_model.to_string_lossy().into_owned());
        }
    }
    args
}

/// Strip whisper.cpp non-speech markers like `[BLANK_AUDIO]`, `(music)`, `[Silence]`.
pub fn clean_transcript(raw: &str) -> String {
    let mut out = String::new();
    let mut depth_sq = 0usize;
    let mut depth_pa = 0usize;
    for ch in raw.chars() {
        match ch {
            '[' => depth_sq += 1,
            ']' if depth_sq > 0 => depth_sq -= 1,
            '(' => depth_pa += 1,
            ')' if depth_pa > 0 => depth_pa -= 1,
            _ if depth_sq == 0 && depth_pa == 0 => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Transcribe 16 kHz mono PCM samples locally with whisper.cpp (+ Silero VAD where present).
pub fn transcribe_samples(
    cli: &Path,
    model: &Path,
    silero: Option<&Path>,
    samples: &[i16],
    prompt: &str,
) -> Result<String> {
    if samples.len() < 1600 {
        return Ok(String::new());
    }
    let wav = wav_bytes(samples);
    let try_vad = silero.is_some() && CLI_SUPPORTS_VAD.load(Ordering::Relaxed);
    let run = |use_vad: bool| {
        let mut cmd = Command::new(cli);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        use std::process::Stdio;
        let mut child = cmd.args(build_args(model, Path::new("-"), silero, prompt, use_vad))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .spawn().map_err(|e| format!("Cannot start whisper.cpp: {e}"))?;
        let wav = &wav;
        let mut input = child.stdin.take().unwrap();
        std::thread::scope(|scope| {
            let write = scope.spawn(move || input.write_all(&wav[..]));
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            if out.status.success() { write.join().map_err(|_| "Speech input stopped")?.map_err(|e| e.to_string())?; }
            Ok::<_,String>(out)
        })
    };
    let mut output = run(try_vad)?;
    if !output.status.success() && try_vad {
        let err = String::from_utf8_lossy(&output.stderr).to_lowercase();
        if err.contains("unknown") || err.contains("vad") || err.contains("invalid") {
            CLI_SUPPORTS_VAD.store(false, Ordering::Relaxed);
            output = run(false)?;
        }
    }
    if !output.status.success() {
        return Err("whisper.cpp failed. Check the installed model and CLI.".into());
    }
    Ok(clean_transcript(&String::from_utf8_lossy(&output.stdout)))
}

#[cfg(not(all(feature = "mic", not(target_os = "android"))))]
#[allow(dead_code)] // CLI and bar entry points are wired separately.
pub fn dictate() -> Result<String> {
    Err("This build has no microphone support. Enable the mic feature.".into())
}

/// Blocking, for the CLI or a worker thread in the bar.
#[cfg(all(feature = "mic", not(target_os = "android")))]
#[allow(dead_code)] // CLI and bar entry points are wired separately.
pub fn dictate() -> Result<String> {
    let cli = find_cli().ok_or("Install whisper.cpp and put whisper-cli or whisper-cpp on PATH.")?;
    let model = find_model()
        .ok_or("Set OPENFALL_WHISPER_MODEL to a local whisper.cpp model or install ggml-base.bin in the config directory.")?;
    let silero = find_silero_model();
    let samples = record()?;
    let text = transcribe_samples(&cli, &model, silero.as_deref(), &samples, "Openfall")?;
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

fn wav_bytes(samples: &[i16]) -> Vec<u8> {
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
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_regression_no_pin_no_fetch() {
        let dir = tempfile::tempdir().unwrap();
        assert!(install_verified(&dir.path().join("bundle"), "", true, |_| panic!("unverified download")).is_err());
    }

    #[test]
    fn portable_regression_pcm_in_memory() {
        let bytes = wav_bytes(&[1, -2]);
        assert_eq!(&bytes[..12], b"RIFF(\0\0\0WAVE");
        assert_eq!(&bytes[20..28], &[1, 0, 1, 0, 128, 62, 0, 0]);
        assert_eq!(&bytes[32..], b"\x02\0\x10\0data\x04\0\0\0\x01\0\xfe\xff");
    }

    #[test]
    fn model_install_requires_consent_and_verifies_sha256() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("ggml-base.bin");
        let payload = b"sample-whisper-weights";
        let digest = ring::digest::digest(&ring::digest::SHA256, payload);
        let hex: String = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();

        // Refused without explicit consent; fetch closure never runs.
        let mut called = false;
        let err = install_verified(&dest, &hex, false, |_| {
            called = true;
            Ok(())
        })
        .unwrap_err();
        assert!(err.contains("agreement"), "{err}");
        assert!(!called);
        assert!(!dest.exists());

        assert!(install_verified(&dest, &hex, true, |part| {
            fs::write(part, &payload[..4]).unwrap();
            Err("offline".into())
        }).is_err());
        assert!(!dest.exists());
        install_verified(&dest, &hex, true, |part| {
            assert_eq!(fs::read(part).unwrap(), &payload[..4]);
            File::options().append(true).open(part).unwrap().write_all(&payload[4..]).unwrap();
            Ok(())
        }).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), payload);
        fs::remove_file(&dest).unwrap();

        // Hash mismatch rejects and removes the .part file.
        let bad = install_verified(&dest, &"0".repeat(64), true, |part| {
            fs::write(part, payload).map_err(|e| e.to_string())
        })
        .unwrap_err();
        assert!(bad.contains("hash"), "{bad}");
        assert!(!dest.exists());
        assert!(!dest.with_extension("bin.part").exists());

        // Matching hash installs atomically.
        let installed = install_verified(&dest, &hex, true, |part| {
            fs::write(part, payload).map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(installed, dest);
        assert_eq!(fs::read(&dest).unwrap(), payload);
        assert!(!dest.with_extension("bin.part").exists());
    }

    #[test]
    fn silero_vad_args_and_transcript_cleaning() {
        let model = Path::new("/models/ggml-base.bin");
        let wav = Path::new("/tmp/a.wav");
        let silero = Path::new("/models/ggml-silero-v5.1.2.bin");
        let with_vad = build_args(model, wav, Some(silero), "Openfall", true);
        assert!(with_vad.contains(&"--vad".to_string()));
        assert!(with_vad.contains(&"--vad-model".to_string()));
        assert!(with_vad.contains(&"/models/ggml-silero-v5.1.2.bin".to_string()));
        assert!(with_vad.contains(&"--prompt".to_string()));

        let without_vad = build_args(model, wav, Some(silero), "", false);
        assert!(!without_vad.contains(&"--vad".to_string()));

        assert_eq!(clean_transcript("  [BLANK_AUDIO]  "), "");
        assert_eq!(clean_transcript("(music) Open Notes [Silence]"), "Open Notes");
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
