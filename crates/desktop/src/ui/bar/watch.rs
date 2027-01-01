//! Learn by watching on Windows and Linux.
//! Observes real clicks (mouse down + control under pointer, or Enter/Space on a focused button),
//! modifier shortcuts, app switches, and ordinary field text on a background thread (at most 15 minutes).
//! Kept-out apps and private windows are never read or listened to; sensitive fields are never read.
//! Preview and save use the same recorder as the command line.
use super::{preference, Event};
use crate::{
    agent::watch::{
        record::{is_sensitive_control, looks_like_secret},
        store::Store,
        ControlPlace, ControlRef, RawEvent, WindowKind, MAX_RECORD_DURATION,
    },
    engine::session::place,
    keep_out::Rules,
};
use eframe::egui;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// One accessibility snapshot of a control (focused or under the pointer).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ControlSnap {
    pub role: String,
    pub label: String,
    pub secure: bool,
    pub text: Option<String>,
}

/// One semantic input observed by the platform watcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WatchInput {
    /// Foreground window & focused control sample. Focus changes do NOT become clicks
    /// (except on Wayland where no program can see mouse buttons).
    Focus {
        app: String,
        title: String,
        url: Option<String>,
        focused: Option<ControlSnap>,
        wayland_focus_activates: bool,
    },
    /// Left mouse button went down with the control under the pointer at that moment.
    Click {
        app: String,
        title: String,
        url: Option<String>,
        control: ControlSnap,
    },
    /// Enter or Space pressed while a clickable control had keyboard focus.
    ActivateFocused {
        app: String,
        title: String,
        url: Option<String>,
        control: ControlSnap,
    },
    /// Modifier shortcut (Ctrl/Alt/Super + key), never plain keystrokes.
    Shortcut {
        app: String,
        title: String,
        url: Option<String>,
        keys: String,
    },
}

#[derive(Clone, Debug)]
struct PendingField {
    app: String,
    window_kind: WindowKind,
    role: String,
    label: String,
    text: String,
}

/// Turns observed clicks, shortcuts, app switches, and field text into semantic `RawEvent`s.
#[derive(Default)]
pub(crate) struct Observer {
    events: Vec<RawEvent>,
    last_app: String,
    last_control: (String, String, String),
    last_hidden: Option<&'static str>,
    pending: Option<PendingField>,
}

impl Observer {
    pub(crate) fn handle(&mut self, input: WatchInput, keep_out: &Rules) {
        let (app_raw, title_raw, url_ref) = match &input {
            WatchInput::Focus { app, title, url, .. }
            | WatchInput::Click { app, title, url, .. }
            | WatchInput::ActivateFocused { app, title, url, .. }
            | WatchInput::Shortcut { app, title, url, .. } => (app.as_str(), title.as_str(), url.as_deref()),
        };
        let app = app_raw.trim().to_owned();
        if app.is_empty() || app.eq_ignore_ascii_case("openfall") {
            return;
        }
        if keep_out.app(&app).is_err() {
            self.mark_hidden("kept-out app");
            return;
        }
        if place::private_words(&app) || place::private_words(title_raw) {
            self.mark_hidden("private window");
            return;
        }
        if keep_out.sites() && keep_out.document(&app, url_ref.map(str::to_owned)).is_err() {
            self.mark_hidden("kept-out site");
            return;
        }
        self.last_hidden = None;

        match input {
            WatchInput::Focus { url, focused, wayland_focus_activates, .. } => {
                let window_kind = window_kind_for(&app, url.as_deref());
                self.note_app(&app, window_kind.clone(), url);
                let Some(ctrl) = focused else { return };
                let role = ctrl.role.trim().to_lowercase();
                let label = named(&role, &ctrl.label);
                if role.is_empty() && label.is_empty() && !ctrl.secure {
                    return;
                }
                let cref = make_control(&role, &label, ctrl.secure);
                let key = (app.clone(), role.clone(), label.clone());
                if is_sensitive_control(&cref) {
                    if key != self.last_control {
                        self.flush_field();
                        self.last_control = key;
                        self.events.push(RawEvent::AskMeHere { app, reason: "password or sensitive field".into() });
                    }
                    return;
                }
                if key == self.last_control {
                    if let (Some(p), Some(t)) = (self.pending.as_mut(), ctrl.text) {
                        if !t.is_empty() {
                            p.text = t;
                        }
                    }
                    return;
                }
                self.flush_field();
                self.last_control = key;
                if is_text_role(&role) {
                    if !label.is_empty() {
                        self.pending = Some(PendingField {
                            app,
                            window_kind,
                            role,
                            label,
                            text: ctrl.text.unwrap_or_default(),
                        });
                    }
                } else if wayland_focus_activates && is_clickable_role(&role) && !label.is_empty() {
                    self.events.push(RawEvent::Click {
                        app,
                        window_kind,
                        control: cref,
                        private_window: false,
                    });
                }
            }
            WatchInput::Click { url, control, .. } | WatchInput::ActivateFocused { url, control, .. } => {
                let window_kind = window_kind_for(&app, url.as_deref());
                self.note_app(&app, window_kind.clone(), url);
                self.flush_field();
                let role = control.role.trim().to_lowercase();
                let label = named(&role, &control.label);
                let cref = make_control(&role, &label, control.secure);
                if is_sensitive_control(&cref) {
                    self.events.push(RawEvent::AskMeHere { app, reason: "password or sensitive field".into() });
                    return;
                }
                if is_text_role(&role) {
                    if !label.is_empty() {
                        self.last_control = (app.clone(), role.clone(), label.clone());
                        self.pending = Some(PendingField {
                            app,
                            window_kind,
                            role,
                            label,
                            text: control.text.unwrap_or_default(),
                        });
                    }
                    return;
                }
                if !label.is_empty() {
                    self.events.push(RawEvent::Click {
                        app,
                        window_kind,
                        control: cref,
                        private_window: false,
                    });
                }
            }
            WatchInput::Shortcut { keys, .. } => {
                self.flush_field();
                self.events.push(RawEvent::Shortcut {
                    app,
                    keys,
                    private_window: false,
                });
            }
        }
    }

    pub(crate) fn finish(mut self) -> Vec<RawEvent> {
        self.flush_field();
        self.events
    }

    fn mark_hidden(&mut self, reason: &'static str) {
        self.flush_field();
        if self.last_hidden != Some(reason) {
            self.events.push(RawEvent::AskMeHere { app: String::new(), reason: reason.into() });
            self.last_hidden = Some(reason);
            self.last_app.clear();
            self.last_control = Default::default();
        }
    }

    fn note_app(&mut self, app: &str, window_kind: WindowKind, url: Option<String>) {
        if app != self.last_app {
            self.flush_field();
            self.last_app = app.to_owned();
            self.last_control = Default::default();
            self.events.push(RawEvent::SwitchApp {
                app: app.to_owned(),
                window_kind,
                url,
                private_window: false,
            });
        }
    }

    fn flush_field(&mut self) {
        let Some(p) = self.pending.take() else { return };
        let text = p.text.trim();
        if text.is_empty() {
            return;
        }
        let cref = make_control(&p.role, &p.label, false);
        if is_sensitive_control(&cref) || looks_like_secret(text, &p.label) {
            self.events.push(RawEvent::AskMeHere {
                app: p.app,
                reason: "password, code, or card number".into(),
            });
            return;
        }
        self.events.push(RawEvent::FieldText {
            app: p.app,
            window_kind: p.window_kind,
            control: cref,
            text: text.to_owned(),
            private_window: false,
            secure_input: false,
        });
    }
}

fn make_control(role: &str, label: &str, secure: bool) -> ControlRef {
    ControlRef {
        role: role.to_owned(),
        label: label.to_owned(),
        place: ControlPlace::default(),
        secure,
    }
}

fn window_kind_for(app: &str, url: Option<&str>) -> WindowKind {
    if url.is_some() || crate::platform::is_browser(app) {
        WindowKind::Browser
    } else {
        WindowKind::Normal
    }
}

/// A field without a name is one all the same: what was typed there belongs to the steps.
fn named(role: &str, label: &str) -> String {
    let label = label.trim();
    if label.is_empty() && is_text_role(role) { "text field".into() } else { label.to_owned() }
}

fn is_text_role(role: &str) -> bool {
    matches!(role, "textfield" | "textarea" | "combobox" | "edit" | "document" | "text" | "entry" | "search")
}

fn is_clickable_role(role: &str) -> bool {
    matches!(role, "button" | "menuitem" | "tab" | "link" | "checkbox" | "radio" | "listitem" | "togglebutton")
}

struct KeepOutCache<F> {
    rules: Rules,
    checked: Instant,
    load: F,
}

impl<F: FnMut() -> Rules> KeepOutCache<F> {
    fn new(mut load: F) -> Self {
        let checked = Instant::now();
        Self { rules: load(), checked, load }
    }

    fn refresh_at(&mut self, now: Instant) -> &Rules {
        if now.duration_since(self.checked) >= Duration::from_secs(1) {
            self.rules = (self.load)();
            self.checked = now;
        }
        &self.rules
    }
}

struct ActiveRecorder {
    stop: Arc<AtomicBool>,
    events: Arc<Mutex<Option<Vec<RawEvent>>>>,
    ctx: egui::Context,
    handle: Option<JoinHandle<()>>,
}

impl ActiveRecorder {
    fn start(send: mpsc::Sender<Event>, ctx: egui::Context) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let events = Arc::new(Mutex::new(None));
        let stop_bg = stop.clone();
        let events_bg = events.clone();
        let ctx_bg = ctx.clone();
        let handle = thread::spawn(move || {
            let started = Instant::now();
            let mut obs = Observer::default();
            let mut keep_out = KeepOutCache::new(crate::keep_out::current);
            let mut auto_stopped = false;
            run_watch_loop(&stop_bg, started, &mut keep_out, &mut obs, &mut auto_stopped);
            let collected = obs.finish();
            if let Ok(mut slot) = events_bg.lock() {
                *slot = Some(collected);
            }
            if auto_stopped {
                let _ = send.send(Event::WatchAutoStopped);
                ctx_bg.request_repaint();
            }
        });
        Self { stop, events, ctx, handle: Some(handle) }
    }

    /// Stop from a background thread and wait for the recorded events.
    fn stop(mut self) -> Vec<RawEvent> {
        self.stop.store(true, Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        self.events.lock().ok().and_then(|mut g| g.take()).unwrap_or_default()
    }

    /// Signal the recording thread to stop without blocking the UI drawing thread.
    fn cancel(mut self) {
        self.stop.store(true, Relaxed);
        let _ = self.handle.take();
    }
}

#[cfg(windows)]
use crate::agent::watch::{decide_round, KeyMods, KeyRound};

#[cfg(windows)]
fn split_app_title(full: &str) -> (String, String) {
    match full.split_once(" — ") {
        Some((a, t)) => (a.trim().to_owned(), t.trim().to_owned()),
        None => (full.trim().to_owned(), String::new()),
    }
}

#[cfg(windows)]
fn run_watch_loop<F: FnMut() -> Rules>(
    stop: &AtomicBool,
    started: Instant,
    keep_out: &mut KeepOutCache<F>,
    obs: &mut Observer,
    auto_stopped: &mut bool,
) {
    use uiautomation::{patterns::UIValuePattern, types::{ControlType, Point}, UIElement, UIAutomation};
    #[repr(C)]
    #[derive(Default)]
    struct Pt { x: i32, y: i32 }
    extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
        fn GetCursorPos(p: *mut Pt) -> i32;
    }
    const VK_LBUTTON: i32 = 0x01;
    const VK_RETURN: i32 = 0x0D;
    const VK_SPACE: i32 = 0x20;
    const VK_SHIFT: i32 = 0x10;
    const VK_CONTROL: i32 = 0x11;
    const VK_MENU: i32 = 0x12;
    const VK_RMENU: i32 = 0xA5;
    const VK_LWIN: i32 = 0x5B;
    const VK_RWIN: i32 = 0x5C;

    let read_el = |el: &UIElement, want_text: bool| -> ControlSnap {
        let is_pw = el.is_password().unwrap_or(true);
        let role = match el.get_control_type().ok() {
            Some(ControlType::Edit | ControlType::Document) => "textfield",
            Some(ControlType::ComboBox) => "combobox",
            Some(ControlType::Button) => "button",
            Some(ControlType::MenuItem) => "menuitem",
            Some(ControlType::TabItem) => "tab",
            Some(ControlType::Hyperlink) => "link",
            Some(ControlType::CheckBox) => "checkbox",
            Some(ControlType::RadioButton) => "radio",
            Some(ControlType::ListItem) => "listitem",
            _ => "control",
        };
        let label = el.get_name().unwrap_or_default();
        let cref = make_control(role, &label, is_pw);
        if is_sensitive_control(&cref) {
            return ControlSnap { role: role.into(), label, secure: true, text: None };
        }
        let text = if want_text && is_text_role(role) {
            el.get_pattern::<UIValuePattern>()
                .ok()
                .and_then(|p| p.get_value().ok())
                .filter(|v| !v.is_empty())
        } else {
            None
        };
        ControlSnap { role: role.into(), label, secure: false, text }
    };

    // Clear stale "pressed since last call" bits before starting.
    unsafe {
        let _ = GetAsyncKeyState(VK_LBUTTON);
        let _ = GetAsyncKeyState(VK_RETURN);
        let _ = GetAsyncKeyState(VK_SPACE);
        for vk in (0x30..=0x39).chain(0x41..=0x5A) { let _ = GetAsyncKeyState(vk); }
    }
    let mut was_down = [false; 256];
    let pressed = |vk: i32, was: &mut [bool; 256]| -> bool {
        let st = unsafe { GetAsyncKeyState(vk) } as u16;
        let down = (st & 0x8000) != 0;
        let fresh = (st & 0x0001) != 0 || (down && !was[vk as usize]);
        was[vk as usize] = down;
        fresh
    };
    let held = |vk: i32| -> bool { (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0 };
    let poll_round = |was: &mut [bool; 256]| -> KeyRound {
        let clicked = pressed(VK_LBUTTON, was);
        let ret = pressed(VK_RETURN, was);
        let spc = pressed(VK_SPACE, was);
        let mut keys = Vec::new();
        for vk in (0x30..=0x39).chain(0x41..=0x5A) {
            if pressed(vk, was) {
                keys.push((vk as u8 as char).to_ascii_lowercase());
            }
        }
        let mods = KeyMods {
            ctrl: held(VK_CONTROL),
            alt: held(VK_MENU),
            alt_gr: held(VK_RMENU),
            win: held(VK_LWIN) || held(VK_RWIN),
            shift: held(VK_SHIFT),
        };
        KeyRound { clicked, activate_key: ret || spc, keys, mods }
    };

    let mut desk = crate::cli::desktop(false);
    let ui = UIAutomation::new().ok();
    let mut last_focus_poll = super::ago(1);
    let mut last_focused: Option<ControlSnap> = None;

    while !stop.load(Relaxed) {
        if started.elapsed() >= MAX_RECORD_DURATION {
            *auto_stopped = true;
            break;
        }
        // Drain every watched key and mouse button in every round, before any continue.
        let round = poll_round(&mut was_down);
        let rules = keep_out.refresh_at(Instant::now());

        let _ = desk.attach(None);
        let (app, title) = split_app_title(&desk.app());
        if app.is_empty() || app.eq_ignore_ascii_case("openfall") {
            let _ = decide_round(&round, false);
            thread::sleep(Duration::from_millis(25));
            continue;
        }
        // Kept-out apps and private windows are never read or listened to.
        if rules.app(&app).is_err() || place::private_words(&app) || place::private_words(&title) {
            let _ = decide_round(&round, false);
            obs.handle(
                WatchInput::Focus { app, title, url: None, focused: None, wayland_focus_activates: false },
                rules,
            );
            last_focused = None;
            thread::sleep(Duration::from_millis(50));
            continue;
        }
        let url = if rules.sites() || crate::platform::is_browser(&app) { desk.document_url() } else { None };
        if rules.sites() && rules.document(&app, url.clone()).is_err() {
            let _ = decide_round(&round, false);
            obs.handle(
                WatchInput::Focus { app, title, url, focused: None, wayland_focus_activates: false },
                rules,
            );
            last_focused = None;
            thread::sleep(Duration::from_millis(50));
            continue;
        }

        let action = decide_round(&round, true);
        if action.click {
            let mut pt = Pt::default();
            if unsafe { GetCursorPos(&mut pt) } != 0 {
                if let Some(el) = ui.as_ref().and_then(|u| u.element_from_point(Point::new(pt.x, pt.y)).ok())
                    // A click on the island is none in the app behind it.
                    .filter(|el| el.get_process_id().is_ok_and(|p| p as u32 != std::process::id())) {
                    let control = read_el(&el, false);
                    obs.handle(WatchInput::Click { app: app.clone(), title: title.clone(), url: url.clone(), control }, rules);
                }
            }
        }
        if action.activate {
            if let Some(ctrl_snap) = last_focused.as_ref().filter(|c| is_clickable_role(&c.role)) {
                obs.handle(
                    WatchInput::ActivateFocused { app: app.clone(), title: title.clone(), url: url.clone(), control: ctrl_snap.clone() },
                    rules,
                );
            }
        }
        for keys in action.shortcuts {
            obs.handle(
                WatchInput::Shortcut { app: app.clone(), title: title.clone(), url: url.clone(), keys },
                rules,
            );
        }

        if last_focus_poll.elapsed() >= Duration::from_millis(150) {
            last_focus_poll = Instant::now();
            let focused = ui
                .as_ref()
                .and_then(|u| u.get_focused_element().ok())
                .map(|el| read_el(&el, true));
            last_focused = focused.clone();
            obs.handle(
                WatchInput::Focus { app, title, url, focused, wayland_focus_activates: false },
                rules,
            );
        }
        thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "linux")]
fn run_watch_loop<F: FnMut() -> Rules>(
    stop: &AtomicBool,
    started: Instant,
    keep_out: &mut KeepOutCache<F>,
    obs: &mut Observer,
    auto_stopped: &mut bool,
) {
    let mut probe = crate::platform::WatchProbe::new();
    let x11_buttons = probe.has_x11_pointer();
    let mut last_focus_poll = super::ago(1);
    let mut last_focused: Option<ControlSnap> = None;

    while !stop.load(Relaxed) {
        if started.elapsed() >= MAX_RECORD_DURATION {
            *auto_stopped = true;
            break;
        }
        let rules = keep_out.refresh_at(Instant::now());
        // Poll X11 pointer/keyboard state in every round so events in skipped windows are discarded.
        let x11_ev = x11_buttons.then(|| probe.poll_x11());
        let Some((app, title, win)) = probe.active_window() else {
            thread::sleep(Duration::from_millis(30));
            continue;
        };
        if app.is_empty() || app.eq_ignore_ascii_case("openfall") {
            thread::sleep(Duration::from_millis(30));
            continue;
        }
        // Kept-out apps and private windows are never read or listened to.
        if rules.app(&app).is_err() || place::private_words(&app) || place::private_words(&title) {
            obs.handle(
                WatchInput::Focus { app, title, url: None, focused: None, wayland_focus_activates: false },
                rules,
            );
            last_focused = None;
            thread::sleep(Duration::from_millis(50));
            continue;
        }
        let url = if rules.sites() || crate::platform::is_browser(&app) {
            probe.document_url(&app, &win)
        } else {
            None
        };
        if rules.sites() && rules.document(&app, url.clone()).is_err() {
            obs.handle(
                WatchInput::Focus { app, title, url, focused: None, wayland_focus_activates: false },
                rules,
            );
            last_focused = None;
            thread::sleep(Duration::from_millis(50));
            continue;
        }

        if let Some(ev) = x11_ev {
            if let Some((x, y)) = ev.click {
                if let Some((role, label, secure)) = probe.control_at_point(&win, x, y) {
                    obs.handle(
                        WatchInput::Click {
                            app: app.clone(),
                            title: title.clone(),
                            url: url.clone(),
                            control: ControlSnap { role, label, secure, text: None },
                        },
                        rules,
                    );
                }
            }
            if ev.activate {
                if let Some(ctrl_snap) = last_focused.as_ref().filter(|c| is_clickable_role(&c.role)) {
                    obs.handle(
                        WatchInput::ActivateFocused {
                            app: app.clone(),
                            title: title.clone(),
                            url: url.clone(),
                            control: ctrl_snap.clone(),
                        },
                        rules,
                    );
                }
            }
            if let Some(keys) = ev.shortcut {
                obs.handle(WatchInput::Shortcut { app: app.clone(), title: title.clone(), url: url.clone(), keys }, rules);
            }
        }

        if last_focus_poll.elapsed() >= Duration::from_millis(150) {
            last_focus_poll = Instant::now();
            let focused = probe.focused_control(&win).map(|(role, label, secure, text)| ControlSnap {
                role,
                label,
                secure,
                text,
            });
            last_focused = focused.clone();
            obs.handle(
                WatchInput::Focus {
                    app,
                    title,
                    url,
                    focused,
                    wayland_focus_activates: !x11_buttons,
                },
                rules,
            );
        }
        thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn run_watch_loop<F: FnMut() -> Rules>(
    stop: &AtomicBool,
    started: Instant,
    keep_out: &mut KeepOutCache<F>,
    _obs: &mut Observer,
    auto_stopped: &mut bool,
) {
    while !stop.load(Relaxed) {
        let _ = keep_out.refresh_at(Instant::now());
        if started.elapsed() >= MAX_RECORD_DURATION {
            *auto_stopped = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub(super) struct WatchPending {
    pub json: String,
    pub preview: String,
    pub name: String,
    pub auto_stopped: bool,
}

pub(super) struct WatchUi {
    pub enabled: bool,
    recorder: Option<ActiveRecorder>,
    pub pending: Option<WatchPending>,
    pub routines: Vec<String>,
    rename_from: Option<String>,
    rename_to: String,
}

impl WatchUi {
    pub(super) fn load(enabled: bool) -> Self {
        Self {
            enabled,
            recorder: None,
            pending: None,
            routines: Vec::new(),
            rename_from: None,
            rename_to: String::new(),
        }
    }

    pub(super) fn is_recording(&self) -> bool {
        self.recorder.is_some()
    }

    pub(super) fn refresh(&mut self) {
        if self.enabled {
            self.routines = Store::default_store().and_then(|s| s.list()).unwrap_or_default();
        } else {
            self.routines.clear();
        }
    }

    pub(super) fn start(&mut self, result: &mut String, send: mpsc::Sender<Event>, ctx: egui::Context) {
        if !self.enabled {
            *result = crate::agent::watch::OFF.into();
            return;
        }
        if self.recorder.is_some() {
            *result = "Already watching.".into();
            return;
        }
        self.recorder = Some(ActiveRecorder::start(send, ctx));
        result.clear();
    }

    pub(super) fn stop_with_saved_ctx(&mut self, auto_stopped: bool, result: &mut String, send: mpsc::Sender<Event>) {
        let Some(rec) = self.recorder.take() else { return };
        let ctx = rec.ctx.clone();
        self.finish_stop(rec, auto_stopped, result, send, ctx);
    }

    pub(super) fn stop(&mut self, auto_stopped: bool, result: &mut String, send: mpsc::Sender<Event>, ctx: egui::Context) {
        let Some(rec) = self.recorder.take() else { return };
        self.finish_stop(rec, auto_stopped, result, send, ctx);
    }

    fn finish_stop(&mut self, rec: ActiveRecorder, auto_stopped: bool, result: &mut String, send: mpsc::Sender<Event>, ctx: egui::Context) {
        *result = "Preparing learned routine…".into();
        thread::spawn(move || {
            let raw = rec.stop();
            if raw.is_empty() {
                let msg = if auto_stopped {
                    "Stopped watching after 15 minutes (no steps recorded)."
                } else {
                    "Stopped watching (no steps recorded)."
                };
                let _ = send.send(Event::Said(msg.into()));
                ctx.request_repaint();
                return;
            }
            let Ok(json) = serde_json::to_string(&raw) else {
                let _ = send.send(Event::Said("Could not serialize recorded steps.".into()));
                ctx.request_repaint();
                return;
            };
            let preview = run_watch_finish("My Routine", false, &json).unwrap_or_else(|e| e);
            let _ = send.send(Event::WatchReady { json, preview, auto_stopped });
            ctx.request_repaint();
        });
    }

    pub(super) fn draw_menu(
        &mut self,
        ui: &mut egui::Ui,
        result: &mut String,
        send: &mpsc::Sender<Event>,
        ctx: &egui::Context,
        start_task: &mut Option<String>,
    ) {
        let mut on = self.enabled;
        if super::controls::switch(ui, &mut on, "Learn by watching", "Say “watch me”, do it once, then ask for it by name")
            .on_hover_text("Off by default. When on, say “watch me” to teach Openfall a routine.")
            .changed()
        {
            if preference("learn-by-watching", on).is_ok() {
                self.enabled = on;
                if !on {
                    if let Some(rec) = self.recorder.take() {
                        rec.cancel();
                    }
                    self.pending = None;
                    self.routines.clear();
                    *result = "Learn by watching is off.".into();
                } else {
                    self.refresh();
                    *result = "Learn by watching is on. Say “watch me” to record a routine.".into();
                }
            } else {
                *result = "Could not save Learn by watching setting.".into();
            }
        }
        if !self.enabled {
            return;
        }
        let label = if self.recorder.is_some() { "Watching you now" } else { "New routine" };
        ui.menu_button(label, |ui| {
            if self.recorder.is_some() {
                if ui.button("● Stop watching").clicked() {
                    self.stop(false, result, send.clone(), ctx.clone());
                    ui.close_menu();
                }
            } else if ui.button("Start watching").clicked() {
                self.start(result, send.clone(), ctx.clone());
                ui.close_menu();
            }
            if !self.routines.is_empty() {
                ui.separator();
                let mut run_name = None;
                let mut delete_name = None;
                let mut do_rename: Option<(String, String)> = None;
                for name in &self.routines {
                    ui.menu_button(name, |ui| {
                        if ui.button("Run").clicked() {
                            run_name = Some(name.clone());
                            ui.close_menu();
                        }
                        if self.rename_from.as_deref() == Some(name.as_str()) {
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut self.rename_to).desired_width(130.));
                                if ui.button("Save").clicked() {
                                    let next = self.rename_to.trim().to_owned();
                                    if !next.is_empty() {
                                        do_rename = Some((name.clone(), next));
                                    }
                                    self.rename_from = None;
                                    ui.close_menu();
                                }
                            });
                        } else if ui.button("Rename…").clicked() {
                            self.rename_from = Some(name.clone());
                            self.rename_to = name.clone();
                        }
                        if ui.button("Delete").clicked() {
                            delete_name = Some(name.clone());
                            ui.close_menu();
                        }
                    });
                }
                if let Some(name) = run_name {
                    *start_task = Some(format!("run routine {name}"));
                }
                if let Some((old, new)) = do_rename {
                    if let Ok(store) = Store::default_store() {
                        match store.rename(&old, &new) {
                            Ok(r) => {
                                *result = format!("Renamed to “{}”.", r.name);
                                self.refresh();
                            }
                            Err(e) => *result = e,
                        }
                    }
                }
                if let Some(name) = delete_name {
                    if let Ok(store) = Store::default_store() {
                        match store.delete(&name) {
                            Ok(()) => {
                                *result = format!("Deleted routine “{name}”.");
                                self.refresh();
                            }
                            Err(e) => *result = e,
                        }
                    }
                }
            }
        });
    }

    pub(super) fn draw_save_prompt(
        &mut self,
        ui: &mut egui::Ui,
        result: &mut String,
        send: &mpsc::Sender<Event>,
        ctx: &egui::Context,
    ) {
        let Some(p) = self.pending.as_mut() else { return };
        ui.strong(if p.auto_stopped { "Stopped watching (15-minute limit)" } else { "Save learned routine?" });
        ui.small(&p.preview);
        let mut save = false;
        let mut discard = false;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(180.).hint_text("Routine name"));
            if ui.button("Save").clicked() { save = true; }
            if ui.button("Discard").clicked() { discard = true; }
        });
        if save {
            if let Some(p) = self.pending.take() {
                let chosen = if p.name.trim().is_empty() { "My Routine".into() } else { p.name.trim().to_owned() };
                let json = p.json;
                let tx = send.clone();
                let ctx = ctx.clone();
                *result = format!("Saving routine “{chosen}”…");
                thread::spawn(move || {
                    let msg = match run_watch_finish(&chosen, true, &json) {
                        Ok(_) => format!("Saved routine “{chosen}”."),
                        Err(e) => e,
                    };
                    let _ = tx.send(Event::Said(msg));
                    ctx.request_repaint();
                });
            }
        } else if discard {
            self.pending = None;
            *result = "Discarded.".into();
        }
    }
}

fn run_watch_finish(name: &str, save: bool, json: &str) -> Result<String, String> {
    let raw: Vec<RawEvent> = serde_json::from_str(json).map_err(|_| "Invalid recorded events")?;
    let rules = crate::keep_out::current();
    let mut recorder = crate::agent::watch::record::Recorder::start(&rules);
    for event in raw {
        if !recorder.push(event) { break; }
    }
    let routine = recorder.finish(name);
    if save {
        Store::default_store().and_then(|store| store.save(&routine)).map_err(crate::providers::redact::scrub)?;
    }
    Ok(routine.plain_summary().trim().to_owned())
}

#[test]
fn preview_uses_the_recorder_in_process() {
    assert!(run_watch_finish("Blue hills",false,"[]").unwrap().contains("Blue hills"));
    assert!(run_watch_finish("Blue hills",false,"[{}]").is_err());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::watch::record::Recorder;

    #[test]
    fn focus_changes_do_not_become_clicks_but_real_clicks_activation_and_shortcuts_do() {
        let rules = Rules::default();
        let mut obs = Observer::default();
        // Tabbing onto a button or list item must NOT record a click.
        obs.handle(
            WatchInput::Focus {
                app: "Notes".into(),
                title: "Draft".into(),
                url: None,
                focused: Some(ControlSnap { role: "button".into(), label: "TabTarget".into(), ..Default::default() }),
                wayland_focus_activates: false,
            },
            &rules,
        );
        // Real mouse click DOES record a click.
        obs.handle(
            WatchInput::Click {
                app: "Notes".into(),
                title: "Draft".into(),
                url: None,
                control: ControlSnap { role: "button".into(), label: "Save".into(), ..Default::default() },
            },
            &rules,
        );
        // Enter/Space on a focused button DOES record a click.
        obs.handle(
            WatchInput::ActivateFocused {
                app: "Notes".into(),
                title: "Draft".into(),
                url: None,
                control: ControlSnap { role: "button".into(), label: "Export".into(), ..Default::default() },
            },
            &rules,
        );
        // Modifier shortcut DOES record a shortcut.
        obs.handle(
            WatchInput::Shortcut { app: "Notes".into(), title: "Draft".into(), url: None, keys: "ctrl+s".into() },
            &rules,
        );
        let raw = obs.finish();
        let json = serde_json::to_string(&raw).unwrap();
        assert!(!json.contains("TabTarget"), "focus change recorded as click: {json}");
        assert!(json.contains("Save"));
        assert!(json.contains("Export"));
        assert!(json.contains("ctrl+s"));
    }

    #[test]
    fn what_is_typed_into_a_field_without_a_name_is_kept() {
        let mut obs = Observer::default();
        for text in ["", "violet", "violet sky"] {
            let focused = Some(ControlSnap { role: "textfield".into(), text: Some(text.into()), ..Default::default() });
            obs.handle(WatchInput::Focus { app: "Notes".into(), title: "Draft".into(), url: None, focused, wayland_focus_activates: false }, &Rules::default());
        }
        assert!(matches!(obs.finish().last(), Some(RawEvent::FieldText { text, .. }) if text == "violet sky"));
    }

    #[test]
    fn observer_whole_word_sensitivity_and_kept_out_apps() {
        let rules = Rules::parse("1Password");
        let mut obs = Observer::default();
        // "Shipping address", "Opinion", "Typing" contain "pin" as substring and must NOT be blocked.
        for (label, text) in [
            ("Shipping address", "1234 Oak St"),
            ("Opinion", "1234"),
            ("Typing", "hello world"),
        ] {
            obs.handle(
                WatchInput::Focus {
                    app: "Notes".into(),
                    title: "Order".into(),
                    url: None,
                    focused: Some(ControlSnap {
                        role: "textfield".into(),
                        label: label.into(),
                        text: Some(text.into()),
                        ..Default::default()
                    }),
                    wayland_focus_activates: false,
                },
                &rules,
            );
        }
        // "PIN" IS sensitive and must be blocked.
        obs.handle(
            WatchInput::Focus {
                app: "Notes".into(),
                title: "Order".into(),
                url: None,
                focused: Some(ControlSnap {
                    role: "textfield".into(),
                    label: "PIN".into(),
                    text: Some("9876".into()),
                    ..Default::default()
                }),
                wayland_focus_activates: false,
            },
            &rules,
        );
        // Kept-out app ("1Password") must be skipped immediately.
        obs.handle(
            WatchInput::Click {
                app: "1Password".into(),
                title: "Vault".into(),
                url: None,
                control: ControlSnap { role: "button".into(), label: "Copy".into(), ..Default::default() },
            },
            &rules,
        );
        let raw = obs.finish();
        let json = serde_json::to_string(&raw).unwrap();
        assert!(json.contains("1234 Oak St"), "Shipping address was wrongly blocked: {json}");
        assert!(json.contains("Opinion"), "Opinion was wrongly blocked: {json}");
        assert!(json.contains("hello world"), "Typing was wrongly blocked: {json}");
        assert!(!json.contains("9876"), "PIN leaked: {json}");
        assert!(!json.contains("1Password"), "kept-out app leaked: {json}");
        assert!(!json.contains("Copy"), "kept-out click leaked: {json}");

        // Same RawEvent JSON format feeds directly into `openfall watch finish` (Recorder).
        let parsed: Vec<RawEvent> = serde_json::from_str(&json).unwrap();
        let mut rec = Recorder::start(&rules);
        for ev in parsed {
            assert!(rec.push(ev));
        }
        let routine = rec.finish("Order");
        assert!(!routine.steps.is_empty());
    }

    #[test]
    fn observer_blocks_kept_out_websites_and_unreadable_browser_urls() {
        let rules = Rules::parse("bank.example");
        let mut obs = Observer::default();

        // Allowed page in browser records normally.
        obs.handle(
            WatchInput::Click {
                app: "Firefox".into(),
                title: "Docs".into(),
                url: Some("https://docs.example/page".into()),
                control: ControlSnap { role: "button".into(), label: "OpenDocs".into(), ..Default::default() },
            },
            &rules,
        );
        // Kept-out website: focus, field text, click, activate, and shortcut are all blocked.
        obs.handle(
            WatchInput::Focus {
                app: "Firefox".into(),
                title: "Account".into(),
                url: Some("https://my.bank.example/transfer".into()),
                focused: Some(ControlSnap {
                    role: "textfield".into(),
                    label: "Routing".into(),
                    text: Some("secret-routing-value".into()),
                    ..Default::default()
                }),
                wayland_focus_activates: false,
            },
            &rules,
        );
        obs.handle(
            WatchInput::Click {
                app: "Firefox".into(),
                title: "Account".into(),
                url: Some("https://my.bank.example/transfer".into()),
                control: ControlSnap { role: "button".into(), label: "WireMoney".into(), ..Default::default() },
            },
            &rules,
        );
        obs.handle(
            WatchInput::Shortcut {
                app: "Firefox".into(),
                title: "Account".into(),
                url: Some("https://my.bank.example/transfer".into()),
                keys: "ctrl+c".into(),
            },
            &rules,
        );
        // Unreadable browser URL while keep-out holds any website is also treated as kept out.
        obs.handle(
            WatchInput::Click {
                app: "Firefox".into(),
                title: "Unknown".into(),
                url: None,
                control: ControlSnap { role: "button".into(), label: "HiddenButton".into(), ..Default::default() },
            },
            &rules,
        );
        // Non-browser app with no URL is still allowed when only websites are in keep-out.
        obs.handle(
            WatchInput::Click {
                app: "Notes".into(),
                title: "Draft".into(),
                url: None,
                control: ControlSnap { role: "button".into(), label: "SaveNote".into(), ..Default::default() },
            },
            &rules,
        );

        let raw = obs.finish();
        let json = serde_json::to_string(&raw).unwrap();
        assert!(json.contains("OpenDocs"), "allowed site click missing: {json}");
        assert!(json.contains("SaveNote"), "non-browser click missing: {json}");
        assert!(!json.contains("secret-routing-value"), "kept-out field leaked: {json}");
        assert!(!json.contains("WireMoney"), "kept-out click leaked: {json}");
        assert!(!json.contains("ctrl+c"), "kept-out shortcut leaked: {json}");
        assert!(!json.contains("HiddenButton"), "unreadable browser page leaked: {json}");

        // Without any website in keep-out, a browser with url: None is allowed.
        let app_only = Rules::parse("1Password");
        let mut obs2 = Observer::default();
        obs2.handle(
            WatchInput::Click {
                app: "Firefox".into(),
                title: "Page".into(),
                url: None,
                control: ControlSnap { role: "button".into(), label: "AllowedNoUrl".into(), ..Default::default() },
            },
            &app_only,
        );
        let json2 = serde_json::to_string(&obs2.finish()).unwrap();
        assert!(json2.contains("AllowedNoUrl"), "browser without site rules was wrongly blocked: {json2}");

        // Recorder also blocks browser SwitchApp with missing URL when site rules exist.
        let mut rec = Recorder::start(&rules);
        rec.push(RawEvent::SwitchApp {
            app: "Firefox".into(),
            window_kind: WindowKind::Browser,
            url: None,
            private_window: false,
        });
        rec.push(RawEvent::Click {
            app: "Firefox".into(),
            window_kind: WindowKind::Browser,
            control: make_control("button", "ShouldNotSave", false),
            private_window: false,
        });
        let rec_json = serde_json::to_string(rec.events()).unwrap();
        assert!(!rec_json.contains("ShouldNotSave"), "Recorder leaked click after unreadable browser URL: {rec_json}");
    }

    #[test]
    fn keep_out_cache_reads_at_start_and_refreshes_at_most_once_per_second() {
        let loads = std::cell::Cell::new(0usize);
        let mut cache = KeepOutCache::new(|| {
            let n = loads.get() + 1;
            loads.set(n);
            if n == 1 { Rules::default() } else { Rules::parse("bank.example") }
        });
        assert_eq!(loads.get(), 1);
        assert!(!cache.rules.sites());
        let t0 = cache.checked;
        assert!(!cache.refresh_at(t0 + Duration::from_millis(500)).sites());
        assert_eq!(loads.get(), 1);
        assert!(cache.refresh_at(t0 + Duration::from_secs(1)).sites());
        assert_eq!(loads.get(), 2);
        assert!(cache.refresh_at(t0 + Duration::from_millis(1500)).sites());
        assert_eq!(loads.get(), 2);
    }
}
