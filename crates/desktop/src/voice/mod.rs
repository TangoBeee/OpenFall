pub(crate) mod vad;
pub(crate) mod whisper;
#[cfg(feature = "realtime")]
pub(crate) mod audio;
#[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
pub(crate) mod mic;
#[cfg(feature = "realtime")]
pub(crate) mod realtime;
