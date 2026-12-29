//! Linux through AT-SPI on the person's accessibility bus. Clicks, fills,
//! focus and text insertion are accessibility calls. Wayland window
//! sharing and synthesized input require portal consent.
mod portal;
mod x11;

use super::{pointer, reading::*, Mouse, Point};
use crate::{
    engine::risk::Gesture, engine::session::Gate,
    platform::keys,
    engine::session::{Desktop, Node, Op, Result, Truncation, MANY, NO_BACKGROUND},
    capture::shot::{mask, Rgb, SecureFields, Shot},
};
use std::{
    rc::Rc,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use zbus::{
    blocking::{connection::Builder, Connection, Proxy, ProxyBuilder},
    zvariant::OwnedObjectPath,
    CacheProperties,
};

type Id = (String, OwnedObjectPath);
const ERR: &str = "AT-SPI is unavailable. Turn on desktop accessibility (GNOME: gsettings set org.gnome.desktop.interface toolkit-accessibility true), then sign out and in.";
const OFF: &str = " Accessibility is off on this desktop, and then browsers and many other apps stay silent. Turn it on (GNOME: gsettings set org.gnome.desktop.interface toolkit-accessibility true), then start the app again.";
const ACCESS: &str = "org.a11y.atspi.Accessible";
const TEXT: &str = "org.a11y.atspi.Text";
const ACTION: &str = "org.a11y.atspi.Action";
const EDIT: &str = "org.a11y.atspi.EditableText";
const VALUE: &str = "org.a11y.atspi.Value";
const COMPONENT: &str = "org.a11y.atspi.Component";
const DOCUMENT: &str = "org.a11y.atspi.Document";

pub(crate) fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|s| !s.is_empty())
        || std::env::var_os("WAYLAND_SOCKET").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"))
}

pub fn doctor() -> Result<String> {
    let bus = connect()?;
    let n = apps(&bus)?.len();
    Ok(format!("AT-SPI: connected ({n} accessible apps).{}", hint()))
}

#[derive(Default)]
pub struct Native {
    menus: super::menu::native::Snapshot,
    pressed: std::collections::HashMap<String, i32>,
    pub(super) bound: Option<super::Identity>,
    remote: Option<portal::Remote>,
    shortcut: Option<portal::Shortcut>,
    monitor: Option<x11::Monitor>,
    secure: SecureFields,
    bus: Option<Connection>,
    /// The app, and the window of it that is read and typed into.
    from: Option<Id>,
    win: Option<Id>,
    app: String,
    title: String,
    toolkit: String,
    place: Place,
    /// Since when a browser may still be building the tree of its page.
    wait: Option<Instant>,
    /// The last read found no web page, or an empty one.
    no_page: bool,
    /// The last read found fewer than 8 clickable/editable controls (a drawn window).
    drawn: bool,
    /// See `Desktop::soft_breaks`.
    soft: bool,
    /// Where that page is seen, without the bars of its browser.
    page: Option<Area>,
    left_out: Truncation,
    handles: Vec<Handle>,
    /// Cached visible Document id for the currently attached window (address is never cached).
    doc: std::cell::RefCell<Option<(Id, Id)>>,
    /// Cached focused editable field id for the currently attached window.
    focused_field: std::cell::RefCell<Option<Id>>,
}

/// Who started a process, when, and the program file it runs.
pub(super) fn running(pid: u32) -> Option<(u32, u64, std::path::PathBuf)> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let stat = String::from_utf8_lossy(&stat);
    // The command in parentheses can contain spaces and closing parentheses.
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    Some((fields.get(1)?.parse().ok()?, fields.get(19)?.parse().ok()?, std::fs::read_link(format!("/proc/{pid}/exe")).ok()?))
}

impl Native {
    pub fn identity(&self) -> Result<super::Identity> {
        let pid = self.pid()?;
        let win = &self.live()?;
        let (_, started, executable) = running(pid).ok_or("Cannot verify process start time")?;
        if proxy(self.bus()?, win, ACCESS)?.call::<_, _, u32>("GetRole", &()).map_err(e)? == 0 {
            return Err("The window closed".into());
        }
        if let Ok(rect) = self.extents_of(win) {
            crate::ui::show::track(rect);
        }
        Ok(super::Identity::new(pid, started, executable, format!("{}:{}", win.0, win.1)))
    }

}

mod rules;
use rules::*;

mod tree;
use tree::*;
pub(crate) use tree::front_app;

mod input;

mod layout;

mod capture;
pub use capture::*;

mod apps;
pub use apps::*;

mod desktop;

mod arrange;

mod hands;

/// Bring the app with this process id to the front (the browser does it itself here).
#[cfg_attr(not(feature = "realtime"), allow(dead_code))]
pub fn activate_pid(_pid: i32) {}
