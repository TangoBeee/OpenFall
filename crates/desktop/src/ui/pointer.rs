//! Openfall's own pointer, the same as on the Mac (`native/macos/Overlay.swift`): a rounded dart with a soft glow, which
//! flies like a hand, is pressed like a button, and wears a small sign of what is going on. Nothing is drawn round the
//! things it works on. Places are in points, times in seconds.
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use super::look::Color as Swatch;
use egui::{epaint::{CubicBezierShape, Vertex}, pos2, vec2, Align2, Color32, ColorImage, FontId, Mesh, Pos2, Rect, Shape, Stroke, TextureHandle, Vec2};
use std::f32::consts::{PI, TAU};

/// The dart with its point at nought, and how round each corner is.
const DART: [(Vec2, f32); 4] = [(vec2(0., 0.), 2.), (vec2(0.66, 27.5), 3.4), (vec2(9.02, 20.68), 2.6), (vec2(20.24, 18.92), 3.4)];
/// From here every corner can be seen.
const HEART: Vec2 = vec2(5.5, 15.4);
const BADGE: Vec2 = vec2(22., 28.);
/// Seconds between two pictures while it moves.
pub(crate) const STEP: f64 = 0.008;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Mood { Idle, Listening, Thinking, Working, Asking, Approval, Done, Error }
impl Mood {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "idle" => Self::Idle, "listening" => Self::Listening, "thinking" => Self::Thinking, "working" | "loading" => Self::Working,
            "asking" => Self::Asking, "approval" => Self::Approval, "done" => Self::Done, "error" => Self::Error, _ => return None,
        })
    }
    fn busy(self) -> bool { matches!(self, Self::Listening | Self::Thinking | Self::Working) }
    pub fn starts(self) -> bool { !matches!(self, Self::Idle | Self::Done | Self::Error) }
}

/// Upper left and lower right.
#[derive(Clone, Copy)]
pub(crate) struct Tint { pub top: Color32, pub low: Color32 }
impl Tint {
    pub fn of(swatch: Swatch) -> Self {
        if swatch == Swatch::Usual { return Self { top: Color32::from_rgb(64, 140, 255), low: Color32::from_rgb(153, 77, 255) }; }
        let [r, g, b] = swatch.rgb();
        Self { top: Color32::from_rgb(r, g, b), low: Color32::from_rgb(darker(r), darker(g), darker(b)) }
    }
    pub fn one([r, g, b]: [u8; 3]) -> Self { let c = Color32::from_rgb(r, g, b); Self { top: c, low: c } }
}
fn darker(c: u8) -> u8 { (c as f32 * 0.82) as u8 }

#[derive(Clone, Copy)]
struct Flight { from: Pos2, arc: Vec2, speed: Vec2, to: Pos2, start: f64, lasts: f64, lean: f32 }
impl Flight {
    /// The way a hand reaches: from the speed it has, smoothly faster and slower, exactly to its aim.
    fn at(&self, t: f64) -> Pos2 {
        let t = t.clamp(0., 1.);
        let (t3, t4, t5) = (t.powi(3), t.powi(4), t.powi(5));
        let go = (10. * t3 - 15. * t4 + 6. * t5) as f32;
        let carry = ((t - 6. * t3 + 8. * t4 - 3. * t5) * self.lasts) as f32;
        self.from + (self.to - self.from) * go + self.speed * carry + self.arc * (16. * t * t * (1. - t) * (1. - t)) as f32
    }
    fn part(&self, now: f64) -> f64 { ((now - self.start) / self.lasts).clamp(0., 1.) }
    fn speed(&self, now: f64) -> Vec2 {
        let (t, h) = (self.part(now), 0.004);
        if t <= 0. || t >= 1. { return Vec2::ZERO; }
        let (a, b) = ((t - h).max(0.), (t + h).min(1.));
        (self.at(b) - self.at(a)) / ((b - a) * self.lasts) as f32
    }
}

/// Seconds a hand needs to something so far away: farther takes longer, but not in proportion.
fn reach(d: f32) -> f64 { 0.11 + 0.05 * (d as f64 / 20. + 1.).log2() }
/// "Calm" only slows a flight that nobody waits for.
pub(crate) fn lasts(base: f64, lands: bool, speed: f64) -> f64 {
    let base = base.clamp(0.03, 2.);
    (base * if lands { speed.min(1.) } else { speed }).clamp(0.03, if lands { base } else { 2. })
}

pub(crate) struct Pointer {
    pub tint: Tint,
    /// How much longer than usual it flies.
    pub speed: f64,
    /// The person wants no movement.
    pub still: bool,
    /// Named, while several work at once.
    pub name: Option<String>,
    at: Option<Pos2>,
    /// It has worked already.
    pub aimed: bool,
    flight: Option<Flight>,
    /// Live control: where it came from, since when, for how long.
    follow: Option<(Pos2, f64, f64)>,
    followed: f64,
    side: f32,
    chance: u32,
    mood: Mood,
    mood_since: f64,
    grew: bool,
    /// Fully down at, let go at.
    press: Option<(f64, f64)>,
    waits: Option<(f64, f64)>,
    rings: Vec<(Pos2, f64)>,
    held: Option<f64>,
    seen: bool,
    turned: f64,
}

impl Pointer {
    pub fn new(tint: Tint) -> Self {
        Self { tint, speed: 1., still: false, name: None, at: None, aimed: false, flight: None, follow: None, followed: -10., side: 1., chance: 0x9E37_79B9, mood: Mood::Idle, mood_since: -10., grew: false,
            press: None, waits: None, rings: vec![], held: None, seen: false, turned: -10. }
    }
    fn any(&mut self) -> f32 {
        self.chance ^= self.chance << 13; self.chance ^= self.chance >> 17; self.chance ^= self.chance << 5;
        self.chance as f32 / u32::MAX as f32
    }
    pub fn seen(&self) -> bool { self.seen }
    pub fn placed(&self) -> bool { self.at.is_some() }
    #[cfg(test)]
    fn flies(&self) -> bool { self.flight.is_some() }
    pub fn mood(&self) -> Mood { self.mood }
    pub fn show(&mut self, now: f64) { if !self.seen { (self.seen, self.turned) = (true, now); } }
    pub fn place(&mut self, p: Pos2) { (self.at, self.flight, self.follow) = (Some(p), None, None); }
    /// Another screen, or another scale: everything is counted from a new corner.
    pub fn shift(&mut self, f: impl Fn(Pos2) -> Pos2) {
        self.at = self.at.map(&f);
        if let Some(l) = &mut self.flight { (l.from, l.to) = (f(l.from), f(l.to)); }
        if let Some(l) = &mut self.follow { l.0 = f(l.0); }
        for r in &mut self.rings { r.0 = f(r.0); }
    }
    pub fn where_at(&self, now: f64) -> Option<Pos2> {
        if let Some(f) = &self.flight { return Some(f.at(f.part(now))); }
        let at = self.at?;
        Some(self.follow.map_or(at, |(from, since, time)| from.lerp(at, ((now - since) / time).clamp(0., 1.) as f32)))
    }
    pub fn set(&mut self, mood: Mood, now: f64) {
        if mood == self.mood { if matches!(mood, Mood::Done | Mood::Error) { self.mood_since = now; } return; }
        (self.grew, self.mood, self.mood_since) = (self.mood == Mood::Idle, mood, now);
    }
    /// It reads while live control plays: the sign does not go back and forth.
    pub fn thinks(&mut self, now: f64) {
        if !matches!(self.mood, Mood::Approval | Mood::Asking) && now - self.followed > 0.5 { self.set(Mood::Thinking, now); }
    }

    /// Off to this place. `lands` is how many seconds from now it has to be there.
    pub fn fly(&mut self, to: Pos2, lands: Option<f64>, now: f64) {
        let from = self.where_at(now).unwrap_or(to);
        let speed = self.flight.map_or(Vec2::ZERO, |f| f.speed(now));
        self.place(from);
        self.show(now);
        let d = from.distance(to);
        if self.still || d <= 1.5 { self.place(to); return; }
        let way = (to - from) / d;
        // A hand swings a little to one side, and two trips never look alike.
        if self.any() < 0.65 { self.side = -self.side; }
        let bow = (d * (0.02 + 0.065 * self.any())).min(42.) * self.side;
        let lasts = lasts(lands.unwrap_or_else(|| reach(d)), lands.is_some(), self.speed);
        self.flight = Some(Flight { from, arc: vec2(-way.y, way.x) * bow, speed, to, start: now, lasts, lean: way.x });
    }
    /// Live control moves it many times a second: there in the time until the next of these, so that all look like one.
    pub fn go_along(&mut self, to: Pos2, down: bool, now: f64) {
        let gap = now - self.followed;
        let from = self.where_at(now).unwrap_or(to);
        (self.followed, self.aimed, self.waits) = (now, true, None);
        self.place(to);
        self.show(now);
        let d = from.distance(to) as f64;
        if !self.still && d >= 0.5 { self.follow = Some((from, now, if gap < 0.1 { gap.clamp(0.016, 0.05) } else { (0.03 + d / 8000.).min(0.12) })); }
        if down { self.held = Some(now); } else { self.let_go(now); }
    }
    pub fn let_go(&mut self, now: f64) { if self.held.take().is_some() { self.press = Some((now - 0.01, now)); } }
    /// Fully down and let go at these moments, the same at which the app gets them. One still on its way gets there first.
    pub fn click(&mut self, to: Pos2, down: f64, up: f64, now: f64) {
        let down = down.max(now + 0.02);
        let up = up.max(down + 0.04);
        let goal = self.flight.map(|f| f.to).or(self.at);
        if goal.is_none_or(|g| g.distance(to) > 2.) { self.fly(to, Some(down - now), now); }
        self.aimed = true;
        if self.flight.is_some() { self.waits = Some((down, up)); } else { self.pressed(down, up); }
    }
    fn pressed(&mut self, down: f64, up: f64) {
        self.press = Some((down, up));
        if let Some(at) = self.at { self.rings.push((at, down)); }
    }

    /// What time brings by itself.
    pub fn tick(&mut self, now: f64) {
        if let Some(f) = self.flight.filter(|f| now - f.start >= f.lasts - 1e-6) {
            self.place(f.to);
            if let Some((down, up)) = self.waits.take() { let down = down.max(now + 0.02); self.pressed(down, up.max(down + 0.04)); }
        }
        if self.follow.is_some_and(|(_, since, time)| now - since >= time) { self.follow = None; }
        // A press is told again and again. Without a word nothing is held any more.
        if self.held.is_some_and(|t| now - t > 0.8) { self.let_go(now); }
        if self.press.is_some_and(|(_, up)| now > up + 0.09) { self.press = None; }
        self.rings.retain(|(_, t)| now < t + 0.35);
        if matches!(self.mood, Mood::Done | Mood::Error) && now - self.mood_since > 1.6 { self.set(Mood::Idle, now); }
    }
    /// Seconds until it looks different. None while nothing moves.
    pub fn next(&self, now: f64) -> Option<f64> {
        if !self.seen { return None; }
        if self.flight.is_some() || self.follow.is_some() || self.press.is_some() || !self.rings.is_empty() || now - self.turned < 0.2 || now - self.mood_since < 0.25 { return Some(STEP); }
        if let Some(t) = self.held { return Some((0.81 - (now - t)).max(STEP)); }
        // Slow changes need fewer pictures.
        if self.mood.busy() && !self.still { return Some(if self.mood == Mood::Working { 0.016 } else { 0.033 }); }
        matches!(self.mood, Mood::Done | Mood::Error).then(|| (1.61 - (now - self.mood_since)).max(STEP))
    }

    fn small(&self, now: f64) -> f32 {
        if self.still { return 1.; }
        if self.held.is_some() { return 0.8; }
        let Some((down, up)) = self.press else { return 1. };
        let lead = 0.05;
        1. - 0.2 * if now < down { 1. - ((down - now) / lead).min(1.) } else if now < up { 1. } else { 1. - ((now - up) / 0.09).min(1.) } as f32
    }

    pub fn draw(&self, p: &egui::Painter, glow: &Glow, now: f64, part: f32) {
        for (at, since) in &self.rings {
            let t = ((now - since) / 0.35) as f32;
            if t < 0. { continue; }
            let e = 1. - (1. - t.min(1.)).powi(2);
            let (r, w) = if self.still { (26., 2.5) } else { (5. + 21. * e, 3. - 2. * e) };
            p.circle_stroke(*at, r, Stroke::new(w, self.tint.low.gamma_multiply(0.95 * (1. - e) * part)));
        }
        let Some(tip) = self.where_at(now) else { return };
        let t = ((now - self.turned) / 0.15).clamp(0., 1.) as f32;
        let seen = part * t;
        if seen <= 0. || !self.seen { return; }
        let grown = if !self.still { 0.6 + 0.4 * (1. - (1. - t).powi(2)) } else { 1. };
        let k = grown * self.small(now);
        let lean = self.flight.map_or(0., |f| f.lean * 0.12 * (PI * f.part(now) as f32).sin());
        let (sin, cos) = lean.sin_cos();
        let to = |v: Vec2| tip + vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos) * k;
        let breath = if self.mood.busy() && self.flight.is_none() && !self.still { 0.575 + 0.275 * ((now / 0.9) as f32 * PI).sin() } else { 0.55 };
        glow.soft(p, &to, self.tint.low.gamma_multiply(breath * seen));
        glow.dark(p, &to, Color32::from_black_alpha((0.28 * 255. * seen) as u8));
        // Blue above, violet below.
        let line = outline();
        let mut body = Mesh::default();
        let mut add = |v: Vec2| {
            let along = ((v.x / 20.24 - 0.1) * 0.8 + (v.y / 27.5) * 1.) / 1.64;
            body.vertices.push(Vertex { pos: to(v), uv: egui::epaint::WHITE_UV, color: blend(self.tint.top, self.tint.low, along.clamp(0., 1.)).gamma_multiply(seen) });
        };
        add(HEART);
        for v in &line { add(*v); }
        let n = line.len() as u32;
        for i in 0..n { body.indices.extend([0, 1 + i, 1 + (i + 1) % n]); }
        p.add(body);
        p.add(Shape::closed_line(line.iter().map(|v| to(*v)).collect(), Stroke::new(1.8 * k, Color32::WHITE.gamma_multiply(seen))));
        self.sign(p, tip + BADGE, now, seen);
        if let Some(name) = &self.name {
            let text = p.layout_no_wrap(name.chars().take(18).collect(), FontId::proportional(11.), self.tint.top.gamma_multiply(seen));
            let size = vec2(text.size().x + 14., 16.);
            let at = Rect::from_min_size(tip + vec2(34., 20.), size);
            p.rect_filled(at, 6., Color32::from_gray(20).gamma_multiply(0.96 * seen));
            p.galley(at.center() - text.size() / 2., text, Color32::WHITE);
        }
    }

    /// The round sign under its tail. It moves along but never leans.
    fn sign(&self, p: &egui::Painter, at: Pos2, now: f64, seen: f32) {
        if self.mood == Mood::Idle { return; }
        let t = (now - self.mood_since) as f32;
        let a = seen * if self.grew { (t / 0.15).clamp(0., 1.) } else { 1. };
        let pop = |from: f32, most: f32| if t < 0.121 { from + (most - from) * ease(t / 0.121) } else { most + (1. - most) * ease((t - 0.121) / 0.099) };
        let k = if self.still { 1. } else if self.grew { pop(0.4, 1.12) } else { pop(1., 1.16) };
        for i in 0..10 { p.circle_filled(at + vec2(0., 1.), (9.6 + i as f32 * 0.5) * k, Color32::from_black_alpha((7. * a) as u8)); }
        p.circle_filled(at, 10. * k, Color32::WHITE.gamma_multiply(0.97 * a));
        let ink = |r, g, b| Color32::from_rgb(r, g, b).gamma_multiply(a);
        let line = |points: &[(f32, f32)], w: f32, c: Color32| {
            let points: Vec<Pos2> = points.iter().map(|(x, y)| at + vec2(*x, *y) * k).collect();
            for end in [points[0], points[points.len() - 1]] { p.circle_filled(end, w * k / 2., c); }
            p.add(Shape::line(points, Stroke::new(w * k, c)));
        };
        match self.mood {
            Mood::Working => {
                let from = (now / if self.still { 1.6 } else { 0.8 }).fract() as f32 * TAU;
                let arc: Vec<(f32, f32)> = (0..=28).map(|i| { let a = from + 1.45 * PI * i as f32 / 28.; (5.5 * a.cos(), 5.5 * a.sin()) }).collect();
                line(&arc, 2.2, self.tint.low.gamma_multiply(a));
            }
            Mood::Listening => {
                let c = ink(255, 69, 84);
                p.rect_filled(Rect::from_center_size(at - vec2(0., 2.) * k, vec2(4.4, 7.8) * k), 2.2 * k, c);
                let bow: Vec<(f32, f32)> = (0..=12).map(|i| { let a = PI * i as f32 / 12.; (4. * a.cos(), -0.6 + 4. * a.sin()) }).collect();
                line(&bow, 1.3, c);
                line(&[(0., 3.6), (0., 5.6)], 1.3, c);
                line(&[(-1.8, 5.7), (1.8, 5.7)], 1.3, c);
            }
            Mood::Thinking => {
                let b = if self.still { 1. } else { 1. - 0.1 * ((now / 0.75) as f32 * PI).cos() };
                let c = ink(255, 178, 0);
                let k = k * b;
                p.circle_filled(at + vec2(0., -1.7) * k, 4.2 * k, c);
                p.add(Shape::convex_polygon(vec![at + vec2(-3.1, 0.9) * k, at + vec2(3.1, 0.9) * k, at + vec2(1.9, 3.3) * k, at + vec2(-1.9, 3.3) * k], c, Stroke::NONE));
                p.rect_filled(Rect::from_center_size(at + vec2(0., 4.3) * k, vec2(3.8, 1.) * k), 0.5, c);
                p.rect_filled(Rect::from_center_size(at + vec2(0., 5.9) * k, vec2(2.4, 1.) * k), 0.5, c);
            }
            Mood::Asking => {
                let c = self.tint.low.gamma_multiply(a);
                for dx in [-0.3, 0.3] { p.text(at + vec2(dx, 0.), Align2::CENTER_CENTER, "?", FontId::proportional(14. * k), c); }
            }
            Mood::Approval => {
                let c = ink(255, 140, 0);
                p.rect_filled(Rect::from_min_max(at + vec2(-3.1, -0.6) * k, at + vec2(3.6, 5.6) * k), 2.4 * k, c);
                for (x, top) in [(-2.3, -4.2), (-0.5, -5.6), (1.2, -5.1), (2.9, -3.6)] { line(&[(x, top), (x, 1.)], 1.35, c); }
                line(&[(-4.9, 0.4), (-2.6, 3.4)], 1.5, c);
            }
            Mood::Done => line(&[(-3.9, 0.3), (-1.2, 3.1), (4., -3.2)], 2.2, ink(41, 184, 92)),
            Mood::Error => { let c = ink(242, 56, 51); line(&[(0., -4.6), (0., 1.3)], 2.2, c); p.circle_filled(at + vec2(0., 4.5) * k, 1.35 * k, c); }
            Mood::Idle => {}
        }
    }
}

fn ease(t: f32) -> f32 { 1. - (1. - t.clamp(0., 1.)).powi(2) }
fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t + 0.5) as u8;
    Color32::from_rgba_premultiplied(f(0), f(1), f(2), f(3))
}

/// The dart's edge with its round corners.
fn outline() -> Vec<Vec2> {
    let n = DART.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (c, r) = DART[i];
        let (a, b) = ((DART[(i + n - 1) % n].0 - c).normalized(), (DART[(i + 1) % n].0 - c).normalized());
        let half = (a.dot(b)).clamp(-1., 1.).acos() / 2.;
        let back = r / half.tan();
        // As near to a circle as such a curve gets.
        let pull = back - r * 4. / 3. * ((PI - 2. * half) / 4.).tan();
        let p = |v: Vec2| (c + v).to_pos2();
        let curve = CubicBezierShape::from_points_stroke([p(a * back), p(a * pull), p(b * pull), p(b * back)], false, Color32::TRANSPARENT, Stroke::NONE);
        out.extend((0..=8).map(|i| curve.sample(i as f32 / 8.).to_vec2()));
    }
    out
}

/// The light round the dart and the shadow under it, made once.
pub(crate) struct Glow { soft: TextureHandle, dark: TextureHandle }
const SOFT: (f32, f32) = (7., 1.);
const DARK: (f32, f32) = (1.5, 3.);
impl Glow {
    pub fn new(ctx: &egui::Context) -> Self {
        let make = |name: &str, (blur, fine)| ctx.load_texture(name, shade(blur, fine), egui::TextureOptions::LINEAR);
        Self { soft: make("pointer glow", SOFT), dark: make("pointer shadow", DARK) }
    }
    fn soft(&self, p: &egui::Painter, to: &impl Fn(Vec2) -> Pos2, c: Color32) { lay(p, &self.soft, place(SOFT.0), to, c); }
    fn dark(&self, p: &egui::Painter, to: &impl Fn(Vec2) -> Pos2, c: Color32) { lay(p, &self.dark, place(DARK.0).translate(vec2(0., 1.)), to, c); }
}
fn place(blur: f32) -> Rect { Rect::from_min_max(Pos2::ZERO, pos2(21., 28.)).expand((blur * 2.6).ceil()) }
fn lay(p: &egui::Painter, t: &TextureHandle, r: Rect, to: &impl Fn(Vec2) -> Pos2, color: Color32) {
    let mut m = Mesh::with_texture(t.id());
    for (at, uv) in [(r.left_top(), pos2(0., 0.)), (r.right_top(), pos2(1., 0.)), (r.right_bottom(), pos2(1., 1.)), (r.left_bottom(), pos2(0., 1.))] {
        m.vertices.push(Vertex { pos: to(at.to_vec2()), uv, color });
    }
    m.indices.extend([0, 1, 2, 0, 2, 3]);
    p.add(m);
}
/// The dart out of focus, in white.
fn shade(blur: f32, fine: f32) -> ColorImage {
    let area = place(blur);
    let (w, h) = ((area.width() * fine) as usize, (area.height() * fine) as usize);
    let edge = outline();
    let inside = |p: Vec2| {
        let mut odd = false;
        for i in 0..edge.len() {
            let (a, b) = (edge[i], edge[(i + 1) % edge.len()]);
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x { odd = !odd; }
        }
        odd
    };
    let mut dots: Vec<f32> = (0..w * h).map(|i| {
        let at = area.min + vec2((i % w) as f32 + 0.5, (i / w) as f32 + 0.5) / fine;
        f32::from(inside(at.to_vec2()) as u8)
    }).collect();
    let far = (blur * fine * 2.6) as i32;
    let weight: Vec<f32> = (-far..=far).map(|i| (-(i * i) as f32 / (2. * (blur * fine).powi(2))).exp()).collect();
    let whole: f32 = weight.iter().sum();
    for across in [true, false] {
        dots = (0..w * h).map(|i| {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            let get = |d: i32| { let (x, y) = if across { (x + d, y) } else { (x, y + d) }; if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { 0. } else { dots[y as usize * w + x as usize] } };
            weight.iter().enumerate().map(|(n, k)| k * get(n as i32 - far)).sum::<f32>() / whole
        }).collect();
    }
    ColorImage { size: [w, h], pixels: dots.iter().map(|a| { let a = (a * 255. + 0.5) as u8; Color32::from_rgba_premultiplied(a, a, a, a) }).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer() -> Pointer { let mut p = Pointer::new(Tint::of(Swatch::Usual)); p.place(pos2(100., 100.)); p.show(0.); p }

    #[test]
    fn it_flies_like_a_hand_and_lands_in_time() {
        let mut p = pointer();
        p.fly(pos2(500., 300.), Some(0.25), 1.);
        let spots: Vec<Pos2> = (0..=25).map(|i| p.where_at(1. + i as f64 / 100.).unwrap()).collect();
        assert!(spots[0].distance(pos2(100., 100.)) < 0.1 && spots[25].distance(pos2(500., 300.)) < 0.1);
        let steps: Vec<f32> = spots.windows(2).map(|w| w[0].distance(w[1])).collect();
        assert!(steps[0] < steps[12] / 4. && steps[24] < steps[12] / 4., "slow at both ends: {steps:?}");
        // A new aim on the way bends the path and never makes it jump.
        let before = p.where_at(1.12).unwrap();
        p.fly(pos2(120., 600.), None, 1.12);
        assert!(p.where_at(1.12).unwrap().distance(before) < 0.1 && p.where_at(1.128).unwrap().distance(before) < 40.);
        p.tick(4.);
        assert!(!p.flies() && p.where_at(4.) == Some(pos2(120., 600.)));
        // Calm is never late where somebody waits, and takes its time elsewhere.
        assert!(lasts(0.25, true, 1.8) <= 0.25 && lasts(0.3, false, 1.8) > 0.5 && lasts(0.4, true, 0.45) < 0.2);
    }

    #[test]
    fn a_press_waits_for_the_pointer_and_shows_where_it_was() {
        let mut p = pointer();
        p.fly(pos2(400., 100.), Some(0.2), 1.);
        p.click(pos2(400., 100.), 1.2, 1.3, 1.1);
        assert!(p.press.is_none() && p.rings.is_empty());
        p.tick(1.2);
        assert!(p.press.is_some() && p.rings[0].0 == pos2(400., 100.));
        assert!(p.small(1.25) < 0.85 && p.small(1.5) == 1.);
        p.tick(2.);
        assert!(p.press.is_none() && p.rings.is_empty() && p.next(3.).is_none(), "at rest it costs nothing");
    }

    #[test]
    fn live_control_moves_it_itself_and_what_is_not_told_is_not_held() {
        let mut p = pointer();
        p.go_along(pos2(300., 100.), true, 5.);
        assert!(p.small(5.) == 0.8 && p.where_at(5.2) == Some(pos2(300., 100.)));
        p.go_along(pos2(340., 100.), false, 5.02);
        assert!(p.held.is_none() && p.where_at(5.02).unwrap().x < 340.);
        p.go_along(pos2(340., 100.), true, 5.04);
        p.tick(5.9);
        assert!(p.held.is_none());
    }

    #[test]
    fn a_sign_of_the_end_goes_by_itself() {
        let mut p = pointer();
        p.set(Mood::Working, 1.);
        assert!(p.next(3.).is_some());
        p.set(Mood::Done, 3.);
        assert!(p.next(4.).is_some_and(|s| s > 0.5));
        p.tick(4.7);
        assert!(p.mood() == Mood::Idle && p.next(5.).is_none());
    }

    /// Pictures of it, to look at: OPENFALL_LOOK names the folder.
    #[test]
    fn it_looks_like_the_one_on_the_mac() {
        let Some(dir) = std::env::var_os("OPENFALL_LOOK") else { return };
        let ctx = egui::Context::default();
        let (k, size) = (4., vec2(620., 150.));
        let mut sheets = super::super::paper::Sheets::default();
        let mut out = None;
        for _ in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), viewports: [(egui::ViewportId::ROOT, egui::ViewportInfo { native_pixels_per_point: Some(k), ..Default::default() })].into_iter().collect(), ..Default::default() };
            let got = ctx.run(raw, |ctx| {
                let glow = Glow::new(ctx);
                let p = ctx.layer_painter(egui::LayerId::background());
                for (row, (ground, swatch)) in [(Color32::from_gray(245), Swatch::Usual), (Color32::from_rgb(30, 34, 44), Swatch::Green)].into_iter().enumerate() {
                    p.rect_filled(Rect::from_min_size(pos2(0., row as f32 * 75.), vec2(620., 75.)), 0., ground);
                    for (i, mood) in [Mood::Idle, Mood::Listening, Mood::Thinking, Mood::Working, Mood::Asking, Mood::Approval, Mood::Done, Mood::Error].into_iter().enumerate() {
                        let mut a = Pointer::new(Tint::of(swatch));
                        a.place(pos2(25. + i as f32 * 62., 15. + row as f32 * 75.));
                        a.show(0.);
                        a.set(mood, 0.);
                        a.draw(&p, &glow, 1., 1.);
                    }
                    let mut a = Pointer::new(Tint::of(swatch));
                    a.place(pos2(545., 30. + row as f32 * 75.));
                    a.show(0.);
                    a.click(pos2(545., 30. + row as f32 * 75.), 1., 1.1, 0.9);
                    a.draw(&p, &glow, 1.09, 1.);
                }
            });
            sheets.take(&got.textures_delta);
            out = Some(got);
        }
        let out = out.unwrap();
        let parts = ctx.tessellate(out.shapes, out.pixels_per_point);
        let (w, h) = ((size.x * k) as usize, (size.y * k) as usize);
        let mut dots = vec![[0u8; 4]; w * h];
        super::super::paper::Paper { dots: &mut dots, row: w, wide: w, high: h, from: [0, 0] }.draw(&parts, &sheets, k);
        let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
        for d in dots { ppm.extend([d[2], d[1], d[0]]); }
        std::fs::write(std::path::Path::new(&dir).join("pointer.ppm"), ppm).unwrap();
    }
}
