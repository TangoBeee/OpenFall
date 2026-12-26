//! A guide for worlds that are seen through one's own eyes. The model points at what it means in the
//! pictures it gets, again and again while the figure walks; in between the guide goes on towards it. A
//! place that was pointed at is kept as a direction of the view, so it stays right however the view is
//! turned meanwhile, and every picture corrects it a little. What is in the way is jumped or walked
//! round, and what is hit counts as broken when it is gone from the picture, not when the time is over.
use super::{eyes::{self, Area}, host::Wired, Act, Seen};
use crate::{capture::shot::Rgb, engine::session::Result};
use std::{collections::VecDeque, sync::atomic::Ordering::SeqCst, time::Instant};

/// Part of the picture that changes while one walks; less than that is somebody else, or a cloud.
const MOVES: f64 = 0.035;
/// Longest for one block, in seconds: stone with bare hands takes seven and a half.
const HARD: f64 = 9.;
/// What is this near is in reach: wood takes a bare hand three seconds, whether that shows or not.
const SLOW: f64 = 3.4;

macro_rules! note { ($($t:tt)*) => { if cfg!(test) && std::env::var("GUIDE_LOG").is_ok() { eprintln!($($t)*); } } }

fn luma([r, g, b]: [u8; 3]) -> f64 { (77. * r as f64 + 150. * g as f64 + 29. * b as f64) / 256. }
fn around((x, y): (f64, f64), half: (f64, f64), img: &Rgb) -> Area {
    let (l, t) = ((x - half.0).clamp(0., img.w as f64), (y - half.1).clamp(0., img.h as f64));
    eyes::within(img, [l as usize, t as usize, (x + half.0 - l).max(0.) as usize, (y + half.1 - t).max(0.) as usize])
}
fn cut(img: &Rgb, [l, t, w, h]: Area) -> Rgb {
    let mut px = Vec::with_capacity(w * h * 3);
    for y in t..t + h { let at = (y * img.w + l) * 3; px.extend_from_slice(&img.px[at..at + w * 3]); }
    Rgb { w, h, px }
}
/// The picture without the cross in its middle, which stays where it is whatever moves behind it.
fn clear(img: &Rgb) -> Rgb {
    let mut out = img.clone();
    let (cx, cy) = (img.w / 2, img.h / 2);
    if img.w < 80 || img.h < 80 { return out; }
    let (long, thick, off) = (img.w / 55, img.w / 300, img.w / 120);
    let mut put = |x: usize, y: usize, from: (usize, usize)| { let c = eyes::pixel(img, from.0, from.1); let at = (y * img.w + x) * 3; out.px[at..at + 3].copy_from_slice(&c); };
    for a in 0..=2 * long { for b in 0..=2 * thick {
        let (x, y) = (cx + b - thick, cy + a - long);
        put(x, y, (if b < thick { x - off } else { x + off }, if a.abs_diff(long) <= thick { if a < long { y - off } else { y + off } } else { y }));
        let (x, y) = (cx + a - long, cy + b - thick);
        if a.abs_diff(long) > thick { put(x, y, (x, if b < thick { y - off } else { y + off })); }
    } }
    out
}

/// How a surface looks, near or far: its colour, how bright and how lively it is, and whether its lines
/// stand like those of a trunk.
#[derive(Clone, Copy, Debug, Default)]
struct Look { r: f64, g: f64, luma: f64, lively: f64, stands: f64 }
impl Look {
    fn of(img: &Rgb, a: Area) -> Self {
        let [l, t, w, h] = eyes::within(img, a);
        let (mut sum, mut n, mut light, mut square, mut gx, mut gy) = ([0f64; 3], 0f64, 0f64, 0f64, 0f64, 0f64);
        let step = (w.min(h) / 18).max(1);
        for y in (t..t + h).step_by(step) { for x in (l..l + w).step_by(step) {
            let p = eyes::pixel(img, x, y);
            let v = luma(p);
            for i in 0..3 { sum[i] += p[i] as f64; }
            (n, light, square) = (n + 1., light + v, square + v * v);
            if x + step < l + w { gx += (luma(eyes::pixel(img, x + step, y)) - v).abs(); }
            if y + step < t + h { gy += (luma(eyes::pixel(img, x, y + step)) - v).abs(); }
        } }
        if n < 4. { return Self::default(); }
        let all = (sum[0] + sum[1] + sum[2]).max(1.);
        let mean = light / n;
        Self { r: sum[0] / all, g: sum[1] / all, luma: mean, lively: (square / n - mean * mean).max(0.).sqrt() / (mean + 8.), stands: (gx + 1.) / (gx + gy + 2.) }
    }
    /// How different they are: 1 is the most that still passes for the same.
    fn off(&self, o: &Look) -> f64 {
        let colour = (self.r - o.r).hypot(self.g - o.g) / 0.03;
        let light = ((self.luma + 12.) / (o.luma + 12.)).ln() / 0.5;
        let lively = ((self.lively + 0.03) / (o.lively + 0.03)).ln() / 0.5;
        let lines = (self.stands - o.stands) / 0.2;
        (colour * colour + light * light + lively * lively + lines * lines).sqrt()
    }
    /// The same stuff seen from another side: only its colour counts.
    fn stuff(&self, o: &Look) -> bool { (self.r - o.r).hypot(self.g - o.g) < 0.05 && ((self.luma + 12.) / (o.luma + 12.)).ln().abs() < 0.8 }
}

/// The picture made three times smaller: what flickers in the far surfaces of a game is evened out.
struct Small { w: usize, h: usize, px: Vec<[f32; 3]>, by: f64 }
impl Small {
    fn of(img: &Rgb) -> Self {
        let k = (img.w as f64 / 320.).round().max(1.) as usize;
        let (w, h) = (img.w / k, img.h / k);
        let mut px = Vec::with_capacity(w * h);
        for j in 0..h { for i in 0..w {
            let mut sum = [0u32; 3];
            for y in j * k..(j + 1) * k { for x in i * k..(i + 1) * k { let p = eyes::pixel(img, x, y); for c in 0..3 { sum[c] += p[c] as u32; } } }
            px.push(sum.map(|v| v as f32 / (k * k) as f32));
        } }
        Self { w, h, px, by: k as f64 }
    }
    /// The square around a cell, or none where it does not fit.
    fn square(&self, x: isize, y: isize, r: isize) -> Option<Vec<[f32; 3]>> {
        if x < r || y < r || x + r >= self.w as isize || y + r >= self.h as isize { return None; }
        Some((y - r..=y + r).flat_map(|j| { let at = j as usize * self.w; self.px[at + (x - r) as usize..=at + (x + r) as usize].iter().copied() }).collect())
    }
    /// The colour between the cells.
    fn at(&self, x: f64, y: f64) -> [f32; 3] {
        let (x, y) = (x.clamp(0., self.w as f64 - 1.001), y.clamp(0., self.h as f64 - 1.001));
        let (i, j, a, b) = (x as usize, y as usize, x.fract() as f32, y.fract() as f32);
        let p = |i: usize, j: usize| self.px[j * self.w + i];
        let (q, r, s, t) = (p(i, j), p(i + 1, j), p(i, j + 1), p(i + 1, j + 1));
        std::array::from_fn(|c| (q[c] * (1. - a) + r[c] * a) * (1. - b) + (s[c] * (1. - a) + t[c] * a) * b)
    }
}
/// How much two pieces look the same, colours and all: -1 to 1.
fn alike(a: &[[f32; 3]], b: &[[f32; 3]]) -> f64 {
    let n = a.len().max(1) as f64;
    let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
    for c in 0..3 {
        let (mut s, mut t, mut ss, mut tt, mut st) = (0f64, 0f64, 0f64, 0f64, 0f64);
        for (p, q) in a.iter().zip(b) { let (p, q) = (p[c] as f64, q[c] as f64); s += p; t += q; ss += p * p; tt += q * q; st += p * q; }
        ab += st - s * t / n; aa += ss - s * s / n; bb += tt - t * t / n;
    }
    if aa > 1. && bb > 1. { ab / (aa * bb).sqrt() } else { 0. }
}

/// The colour of a small piece without its light, and the light.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tint { r: f64, g: f64, luma: f64 }
impl Tint {
    fn of(img: &Rgb, (x, y): (f64, f64), half: (f64, f64)) -> Self {
        let [l, t, w, h] = around((x, y), half, img);
        let (mut sum, mut n) = ([0f64; 3], 0f64);
        for j in (t..t + h.max(1)).step_by(2) { for i in l..l + w.max(1) {
            let p = eyes::pixel(img, i.min(img.w - 1), j.min(img.h - 1));
            for c in 0..3 { sum[c] += p[c] as f64; }
            n += 1.;
        } }
        let all = (sum[0] + sum[1] + sum[2]).max(1.);
        Self { r: sum[0] / all, g: sum[1] / all, luma: (77. * sum[0] + 150. * sum[1] + 29. * sum[2]) / 256. / n }
    }
    /// The same stuff, in the sun or in the shade.
    fn like(&self, o: &Tint, most: f64) -> bool { (self.r - o.r).hypot(self.g - o.g) < most && ((self.luma + 12.) / (o.luma + 12.)).ln().abs() < 1.1 }
}
/// Something that stands out from what is beside it by its colour: that colour, how far from it still
/// is the same, and how broad it is.
#[derive(Clone, Copy, Debug)]
struct Stripe { tint: Tint, most: f64, w: f64 }
impl Stripe { fn is(&self, t: &Tint) -> bool { t.like(&self.tint, self.most) } }

/// From where to where that colour reaches at this place, or none when it is not there.
fn reach(img: &Rgb, (x, y): (f64, f64), s: &Stripe) -> Option<(f64, f64)> {
    let (w, half) = (img.w as f64, (1., (img.h as f64 * 0.014).max(3.)));
    let is = |x: f64| s.is(&Tint::of(img, (x, y), half));
    if x < 0. || x >= w || y < 0. || y >= img.h as f64 || !is(x) { return None; }
    let gap = (w * 0.008).max(4.);
    let go = |way: f64| {
        let (mut last, mut at) = (x, x + 2. * way);
        while at >= 0. && at < w && (at - last).abs() <= gap { if is(at) { last = at; } at += 2. * way; }
        last
    };
    Some((go(-1.), go(1.)))
}
/// Rows one below the other in which that colour reaches from about the same place to about the same.
#[derive(Clone, Copy, Debug)]
struct Block { l: f64, r: f64, top: f64, bottom: f64, rows: usize }
impl Block {
    fn w(&self) -> f64 { self.r - self.l + 2. }
    fn mid(&self) -> f64 { (self.l + self.r) / 2. }
    /// It goes up rather than sideways, like a trunk; a bank of earth of the same colour lies.
    fn stands(&self) -> bool { self.bottom - self.top > 0.7 * self.w() }
}
/// What is there of that colour, above and below this place: in as many rows of the picture.
fn blocks(img: &Rgb, (x, y): (f64, f64), s: &Stripe, high: f64) -> Vec<Block> {
    let h = img.h as f64;
    let step = 0.022 * h;
    let n = (high / step).round() as i32;
    let mut all: Vec<Block> = vec![];
    for k in -n..=n {
        let v = y + k as f64 * step;
        if v < 0.015 * h || v > 0.86 * h { continue; }
        let Some((l, r)) = reach(img, (x, v), s) else { continue };
        let near = 4. + 0.16 * (r - l);
        // A leaf before one row of it does not end it.
        match all.iter_mut().rev().take(2).find(|b| v - b.bottom < 2.5 * step && (b.l - l).abs() < near && (b.r - r).abs() < near) {
            Some(b) => { let n = b.rows as f64; (b.l, b.r, b.bottom, b.rows) = ((b.l * n + l) / (n + 1.), (b.r * n + r) / (n + 1.), v + step / 2., b.rows + 1); }
            None => all.push(Block { l, r, top: v - step / 2., bottom: v + step / 2., rows: 1 }),
        }
    }
    all
}
/// The colour of all that is around this place, when that is one stuff: right before a trunk one strip
/// of its bark is no thin tree far away.
fn stuff(img: &Rgb, (x, y): (f64, f64)) -> Option<Tint> {
    let half = img.w as f64 * 0.036;
    let all: Vec<Tint> = (0..25).map(|i| Tint::of(img, (x + ((i % 5) as f64 / 2. - 1.) * half, y + ((i / 5) as f64 / 2. - 1.) * half), (3., 3.))).collect();
    let mean = |f: fn(&Tint) -> f64| all.iter().map(f).sum::<f64>() / 25.;
    let tint = Tint { r: mean(|t| t.r), g: mean(|t| t.g), luma: mean(|t| t.luma) };
    (all.iter().filter(|t| t.like(&tint, 0.07)).count() > 22).then_some(tint)
}
/// What is pointed at here, when it stands out from what is on both sides of it. Somebody who points a
/// little beside something narrow means that, not what is behind it. `all`: it may fill the picture.
fn stands_out(img: &Rgb, to: (f64, f64), all: bool) -> Option<(Stripe, f64)> {
    let (w, h) = (img.w as f64, img.h as f64);
    let half = (2., (h * 0.014).max(3.));
    if let Some(tint) = stuff(img, to) {
        let s = Stripe { tint, most: 0.085, w: 0. };
        let found = blocks(img, to, &s, 0.3 * h);
        let b = found.iter().filter(|b| b.rows > 1 && (b.top..=b.bottom).contains(&to.1)).max_by_key(|b| b.rows).or(found.iter().max_by_key(|b| b.rows));
        if let Some(b) = b {
            let ends = b.l > 2. && b.r < w - 3. && b.w() < 0.6 * w;
            if ends && (b.mid() - to.0).abs() < 0.03 * w + 0.3 * b.w() { return Some((Stripe { w: b.w(), ..s }, b.mid())); }
            if all { return Some((Stripe { w: b.w(), ..s }, to.0)); }
        }
    }
    let try_at = |x: f64, most: f64| {
        let s = Stripe { tint: Tint::of(img, (x, to.1), half), most, w: 0. };
        reach(img, (x, to.1), &s)?;
        // Who points at something points at its middle, more or less: the sky between two trees is not meant.
        let fits = |b: &Block| b.r - b.l >= 0.008 * w && b.r - b.l <= 0.6 * w && b.l > 2. && b.r < w - 3. && b.rows > 1 && (b.mid() - to.0).abs() < 0.02 * w + 0.25 * b.w();
        let all: Vec<Block> = blocks(img, (x, to.1), &s, 0.3 * h).into_iter().filter(fits).collect();
        let b = all.iter().filter(|b| b.stands()).max_by(|a, b| a.w().total_cmp(&b.w())).or_else(|| all.iter().min_by(|a, b| a.w().total_cmp(&b.w())))?;
        Some((Stripe { w: b.w(), ..s }, b.mid()))
    };
    // Near by one thing has many shades: the widest meaning of its colour that still ends somewhere.
    [0.085, 0.06, 0.042].iter().find_map(|most| (0..=9).flat_map(|i| [i as f64, -(i as f64)]).find_map(|i| try_at(to.0 + i * w * 0.002, *most)))
}

/// How far something reaches to both sides of here, by its look, in pixels.
fn wide(img: &Rgb, (x, y): (f64, f64), look: &Look) -> f64 {
    let step = (img.w as f64 * 0.006).max(2.);
    let same = |x: f64| Look::of(img, around((x, y), (step, img.w as f64 * 0.018), img)).off(look) < 1.9;
    let reach = |way: f64| {
        let (mut n, mut misses) = (0, 0);
        for i in 1..60 {
            let at = x + way * i as f64 * step;
            if at < step || at > img.w as f64 - step { break; }
            if same(at) { (n, misses) = (i, 0) } else { misses += 1; if misses > 1 { break; } }
        }
        n as f64 * step
    };
    reach(-1.) + reach(1.) + step
}

/// What it walks to or works on.
struct Goal {
    /// How the view has to be turned for it to be in the middle, in points of the mouse, and how it
    /// was turned when that was last found out.
    at: (f64, f64),
    from: (f64, f64),
    /// How it looked last, and half the side of that piece in cells.
    patch: Vec<[f32; 3]>,
    r: isize,
    look: Look,
    /// Seen, or pointed at, last then.
    seen: Instant,
    score: f64,
    /// Somewhere else was pointed at, once.
    doubt: bool,
    /// Earlier pictures of it, for how fast it grows.
    past: VecDeque<(Instant, Vec<[f32; 3]>)>,
    contact: VecDeque<f64>,
    /// It stands out from what is around it, like a trunk: then its colour says where it is, and how
    /// broad it has become how near.
    stripe: Option<Stripe>,
}
/// Half the side of what is watched growing, in cells.
const WIDE: isize = 15;
impl Goal {
    fn new(img: &Rgb, (x, y): (f64, f64), at: (f64, f64), from: (f64, f64)) -> Self {
        let small = Small::of(img);
        let h = img.w as f64 * 0.012;
        let look = Look::of(img, around((x, y), (h, h), img));
        // Of something narrow only that: what is behind it moves differently.
        let r = ((wide(img, (x, y), &look) / small.by / 2.) as isize + 2).clamp(5, 11);
        let edge = (r + 1) as f64;
        let (i, j) = ((x / small.by).clamp(edge, small.w as f64 - edge - 1.), (y / small.by).clamp(edge, small.h as f64 - edge - 1.));
        Self { at, from, patch: small.square(i as isize, j as isize, r).unwrap_or_default(), r, look, seen: Instant::now(), score: 1., doubt: false, past: VecDeque::new(), contact: VecDeque::new(), stripe: None }
    }
    fn lost(&self) -> f64 { self.seen.elapsed().as_secs_f64() }
    /// Where it is in this picture, when it should be about at `at`: found again by how it looked.
    fn find(&mut self, img: &Rgb, at: (f64, f64), reach: (f64, f64)) -> Option<(f64, f64)> {
        let small = Small::of(img);
        let (i, j) = ((at.0 / small.by) as isize, (at.1 / small.by) as isize);
        let (across, down) = ((reach.0 / small.by) as isize + 1, (reach.1 / small.by) as isize + 1);
        let mut best = (0., i, j);
        for y in j - down..=j + down { for x in i - across..=i + across {
            let Some(s) = small.square(x, y, self.r) else { continue };
            // The nearer one of two that are alike.
            let v = alike(&self.patch, &s) - 0.004 * ((x - i) as f64).hypot((y - j) as f64);
            if v > best.0 { best = (v, x, y); }
        } }
        self.score = best.0;
        if best.0 < 0.55 { self.past.clear(); return None; }
        let found = ((best.1 as f64 + 0.5) * small.by, (best.2 as f64 + 0.5) * small.by);
        // What it looks like now, and a little of how it looked: a flicker is not remembered.
        if let Some(s) = small.square(best.1, best.2, self.r) { for (p, q) in self.patch.iter_mut().zip(s) { for c in 0..3 { p[c] += (q[c] - p[c]) * 0.35; } } }
        self.seen = Instant::now();
        self.grows(&small, best.1, best.2);
        Some(found)
    }
    /// What comes nearer grows: seconds until it is reached, going on like this.
    fn grows(&mut self, small: &Small, i: isize, j: isize) {
        let Some(now) = small.square(i, j, WIDE) else { self.past.clear(); return };
        while self.past.len() > 1 && self.past[1].0.elapsed().as_secs_f64() > 0.3 { self.past.pop_front(); }
        if let Some((then, old)) = self.past.front().filter(|p| p.0.elapsed().as_secs_f64() > 0.22) {
            let secs = then.elapsed().as_secs_f64();
            // The inner part of the old piece, made larger, against what is there now.
            let score = |s: f64| {
                let r = (WIDE as f64 / s) as isize;
                let n = 2 * WIDE + 1;
                let mut a = vec![]; let mut b = vec![];
                for v in -r..=r { for u in -r..=r {
                    a.push(old[((v + WIDE) * n + u + WIDE) as usize]);
                    b.push(small.at(i as f64 + u as f64 * s, j as f64 + v as f64 * s));
                } }
                alike(&a, &b)
            };
            let best = (0..=14).map(|k| 1. + k as f64 * 0.06).map(|s| (score(s), s)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0., 1.));
            // Only what is clearly larger and else the same tells anything.
            let away = if best.0 > 0.7 && best.1 > 1.05 && best.0 - score(1.) > 0.04 { Some(secs / (best.1 - 1.)) } else if best.0 > 0.75 { Some(99.) } else { None };
            if let Some(a) = away { self.contact.push_back(a); if self.contact.len() > 5 { self.contact.pop_front(); } }
        }
        self.past.push_back((Instant::now(), now));
        if self.past.len() > 14 { self.past.pop_front(); }
    }
    fn secs_away(&self) -> Option<f64> {
        if self.contact.len() < 5 { return None; }
        let mut all: Vec<f64> = self.contact.iter().copied().collect();
        all.sort_by(f64::total_cmp);
        Some(all[2])
    }
}

/// How a walk ended.
#[derive(Clone, Copy, PartialEq, Debug)]
enum End { There, Blocked, Time, Lost, Other }

/// Only in tests: what it saw at this moment, as a picture.
fn snap(_name: &str, _img: &Rgb) {
    #[cfg(test)]
    if let Ok(dir) = std::env::var("GUIDE_SHOTS") {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Ok(s) = _img.clone().shot([0., 0., _img.w as f64, _img.h as f64], true) { let _ = std::fs::write(format!("{dir}/{n:02}-{_name}.jpg"), s.jpeg); }
    }
}

impl Wired<'_> {
    fn size(&self) -> (f64, f64) { (self.scene.now.w as f64, self.scene.now.h as f64) }
    /// Points of the mouse for one pixel in the middle of the picture, and how far from the eye the
    /// picture would have to lie: most games show about seventy degrees from top to bottom.
    fn lens(&self) -> (f64, f64) { (self.body.scale() * self.body.gain, 0.72 * self.size().1) }
    /// How the view has to be turned to have this place in the middle, when it was turned like that.
    fn lies(&self, (x, y): (f64, f64), view: (f64, f64)) -> (f64, f64) {
        let ((k, f), (w, h)) = (self.lens(), self.size());
        let turn = |v: f64| k * f * (v / f).atan();
        (view.0 + turn(x - w / 2.), view.1 + turn(y - h / 2.))
    }
    /// Where that is in the picture when the view is turned like this.
    fn place(&self, at: (f64, f64), view: (f64, f64)) -> (f64, f64) {
        let ((k, f), (w, h)) = (self.lens(), self.size());
        let off = |v: f64| f * (v / (k * f)).clamp(-1.3, 1.3).tan();
        (w / 2. + off(at.0 - view.0), h / 2. + off(at.1 - view.1))
    }
    /// What was pointed at in a picture; in the one of now when none is given.
    fn goal(&self, to: (f64, f64), seen: Option<Seen>, mines: bool) -> Goal {
        let (picture, view) = seen.map_or_else(|| (self.scene.now.clone(), self.body.view()), |s| (s.picture, s.view));
        let img = clear(&picture);
        let out = stands_out(&img, to, mines);
        let to = out.map_or(to, |(_, x)| (x, to.1));
        let mut goal = Goal::new(&img, to, self.lies(to, view), view);
        goal.stripe = out.map(|o| o.0);
        note!("goal: {:?} at {:.0},{:.0}", goal.stripe, to.0, to.1);
        goal
    }
    /// Where the stripe is by now, near where it should be, and how broad.
    fn track(&self, img: &Rgb, s: &Stripe, (x, y): (f64, f64), wide: f64, flies: bool) -> Option<(f64, f64, f64)> {
        let (w, h) = self.size();
        let step = (s.w * 0.3).clamp(0.004 * w, 0.02 * w);
        let mut best: Option<(f64, (f64, f64, f64))> = None;
        for i in (0..=(wide / step).ceil() as i32).flat_map(|i| [i, -i]) {
            for b in blocks(img, (x + i as f64 * step, y), s, if flies { 0.3 } else { 0.18 } * h) {
                let ratio = b.w() / s.w;
                if !(0.5..2.).contains(&ratio) { continue; }
                // All of the picture is it: then it is where it was.
                let mid = if b.l <= 2. || b.r >= w - 3. { x.clamp(b.l, b.r) } else { b.mid() };
                let at = y.clamp(b.top, b.bottom);
                let cost = (mid - x).abs() / w + 0.3 * (at - y).abs() / h + 0.06 * ratio.ln().abs() + if b.stands() || ratio < 1.3 { 0. } else { 0.05 };
                if best.is_none_or(|b| cost < b.0) { best = Some((cost, (mid, at, b.w()))); }
            }
            // Nothing further away can be nearer.
            if best.is_some_and(|b| b.0 < 0.02 + (i.abs() + 1) as f64 * step / w * 0.5) { break; }
        }
        best.map(|b| b.1)
    }
    /// Look for it in the picture of now, and correct where it is.
    fn follow(&mut self, goal: &mut Goal, flies: bool) {
        let img = clear(&self.scene.now);
        let (view, (w, h)) = (self.body.view(), self.size());
        let should = self.place(goal.at, view);
        if should.0 < 0. || should.0 > w || should.1 < -0.1 * h || should.1 > 1.1 * h { goal.past.clear(); return; }
        // How far the picture may lag behind the hand.
        let lag = { let p = self.place(goal.at, self.body.turned); ((p.0 - should.0).abs(), (p.1 - should.1).abs()) };
        if let Some(s) = goal.stripe {
            let wide = 0.02 * w + lag.0 * 0.6 + goal.lost().min(1.) * 0.08 * w;
            let Some((x, y, broad)) = self.track(&img, &s, should, wide, flies) else { goal.score = 0.; return };
            let at = self.lies((x, y), view);
            goal.at.0 += (at.0 - goal.at.0) * 0.6;
            // Up and down only as far as it takes to have it before one's eyes.
            if !flies && (y - should.1).abs() > 1. { goal.at.1 += (at.1 - goal.at.1) * 0.3; }
            goal.stripe = Some(Stripe { w: s.w + (broad - s.w) * 0.5, ..s });
            (goal.seen, goal.score, goal.from) = (Instant::now(), 1., view);
            return;
        }
        let reach = (0.013 * w + lag.0 * 0.6, 0.013 * w + lag.1 * 0.6 + if flies { 0.05 * h } else { 0. });
        if let Some(found) = goal.find(&img, should, reach) {
            // In a jump all goes up and down, and that is no reason to look elsewhere.
            let found = (found.0, if flies { should.1 } else { found.1 });
            let (at, k) = (self.lies(found, view), 0.6);
            goal.at = (goal.at.0 + (at.0 - goal.at.0) * k, goal.at.1 + (at.1 - goal.at.1) * k);
            goal.from = view;
        }
    }
    /// Turn until it is in the middle: first as far as that should be, then what is left.
    fn face(&mut self, goal: &mut Goal) -> Result<()> {
        for round in 0..6 {
            let (w, h) = self.size();
            let at = self.place(goal.at, self.body.turned);
            let off = (at.0 - w / 2., at.1 - h / 2.);
            if off.0.hypot(off.1) < 0.006 * w { break; }
            // What leaves the picture cannot be compared any more.
            let far = (off.0.abs() / (0.4 * w)).max(off.1.abs() / (0.4 * h)).max(1.);
            let go = (off.0 / far, off.1 / far);
            let (before, turned) = (self.scene.now.clone(), self.body.turned);
            self.body.turn(go.0, go.1)?;
            self.rest(0.075)?;
            if go.0.hypot(go.1) < 0.14 * w { self.learn(&before, turned, goal); }
            self.follow(goal, false);
            note!("face {round}: off {off:?} score {:.2} lost {:.2} gain {:.2}", goal.score, goal.lost(), self.body.gain);
        }
        Ok(())
    }
    /// How far the mouse has to go for a turn differs from game to game: seen from how far it went.
    fn learn(&mut self, before: &Rgb, turned: (f64, f64), goal: &mut Goal) {
        let (w, h) = self.size();
        let area = [w * 0.12, h * 0.12, w * 0.76, h * 0.62].map(|v| v as usize);
        let Some(s) = eyes::shift(before, &self.scene.now, area).filter(|s| s.sure > 0.05) else { return };
        let k = self.lens().0;
        let (did, wanted) = (s.dx.hypot(s.dy), ((self.body.turned.0 - turned.0) / k).hypot((self.body.turned.1 - turned.1) / k));
        if wanted < 12. { return; }
        let by = if did > 2. { (wanted / did).clamp(0.33, 3.) } else { 2. };
        if (by - 1.).abs() < 0.06 { return; }
        self.body.gain = (self.body.gain * by).clamp(0.05, 20.);
        goal.at = (goal.from.0 + (goal.at.0 - goal.from.0) * by, goal.from.1 + (goal.at.1 - goal.from.1) * by);
    }

    /// What was asked for on the way. The same command again says where it is now; any other ends this.
    /// In a jump, and right after one, only to the left and right: what is seen then is higher or lower.
    fn asked(&mut self, goal: &mut Goal, mines: bool, many: &mut usize, jumps: bool) -> bool {
        if self.shared.cut.swap(false, SeqCst) { return true; }
        let mut slot = self.shared.point.lock().unwrap_or_else(|e| e.into_inner());
        let Some((act, seen)) = slot.take() else { return false };
        let to = match act {
            Act::Go(x, y, _) if !mines => (x, y),
            Act::Mine(x, y, n) if mines => { *many = (*many).min(n.max(1)); (x, y) }
            _ => { *slot = Some((act, seen)); return true; }
        };
        drop(slot);
        let mut new = self.goal(to, seen, mines);
        if jumps && goal.lost() < 1.5 { new.at.1 = goal.at.1; }
        let (w, k) = (self.size().0, self.lens().0);
        let apart = ((new.at.0 - goal.at.0).hypot(new.at.1 - goal.at.1)) / k;
        note!("asked: {apart:.0} pixels apart, score {:.2} lost {:.2}", goal.score, goal.lost());
        let sees = goal.lost() < 0.3;
        // The same as it goes to already? What was pointed at is a moment old, so its own eyes know better.
        let same = match (new.stripe, goal.stripe) {
            (Some(n), Some(g)) => apart < (0.03 * w).max(0.35 * n.w.min(g.w)) && (0.35..2.5).contains(&(n.w / g.w)),
            (None, Some(_)) => apart < 0.06 * w,
            (Some(_), None) => false,
            (None, None) => apart < 0.035 * w,
        };
        if sees && same { goal.doubt = false; return false; }
        // Another one of the same? Only when it says so again.
        if sees && apart > 0.22 * w && !goal.doubt { goal.doubt = true; return false; }
        let (past, contact) = if apart < 0.02 * w { (std::mem::take(&mut goal.past), std::mem::take(&mut goal.contact)) } else { Default::default() };
        *goal = Goal { past, contact, ..new };
        false
    }

    /// How much of the picture has changed since then, apart from what turning the view did. None: it
    /// was turned too far to tell.
    fn flow(&self, then: &(Instant, Rgb, (f64, f64)), now: &Rgb) -> Option<f64> {
        let ((w, h), k, view) = (self.size(), self.lens().0, self.body.view());
        let (dx, dy) = ((view.0 - then.2.0) / k, (view.1 - then.2.1) / k);
        if dx.hypot(dy) > 0.02 * w || (then.1.w, then.1.h) != (now.w, now.h) { return None; }
        let (dx, dy) = (dx.round() as isize, dy.round() as isize);
        let (mut n, mut other) = (0, 0);
        // Above that there may be clouds, and below it the hands.
        for y in ((h * 0.22) as isize..(h * 0.72) as isize).step_by(5) { for x in ((w * 0.08) as isize..(w * 0.92) as isize).step_by(5) {
            let a = eyes::pixel(&then.1, (x + dx) as usize, (y + dy) as usize);
            let b = eyes::pixel(now, x as usize, y as usize);
            n += 1;
            if (luma(a) - luma(b)).abs() > 16. { other += 1; }
        } }
        Some(other as f64 / n.max(1) as f64)
    }

    /// Walk to the goal: `mines` when it is to be broken there.
    /// `far`: how broad it was where hitting it did nothing.
    fn walk(&mut self, goal: &mut Goal, most: f64, mines: bool, far: f64, many: &mut usize) -> Result<(End, f64)> {
        let end = self.on_the_way(goal, most, mines, far, many);
        self.shared.with(|r| r.walks = None);
        for k in ["w", "a", "d", "space", "mouse"] { self.body.release(Some(k))?; }
        note!("walked: {end:?}");
        end
    }
    fn on_the_way(&mut self, goal: &mut Goal, most: f64, mines: bool, far: f64, many: &mut usize) -> Result<(End, f64)> {
        let begun = Instant::now();
        let mut past: VecDeque<(Instant, Rgb, (f64, f64))> = VecDeque::new();
        let (mut leap, mut near, mut stands, mut tries, mut usual, mut went) = (None::<Instant>, 0, 0, 0usize, 0f64, 0f64);
        // Something else than straight on: since when, for how long, and the key for it.
        let mut aside: Option<(Instant, f64, &str)> = None;
        let mut calm = Instant::now();
        // What helps when something is in the way, one after the other: over it, through it, round it.
        let ways: &[(&str, f64)] = if mines { &[("space", 0.), ("mouse", 0.9), ("space", 0.), ("mouse", 0.9), ("d", 0.5), ("space", 0.), ("a", 1.), ("space", 0.), ("d", 1.6)] }
            else { &[("space", 0.), ("space", 0.), ("d", 0.5), ("space", 0.), ("a", 1.), ("space", 0.), ("d", 1.6), ("space", 0.), ("a", 2.2)] };
        self.body.press("w", None)?;
        loop {
            self.rest(0.02)?;
            let t = begun.elapsed().as_secs_f64();
            let since = |l: Option<Instant>| l.map_or(9., |l| l.elapsed().as_secs_f64());
            if self.asked(goal, mines, many, since(leap) < 1.1) { return Ok((End::Other, t)); }
            let flies = since(leap) < 0.5;
            self.follow(goal, flies);
            // While it finds a way past something, what is to be seen is only that.
            let busy = aside.is_some() || tries > 0 && since(leap) < 0.7;
            self.shared.with(|r| r.walks = Some((if busy { 0. } else { t }, goal.score > 0.7 && goal.lost() < 0.2)));
            if t > most { return Ok((End::Time, t)); }
            if goal.lost() > 3.2 { return Ok((End::Lost, t)); }
            let (w, h) = self.size();
            let at = self.place(goal.at, self.body.turned);
            let off = (at.0 - w / 2., at.1 - h / 2.);
            // Small enough not to matter: a hand does not tremble all the time.
            let dx = if off.0.abs() > 0.012 * w { (off.0 * 0.6).clamp(-0.12 * w, 0.12 * w) } else { 0. };
            let cuts = aside.is_some_and(|a| a.2 == "mouse");
            let dy = if flies || cuts || off.1.abs() < 0.03 * h { 0. } else { (off.1 * 0.3).clamp(-0.05 * h, 0.05 * h) };
            if dx != 0. || dy != 0. { self.body.turn(dx, dy)?; }
            // How near it is: by how broad it is, or by how fast it grows.
            let now = clear(&self.scene.now);
            let (mut broad, mut away) = (0., None);
            if let Some(s) = goal.stripe { if goal.lost() < 0.3 { broad = s.w / w; } } else {
                away = goal.secs_away();
                if off.0.abs() < 0.03 * w && goal.lost() < 0.1 { broad = wide(&now, (w / 2. + off.0, (h / 2. + off.1).clamp(0., h - 1.)), &goal.look) / w; }
            }
            let there = if goal.stripe.is_some() { broad > if mines { 0.5_f64.max(far * 1.2) } else { 0.24 } } else { !flies && away.is_some_and(|a| a < if mines { 0.3 } else { 0.42 }) || broad > 0.2 && away.is_some_and(|a| a < 1.) };
            near = if there { near + 1 } else { 0 };
            if near > 2 { return Ok((End::There, t)); }
            // Does it get on?
            past.push_back((Instant::now(), now, self.body.view()));
            while past.len() > 2 && past[1].0.elapsed().as_secs_f64() > 0.11 { past.pop_front(); }
            let old = past[0].0.elapsed().as_secs_f64() > 0.09;
            let flow = past.back().and_then(|b| self.flow(&past[0], &b.1)).filter(|_| old);
            note!("walk {t:.2} off {:.0},{:.0} score {:.2} lost {:.2} away {:.2} broad {broad:.2} flow {:.3} usual {usual:.3} leap {:.2} aside {:?} stands {stands} tries {tries}", off.0, off.1, goal.score, goal.lost(), away.unwrap_or(-1.), flow.unwrap_or(-1.), since(leap), aside.map(|a| a.2));
            if let Some((from, secs, key)) = aside {
                // Through it: as soon as it goes on, that is enough.
                if from.elapsed().as_secs_f64() < secs { continue; }
                self.body.release(Some(key))?;
                (aside, calm) = (None, Instant::now());
                past.clear();
                continue;
            }
            if t < 0.25 || since(leap) < 0.55 || calm.elapsed().as_secs_f64() < 0.12 { stands = 0; continue; }
            let Some(flow) = flow else { stands = 0; continue };
            usual = f64::max(usual * 0.997, flow);
            if flow > MOVES.max(0.33 * usual) {
                stands = 0;
                went += 0.025;
                if calm.elapsed().as_secs_f64() > 1.5 && since(leap) > 1.5 { tries = 0; }
                continue;
            }
            stands += 1;
            if stands < 3 { continue; }
            stands = 0;
            // It is the thing itself that stops it.
            if broad > 0.14 && (broad > far * 1.2 || went > 0.6) && off.0.abs() < 0.5 * broad * w { return Ok((End::There, t)); }
            let Some((key, secs)) = ways.get(tries) else { return Ok((End::Blocked, t)) };
            tries += 1;
            if *key == "space" {
                self.body.press("space", Some(0.3))?;
                leap = Some(Instant::now());
            } else {
                // What is in the way is straight ahead, not where the goal is.
                if *key == "mouse" { let k = self.lens().0; self.body.turn(0., -self.body.turned.1 / k)?; }
                self.body.press(key, None)?;
                aside = Some((Instant::now(), *secs, key));
            }
        }
    }

    /// Hold the button until what is in the middle is gone. None: nothing happened to it for so long.
    fn hit(&mut self, patience: f64) -> Result<Option<bool>> {
        let (w, _) = self.size();
        let part = |img: &Rgb, x: f64, y: f64| cut(img, around((img.w as f64 / 2., img.h as f64 / 2.), (w * x, w * y), img));
        let first = clear(&self.scene.now);
        let base = part(&first, 0.06, 0.06);
        snap("hit", &self.scene.now);
        let (mut last, mut around) = (base.clone(), part(&first, 0.26, 0.2));
        let (begun, mut gone, mut went, mut news) = (Instant::now(), 0, false, 0f64);
        // How much its own points differ among each other.
        let rough = { let all: Vec<f64> = base.px.chunks_exact(3).map(|p| luma([p[0], p[1], p[2]])).collect(); let n = all.len().max(1) as f64; let m = all.iter().sum::<f64>() / n; (all.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / n).sqrt() };
        self.body.press("mouse", None)?;
        loop {
            self.rest(0.02)?;
            let t = begun.elapsed().as_secs_f64();
            let img = clear(&self.scene.now);
            let (now, all) = (part(&img, 0.06, 0.06), part(&img, 0.26, 0.2));
            let alike = compare(&base, &now).0;
            // Cracks come little by little, anywhere on it; what is behind it comes all at once.
            let step = other(&last, &now, 3. + 0.35 * rough);
            if step > 0.5 { went = true; }
            if cracked(&around, &all) > 0.0015 { news = t; }
            (last, around) = (now, all);
            note!("hit {t:.2} alike {alike:.2} step {step:.2} gone {gone} news {news:.2}");
            gone = if went && alike < 0.6 { gone + 1 } else { 0 };
            let end = if gone >= 3 { Some(true) } else if t > HARD { Some(false) } else if t - news > patience { None } else { continue };
            self.body.release(Some("mouse"))?;
            snap("done", &self.scene.now);
            return Ok(end);
        }
    }

    /// What is in the middle now: a piece that fits a thing of which one side is so long.
    fn middle(&self, side: f64) -> Look {
        let (img, (w, h)) = (clear(&self.scene.now), self.size());
        let half = (0.1 * side).max(0.012 * w);
        Look::of(&img, around((w / 2., h / 2.), (half, half), &img))
    }

    /// Whether what is in the middle now is what was pointed at.
    fn wanted(&self, goal: &Goal) -> bool {
        let m = self.middle(goal.stripe.map_or(0., |s| s.w.min(0.45 * self.size().1)));
        goal.stripe.map_or_else(|| m.off(&goal.look) < 1.5 || m.stuff(&goal.look), |s| s.is(&Tint { r: m.r, g: m.g, luma: m.luma }))
    }
    /// The cross on the thing itself: the place nearest to the middle where all around has its colour.
    fn settle(&mut self, goal: &Goal) -> Result<()> {
        let Some(s) = goal.stripe else { return Ok(()) };
        if self.wanted(goal) { return Ok(()); }
        let (img, (w, h)) = (clear(&self.scene.now), self.size());
        let half = 0.012 * w;
        let is = |x: f64, y: f64| [(0., 0.), (-half, -half), (half, -half), (-half, half), (half, half)].iter().filter(|(a, b)| s.is(&Tint::of(&img, (x + a, y + b), (3., 3.)))).count() > 3;
        let mut best: Option<(f64, f64, f64)> = None;
        for j in -14..=10 { for i in -14..=14 {
            let (x, y) = (i as f64 * 0.025 * w, j as f64 * 0.03 * h);
            if best.is_none_or(|b| x.hypot(y) < b.0) && is(w / 2. + x, h / 2. + y) { best = Some((x.hypot(y), x, y)); }
        } }
        note!("settle: {best:?}");
        if let Some((_, x, y)) = best { self.body.turn(x, y)?; self.rest(0.08)?; }
        Ok(())
    }

    /// Where the same begins above the middle of the picture, or below it: a place well on it.
    fn piece(&self, old: &Goal, up: bool, side: f64) -> Option<f64> {
        let (img, (w, h)) = (clear(&self.scene.now), self.size());
        let is = |y: f64| {
            let half = (0.1 * side).max(0.012 * w);
            let look = || Look::of(&img, around((w / 2., y), (half, half), &img));
            // Seen from below it has another pattern, but there is no ground up there to take it for.
            if up { old.stripe.map_or_else(|| look().stuff(&old.look), |s| s.is(&Tint::of(&img, (w / 2., y), (w * 0.008, 3.)))) } else { look().off(&old.look) < 1.3 }
        };
        let (way, end) = if up { (-4., 0.03 * h) } else { (4., 0.84 * h) };
        let (mut y, mut first) = (h / 2. + 2. * way, None);
        while (end - y) * way > 0. {
            match (is(y), first) {
                (true, None) => first = Some(y),
                (true, Some(f)) if (y - f).abs() >= (0.35 * side).min(0.2 * h) => return Some(y),
                (false, Some(f)) if (y - f).abs() > 0.035 * h => return Some((f + y) / 2.),
                (false, _) => first = None,
                _ => {}
            }
            y += way;
        }
        first.filter(|f| (f - end).abs() > 0.035 * h).map(|f| (f + end) / 2.)
    }
    /// The next piece of the same: above the one that is gone, or below it. `side` is how long a side
    /// of it was in the picture.
    fn next(&mut self, old: &Goal, side: f64) -> Result<Option<Goal>> {
        let (w, h) = self.size();
        for up in [true, false] {
            let mut by = 0.;
            for more in [true, true, false] {
                if let Some(y) = self.piece(old, up, side) {
                    note!("next: {} at {y:.0}", if up { "above" } else { "below" });
                    self.body.turn(0., y - h / 2.)?;
                    self.rest(0.08)?;
                    return Ok(Some(Goal { look: old.look, stripe: old.stripe, ..Goal::new(&clear(&self.scene.now), (w / 2., h / 2.), self.body.turned, self.body.view()) }));
                }
                if !more { break; }
                let step = if up { -0.36 * h } else { 0.3 * h };
                self.body.turn(0., step)?;
                self.rest(0.08)?;
                by += step;
            }
            // Back to where it was.
            self.body.turn(0., -by)?;
            self.rest(0.08)?;
        }
        note!("next: none");
        Ok(None)
    }

    /// `go x y`: walk to what is there.
    pub fn go_to(&mut self, to: (f64, f64), seen: Option<Seen>, most: f64) -> Result<String> {
        let mut goal = self.goal(to, seen, false);
        self.face(&mut goal)?;
        let (end, secs) = self.walk(&mut goal, most, false, 0., &mut 1)?;
        Ok(match end {
            End::There => format!("go: right in front of it now, after {secs:.1} s"),
            End::Time => format!("go: walked {secs:.1} s, it is still ahead{}", goal.secs_away().filter(|a| *a < 60.).map_or(String::new(), |a| format!(", about {a:.0} s away"))),
            End::Blocked => format!("go: something is in the way after {secs:.1} s, and neither jumping nor going round it helped"),
            End::Lost => format!("go: lost sight of it after {secs:.1} s"),
            End::Other => format!("go: walked {secs:.1} s"),
        })
    }

    /// `mine x y n`: break what is there, and then more of the same above and below it.
    pub fn mine(&mut self, to: (f64, f64), seen: Option<Seen>, many: usize) -> Result<String> {
        let says = self.mined(to, seen, many)?;
        self.level()?;
        Ok(says)
    }
    /// Look straight ahead again, as at the beginning: a picture of one's own feet helps nobody.
    fn level(&mut self) -> Result<()> {
        let up = -self.body.turned.1 / self.lens().0;
        if up.abs() > 0.05 * self.size().1 { self.body.turn(0., up)?; self.rest(0.08)?; }
        Ok(())
    }
    fn mined(&mut self, to: (f64, f64), seen: Option<Seen>, many: usize) -> Result<String> {
        let mut goal = self.goal(to, seen, true);
        let (mut many, mut broken, mut other, mut tries, mut at_it, mut far) = (many, 0, 0, 0, false, 0f64);
        let says = |n: usize, many: usize, why: &str| format!("mine: {n} of {many} {} gone{}{why}", if n == 1 { "is" } else { "are" }, if why.is_empty() { "" } else { "; " });
        let begun = Instant::now();
        loop {
            if !at_it { self.face(&mut goal)?; }
            let (w, h) = self.size();
            let side = goal.stripe.map_or_else(|| wide(&clear(&self.scene.now), (w / 2., h / 2.), &goal.look), |s| s.w).min(0.45 * h);
            // Far away it is narrow: no use in trying from there.
            if tries > 0 || at_it || side > 0.11 * w {
                self.settle(&goal)?;
                let wanted = self.wanted(&goal);
                // Near by it looks different from what it was like far away.
                if wanted && !at_it { goal.look = self.middle(side); }
                note!("mine: {:?} wanted {wanted} side {side:.0}", self.middle(side));
                match self.hit(if wanted && side > 0.2 * w { SLOW } else if tries > 0 || at_it || side > 0.2 * w { 1.1 } else { 0.5 })? {
                    Some(true) => {
                        (tries, at_it) = (0, true);
                        if wanted { broken += 1; } else { other += 1; }
                        if broken >= many { return self.gather(says(broken, many, "")); }
                        if other > 8 { return Ok(says(broken, many, "too much else is in the way")); }
                        // Leaves in front of it, for example: on to what is behind.
                        if !wanted { continue; }
                        match self.next(&goal, side)? { Some(g) => goal = g, None => return self.gather(says(broken, many, "point at the next one")) }
                        continue;
                    }
                    Some(false) => return Ok(says(broken, many, &format!("what is in the middle is still there after {HARD:.0} s of hitting it"))),
                    None => (at_it, far) = (false, far.max(side / w)),
                }
            }
            if tries >= 4 { return Ok(says(broken, many, "hitting does nothing there: it is out of reach, or something is before it. Point at it again")); }
            if begun.elapsed().as_secs_f64() > 40. { return Ok(says(broken, many, "that took too long. Point at it again")); }
            tries += 1;
            // What is said on the way is how many are still to be got.
            let mut left = many - broken;
            let (end, secs) = self.walk(&mut goal, 15., true, far, &mut left)?;
            many = broken + left;
            match end {
                End::There => {}
                End::Blocked => return Ok(says(broken, many, &format!("something is in the way to it after {secs:.1} s"))),
                End::Time | End::Lost => return Ok(says(broken, many, &format!("lost sight of it after {secs:.1} s. Point at it again"))),
                End::Other => return Ok(says(broken, many, "")),
            }
            self.rest(0.08)?;
        }
    }
    /// What was broken lies on the ground there: a step further, and it is picked up.
    fn gather(&mut self, says: String) -> Result<String> {
        self.body.press("w", Some(0.4))?;
        self.rest(0.4)?;
        Ok(says)
    }

    /// `use x y`: turn to what is there and press the right button on it.
    pub fn use_at(&mut self, to: (f64, f64), seen: Option<Seen>) -> Result<String> {
        let mut goal = self.goal(to, seen, false);
        self.face(&mut goal)?;
        let (w, h) = self.size();
        let part = |img: &Rgb| cut(img, around((w / 2., h * 0.48), (w * 0.2, h * 0.28), img));
        // Nothing fits where one stands oneself: then a step back, a little further off, a little nearer.
        for (n, (back, up)) in [(0., 0.), (0.35, 0.), (0., 0.1), (0., -0.24)].into_iter().enumerate() {
            if self.shared.cut.load(SeqCst) { return Ok("use: stopped".into()); }
            if back > 0. { self.body.press("s", Some(back))?; self.rest(back + 0.12)?; }
            if up != 0. { self.body.turn(0., -up * h)?; self.rest(0.12)?; }
            let before = part(&clear(&self.scene.now));
            self.body.click(None, true)?;
            self.rest(0.25)?;
            let after = part(&clear(&self.scene.now));
            let changed = eyes::changed(&before, &after, [0, 0, usize::MAX, usize::MAX]);
            note!("use {n}: changed {changed:.3}");
            if changed > 0.02 { self.level()?; return Ok("use: something changed there".into()); }
        }
        self.level()?;
        Ok("use: nothing changed there in four tries: the chosen slot is empty (tap the number of the one that has the block first), or it is too far away".into())
    }
}

/// The part of the points that are not what they were, by more than so much light.
fn other(a: &Rgb, b: &Rgb, by: f64) -> f64 {
    if (a.w, a.h) != (b.w, b.h) { return 0.; }
    let (mut n, mut other) = (0, 0);
    for (p, q) in a.px.chunks_exact(3).zip(b.px.chunks_exact(3)).step_by(3) {
        n += 1;
        if (luma([p[0], p[1], p[2]]) - luma([q[0], q[1], q[2]])).abs() > by { other += 1; }
    }
    other as f64 / n.max(1) as f64
}
/// How much of it shows something new, by how bright it is there: a crack makes wood darker by a part of
/// what it is, and on dark wood in the shade that is a few steps of 256.
fn cracked(a: &Rgb, b: &Rgb) -> f64 {
    if (a.w, a.h) != (b.w, b.h) { return 0.; }
    let (mut n, mut other) = (0, 0);
    for (p, q) in a.px.chunks_exact(3).zip(b.px.chunks_exact(3)).step_by(3) {
        n += 1;
        let (p, q) = (luma([p[0], p[1], p[2]]), luma([q[0], q[1], q[2]]));
        if (p - q).abs() > (0.18 * p.max(q)).clamp(4., 12.) { other += 1; }
    }
    other as f64 / n.max(1) as f64
}
#[test]
fn cracks_show_on_dark_wood() {
    let wood = |by: f64| Rgb { w: 60, h: 40, px: (0..2400).flat_map(|i| { let v = 24. + (i % 5) as f64 * 3.; [if i % 9 == 0 { (v * by) as u8 } else { v as u8 }; 3] }).collect() };
    assert!(cracked(&wood(1.), &wood(0.7)) > 0.02 && other(&wood(1.), &wood(0.7), 12.) == 0. && cracked(&wood(1.), &wood(0.95)) == 0.);
}
/// How much the pattern is the same, -1 to 1, and how far the pixels are apart.
fn compare(a: &Rgb, b: &Rgb) -> (f64, f64) {
    if (a.w, a.h) != (b.w, b.h) || a.w * a.h == 0 { return (-1., 255.); }
    let (mut s, mut t, mut ss, mut tt, mut st, mut off, mut n) = (0., 0., 0., 0., 0., 0., 0.);
    for (p, q) in a.px.chunks_exact(3).zip(b.px.chunks_exact(3)) {
        let (p, q) = (luma([p[0], p[1], p[2]]), luma([q[0], q[1], q[2]]));
        (s, t, ss, tt, st, off, n) = (s + p, t + q, ss + p * p, tt + q * q, st + p * q, off + (p - q).abs(), n + 1.);
    }
    let d = (n * ss - s * s) * (n * tt - t * t);
    (if d > 0. { (n * st - s * t) / f64::sqrt(d) } else { 0. }, off / n)
}
