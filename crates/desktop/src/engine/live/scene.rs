//! What a moving picture holds: its things, how fast they go, and which of them answers to a key.
use super::eyes::{self, Area, Side};
use crate::capture::shot::Rgb;
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub x: f64,
    pub y: f64,
    /// Left, top, width, height.
    pub area: Area,
    pub size: usize,
    pub rgb: [u8; 3],
    /// Pixels a second.
    pub vx: f64,
    pub vy: f64,
    /// In how many pictures before it was seen.
    pub age: u32,
}
impl Thing {
    fn holds(&self, [x, y, w, h]: Area) -> bool {
        self.x >= x as f64 && self.x < (x + w) as f64 && self.y >= y as f64 && self.y < (y + h) as f64
    }
    /// "orange #e07b39 32x24 at 200,310"
    pub fn says(&self) -> String {
        format!("{} {} {}x{} at {:.0},{:.0}", kind(self.rgb), hex(self.rgb), self.area[2], self.area[3], self.x, self.y)
    }
    fn speed(&self) -> String {
        let part = |v: f64, back: &str, on: &str| if v.abs() < 12. { String::new() } else { format!(" {} {:.0}", if v < 0. { back } else { on }, v.abs()) };
        let all = part(self.vx, "left", "right") + &part(self.vy, "up", "down");
        if all.is_empty() { all } else { format!(", moves{all} pixels a second") }
    }
}

pub fn hex([r, g, b]: [u8; 3]) -> String { format!("#{r:02x}{g:02x}{b:02x}") }

/// The everyday name of a colour.
pub fn kind(rgb: [u8; 3]) -> &'static str {
    let [r, g, b] = rgb.map(f64::from);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (d, v) = (most - least, most / 255.);
    let s = if most > 0. { d / most } else { 0. };
    if v < 0.2 { return "black"; }
    if s < 0.14 { return if v > 0.86 { "white" } else { "grey" }; }
    let h = 60. * if most == r { ((g - b) / d + 6.) % 6. } else if most == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
    match h {
        h if !(14. ..345.).contains(&h) => if s < 0.45 && v > 0.8 { "pink" } else { "red" },
        h if h < 42. => if v < 0.6 { "brown" } else { "orange" },
        h if h < 68. => "yellow",
        h if h < 165. => "green",
        h if h < 195. => "cyan",
        h if h < 255. => "blue",
        h if h < 290. => "purple",
        _ => "pink",
    }
}

/// Pixels of a colour given as "orange" or as "#e07b39" (that one, a little lighter or darker).
pub fn of_colour(name: &str) -> impl Fn([u8; 3]) -> bool {
    let name = name.trim().to_lowercase().replace("gray", "grey").replace("light ", "").replace("dark ", "").replace("light", "").replace("dark", "");
    let exact = eyes::colour(&name).filter(|_| name.starts_with('#') || name.bytes().all(|b| b.is_ascii_hexdigit()));
    move |p| match exact { Some(c) => eyes::like(p, c, 0.13), None => kind(p) == name }
}

#[derive(Default)]
pub struct Scene {
    /// What happens where nothing moves by itself.
    pub calm: super::calm::Calm,
    /// And on the board of a game alone, once it is known where that lies.
    pub table: Option<super::calm::Calm>,
    pub now: Arc<Rgb>,
    old: Arc<Rgb>,
    at: f64,
    /// Which colours, five bits each part, are background: they fill a part of the picture.
    behind: Vec<bool>,
    learned: f64,
    things: Option<Vec<Thing>>,
    before: (f64, Vec<Thing>),
    lanes: HashMap<(Area, Side), (Option<usize>, f64, f64)>,
    board: Board,
}

/// A board that a program looks at: its cells, and which picture last changed each of them.
#[derive(Default)]
struct Board { asked: Area, area: Area, size: (usize, usize), sure: f64, cells: Vec<Vec<&'static str>>, since: Vec<Vec<u64>>, tick: u64 }

fn cell([r, g, b]: [u8; 3]) -> usize { (r as usize >> 3) << 10 | (g as usize >> 3) << 5 | b as usize >> 3 }

impl Scene {
    /// The next picture, `at` seconds after the first.
    pub fn see(&mut self, picture: Rgb, at: f64) {
        self.old = std::mem::replace(&mut self.now, Arc::new(picture));
        (self.at, self.things) = (at, None);
        self.calm.see(&self.old, &self.now, at);
        if let Some(t) = &mut self.table { t.see(&self.old, &self.now, at); }
    }
    /// Whether something goes on: much of the picture changes, or one small thing flies across it.
    pub fn moves(&mut self) -> bool {
        let changed = self.changed([0, 0, usize::MAX, usize::MAX]);
        changed > 0.0015 || changed > 0.00005 && self.things().iter().any(|t| t.age > 1 && t.vx.hypot(t.vy) > 40.)
    }
    pub fn changed(&self, area: Area) -> f64 { if self.old.px.is_empty() { 0. } else { eyes::changed(&self.old, &self.now, area) } }

    fn learn(&mut self) {
        let mut bins = vec![[0usize; 4]; 4096];
        let img = self.now.clone();
        let mut n = 0;
        for y in (0..img.h).step_by(3) { for x in (0..img.w).step_by(3) {
            let [r, g, b] = eyes::pixel(&img, x, y).map(usize::from);
            let bin = &mut bins[(r >> 4) << 8 | (g >> 4) << 4 | b >> 4];
            *bin = [bin[0] + 1, bin[1] + r, bin[2] + g, bin[3] + b];
            n += 1;
        } }
        bins.retain(|b| b[0] * 20 > n);
        bins.sort_by_key(|b| std::cmp::Reverse(b[0]));
        bins.truncate(8);
        let main: Vec<[u8; 3]> = bins.iter().map(|b| [1, 2, 3].map(|i| (b[i] / b[0]) as u8)).collect();
        self.behind = (0..32768usize).map(|c| {
            let p = [c >> 10, c >> 5 & 31, c & 31].map(|v| (v << 3 | 4) as u8);
            main.iter().any(|m| eyes::like(p, *m, 0.07))
        }).collect();
        self.learned = self.at;
    }

    /// What stands out from the background, biggest first, with its speed.
    pub fn things(&mut self) -> &[Thing] {
        if self.things.is_none() {
            if self.behind.is_empty() || self.at - self.learned > 1. { self.learn(); }
            let (img, behind) = (&*self.now, &self.behind);
            let all = [0, 0, img.w, img.h];
            let mut list: Vec<Thing> = eyes::blobs(img, all, |p| !behind[cell(p)], 20, false).into_iter().map(|b| {
                Thing { x: b.x, y: b.y, area: b.area, size: b.size, rgb: colour_of(img, behind, &b), vx: 0., vy: 0., age: 0 }
            }).collect();
            let (then, before) = std::mem::take(&mut self.before);
            let dt = self.at - then;
            if dt > 0.004 && dt < 0.5 { for o in &mut list { follow(o, &before, dt); } }
            self.before = (self.at, list.clone());
            self.things = Some(list);
        }
        self.things.as_deref().unwrap_or_default()
    }
    pub fn things_in(&mut self, area: Area) -> Vec<Thing> { self.things().iter().filter(|t| t.holds(area)).cloned().collect() }

    /// A board, cell by cell: the colour that most of the middle of each one has. Its cells are found
    /// where their edges tell; else it is as many as were said.
    pub fn grid(&mut self, asked: Area, said: Option<(usize, usize)>) -> Vec<Vec<&'static str>> {
        if self.board.asked != asked { self.board = Board { asked, area: asked, size: said.unwrap_or((1, 1)), ..Default::default() }; }
        if self.board.sure < 0.6 && self.board.tick < 90 {
            // A little beside the board it is still that board: there is a thing of this size.
            let alike = |t: &&Thing| (2..4).all(|i| t.area[i].abs_diff(asked[i]) * 25 <= asked[i]) && t.area[0].abs_diff(asked[0]) * 6 < asked[2] && t.area[1].abs_diff(asked[1]) * 6 < asked[3];
            let area = self.things().iter().find(alike).map_or(asked, |t| t.area);
            if let Some((size, sure)) = cells(&self.now, area).filter(|c| c.1 > self.board.sure.max(0.35)) { (self.board.area, self.board.size, self.board.sure) = (area, size, sure); }
        }
        let ([x, y, w, h], (columns, rows)) = (self.board.area, self.board.size);
        let all = self.board_of([x, y, w, h], columns, rows);
        let b = &mut self.board;
        b.tick += 1;
        if b.cells.len() != all.len() || b.cells.first().map(Vec::len) != all.first().map(Vec::len) { b.since = vec![vec![0; columns]; rows]; }
        else { for (r, row) in all.iter().enumerate() { for (c, name) in row.iter().enumerate() { if *name != b.cells[r][c] { b.since[r][c] = b.tick; } } } }
        b.cells = all.clone();
        all
    }
    /// The cell that took this colour last: the head of what grows and creeps over the board. Before it
    /// moves, one end of it.
    pub fn newest(&self, colour: &str) -> Option<(usize, usize)> {
        let b = &self.board;
        let is = |c: i64, r: i64| r >= 0 && c >= 0 && b.cells.get(r as usize).and_then(|row| row.get(c as usize)).is_some_and(|n| *n == colour);
        let all = b.cells.iter().enumerate().flat_map(|(r, row)| (0..row.len()).map(move |c| (c, r))).filter(|(c, r)| is(*c as i64, *r as i64));
        all.max_by_key(|&(c, r)| {
            let beside = [(0, -1), (0, 1), (-1, 0), (1, 0)].iter().filter(|d| is(c as i64 + d.0, r as i64 + d.1)).count();
            (b.since[r][c], std::cmp::Reverse(beside), c)
        })
    }
    fn board_of(&self, [x, y, w, h]: Area, columns: usize, rows: usize) -> Vec<Vec<&'static str>> {
        let img = &*self.now;
        let one = |c: usize, r: usize| {
            let (cw, ch) = (w as f64 / columns as f64, h as f64 / rows as f64);
            let mut seen: Vec<(&'static str, usize)> = vec![];
            for k in 0..49 {
                let at = |i: usize| 0.2 + 0.1 * i as f64;
                let (px, py) = (x as f64 + (c as f64 + at(k % 7)) * cw, y as f64 + (r as f64 + at(k / 7)) * ch);
                if img.w == 0 || px as usize >= img.w || py as usize >= img.h { continue; }
                let name = kind(eyes::pixel(img, px as usize, py as usize));
                match seen.iter_mut().find(|s| s.0 == name) { Some(s) => s.1 += 1, None => seen.push((name, 1)) }
            }
            seen.iter().max_by_key(|s| s.1).map_or("", |s| s.0)
        };
        (0..rows).map(|r| (0..columns).map(|c| one(c, r)).collect()).collect()
    }

    /// Free pixels from a side of the lane to the first thing in it.
    pub fn ahead(&self, lane: Area, side: Side) -> Option<usize> { eyes::ahead(&self.now, lane, side, 0.12) }

    /// Seconds until the next thing in the lane gets to that side of it.
    pub fn eta(&mut self, lane: Area, side: Side) -> f64 {
        let free = self.ahead(lane, side);
        let (last, then, mut speed) = self.lanes.get(&(lane, side)).copied().unwrap_or((None, self.at, 0.));
        if self.at > then {
            if let (Some(d), Some(l)) = (free, last) {
                let v = (l as f64 - d as f64) / (self.at - then);
                // A jump is another thing, not a fast one.
                if (-5. ..4000.).contains(&v) { speed = if speed > 0. { speed * 0.7 + v * 0.3 } else { v }; }
            }
        }
        self.lanes.insert((lane, side), (free, self.at, speed));
        match free { Some(d) if speed > 0. => d as f64 / speed, _ => f64::INFINITY }
    }

    /// What is there, in words a model can go by. Letters count as one thing a line.
    pub fn facts(&mut self) -> String {
        let all = self.things().to_vec();
        let (letters, rest): (Vec<_>, Vec<_>) = all.iter().cloned().partition(|t| t.area[3] < 48 && all.iter().filter(|o| next_letter(t, o)).count() >= 2);
        let whole = self.now.w * self.now.h;
        let from = |t: &Thing| if t.area[2] * t.area[3] * 5 > whole { format!(", its area is {:?}", t.area) } else { String::new() };
        let mut lines: Vec<String> = rest.iter().filter(|t| t.size > 40).take(24).map(|t| t.says() + &from(t) + &t.speed()).collect();
        let mut rows: Vec<Area> = vec![];
        for t in letters {
            let [x, y, w, h] = t.area;
            match rows.iter_mut().find(|r| y < r[1] + r[3] && r[1] < y + h && x < r[0] + r[2] + 2 * h && r[0] < x + w + 2 * h) {
                Some(r) => { let (l, u) = (r[0].min(x), r[1].min(y)); *r = [l, u, (r[0] + r[2]).max(x + w) - l, (r[1] + r[3]).max(y + h) - u]; }
                None => rows.push(t.area),
            }
        }
        lines.extend(rows.iter().take(8).map(|[x, y, w, h]| format!("text {w}x{h} at {},{}", x + w / 2, y + h / 2)));
        lines.join("\n")
    }
}

fn colour_of(img: &Rgb, behind: &[bool], b: &eyes::Blob) -> [u8; 3] {
    let [x, y, w, h] = b.area;
    let mut seen: Vec<([u8; 3], [u8; 3], usize)> = vec![];
    for k in 0..25 {
        let p = eyes::pixel(img, (x + (2 * (k % 5) + 1) * w / 10).min(img.w - 1), (y + (2 * (k / 5) + 1) * h / 10).min(img.h - 1));
        if behind[cell(p)] { continue; }
        let rough = p.map(|v| v >> 4);
        match seen.iter_mut().find(|s| s.0 == rough) { Some(s) => s.2 += 1, None => seen.push((rough, p, 1)) }
    }
    seen.iter().max_by_key(|s| s.2).map_or_else(|| eyes::pixel(img, (b.x as usize).min(img.w - 1), (b.y as usize).min(img.h - 1)), |s| s.1)
}

/// Find the same thing in the picture before, and tell from it how fast this one goes.
fn follow(o: &mut Thing, before: &[Thing], dt: f64) {
    let alike = |p: &&Thing| (0..2).all(|i| {
        let (a, b) = (p.area[2 + i] as f64, o.area[2 + i] as f64);
        (a - b).abs() <= 6. + 0.25 * b
    }) && kind(p.rgb) == kind(o.rgb);
    let far = |p: &Thing| (p.x + p.vx * dt - o.x).hypot(p.y + p.vy * dt - o.y);
    if let Some(p) = before.iter().filter(alike).min_by(|a, b| far(a).total_cmp(&far(b))).filter(|p| far(p) < 25. + 1500. * dt) {
        let k = if p.age > 1 { 0.5 } else { 1. };
        o.vx = p.vx + ((o.x - p.x) / dt - p.vx) * k;
        o.vy = p.vy + ((o.y - p.y) / dt - p.vy) * k;
        o.age = p.age + 1;
    }
}

fn next_letter(a: &Thing, b: &Thing) -> bool {
    let (h, d) = (a.area[3].max(b.area[3]) as f64, (a.x - b.x).abs());
    a != b && b.area[3] < 48 && kind(a.rgb) == kind(b.rgb) && (a.y - b.y).abs() < 0.6 * h && d > 0. && d < 2.2 * h.max(a.area[2] as f64)
        && a.vx.abs() + a.vy.abs() + b.vx.abs() + b.vy.abs() < 40.
}

/// How many columns and rows an area has: lines or changes of colour stand where one cell ends and the
/// next begins. With how sure that is, 0 to 1.
fn cells(img: &Rgb, [x, y, w, h]: Area) -> Option<((usize, usize), f64)> {
    if img.w == 0 || w < 32 || h < 32 || x + w > img.w || y + h > img.h { return None; }
    let far = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| a[i].abs_diff(b[i]) as f64).sum::<f64>();
    let across: Vec<f64> = (0..w).map(|i| if i == 0 { 0. } else { (y..y + h).step_by(3).map(|j| far(eyes::pixel(img, x + i, j), eyes::pixel(img, x + i - 1, j)).min(90.)).sum() }).collect();
    let down: Vec<f64> = (0..h).map(|j| if j == 0 { 0. } else { (x..x + w).step_by(3).map(|i| far(eyes::pixel(img, i, y + j), eyes::pixel(img, i, y + j - 1)).min(90.)).sum() }).collect();
    // The part of all that changes which lies on the lines of n cells, against what chance would give.
    let on = |v: &[f64], n: usize| {
        let (len, inner) = (v.len(), 3..v.len() - 3);
        let all: f64 = v[inner.clone()].iter().sum();
        if all < 1. || n < 2 { return 0.; }
        let mut taken = vec![false; len];
        for k in 1..n { let at = (k as f64 * len as f64 / n as f64).round() as usize; for t in taken.iter_mut().take((at + 2).min(len)).skip(at.saturating_sub(1)) { *t = true; } }
        let part = |f: &dyn Fn(usize) -> f64| inner.clone().filter(|i| taken[*i]).map(f).sum::<f64>();
        let chance = part(&|_| 1.) / inner.len() as f64;
        ((part(&|i| v[i]) / all - chance) / (1. - chance).max(0.05)).max(0.)
    };
    let mut all: Vec<((usize, usize), f64)> = (2..=60usize).filter_map(|n| {
        let c = w as f64 / n as f64;
        let m = (h as f64 / c).round() as usize;
        (c >= 7. && m >= 2 && (h as f64 / m as f64 / c - 1.).abs() < 0.05).then(|| ((n, m), (on(&across, n) + on(&down, m)) / 2.))
    }).collect();
    let most = all.iter().map(|a| a.1).fold(0., f64::max);
    all.retain(|a| a.1 > most * 0.88);
    all.first().copied()
}

/// The shortest way over a board, as moves, to the nearest cell that is meant. When there is no way to
/// one: one step to where most room is left.
pub fn way(board: &[Vec<String>], from: (usize, usize), to: &dyn Fn((usize, usize)) -> bool, free: &[String]) -> Vec<&'static str> {
    const STEPS: [(&str, i64, i64); 4] = [("up", 0, -1), ("down", 0, 1), ("left", -1, 0), ("right", 1, 0)];
    let next = |(c, r): (usize, usize), i: usize| {
        let (x, y) = (c as i64 + STEPS[i].1, r as i64 + STEPS[i].2);
        (x >= 0 && y >= 0 && board.get(y as usize).and_then(|r| r.get(x as usize)).is_some_and(|c| to((x as usize, y as usize)) || free.iter().any(|f| f == c))).then_some((x as usize, y as usize))
    };
    let mut came: HashMap<(usize, usize), ((usize, usize), usize)> = HashMap::new();
    let mut all = std::collections::VecDeque::from([from]);
    while let Some(at) = all.pop_front() {
        if at != from && to(at) {
            let (mut out, mut at) = (vec![], at);
            while at != from { let (b, i) = came[&at]; out.push(STEPS[i].0); at = b; }
            out.reverse();
            return out;
        }
        for i in 0..4 { if let Some(n) = next(at, i).filter(|n| *n != from && !came.contains_key(n)) { came.insert(n, (at, i)); all.push_back(n); } }
    }
    let room = |first: (usize, usize)| {
        let mut seen = std::collections::HashSet::from([from, first]);
        let mut all = vec![first];
        while let Some(at) = all.pop() { for i in 0..4 { if let Some(n) = next(at, i) { if seen.insert(n) { all.push(n); } } } }
        seen.len()
    };
    (0..4).filter_map(|i| Some((room(next(from, i)?), STEPS[i].0))).max_by_key(|m| m.0).map(|m| vec![m.1]).unwrap_or_default()
}

/// Which thing moved, along one axis alone, between two pictures: the one that a key or the mouse moves.
pub fn answers(a: &[Thing], b: &[Thing], upright: bool, secs: f64) -> Option<(Thing, f64)> {
    let mut best: Option<(Thing, f64)> = None;
    for p in a.iter().filter(|p| p.size >= 60) {
        let near = |q: &Thing| (q.x - p.x).hypot(q.y - p.y);
        let same = |q: &&Thing| kind(q.rgb) == kind(p.rgb) && q.area[2].abs_diff(p.area[2]) <= 4 && q.area[3].abs_diff(p.area[3]) <= 4;
        let Some(o) = b.iter().filter(same).min_by(|x, y| near(x).total_cmp(&near(y))) else { continue };
        // Another one like it was nearer: that is not this one.
        if a.iter().any(|q| q != p && kind(q.rgb) == kind(o.rgb) && (q.x - o.x).hypot(q.y - o.y) < near(o)) { continue; }
        let (dx, dy) = (o.x - p.x - p.vx * secs, o.y - p.y - p.vy * secs);
        let (along, across) = if upright { (dy, o.x - p.x) } else { (dx, o.y - p.y) };
        if across.abs() <= 3. && along.abs() > best.as_ref().map_or(14., |b| b.1.abs()) { best = Some((o.clone(), along)); }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A sky, a ground, and boxes on it.
    pub fn picture(boxes: &[(usize, usize, usize, usize, [u8; 3])]) -> Rgb {
        let (w, h) = (300, 160);
        let mut px: Vec<u8> = (0..w * h).flat_map(|i| if i / w >= 130 { [90, 90, 90] } else { [240, 240, 250] }).collect();
        for &(x, y, bw, bh, c) in boxes { for j in y..y + bh { for i in x..x + bw { px[(j * w + i) * 3..][..3].copy_from_slice(&c); } } }
        Rgb { w, h, px }
    }
    #[test]
    fn things_have_places_colours_and_speeds() {
        let mut s = Scene::default();
        for k in 0..6 {
            s.see(picture(&[(20, 100, 20, 30, [230, 120, 30]), (250 - 10 * k, 110, 14, 20, [30, 140, 40])]), k as f64 * 0.05);
            s.things();
        }
        let t = s.things().to_vec();
        assert_eq!(t.len(), 2, "{t:?}");
        assert_eq!((kind(t[0].rgb), kind(t[1].rgb), t[0].area), ("orange", "green", [20, 100, 20, 30]));
        assert!((t[1].vx + 200.).abs() < 8. && t[1].vy.abs() < 1. && t[0].vx == 0., "{t:?}");
        assert_eq!(s.things_in([0, 0, 100, 160]).len(), 1);
        assert!(s.facts().contains("green #1e8c28 14x20 at 206,120, moves left 200 pixels a second"), "{}", s.facts());
    }
    #[test]
    fn eta_is_the_time_something_needs() {
        let mut s = Scene::default();
        let mut eta = 0.;
        for k in 0..8 {
            s.see(picture(&[(260 - 10 * k, 100, 14, 30, [30, 140, 40])]), k as f64 * 0.05);
            eta = s.eta([60, 100, 240, 25], Side::Left);
        }
        // 190 - 60 pixels at 200 a second.
        assert!((eta - 0.65).abs() < 0.04, "{eta}");
        s.see(picture(&[]), 0.4);
        assert_eq!(s.eta([60, 100, 240, 25], Side::Left), f64::INFINITY);
    }
    #[test]
    fn boards_and_ways_over_them() {
        let mut s = Scene::default();
        // Four columns of 40, three rows of 40, from 20,10 on.
        s.see(picture(&[(20, 10, 40, 40, [30, 60, 200]), (100, 50, 40, 40, [30, 160, 40]), (140, 90, 40, 40, [220, 40, 40])]), 0.);
        let named = |s: &mut Scene| -> Vec<Vec<String>> { s.grid([20, 10, 160, 120], Some((4, 3))).iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect() };
        let g = named(&mut s);
        assert_eq!((g[0][0].as_str(), g[1][2].as_str(), g[2][3].as_str(), g[0][1].as_str()), ("blue", "green", "red", "white"));
        let free = vec!["white".to_string()];
        let w = way(&g, (0, 0), &|c| c == (3, 2), &free);
        assert_eq!(w.len(), 5, "{w:?}");
        assert!(way(&g, (0, 0), &|_| false, &free).len() == 1 && way(&g, (0, 0), &|c| c == (3, 2), &[]).is_empty());
        // What creeps on has its head where it came last.
        assert_eq!(s.newest("blue"), Some((0, 0)));
        s.see(picture(&[(20, 10, 80, 40, [30, 60, 200]), (140, 90, 40, 40, [220, 40, 40])]), 0.1);
        named(&mut s);
        assert_eq!((s.newest("blue"), s.newest("red"), s.newest("pink")), (Some((1, 0)), Some((3, 2)), None));
    }
    #[test]
    fn a_board_tells_how_many_cells_it_has() {
        let (w, h) = (300, 160);
        let img = |f: &dyn Fn(usize, usize) -> [u8; 3]| Rgb { w, h, px: (0..w * h).flat_map(|i| f(i % w, i / w)).collect() };
        // Two shades in turn, 12 by 6 cells of 20, from 30,20 on.
        let shades = img(&|x, y| if !(30..270).contains(&x) || !(20..140).contains(&y) { [20; 3] } else if ((x - 30) / 20 + (y - 20) / 20) % 2 == 0 { [90, 160, 60] } else { [100, 172, 70] });
        // Thin lines, 8 by 4 cells of 30.
        let lines = img(&|x, y| if (30..270).contains(&x) && (20..140).contains(&y) && ((x - 30) % 30 == 0 || (y - 20) % 30 == 0) { [200; 3] } else { [240; 3] });
        // Nothing but a creature of three cells of 20 and its food, two pixels smaller than the cell.
        let bare = img(&|x, y| { let (c, r) = (x.wrapping_sub(30) / 20, y.wrapping_sub(20) / 20); let inside = x >= 30 && y >= 20 && (x - 30) % 20 >= 1 && (x - 30) % 20 < 19 && (y - 20) % 20 >= 1 && (y - 20) % 20 < 19; if inside && r == 3 && (4..7).contains(&c) { [40, 90, 210] } else if inside && (c, r) == (9, 1) { [220, 40, 40] } else { [230, 240, 225] } });
        for (img, size) in [(&shades, (12, 6)), (&lines, (8, 4)), (&bare, (12, 6))] {
            let found = cells(img, [30, 20, 240, 120]);
            assert!(found.is_some_and(|f| f.0 == size && f.1 > 0.6), "{found:?} is not {size:?}");
        }
        // Given a little beside, and with a wrong number of cells: the board itself tells.
        let mut s = Scene::default();
        s.see(shades, 0.);
        let g = s.grid([33, 22, 238, 118], Some((10, 10)));
        assert_eq!((g.len(), g[0].len()), (6, 12));
        assert!(cells(&img(&|_, _| [9; 3]), [30, 20, 240, 120]).is_none_or(|f| f.1 < 0.1));
    }
    #[test]
    fn colours_have_everyday_names() {
        for (c, name) in [([0, 0, 0], "black"), ([255; 3], "white"), ([128; 3], "grey"), ([220, 30, 30], "red"), ([240, 130, 20], "orange"), ([250, 230, 40], "yellow"),
            ([40, 160, 60], "green"), ([40, 200, 220], "cyan"), ([50, 90, 220], "blue"), ([140, 60, 200], "purple"), ([250, 170, 190], "pink"), ([120, 70, 30], "brown")] {
            assert_eq!(kind(c), name, "{c:?}");
            assert!(of_colour(name)(c) && of_colour(&hex(c))(c));
        }
        assert!(of_colour("dark green")([20, 90, 30]) && !of_colour("#ff0000")([0, 0, 255]));
    }
    #[test]
    fn the_one_that_a_key_moves_is_found() {
        let seen = |y, x| { let mut s = Scene::default(); s.see(picture(&[(20, y, 10, 40, [30, 60, 200]), (270, 40, 10, 40, [30, 60, 200]), (x, 60, 12, 12, [220, 40, 40])]), 0.); s.things().to_vec() };
        let (one, by) = answers(&seen(40, 100), &seen(75, 130), true, 0.).unwrap();
        assert_eq!((one.area, by), ([20, 75, 10, 40], 35.));
        assert!(answers(&seen(40, 100), &seen(40, 100), true, 0.).is_none());
    }
}
