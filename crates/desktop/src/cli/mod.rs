pub(crate) mod doctor;
pub(crate) mod setup;
pub(crate) mod run;
pub(crate) mod dictate;
pub(crate) mod agents;
pub(crate) mod memory;
pub(crate) mod key;
pub(crate) mod mcp;
pub(crate) mod models;
pub(crate) mod notes;
pub(crate) mod tools;
pub(crate) mod workflow;
pub(crate) mod watch;
#[cfg(feature = "realtime")]
pub(crate) mod live;
#[cfg(feature = "realtime")]
pub(crate) mod browser;
#[cfg(feature = "realtime")]
pub(crate) mod extension;

use crate::{platform, engine::session::Desktop};

pub(crate) fn desktop(demo: bool) -> Box<dyn Desktop> {
    if demo {
        Box::<platform::Notes>::default()
    } else {
        let mut native = Box::<platform::Native>::default();
        if native.sees() {
            // Ready by the time the first screen is read.
            std::thread::spawn(crate::capture::ocr::warm);
        }
        let native = crate::keep_out::protect(native);
        #[cfg(feature = "realtime")]
        return Box::new(crate::browser::hybrid::Hybrid::new(native));
        #[cfg(not(feature = "realtime"))]
        native
    }
}
