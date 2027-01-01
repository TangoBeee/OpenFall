// Alt and Space, with optional Control or Shift.
fn modifiers(name: &str) -> Option<(u32, u16)> {
    Some(match name {
        "Alt-Space" => (1, 8),
        "Ctrl-Alt-Space" => (3, 12),
        "Shift-Alt-Space" => (5, 9),
        _ => return None,
    })
}

/// Soon at first, later less and less often.
fn wait_again(failed: u32) -> std::time::Duration { std::time::Duration::from_secs(1 << failed.min(5)) }

#[test]
fn a_lost_shortcut_is_asked_for_again_and_again() {
    assert_eq!([1, 2, 3, 5, 6, 400].map(|n| wait_again(n).as_secs()), [2, 4, 8, 32, 32, 32]);
}

#[cfg(not(target_os = "macos"))]
mod worker {
    use std::{sync::mpsc, time::Duration};
    use eframe::egui;

    pub type Poll = Box<dyn FnMut() -> Result<Option<bool>, ()> + Send>;

    pub struct Shortcut {
        keys: mpsc::Sender<&'static str>,
        events: mpsc::Receiver<Result<(bool,std::time::Instant), String>>,
        pub status: String,
    }

    impl Shortcut {
        /// `holds`: it matters how long the keys are held.
        pub fn new(ctx: egui::Context, holds: bool) -> Self {
            let (keys, rx) = mpsc::channel::<&'static str>();
            let (tx, events) = mpsc::channel();
            std::thread::spawn(move || {
                let mut poll: Option<Poll> = None;
                let mut retry = None;
                // How often in a row it did not come back after it was lost.
                let mut lost: Option<u32> = None;
                let mut current = "Off";
                loop {
                    let incoming = rx.recv_timeout(Duration::from_millis(25));
                    let event = match incoming {
                        Err(mpsc::RecvTimeoutError::Timeout) if retry.is_some_and(|(_,at)| std::time::Instant::now() >= at) => {
                            let (name,_) = retry.take().unwrap();
                            match bind_global(name, holds) {
                                Ok((read,note)) => { poll = Some(read); lost = None; Err(note) }
                                Err(reason) => {
                                    // It worked before: after sleep the desktop may need a while itself.
                                    let wait = if let Some(n) = &mut lost { *n += 1; Some(super::wait_again(*n)) } else { (reason == BUSY).then_some(Duration::from_secs(5)) };
                                    retry = wait.map(|w| (name,std::time::Instant::now()+w));
                                    Err(reason)
                                }
                            }
                        }
                        Ok(name) => {
                            current = name;
                            lost = None;
                            retry = None;
                            drop(poll.take());
                            if name == "Off" {
                                Err("Global shortcut off.".into())
                            } else {
                                match bind_global(name, holds) {
                                    Ok((read, note)) => { poll = Some(read); Err(note) }
                                    Err(reason) => {
                                        if reason == BUSY { retry = Some((name,std::time::Instant::now()+Duration::from_millis(400))); }
                                        Err(reason)
                                    }
                                }
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(_) => {
                            let Some(read) = &mut poll else { continue };
                            match read() {
                                Ok(None) => continue,
                                Ok(Some(down)) => Ok((down,std::time::Instant::now())),
                                Err(_) => {
                                    drop(poll.take());
                                    lost = Some(0);
                                    retry = Some((current,std::time::Instant::now()+Duration::from_secs(1)));
                                    Err("Shortcut connection lost. Reconnecting…".into())
                                }
                            }
                        }
                    };
                    if tx.send(event).is_err() { break; }
                    ctx.request_repaint();
                }
            });
            Self { keys, events, status: String::new() }
        }
        pub fn set(&mut self, key: &'static str) {
            self.status = if key == "Off" { "Global shortcut off.".into() } else { "Registering shortcut…".into() };
            let _ = self.keys.send(key);
        }
        pub fn pressed(&mut self) -> bool {
            self.changes().iter().any(|e| e.0)
        }
        pub fn busy(&self) -> bool {
            self.status == BUSY
        }
        pub fn changes(&mut self) -> Vec<(bool,std::time::Instant)> {
            let mut changes = Vec::new();
            for event in self.events.try_iter() {
                match event {
                    Ok(down) => changes.push(down),
                    Err(message) => self.status = message,
                }
            }
            changes
        }
    }

    const BUSY: &str = "Shortcut in use. Pick another one in the settings.";

    pub fn bind_global(name: &str, holds: bool) -> Result<(Poll, String), String> {
        let pair = super::modifiers(name).ok_or_else(|| "Global shortcut off.".to_owned())?;
        bind(name, pair, holds)
    }

    #[cfg(windows)]
    fn bind(_name: &str, (mods, _): (u32, u16), _holds: bool) -> Result<(Poll, String), String> {
        use windows::Win32::{Foundation::{LPARAM, WPARAM}, System::Threading::GetCurrentThreadId,
            UI::WindowsAndMessaging::{GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY, WM_QUIT}};
        #[link(name = "user32")]
        extern "system" {
            fn GetAsyncKeyState(key: i32) -> i16;
            fn RegisterHotKey(hwnd: isize, id: i32, modifiers: u32, key: u32) -> i32;
            fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
            fn keybd_event(key: u8, scan: u8, flags: u32, extra: usize);
        }
        use std::sync::atomic::{AtomicBool, Ordering};
        struct Held(u32, Option<std::thread::JoinHandle<()>>);
        impl Drop for Held {
            fn drop(&mut self) {
                unsafe { let _ = PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)); }
                // The same keys may be asked for right after this.
                if let Some(t) = self.1.take() { let _ = t.join(); }
            }
        }
        let (say, ready) = mpsc::channel();
        let (press, pressed) = mpsc::channel();
        // Held keys repeat, also against MOD_NOREPEAT, which forgets with the key sent below. They are one press.
        let down = std::sync::Arc::new(AtomicBool::new(false));
        let is_down = down.clone();
        let thread = std::thread::spawn(move || unsafe {
            if RegisterHotKey(0, 1, mods | 0x4000, 0x20) == 0 { return; }
            let _ = say.send(GetCurrentThreadId());
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if message.message != WM_HOTKEY || is_down.swap(true, Ordering::AcqRel) { continue; }
                // The app in front sees Alt go down and up with nothing between, and would open its menu on that.
                // A key that no keyboard has comes between, before Alt is let go.
                keybd_event(0xE8, 0, 0, 0);
                keybd_event(0xE8, 0, 2, 0);
                if press.send(()).is_err() { break; }
            }
            UnregisterHotKey(0, 1);
        });
        let Ok(id) = ready.recv() else { return Err(BUSY.into()) };
        let held = Held(id, Some(thread));
        let mut told = false;
        Ok((Box::new(move || {
            let _keep = &held;
            if told && unsafe { GetAsyncKeyState(0x20) } >= 0 {
                told = false;
                down.store(false, Ordering::Release);
                return Ok(Some(false));
            }
            match pressed.try_recv() {
                Ok(()) => { told = true; Ok(Some(true)) }
                Err(mpsc::TryRecvError::Empty) => Ok(None),
                Err(_) => Err(()),
            }
        }), "Global shortcut active.".into()))
    }

    #[cfg(target_os = "linux")]
    fn bind(name: &str, (_, mods): (u32, u16), holds: bool) -> Result<(Poll, String), String> {
        if crate::platform::wayland() {
            if bind_wayland_portal_missing() && !holds {
                let exe = super::super::shortcut::launcher().unwrap_or_else(|_| std::path::PathBuf::from("openfall"));
                // The desktop itself starts Openfall, and the running one hears of it.
                if crate::platform::gnome::bind_key(name, &exe).is_some() { return Ok((Box::new(|| Ok(None)), "Global shortcut active.".into())); }
                if name == "Alt-Space" && crate::platform::gnome::keeps_alt_space() { return Err("Your desktop uses Alt + Space itself. Pick another one.".into()); }
            }
            return bind_wayland_portal(name).map(|p| (p, "Global shortcut active (Wayland portal).".into())).map_err(|_| {
                let exe = super::super::shortcut::launcher().unwrap_or_else(|_| std::path::PathBuf::from("openfall"));
                super::super::shortcut::wayland_hint(&exe)
            });
        }
        // One from a session without X11 would keep the key.
        if !holds { crate::platform::gnome::forget_key(); }
        use x11rb::{connection::Connection, protocol::{Event, xproto::{ConnectionExt, GrabMode, ModMask}}};
        let (c, i) = x11rb::connect(None).map_err(|_| "Global shortcuts need X11.".to_owned())?;
        let setup = c.setup();
        let first = setup.min_keycode;
        let keys = c.get_keyboard_mapping(first, setup.max_keycode - first + 1).map_err(|_| BUSY.to_owned())?.reply().map_err(|_| BUSY.to_owned())?;
        let space = keys.keysyms.chunks(keys.keysyms_per_keycode.max(1) as usize).position(|row| row[0] == 32).ok_or_else(|| BUSY.to_owned())? as u8 + first;
        let root = setup.roots[i].root;
        for lock in [0, 2, 16, 18] {
            c.grab_key(false, root, ModMask::from(mods | lock), space, GrabMode::ASYNC, GrabMode::ASYNC)
                .map_err(|_| BUSY.to_owned())?.check().map_err(|_| BUSY.to_owned())?;
        }
        /// While the keys are held the space key does not repeat: it would take the keyboard from the field again and again,
        /// or open the menu of the window as soon as Ctrl is let go.
        struct Quiet { c: x11rb::rust_connection::RustConnection, space: u8, repeats: bool }
        impl Quiet {
            fn repeat(&self, on: bool) {
                use x11rb::protocol::xproto::{AutoRepeatMode, ChangeKeyboardControlAux};
                if !self.repeats { return; }
                let how = ChangeKeyboardControlAux::new().key(u32::from(self.space)).auto_repeat_mode(if on { AutoRepeatMode::ON } else { AutoRepeatMode::OFF });
                if let Ok(done) = self.c.change_keyboard_control(&how) { let _ = done.check(); }
            }
        }
        impl Drop for Quiet { fn drop(&mut self) { self.repeat(true); } }
        let bit = move |keys: &[u8; 32]| keys[space as usize / 8] & (1 << (space % 8)) != 0;
        let mut held: Option<Quiet> = None;
        Ok((Box::new(move || {
            if held.is_some() {
                if bit(&c.query_keymap().map_err(|_| ())?.reply().map_err(|_| ())?.keys) { return Ok(None); }
                held = None;
                while c.poll_for_event().map_err(|_| ())?.is_some() {}
                return Ok(Some(false));
            }
            while let Some(event) = c.poll_for_event().map_err(|_| ())? {
                if matches!(event, Event::KeyPress(e) if e.detail == space) {
                    let (own, _) = x11rb::connect(None).map_err(|_| ())?;
                    let repeats = own.get_keyboard_control().map_err(|_| ())?.reply().is_ok_and(|k| bit(&k.auto_repeats));
                    let quiet = Quiet { c: own, space, repeats };
                    quiet.repeat(false);
                    held = Some(quiet);
                    // As long as the keyboard is ours the field in the app has no focus, and nothing can be typed into it by voice.
                    c.ungrab_keyboard(x11rb::CURRENT_TIME).map_err(|_| ())?.check().map_err(|_| ())?;
                    return Ok(Some(true));
                }
            }
            Ok(None)
        }), "Global shortcut active.".into()))
    }

    /// Older desktops have the portal, but not the part for shortcuts.
    #[cfg(target_os = "linux")]
    fn bind_wayland_portal_missing() -> bool {
        let Ok(bus) = zbus::blocking::Connection::session() else { return true };
        zbus::blocking::Proxy::new(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.GlobalShortcuts")
            .map_or(true, |p| p.get_property::<u32>("version").is_err())
    }

    #[cfg(target_os = "linux")]
    fn bind_wayland_portal(name: &str) -> Result<Poll, ()> {
        use futures_lite::{future, StreamExt};
        use std::collections::HashMap;
        use zbus::{
            blocking::{Connection, MessageIterator, Proxy},
            zvariant::{OwnedObjectPath, OwnedValue, Value},
            MatchRule,
        };
        let trigger = super::super::shortcut::portal_trigger(name).ok_or(())?;
        let bus = Connection::session().map_err(|_| ())?;
        let p = Proxy::new(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.GlobalShortcuts").map_err(|_| ())?;
        fn call_req<T: serde::Serialize + zbus::zvariant::DynamicType>(
            bus: &Connection,
            p: &Proxy<'_>,
            method: &str,
            args: &T,
        ) -> Result<HashMap<String, OwnedValue>, ()> {
            let rule = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender("org.freedesktop.portal.Desktop").map_err(|_| ())?
                .interface("org.freedesktop.portal.Request").map_err(|_| ())?
                .member("Response").map_err(|_| ())?
                .build();
            let mut responses = MessageIterator::for_match_rule(rule, bus, None).map_err(|_| ())?.into_inner();
            let path: OwnedObjectPath = p.call(method, args).map_err(|_| ())?;
            future::block_on(future::or(
                async {
                    while let Some(msg) = responses.next().await {
                        let msg = msg.map_err(|_| ())?;
                        if msg.header().path() != Some(&*path) { continue; }
                        let (code, props): (u32, HashMap<String, OwnedValue>) = msg.body().deserialize().map_err(|_| ())?;
                        return if code == 0 { Ok(props) } else { Err(()) };
                    }
                    Err(())
                },
                async {
                    async_io::Timer::after(Duration::from_secs(if method == "BindShortcuts" { 120 } else { 5 })).await;
                    Err(())
                },
            ))
        }
        let mut props = call_req(&bus, &p, "CreateSession", &(HashMap::from([("session_handle_token", Value::from("openfall_summon"))]),))?;
        let session_str = String::try_from(props.remove("session_handle").ok_or(())?).map_err(|_| ())?;
        let session = OwnedObjectPath::try_from(session_str).map_err(|_| ())?;
        let opts = HashMap::from([
            ("description", Value::from("Summon Openfall")),
            ("preferred_trigger", Value::from(trigger)),
        ]);
        let mut bound = call_req(&bus, &p, "BindShortcuts", &(&session, vec![("summon", opts)], "", HashMap::<&str, Value>::new()))?;
        let shortcuts = Vec::<(String, HashMap<String, OwnedValue>)>::try_from(bound.remove("shortcuts").ok_or(())?).map_err(|_| ())?;
        if !shortcuts.iter().any(|(id,_)| id == "summon") { return Err(()); }
        let (tx, rx) = mpsc::channel::<bool>();
        let bus_bg = bus.clone();
        let session_bg = session.clone();
        std::thread::spawn(move || {
            let Ok(p) = Proxy::new(&bus_bg, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.GlobalShortcuts") else { return };
            let Ok(mut signals) = p.receive_all_signals() else { return };
            for msg in &mut signals {
                let Ok((s, id, _, _)): Result<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>), _> = msg.body().deserialize() else { continue };
                let down = match msg.header().member().map(|m| m.as_str()) {
                    Some("Activated") => true, Some("Deactivated") => false, _ => continue,
                };
                if s == session_bg && id == "summon" && tx.send(down).is_err() {
                    break;
                }
            }
        });
        struct Guard(Connection);
        impl Drop for Guard { fn drop(&mut self) { let _ = self.0.clone().close(); } }
        let guard = Guard(bus);
        Ok(Box::new(move || {
            let _keep = &guard;
            match rx.try_recv() {
                Ok(down) => Ok(Some(down)),
                Err(mpsc::TryRecvError::Empty) => Ok(None),
                Err(mpsc::TryRecvError::Disconnected) => Err(()),
            }
        }))
    }
}

#[cfg(not(target_os = "macos"))]
pub use worker::Shortcut;

#[test]
fn summon_keys_are_exact() {
    assert_eq!(modifiers("Ctrl-Alt-Space"), Some((3, 12)));
    assert_eq!(modifiers("Shift-Alt-Space"), Some((5, 9)));
    assert_eq!(modifiers("Alt-Space"), Some((1, 8)));
    assert_eq!(modifiers("Off"), None);
    assert_eq!(modifiers("Space"), None);
}
