//! Windows and Linux overlay: the same picture as the macOS helper. Openfall's
//! own pointer (`pointer.rs`) flies to each place and is pressed there. Drawings
//! the person asked for are here too, and without the bar a card with the steps.
//! The window is transparent, click-through, never takes focus and (on Windows) is
//! excluded from screen capture so models never see it.
//!
//! Reads the JSON-lines protocol from `show.rs` on stdin; prints `stop` when
//! the person presses Escape twice (Windows and Linux X11; elsewhere use the bar's Stop).
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, ViewportCommand};
use super::pointer::{Glow, Mood, Pointer, Tint};
use serde_json::Value;
use std::{
    io::{self, BufRead},
    sync::mpsc,
    time::{Duration, Instant},
};

const TITLE: &str = "Openfall overlay";
/// The usual colour of the pointer, as on the Mac.
const ACCENT: Color32 = Color32::from_rgb(64, 140, 255);
const INK: Color32 = Color32::from_rgb(250, 248, 242);

#[cfg(windows)]
pub(super) fn exclude_window(title: &str) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowExW(parent: isize, after: isize, class: *const u16, title: *const u16) -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
        fn GetWindowDisplayAffinity(hwnd: isize, affinity: *mut u32) -> i32;
    }
    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
    // Another Openfall may have a window of the same name.
    let (mut hwnd, mut whose) = (0, 0);
    loop {
        hwnd = unsafe { FindWindowExW(0, hwnd, std::ptr::null(), title.as_ptr()) };
        if hwnd == 0 { return false; }
        unsafe { GetWindowThreadProcessId(hwnd, &mut whose) };
        if whose == std::process::id() { break; }
    }
    let mut now = 0;
    // Asked with every picture: said again to Windows each time, the window would be put together anew each time.
    unsafe { GetWindowDisplayAffinity(hwnd, &mut now) != 0 && now == 0x11 || SetWindowDisplayAffinity(hwnd, 0x11) != 0 }
}

struct Step {
    id: u64,
    text: String,
    state: String,
}

struct Overlay {
    rx: mpsc::Receiver<Option<Value>>,
    look: crate::ui::look::Look,
    status: String,
    steps: Vec<Step>,
    /// The bar has started it and keeps it: the pointer is always there.
    persistent: bool,
    born: Instant,
    hand: Pointer,
    /// While several work at once each has a pointer of its own.
    workers: Vec<(String, Pointer)>,
    glow: Option<Glow>,
    /// Something the person is shown, with its words and until when.
    mark: Option<(Rect, String, Instant)>,
    /// Where it rests before it has worked, where it comes from, and when.
    home: Option<(Pos2, Option<(Pos2, Instant)>)>,
    /// A task is at work.
    active: bool,
    sketches: Vec<Value>,
    last: Instant,
    closing: Option<Instant>,
    display: Option<Rect>,
    window: Option<[f64; 4]>,
    scale: f32,
    placed: Instant,
    badges: Vec<[f64; 4]>,
    numbered: Instant,
    esc: (bool, Option<Instant>),
    /// The window an app under Wayland told of, and where on the screen it begins.
    #[cfg(target_os = "linux")]
    stands: Option<([f64; 4], Option<[f64; 2]>)>,
    #[cfg(target_os = "linux")]
    x11_esc: Option<(x11rb::rust_connection::RustConnection, u8)>,
    #[cfg(windows)]
    hidden: bool,
}

#[cfg(target_os = "linux")]
fn init_x11_escape() -> Option<(x11rb::rust_connection::RustConnection, u8)> {
    use x11rb::{connection::Connection as _, protocol::xproto::ConnectionExt as _};
    if cfg!(test) || crate::platform::wayland() { return None; }
    let (c, _) = x11rb::connect(None).ok()?;
    let setup = c.setup();
    let first = setup.min_keycode;
    let keys = c.get_keyboard_mapping(first, setup.max_keycode - first + 1).ok()?.reply().ok()?;
    let each = keys.keysyms_per_keycode.max(1) as usize;
    let offset = keys.keysyms.chunks(each).position(|row| row[0] == 0xff1b)?;
    let code = first.checked_add(u8::try_from(offset).ok()?)?;
    Some((c, code))
}

#[cfg(any(target_os = "linux", test))]
fn parse_gsettings_reduce_motion(output: &str) -> bool {
    output.trim().eq_ignore_ascii_case("false")
}

fn system_reduce_motion() -> bool {
    if let Ok(v) = std::env::var("OPENFALL_REDUCE_MOTION") {
        if v == "1" { return true; }
        if v == "0" { return false; }
    }
    if cfg!(test) { return false; }
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, out: *mut i32, win_ini: u32) -> i32;
        }
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        let mut enabled: i32 = 1;
        if unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut enabled, 0) } != 0 {
            return enabled == 0;
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
        {
            if out.status.success() {
                return parse_gsettings_reduce_motion(&String::from_utf8_lossy(&out.stdout));
            }
        }
    }
    false
}

impl Overlay {
    #[cfg(test)]
    fn new(rx: mpsc::Receiver<Option<Value>>) -> Self { Self::with_look(rx, false, crate::ui::look::Look::default()) }
    fn with_look(rx: mpsc::Receiver<Option<Value>>, persistent: bool, look: crate::ui::look::Look) -> Self {
        let mut hand = Pointer::new(Tint::of(look.color));
        (hand.speed, hand.still) = (look.speed.factor(), system_reduce_motion());
        Overlay {
            rx,
            look,
            status: String::new(),
            steps: vec![],
            persistent,
            born: Instant::now(),
            hand,
            workers: vec![],
            glow: None,
            mark: None,
            home: None,
            active: false,
            sketches: vec![],
            last: Instant::now(),
            closing: None,
            display: None,
            window: None,
            scale: 0.,
            placed: Instant::now(),
            badges: vec![],
            numbered: Instant::now(),
            esc: (false, None),
            #[cfg(target_os = "linux")]
            stands: None,
            #[cfg(target_os = "linux")]
            x11_esc: init_x11_escape(),
            #[cfg(windows)]
            hidden: false,
        }
    }
    fn now(&self) -> f64 { self.born.elapsed().as_secs_f64() }
    fn accent(&self) -> Color32 {
        if self.look.color == super::look::Color::Usual { return ACCENT; }
        let [r, g, b] = self.look.color.rgb();
        Color32::from_rgb(r, g, b)
    }
    fn accent_ink(&self) -> Color32 {
        if self.look.color == super::look::Color::Usual { return Color32::WHITE; }
        let [r, g, b] = self.look.color.ink_rgb();
        Color32::from_rgb(r, g, b)
    }
    /// A place in points of this window, from one on the whole desktop.
    fn here(&self, x: f64, y: f64) -> Option<Pos2> { local([x - 0.5, y - 0.5, 1., 1.], self.display, self.scale).map(|r| r.center()) }
    fn middle(&self, rect: &Value) -> Option<Pos2> {
        let [x, y, w, h] = serde_json::from_value::<[f64; 4]>(rect.clone()).ok()?;
        self.here(x + w / 2., y + h / 2.)
    }
    fn pair(&self, v: &Value) -> Option<Pos2> { self.here(v[0].as_f64()?, v[1].as_f64()?) }
    /// The pointers of the jobs at work, each in its colour and with its name.
    fn roster(&mut self, jobs: &Value) {
        let now = self.now();
        let jobs: Vec<(String, String, [u8; 3])> = jobs.as_array().into_iter().flatten()
            .filter_map(|j| Some((j["id"].as_str()?.to_owned(), j["label"].as_str()?.to_owned(), serde_json::from_value(j["rgb"].clone()).ok()?))).collect();
        self.workers.retain(|(id, _)| jobs.iter().any(|j| j.0 == *id));
        let from = self.hand.where_at(now).unwrap_or(pos2(200., 200.));
        for (i, (id, label, rgb)) in jobs.into_iter().enumerate() {
            if self.workers.iter().any(|w| w.0 == id) { continue; }
            let mut p = Pointer::new(Tint::one(rgb));
            (p.speed, p.still, p.name) = (self.hand.speed, self.hand.still, Some(label));
            p.place(from + vec2(-60., i as f32 * 36.));
            p.show(now);
            self.workers.push((id, p));
        }
    }
    fn apply(&mut self, ctx: &egui::Context, #[allow(unused_mut)] mut v: Value) {
        self.last = Instant::now();
        #[cfg(target_os = "linux")]
        if !cfg!(test) && crate::platform::wayland() {
            if let Ok(window) = serde_json::from_value::<[f64; 4]>(v["window"].clone()) {
                // Asked once for each window, not for each move.
                if self.stands.as_ref().is_none_or(|(of, _)| *of != window) {
                    self.stands = Some((window, stands_at(window, &crate::platform::displays(), crate::platform::work_area())));
                }
                v = put_at(v, self.stands.as_ref().and_then(|(_, at)| *at));
            }
        }
        let ev = v["ev"].as_str().unwrap_or_default();
        if ev == "workers" { self.roster(&v["jobs"]); return; }
        if ev == "colour" {
            // The bar tells of all of them itself.
            if self.persistent { return; }
            if let (Some(name), Ok(rgb)) = (v["task"].as_str().filter(|t| !t.is_empty()), serde_json::from_value::<[u8; 3]>(v["rgb"].clone())) {
                (self.hand.tint, self.hand.name) = (Tint::one(rgb), Some(name.to_owned()));
            } else { (self.hand.tint, self.hand.name) = (Tint::of(self.look.color), None); }
            return;
        }
        let shown = &v["shapes"][0];
        let locate = ev == "draw" && shown["locate"] == true;
        let window: Option<[f64; 4]> = serde_json::from_value(if locate { shown["rect"].clone() } else { v["window"].clone() }).ok();
        // What the bar says of its own is about no window.
        let elsewhere = window != self.window && !matches!(ev, "home" | "leave" | "state" | "look" | "rest");
        if elsewhere {
            self.badges.clear();
            if !locate { self.sketches.clear(); }
            self.window = window;
        }
        // Asking for the screens takes longer than all the rest: not many times a second.
        if ev != "at" || elsewhere || self.display.is_none() {
            self.place(ctx);
        }
        let now = self.now();
        // Moments come on the clock that all programs here share.
        let until = |v: &Value| v.as_f64().map(|t| t - std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64());
        let text = v["text"].as_str().unwrap_or_default().to_owned();
        let mood = v["state"].as_str().and_then(Mood::parse).filter(|_| ev == "state");
        let starts = matches!(ev, "status" | "step" | "aim" | "click" | "at") || mood.is_some_and(Mood::starts);
        if starts { self.active = true; }
        let mut hand = match v["worker"].as_str().and_then(|id| self.workers.iter().position(|w| w.0 == id)) {
            Some(i) => std::mem::replace(&mut self.workers[i].1, Pointer::new(self.hand.tint)),
            None => std::mem::replace(&mut self.hand, Pointer::new(Tint::of(self.look.color))),
        };
        if matches!(ev, "aim" | "click" | "end") || mood.is_some_and(|m| !m.starts()) { hand.let_go(now); }
        if matches!(ev, "aim" | "click" | "at") && !hand.placed() {
            hand.place(self.home.map(|h| h.0).unwrap_or_else(|| ctx.screen_rect().center()));
        }
        match ev {
            "home" => if let Some(at) = self.pair(&v["at"]) {
                let from = self.pair(&v["from"]).filter(|_| !hand.still && !hand.placed());
                self.home = Some((at, from.map(|p| (p, Instant::now() + Duration::from_secs_f64(v["after"].as_f64().unwrap_or(0.).clamp(0., 5.))))));
                if from.is_none() && !hand.aimed { if hand.placed() { hand.fly(at, None, now); } else { hand.place(at); hand.show(now); } }
            },
            "leave" => if let Some(at) = self.pair(&v["to"]) {
                self.home = None;
                if hand.seen() && !hand.still { hand.fly(at, Some(0.3), now); }
                self.closing = Some(Instant::now() + Duration::from_millis(200));
            },
            "state" => if let Some(m) = mood {
                hand.set(m, now);
                if m == Mood::Idle { self.active = false; }
            },
            // An engine that was ended by force could not tell that the work is over.
            "rest" => {
                self.active = false;
                if hand.mood().starts() { hand.set(Mood::Idle, now); }
            }
            "at" => if let Some(p) = v["x"].as_f64().zip(v["y"].as_f64()).and_then(|(x, y)| self.here(x, y)) {
                if !matches!(hand.mood(), Mood::Approval | Mood::Asking) { hand.set(Mood::Working, now); }
                hand.go_along(p, v["down"] == true, now);
            },
            "badges" => {
                self.badges = serde_json::from_value(v["rects"].clone()).unwrap_or_default();
                self.numbered = Instant::now();
            }
            "status" => { self.status = text; hand.thinks(now); }
            "say" => self.status = text,
            "end" => {
                self.badges.clear();
                self.active = false;
                hand.set(if text.starts_with("Stopped") || text.starts_with("Error") { Mood::Error } else { Mood::Done }, now);
                self.status = text;
            }
            "step" => {
                let id = v["id"].as_u64().unwrap_or(0);
                let state = v["state"].as_str().unwrap_or("run").to_owned();
                if state == "ask" { hand.set(Mood::Approval, now); } else if state == "run" && matches!(hand.mood(), Mood::Approval | Mood::Asking) { hand.set(Mood::Working, now); }
                match self.steps.iter_mut().find(|s| s.id == id) {
                    Some(s) => {
                        s.text = text;
                        s.state = state;
                    }
                    None => self.steps.push(Step { id, text, state }),
                }
                if self.steps.len() > 6 {
                    self.steps.remove(0);
                }
            }
            "draw" if locate => {
                if let Some(rect) = window.and_then(|r| local(r, self.display, self.scale)) {
                    self.mark = Some((rect, shown["text"].as_str().unwrap_or_default().to_owned(), Instant::now() + Duration::from_secs(6)));
                }
            }
            "draw" => {
                if let Some(arr) = v["shapes"].as_array() {
                    self.sketches.extend(arr.iter().cloned());
                }
            }
            "clear" => {
                self.sketches.clear();
                self.mark = None;
            }
            "look" => {
                self.look = crate::ui::look::Look::from_value(&v);
                (hand.tint, hand.speed) = (Tint::of(self.look.color), self.look.speed.factor());
                if v["sample"] == true && !self.active {
                    let middle = ctx.screen_rect().center();
                    hand.place(middle - vec2(110., -24.));
                    hand.show(now);
                    hand.fly(middle, None, now);
                    self.mark = Some((Rect::from_center_size(middle, vec2(44., 44.)), "Openfall".into(), Instant::now() + Duration::from_millis(2200)));
                    if !self.persistent { self.closing = Some(Instant::now() + Duration::from_millis(2200)); }
                }
            }
            "aim" => if let Some(p) = self.middle(&v["rect"]) {
                self.mark = None;
                hand.set(Mood::Working, now);
                hand.fly(p, until(&v["land"]), now);
                hand.aimed = true;
            },
            "click" => if let Some(p) = self.middle(&v["rect"]).or_else(|| self.pair(&v["at"])) {
                self.mark = None;
                hand.set(Mood::Working, now);
                let down = now + until(&v["down"]).unwrap_or(0.05);
                hand.click(p, down, now + until(&v["up"]).unwrap_or(0.12), now);
            },
            _ => {}
        }
        match v["worker"].as_str().and_then(|id| self.workers.iter().position(|w| w.0 == id)) { Some(i) => self.workers[i].1 = hand, None => self.hand = hand }
    }
    fn place(&mut self, ctx: &egui::Context) {
        let scale = ctx.pixels_per_point();
        self.placed = Instant::now();
        let screens = crate::platform::displays();
        let display = crate::ui::show::choose(&screens, self.window).and_then(|r| local(r, None, 1.))
            .or_else(|| ctx.input(|i| i.viewport().monitor_size).map(|size| Rect::from_min_size(Pos2::ZERO, size * scale)));
        if self.display != display || self.scale != scale {
            if let Some(r) = display {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(r.min / scale));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(r.size() / scale));
            }
            if let Some(old) = self.display {
                let shift = old.min - display.unwrap_or(old).min;
                let project = |p: Pos2| (p * self.scale + shift) / scale;
                self.hand.shift(project);
                for (_, p) in &mut self.workers { p.shift(project); }
                self.mark = self.mark.take().map(|(r, text, until)| (Rect::from_min_max(project(r.min), project(r.max)), text, until));
                self.home = self.home.map(|(at, from)| (project(at), from.map(|(p, t)| (project(p), t))));
            }
            self.display = display;
            self.scale = scale;
        }
    }
    fn alpha(&self) -> f32 { self.closing.map_or(1., |at| 1. - (Instant::now().saturating_duration_since(at).as_secs_f32() / 0.3).min(1.)) }
    fn step_escape(&mut self, down: bool, now: Instant) -> bool {
        let mut triggered = false;
        if down && !self.esc.0 {
            if self.esc.1.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(800)) {
                triggered = true;
                self.esc.1 = None;
            } else {
                self.esc.1 = Some(now);
            }
        }
        self.esc.0 = down;
        triggered
    }
    fn escape_down(&self) -> bool {
        #[cfg(windows)]
        {
            #[link(name = "user32")]
            extern "system" {
                fn GetAsyncKeyState(key: i32) -> i16;
            }
            (unsafe { GetAsyncKeyState(0x1B) }) as u16 & 0x8000 != 0
        }
        #[cfg(target_os = "linux")]
        {
            use x11rb::protocol::xproto::ConnectionExt as _;
            let Some((c, code)) = &self.x11_esc else { return false };
            let Ok(cookie) = c.query_keymap() else { return false };
            let Ok(reply) = cookie.reply() else { return false };
            let byte = (*code / 8) as usize;
            let bit = *code % 8;
            reply.keys.get(byte).is_some_and(|b| (b & (1 << bit)) != 0)
        }
    }
    fn watch_escape(&mut self) {
        let down = self.escape_down();
        if self.step_escape(down, Instant::now()) {
            println!("stop");
            let _ = io::Write::flush(&mut io::stdout());
            self.status = "Stopping…".into();
        }
    }
    /// Next wake needed for animation or expiry; None when completely still (stdin wakes us).
    fn next_repaint(&self, now: Instant) -> Option<Duration> {
        let mut wake: Option<Duration> = None;
        let mut need = |d: Duration| wake = Some(wake.map_or(d, |w| w.min(d)));
        let t = now.saturating_duration_since(self.born).as_secs_f64();
        for p in std::iter::once(&self.hand).filter(|_| self.workers.is_empty()).chain(self.workers.iter().map(|w| &w.1)) {
            if let Some(s) = p.next(t) { need(Duration::from_secs_f64(s)); }
        }
        if let Some(at) = self.closing { need(at.saturating_duration_since(now).max(Duration::from_millis(8))); }
        if let Some((_, Some((_, at)))) = &self.home { need(at.saturating_duration_since(now)); }
        if let Some((_, _, until)) = &self.mark { need(until.saturating_duration_since(now)); }
        if !self.badges.is_empty() {
            if let Some(left) = Duration::from_secs(20).checked_sub(now.saturating_duration_since(self.numbered)) { need(left); }
        }
        if self.watches_escape() { need(Duration::from_millis(120)); }
        wake
    }
    /// Escape only stops something that is at work.
    fn watches_escape(&self) -> bool {
        #[cfg(target_os = "linux")]
        if self.x11_esc.is_none() { return false; }
        self.active || !self.persistent && self.closing.is_none()
    }
}

impl eframe::App for Overlay {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0., 0., 0., 0.]
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        #[cfg(windows)]
        if !self.hidden {
            self.hidden = std::env::var("OPENFALL_OVERLAY_IN_CAPTURES").as_deref() == Ok("1") || exclude_window(TITLE);
        }
        if self.watches_escape() { self.watch_escape(); }
        if self.scale != ctx.pixels_per_point() || self.placed.elapsed() >= Duration::from_secs(3) {
            self.place(ctx);
        }
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Some(v) => self.apply(ctx, v),
                None => {
                    self.active = false;
                    let mut at = Instant::now() + Duration::from_millis(if self.persistent { 0 } else { 1300 });
                    if let Some((_, _, until)) = &self.mark { at = at.max(*until); }
                    if !self.persistent && !self.sketches.is_empty() { at = at.max(self.last + Duration::from_secs(30)); }
                    if !self.badges.is_empty() { at = at.max(self.numbered + Duration::from_secs(20)); }
                    self.closing.get_or_insert(at);
                }
            }
        }
        if self.closing.is_some_and(|at| at.elapsed() > Duration::from_millis(350)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let now = self.now();
        if let Some((at, Some((from, _)))) = self.home.filter(|h| h.1.is_some_and(|(_, t)| t <= Instant::now())) {
            self.home = Some((at, None));
            // A task was quicker.
            if !self.hand.aimed { self.hand.place(from); self.hand.show(now); self.hand.fly(at, Some(0.45), now); }
        }
        if self.mark.as_ref().is_some_and(|m| m.2 <= Instant::now()) {
            self.mark = None;
            if let Some((home, _)) = self.home.filter(|_| !self.hand.aimed) { self.hand.fly(home, None, now); }
        }
        let a = self.alpha();
        let fade = |c: Color32, k: f32| c.gamma_multiply(a * k);
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("overlay"));
        let painter = ctx.layer_painter(layer);

        let accent = self.accent();
        let accent_ink = self.accent_ink();
        let word_size = self.look.size.points();

        for s in &self.sketches {
            paint_sketch(&painter, s, self.display, self.scale, accent, word_size, fade);
        }
        if let Some((rect, text, _)) = &self.mark {
            painter.rect_stroke(rect.expand(5.), 5., Stroke::new(7., fade(Color32::BLACK, 0.5)), egui::StrokeKind::Middle);
            painter.rect_stroke(rect.expand(5.), 5., Stroke::new(4., fade(accent, 1.)), egui::StrokeKind::Middle);
            let high = word_size + 22.;
            let y = if rect.top() - high - 5. > 4. { rect.top() - high - 5. } else { rect.bottom() + 13. };
            paint_label(&painter, pos2(rect.left(), y), text, accent, word_size, fade);
        }
        let glow = self.glow.get_or_insert_with(|| Glow::new(ctx));
        self.hand.tick(now);
        for (_, p) in &mut self.workers { p.tick(now); }
        if self.workers.is_empty() { self.hand.draw(&painter, glow, now, a); }
        for (_, p) in &self.workers { p.draw(&painter, glow, now, a); }
        // The step card, top right.
        let screen = ctx.screen_rect();
        let w = 300.;
        let rows = self.steps.len() as f32;
        let card = Rect::from_min_size(pos2(screen.right() - w - 18., 18.), vec2(w, 64. + rows * 20.));
        // A task of the island shows its steps there.
        let island = self.persistent || std::env::var_os("OPENFALL_RUNNER_PID").is_some();
        if !island && a > 0. && (!self.status.is_empty() || !self.steps.is_empty()) {
            painter.rect_filled(card, 12., fade(Color32::from_rgb(24, 23, 21), 0.9));
            painter.rect_stroke(card, 12., Stroke::new(1., fade(Color32::from_gray(80), 1.)), egui::StrokeKind::Inside);
            painter.text(card.min + vec2(14., 12.), Align2::LEFT_TOP, "Openfall", FontId::proportional(13.), fade(accent, 1.));
            let status: String = self.status.chars().take(44).collect();
            painter.text(card.min + vec2(80., 12.), Align2::LEFT_TOP, status, FontId::proportional(13.), fade(INK, 1.));
            for (i, s) in self.steps.iter().enumerate() {
                let (mark, color) = match s.state.as_str() {
                    "ok" => ("✓", Color32::from_rgb(110, 200, 120)),
                    "fail" => ("✗", Color32::from_rgb(235, 95, 85)),
                    "ask" => ("?", Color32::from_rgb(240, 190, 80)),
                    "warn" => ("!", Color32::from_rgb(240, 190, 80)),
                    _ => ("●", accent),
                };
                let y = 36. + i as f32 * 20.;
                painter.text(card.min + vec2(14., y), Align2::LEFT_TOP, mark, FontId::proportional(13.), fade(color, 1.));
                let text: String = s.text.chars().take(40).collect();
                painter.text(card.min + vec2(32., y), Align2::LEFT_TOP, text, FontId::proportional(12.5), fade(INK, 0.9));
            }
            let has_esc = {
                #[cfg(windows)]
                { true }
                #[cfg(target_os = "linux")]
                { self.x11_esc.is_some() }
            };
            let hint = if has_esc { "esc esc to stop" } else { "Stop in the Openfall bar" };
            painter.text(card.left_bottom() + vec2(14., -18.), Align2::LEFT_TOP, hint, FontId::proportional(11.), fade(Color32::from_gray(150), 1.));
        }
        if self.numbered.elapsed() < Duration::from_secs(20) {
            for (i, r) in self.badges.iter().enumerate() {
                if let Some(rect) = local(*r, self.display, self.scale).filter(|r| screen.intersects(*r)) {
                    let at = screen.shrink(16.).clamp(rect.min + vec2(10., 10.));
                    painter.circle_filled(at, 14., fade(accent, 1.));
                    painter.text(at, Align2::CENTER_CENTER, i+1, FontId::proportional(12.), fade(accent_ink, 1.));
                }
            }
        }
        if let Some(wait) = self.next_repaint(Instant::now()) {
            ctx.request_repaint_after(wait);
        }
    }
}

/// A window manager gives a new window the keyboard and lays a frame around it that catches clicks. This one it never sees.
/// The window is not shown yet, only then this counts.
#[cfg(target_os = "linux")]
fn leave_alone(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::{connection::Connection, protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt}};
    let window = match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(w)) => w.window as u32,
        Ok(RawWindowHandle::Xcb(w)) => w.window.get(),
        _ => return,
    };
    if let Ok((c, _)) = x11rb::connect(None) {
        if let Ok(done) = c.change_window_attributes(window, &ChangeWindowAttributesAux::new().override_redirect(1)) { let _ = done.check(); }
        let _ = c.flush();
    }
}

pub fn run() -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let persistent = std::env::args().any(|a| a == "--persistent");
    let viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_decorations(false)
        .with_transparent(true)
        .with_mouse_passthrough(true)
        .with_always_on_top()
        .with_active(false)
        .with_taskbar(false)
        .with_resizable(false)
        .with_position([0., 0.])
        .with_inner_size([1280., 800.]);
    super::open(
        TITLE,
        viewport,
        Box::new(move |cc| {
            #[cfg(target_os = "linux")]
            leave_alone(cc);
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                for line in io::stdin().lock().lines().map_while(|l| l.ok()) {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        if tx.send(Some(v)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
                let _ = tx.send(None);
                ctx.request_repaint();
            });
            Ok(Box::new(Overlay::with_look(rx, persistent, crate::ui::look::Look::load())))
        }),
    )
}

fn parse_color(v: &Value, default: Color32) -> Color32 {
    let Some(s) = v.as_str().map(|s| s.trim().to_lowercase()) else { return default };
    match s.as_str() {
        "red" => Color32::from_rgb(255, 59, 48),
        "blue" => Color32::from_rgb(41, 122, 255),
        "green" => Color32::from_rgb(46, 204, 89),
        "yellow" => Color32::from_rgb(255, 214, 10),
        "orange" => Color32::from_rgb(255, 148, 0),
        "purple" => Color32::from_rgb(176, 82, 222),
        "teal" => Color32::from_rgb(32, 196, 184),
        "pink" => Color32::from_rgb(255, 105, 180),
        "gray" | "grey" => Color32::from_rgb(143, 143, 148),
        "white" => Color32::WHITE,
        "black" => Color32::from_rgb(13, 13, 15),
        hex if hex.starts_with('#') && hex.len() == 7 => {
            let r = u8::from_str_radix(&hex[1..3], 16).ok();
            let g = u8::from_str_radix(&hex[3..5], 16).ok();
            let b = u8::from_str_radix(&hex[5..7], 16).ok();
            r.zip(g).zip(b).map_or(default, |((r, g), b)| Color32::from_rgb(r, g, b))
        }
        _ => default,
    }
}

fn local_pt(v: &Value, display: Option<Rect>, scale: f32) -> Option<Pos2> {
    let arr = v.as_array()?;
    let (x, y) = (arr.first()?.as_f64()?, arr.get(1)?.as_f64()?);
    let origin = display.map_or(Pos2::ZERO, |r| r.min);
    let p = ((pos2(x as f32, y as f32) - origin) / scale).to_pos2();
    p.is_finite().then_some(p)
}

fn paint_label(painter: &egui::Painter, at: Pos2, label: &str, color: Color32, word_size: f32, fade: impl Fn(Color32, f32) -> Color32) {
    if label.is_empty() { return; }
    let galley = painter.layout_no_wrap(label.chars().take(80).collect(), FontId::proportional(word_size), fade(INK, 1.));
    let size = galley.size() + vec2(14., 8.);
    let edge = painter.clip_rect().max - size - vec2(4., 4.);
    let pos = pos2(at.x.min(edge.x).max(4.), at.y.min(edge.y).max(4.));
    let pill = Rect::from_min_size(pos, size);
    painter.rect_filled(pill, 6., fade(Color32::from_rgb(28, 26, 24), 0.92));
    painter.rect_stroke(pill, 6., Stroke::new(1.5, fade(color, 1.)), egui::StrokeKind::Inside);
    painter.galley(pos + vec2(7., 4.), galley, fade(INK, 1.));
}

fn paint_sketch(painter: &egui::Painter, s: &Value, display: Option<Rect>, scale: f32, default: Color32, word_size: f32, fade: impl Fn(Color32, f32) -> Color32) {
    let color = parse_color(&s["color"], default);
    let width = s["width"].as_f64().unwrap_or(3.5).clamp(1., 40.) as f32;
    let stroke = Stroke::new(width, fade(color, 1.));
    let label = s["text"].as_str().unwrap_or_default();
    match s["kind"].as_str().unwrap_or_default() {
        "line" => {
            if let (Some(a), Some(b)) = (local_pt(&s["from"], display, scale), local_pt(&s["to"], display, scale)) {
                painter.line_segment([a, b], stroke);
                paint_label(painter, pos2((a.x + b.x) / 2., a.y.min(b.y) - 26.), label, color, word_size, fade);
            }
        }
        "arrow" => {
            if let (Some(a), Some(b)) = (local_pt(&s["from"], display, scale), local_pt(&s["to"], display, scale)) {
                let d = (b - a).length();
                if d > 1. {
                    let u = (b - a) / d;
                    let n = vec2(-u.y, u.x);
                    let len = (width * 3.6).clamp(12., d * 0.6);
                    let back = b - u * len;
                    painter.line_segment([a, b - u * (len * 0.7)], stroke);
                    painter.add(Shape::convex_polygon(vec![b, back + n * (len * 0.58), back - n * (len * 0.58)], fade(color, 1.), Stroke::NONE));
                    paint_label(painter, pos2(a.x, a.y - 26.), label, color, word_size, fade);
                }
            }
        }
        "rect" => {
            if let Some(r) = serde_json::from_value::<[f64; 4]>(s["rect"].clone()).ok().and_then(|r| local(r, display, scale)) {
                painter.rect_stroke(r, 4., stroke, egui::StrokeKind::Middle);
                paint_label(painter, pos2(r.min.x, r.min.y - 26.), label, color, word_size, fade);
            }
        }
        "ellipse" => {
            if let Some(r) = serde_json::from_value::<[f64; 4]>(s["rect"].clone()).ok().and_then(|r| local(r, display, scale)) {
                let (c, rx, ry) = (r.center(), r.width() / 2., r.height() / 2.);
                let pts = (0..32).map(|i| {
                    let t = std::f32::consts::TAU * i as f32 / 32.;
                    pos2(c.x + rx * t.cos(), c.y + ry * t.sin())
                }).collect();
                painter.add(Shape::closed_line(pts, stroke));
                paint_label(painter, pos2(r.min.x, r.min.y - 26.), label, color, word_size, fade);
            }
        }
        "text" => {
            if let Some(p) = local_pt(&s["from"], display, scale) {
                paint_label(painter, p, label, color, word_size, fade);
            }
        }
        "path" => {
            let pts: Vec<Pos2> = s["points"].as_array().into_iter().flatten().filter_map(|p| local_pt(p, display, scale)).collect();
            if pts.len() >= 2 {
                let first = pts[0];
                painter.add(Shape::line(pts, stroke));
                paint_label(painter, pos2(first.x, first.y - 26.), label, color, word_size, fade);
            }
        }
        _ => {}
    }
}

fn local([x,y,w,h]: [f64; 4], display: Option<Rect>, scale: f32) -> Option<Rect> {
    let origin = display.map_or(Pos2::ZERO, |r| r.min);
    let at = (pos2(x as f32, y as f32) - origin) / scale;
    let r = Rect::from_min_size(at.to_pos2(), vec2(w as f32, h as f32) / scale);
    (r.is_positive() && r.is_finite()).then_some(r)
}

/// An app under Wayland does not know where its window is and says it begins at 0,0. It is certain only of one
/// that fills the screen, or all that the panels leave free. An X11 app beside them knows its place.
#[cfg(any(target_os = "linux", test))]
fn stands_at([x, y, w, h]: [f64; 4], screens: &[(String, [f64; 4])], free: Option<[f64; 4]>) -> Option<[f64; 2]> {
    if (x, y) != (0., 0.) { return Some([0., 0.]); }
    let fills = |r: &[f64; 4]| (w - r[2]).abs() <= 2. && (h - r[3]).abs() <= 2.;
    // On one of several screens it could be any of them.
    let [(_, only)] = screens else { return None };
    [Some(*only), free].into_iter().flatten().find(fills).map(|r| [r[0], r[1]])
}

/// Everything in this event goes to where the window really is. A pointer in the wrong place would mislead, so
/// where that is unknown only the words are left.
#[cfg(any(target_os = "linux", test))]
fn put_at(mut v: Value, at: Option<[f64; 2]>) -> Value {
    let Some([dx, dy]) = at else {
        if ["aim", "click", "at", "badges", "draw"].iter().any(|e| v["ev"] == *e) {
            return serde_json::json!({"ev": if v["text"].as_str().is_some_and(|t| !t.is_empty()) { "status" } else { "" }, "text": v["text"]});
        }
        v["window"] = Value::Null;
        return v;
    };
    if (dx, dy) == (0., 0.) { return v; }
    fn point(v: &mut Value, d: [f64; 2]) {
        for (i, d) in d.into_iter().enumerate() {
            if let Some(n) = v.get(i).and_then(Value::as_f64) { v[i] = (n + d).into(); }
        }
    }
    fn shape(v: &mut Value, d: [f64; 2]) {
        for (key, d) in [("x", d[0]), ("y", d[1])] {
            if let Some(n) = v.get(key).and_then(Value::as_f64) { v[key] = (n + d).into(); }
        }
        for key in ["rect", "window", "from", "to", "center", "at"] {
            if let Some(p) = v.get_mut(key) { point(p, d); }
        }
        for key in ["rects", "points"] {
            if let Some(all) = v.get_mut(key).and_then(Value::as_array_mut) { all.iter_mut().for_each(|p| point(p, d)); }
        }
    }
    shape(&mut v, [dx, dy]);
    if let Some(all) = v.get_mut("shapes").and_then(Value::as_array_mut) { all.iter_mut().for_each(|s| shape(s, [dx, dy])); }
    v
}

#[test]
fn under_wayland_the_pointer_shows_only_where_the_window_is_known() {
    let screen = [("one".to_string(), [0., 0., 1920., 1080.])];
    let free = Some([72., 32., 1848., 1048.]);
    assert_eq!(stands_at([0., 0., 1920., 1080.], &screen, free), Some([0., 0.]));
    assert_eq!(stands_at([0., 0., 1848., 1048.], &screen, free), Some([72., 32.]));
    assert_eq!(stands_at([0., 0., 800., 600.], &screen, free), None);
    assert_eq!(stands_at([300., 90., 800., 600.], &screen, free), Some([0., 0.]));
    assert_eq!(stands_at([0., 0., 1848., 1048.], &[screen[0].clone(), ("two".into(), [1920., 0., 1920., 1080.])], free), None);
    let aim = serde_json::json!({"ev":"aim","rect":[10., 20., 30., 40.],"text":"Save","window":[0., 0., 1848., 1048.]});
    let there = put_at(aim.clone(), Some([72., 32.]));
    assert_eq!((&there["rect"], &there["window"]), (&serde_json::json!([82., 52., 30., 40.]), &serde_json::json!([72., 32., 1848., 1048.])));
    assert_eq!(put_at(serde_json::json!({"ev":"at","x":1.,"y":2.}), Some([72., 32.])), serde_json::json!({"ev":"at","x":73.,"y":34.}));
    assert_eq!(put_at(aim, None), serde_json::json!({"ev":"status","text":"Save"}));
}

/// Persist only the display name. Resolve fresh bounds every time the bar is placed.
#[allow(dead_code)]
pub fn bar_monitor(path: &std::path::Path, selection: Option<&str>) -> Result<[f64; 4], String> {
    let saved = std::fs::read_to_string(path).ok();
    let id = selection.or(saved.as_deref()).ok_or("Choose a monitor")?;
    let rect = resolve(&crate::platform::displays(), id).ok_or("Monitor unavailable. Choose again.")?;
    if selection.is_some() {
        std::fs::write(path, id).map_err(|_| "Cannot save monitor choice")?;
    }
    Ok(rect)
}

/// The screen it was on is gone: where on one that is left the bar goes. None while enough of it can be seen.
#[allow(dead_code)]
pub fn stranded([x, y, w, h]: [f64; 4], screens: &[(String, [f64; 4])]) -> Option<[f64; 2]> {
    let (_, first) = screens.first()?;
    let seen = screens.iter().any(|(_, [l, t, sw, sh])| (x + w).min(l + sw) - x.max(*l) >= w / 3. && (y + h).min(t + sh) - y.max(*t) >= h / 2.);
    (!seen).then_some([first[0], first[1]])
}

#[test]
fn a_bar_on_a_screen_that_was_unplugged_comes_back() {
    let one = ("one".to_string(), [0., 0., 1920., 1080.]);
    let two = ("two".to_string(), [1920., 0., 1920., 1080.]);
    let bar = [2000., 36., 350., 46.];
    assert_eq!(stranded(bar, &[one.clone(), two]), None);
    assert_eq!(stranded(bar, &[one.clone()]), Some([0., 0.]));
    assert_eq!(stranded([1800., 36., 350., 46.], &[one.clone()]), None);
    assert_eq!(stranded(bar, &[]), None);
}

fn resolve(screens: &[(String, [f64; 4])], id: &str) -> Option<[f64; 4]> {
    screens.iter().find(|(key, _)| key == id).map(|(_, r)| *r)
}

#[test]
fn staggered_displays() {
    let screens = [("left".into(), [-2000., -400., 2000., 1200.]), ("right".into(), [0.,0.,1600.,900.])];
    let d = crate::ui::show::choose(&screens, Some([-600., 0., 700., 400.])).and_then(|r| local(r, None, 1.));
    let r = local([-1800., -300., 100., 60.], d, 2.).unwrap();
    assert_eq!(r.min, pos2(100., 50.));
    assert_eq!(r.size(), vec2(50., 30.));
    assert_eq!(resolve(&screens, "left"), Some(screens[0].1));
    assert_eq!(resolve(&screens[1..], "left"), None);
}

#[test]
fn the_pointer_goes_where_it_is_told_without_a_ring() {
    let mut o = Overlay::new(mpsc::channel().1);
    (o.display, o.scale, o.hand.still) = (Some(Rect::from_min_size(pos2(100., 0.), vec2(1000., 800.))), 2., true);
    let ctx = egui::Context::default();
    o.apply(&ctx, serde_json::json!({"ev":"aim","rect":[800.,600.,40.,20.],"text":"Click Save"}));
    assert!(o.active && o.mark.is_none() && o.hand.mood() == Mood::Working);
    // No screen is known here, so the place is counted from what the window was given.
    assert!(o.hand.where_at(o.now()).is_some());
    o.apply(&ctx, serde_json::json!({"ev":"end","text":"Score 12"}));
    assert!(!o.active && o.hand.mood() == Mood::Done);
}

#[test]
fn each_job_at_once_has_a_pointer_of_its_own() {
    let mut o = Overlay::with_look(mpsc::channel().1, true, Default::default());
    let ctx = egui::Context::default();
    o.apply(&ctx, serde_json::json!({"ev":"workers","jobs":[{"id":"a","label":"Notes","rgb":[255,0,0]},{"id":"b","label":"Mail","rgb":[0,0,255]}]}));
    assert_eq!(o.workers.len(), 2);
    o.apply(&ctx, serde_json::json!({"ev":"state","state":"thinking","worker":"b"}));
    assert!(o.workers[1].1.mood() == Mood::Thinking && o.workers[0].1.mood() == Mood::Idle && o.hand.mood() == Mood::Idle);
    o.apply(&ctx, serde_json::json!({"ev":"workers","jobs":[]}));
    assert!(o.workers.is_empty());
}

#[test]
fn draw_clear_and_colors_work_on_non_mac_overlay() {
    let mut o = Overlay::new(mpsc::channel().1);
    (o.display, o.scale) = (Some(Rect::from_min_size(pos2(0., 0.), vec2(1280., 800.))), 1.);
    let ctx = egui::Context::default();
    o.apply(&ctx, serde_json::json!({"ev":"draw","window":[0.,0.,800.,600.],"shapes":[
        {"kind":"arrow","from":[100.,100.],"to":[200.,200.],"text":"Finish","color":"pink"},
        {"kind":"line","from":[50.,50.],"to":[150.,50.],"text":"Note","color":"gray"}
    ]}));
    assert_eq!(o.sketches.len(), 2);
    assert_eq!(parse_color(&serde_json::json!("pink"), ACCENT), Color32::from_rgb(255, 105, 180));
    assert_eq!(parse_color(&serde_json::json!("gray"), ACCENT), Color32::from_rgb(143, 143, 148));
    // Explicit color wins over Look default (keeping HEAD drawing RGBs); missing color uses Look default.
    let blue = Color32::from_rgb(29, 100, 232);
    assert_eq!(parse_color(&serde_json::Value::Null, blue), blue);
    assert_eq!(parse_color(&serde_json::json!("red"), blue), Color32::from_rgb(255, 59, 48));
    assert_eq!(parse_color(&serde_json::json!("blue"), ACCENT), Color32::from_rgb(41, 122, 255));
    assert_eq!(parse_color(&serde_json::json!("green"), blue), Color32::from_rgb(46, 204, 89));
    assert_eq!(parse_color(&serde_json::json!("teal"), blue), Color32::from_rgb(32, 196, 184));
    // Window moving clears sketches.
    o.apply(&ctx, serde_json::json!({"ev":"status","window":[20.,0.,800.,600.],"text":"ok"}));
    assert!(o.sketches.is_empty());
    // Explicit clear clears sketches.
    o.apply(&ctx, serde_json::json!({"ev":"draw","window":[20.,0.,800.,600.],"shapes":[{"kind":"rect","rect":[10.,10.,40.,20.]}]}));
    assert_eq!(o.sketches.len(), 1);
    o.apply(&ctx, serde_json::json!({"ev":"clear"}));
    assert!(o.sketches.is_empty());
}

#[test]
fn idle_overlay_stops_repainting() {
    let o = Overlay::with_look(mpsc::channel().1, true, Default::default());
    assert_eq!(o.next_repaint(Instant::now() + Duration::from_secs(10)), None);
}

#[test]
fn double_escape_triggers_only_on_two_quick_presses() {
    let mut o = Overlay::new(mpsc::channel().1);
    let t0 = Instant::now();
    // Holding Escape down counts as one press, never two.
    assert!(!o.step_escape(true, t0));
    assert!(!o.step_escape(true, t0 + Duration::from_millis(100)));
    assert!(!o.step_escape(false, t0 + Duration::from_millis(150)));
    // Second press within 800ms triggers stop.
    assert!(o.step_escape(true, t0 + Duration::from_millis(300)));
    assert!(!o.step_escape(false, t0 + Duration::from_millis(350)));
    // Too slow (>800ms) does not trigger.
    let t1 = t0 + Duration::from_secs(2);
    assert!(!o.step_escape(true, t1));
    assert!(!o.step_escape(false, t1 + Duration::from_millis(50)));
    assert!(!o.step_escape(true, t1 + Duration::from_millis(900)));
}

#[test]
fn gsettings_reduce_motion_parses_enable_animations() {
    assert!(parse_gsettings_reduce_motion("false\n"));
    assert!(parse_gsettings_reduce_motion(" false "));
    assert!(!parse_gsettings_reduce_motion("true\n"));
    assert!(!parse_gsettings_reduce_motion(""));
}
