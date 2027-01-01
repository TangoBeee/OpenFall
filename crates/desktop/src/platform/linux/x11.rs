use super::{on_workspace, poll_until_fits, same_place, Result, Rgb};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        composite::{ConnectionExt as _, Redirect},
        screensaver,
        xfixes::ConnectionExt as _,
        xinput::{ConnectionExt as _, EventMask, KeyEventFlags, XIEventMask},
        xproto::{AtomEnum, CreateWindowAux, PropMode, WindowClass, ButtonPressEvent, ButtonReleaseEvent, ClientMessageEvent, ConnectionExt as _, EventMask as Mask, ImageFormat, ImageOrder, KeyButMask, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT},
        xtest::ConnectionExt as _,
        Event,
    },
    rust_connection::RustConnection,
};

pub fn keycode(sym: u32) -> Option<i32> {
    let (c, _) = x11rb::connect(None).ok()?;
    let setup = c.setup();
    let first = setup.min_keycode;
    let keys = c.get_keyboard_mapping(first, setup.max_keycode - first + 1).ok()?.reply().ok()?;
    keys.keysyms.chunks(keys.keysyms_per_keycode.max(1) as usize)
        .position(|row| row[0] == sym).map(|i| first as i32 + i as i32)
}

/// When something was last copied, by the clock of the display, and nothing of what it was.
pub fn copied_at() -> Option<isize> {
    use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};
    let (c, screen) = x11rb::connect(None).ok()?;
    let atom = |name: &[u8]| Some(c.intern_atom(false, name).ok()?.reply().ok()?.atom);
    let (clipboard, stamp, here) = (atom(b"CLIPBOARD")?, atom(b"TIMESTAMP")?, atom(b"OPENFALL_COPIED")?);
    let id = c.generate_id().ok()?;
    c.create_window(0, id, c.setup().roots[screen].root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new()).ok()?;
    if c.get_selection_owner(clipboard).ok()?.reply().ok()?.owner == 0 { return Some(0); }
    c.convert_selection(id, clipboard, stamp, here, x11rb::CURRENT_TIME).ok()?;
    c.flush().ok()?;
    let end = Instant::now() + Duration::from_millis(150);
    while Instant::now() < end {
        match c.poll_for_event().ok()? {
            Some(Event::SelectionNotify(e)) if e.property == 0 => return None,
            Some(Event::SelectionNotify(_)) => return c.get_property(true, id, here, AtomEnum::ANY, 0, 1).ok()?.reply().ok()?.value32()?.next().map(|t| t as isize),
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    None
}

/// The picture of a window, and where on the screen it is: without the frame around it, which the app
/// may count in `rect`.
pub fn capture(pid: u32, title: &str, rect: [f64; 4]) -> Result<(Rgb, [f64; 4])> {
    pixels(pid, title, rect).ok_or_else(|| "Cannot isolate this X11 window. Check XComposite and window bounds.".into())
}

pub fn window_id(pid: u32, title: &str, rect: [f64; 4]) -> Option<u32> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[screen].root;
    window(&c, root, pid, title, Some(rect)).map(|(id, _)| id)
}

/// Capture an X11 window by its XID for window watching: returns (rgb, rect, app_name, title).
pub fn capture_id(id: u32) -> Option<(Rgb, [f64; 4], String, String)> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[screen].root;
    c.composite_query_version(0, 4).ok()?.reply().ok()?;
    let attr = c.get_window_attributes(id).ok()?.reply().ok()?;
    if attr.map_state != x11rb::protocol::xproto::MapState::VIEWABLE { return None; }
    let geom = c.get_geometry(id).ok()?.reply().ok()?;
    let (w, h) = (geom.width, geom.height);
    if w == 0 || h == 0 { return None; }
    let pos = c.translate_coordinates(id, root, 0, 0).ok()?.reply().ok()?;
    let rect = [pos.dst_x as f64, pos.dst_y as f64, w as f64, h as f64];
    let intern = |name: &[u8]| c.intern_atom(false, name).ok().and_then(|q| q.reply().ok()).map_or(0, |r| r.atom);
    let wm_name = intern(b"_NET_WM_NAME");
    let utf8 = intern(b"UTF8_STRING");
    let title = (wm_name != 0 && utf8 != 0)
        .then(|| c.get_property(false, id, wm_name, utf8, 0, 4096).ok()?.reply().ok())
        .flatten()
        .map(|p| String::from_utf8_lossy(&p.value).into_owned())
        .unwrap_or_default();
    let app_name = window_app_name(&c, id);
    c.composite_redirect_window(id, Redirect::AUTOMATIC).ok()?.check().ok()?;
    let pixmap = c.generate_id().ok()?;
    c.composite_name_window_pixmap(id, pixmap).ok()?.check().ok()?;
    let image = c.get_image(ImageFormat::Z_PIXMAP, pixmap, 0, 0, w, h, u32::MAX).ok()?.reply().ok()?;
    if !matches!(image.depth, 24 | 32)
        || c.setup().image_byte_order != ImageOrder::LSB_FIRST
        || image.data.len() != w as usize * h as usize * 4
    {
        return None;
    }
    Some((Rgb::from_bgra(w.into(), h.into(), &image.data)?, rect, app_name, title))
}

// Name the redirected backing pixmap. Reading an obscured window directly
// can return undefined pixels. Closing this connection releases the pixmap.
fn pixels(pid: u32, title: &str, rect: [f64; 4]) -> Option<(Rgb, [f64; 4])> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[screen].root;
    c.composite_query_version(0, 4).ok()?.reply().ok()?;
    let (id, at) = window(&c, root, pid, title, Some(rect))?;
    // Reparenting window managers may only redirect the enclosing frame.
    c.composite_redirect_window(id, Redirect::AUTOMATIC).ok()?.check().ok()?;
    let pixmap = c.generate_id().ok()?;
    c.composite_name_window_pixmap(id, pixmap).ok()?.check().ok()?;
    let (w, h) = (at[2] as u16, at[3] as u16);
    let image = c.get_image(ImageFormat::Z_PIXMAP, pixmap, 0, 0, w, h, u32::MAX).ok()?.reply().ok()?;
    if window(&c, root, pid, title, Some(rect))? != (id, at) {
        return None;
    }
    if !matches!(image.depth, 24 | 32)
        || c.setup().image_byte_order != ImageOrder::LSB_FIRST
        || image.data.len() != w as usize * h as usize * 4
    {
        return None;
    }
    Some((Rgb::from_bgra(w.into(), h.into(), &image.data)?, at))
}

/// Send a left click to an X11 window without moving the real pointer.
/// Fails with NO_BACKGROUND if X11 cannot deliver it; the caller checks whether the screen changed.
pub fn background_click(pid: u32, title: &str, rect: [f64; 4], x: i32, y: i32) -> Result<()> {
    let (c, screen) = x11rb::connect(None).map_err(|_| super::NO_BACKGROUND)?;
    let root = c.setup().roots[screen].root;
    let (mut target, _) = window(&c, root, pid, title, Some(rect)).ok_or(super::NO_BACKGROUND)?;
    let (rx, ry) = (i16::try_from(x).map_err(|_| super::NO_BACKGROUND)?, i16::try_from(y).map_err(|_| super::NO_BACKGROUND)?);
    if let Some(top) = cover_at(&c, root, target, rx, ry)? {
        return Err(super::super::covered(&covering_name(&c, top, rx, ry, root)));
    }
    let mut tr = c.translate_coordinates(root, target, rx, ry).map_err(|_| super::NO_BACKGROUND)?
        .reply().map_err(|_| super::NO_BACKGROUND)?;
    for _ in 0..16 {
        if tr.child == 0 { break; }
        let next = tr.child;
        let Ok(cookie) = c.translate_coordinates(root, next, rx, ry) else { break };
        let Ok(reply) = cookie.reply() else { break };
        target = next;
        tr = reply;
    }
    let press = ButtonPressEvent {
        response_type: BUTTON_PRESS_EVENT,
        detail: 1,
        sequence: 0,
        time: x11rb::CURRENT_TIME,
        root,
        event: target,
        child: 0,
        root_x: rx,
        root_y: ry,
        event_x: tr.dst_x,
        event_y: tr.dst_y,
        state: KeyButMask::default(),
        same_screen: true,
    };
    c.send_event(false, target, Mask::BUTTON_PRESS, press).map_err(|_| super::NO_BACKGROUND)?
        .check().map_err(|_| super::NO_BACKGROUND)?;
    std::thread::sleep(Duration::from_millis(30));
    let release = ButtonReleaseEvent {
        response_type: BUTTON_RELEASE_EVENT,
        detail: 1,
        sequence: 0,
        time: x11rb::CURRENT_TIME,
        root,
        event: target,
        child: 0,
        root_x: rx,
        root_y: ry,
        event_x: tr.dst_x,
        event_y: tr.dst_y,
        state: KeyButMask::BUTTON1,
        same_screen: true,
    };
    c.send_event(false, target, Mask::BUTTON_RELEASE, release).map_err(|_| super::NO_BACKGROUND)?
        .check().map_err(|_| super::NO_BACKGROUND)?;
    Ok(())
}

/// Ask the window manager to bring a window to the front, the way a task bar does.
/// https://specifications.freedesktop.org/wm-spec/latest/ar01s03.html (_NET_ACTIVE_WINDOW)
pub fn raise(pid: u32, title: &str) -> Option<()> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[screen].root;
    let (id, _) = window(&c, root, pid, title, None)?;
    let active = c.intern_atom(true, b"_NET_ACTIVE_WINDOW").ok()?.reply().ok()?.atom;
    request_front(&c, root, active, id)
}

fn request_front(c: &impl Connection, root: u32, active: u32, id: u32) -> Option<()> {
    let ask = ClientMessageEvent::new(32, id, active, [2u32, 0, 0, 0, 0]);
    c.send_event(false, root, Mask::SUBSTRUCTURE_REDIRECT | Mask::SUBSTRUCTURE_NOTIFY, ask).ok()?.check().ok()
}

pub(super) fn keep_front(app: Option<&str>, launch: impl FnOnce() -> Result<()>) -> Result<()> {
    let _turn = crate::engine::acting_lock::focus(false)?;
    let missing = "Could not identify the front window.";
    let (c, screen) = x11rb::connect(None).map_err(|_| missing)?;
    let root = c.setup().roots[screen].root;
    let active = c.intern_atom(true, b"_NET_ACTIVE_WINDOW").ok().and_then(|q| q.reply().ok()).map(|r| r.atom).filter(|&a| a != 0).ok_or(missing)?;
    let current = || c.get_property(false, root, active, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?.value32()?.next().filter(|&id| id != 0);
    let browser = app.map(str::to_owned).or_else(super::default_browser_os);
    let front = current().ok_or(missing)?;
    launch()?;
    let end = Instant::now() + Duration::from_millis(1200);
    while Instant::now() < end && !crate::ui::show::stopped() {
        if let Some(now) = current().filter(|&id| id != front) {
            let name = window_app_name(&c, now);
            let expected = browser.as_ref().is_some_and(|b| {
                name.eq_ignore_ascii_case(b) || super::also_called(b).iter().any(|n| name.eq_ignore_ascii_case(n))
            });
            if !expected || request_front(&c, root, active, front).is_none() { break; }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if current() == Some(front) { Ok(()) }
    else { Err("The page was opened, but the original window could not be kept in front.".into()) }
}

/// Ask the window manager to close every top-level X11 window belonging to `pid`.
/// Never kills the process; apps with unsaved work stay open with their prompt.
pub fn close_pid(pid: u32) -> Option<usize> {
    if pid == 0 { return None; }
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[screen].root;
    let list = c.intern_atom(true, b"_NET_CLIENT_LIST").ok()?.reply().ok()?.atom;
    let wm_pid = c.intern_atom(true, b"_NET_WM_PID").ok()?.reply().ok()?.atom;
    let close = c.intern_atom(true, b"_NET_CLOSE_WINDOW").ok()?.reply().ok()?.atom;
    if list == 0 || wm_pid == 0 || close == 0 { return None; }
    let clients = c.get_property(false, root, list, AtomEnum::WINDOW, 0, 4096).ok()?.reply().ok()?;
    let mut sent = 0usize;
    for id in clients.value32()? {
        if id == root { continue; }
        let Some(p) = c.get_property(false, id, wm_pid, AtomEnum::CARDINAL, 0, 1).ok().and_then(|q| q.reply().ok()) else { continue };
        if p.value32().and_then(|mut v| v.next()) != Some(pid) { continue; }
        let ask = ClientMessageEvent::new(32, id, close, [0u32, 2, 0, 0, 0]);
        if c.send_event(false, root, Mask::SUBSTRUCTURE_REDIRECT | Mask::SUBSTRUCTURE_NOTIFY, ask).ok().and_then(|q| q.check().ok()).is_some() {
            sent += 1;
        }
    }
    (sent > 0).then_some(sent)
}

pub fn untouched() -> Option<Duration> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let info = screensaver::query_info(&c, c.setup().roots[screen].root).ok()?.reply().ok()?;
    Some(Duration::from_millis(info.ms_since_user_input.into()))
}
pub fn only_clicks(id: u32, [x, y, w, h]: [i16; 4]) -> Option<()> {
    use x11rb::protocol::{shape::SK, xfixes::ConnectionExt as _};
    let (c, _) = x11rb::connect(None).ok()?;
    c.xfixes_query_version(5, 0).ok()?.reply().ok()?;
    let part = c.generate_id().ok()?;
    c.xfixes_create_region(part, &[x11rb::protocol::xproto::Rectangle { x, y, width: w.max(1) as u16, height: h.max(1) as u16 }]).ok()?;
    let done = c.xfixes_set_window_shape_region(id, SK::INPUT, 0, 0, part).ok()?.check();
    done.ok()
}
/// Says before a window is seen that it floats above the others and is no app of its own. Asked later, GNOME has already
/// put it behind the window in front and tells the person about it.
pub fn floats(id: u32) -> Option<()> {
    let (c, _) = x11rb::connect(None).ok()?;
    let atom = |name: &[u8]| Some(c.intern_atom(false, name).ok()?.reply().ok()?.atom);
    let is = [atom(b"_NET_WM_STATE_ABOVE")?, atom(b"_NET_WM_STATE_SKIP_TASKBAR")?, atom(b"_NET_WM_STATE_SKIP_PAGER")?];
    let said = x11rb::wrapper::ConnectionExt::change_property32(&c, PropMode::REPLACE, id, atom(b"_NET_WM_STATE")?, AtomEnum::ATOM, &is).ok()?.check();
    said.ok()
}
/// The window of the island, which may be that of another process.
pub fn island() -> Option<u32> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let atom = |name: &[u8]| Some(c.intern_atom(false, name).ok()?.reply().ok()?.atom);
    let (state, above) = (atom(b"_NET_WM_STATE")?, atom(b"_NET_WM_STATE_ABOVE")?);
    let get = |id: u32, name: u32| c.get_property(false, id, name, AtomEnum::ANY, 0, 1024).ok()?.reply().ok();
    let all: Vec<u32> = get(c.setup().roots[screen].root, atom(b"_NET_CLIENT_LIST")?)?.value32()?.collect();
    all.into_iter().find(|&id| get(id, AtomEnum::WM_NAME.into()).is_some_and(|n| n.value == b"Openfall")
        && get(id, state).and_then(|s| Some(s.value32()?.any(|a| a == above))).unwrap_or(false))
}
/// Gives the keyboard from our window `own` back to the window that had it before. True once it is there.
pub fn give_back(own: u32) -> Option<bool> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[screen].root;
    let atom = |name: &[u8]| Some(c.intern_atom(false, name).ok()?.reply().ok()?.atom);
    let active = atom(b"_NET_ACTIVE_WINDOW")?;
    let front = || Some(c.get_property(false, root, active, AtomEnum::ANY, 0, 1).ok()?.reply().ok()?.value32()?.next().unwrap_or(0));
    if front()? != own { return Some(true); }
    let until = |done: &dyn Fn(u32) -> bool| {
        let end = Instant::now() + Duration::from_millis(150);
        loop {
            if front().is_some_and(done) { return true; }
            if Instant::now() > end { return false; }
            std::thread::sleep(Duration::from_millis(3));
        }
    };
    if !super::wayland() {
        let before = arrange_windows()?.1.first()?.0;
        request_front(&c, root, active, before)?;
        c.flush().ok()?;
        return Some(until(&|w| w == before));
    }
    // Beside Wayland most windows are not known here, but the desktop knows who was last. It asks itself that when
    // the window with the keyboard goes away: one that nobody sees takes it and goes, while ours says that they want none:
    // all that float above the others. The settings are a window like any other.
    let (state, above, mask) = (atom(b"_NET_WM_STATE")?, atom(b"_NET_WM_STATE_ABOVE")?, !c.setup().resource_id_mask);
    let list = |id: u32, name: u32| Some(c.get_property(false, id, name, AtomEnum::ANY, 0, 1024).ok()?.reply().ok()?.value32()?.collect::<Vec<_>>());
    let ours: Vec<u32> = list(root, atom(b"_NET_CLIENT_LIST")?)?.into_iter()
        .filter(|&id| id == own || id & mask == own & mask && list(id, state).is_some_and(|s| s.contains(&above))).collect();
    let wants = |yes: u32| ours.iter().all(|&id| x11rb::wrapper::ConnectionExt::change_property32(&c, PropMode::REPLACE, id, AtomEnum::WM_HINTS, AtomEnum::WM_HINTS, &[1, yes, 0, 0, 0, 0, 0, 0, 0]).is_ok());
    let small = c.generate_id().ok()?;
    c.create_window(0, small, root, -20, -20, 1, 1, 0, WindowClass::COPY_FROM_PARENT, 0, &CreateWindowAux::new()).ok()?;
    for (name, kind, words) in [
        (atom(b"_NET_WM_WINDOW_TYPE")?, AtomEnum::ATOM.into(), vec![atom(b"_NET_WM_WINDOW_TYPE_UTILITY")?]),
        (atom(b"_NET_WM_WINDOW_OPACITY")?, AtomEnum::CARDINAL.into(), vec![0]),
        (atom(b"_MOTIF_WM_HINTS")?, atom(b"_MOTIF_WM_HINTS")?, vec![2, 0, 0, 0, 0]),
        (state, AtomEnum::ATOM.into(), vec![atom(b"_NET_WM_STATE_SKIP_TASKBAR")?, atom(b"_NET_WM_STATE_SKIP_PAGER")?]),
        (AtomEnum::WM_HINTS.into(), AtomEnum::WM_HINTS.into(), vec![1, 1, 0, 0, 0, 0, 0, 0, 0]),
    ] {
        let kind: u32 = kind;
        x11rb::wrapper::ConnectionExt::change_property32(&c, PropMode::REPLACE, small, name, kind, &words).ok()?;
    }
    if !wants(0) { return None; }
    let _ = c.map_window(small);
    let _ = request_front(&c, root, active, small);
    let _ = c.flush();
    let taken = until(&|w| w == small);
    let _ = c.destroy_window(small);
    let _ = c.flush();
    let gone = taken && until(&|w| w != small && w != own);
    wants(1);
    c.get_input_focus().ok()?.reply().ok()?;
    Some(gone)
}
/// Tells the desktop that an app is being started now because the person asked for it. An app that is started with
/// the name this gives comes to the front with the keyboard. Without it GNOME leaves it behind and only says that it is ready.
/// https://specifications.freedesktop.org/startup-notification-spec/latest/
pub fn starting(app: &std::path::Path) -> Option<String> {
    // GNOME acts only on one that says which app it is, by its desktop file.
    let app = app.to_str().filter(|a| a.ends_with(".desktop") && !a.contains(['"', '\\', '\n']))?;
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[screen].root;
    let own = c.generate_id().ok()?;
    let look = CreateWindowAux::new().override_redirect(1).event_mask(Mask::PROPERTY_CHANGE);
    c.create_window(0, own, root, -100, -100, 1, 1, 0, WindowClass::COPY_FROM_PARENT, 0, &look).ok()?;
    // The time of the X server: each change of a property tells it.
    x11rb::wrapper::ConnectionExt::change_property8(&c, PropMode::APPEND, own, AtomEnum::WM_NAME, AtomEnum::STRING, b"o").ok()?;
    c.flush().ok()?;
    let end = Instant::now() + Duration::from_millis(300);
    let time = loop {
        match c.poll_for_event().ok()? {
            Some(Event::PropertyNotify(e)) => break e.time,
            Some(_) => {}
            None if Instant::now() > end => return None,
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    };
    let id = format!("openfall-{}-{}_TIME{time}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let first = c.intern_atom(false, b"_NET_STARTUP_INFO_BEGIN").ok()?.reply().ok()?.atom;
    let rest = c.intern_atom(false, b"_NET_STARTUP_INFO").ok()?.reply().ok()?.atom;
    let words = format!("new: ID=\"{id}\" NAME=\"App\" SCREEN=\"{screen}\" DESCRIPTION=\"Starting\" APPLICATION_ID=\"{app}\"\0");
    for (n, part) in words.as_bytes().chunks(20).enumerate() {
        let mut data = [0u8; 20];
        data[..part.len()].copy_from_slice(part);
        c.send_event(false, root, Mask::PROPERTY_CHANGE, ClientMessageEvent::new(8, own, if n == 0 { first } else { rest }, data)).ok()?;
    }
    // All of it has to be there before the window goes away.
    c.get_input_focus().ok()?.reply().ok()?;
    Some(id)
}
pub fn pointer_at() -> Option<[f64; 2]> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let p = c.query_pointer(c.setup().roots[screen].root).ok()?.reply().ok()?;
    p.same_screen.then_some([p.root_x.into(), p.root_y.into()])
}

pub fn work_area() -> Option<[f64; 4]> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let area = c.intern_atom(true, b"_NET_WORKAREA").ok()?.reply().ok()?.atom;
    if area == 0 { return None; }
    let r = c.get_property(false, c.setup().roots[screen].root, area, AtomEnum::CARDINAL, 0, 4).ok()?.reply().ok()?;
    let area: Vec<f64> = r.value32()?.map(f64::from).collect();
    area.try_into().ok()
}

/// Where on the screen the window of a process with this title is.
pub fn place(pid: u32, title: &str) -> Option<[f64; 4]> {
    let (c, screen) = x11rb::connect(None).ok()?;
    Some(window(&c, c.setup().roots[screen].root, pid, title, None)?.1)
}

/// The one window of a process with this title and, where that is known, at this place. And where its
/// inside is.
fn window(c: &impl Connection, root: u32, pid: u32, title: &str, rect: Option<[f64; 4]>) -> Option<(u32, [f64; 4])> {
    let atom = |name| Some(c.intern_atom(true, name).ok()?.reply().ok()?.atom);
    let list = atom(b"_NET_CLIENT_LIST")?;
    let process = atom(b"_NET_WM_PID")?;
    let name = atom(b"_NET_WM_NAME")?;
    let utf8 = atom(b"UTF8_STRING")?;
    let extents = atom(b"_NET_FRAME_EXTENTS")?;
    let clients = c.get_property(false, root, list, AtomEnum::WINDOW, 0, 4096).ok()?.reply().ok()?;
    let matches = |id| {
        let p = c.get_property(false, id, process, AtomEnum::CARDINAL, 0, 1).ok()?.reply().ok()?;
        if pid == 0 || p.value32()?.next()? != pid || id == root {
            return None;
        }
        let t = c.get_property(false, id, name, utf8, 0, 4096).ok()?.reply().ok()?;
        let g = c.get_geometry(id).ok()?.reply().ok()?;
        let at = c.translate_coordinates(id, root, 0, 0).ok()?.reply().ok()?;
        // Left, right, top, bottom. Nothing where no window manager puts a frame around it.
        let frame = (extents != 0).then(|| c.get_property(false, id, extents, AtomEnum::CARDINAL, 0, 4).ok()?.reply().ok())
            .flatten().and_then(|f| f.value32()?.map(f64::from).collect::<Vec<_>>().try_into().ok()).unwrap_or([0.; 4]);
        let client = [at.dst_x as f64, at.dst_y as f64, g.width as f64, g.height as f64];
        (t.bytes_after == 0
            && t.value == title.as_bytes()
            && g.border_width == 0
            && rect.is_none_or(|r| same_place(client, frame, r)))
            .then_some((id, client))
    };
    let mut candidates = clients.value32()?.filter_map(matches);
    let id = candidates.next()?;
    if candidates.next().is_some() || clients.bytes_after != 0 {
        return None;
    }
    Some(id)
}

// The isolated frame cannot show an overlapping app. Check the actual
// topmost root child at the click point, allowing for WM reparenting.
pub(super) fn covered_by(pid: u32, title: &str, rect: [f64; 4], x: i16, y: i16) -> Option<String> {
    let check = || {
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots[screen].root;
        let id = window(&c, root, pid, title, Some(rect))?.0;
        Some(cover_at(&c, root, id, x, y).ok()?.map(|top| covering_name(&c, top, x, y, root)))
    };
    check().unwrap_or_else(|| Some(String::new()))
}

fn cover_at(c: &impl Connection, root: u32, mut id: u32, x: i16, y: i16) -> Result<Option<u32>> {
    let check = || "Could not find the window under that point.".to_owned();
    let top = c.translate_coordinates(root, root, x, y).map_err(|_| check())?.reply().map_err(|_| check())?.child;
    for _ in 0..16 {
        if id == top { return Ok(None); }
        id = c.query_tree(id).map_err(|_| check())?.reply().map_err(|_| check())?.parent;
        if id == root { break; }
    }
    Ok(Some(top))
}

fn covering_name(c: &impl Connection, mut id: u32, x: i16, y: i16, root: u32) -> String {
    for _ in 0..16 {
        if id == 0 { break; }
        let name = window_app_name(c, id);
        if !name.is_empty() { return name; }
        let child = c.translate_coordinates(root, id, x, y).ok().and_then(|q| q.reply().ok()).map(|r| r.child);
        id = child.unwrap_or(0);
    }
    String::new()
}

/// One window for as long as live control has it. All goes through a single connection: a look or a
/// press many times a second leaves no time for finding the window again.
pub struct Held {
    c: RustConnection,
    root: u32,
    id: u32,
    active: u32,
    /// The inside of the window on the screen.
    pub at: [f64; 4],
    /// What the keys write, from the first one on, so many for each.
    keys: (u8, usize, Vec<u32>),
}

impl Held {
    pub fn new(pid: u32, title: &str, rect: [f64; 4]) -> Option<Self> {
        let (c, screen) = x11rb::connect(None).ok()?;
        let (root, first, last) = { let s = c.setup(); (s.roots[screen].root, s.min_keycode, s.max_keycode) };
        c.composite_query_version(0, 4).ok()?.reply().ok()?;
        c.xtest_get_version(2, 2).ok()?.reply().ok()?;
        c.xfixes_query_version(4, 0).ok()?.reply().ok()?;
        let (id, at) = window(&c, root, pid, title, Some(rect))?;
        c.composite_redirect_window(id, Redirect::AUTOMATIC).ok()?.check().ok()?;
        let active = c.intern_atom(true, b"_NET_ACTIVE_WINDOW").ok()?.reply().ok()?.atom;
        let map = c.get_keyboard_mapping(first, last - first + 1).ok()?.reply().ok()?;
        Some(Self { root, id, active, at, keys: (first, map.keysyms_per_keycode.max(1) as usize, map.keysyms), c })
    }
    /// The part of the window at `x`, `y` from its corner, as BGRA rows, whatever lies over it.
    pub fn picture(&self, x: i16, y: i16, w: u16, h: u16) -> Option<Vec<u8>> {
        let pixmap = self.c.generate_id().ok()?;
        // What goes wrong here shows in the answer to the question after it.
        self.c.composite_name_window_pixmap(self.id, pixmap).ok()?.ignore_error();
        let image = self.c.get_image(ImageFormat::Z_PIXMAP, pixmap, x, y, w, h, u32::MAX).ok()?;
        self.c.free_pixmap(pixmap).ok()?.ignore_error();
        let image = image.reply().ok()?;
        (matches!(image.depth, 24 | 32) && self.c.setup().image_byte_order == ImageOrder::LSB_FIRST
            && image.data.len() == w as usize * h as usize * 4).then_some(image.data)
    }
    pub fn front(&self) -> bool {
        let now = self.c.get_property(false, self.root, self.active, AtomEnum::WINDOW, 0, 1).ok().and_then(|q| q.reply().ok());
        now.is_some_and(|p| p.value32().and_then(|mut v| v.next()) == Some(self.id))
    }
    pub fn bring_front(&self) -> bool {
        if self.front() { return true; }
        let ask = ClientMessageEvent::new(32, self.id, self.active, [2u32, 0, 0, 0, 0]);
        if self.c.send_event(false, self.root, Mask::SUBSTRUCTURE_REDIRECT | Mask::SUBSTRUCTURE_NOTIFY, ask).ok().and_then(|c| c.check().ok()).is_none() {
            return false;
        }
        for _ in 0..10 {
            if self.front() { return true; }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.front()
    }
    /// Where its inside is now. None once it is closed.
    pub fn place(&self) -> Option<[f64; 4]> {
        let (size, at) = (self.c.get_geometry(self.id).ok()?, self.c.translate_coordinates(self.id, self.root, 0, 0).ok()?);
        let (size, at) = (size.reply().ok()?, at.reply().ok()?);
        Some([at.dst_x as f64, at.dst_y as f64, size.width as f64, size.height as f64])
    }
    /// Is it this window that is seen, and would be clicked, at this place of the screen?
    pub fn covered_by(&self, x: i16, y: i16) -> Option<String> {
        match cover_at(&self.c, self.root, self.id, x, y) {
            Ok(None) => None,
            Ok(Some(id)) => Some(covering_name(&self.c, id, x, y, self.root)),
            Err(_) => Some(String::new()),
        }
    }
    pub fn raise_for_pointer(&self) {
        if request_front(&self.c, self.root, self.active, self.id).is_some() {
            std::thread::sleep(Duration::from_millis(80));
        }
    }
    pub fn pointer(&self) -> Option<(i16, i16)> {
        let p = self.c.query_pointer(self.root).ok()?.reply().ok()?;
        p.same_screen.then_some((p.root_x, p.root_y))
    }
    /// Does the app hide the pointer? Games do that when they turn the view with it.
    pub fn no_pointer(&self) -> bool {
        self.c.xfixes_get_cursor_image().ok().and_then(|q| q.reply().ok()).is_some_and(|i| i.cursor_image.iter().all(|p| p >> 24 == 0))
    }
    /// The key that writes this: by itself where there is one, or else together with others.
    pub fn code(&self, sym: u32) -> Option<u8> {
        let (first, each, syms) = &self.keys;
        let at = syms.chunks(*each).position(|k| k[0] == sym).or_else(|| syms.chunks(*each).position(|k| k.contains(&sym)))?;
        first.checked_add(at.try_into().ok()?)
    }
    /// One event of a keyboard or mouse: a key goes down (2) or up (3), a button (4, 5), or the pointer
    /// moves (6), to a place or by so much (1).
    pub fn send(&self, kind: u8, detail: u8, (x, y): (i16, i16)) -> Result<()> {
        let root = if kind == 6 && detail == 0 { self.root } else { x11rb::NONE };
        let sent = self.c.xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, root, x, y, 0).map(|c| c.ignore_error()).is_ok() && self.c.flush().is_ok();
        if sent { Ok(()) } else { Err("The X server took no input".into()) }
    }
}

/// When the person last did something, and when they last pressed a key or a button.
#[derive(Default)]
pub struct Theirs { any: Option<Instant>, press: Option<Instant> }

pub struct Monitor {
    listener: std::thread::JoinHandle<()>,
    last: Arc<Mutex<Theirs>>,
}

impl Monitor {
    pub fn start() -> Self {
        let last = Arc::new(Mutex::new(Theirs::default()));
        let weak = Arc::downgrade(&last);
        let listener = std::thread::spawn(move || {
            let _ = listen(weak);
        });
        Self { last, listener }
    }

    pub fn idle(&self) -> Option<Duration> {
        if !self.listener.is_finished() {
            return self.last.lock().ok()?.any.map(|last| last.elapsed());
        }
        // Also works on older servers without XI2.
        untouched()
    }
    /// Tells whether they pressed something after a moment. None where the X server does not say whose
    /// key it was.
    pub fn presses(&self) -> Option<impl Fn(Instant) -> bool + Send> {
        let last = self.last.clone();
        (!self.listener.is_finished()).then_some(move |since| last.lock().map_or(true, |l| l.press.is_some_and(|t| t > since)))
    }
}

fn listen(last: std::sync::Weak<Mutex<Theirs>>) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let (c, screen) = x11rb::connect(None)?;
    let setup = c.setup();
    let root = setup.roots[screen].root;
    c.xinput_xi_query_version(2, 1)?.reply()?;
    let devices = c.xinput_xi_query_device(0u16)?.reply()?.infos;
    let synthetic = |id| devices.iter().any(|d| d.deviceid == id && d.name.windows(5).any(|s| s == b"XTEST"));
    let keys = c.get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1)?.reply()?;
    let escape = keys
        .keysyms
        .chunks(keys.keysyms_per_keycode as usize)
        .position(|k| k[0] == 0xff1b)
        .map(|i| i as u32 + setup.min_keycode as u32);
    let mask = XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_MOTION;
    c.xinput_xi_select_events(root, &[EventMask { deviceid: 1, mask: vec![mask] }])?.check()?;
    let mut previous = None;
    while last.strong_count() != 0 {
        let Some(event) = c.poll_for_event()? else {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        };
        let (source, press, esc, time) = match event {
            Event::XinputRawKeyPress(k) => {
                let fresh = u32::from(k.flags) & u32::from(KeyEventFlags::KEY_REPEAT) == 0;
                (k.sourceid, fresh, fresh && Some(k.detail) == escape, k.time)
            }
            Event::XinputRawButtonPress(b) => (b.sourceid, true, false, b.time),
            Event::XinputRawMotion(m) => (m.sourceid, false, false, m.time),
            _ => continue,
        };
        if synthetic(source) {
            continue;
        }
        let Some(last) = last.upgrade() else { break };
        let now = Some(Instant::now());
        { let mut last = last.lock().unwrap(); last.any = now; if press { last.press = now; } }
        if esc && crate::ui::show::double_escape(&mut previous, time) {
            crate::ui::show::stop();
        }
    }
    Ok(())
}

/// Words that are typed while Ctrl or Alt is held for typing by voice would be shortcuts. Says whether one was held.
pub(super) fn hands_off() -> bool {
    use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};
    let Ok((c, screen)) = x11rb::connect(None) else { return false };
    let root = c.setup().roots[screen].root;
    let mut held = false;
    let began = std::time::Instant::now();
    // Control, Alt and Super.
    while began.elapsed().as_secs() < 120
        && c.query_pointer(root).ok().and_then(|q| q.reply().ok()).is_some_and(|p| u16::from(p.mask) & (4 | 8 | 64) != 0)
    {
        held = true;
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    held
}

pub fn pointer_position() -> Option<(i32, i32)> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let p = c.query_pointer(c.setup().roots[screen].root).ok()?.reply().ok()?;
    p.same_screen.then_some((p.root_x.into(), p.root_y.into()))
}

/// Events observed by polling X11 pointer/keyboard state every 20–30 ms while learning by watching.
#[derive(Default)]
pub struct WatchPoll {
    pub click: Option<(i32, i32)>,
    pub activate: bool,
    pub shortcut: Option<String>,
}

/// Keeps one X11 connection open for low-cost pointer button & shortcut polling during Learn by watching.
pub struct PointerWatch {
    c: RustConnection,
    root: u32,
    was_down: bool,
    prev_keys: [u8; 32],
    /// Keycode -> name for Return/Space and printable/common shortcut keys.
    first_kc: u8,
    per_kc: usize,
    syms: Vec<u32>,
}

impl PointerWatch {
    pub fn open() -> Option<Self> {
        let (c, screen) = x11rb::connect(None).ok()?;
        let setup = c.setup();
        let root = setup.roots[screen].root;
        let first_kc = setup.min_keycode;
        let map = c.get_keyboard_mapping(first_kc, setup.max_keycode - first_kc + 1).ok()?.reply().ok()?;
        let prev_keys = c.query_keymap().ok().and_then(|q| q.reply().ok()).map(|r| r.keys).unwrap_or([0; 32]);
        let was_down = c.query_pointer(root).ok().and_then(|q| q.reply().ok())
            .is_some_and(|p| p.mask.contains(KeyButMask::BUTTON1));
        Some(Self {
            c,
            root,
            was_down,
            prev_keys,
            first_kc,
            per_kc: map.keysyms_per_keycode.max(1) as usize,
            syms: map.keysyms,
        })
    }

    pub fn poll(&mut self) -> WatchPoll {
        let mut out = WatchPoll::default();
        let Some(p) = self.c.query_pointer(self.root).ok().and_then(|q| q.reply().ok()) else {
            return out;
        };
        let down = p.mask.contains(KeyButMask::BUTTON1);
        if down && !self.was_down && p.same_screen {
            out.click = Some((p.root_x.into(), p.root_y.into()));
        }
        self.was_down = down;

        let Some(km) = self.c.query_keymap().ok().and_then(|q| q.reply().ok()) else {
            return out;
        };
        let ctrl = p.mask.contains(KeyButMask::CONTROL);
        let alt = p.mask.contains(KeyButMask::MOD1);
        let meta = p.mask.contains(KeyButMask::MOD4);
        let shift = p.mask.contains(KeyButMask::SHIFT);
        for kc in self.first_kc..=255u8 {
            let byte = (kc / 8) as usize;
            let bit = 1u8 << (kc % 8);
            let now = (km.keys[byte] & bit) != 0;
            let before = (self.prev_keys[byte] & bit) != 0;
            if !now || before {
                continue;
            }
            let idx = (kc - self.first_kc) as usize * self.per_kc;
            let sym = self.syms.get(idx).copied().unwrap_or(0);
            if matches!(sym, 0xff0d | 0xff8d | 0x0020) && !ctrl && !alt && !meta {
                out.activate = true;
            } else if ctrl || alt || meta {
                if let Some(key_name) = shortcut_key_name(sym) {
                    let mut parts = Vec::new();
                    if meta { parts.push("super"); }
                    if ctrl { parts.push("ctrl"); }
                    if alt { parts.push("alt"); }
                    if shift { parts.push("shift"); }
                    parts.push(key_name);
                    out.shortcut = Some(parts.join("+"));
                }
            }
        }
        self.prev_keys = km.keys;
        out
    }
}

fn shortcut_key_name(sym: u32) -> Option<&'static str> {
    match sym {
        0x0061 | 0x0041 => Some("a"), 0x0062 | 0x0042 => Some("b"), 0x0063 | 0x0043 => Some("c"),
        0x0064 | 0x0044 => Some("d"), 0x0065 | 0x0045 => Some("e"), 0x0066 | 0x0046 => Some("f"),
        0x0067 | 0x0047 => Some("g"), 0x0068 | 0x0048 => Some("h"), 0x0069 | 0x0049 => Some("i"),
        0x006a | 0x004a => Some("j"), 0x006b | 0x004b => Some("k"), 0x006c | 0x004c => Some("l"),
        0x006d | 0x004d => Some("m"), 0x006e | 0x004e => Some("n"), 0x006f | 0x004f => Some("o"),
        0x0070 | 0x0050 => Some("p"), 0x0071 | 0x0051 => Some("q"), 0x0072 | 0x0052 => Some("r"),
        0x0073 | 0x0053 => Some("s"), 0x0074 | 0x0054 => Some("t"), 0x0075 | 0x0055 => Some("u"),
        0x0076 | 0x0056 => Some("v"), 0x0077 | 0x0057 => Some("w"), 0x0078 | 0x0058 => Some("x"),
        0x0079 | 0x0059 => Some("y"), 0x007a | 0x005a => Some("z"),
        0x0030 => Some("0"), 0x0031 => Some("1"), 0x0032 => Some("2"), 0x0033 => Some("3"),
        0x0034 => Some("4"), 0x0035 => Some("5"), 0x0036 => Some("6"), 0x0037 => Some("7"),
        0x0038 => Some("8"), 0x0039 => Some("9"),
        0xff0d | 0xff8d => Some("return"),
        0xff09 => Some("tab"),
        0xff1b => Some("escape"),
        0xff08 => Some("backspace"),
        0xffff => Some("delete"),
        _ => None,
    }
}

fn frame_extents(c: &impl Connection, id: u32, atom: u32) -> [f64; 4] {
    if atom == 0 { return [0.; 4]; }
    c.get_property(false, id, atom, AtomEnum::CARDINAL, 0, 4).ok()
        .and_then(|q| q.reply().ok())
        .and_then(|p| p.value32()?.map(f64::from).collect::<Vec<_>>().try_into().ok())
        .unwrap_or([0.; 4])
}

fn outer_rect_with(c: &impl Connection, root: u32, id: u32, extents: u32) -> Option<[f64; 4]> {
    let g = c.get_geometry(id).ok()?.reply().ok()?;
    let at = c.translate_coordinates(id, root, 0, 0).ok()?.reply().ok()?;
    let [left, right, top, bottom] = frame_extents(c, id, extents);
    let (w, h) = (g.width as f64 + left + right, g.height as f64 + top + bottom);
    (w > 0. && h > 0.).then_some([at.dst_x as f64 - left, at.dst_y as f64 - top, w, h])
}

/// Monitor work areas on X11, excluding panels/docks via `_NET_WORKAREA`.
pub fn work_areas() -> Option<Vec<[f64; 4]>> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[screen].root;
    let atom = c.intern_atom(true, b"_NET_WORKAREA").ok()?.reply().ok()?.atom;
    let desktop = c.intern_atom(true, b"_NET_CURRENT_DESKTOP").ok()?.reply().ok()?.atom;
    let offset = (desktop != 0).then(|| c.get_property(false, root, desktop, AtomEnum::CARDINAL, 0, 1)
        .ok()?.reply().ok()?.value32()?.next()?.checked_mul(4)).flatten().unwrap_or(0);
    let work: Option<[f64; 4]> = (atom != 0)
        .then(|| c.get_property(false, root, atom, AtomEnum::CARDINAL, offset, 4).ok()?.reply().ok())
        .flatten()
        .and_then(|p| p.value32()?.map(f64::from).collect::<Vec<_>>().try_into().ok());
    let screens: Vec<[f64; 4]> = crate::platform::displays().into_iter().map(|(_, r)| r).collect();
    let out: Vec<[f64; 4]> = match (screens.is_empty(), work) {
        (true, Some(w)) => vec![w],
        (true, None) => return None,
        (false, None) => screens,
        (false, Some([wx, wy, ww, wh])) => screens.into_iter().map(|[x, y, w, h]| {
            let l = x.max(wx);
            let t = y.max(wy);
            let r = (x + w).min(wx + ww);
            let b = (y + h).min(wy + wh);
            if r > l && b > t { [l, t, r - l, b - t] } else { [x, y, w, h] }
        }).collect(),
    };
    (!out.is_empty()).then_some(out)
}

fn window_pid(c: &impl Connection, id: u32, wm_pid: u32) -> u32 {
    (wm_pid != 0)
        .then(|| c.get_property(false, id, wm_pid, AtomEnum::CARDINAL, 0, 1).ok()?.reply().ok())
        .flatten()
        .and_then(|p| p.value32()?.next())
        .unwrap_or(0)
}

fn window_app_name(c: &impl Connection, id: u32) -> String {
    let class_raw = c.get_property(false, id, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256).ok()
        .and_then(|q| q.reply().ok())
        .map(|p| p.value)
        .unwrap_or_default();
    let mut parts = class_raw.split(|&b| b == 0).filter(|s| !s.is_empty());
    let inst = parts.next().map(|s| String::from_utf8_lossy(s).into_owned()).unwrap_or_default();
    let cls = parts.next().map(|s| String::from_utf8_lossy(s).into_owned()).unwrap_or_default();
    if !cls.is_empty() { cls } else { inst }
}

/// Visible top-level X11 windows on the current workspace, front-to-back:
/// `(xid, pid, app_name, title, outer_rect)`.
pub fn arrange_windows() -> Option<(Option<u32>, Vec<(u32, u32, String, String, [f64; 4])>)> {
    visible_windows(false)
}

// A private dialog matters even when it can't be moved or resized.
pub(super) fn visible_windows(recording: bool) -> Option<(Option<u32>, Vec<(u32, u32, String, String, [f64; 4])>)> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[screen].root;
    let atom = |name: &[u8]| c.intern_atom(true, name).ok().and_then(|q| q.reply().ok()).map(|r| r.atom).unwrap_or(0);
    let stacking = atom(b"_NET_CLIENT_LIST_STACKING");
    let list_atom = if stacking != 0 { stacking } else { atom(b"_NET_CLIENT_LIST") };
    if list_atom == 0 { return None; }
    let wm_pid = atom(b"_NET_WM_PID");
    let wm_name = atom(b"_NET_WM_NAME");
    let utf8 = atom(b"UTF8_STRING");
    let extents = atom(b"_NET_FRAME_EXTENTS");
    let wm_type = atom(b"_NET_WM_WINDOW_TYPE");
    let type_normal = atom(b"_NET_WM_WINDOW_TYPE_NORMAL");
    let wm_state = atom(b"_NET_WM_STATE");
    let state_hidden = atom(b"_NET_WM_STATE_HIDDEN");
    let active_atom = atom(b"_NET_ACTIVE_WINDOW");
    let current_desktop_atom = atom(b"_NET_CURRENT_DESKTOP");
    let wm_desktop_atom = atom(b"_NET_WM_DESKTOP");
    let current_desktop = (current_desktop_atom != 0)
        .then(|| c.get_property(false, root, current_desktop_atom, AtomEnum::CARDINAL, 0, 1).ok()?.reply().ok())
        .flatten()
        .and_then(|p| p.value32()?.next());
    let mut active = (active_atom != 0)
        .then(|| c.get_property(false, root, active_atom, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok())
        .flatten()
        .and_then(|p| p.value32()?.next());
    let clients = c.get_property(false, root, list_atom, AtomEnum::WINDOW, 0, 4096).ok()?.reply().ok()?;
    let mut ids: Vec<u32> = clients.value32()?.collect();
    if stacking != 0 { ids.reverse(); }
    let me = std::process::id();
    let is_openfall = |id: u32| {
        let pid = window_pid(&c, id, wm_pid);
        pid == me || window_app_name(&c, id).to_lowercase().starts_with("openfall")
    };
    let mut out = vec![];
    for id in ids {
        if id == root { continue; }
        let pid = window_pid(&c, id, wm_pid);
        if pid == 0 || pid == me { continue; }
        let win_desktop = (wm_desktop_atom != 0)
            .then(|| c.get_property(false, id, wm_desktop_atom, AtomEnum::CARDINAL, 0, 1).ok()?.reply().ok())
            .flatten()
            .and_then(|p| p.value32()?.next());
        if !on_workspace(win_desktop, current_desktop) { continue; }
        if !recording && wm_type != 0 && type_normal != 0 {
            if let Some(types) = c.get_property(false, id, wm_type, AtomEnum::ATOM, 0, 16).ok().and_then(|q| q.reply().ok()) {
                let vals: Vec<u32> = types.value32().map(|v| v.collect()).unwrap_or_default();
                if !vals.is_empty() && !vals.contains(&type_normal) { continue; }
            }
        }
        if wm_state != 0 && state_hidden != 0 {
            if let Some(st) = c.get_property(false, id, wm_state, AtomEnum::ATOM, 0, 16).ok().and_then(|q| q.reply().ok()) {
                if st.value32().is_some_and(|mut v| v.any(|a| a == state_hidden)) { continue; }
            }
        }
        let title = (wm_name != 0 && utf8 != 0)
            .then(|| c.get_property(false, id, wm_name, utf8, 0, 4096).ok()?.reply().ok())
            .flatten()
            .map(|p| String::from_utf8_lossy(&p.value).into_owned())
            .unwrap_or_default();
        let app_name = window_app_name(&c, id);
        if app_name.is_empty() || app_name.to_lowercase().starts_with("openfall") { continue; }
        let Some(rect) = outer_rect_with(&c, root, id, extents) else { continue };
        out.push((id, pid, app_name, title, rect));
    }
    // When Openfall's own bar is the active window, the first other window in front is meant.
    if active.is_some_and(|id| id != root && is_openfall(id)) {
        active = out.first().map(|w| w.0);
    }
    Some((active, out))
}

/// Asks the desktop to put a window out of sight, and looks whether it did.
pub fn minimize(id: u32) -> bool {
    (|| {
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots[screen].root;
        let change = c.intern_atom(false, b"WM_CHANGE_STATE").ok()?.reply().ok()?.atom;
        let state = c.intern_atom(false, b"WM_STATE").ok()?.reply().ok()?.atom;
        // IconicState
        let ask = ClientMessageEvent::new(32, id, change, [3u32, 0, 0, 0, 0]);
        c.send_event(false, root, Mask::SUBSTRUCTURE_REDIRECT | Mask::SUBSTRUCTURE_NOTIFY, ask).ok()?.check().ok()?;
        let end = Instant::now() + Duration::from_millis(800);
        loop {
            let now = c.get_property(false, id, state, AtomEnum::ANY, 0, 1).ok()?.reply().ok()?.value32().and_then(|mut v| v.next());
            if now == Some(3) { return Some(()); }
            if Instant::now() >= end { return None; }
            std::thread::sleep(Duration::from_millis(15));
        }
    })().is_some()
}

/// All that the screens show, side by side as they stand.
pub fn whole_screen() -> Option<Rgb> {
    let (c, screen) = x11rb::connect(None).ok()?;
    let s = &c.setup().roots[screen];
    let (w, h) = (s.width_in_pixels, s.height_in_pixels);
    let image = c.get_image(ImageFormat::Z_PIXMAP, s.root, 0, 0, w, h, u32::MAX).ok()?.reply().ok()?;
    let plain = matches!(image.depth, 24 | 32) && c.setup().image_byte_order == ImageOrder::LSB_FIRST && image.data.len() == w as usize * h as usize * 4;
    if plain { Rgb::from_bgra(w as usize, h as usize, &image.data) } else { None }
}

/// One X11 connection with its atoms interned once for placing a batch of windows.
pub struct Mover {
    c: RustConnection,
    root: u32,
    extents: u32,
    move_resize: u32,
    wm_state: u32,
    max_v: u32,
    max_h: u32,
}

impl Mover {
    pub fn new() -> Option<Self> {
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots[screen].root;
        let atom = |name: &[u8]| c.intern_atom(true, name).ok().and_then(|q| q.reply().ok()).map(|r| r.atom).unwrap_or(0);
        let move_resize = atom(b"_NET_MOVERESIZE_WINDOW");
        if move_resize == 0 { return None; }
        let extents = atom(b"_NET_FRAME_EXTENTS");
        let wm_state = atom(b"_NET_WM_STATE");
        let max_v = atom(b"_NET_WM_STATE_MAXIMIZED_VERT");
        let max_h = atom(b"_NET_WM_STATE_MAXIMIZED_HORZ");
        Some(Self { c, root, extents, move_resize, wm_state, max_v, max_h })
    }

    pub fn outer_rect(&self, id: u32) -> Option<[f64; 4]> {
        outer_rect_with(&self.c, self.root, id, self.extents)
    }

    /// Move and resize an X11 window to outer rect `[x, y, w, h]` via `_NET_MOVERESIZE_WINDOW`,
    /// polling every 20 ms until it fits or 600 ms have passed.
    pub fn move_resize(&self, id: u32, target: [f64; 4]) -> Option<[f64; 4]> {
        let [x, y, w, h] = target;
        if self.wm_state != 0 && (self.max_v != 0 || self.max_h != 0) {
            let unmax = ClientMessageEvent::new(32, id, self.wm_state, [0u32, self.max_v, self.max_h, 2, 0]);
            let _ = self.c.send_event(false, self.root, Mask::SUBSTRUCTURE_REDIRECT | Mask::SUBSTRUCTURE_NOTIFY, unmax);
        }
        let [left, right, top, bottom] = frame_extents(&self.c, id, self.extents);
        let inner_w = (w - left - right).max(1.).round() as u32;
        let inner_h = (h - top - bottom).max(1.).round() as u32;
        // NorthWestGravity (1), x/y/w/h bits (8..=11), source = 2 (pager/tool).
        let flags: u32 = 1 | (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11) | (2 << 12);
        let ask = ClientMessageEvent::new(32, id, self.move_resize, [flags, x.round() as i32 as u32, y.round() as i32 as u32, inner_w, inner_h]);
        self.c.send_event(false, self.root, Mask::SUBSTRUCTURE_REDIRECT | Mask::SUBSTRUCTURE_NOTIFY, ask).ok()?.check().ok()?;
        let _ = self.c.flush();
        let begun = Instant::now();
        poll_until_fits(
            target,
            || outer_rect_with(&self.c, self.root, id, self.extents),
            || {
                std::thread::sleep(Duration::from_millis(20));
                begun.elapsed() >= Duration::from_millis(600)
            },
        )
    }
}
