use super::*;

/// What an app answers instead of a result is for the person to see: it is not always the system's
/// accessibility that is missing.
pub(super) fn e(error: impl std::fmt::Display) -> String {
    format!("The app did not answer: {error}")
}
pub(super) fn connect() -> Result<Connection> {
    let off = |_: zbus::Error| ERR.to_string();
    let session = Connection::session().map_err(off)?;
    let address: String = plain(&session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus")?.call("GetAddress", &()).map_err(off)?;
    Builder::address(address.as_str()).map_err(off)?.build().map_err(off)
}
/// The bus is there even when accessibility is off, and then browsers and many other apps say
/// nothing on it. That is what to tell someone whose app is not found.
pub(super) fn hint() -> &'static str {
    let Ok(session) = Connection::session() else { return "" };
    let Ok(status) = plain(&session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Status") else { return "" };
    if status.get_property::<bool>("IsEnabled") != Ok(false) { return ""; }
    // Any program that helps to use the computer may switch it on. Apps look at it when they start.
    if status.set_property("IsEnabled", true).is_ok() && status.get_property::<bool>("IsEnabled") == Ok(true) { TURNED_ON } else { OFF }
}
/// Each property is asked for alone. The usual way asks for all of them at once first, and where an
/// app has no answer to that, as with Qt, nothing has a name.
fn plain<'a>(bus: &Connection, to: &'a str, path: &'a str, interface: &'static str) -> Result<Proxy<'a>> {
    ProxyBuilder::new(bus).destination(to).and_then(|b| b.path(path)).and_then(|b| b.interface(interface)).map_err(e)?
        .cache_properties(CacheProperties::No).build().map_err(e)
}
pub(super) fn proxy<'a>(bus: &Connection, id: &'a Id, interface: &'static str) -> Result<Proxy<'a>> {
    plain(bus, id.0.as_str(), id.1.as_str(), interface)
}
pub(super) fn children(p: &Proxy) -> Vec<Id> {
    p.call("GetChildren", &()).unwrap_or_default()
}
pub(super) fn states(p: &Proxy) -> [u32; 2] {
    let s = p.call::<_, _, Vec<u32>>("GetState", &()).unwrap_or_default();
    [0, 1].map(|i| s.get(i).copied().unwrap_or(0))
}
pub(super) fn state(p: &Proxy) -> u32 { states(p)[0] }
pub(super) fn role(p: &Proxy) -> String { p.call("GetRoleName", &()).unwrap_or_default() }
pub(super) fn name(p: &Proxy) -> String {
    p.get_property("Name").unwrap_or_default()
}
pub(super) fn apps(bus: &Connection) -> Result<Vec<(Id, String)>> {
    let root = plain(bus, "org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root", ACCESS)?;
    Ok(children(&root)
        .into_iter()
        .take(160)
        .filter_map(|id| {
            let n = name(&proxy(bus, &id, ACCESS).ok()?);
            (!n.to_lowercase().starts_with("openfall")).then_some((id, n))
        })
        .collect())
}
/// A window, the app it belongs to, and what both are called.
pub(super) struct Found {
    pub(super) app: Id,
    pub(super) win: Id,
    pub(super) name: String,
    pub(super) title: String,
}
pub(crate) fn front_app() -> Option<String> {
    active_window(&connect().ok()?).ok()?.map(|w| w.name)
}

pub(super) fn active_window(bus: &Connection) -> Result<Option<Found>> {
    let active = window(bus, |_, _, s| s & ACTIVE != 0)?;
    if active.is_some() || wayland() { return Ok(active); }
    // The bar can have focus. Match the window below it by both title and owner.
    let Some((Some(id), wins)) = x11::arrange_windows() else { return Ok(None) };
    let Some((_, pid, _, title, _)) = wins.first().filter(|w| w.0 == id && !w.3.is_empty()) else { return Ok(None) };
    let found = window(bus, |_, t, state| t == title && state & SHOWING != 0)?;
    Ok(found.filter(|w| pid_of(bus, &w.win.0).ok() == Some(*pid)))
}

/// All open windows as `(app_name, full_title)`.
pub(super) fn all_windows(bus: &Connection) -> Vec<(String, String)> {
    let Ok(all_apps) = apps(bus) else { return vec![] };
    let mut out = vec![];
    for (app, app_name) in all_apps {
        let Ok(p) = proxy(bus, &app, ACCESS) else { continue };
        for win in children(&p).into_iter().take(64) {
            let Ok(w) = proxy(bus, &win, ACCESS) else { continue };
            let title = name(&w);
            if title.starts_with("Openfall") && !crate::platform::is_browser(&app_name) {
                continue;
            }
            let full = if title.is_empty() || title == app_name { app_name.clone() } else { format!("{app_name} — {title}") };
            out.push((app_name.clone(), full));
        }
    }
    out
}

/// The first window that is `want`ed, by the name of its app, its title and its state.
pub(super) fn window(bus: &Connection, want: impl Fn(&str, &str, u32) -> bool) -> Result<Option<Found>> {
    for (app, app_name) in apps(bus)? {
        let Ok(p) = proxy(bus, &app, ACCESS) else { continue };
        for win in children(&p).into_iter().take(64) {
            let Ok(w) = proxy(bus, &win, ACCESS) else { continue };
            let title = name(&w);
            // Its settings and its questions are for the person alone. A page about it in a browser is something else.
            if title.starts_with("Openfall") && !crate::platform::is_browser(&app_name) {
                continue;
            }
            if want(&app_name, &title, state(&w)) {
                return Ok(Some(Found { app: app.clone(), win: win.clone(), name: app_name, title }));
            }
        }
    }
    Ok(None)
}
/// The window of an app that goes by this name or, in small letters, by one of the others it has.
pub(super) fn find(bus: &Connection, app: &str, others: &[String]) -> Result<Option<Found>> {
    let want = app.trim().to_lowercase();
    if let Some(w) = window(bus, |a, _, _| a.to_lowercase() == want)? {
        return Ok(Some(w));
    }
    if let Some(w) = window(bus, |a, _, _| others.contains(&a.to_lowercase()))? {
        return Ok(Some(w));
    }
    // The title of a browser is that of a page, and pages are about anything: only its end counts.
    window(bus, |a, t, _| {
        let t = t.to_lowercase();
        a.to_lowercase().contains(&want) || t.ends_with(&want) || !crate::platform::is_browser(a) && t.contains(&want)
    })
}

/// In what an app says where things are.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Place {
    /// Points of the screen.
    #[default]
    Screen,
    /// Points of its window: a Wayland app knows no others.
    Window,
    /// It says 0,0 of everything.
    Unknown,
}

pub(super) struct Handle {
    pub(super) id: Id,
    /// Clickable through an AT-SPI action, and which one.
    pub(super) action: Option<i32>,
    /// It can be written in.
    pub(super) edit: bool,
    /// Its text can be set without the keyboard. No browser made from Chromium has that.
    pub(super) direct: bool,
    /// Whether this node was focused at the last read.
    pub(super) focused: bool,
}
/// Which action of a control clicks it. They are asked for one by one, by the names that programs
/// use: the list of all has the words for people, in their language and with a capital.
pub(super) fn action(bus: &Connection, id: &Id, most: i32) -> Option<i32> {
    let p = proxy(bus, id, ACTION).ok()?;
    let n: i32 = p.get_property("NActions").ok()?;
    (0..n.clamp(0, most)).find(|i| p.call::<_, _, String>("GetName", &(*i,)).is_ok_and(|name| clicks(&name)))
}

/// The box something is in, and what is known about that place.
#[derive(Clone)]
pub(super) struct Within {
    pub(super) id: Id,
    /// How far down what is in the box may hang, where that is further than the box itself goes.
    pub(super) end: Option<f64>,
    /// In a web page, and not in the browser's own bars.
    pub(super) web: bool,
    pub(super) layer: Option<&'static str>,
    /// What the row or paragraph around it says.
    pub(super) said: Option<String>,
    pub(super) view: Area,
}
/// What hangs out of a box may be in full view while the box itself is away: then how far down that
/// may go, as far as it is known.
pub(super) fn hangs_to(bus: &Connection, id: &Id, next: Option<&Id>, within: &Within, place: Place) -> Option<Option<f64>> {
    let [_, y, w, h] = extents(bus, id, place)?;
    if h < 1. { return (w > 4.).then_some(within.end); }
    let top = within.view[1];
    // Below the view, and not above it or behind the browser's bars.
    if y + h > top + 200. { return None; }
    let next = next.and_then(|n| bounds(bus, n, place)).map(|r| r[1]).or(within.end).or_else(|| bounds(bus, &within.id, place).map(|r| r[1] + r[3]))?;
    crate::platform::runs_over(next, top).then_some(Some(next))
}
fn extents(bus: &Connection, id: &Id, place: Place) -> Option<Area> {
    // ATSPI_COORD_TYPE_SCREEN and ATSPI_COORD_TYPE_WINDOW
    let kind = match place { Place::Screen => 0u32, Place::Window => 1, Place::Unknown => return None };
    let (x, y, w, h): (i32, i32, i32, i32) = proxy(bus, id, COMPONENT).ok()?.call("GetExtents", &(kind,)).ok()?;
    Some([x as f64, y as f64, w as f64, h as f64])
}
pub(super) fn bounds(bus: &Connection, id: &Id, place: Place) -> Option<Area> {
    extents(bus, id, place).filter(|r| r[2] > 0. && r[3] > 0.)
}

impl Native {
    pub(super) fn extents(&self) -> Result<Area> { self.extents_of(self.win.as_ref().ok_or("Attach first")?) }
    pub(super) fn extents_of(&self, win: &Id) -> Result<Area> {
        let bus = self.bus()?;
        // What the app does not know the X server does. Pictures and clicks by position need no more.
        let rect = if self.place != Place::Unknown { bounds(bus, win, self.place) } else { x11::place(self.pid()?, &name(&proxy(bus, win, ACCESS)?)) };
        rect.filter(|r| r[2] > 1. && r[3] > 1.).ok_or_else(|| "The window is not on screen".into())
    }
    /// The window of the app that is in use now: the attached one, or a dialog or a new window of
    /// the same app that has come in front of it.
    pub(super) fn live(&self) -> Result<Id> {
        let bus = self.bus()?;
        let win = self.win.as_ref().ok_or("Attach first")?;
        let now = state(&proxy(bus, win, ACCESS)?);
        if now & ACTIVE != 0 { return Ok(win.clone()); }
        let others: Vec<(Id, u32)> = self.from.as_ref().and_then(|app| proxy(bus, app, ACCESS).ok()).map_or(vec![], |app| children(&app)).into_iter()
            .take(64).filter(|id| id != win).filter_map(|id| { let s = state(&proxy(bus, &id, ACCESS).ok()?); Some((id, s)) }).collect();
        let with = |bits: u32| others.iter().find(|o| o.1 & bits == bits).map(|o| o.0.clone());
        // With another app in front, none of them is active: then it is a dialog that has to be
        // answered first, or the attached one while it is there.
        Ok(with(ACTIVE).or_else(|| with(MODAL | SHOWING)).or_else(|| with(SHOWING).filter(|_| now & SHOWING == 0)).unwrap_or_else(|| win.clone()))
    }
    /// Go on in the window that is in use now.
    pub(super) fn follow(&mut self) -> Result<()> {
        let now = self.live()?;
        if self.win.as_ref() == Some(&now) { return Ok(()); }
        self.title = name(&proxy(self.bus()?, &now, ACCESS)?);
        self.menus = Default::default();
        self.win = Some(now);
        self.remote = None;
        self.secure = SecureFields::default();
        self.handles.clear();
        self.drawn = false;
        self.doc.borrow_mut().take();
        self.focused_field.borrow_mut().take();
        Ok(())
    }
    pub(super) fn dec(&self) -> Result<Proxy<'_>> {
        plain(self.bus()?, "org.a11y.atspi.Registry", "/org/a11y/atspi/registry/deviceeventcontroller", "org.a11y.atspi.DeviceEventController")
    }
    pub(super) fn bus(&self) -> Result<&Connection> {
        self.bus.as_ref().ok_or_else(|| "Attach first".to_string())
    }
    pub(super) fn take(&mut self, bus: Connection, w: Found) -> Result<()> {
        self.take_window(bus, w, true)
    }
    pub(super) fn take_window(&mut self, bus: Connection, w: Found, watch_input: bool) -> Result<()> {
        crate::keep_out::rules().app(&w.name)?;
        self.menus = Default::default();
        if self.win.as_ref() != Some(&w.win) {
            self.remote = None;
        }
        if watch_input {
            if wayland() {
                if self.shortcut.is_none() { self.shortcut = portal::Shortcut::start(); }
            } else {
                self.monitor.get_or_insert_with(x11::Monitor::start);
            }
        }
        let about = |what| proxy(&bus, &w.app, "org.a11y.atspi.Application").ok().and_then(|p| p.get_property::<String>(what).ok()).unwrap_or_default();
        self.toolkit = about("ToolkitName");
        // GTK 4 does not know where on the screen its windows are, and says 0,0 of everything there.
        self.place = match self.toolkit.eq_ignore_ascii_case("gtk") && about("Version").starts_with('4') {
            true if wayland() => Place::Window,
            true => Place::Unknown,
            false => Place::Screen,
        };
        // Browsers, and apps that are made like one.
        self.wait = (matches!(self.toolkit.as_str(), "Chromium" | "Gecko") || crate::platform::is_browser(&w.name)).then(Instant::now);
        self.app = known_as(&w.name).unwrap_or(w.name);
        self.win = Some(w.win);
        self.from = Some(w.app);
        self.title = w.title;
        self.secure = SecureFields::default();
        self.handles.clear();
        self.drawn = false;
        self.doc.borrow_mut().take();
        self.focused_field.borrow_mut().take();
        self.bus = Some(bus);
        self.follow()
    }
    pub(super) fn handle(&self, i: Option<usize>) -> Result<&Handle> {
        let i = i.ok_or("This action needs a target")?;
        self.handles.get(i).ok_or_else(|| "That element is gone. Observe again.".to_string())
    }
    pub(super) fn focus(&self, id: &Id) -> Result<()> {
        let ok: bool = proxy(self.bus()?, id, COMPONENT)?.call("GrabFocus", &()).map_err(e)?;
        if ok {
            Ok(())
        } else {
            Err("The app would not take focus".into())
        }
    }
    pub(super) fn pid(&self) -> Result<u32> {
        let win = self.win.as_ref().ok_or("Attach first")?;
        pid_of(self.bus()?, &win.0)
    }
}

pub(super) fn pid_of(bus: &Connection, owner: &str) -> Result<u32> {
    let dbus = plain(bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus")?;
    dbus.call("GetConnectionUnixProcessID", &(owner,)).map_err(e)
}

pub(super) fn close_action(bus: &Connection, id: &Id) -> bool {
    let Ok(p) = proxy(bus, id, ACTION) else { return false };
    let Ok(n) = p.get_property::<i32>("NActions") else { return false };
    for i in 0..n.clamp(0, 16) {
        if p.call::<_, _, String>("GetName", &(i,)).is_ok_and(|s| s.eq_ignore_ascii_case("close")) {
            return p.call::<_, _, bool>("DoAction", &(i,)).unwrap_or(false);
        }
    }
    false
}
