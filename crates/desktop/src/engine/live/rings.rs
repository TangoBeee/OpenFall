//! Rings that close on a target: the moment they meet it is the moment to press. A sense of its own, because no
//! program that looks thirty times a second and then presses comes in time: this one knows beforehand when it is.
//! Circles are found by what moves, whatever stands behind them, and nothing of any game is known here.
use super::eyes::Area;
use crate::capture::shot::Rgb;
use std::f64::consts::TAU;

/// The smallest and the largest ring that is looked for, in pixels of the picture.
const LEAST: f64 = 14.;
const MOST: f64 = 235.;
/// More moving edges than this are another scene, not rings.
const MANY: usize = 60_000;

/// A place where it gets lighter or darker, and has just changed: where, and in which direction.
#[derive(Clone, Copy)]
struct Edge { x: f32, y: f32, dx: f32, dy: f32 }

/// One ring, as it was seen from picture to picture.
#[derive(Clone, Debug)]
pub struct Ring {
    pub x: f64, pub y: f64,
    /// When, and how large it was.
    seen: Vec<(f64, f64)>,
    /// The size of what it closes on, each time that showed.
    target: Vec<f64>,
    /// How much of a target of the usual size stands there: the sum of all shares, and of how many looks.
    there: (f64, usize),
    pub last: f64,
    pub done: bool,
    /// How fast rings close here, once that is known: one that is seen late needs no time to show it.
    pace: Option<f64>,
}
impl Ring {
    /// How large it is at this time, and how fast that changes. None: too little was seen, or it does not close.
    fn fit(&self) -> Option<(f64, f64)> {
        let s = &self.seen[self.seen.len().saturating_sub(24)..];
        if s.len() < 5 || s[s.len() - 1].0 - s[0].0 < 0.07 { return None; }
        let t0 = s[s.len() - 1].0;
        let line = |s: &[(f64, f64)]| {
            let n = s.len() as f64;
            let (mt, mr) = (s.iter().map(|p| p.0 - t0).sum::<f64>() / n, s.iter().map(|p| p.1).sum::<f64>() / n);
            let (a, b) = s.iter().fold((0., 0.), |(a, b), p| (a + (p.0 - t0 - mt) * (p.1 - mr), b + (p.0 - t0 - mt).powi(2)));
            (b > 1e-6).then(|| (mr - a / b * mt, a / b))
        };
        let (at, v) = line(s)?;
        // Once more without what lies far off it.
        let near: Vec<_> = s.iter().copied().filter(|p| (at + v * (p.0 - t0) - p.1).abs() < 4.).collect();
        if near.len() * 3 < s.len() * 2 || near.len() < 4 { return None; }
        let (at, v) = line(&near)?;
        (v < -15. && near[0].1 - near[near.len() - 1].1 > 5.).then_some((at, v))
    }
    /// The same, or from two looks when the others have shown how fast they are.
    fn course(&self) -> Option<(f64, f64)> {
        let s = &self.seen;
        self.fit().or_else(|| self.pace.filter(|_| (2..8).contains(&s.len()) && s[s.len() - 1].1 < s[0].1 - 0.5).map(|v| {
            let t0 = s[s.len() - 1].0;
            (s.iter().map(|p| p.1 + v * (t0 - p.0)).sum::<f64>() / s.len() as f64, v)
        }))
    }
    fn size(&self, t: f64) -> f64 {
        let l = self.seen[self.seen.len() - 1];
        self.fit().map_or(l.1, |(at, v)| at + v * (t - l.0))
    }
    /// When it meets what it closes on.
    pub fn due(&self, usual: Option<f64>) -> Option<f64> {
        // Beside its middle a ring looks like another one, but no target stands there.
        if usual.is_some() && (self.there.1 < if self.pace.is_some() { 1 } else { 2 } || self.there.0 / (self.there.1 as f64) < 0.5) { return None; }
        let (at, v) = self.course()?;
        // Not known yet how large targets are here: this one's own, when it is plain.
        let to = usual.or_else(|| median(&self.target).filter(|m| self.target.len() > 3 && self.seen[0].1 > m * 1.5 && self.target.iter().filter(|s| (**s - m).abs() < 3.).count() * 2 > self.target.len()))?;
        Some(self.seen[self.seen.len() - 1].0 + (to - at) / v)
    }
    /// How fast it closes, when it was seen long enough.
    pub fn speed(&self) -> Option<f64> { self.fit().filter(|_| self.seen.len() > 15).map(|f| f.1) }
    /// When it was seen last, how large it was.
    pub fn now(&self) -> f64 { self.seen[self.seen.len() - 1].1 }
}
fn median(all: &[f64]) -> Option<f64> { let mut a = all.to_vec(); a.sort_by(f64::total_cmp); a.get(a.len() / 2).copied() }

#[derive(Default)]
pub struct Rings {
    area: Area,
    old: Option<Vec<[i16; 3]>>,
    edges: Vec<Edge>,
    pub all: Vec<Ring>,
    /// How large the targets are here: in most games all alike.
    pub sizes: Vec<f64>,
    /// How fast the rings close that were seen from far out.
    pub paces: Vec<f64>,
    votes: Vec<u16>,
    now: Vec<[i16; 3]>,
    was: Vec<[i16; 3]>,
    w: usize, h: usize,
}
impl Rings {
    pub fn of(area: Area) -> Self { Self { area, ..Default::default() } }
    /// Only when most of them agree.
    pub fn usual(&self) -> Option<f64> { median(&self.sizes).filter(|m| self.sizes.len() > 1 && self.sizes.iter().filter(|s| (**s - m).abs() < m * 0.06).count() * 5 >= self.sizes.len() * 3) }

    /// Only when most of them agree.
    fn pace(&self) -> Option<f64> { median(&self.paces).filter(|m| self.paces.len() > 2 && self.paces.iter().filter(|s| (**s - m).abs() < m.abs() * 0.12).count() * 5 >= self.paces.len() * 3) }
    /// The next picture. False when nothing in it is new.
    pub fn see(&mut self, img: &Rgb, t: f64) -> bool {
        let [x0, y0, w, h] = super::eyes::within(img, self.area);
        self.area = [x0, y0, w, h];
        if w < 40 || h < 40 { return false; }
        let mut now = Vec::with_capacity(w * h);
        for y in y0..y0 + h { now.extend(img.px[(y * img.w + x0) * 3..(y * img.w + x0 + w) * 3].chunks_exact(3).map(|p| [p[0] as i16, p[1] as i16, p[2] as i16])); }
        let old = self.old.take().filter(|o| o.len() == now.len() && self.w == w);
        (self.w, self.h) = (w, h);
        let Some(old) = old else { self.old = Some(now.clone()); self.now = now; return false };
        self.edges.clear();
        for y in 1..h - 1 { for x in 1..w - 1 {
            let k = y * w + x;
            let (a, b) = (now[k], old[k]);
            if (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs() < 30 { continue; }
            if let Some((dx, dy)) = slope(&now, w, k, 40.) { self.edges.push(Edge { x: x as f32, y: y as f32, dx, dy }); }
        } }
        self.now = now.clone();
        self.was = old;
        self.old = Some(now);
        let any = !self.edges.is_empty();
        if any && self.edges.len() <= MANY { self.follow(t); self.find(t); }
        self.forget(t);
        any
    }
    /// What is gone is no longer waited for.
    fn forget(&mut self, t: f64) {
        let usual = self.usual();
        // Nobody has pressed them, and they went at the end of their way: that is how large targets are here.
        let ends: Vec<f64> = self.all.iter().filter(|r| usual.is_none() && !r.done && r.seen.len() > 18 && t - r.last >= 0.25 && r.fit().is_some_and(|f| f.1 < -30.) && r.seen[0].1 > r.now() * 1.7).map(|r| r.now() + 1.).collect();
        self.sizes.extend(ends);
        self.all.retain(|r| t - r.last < 0.25 && !(r.done && t - r.last > 0.1) || r.due(usual).is_some_and(|d| !r.done && d > t - 0.05 && t - r.last < 0.6));
    }
    /// How much of a circle around this place is there, by its size: shares of 0 to 1.
    fn circles(edges: &[Edge], x: f64, y: f64, least: f64, most: f64) -> Vec<f64> {
        let mut n = vec![0f64; most as usize + 3];
        for e in edges {
            let (dx, dy) = (e.x as f64 - x, e.y as f64 - y);
            let r = dx.hypot(dy);
            if r < least || r > most { continue; }
            if ((dx * e.dx as f64 + dy * e.dy as f64) / r).abs() < 0.975 { continue; }
            n[r.round() as usize] += 1.;
        }
        (0..n.len()).map(|r| if r == 0 || r + 1 >= n.len() { 0. } else { (n[r - 1] + n[r] + n[r + 1]) / (TAU * r as f64 * 1.6) }).collect()
    }
    /// The outer line of the ring that stands here at about this size.
    fn line(&self, edges: &[Edge], x: f64, y: f64, least: f64, most: f64) -> Option<(f64, f64, f64)> {
        let all = Self::circles(edges, x, y, least, most);
        let best = all.iter().copied().fold(0., f64::max);
        // A part of it may lie outside of the picture, or under something.
        let room = (0..32).filter(|i| { let a = *i as f64 / 32. * TAU; let r = (least + most) / 2.; let (px, py) = (x + r * a.cos(), y + r * a.sin()); px > 0. && py > 0. && px < self.w as f64 && py < self.h as f64 }).count() as f64 / 32.;
        if best < 0.42 * room.max(0.35) { return None; }
        let r = (0..all.len()).rev().find(|r| all[*r] > best * 0.55)?;
        // Its middle, and its size to a part of a pixel.
        let (mut n, mut sum, mut cx, mut cy) = (0., 0., 0., 0.);
        let mut round = [false; 24];
        for e in edges {
            let (dx, dy) = (e.x as f64 - x, e.y as f64 - y);
            let d = dx.hypot(dy);
            if (d - r as f64).abs() > 2.6 || ((dx * e.dx as f64 + dy * e.dy as f64) / d.max(1.)).abs() < 0.975 { continue; }
            round[((dy.atan2(dx) / TAU + 1.) * 24.) as usize % 24] = true;
            (n, sum, cx, cy) = (n + 1., sum + d, cx + dx / d * (d - r as f64), cy + dy / d * (d - r as f64));
        }
        (n > 0. && round.iter().filter(|r| **r).count() as f64 > 15. * room.max(0.4)).then(|| (sum / n, x + 2. * cx / n, y + 2. * cy / n))
    }
    fn follow(&mut self, t: f64) {
        let mut all = std::mem::take(&mut self.all);
        let usual = self.usual();
        let at: Vec<(f64, f64)> = all.iter().map(|r| (r.x, r.y)).collect();
        for r in &mut all {
            // Two at one place: the ring of the other is no line of a target.
            let alone = at.iter().filter(|p| (p.0 - r.x).hypot(p.1 - r.y) < 30.).count() < 2;
            let size = r.size(t);
            let slack = if r.seen.len() < 4 { 16. } else { 7. };
            if let Some((now, x, y)) = self.line(&self.edges, r.x, r.y, (size - slack).max(LEAST), size + if r.seen.len() < 4 { 4. } else { 7. }) {
                if (x - r.x).hypot(y - r.y) < 4. { (r.x, r.y) = (r.x * 0.8 + x * 0.2, r.y * 0.8 + y * 0.2); }
                r.seen.push((t, now));
                r.last = t;
                // Its middle is the middle of what stands there, which moves less than a ring does.
                let here = usual.filter(|u| alone && matches!(r.seen.len(), 3 | 8 | 16 | 28) && now > u + 8.).map(|u| (u, self.stands(r.x, r.y, u)));
                if let Some((u, here)) = here.filter(|h| h.1 < 0.8) {
                    let best = (-4..=4).flat_map(|i| (-4..=4).map(move |j| (i as f64 * 2.5, j as f64 * 2.5))).map(|(i, j)| (self.stands(r.x + i, r.y + j, u) - (i.hypot(j)) * 0.004, i, j)).max_by(|a, b| a.0.total_cmp(&b.0));
                    if let Some((s, i, j)) = best.filter(|b| b.0 > here + 0.08 && b.0 > 0.6) { (r.x, r.y, r.there) = (r.x + i, r.y + j, (s, 1)); if i.hypot(j) > 5. { r.seen.clear(); r.seen.push((t, now)); } }
                }
                if let Some(u) = usual.filter(|u| now > u + 5.) { r.there = (r.there.0 + self.stands(r.x, r.y, u), r.there.1 + 1); }
                if let Some(s) = self.still(r.x, r.y, now * 0.84 - 6.).filter(|_| alone) {
                    r.target.push(s);
                    // Said when it has shown the same several times. While it fades in its outer line is faint: later
                    // looks count too.
                    if r.target.len() == 6 || r.target.len() % 14 == 0 {
                        let late = &r.target[r.target.len().saturating_sub(14)..];
                        let m = median(late).unwrap_or(s);
                        if late.iter().filter(|s| (**s - m).abs() < 2.5).count() * 5 > late.len() * 3 { self.sizes.push(m); }
                        if self.sizes.len() > 25 { self.sizes.remove(0); }
                    }
                }
            }
        }
        // One circle seen from two middles: the inner touches the outer. The one that was seen longer is it.
        let gone: Vec<bool> = all.iter().enumerate().map(|(i, a)| all.iter().enumerate().any(|(j, b)| {
            let (d, s) = ((a.x - b.x).hypot(a.y - b.y), (a.size(t) - b.size(t)).abs());
            let (ta, tb) = (a.there.0 / a.there.1.max(1) as f64, b.there.0 / b.there.1.max(1) as f64);
            i != j && !(b.done && !a.done && a.due(usual).is_some_and(|d| d > t + 0.06)) && (d < 14. && s < 8. && (tb, b.seen.len(), j) > (ta, a.seen.len(), i) || d < 40. && s < d + 8. && (b.there.0 / b.there.1.max(1) as f64 - a.there.0 / a.there.1.max(1) as f64 > 0.2))
        })).collect();
        let mut i = 0;
        all.retain(|_| { i += 1; !gone[i - 1] });
        self.all = all;
    }
    /// How much of a still circle of this size is there around this place.
    fn stands(&self, x: f64, y: f64, size: f64) -> f64 {
        let (mut on, mut all) = (0, 0);
        for i in 0..48 {
            let (s, c) = (i as f64 / 48. * TAU).sin_cos();
            let at = |r: f64| (x + c * r, y + s * r);
            let (px, py) = at(size + 3.);
            if px < 1. || py < 1. || px >= self.w as f64 - 2. || py >= self.h as f64 - 2. { continue; }
            all += 1;
            on += usize::from((-3..=3).any(|d| { let (px, py) = at(size + d as f64); slope(&self.now, self.w, py.round() as usize * self.w + px.round() as usize, 50.).is_some_and(|(dx, dy)| (dx as f64 * c + dy as f64 * s).abs() > 0.94) }));
        }
        if all < 16 { 0. } else { on as f64 / all as f64 }
    }
    /// What stands still here, inside of the ring: the size of its outer line.
    fn still(&self, x: f64, y: f64, most: f64) -> Option<f64> {
        const RAYS: usize = 64;
        let mut n = vec![0usize; most.max(0.) as usize + 3];
        for i in 0..RAYS {
            let (s, c) = (i as f64 / RAYS as f64 * TAU).sin_cos();
            for r in LEAST as usize..most.max(0.) as usize {
                let (px, py) = (x + c * r as f64, y + s * r as f64);
                if px < 1. || py < 1. || px >= self.w as f64 - 2. || py >= self.h as f64 - 2. { break; }
                if slope(&self.now, self.w, py.round() as usize * self.w + px.round() as usize, 60.).is_some_and(|(dx, dy)| (dx as f64 * c + dy as f64 * s).abs() > 0.94) { n[r] += 1; }
            }
        }
        let share = |r: usize| (n[r - 1].max(n[r + 1]) + n[r]) as f64 / RAYS as f64;
        let best = (LEAST as usize..n.len() - 1).map(share).fold(0., f64::max);
        if best < 0.9 { return None; }
        let r = (LEAST as usize..n.len() - 1).rev().find(|r| share(*r) > best * 0.62)?;
        Some(r as f64)
    }
    /// Rings that nobody follows yet: every edge votes for the places its circle may have its middle at.
    fn find(&mut self, t: f64) {
        let (w, h) = (self.w / 2 + 1, self.h / 2 + 1);
        self.votes.clear();
        self.votes.resize(w * h, 0);
        let known: Vec<(f64, f64, f64)> = self.all.iter().filter(|r| r.last == t).map(|r| (r.x, r.y, r.seen[r.seen.len() - 1].1)).collect();
        let free: Vec<Edge> = self.edges.iter().copied().filter(|e| !known.iter().any(|(x, y, r)| ((e.x as f64 - x).hypot(e.y as f64 - y) - r).abs() < 9.)).collect();
        let step = (free.len() / 9000).max(1);
        for e in free.iter().step_by(step) { for way in [-1f32, 1.] {
            let (dx, dy) = (e.dx * way * 0.5, e.dy * way * 0.5);
            let (mut x, mut y) = (e.x * 0.5 + dx * LEAST as f32, e.y * 0.5 + dy * LEAST as f32);
            for _ in LEAST as usize..MOST as usize {
                if x < 0. || y < 0. || x >= w as f32 || y >= h as f32 { break; }
                self.votes[y as usize * w + x as usize] += 1;
                (x, y) = (x + dx, y + dy);
            }
        } }
        for _ in 0..6 {
            let mut best = (0u32, 0, 0);
            for y in 1..h - 1 { for x in 1..w - 1 {
                let k = y * w + x;
                if self.votes[k] < 4 { continue; }
                let n = [k - w - 1, k - w, k - w + 1, k - 1, k, k + 1, k + w - 1, k + w, k + w + 1].iter().map(|k| self.votes[*k] as u32).sum();
                if n > best.0 { best = (n, x, y); }
            } }
            if (best.0 as usize) * step < 60 { break; }
            let (x, y) = (best.1 as f64 * 2. + 1., best.2 as f64 * 2. + 1.);
            for j in best.2.saturating_sub(5)..(best.2 + 6).min(h) { for i in best.1.saturating_sub(5)..(best.1 + 6).min(w) { self.votes[j * w + i] = 0; } }
            let Some((_, x, y)) = self.line(&free, x, y, LEAST, MOST) else { continue };
            let Some((r, x, y)) = self.line(&free, x, y, LEAST, MOST) else { continue };
            // Two may stand at one place, one after the other. The same one twice is none.
            if self.all.iter().any(|o| (o.x - x).hypot(o.y - y) < 9. && (o.size(t) - r).abs() < 9.) { continue; }
            // What only just fits its target has met it already, or bursts.
            if self.usual().is_some_and(|u| r < u * 1.12) { continue; }
            self.all.push(Ring { x, y, seen: vec![(t, r)], target: vec![], there: (0., 0), last: t, done: false, pace: self.pace() });
        }
    }
    /// What slides, once it was pressed: the disc of about this size that moves near here.
    pub fn slides(&self, (x, y): (f64, f64), size: f64) -> Option<(f64, f64)> {
        let (x, y) = (x - self.area[0] as f64, y - self.area[1] as f64);
        let reach = size * 2.2;
        const CELL: f64 = 3.;
        let n = (reach * 2. / CELL) as usize + 1;
        let mut votes = vec![0u32; n * n];
        for e in &self.edges {
            if (e.x as f64 - x).abs() > reach + size || (e.y as f64 - y).abs() > reach + size { continue; }
            for way in [-1., 1.] { for part in [0.82, 0.88, 0.94, 1., 1.06] {
                let (cx, cy) = ((e.x as f64 + e.dx as f64 * way * size * part - x + reach) / CELL, (e.y as f64 + e.dy as f64 * way * size * part - y + reach) / CELL);
                if cx >= 0. && cy >= 0. && (cx as usize) < n && (cy as usize) < n { votes[cy as usize * n + cx as usize] += 1; }
            } }
        }
        let sum = |i: usize, j: usize| { let (mut s, mut a, mut b) = (0u32, 0., 0.); for q in j - 1..=j + 1 { for p in i - 1..=i + 1 { let v = votes[q * n + p]; s += v; a += v as f64 * p as f64; b += v as f64 * q as f64; } } (s, a, b) };
        let best = (1..n - 1).flat_map(|j| (1..n - 1).map(move |i| (i, j))).map(|(i, j)| sum(i, j)).max_by_key(|s| s.0)?;
        if (best.0 as f64) < size * 1.6 { return None; }
        Some((self.area[0] as f64 + x - reach + (best.1 / best.0 as f64 + 0.5) * CELL, self.area[1] as f64 + y - reach + (best.2 / best.0 as f64 + 0.5) * CELL))
    }
    /// Which share of this disc looks otherwise than in the picture before.
    pub fn stir(&self, (x, y): (f64, f64), size: f64) -> f64 {
        let (x, y, r) = (x as isize - self.area[0] as isize, y as isize - self.area[1] as isize, size as isize);
        let (mut all, mut other) = (0, 0);
        for j in (-r..=r).step_by(2) { for i in (-r..=r).step_by(2) {
            let (px, py) = (x + i, y + j);
            if i * i + j * j > r * r || px < 0 || py < 0 || px >= self.w as isize || py >= self.h as isize { continue; }
            let k = py as usize * self.w + px as usize;
            let Some((a, b)) = self.now.get(k).zip(self.was.get(k)) else { continue };
            all += 1;
            other += usize::from((0..3).map(|c| (a[c] - b[c]).abs()).sum::<i16>() > 40);
        } }
        other as f64 / all.max(1) as f64
    }
    /// How many have met their target since it was asked last.
    pub fn met(&mut self, t: f64) -> usize {
        let usual = self.usual();
        let mut n = 0;
        for r in &mut self.all { if !r.done && r.seen.len() > 7 && r.seen[0].1 > r.now() * 1.5 && r.due(usual).is_some_and(|d| d < t + 0.05) { r.done = true; n += 1; } }
        n
    }
    pub fn place(&self, r: &Ring) -> (f64, f64) { (r.x + self.area[0] as f64, r.y + self.area[1] as f64) }
}
/// Where to it gets lighter here, by the colour that changes most.
fn slope(p: &[[i16; 3]], w: usize, k: usize, least: f32) -> Option<(f32, f32)> {
    let mut best = (0f32, 0f32, 0f32);
    for c in 0..3 {
        let v = |i: usize| p[i][c] as f32;
        let dx = v(k - w + 1) + 2. * v(k + 1) + v(k + w + 1) - v(k - w - 1) - 2. * v(k - 1) - v(k + w - 1);
        let dy = v(k + w - 1) + 2. * v(k + w) + v(k + w + 1) - v(k - w - 1) - 2. * v(k - w) - v(k - w + 1);
        let m = dx * dx + dy * dy;
        if m > best.0 { best = (m, dx, dy); }
    }
    let m = best.0.sqrt();
    (m > least).then(|| (best.1 / m, best.2 / m))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A picture with still targets of 40 pixels, and a ring around each that meets it at its time.
    fn picture(all: &[(f64, f64, f64)], t: f64) -> Rgb {
        let (w, h) = (640usize, 480usize);
        let mut px = vec![30u8; w * h * 3];
        for y in 0..h { for x in 0..w { for (cx, cy, due) in all {
            let d = (x as f64 - cx).hypot(y as f64 - cy);
            let ring = 40. + (due - t) * 120.;
            let c = if t > *due { continue } else if (d - ring).abs() < 2. { 250 } else if (36. ..40.).contains(&d) { 230 } else if d < 36. { 90 } else { continue };
            px[(y * w + x) * 3..(y * w + x) * 3 + 3].fill(c);
        } } }
        Rgb { w, h, px }
    }
    fn seen(all: &[(f64, f64, f64)], until: f64, sizes: &[f64]) -> Rings {
        let mut eye = Rings::of([0, 0, 640, 480]);
        eye.sizes = sizes.to_vec();
        for i in 0..(until * 60.) as usize { let t = i as f64 / 60.; eye.see(&picture(all, t), t); }
        eye
    }
    #[test]
    fn it_knows_beforehand_when_a_ring_meets_its_target() {
        let eye = seen(&[(200., 240., 1.), (430., 200., 1.2)], 0.8, &[]);
        let usual = Some(40.);
        for (x, y, due) in [(200., 240., 1.), (430., 200., 1.2)] {
            let near = eye.all.iter().filter(|r| (r.x - x).hypot(r.y - y) < 4.).filter_map(|r| r.due(usual)).min_by(|a, b| (a - due).abs().total_cmp(&(b - due).abs()));
            assert!(near.is_some_and(|d| (d - due).abs() < 0.03), "{x} {near:?}");
        }
        assert!(eye.all.iter().filter(|r| r.due(usual).is_some()).count() == 2, "{:?}", eye.all);
    }
    #[test]
    fn two_at_nearly_one_place_are_two() {
        let eye = seen(&[(305., 245., 1.15), (300., 240., 1.)], 0.8, &[40., 40.]);
        let mut due: Vec<f64> = eye.all.iter().filter_map(|r| r.due(Some(40.))).collect();
        due.sort_by(f64::total_cmp);
        assert!(due.len() == 2 && (due[0] - 1.).abs() < 0.04 && (due[1] - 1.15).abs() < 0.04, "{due:?}");
    }
    #[test]
    fn it_learns_how_large_targets_are_and_sees_none_where_nothing_closes() {
        let eye = seen(&[(200., 240., 0.8), (430., 200., 1.)], 1.8, &[]);
        // Whoever only looks on counts them.
        let (mut eye2, mut n) = (Rings::of([0, 0, 640, 480]), 0);
        for i in 0..90 { let t = i as f64 / 30.; eye2.see(&picture(&[(200., 240., 0.8), (430., 200., 1.), (120., 100., 1.9), (500., 380., 2.3)], t), t); n += eye2.met(t); }
        assert!((2..=4).contains(&n), "{n}");
        assert!(eye.usual().is_some_and(|u| (u - 40.).abs() < 4.), "{:?}", eye.sizes);
        assert!(eye.all.is_empty());
    }
}
