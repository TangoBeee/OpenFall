#[cfg(not(any(target_os = "macos", target_os = "android")))]
mod bar;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/mini.rs"]
mod mini;
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub(crate) mod overlay;
pub mod look;
pub(crate) mod show;
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub use bar::{run, run_summoned};
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub(crate) use bar::mini::serve_js as serve_mini_js;
#[cfg(any(test,not(any(target_os="macos", target_os = "android"))))]
mod summon;
#[cfg(any(test,not(any(target_os="macos", target_os = "android"))))]
pub(crate) mod shortcut;
#[cfg(any(test,not(any(target_os="macos", target_os = "android"))))]
pub(crate) mod later;
pub(crate) mod cards;
pub(crate) mod tasks;
mod review;
pub(crate) use review::review;
