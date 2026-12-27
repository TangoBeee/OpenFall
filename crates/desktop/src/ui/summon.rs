// Alt and Space, with optional Control or Shift. No grabs in a Wayland session.
fn modifiers(name: &str) -> Option<(u32,u16)> {
    Some(match name {
        "Alt-Space" => (1,8),
        "Ctrl-Alt-Space" => (3,12),
        "Shift-Alt-Space" => (5,9),
        _ => return None,
    })
}

#[cfg(not(target_os="macos"))]
mod worker {
    use std::{sync::mpsc, time::Duration};
    use eframe::egui;

    pub struct Shortcut {
        keys: mpsc::Sender<&'static str>,
        events: mpsc::Receiver<Option<&'static str>>,
        pub status: &'static str,
    }

    impl Shortcut {
        pub fn new(ctx: egui::Context) -> Self {
            let (keys,rx) = mpsc::channel::<&'static str>();
            let (tx,events) = mpsc::channel();
            std::thread::spawn(move || {
                let mut poll: Option<Poll> = None;
                loop {
                    let event = match rx.recv_timeout(Duration::from_millis(50)) {
                        Ok(name) => {
                            drop(poll.take());
                            let Some(pair) = super::modifiers(name) else { continue };
                            match bind(pair) {
                                Ok(read) => { poll = Some(read); Some("Global shortcut active while the bar is running.") }
                                Err(reason) => Some(reason),
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(_) => {
                            let Some(read) = &mut poll else { continue };
                            match read() {
                                Ok(false) => continue,
                                Ok(true) => None,
                                Err(_) => { drop(poll.take()); Some("Shortcut connection lost.") }
                            }
                        }
                    };
                    if tx.send(event).is_err() { break; }
                    ctx.request_repaint();
                }
            });
            Self { keys, events, status: "" }
        }
        pub fn set(&mut self, key: &'static str) {
            self.status = if key == "Off" { "Global shortcut off." } else { "Registering shortcut…" };
            let _ = self.keys.send(key);
        }
        pub fn pressed(&mut self) -> bool {
            let mut pressed = false;
            for event in self.events.try_iter() {
                if let Some(message) = event { self.status = message; } else { pressed = true; }
            }
            pressed
        }
    }

    type Poll = Box<dyn FnMut() -> Result<bool, ()>>;
    const BUSY: &str = "Shortcut unavailable or already in use. Try another combination.";

    #[cfg(windows)]
    fn bind((mods,_): (u32,u16)) -> Result<Poll,&'static str> {
        use windows::Win32::UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY};
        #[link(name="user32")]
        extern "system" {
            fn RegisterHotKey(hwnd: isize, id: i32, modifiers: u32, key: u32) -> i32;
            fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
        }
        struct Held;
        impl Drop for Held { fn drop(&mut self) { unsafe { UnregisterHotKey(0,1); } } }
        if unsafe { RegisterHotKey(0,1,mods | 0x4000,0x20) } == 0 { return Err(BUSY); }
        let held = Held;
        Ok(Box::new(move || {
            let _keep = &held;
            let mut message = MSG::default();
            Ok(unsafe { PeekMessageW(&mut message,None,WM_HOTKEY,WM_HOTKEY,PM_REMOVE) }.as_bool())
        }))
    }

    #[cfg(target_os="linux")]
    fn bind((_,mods): (u32,u16)) -> Result<Poll,&'static str> {
        use x11rb::{connection::Connection,protocol::{Event,xproto::{ConnectionExt,GrabMode,ModMask}}};
        if crate::platform::wayland() { return Err("Wayland does not support this shortcut here. Use a desktop shortcut."); }
        let (c,i) = x11rb::connect(None).map_err(|_| "Global shortcuts need X11.")?;
        let setup = c.setup();
        let first = setup.min_keycode;
        let keys = c.get_keyboard_mapping(first,setup.max_keycode-first+1).map_err(|_| BUSY)?.reply().map_err(|_| BUSY)?;
        let space = keys.keysyms.chunks(keys.keysyms_per_keycode.max(1) as usize).position(|row| row[0] == 32).ok_or(BUSY)? as u8 + first;
        for lock in [0,2,16,18] {
            c.grab_key(false,setup.roots[i].root,ModMask::from(mods | lock),space,GrabMode::ASYNC,GrabMode::ASYNC)
                .map_err(|_| BUSY)?.check().map_err(|_| BUSY)?;
        }
        Ok(Box::new(move || {
            let mut hit = false;
            while let Some(event) = c.poll_for_event().map_err(|_| ())? {
                if matches!(event,Event::KeyPress(e) if e.detail == space) { hit = true; }
            }
            Ok(hit)
        }))
    }
}
#[cfg(not(target_os="macos"))]
pub use worker::Shortcut;

#[test]
fn summon_keys_are_exact() {
    assert_eq!(modifiers("Ctrl-Alt-Space"),Some((3,12)));
    assert_eq!(modifiers("Shift-Alt-Space"),Some((5,9)));
    assert_eq!(modifiers("Alt-Space"),Some((1,8)));
    assert_eq!(modifiers("Off"),None);
    assert_eq!(modifiers("Space"),None);
}
