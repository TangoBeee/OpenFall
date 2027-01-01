use super::{Connection, Duration, OwnedObjectPath, Proxy, Result, Rgb};
use futures_lite::{future, StreamExt};
use std::{
    collections::HashMap,
    os::fd::OwnedFd,
    process::{Command, Stdio},
};
use zbus::{
    blocking::MessageIterator,
    zvariant::{DynamicType, OwnedValue, Value},
    MatchRule,
};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";
const CAST: &str = "org.freedesktop.portal.ScreenCast";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const ERROR: &str = "This Wayland desktop does not support window sharing and remote control.";
type Options<'a> = HashMap<&'a str, Value<'a>>;
type Props = HashMap<String, OwnedValue>;

fn error(_: impl std::fmt::Debug) -> String {
    ERROR.into()
}

fn proxy<'a>(bus: &'a Connection, interface: &'static str) -> Result<Proxy<'a>> {
    Proxy::new(bus, SERVICE, PATH, interface).map_err(error)
}

/// The question of the desktop belongs to the island and stands in front. Without that GNOME opens it behind the other windows.
fn over() -> String { super::x11::island().map(|id| format!("x11:{id:x}")).unwrap_or_default() }

// Subscribe before sending the method so an immediate denial isn't missed.
fn request(p: &Proxy, method: &str, args: &(impl serde::Serialize + DynamicType)) -> Result<Props> {
    request_until(p,method,args,&||crate::ui::show::stopped())
}

/// What the person was asked for, in their words.
fn what(interface: &str) -> &'static str {
    match interface.rsplit('.').next() {
        Some("GlobalShortcuts") => "The shortcut",
        Some("Screenshot") => "The screenshot",
        Some("RemoteDesktop") => "Using this computer",
        _ => "Screen sharing",
    }
}

/// The desktop takes the picture and says where it put it.
pub(super) fn screenshot(stop: &dyn Fn() -> bool) -> Result<std::path::PathBuf> {
    let bus = Connection::session().map_err(error)?;
    let p = proxy(&bus, "org.freedesktop.portal.Screenshot")?;
    let props = request_until(&p, "Screenshot", &(over(), Options::from([("interactive", Value::from(false))])), stop)?;
    let uri = props.get("uri").and_then(|v| String::try_from(v.try_clone().ok()?).ok()).ok_or(ERROR)?;
    url::Url::parse(&uri).ok().and_then(|u| u.to_file_path().ok()).filter(|f| f.is_file()).ok_or_else(|| ERROR.into())
}

fn request_until(p: &Proxy, method: &str, args: &(impl serde::Serialize + DynamicType), stopped:&dyn Fn()->bool) -> Result<Props> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(SERVICE)
        .map_err(error)?
        .interface("org.freedesktop.portal.Request")
        .map_err(error)?
        .member("Response")
        .map_err(error)?
        .build();
    let mut responses = MessageIterator::for_match_rule(rule, p.connection(), None).map_err(error)?.into_inner();
    let path: OwnedObjectPath = p.call(method, args).map_err(error)?;
    future::block_on(future::or(
        async {
            while let Some(msg) = responses.next().await {
                let msg = msg.map_err(error)?;
                if msg.header().path() != Some(&*path) {
                    continue;
                }
                let (code, props): (u32, Props) = msg.body().deserialize().map_err(error)?;
                return if code == 0 { Ok(props) } else { Err(format!("{} was declined. Allow it when your desktop asks, then try again.", what(p.interface().as_str()))) };
            }
            Err(ERROR.into())
        },
        async {
            let deadline = std::time::Instant::now() + Duration::from_secs(90);
            while std::time::Instant::now() < deadline {
                if stopped() {
                    return Err("Stopped".into());
                }
                async_io::Timer::after(Duration::from_millis(100)).await;
            }
            Err(format!("{} was not allowed in time. Try again and allow it when your desktop asks.", what(p.interface().as_str())))
        },
    ))
}

fn session(p: &Proxy) -> Result<OwnedObjectPath> {
    let opts = Options::from([("session_handle_token", Value::from("openfall"))]);
    let mut props = request(p, "CreateSession", &(opts,))?;
    let path = String::try_from(props.remove("session_handle").ok_or(ERROR)?).map_err(error)?;
    OwnedObjectPath::try_from(path).map_err(error)
}

fn window_stream(streams: Vec<(u32, Props)>) -> Result<(u32, (i32, i32))> {
    let [(node, mut info)] = <[_; 1]>::try_from(streams).map_err(|_| "Select just the attached window")?;
    if info.remove("source_type").and_then(|v| u32::try_from(v).ok()) != Some(2) {
        return Err("Wayland refused to confirm a single window source".into());
    }
    let size = <(i32, i32)>::try_from(info.remove("size").ok_or("Missing portal window dimensions")?).map_err(error)?;
    crate::capture::shot::frame_len(size.0, size.1)?;
    Ok((node, size))
}

pub struct Remote {
    bus: Connection,
    path: OwnedObjectPath,
    node: u32,
    size: (i32, i32),
    devices: u32,
}

impl Remote {
    /// `app` is the one whose window is wanted. A yes for it that the person let the desktop remember holds without asking again.
    pub fn start(app: &str) -> Result<Self> {
        let bus = Connection::session().map_err(error)?;
        let remote = proxy(&bus, REMOTE)?;
        let cast = proxy(&bus, CAST)?;
        // A screen sharing portal can work even without remote input.
        let available = remote.get_property::<u32>("AvailableDeviceTypes").unwrap_or(0) & 3;
        let controller = if available == 0 { &cast } else { &remote };
        let path = session(controller)?;
        if available != 0 {
            let mut devices = Options::from([("types", Value::from(available))]);
            remembered(&remote, &mut devices, app);
            request(&remote, "SelectDevices", &(&path, devices))?;
        }
        let sources = Options::from([("types", Value::from(2u32)), ("multiple", Value::from(false))]);
        request(&cast, "SelectSources", &(&path, sources))?;
        let mut props = request(controller, "Start", &(&path, over(), Options::new()))?;
        if available != 0 { remember(app, props.remove("restore_token")); }
        let devices = props.remove("devices").and_then(|v| u32::try_from(v).ok()).unwrap_or(0) & available;
        let streams = Vec::<(u32, Props)>::try_from(props.remove("streams").ok_or(ERROR)?).map_err(error)?;
        let (node, size) = window_stream(streams)?;
        drop(remote);
        drop(cast);
        Ok(Self { bus, path, node, size, devices })
    }

    pub fn matches(&self, rect: [f64; 4]) -> bool {
        self.size == (rect[2] as i32, rect[3] as i32)
    }

    pub fn capture(&self) -> Result<Rgb> {
        let (w, h) = self.size;
        let len = crate::capture::shot::frame_len(w, h)?;
        let fd: zbus::zvariant::OwnedFd =
            proxy(&self.bus, CAST)?.call("OpenPipeWireRemote", &(&self.path, Options::new())).map_err(error)?;
        // Only the restricted portal socket is inherited, as stdin. The portal gives the size in
        // points, and on a scaled screen the picture has more pixels: it is brought to that size. A
        // window that has been resized is refused by its bounds, before and after this.
        let out = Command::new("timeout")
            .args([
                "8",
                "gst-launch-1.0",
                "-q",
                "pipewiresrc",
                "fd=0",
                &format!("path={}", self.node),
                "num-buffers=1",
                "!",
                "videoconvert",
                "!",
                "videoscale",
                "!",
                &format!("video/x-raw,format=BGRx,width={w},height={h}"),
                "!",
                "fdsink",
                "fd=1",
            ])
            .stdin(Stdio::from(OwnedFd::from(fd)))
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "Cannot see windows on Wayland without GStreamer and PipeWire installed.")?;
        if !out.status.success() || out.stdout.len() != len {
            return Err("Could not capture the window on Wayland. Check that the window is open, then try again.".into());
        }
        Rgb::from_bgra(w as usize, h as usize, &out.stdout).ok_or_else(|| ERROR.into())
    }

    pub fn click(&self, x: f64, y: f64) -> Result<()> {
        let p = proxy(&self.bus, REMOTE)?;
        if self.devices & 2 == 0 {
            return Err("Wayland portal pointer access unavailable".into());
        }
        p.call::<_, _, ()>("NotifyPointerMotionAbsolute", &(&self.path, Options::new(), self.node, x, y)).map_err(error)?;
        let button =
            |state: u32| p.call::<_, _, ()>("NotifyPointerButton", &(&self.path, Options::new(), 0x110i32, state)).map_err(error);
        button(1).and(button(0))
    }

    pub fn gesture(
        &self,
        kind: crate::engine::risk::Gesture,
        from: (f64, f64),
        to: Option<(f64, f64)>,
        gate: &dyn crate::engine::session::Gate,
    ) -> Result<()> {
        use crate::engine::risk::Gesture;
        let p = proxy(&self.bus, REMOTE)?;
        if self.devices & 2 == 0 {
            return Err("Wayland portal pointer access unavailable".into());
        }
        let move_to = |x: f64, y: f64| {
            p.call::<_, _, ()>("NotifyPointerMotionAbsolute", &(&self.path, Options::new(), self.node, x, y)).map_err(error)
        };
        let button = |code: i32, state: u32| {
            p.call::<_, _, ()>("NotifyPointerButton", &(&self.path, Options::new(), code, state)).map_err(error)
        };
        gate.check()?;
        match kind {
            Gesture::Hover => move_to(from.0, from.1),
            Gesture::RightClick => {
                move_to(from.0, from.1)?;
                button(0x111, 1).and(button(0x111, 0))
            }
            Gesture::DoubleClick => {
                move_to(from.0, from.1)?;
                button(0x110, 1).and(button(0x110, 0))?;
                gate.sleep(Duration::from_millis(50))?;
                button(0x110, 1).and(button(0x110, 0))
            }
            Gesture::Drag => {
                let dest = to.ok_or("Drag needs a destination")?;
                move_to(from.0, from.1)?;
                button(0x110, 1)?;
                let steps = 10usize;
                let mut res = Ok(());
                for i in 1..=steps {
                    if let Err(e) = gate.sleep(Duration::from_millis(12)) { res = Err(e); break; }
                    let t = i as f64 / steps as f64;
                    let x = from.0 + (dest.0 - from.0) * t;
                    let y = from.1 + (dest.1 - from.1) * t;
                    if let Err(e) = move_to(x, y) { res = Err(e); break; }
                }
                res.and(button(0x110, 0))
            }
        }
    }
}

/// What the desktop gave to be let in again without a question. One answers one question, and brings the next.
fn permits() -> Option<std::path::PathBuf> { crate::providers::config_dir().map(|d| d.join("desktop-permissions.json")) }
fn change_permits(change: impl FnOnce(&mut HashMap<String, String>)) {
    let Some(file) = permits() else { return };
    let mut all: HashMap<String, String> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    change(&mut all);
    let new = file.with_extension("new");
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let _ = std::fs::remove_file(&new);
    let written = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)
        .and_then(|mut f| f.write_all(serde_json::to_string(&all).unwrap_or_default().as_bytes()));
    if written.is_ok() { let _ = std::fs::rename(new, file); }
}
/// Asks that the answer may be remembered, which the person decides there, and hands in the one from last time.
fn remembered(remote: &Proxy, options: &mut Options, about: &str) {
    if remote.get_property::<u32>("version").unwrap_or(1) < 2 { return; }
    options.insert("persist_mode", Value::from(2u32));
    let mut last = None;
    change_permits(|all| last = all.remove(about));
    if let Some(token) = last { options.insert("restore_token", Value::from(token)); }
}
fn remember(about: &str, token: Option<OwnedValue>) {
    if let Some(token) = token.and_then(|t| String::try_from(t).ok()) { change_permits(|all| { all.insert(about.into(), token); }); }
}
pub fn forget(about: &str) { change_permits(|all| { all.remove(about); }); }

/// The keyboard alone, for whatever window has it. It is allowed once, while pictures and clicks are allowed for each window.
pub struct Keys { bus: Connection, path: OwnedObjectPath }
impl Keys {
    pub fn start() -> Result<Self> {
        let bus = Connection::session().map_err(error)?;
        let remote = proxy(&bus, REMOTE)?;
        if remote.get_property::<u32>("AvailableDeviceTypes").unwrap_or(0) & 1 == 0 { return Err(ERROR.into()); }
        let path = session(&remote)?;
        let mut options = Options::from([("types", Value::from(1u32))]);
        remembered(&remote, &mut options, "keyboard");
        request(&remote, "SelectDevices", &(&path, options))?;
        let mut props = request(&remote, "Start", &(&path, over(), Options::new()))?;
        remember("keyboard", props.remove("restore_token"));
        let given = props.remove("devices").and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
        drop(remote);
        if given & 1 == 0 { return Err("Typing was not allowed. Switch it on when your desktop asks, then try again.".into()); }
        Ok(Self { bus, path })
    }
    pub fn press(&self, mods: u32, sym: i32) -> Result<()> { keys(&proxy(&self.bus, REMOTE)?, &self.path, mods, sym) }
}
impl Drop for Keys {
    fn drop(&mut self) {
        if let Ok(p) = Proxy::new(&self.bus, SERVICE, &self.path, "org.freedesktop.portal.Session") { let _ = p.call::<_, _, ()>("Close", &()); }
    }
}
fn keys(p: &Proxy, path: &OwnedObjectPath, mods: u32, sym: i32) -> Result<()> {
    let send = |key: i32, state: u32| {
        p.call::<_, _, ()>("NotifyKeyboardKeysym", &(path, Options::new(), key, state)).map_err(error)
    };
    let mut held = vec![];
    let mut result = Ok(());
    for (bit, key) in [(1, 0xffe1), (4, 0xffe3), (8, 0xffe9), (64, 0xffeb), (0, sym)] {
        if bit == 0 || mods & bit != 0 {
            held.push(key);
            result = send(key, 1);
            if result.is_err() { break; }
        }
    }
    for key in held.into_iter().rev() { result = result.and(send(key, 0)); }
    result
}

pub struct Shortcut(Connection);

impl Shortcut {
    pub fn start() -> Option<Self> {
        let bus = Connection::session().ok()?;
        let monitor = Self(bus.clone());
        std::thread::spawn(move || {
            let _ = listen(&bus);
        });
        Some(monitor)
    }
}

impl Drop for Shortcut {
    fn drop(&mut self) {
        let _ = self.0.clone().close();
    }
}

fn listen(bus: &Connection) -> Result<()> {
    let p = proxy(bus, SHORTCUTS)?;
    let path = session(&p)?;
    let mut signals = p.receive_signal("Activated").map_err(error)?;
    let opts =
        Options::from([("description", Value::from("Stop Openfall")), ("preferred_trigger", Value::from("CTRL+ALT+Escape"))]);
    request(&p, "BindShortcuts", &(&path, vec![("stop", opts)], over(), Options::new()))?;
    for msg in &mut signals {
        let (session, id, _, _): (OwnedObjectPath, String, u64, Props) = msg.body().deserialize().map_err(error)?;
        if session == path && id == "stop" {
            crate::ui::show::stop();
        }
    }
    Ok(())
}

#[test]
fn rejects_desktops_and_ambiguous_streams() {
    let stream = |kind: u32| {
        (
            7,
            Props::from([
                ("source_type".into(), OwnedValue::from(kind)),
                ("size".into(), OwnedValue::try_from(Value::from((640i32, 480i32))).unwrap()),
            ]),
        )
    };
    assert_eq!(window_stream(vec![stream(2)]).unwrap(), (7, (640, 480)));
    assert!(window_stream(vec![stream(1)]).is_err());
    assert!(window_stream(vec![stream(2), stream(2)]).is_err());
    assert!(window_stream(vec![(7, Props::new())]).is_err());
}

pub(crate) struct RecordingSource {
    session: Option<(Connection, OwnedObjectPath)>,
    pub pipe: Option<OwnedFd>,
    pub source: Vec<String>,
    pub xid: Option<u32>,
}
impl Drop for RecordingSource {
    fn drop(&mut self) {
        if let Some((bus, path)) = &self.session {
            if let Ok(p) = Proxy::new(bus, SERVICE, path.as_str(), "org.freedesktop.portal.Session") {
                let _ = p.call_noreply("Close", &());
            }
        }
    }
}

pub(crate) fn recording_source(
    window: bool,
    pipewire: bool,
    ximage: bool,
    stopped: &dyn Fn() -> bool,
) -> Result<RecordingSource> {
    let unavailable = "Install a ScreenCast portal and GStreamer with PipeWire, or GStreamer X11 on X11.";
    let fallback = || {
        if super::wayland() || !ximage || std::env::var_os("DISPLAY").is_none() {
            return Err(unavailable.into());
        }
        let mut source = vec!["ximagesrc".into(), "show-pointer=true".into(), "use-damage=false".into()];
        let xid = if window {
            let (active, list) = super::x11::arrange_windows().ok_or("No window to record.")?;
            let id = list.iter().find(|w| Some(w.0) == active).or(list.first()).ok_or("No window to record.")?.0;
            source.push(format!("xid={id}"));
            Some(id)
        } else {
            None
        };
        Ok(RecordingSource { source, xid, session: None, pipe: None })
    };
    let Ok(bus) = Connection::session() else { return fallback() };
    let Ok(cast) = proxy(&bus, CAST) else { return fallback() };
    let Ok(types) = cast.get_property::<u32>("AvailableSourceTypes") else { return fallback() };
    if !pipewire {
        return Err(unavailable.into());
    }
    let kind = if window { 2u32 } else { 1 };
    if types & kind == 0 {
        return Err("This portal cannot share that source.".into());
    }
    let opts = Options::from([("session_handle_token", Value::from("openfall_movie"))]);
    let mut props = request_until(&cast, "CreateSession", &(opts,), stopped)?;
    let path = String::try_from(props.remove("session_handle").ok_or(ERROR)?).map_err(error)?;
    let path = OwnedObjectPath::try_from(path).map_err(error)?;
    let mut input = RecordingSource { session: Some((bus.clone(), path.clone())), pipe: None, source: vec![], xid: None };
    let mut options = Options::from([("types", Value::from(kind)), ("multiple", Value::from(false))]);
    if cast.get_property::<u32>("AvailableCursorModes").unwrap_or(0) & 2 != 0 {
        options.insert("cursor_mode", Value::from(2u32));
    }
    request_until(&cast, "SelectSources", &(&path, options), stopped)?;
    let mut props = request_until(&cast, "Start", &(&path, over(), Options::new()), stopped)?;
    let streams = Vec::<(u32, Props)>::try_from(props.remove("streams").ok_or(ERROR)?).map_err(error)?;
    let [(node, mut info)] = <[_; 1]>::try_from(streams).map_err(|_| "Choose one source.")?;
    let actual = info.remove("source_type").and_then(|v| u32::try_from(v).ok());
    if actual.is_some_and(|v| v != kind) || window && actual.is_none() {
        return Err("Couldn’t verify the selected window.".into());
    }
    let fd: zbus::zvariant::OwnedFd = cast.call("OpenPipeWireRemote", &(&path, Options::new())).map_err(error)?;
    input.pipe = Some(fd.into());
    input.source = vec!["pipewiresrc".into(), "fd=0".into(), format!("path={node}")];
    Ok(input)
}
