pub(crate) mod fetch;
pub(crate) mod live;
pub(crate) mod navigation;
pub(crate) mod read;
pub(crate) mod results;
pub(crate) mod search;
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) mod local_server;
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) mod update;
#[cfg(not(target_os = "android"))]
pub(crate) mod upgrade;
