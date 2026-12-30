pub(crate) mod vad;
pub(crate) mod whisper;
pub(crate) mod meant;
pub(crate) mod ear;
#[cfg(feature = "realtime")]
pub(crate) mod audio;
#[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
pub(crate) mod mic;
#[cfg(feature = "realtime")]
pub(crate) mod realtime;
#[cfg(all(feature = "mic", not(target_os = "android"), any(test, not(target_os = "macos"))))]
#[cfg_attr(test, allow(dead_code))]
pub(crate) mod print;
#[cfg(any(test, windows, target_os = "linux", target_os = "android"))]
pub(crate) mod typing;
#[cfg(not(target_os="android"))]
pub(crate) mod tidy;
#[cfg(any(all(feature = "mic", any(windows, target_os = "linux")), all(test, target_os = "macos")))]
pub(crate) mod turn;
