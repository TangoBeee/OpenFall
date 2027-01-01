//! Linux through AT-SPI on the person's accessibility bus. Clicks, fills,
//! focus and text insertion are accessibility calls. Wayland window
//! sharing and synthesized input require portal consent.
pub(crate) mod gnome;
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
const ERR: &str = "Openfall cannot reach the accessibility service of this desktop (at-spi2-core). Install it, or sign out and in, then try again.";
const OFF: &str = " Accessibility is off on this desktop. Run `gsettings set org.gnome.desktop.interface toolkit-accessibility true`, then open the app again.";
const TURNED_ON: &str = " Accessibility was off on this desktop. I turned it on, so close the app and open it again.";
const ACCESS: &str = "org.a11y.atspi.Accessible";
const TEXT: &str = "org.a11y.atspi.Text";
const ACTION: &str = "org.a11y.atspi.Action";
const EDIT: &str = "org.a11y.atspi.EditableText";
const VALUE: &str = "org.a11y.atspi.Value";
const COMPONENT: &str = "org.a11y.atspi.Component";
const DOCUMENT: &str = "org.a11y.atspi.Document";

pub(crate) use input::WatchProbe;
/// The part of the screen that panels and docks leave free.
pub(crate) fn work_area() -> Option<[f64; 4]> { x11::work_area() }
/// The window in front that is not ours. Windows that do not run over X11 are not known.
pub(crate) fn front_frame() -> Option<[f64; 4]> {
    let (front, all) = x11::arrange_windows()?;
    all.into_iter().find(|w| Some(w.0) == front).map(|w| w.4).filter(|r| r[2] >= 200. && r[3] >= 150.)
}
/// Only this part of one of our windows takes clicks; the rest goes to what lies under it.
pub(crate) fn only_clicks(id: u32, part: [i16; 4]) { x11::only_clicks(id, part); }
/// Before it is seen: this window of ours floats above the others.
pub(crate) fn floats(id: u32) { x11::floats(id); }
/// Gives the keyboard from our window back to the one that had it before.
pub(crate) fn give_back(own: u32) { x11::give_back(own); }
pub(crate) fn pointer_at() -> Option<[f64; 2]> { x11::pointer_at() }
/// How long nobody has touched the mouse or a key. Beside Wayland the X server hears only a part of it.
pub(crate) fn untouched() -> Option<std::time::Duration> { if wayland() { None } else { x11::untouched() } }
/// Waits until Ctrl, Alt and Super are let go. The desktop gives the keyboard back to the field only then.
pub(crate) fn keys_let_go() { if !crate::platform::wayland() && x11::hands_off() { std::thread::sleep(std::time::Duration::from_millis(80)); } }
pub(crate) fn whole_screen() -> Option<Rgb> { x11::whole_screen() }
pub(crate) fn screenshot_by_the_desktop(stop: &dyn Fn() -> bool) -> Result<std::path::PathBuf> { portal::screenshot(stop) }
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
    keys: Option<portal::Keys>,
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
    picker_before: Option<Vec<Id>>,
    gtk_saves: bool,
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

pub(crate) use portal::recording_source;

#[derive(Default)]
pub(crate) struct RecordingPrivacy {
    bus: Option<Connection>,
    sites: std::collections::HashMap<(Id, String), String>,
}
impl RecordingPrivacy {
    pub(crate) fn allowed(&mut self, xid: Option<u32>) -> bool {
        let rules = crate::keep_out::current();
        let allowed = |app: &str, title: &str| rules.app(app).is_ok() && !crate::engine::session::place::private_words(title);
        if !wayland() {
            if let Some((_, list)) = x11::visible_windows(true) {
                if xid.is_some_and(|x| !list.iter().any(|w| w.0 == x)) {
                    return false;
                }
                let mut browser = false;
                for (id, _, app, title, _) in list {
                    if xid.is_some_and(|x| x != id) {
                        continue;
                    }
                    if !allowed(&app, &title) {
                        return false;
                    }
                    browser |= super::is_browser(&app);
                }
                if !rules.sites() || !browser {
                    return true;
                }
            }
        }
        if self.bus.is_none() {
            self.bus = connect().ok();
        }
        let Some(bus) = &self.bus else { return false };
        let Ok(list) = apps(bus) else {
            self.bus = None;
            return false;
        };
        if list.is_empty() {
            return false;
        }
        let mut next = std::collections::HashMap::new();
        for (id, app) in list {
            let Ok(p) = proxy(bus, &id, ACCESS) else { continue };
            for win in children(&p) {
                let Ok(w) = proxy(bus, &win, ACCESS) else { continue };
                if state(&w) & SHOWING == 0 {
                    continue;
                }
                let title = name(&w);
                if !allowed(&app, &title) {
                    return false;
                }
                if rules.sites() && super::is_browser(&app) {
                    let key = (win.clone(), title);
                    let Some(url) = self.sites.remove(&key).or_else(|| {
                        Native { bus: Some(bus.clone()), win: Some(win.clone()), app: app.clone(), ..Default::default() }
                            .document_url()
                    }) else {
                        return false;
                    };
                    if rules.url(&url).is_err() {
                        return false;
                    }
                    next.insert(key, url);
                }
            }
        }
        self.sites = next;
        true
    }
}
