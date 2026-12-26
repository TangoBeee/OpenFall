pub(crate) mod vad;
pub(crate) mod whisper;
#[cfg(feature = "realtime")]
pub(crate) mod audio;
#[cfg(all(feature = "mic", not(target_os = "macos")))]
pub(crate) mod mic;
#[cfg(feature = "realtime")]
pub(crate) mod realtime;
