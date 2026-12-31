//! Windows and Linux overlay: the same picture as the macOS helper. A ghost
//! cursor flies to each target, a ring marks it, a caption says what is about
//! to happen, and a card lists the steps with their verified marks. The window
//! is transparent, click-through, never takes focus and (on Windows) is
//! excluded from screen capture so models never see it.
//!
//! Reads the JSON-lines protocol from `show.rs` on stdin; prints `stop` when
//! the person presses Escape twice (Windows and Linux X11; elsewhere use the bar's Stop).
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, ViewportCommand};
use serde_json::Value;
use std::{
    io::{self, BufRead},
    sync::mpsc,
    time::{Duration, Instant},
};

const TITLE: &str = "Openfall overlay";
#[cfg(test)]
const ACCENT: Color32 = Color32::from_rgb(255, 122, 69);
const INK: Color32 = Color32::from_rgb(250, 248, 242);

#[cfg(windows)]
pub(super) fn exclude_window(title: &str) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> isize;
        fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
    }
    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    hwnd != 0 && unsafe { SetWindowDisplayAffinity(hwnd, 0x11) != 0 }
}

/// Leaves of a window only these places: left, top, right, bottom, and how round.
#[cfg(windows)]
pub(super) fn cut_window(hwnd: isize, parts: &[[i32; 5]]) -> bool {
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRectRgn(l: i32, t: i32, r: i32, b: i32) -> isize;
        fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> isize;
        fn CombineRgn(to: isize, a: isize, b: isize, how: i32) -> i32;
        fn DeleteObject(what: isize) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowRgn(hwnd: isize, region: isize, redraw: i32) -> i32;
    }
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for [l, t, r, b, round] in parts {
            let part = CreateRoundRectRgn(*l, *t, *r + 1, *b + 1, *round, *round);
            CombineRgn(all, all, part, 2);
            DeleteObject(part);
        }
        // From here on the region belongs to the window.
        let done = SetWindowRgn(hwnd, all, 1) != 0;
        if !done { DeleteObject(all); }
        done
    }
}

/// Around everything that is drawn, in points: where transparency does not work, the rest of the window would be a black screen.
/// A line is only as wide as it is, so what stands inside a ring or a frame stays visible.
#[cfg_attr(not(windows), allow(dead_code))]
fn outline(shape: &Shape, out: &mut Vec<Vec<Pos2>>) {
    let seen = |c: Color32| c.a() > 40;
    let corners = |r: Rect| vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let mut line = |points: &[Pos2], closed: bool, wide: f32| {
        let half = wide / 2. + 1.;
        let last = points.last().filter(|_| closed).zip(points.first()).map(|(a, b)| [*a, *b]);
        for [a, b] in points.windows(2).map(|p| [p[0], p[1]]).chain(last) {
            let along = (b - a).normalized() * half;
            let side = along.rot90();
            out.push(vec![a - along + side, b + along + side, b + along - side, a - along - side]);
        }
    };
    match shape {
        Shape::Vec(all) => for s in all { outline(s, out); },
        Shape::LineSegment { points, stroke } if seen(stroke.color) => line(points, false, stroke.width),
        Shape::Path(p) => {
            if !matches!(p.stroke.color, egui::epaint::ColorMode::Solid(c) if !seen(c)) && p.stroke.width > 0. { line(&p.points, p.closed, p.stroke.width); }
            if seen(p.fill) { out.push(p.points.clone()); }
        }
        Shape::Circle(c) => {
            let ring: Vec<Pos2> = (0..32).map(|i| c.center + egui::Vec2::angled(i as f32 * std::f32::consts::TAU / 32.) * (c.radius + if seen(c.fill) { 1. } else { 0. })).collect();
            if seen(c.stroke.color) && c.stroke.width > 0. { line(&ring, true, c.stroke.width); }
            if seen(c.fill) { out.push(ring); }
        }
        Shape::Rect(r) => {
            if seen(r.stroke.color) && r.stroke.width > 0. { line(&corners(r.rect.expand(r.stroke.width / 2.)), true, r.stroke.width * 2.); }
            if seen(r.fill) { out.push(rounded(r.rect.expand(1.), f32::from(r.corner_radius.nw))); }
        }
        Shape::Text(t) => out.push(corners(t.visual_bounding_rect().expand(2.))),
        Shape::Mesh(m) => out.push(corners(m.calc_bounds())),
        Shape::Noop | Shape::LineSegment { .. } => {}
        other => out.push(corners(other.visual_bounding_rect())),
    }
}
#[cfg_attr(not(windows), allow(dead_code))]
fn rounded(r: Rect, round: f32) -> Vec<Pos2> {
    let round = round.min(r.width() / 2.).min(r.height() / 2.);
    let inner = r.shrink(round);
    [inner.right_bottom(), inner.left_bottom(), inner.left_top(), inner.right_top()].iter().enumerate()
        .flat_map(|(k, at)| (0..5).map(move |i| *at + egui::Vec2::angled((k as f32 + i as f32 / 4.) * std::f32::consts::FRAC_PI_2) * round)).collect()
}

/// Leaves of a window only what lies inside these outlines.
#[cfg(windows)]
fn cut_out(hwnd: isize, parts: &[Vec<[i32; 2]>]) -> bool {
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRectRgn(l: i32, t: i32, r: i32, b: i32) -> isize;
        fn CreatePolygonRgn(points: *const [i32; 2], count: i32, fill: i32) -> isize;
        fn CombineRgn(to: isize, a: isize, b: isize, how: i32) -> i32;
        fn DeleteObject(what: isize) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowRgn(hwnd: isize, region: isize, redraw: i32) -> i32;
    }
    unsafe {
        // Never quite empty: a window without any place is not asked to draw any more.
        let all = CreateRectRgn(0, 0, 1, 1);
        for points in parts {
            let part = CreatePolygonRgn(points.as_ptr(), points.len() as i32, 2);
            if part != 0 { CombineRgn(all, all, part, 2); DeleteObject(part); }
        }
        let done = SetWindowRgn(hwnd, all, 1) != 0;
        if !done { DeleteObject(all); }
        done
    }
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
    caption: String,
    worker: Option<(String,Color32)>,
    target: Option<Rect>,
    sketches: Vec<Value>,
    locating: bool,
    /// Live control moves the pointer, many times a second: how long the way to the next place takes,
    /// and whether a button is down.
    live: Option<(Duration, bool)>,
    from: Pos2,
    to: Pos2,
    moved: Instant,
    last: Instant,
    closing: Option<Instant>,
    display: Option<Rect>,
    window: Option<[f64; 4]>,
    scale: f32,
    placed: Instant,
    badges: Vec<[f64; 4]>,
    numbered: Instant,
    reduce_motion: bool,
    base_flight: Duration,
    flight: Duration,
    esc: (bool, Option<Instant>),
    /// The window an app under Wayland told of, and where on the screen it begins.
    #[cfg(target_os = "linux")]
    stands: Option<([f64; 4], Option<[f64; 2]>)>,
    #[cfg(target_os = "linux")]
    x11_esc: Option<(x11rb::rust_connection::RustConnection, u8)>,
    #[cfg(windows)]
    hidden: bool,
    /// The places the window is cut to.
    #[cfg(windows)]
    cut: Option<Vec<Vec<[i32; 2]>>>,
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
    fn new(rx: mpsc::Receiver<Option<Value>>, flight: Duration) -> Self {
        Self::with_look(rx, flight, crate::ui::look::Look::default())
    }
    fn with_look(rx: mpsc::Receiver<Option<Value>>, flight: Duration, look: crate::ui::look::Look) -> Self {
        Overlay {
            rx,
            look,
            status: String::new(),
            steps: vec![],
            caption: String::new(),
            worker: None,
            target: None,
            sketches: vec![],
            locating: false,
            live: None,
            from: pos2(200., 200.),
            to: pos2(200., 200.),
            moved: Instant::now(),
            last: Instant::now(),
            closing: None,
            display: None,
            window: None,
            scale: 0.,
            placed: Instant::now(),
            badges: vec![],
            numbered: Instant::now(),
            reduce_motion: system_reduce_motion(),
            base_flight: flight,
            flight,
            esc: (false, None),
            #[cfg(target_os = "linux")]
            stands: None,
            #[cfg(target_os = "linux")]
            x11_esc: init_x11_escape(),
            #[cfg(windows)]
            hidden: false,
            #[cfg(windows)]
            cut: None,
        }
    }
    fn accent(&self) -> Color32 {
        if let Some((_,c)) = &self.worker { return *c; }
        let [r, g, b] = self.look.color.rgb();
        Color32::from_rgb(r, g, b)
    }
    fn accent_ink(&self) -> Color32 {
        let [r, g, b] = self.look.color.ink_rgb();
        Color32::from_rgb(r, g, b)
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
        if ev == "colour" {
            let task = v["task"].as_str().unwrap_or_default();
            self.worker = serde_json::from_value::<[u8;3]>(v["rgb"].clone()).ok().filter(|_| !task.is_empty())
                .map(|[r,g,b]| (task.to_owned(),Color32::from_rgb(r,g,b)));
            return;
        }
        let mark = &v["shapes"][0];
        let locate = ev == "draw" && mark["locate"] == true;
        if ev == "end" && self.locating { return; }
        self.locating = locate;
        let window = serde_json::from_value(if locate { mark["rect"].clone() } else { v["window"].clone() }).ok();
        let elsewhere = window != self.window;
        if elsewhere {
            self.badges.clear();
            self.target = None;
            if !locate { self.sketches.clear(); }
            self.window = window;
        }
        // Asking for the screens takes longer than all the rest: not many times a second.
        if ev != "at" || elsewhere || self.display.is_none() {
            self.place(ctx);
        }
        let text = v["text"].as_str().unwrap_or_default().to_owned();
        match ev {
            "at" => {
                let at = |k: &str| v[k].as_f64().filter(|n| n.is_finite());
                if let Some(r) = at("x").zip(at("y")).and_then(|(x, y)| local([x - 0.5, y - 0.5, 1., 1.], self.display, self.scale)) {
                    // There by the time the next of these comes, so that all look like one movement.
                    let way = self.moved.elapsed().clamp(Duration::from_millis(16), Duration::from_millis(50));
                    self.from = self.cursor();
                    self.to = r.center();
                    self.moved = Instant::now();
                    self.live = Some((way, v["down"] == true));
                    self.target = None;
                    self.caption.clear();
                }
            }
            "badges" => {
                self.badges = serde_json::from_value(v["rects"].clone()).unwrap_or_default();
                self.numbered = Instant::now();
            }
            "status" => self.status = text,
            "say" | "end" => {
                self.status = text;
                if ev == "end" {
                    self.badges.clear();
                    self.target = None;
                    self.live = None;
                    self.caption.clear();
                }
            }
            "step" => {
                let id = v["id"].as_u64().unwrap_or(0);
                let state = v["state"].as_str().unwrap_or("run").to_owned();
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
                    self.target = Some(rect);
                    self.to = rect.center();
                    self.from = self.to;
                    self.caption = mark["text"].as_str().unwrap_or_default().to_string();
                }
            }
            "draw" => {
                if let Some(arr) = v["shapes"].as_array() {
                    self.sketches.extend(arr.iter().cloned());
                }
            }
            "clear" => {
                self.sketches.clear();
                self.target = None;
                self.locating = false;
            }
            "look" => {
                self.look = crate::ui::look::Look::from_value(&v);
                let busy = !self.steps.is_empty() || self.live.is_some() || (!self.status.is_empty() && self.closing.is_none());
                if v["sample"] == true && !busy {
                    let area = self.display.map(|r| r.size() / self.scale.max(1.)).unwrap_or(vec2(1280., 800.));
                    let cx = area.x * 0.5;
                    let cy = area.y * 0.42;
                    self.from = pos2((cx - 110.).max(24.), cy + 28.);
                    self.to = pos2(cx, cy);
                    self.live = None;
                    self.moved = Instant::now();
                    self.flight = Duration::from_secs_f64(self.look.speed.flight_duration(0.35, false));
                    self.target = Some(Rect::from_center_size(self.to, vec2(44., 44.)));
                    self.caption = "Openfall".into();
                    self.closing = Some(Instant::now() + Duration::from_millis(2200));
                }
            }
            "aim" => {
                if let Ok(r) = serde_json::from_value(v["rect"].clone()) {
                    let Some(rect) = local(r, self.display, self.scale) else { return };
                    self.from = self.cursor();
                    self.live = None;
                    self.to = rect.center();
                    self.moved = Instant::now();
                    // Visual cursor speed never delays a flight with a landing time.
                    if let Some(at) = v["land"].as_f64() {
                        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64();
                        let base = (at - now).clamp(0.05, 2.);
                        self.flight = Duration::from_secs_f64(self.look.speed.flight_duration(base, true));
                    } else {
                        self.flight = Duration::from_secs_f64(self.look.speed.flight_duration(self.base_flight.as_secs_f64(), false));
                    }
                    self.target = Some(rect);
                    self.caption = text;
                }
            }
            _ => {}
        }
    }
    /// Only what is drawn is there of the window.
    #[cfg(windows)]
    fn cut(&mut self, ctx: &egui::Context, frame: &eframe::Frame, layer: egui::LayerId) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle::Win32};
        let mut parts = Vec::new();
        ctx.graphics(|g| if let Some(all) = g.get(layer) { for s in all.all_entries() { outline(&s.shape, &mut parts); } });
        let k = ctx.pixels_per_point();
        let parts: Vec<Vec<[i32; 2]>> = parts.iter().map(|p| p.iter().map(|p| [(p.x * k).round() as i32, (p.y * k).round() as i32]).collect()).collect();
        if self.cut.as_ref() == Some(&parts) { return; }
        if let Ok(Win32(window)) = frame.window_handle().map(|h| h.as_raw()) {
            if cut_out(window.hwnd.get(), &parts) { self.cut = Some(parts); }
        }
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
                self.from = project(self.from);
                self.to = project(self.to);
                self.target = self.target.map(|r| Rect::from_min_max(project(r.min), project(r.max)));
            }
            self.display = display;
            self.scale = scale;
        }
    }
    /// How long the pointer is on its way.
    fn way(&self) -> Duration { self.live.map_or(self.flight, |l| l.0) }
    fn cursor(&self) -> Pos2 {
        let t = if self.reduce_motion || self.way().is_zero() {
            1.
        } else {
            (self.moved.elapsed().as_secs_f32() / self.way().as_secs_f32()).min(1.)
        };
        let e = if self.live.is_some() { t } else { 1. - (1. - t).powi(3) };
        self.from + (self.to - self.from) * e
    }
    /// Does live control hold a button? It says so again and again: when that ends, nothing is held.
    fn pressed(&self) -> bool { self.live.is_some_and(|l| l.1) && self.moved.elapsed() < Duration::from_millis(800) }
    fn alpha(&self) -> f32 {
        match self.closing {
            Some(at) => 1. - (at.elapsed().as_secs_f32() / 0.6).min(1.),
            None if self.last.elapsed() > Duration::from_secs(30) => 0.,
            None => 1.,
        }
    }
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
        let mut need = |d: Duration| {
            wake = Some(match wake { Some(cur) => cur.min(d), None => d });
        };
        if now.saturating_duration_since(self.moved) < self.way() + Duration::from_millis(50) {
            return Some(Duration::from_millis(16));
        }
        if let Some(at) = self.closing {
            if now >= at {
                return Some(Duration::from_millis(16));
            }
            need(at.saturating_duration_since(now));
        }
        let marks_left = Duration::from_secs(6).checked_sub(now.saturating_duration_since(self.last));
        if let Some(left) = marks_left {
            if self.target.is_some() {
                need(if self.reduce_motion { left } else { Duration::from_millis(120).min(left) });
            } else if self.live.is_some() {
                need(left);
            }
        }
        if !self.badges.is_empty() {
            if let Some(left) = Duration::from_secs(20).checked_sub(now.saturating_duration_since(self.numbered)) {
                need(left);
            }
        }
        #[cfg(windows)]
        need(Duration::from_millis(120));
        #[cfg(target_os = "linux")]
        if self.x11_esc.is_some() {
            need(Duration::from_millis(120));
        }
        wake
    }
}

fn arrow(at: Pos2, color: Color32, size: f32) -> Vec<Shape> {
    let pts = [(0., 0.), (0., 17.), (4.5, 13.), (7.5, 20.), (10., 19.), (7., 12.), (13., 12.)]
        .iter()
        .map(|(x, y)| at + vec2(*x, *y) * size)
        .collect::<Vec<_>>();
    vec![Shape::convex_polygon(pts, color, Stroke::new(1.5, Color32::WHITE))]
}

impl eframe::App for Overlay {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0., 0., 0., 0.]
    }
    fn update(&mut self, ctx: &egui::Context, #[cfg_attr(not(windows), allow(unused_variables))] frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if !self.hidden {
            self.hidden = std::env::var("OPENFALL_OVERLAY_IN_CAPTURES").as_deref() == Ok("1") || exclude_window(TITLE);
        }
        self.watch_escape();
        if self.scale != ctx.pixels_per_point() || self.placed.elapsed() >= Duration::from_secs(3) {
            self.place(ctx);
        }
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Some(v) => self.apply(ctx, v),
                None => {
                    let mut at = Instant::now() + Duration::from_millis(2900);
                    if self.locating { at = self.last + Duration::from_secs(6); }
                    if !self.sketches.is_empty() { at = at.max(self.last + Duration::from_secs(30)); }
                    if !self.badges.is_empty() { at = at.max(self.numbered + Duration::from_secs(20)); }
                    self.closing.get_or_insert(at);
                }
            }
        }
        if self.closing.is_some_and(|at| at.elapsed() > Duration::from_millis(650)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let a = if self.closing.is_some_and(|at| Instant::now() < at) { 1. } else { self.alpha() };
        let fade = |c: Color32, k: f32| c.gamma_multiply(a * k);
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("overlay"));
        let painter = ctx.layer_painter(layer);
        let marks = if self.last.elapsed() > Duration::from_secs(6) { 0. } else { 1. };

        let accent = self.accent();
        let accent_ink = self.accent_ink();
        let word_size = self.look.size.points();

        for s in &self.sketches {
            paint_sketch(&painter, s, self.display, self.scale, accent, word_size, fade);
        }

        if let Some(rect) = self.target.filter(|_| marks > 0.) {
            let pulse = 0.5 + 0.5 * (self.moved.elapsed().as_secs_f32() * 4.).sin().abs();
            painter.rect_stroke(rect.expand(4.), 6., Stroke::new(2.5, fade(accent, 0.6 + 0.4 * pulse)), egui::StrokeKind::Outside);
            painter.rect_filled(rect.expand(4.), 6., fade(accent, 0.08));
            let tip = self.cursor();
            painter.extend(arrow(tip, fade(accent, 1.), 1.));
            if self.worker.is_none() && !self.caption.is_empty() {
                let font = FontId::proportional(word_size);
                let galley = painter.layout_no_wrap(self.caption.chars().take(80).collect(), font, fade(INK, 1.));
                let size = galley.size() + vec2(18., 10.);
                let edge = painter.clip_rect().max - size - vec2(4., 4.);
                let at = pos2((tip.x + 18.).min(edge.x).max(4.), if tip.y + 22. > edge.y { (tip.y - 22. - size.y).max(4.) } else { tip.y + 22. });
                let pill = Rect::from_min_size(at, size);
                painter.rect_filled(pill, 10., fade(Color32::from_rgb(28, 26, 24), 0.92));
                painter.galley(at + vec2(9., 5.), galley, fade(INK, 1.));
            }
        } else if self.live.is_some() && marks > 0. {
            let pressed = if self.look.color == crate::ui::look::Color::Usual { Color32::from_rgb(205, 84, 40) } else { accent.gamma_multiply(0.8) };
            let (color, size) = if self.pressed() { (pressed, 0.8) } else { (accent, 1.) };
            painter.extend(arrow(self.cursor(), fade(color, 1.), size));
        }

        if let Some((name,c)) = self.worker.as_ref().filter(|_| marks > 0. && (self.target.is_some() || self.live.is_some())) {
            let text = painter.layout_no_wrap(name.clone(),FontId::proportional(14.),fade(*c,1.));
            let size = text.size() + vec2(16.,8.);
            let tip = self.cursor();
            let edge = painter.clip_rect().max-size;
            let at = pos2((tip.x+19.).min(edge.x).max(0.),(tip.y+19.).min(edge.y).max(0.));
            painter.rect_filled(Rect::from_min_size(at,size),7.,fade(Color32::from_gray(24),0.96));
            painter.galley(at+vec2(8.,4.),text,fade(*c,1.));
        }
        // The step card, top right.
        let screen = ctx.screen_rect();
        let w = 300.;
        let rows = self.steps.len() as f32;
        let card = Rect::from_min_size(pos2(screen.right() - w - 18., 18.), vec2(w, 64. + rows * 20.));
        // A task of the island shows its steps there.
        let island = std::env::var_os("OPENFALL_RUNNER_PID").is_some();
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
        #[cfg(windows)]
        self.cut(ctx, frame, layer);
        if let Some(wait) = self.next_repaint(Instant::now()) {
            ctx.request_repaint_after(wait);
        }
    }
}

pub fn run() -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let pace = if crate::platform::rhythm::slow() { 450 } else { 120 };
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
    eframe::run_native(
        TITLE,
        eframe::NativeOptions { viewport, event_loop_builder: super::event_loop(), ..Default::default() },
        Box::new(move |cc| {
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
            Ok(Box::new(Overlay::with_look(rx, Duration::from_millis(pace.max(120)), crate::ui::look::Look::load())))
        }),
    )
    .map_err(|e| e.to_string())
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
fn only_what_is_drawn_is_there_of_the_window() {
    let inside = |shape: Shape, at: Pos2| {
        let mut all = vec![];
        outline(&shape, &mut all);
        all.iter().any(|p| {
            let sides: Vec<f32> = (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); (b.x - a.x) * (at.y - a.y) - (b.y - a.y) * (at.x - a.x) }).collect();
            sides.iter().all(|s| *s >= -0.01) || sides.iter().all(|s| *s <= 0.01)
        })
    };
    let r = Rect::from_min_size(pos2(100., 100.), vec2(200., 60.));
    let frame = Shape::rect_stroke(r, 6., Stroke::new(2.5, ACCENT), egui::StrokeKind::Outside);
    assert!(inside(frame.clone(), pos2(200., 99.)) && inside(frame.clone(), pos2(301., 130.)));
    assert!(!inside(frame, r.center()), "the button in the frame is to be seen");
    assert!(!inside(Shape::rect_filled(r, 6., ACCENT.gamma_multiply(0.08)), r.center()));
    assert!(inside(Shape::rect_filled(r, 10., ACCENT), r.center()) && !inside(Shape::rect_filled(r, 10., ACCENT), pos2(100., 100.)));
    let ring = Shape::circle_stroke(pos2(50., 50.), 30., Stroke::new(3., ACCENT));
    assert!(inside(ring.clone(), pos2(80., 50.)) && !inside(ring, pos2(50., 50.)));
    let line = Shape::line_segment([pos2(0., 0.), pos2(100., 100.)], Stroke::new(3., ACCENT));
    assert!(inside(line.clone(), pos2(50., 50.)) && !inside(line, pos2(80., 20.)));
    assert!(arrow(pos2(10., 10.), ACCENT, 1.).into_iter().any(|s| inside(s, pos2(12., 16.))));
    assert!(!inside(Shape::circle_filled(pos2(5., 5.), 9., Color32::TRANSPARENT), pos2(5., 5.)));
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
fn live_control_moves_the_pointer_itself() {
    let mut o = Overlay::new(mpsc::channel().1, Duration::from_millis(400));
    (o.display, o.scale, o.reduce_motion) = (Some(Rect::from_min_size(pos2(100., 0.), vec2(1000., 800.))), 2., false);
    let ctx = egui::Context::default();
    let near = |a: Pos2, b: Pos2| (a - b).length() < 0.6;
    let tell = |o: &mut Overlay, x: f64, down: bool| o.apply(&ctx, serde_json::json!({"ev":"at","x":x,"y":200.,"down":down}));
    tell(&mut o, 300., true);
    assert!(o.pressed() && o.target.is_none(), "no ring around a place that changes all the time");
    std::thread::sleep(Duration::from_millis(60));
    assert!(near(o.cursor(), pos2(100., 100.)), "there within the time of the next one: {:?}", o.cursor());
    // The next one starts from there, and a button that is up looks so.
    tell(&mut o, 500., false);
    assert!(!o.pressed() && o.cursor().x < 199.);
    std::thread::sleep(Duration::from_millis(60));
    assert!(near(o.cursor(), pos2(200., 100.)));
    // What is not told any more is not held any more.
    tell(&mut o, 500., true);
    o.moved -= Duration::from_millis(900);
    assert!(!o.pressed());
    // An ordinary step takes its own time again, from where the pointer is.
    tell(&mut o, 500., true);
    std::thread::sleep(Duration::from_millis(60));
    o.apply(&ctx, serde_json::json!({"ev":"aim","rect":[800.,600.,40.,20.],"text":"Click Save"}));
    assert!(o.live.is_none() && o.target.is_some() && !o.pressed() && o.way() == Duration::from_millis(400));
    tell(&mut o, 500., true);
    o.apply(&ctx, serde_json::json!({"ev":"end","text":"Score 12"}));
    assert!(o.live.is_none() && !o.pressed());
}

#[test]
fn draw_clear_and_colors_work_on_non_mac_overlay() {
    let mut o = Overlay::new(mpsc::channel().1, Duration::from_millis(120));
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
    let mut o = Overlay::new(mpsc::channel().1, Duration::from_millis(120));
    let now = Instant::now();
    // Moving right after creation: 60 fps.
    assert_eq!(o.next_repaint(now), Some(Duration::from_millis(16)));
    // Settled and nothing active: no periodic repaint (except Windows escape check).
    let settled = now + Duration::from_secs(10);
    #[cfg(not(windows))]
    assert_eq!(o.next_repaint(settled), None);
    // Scheduled close in the future waits until fade starts rather than spinning at 60 fps.
    o.closing = Some(settled + Duration::from_secs(5));
    #[cfg(not(windows))]
    assert_eq!(o.next_repaint(settled), Some(Duration::from_secs(5)));
    // Once fade starts, animates at 60 fps.
    assert_eq!(o.next_repaint(settled + Duration::from_secs(5)), Some(Duration::from_millis(16)));
}

#[test]
fn calm_speed_never_delays_aim_with_landing_time() {
    let mut o = Overlay::with_look(
        mpsc::channel().1,
        Duration::from_millis(300),
        crate::ui::look::Look { color: crate::ui::look::Color::Usual, size: crate::ui::look::WordSize::Usual, speed: crate::ui::look::CursorSpeed::Calm },
    );
    (o.display, o.scale) = (Some(Rect::from_min_size(pos2(0., 0.), vec2(1280., 800.))), 1.);
    let ctx = egui::Context::default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64();
    o.apply(&ctx, serde_json::json!({"ev":"aim","rect":[100.,100.,40.,20.],"text":"Click","land":now + 0.25}));
    assert!(o.way() <= Duration::from_millis(260), "calm must not exceed landing time: {:?}", o.way());
    // Without a landing time, calm slows the flight.
    o.apply(&ctx, serde_json::json!({"ev":"aim","rect":[200.,200.,40.,20.],"text":"Point"}));
    assert!(o.way() > Duration::from_millis(450), "calm slows flights without landing time: {:?}", o.way());
    // Fast arrives earlier than the landing time.
    o.look.speed = crate::ui::look::CursorSpeed::Fast;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64();
    o.apply(&ctx, serde_json::json!({"ev":"aim","rect":[300.,300.,40.,20.],"text":"Click","land":now + 0.40}));
    assert!(o.way() < Duration::from_millis(250), "fast may arrive earlier: {:?}", o.way());
}

#[test]
fn double_escape_triggers_only_on_two_quick_presses() {
    let mut o = Overlay::new(mpsc::channel().1, Duration::from_millis(120));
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
