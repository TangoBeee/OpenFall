//! Draws what egui hands out by hand, without any graphics driver. Windows shows Openfall's windows this way:
//! some drivers turn a see-through window black, or the whole screen with it.
use egui::{epaint::Primitive, Color32, Pos2, TextureId, TexturesDelta};
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use std::collections::HashMap;

/// One picture: letters or an image, its colours already multiplied by how much they cover.
struct Sheet { wide: usize, high: usize, dots: Vec<[u8; 4]>, changes: u64, letters: bool }
impl Sheet {
    /// The colour between the four dots around this place.
    fn at(&self, u: f32, v: f32) -> [f32; 4] {
        let (x, y) = ((u * self.wide as f32 - 0.5).clamp(0., (self.wide - 1) as f32), (v * self.high as f32 - 0.5).clamp(0., (self.high - 1) as f32));
        let (i, j) = (x as usize, y as usize);
        let (a, b) = (x - i as f32, y - j as f32);
        let get = |x: usize, y: usize| self.dots[y.min(self.high - 1) * self.wide + x.min(self.wide - 1)];
        // Letters lie dot on dot nearly always.
        if a < 0.004 && b < 0.004 { return get(i, j).map(f32::from); }
        let (p, q, r, s) = (get(i, j), get(i + 1, j), get(i, j + 1), get(i + 1, j + 1));
        std::array::from_fn(|c| {
            let (top, low) = (p[c] as f32 * (1. - a) + q[c] as f32 * a, r[c] as f32 * (1. - a) + s[c] as f32 * a);
            top * (1. - b) + low * b
        })
    }
}

/// All pictures that are in use.
#[derive(Default)]
pub(crate) struct Sheets { all: HashMap<TextureId, Sheet>, /// Counts the changes.
    pub changes: u64 }
impl Sheets {
    pub fn take(&mut self, delta: &TexturesDelta) {
        for (id, d) in &delta.set {
            let [w, h] = d.image.size();
            let dots: Vec<[u8; 4]> = match &d.image {
                egui::ImageData::Color(i) => i.pixels.iter().map(Color32::to_array).collect(),
                egui::ImageData::Font(f) => f.srgba_pixels(None).map(|c| c.to_array()).collect(),
            };
            if w == 0 || h == 0 || dots.len() != w * h { continue; }
            self.changes += 1;
            match d.pos {
                None => { self.all.insert(*id, Sheet { wide: w, high: h, dots, changes: self.changes, letters: matches!(d.image, egui::ImageData::Font(_)) }); }
                Some([x0, y0]) => if let Some(s) = self.all.get_mut(id) {
                    if x0 + w > s.wide || y0 + h > s.high { continue; }
                    for y in 0..h { let to = (y0 + y) * s.wide + x0; s.dots[to..to + w].copy_from_slice(&dots[y * w..(y + 1) * w]); }
                    s.changes = self.changes;
                }
            }
        }
    }
    /// Only after the frame that still uses them.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn free(&mut self, delta: &TexturesDelta) { for id in &delta.free { self.all.remove(id); } }
}

/// The dots of a window, or of the part of it that begins at `from`: blue, green, red, cover, as Windows wants them.
pub(crate) struct Paper<'a> { pub dots: &'a mut [[u8; 4]], pub row: usize, pub wide: usize, pub high: usize, pub from: [i32; 2] }

/// Where something is drawn: left, top, right, bottom in dots.
pub(crate) fn bounds(parts: &[egui::ClippedPrimitive], k: f32, [wide, high]: [i32; 2]) -> Option<[i32; 4]> {
    let mut all: Option<[i32; 4]> = None;
    for part in parts {
        let Primitive::Mesh(m) = &part.primitive else { continue };
        if m.indices.is_empty() { continue; }
        let r = (m.calc_bounds().intersect(part.clip_rect) * k).expand(1.);
        if !r.is_positive() { continue; }
        let one = [(r.left().floor() as i32).max(0), (r.top().floor() as i32).max(0), (r.right().ceil() as i32).min(wide), (r.bottom().ceil() as i32).min(high)];
        if one[0] >= one[2] || one[1] >= one[3] { continue; }
        all = Some(all.map_or(one, |a| [a[0].min(one[0]), a[1].min(one[1]), a[2].max(one[2]), a[3].max(one[3])]));
    }
    all
}

/// Does this look the same as what is already there?
pub(crate) fn same(a: &[egui::ClippedPrimitive], b: &[egui::ClippedPrimitive]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.clip_rect == b.clip_rect && match (&a.primitive, &b.primitive) {
        (Primitive::Mesh(a), Primitive::Mesh(b)) => a == b,
        _ => false,
    })
}

/// Remembers what lies on each small square of a window. Only squares on which something is new are painted again, and
/// several rows of them at the same time: that is what keeps a big window smooth without a graphics driver.
#[derive(Default)]
pub(crate) struct Tiles { all: Vec<u64>, of: (usize, usize, [i32; 2], u32) }
const TILE: usize = 32;
/// Stirs a number into what came before it.
fn mixed(before: u64, new: u64) -> u64 { let x = (before.rotate_left(23) ^ new).wrapping_mul(0x9E37_79B9_7F4A_7C15); x ^ x >> 29 }
/// One triangle: where it is, and what it belongs to.
struct Piece { area: [i32; 4], part: usize, at: usize }
impl Tiles {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn forget(&mut self) { self.all.clear(); }
    /// Brings the dots from the last picture to this one. Says how many squares were painted.
    pub fn paint(&mut self, paper: Paper<'_>, ground: [u8; 4], parts: &[egui::ClippedPrimitive], sheets: &Sheets, k: f32) -> usize {
        let Paper { dots, row, wide, high, from } = paper;
        if wide == 0 || high == 0 { return 0; }
        let (across, down) = (wide.div_ceil(TILE), high.div_ceil(TILE));
        let mut pieces = Vec::new();
        let mut now = vec![0u64; across * down];
        for (n, part) in parts.iter().enumerate() {
            let Primitive::Mesh(m) = &part.primitive else { continue };
            let Some(sheet) = sheets.all.get(&m.texture_id) else { continue };
            let kind = match m.texture_id { TextureId::Managed(n) => 2 * n, TextureId::User(n) => 2 * n + 1 };
            let clip = part.clip_rect * k;
            let clip = [(clip.left().round() as i32 - from[0]).max(0), (clip.top().round() as i32 - from[1]).max(0), (clip.right().round() as i32 - from[0]).min(wide as i32), (clip.bottom().round() as i32 - from[1]).min(high as i32)];
            if clip[0] >= clip[2] || clip[1] >= clip[3] { continue; }
            for (at, t) in m.indices.chunks_exact(3).enumerate() {
                let v = [t[0], t[1], t[2]].map(|i| m.vertices[i as usize]);
                let edge = |f: fn(&Pos2) -> f32, least: bool| { let all = v.iter().map(|v| f(&v.pos) * k); if least { all.fold(f32::MAX, f32::min).floor() as i32 } else { all.fold(f32::MIN, f32::max).ceil() as i32 + 1 } };
                let area = [(edge(|p| p.x, true) - from[0]).max(clip[0]), (edge(|p| p.y, true) - from[1]).max(clip[1]), (edge(|p| p.x, false) - from[0]).min(clip[2]), (edge(|p| p.y, false) - from[1]).min(clip[3])];
                if area[0] >= area[2] || area[1] >= area[3] { continue; }
                let two = |a: u32, b: u32| (a as u64) << 32 | b as u64;
                let mut own = mixed(mixed(kind, sheet.changes), two(area[0] as u32, area[1] as u32));
                own = mixed(own, two(area[2] as u32, area[3] as u32));
                for v in &v { own = mixed(mixed(mixed(own, two(v.pos.x.to_bits(), v.pos.y.to_bits())), two(v.uv.x.to_bits(), v.uv.y.to_bits())), u32::from_ne_bytes(v.color.to_array()) as u64); }
                for y in area[1] as usize / TILE..=(area[3] as usize - 1) / TILE { for x in area[0] as usize / TILE..=(area[2] as usize - 1) / TILE { let one = &mut now[y * across + x]; *one = mixed(*one, own); } }
                pieces.push(Piece { area, part: n, at });
            }
        }
        let of = (wide, high, from, k.to_bits());
        let fresh = self.of != of || self.all.len() != now.len();
        let mut count = 0;
        // For each row of squares the stretches that are new.
        let mut work: Vec<(usize, Vec<(usize, usize)>, &mut [[u8; 4]])> = Vec::new();
        for (y, line) in dots.chunks_mut(row * TILE).take(down).enumerate() {
            let mut runs: Vec<(usize, usize)> = Vec::new();
            for x in 0..across {
                if !fresh && self.all[y * across + x] == now[y * across + x] { continue; }
                count += 1;
                match runs.last_mut() { Some(r) if r.1 == x => r.1 = x + 1, _ => runs.push((x, x + 1)) }
            }
            if !runs.is_empty() { work.push((y, runs, line)); }
        }
        (self.all, self.of) = (now, of);
        if work.is_empty() { return 0; }
        let paint = |(y, runs, line): (usize, Vec<(usize, usize)>, &mut [[u8; 4]])| for (a, b) in runs {
            let (left, right) = (a * TILE, (b * TILE).min(wide));
            let (top, low) = (y * TILE, ((y + 1) * TILE).min(high));
            let mut paper = Paper { dots: &mut line[left..], row, wide: right - left, high: low - top, from: [from[0] + left as i32, from[1] + top as i32] };
            paper.clear(ground);
            let mut last = None;
            for p in &pieces {
                if p.area[2] <= left as i32 || p.area[0] >= right as i32 || p.area[3] <= top as i32 || p.area[1] >= low as i32 { continue; }
                let Primitive::Mesh(m) = &parts[p.part].primitive else { continue };
                if last.is_none_or(|(n, _, _)| n != p.part) { last = sheets.all.get(&m.texture_id).and_then(|s| Some((p.part, s, paper.clip(&parts[p.part], k)?))); }
                let Some((n, sheet, clip)) = last else { continue };
                if n != p.part { continue; }
                let t = &m.indices[p.at * 3..p.at * 3 + 3];
                paper.corner(m, [t[0] as usize, t[1] as usize, t[2] as usize], sheet, clip, k);
            }
        };
        // A few squares are done sooner than other threads begin.
        let hands = if count < 24 { 1 } else { std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8).min(work.len()) };
        if hands == 1 { work.into_iter().for_each(paint); return count; }
        let work = std::sync::Mutex::new(work);
        std::thread::scope(|s| for _ in 0..hands { s.spawn(|| loop { let Some(one) = work.lock().ok().and_then(|mut w| w.pop()) else { return }; paint(one); }); });
        count
    }
}

/// Places are counted in 256ths of a dot, so that neighbours share an edge exactly and no dot is painted twice.
const FINE: f32 = 256.;

impl Paper<'_> {
    pub fn clear(&mut self, color: [u8; 4]) { for y in 0..self.high { self.dots[y * self.row..y * self.row + self.wide].fill(color); } }

    /// Where on this paper a part may be seen.
    fn clip(&self, part: &egui::ClippedPrimitive, k: f32) -> Option<[i32; 4]> {
        let clip = part.clip_rect * k;
        let [fx, fy] = self.from;
        let clip = [
            (clip.left().round() as i32 - fx).max(0), (clip.top().round() as i32 - fy).max(0),
            (clip.right().round() as i32 - fx).min(self.wide as i32), (clip.bottom().round() as i32 - fy).min(self.high as i32),
        ];
        (clip[0] < clip[2] && clip[1] < clip[3]).then_some(clip)
    }

    /// All of it, one after the other.
    #[cfg(test)]
    pub fn draw(&mut self, parts: &[egui::ClippedPrimitive], sheets: &Sheets, k: f32) {
        for part in parts {
            let Primitive::Mesh(m) = &part.primitive else { continue };
            let Some(sheet) = sheets.all.get(&m.texture_id) else { continue };
            let Some(clip) = self.clip(part, k) else { continue };
            for t in m.indices.chunks_exact(3) { self.corner(m, [t[0] as usize, t[1] as usize, t[2] as usize], sheet, clip, k); }
        }
    }

    fn corner(&mut self, m: &egui::Mesh, t: [usize; 3], sheet: &Sheet, clip: [i32; 4], k: f32) {
        let mut v = t.map(|i| m.vertices[i]);
        let from = egui::vec2(self.from[0] as f32, self.from[1] as f32);
        let place = |p: Pos2| { let p = p.to_vec2() * k - from; [(p.x * FINE).round() as i64, (p.y * FINE).round() as i64] };
        let mut p = v.map(|v| place(v.pos));
        let mut area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
        if area == 0 { return; }
        if area < 0 { v.swap(1, 2); p.swap(1, 2); area = -area; }
        let one = FINE as i64;
        let top = (p.iter().map(|p| p[1]).min().unwrap_or(0).div_euclid(one)).max(clip[1] as i64);
        let low = (p.iter().map(|p| p[1]).max().unwrap_or(0).div_euclid(one) + 1).min(clip[3] as i64);
        // Inside is where all three are at least nought. An edge belongs to the one below or to the right of it.
        let edges = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| {
            let (dx, dy) = (p[b][0] - p[a][0], p[b][1] - p[a][1]);
            let mine = dy < 0 || dy == 0 && dx > 0;
            (dx, dy, p[a], if mine { 0 } else { -1 })
        });
        let whole = area as f32;
        let flat = v[0].color == v[1].color && v[1].color == v[2].color;
        let plain = v[0].uv == v[1].uv && v[1].uv == v[2].uv;
        let ink = v.map(|v| v.color.to_array().map(f32::from));
        // Letters are handed out a little bold, which is right for light ones on black. Dark ones on white look heavy with
        // it where a point is only one dot, so they get their true weight there.
        let thin = (sheet.letters && !plain && k < 2. && ink[0][3] > 0.).then(|| (1. + 0.7 * (2. - k).min(1.), (ink[0][0] + ink[0][1] + ink[0][2]) * 255. / ink[0][3]));
        let solid = plain.then(|| sheet.at(v[0].uv.x, v[0].uv.y));
        for y in top..low {
            let cy = y * one + one / 2;
            // Edge k at the middle of dot x: base - dy * x * one.
            let (mut a, mut b) = (clip[0] as i64, clip[2] as i64);
            let mut base = [0i64; 3];
            for (i, (dx, dy, at, bias)) in edges.iter().enumerate() {
                base[i] = dx * (cy - at[1]) - dy * (one / 2 - at[0]);
                let (at_nought, step) = (base[i] + bias, -dy * one);
                match step {
                    0 => if at_nought < 0 { b = a; },
                    s if s > 0 => a = a.max((-at_nought).div_euclid(s) + i64::from((-at_nought).rem_euclid(s) != 0)),
                    s => b = b.min(at_nought.div_euclid(-s) + 1),
                }
            }
            if a >= b { continue; }
            let line = &mut self.dots[y as usize * self.row + a as usize..y as usize * self.row + b as usize];
            // How much each corner counts at the first dot, and how that changes from dot to dot.
            let share = |i: usize| ((base[i] - edges[i].1 * one * a) as f32 / whole, (-edges[i].1 * one) as f32 / whole);
            let w = [share(0), share(1), share(2)];
            let mix = |f: &dyn Fn(usize) -> f32| ((0..3).map(|i| w[i].0 * f(i)).sum::<f32>(), (0..3).map(|i| w[i].1 * f(i)).sum::<f32>());
            match (flat, solid) {
                (true, Some(t)) => {
                    let c: [u8; 4] = std::array::from_fn(|c| (ink[0][c] * t[c] / 255. + 0.5) as u8);
                    if c == [0; 4] { continue; }
                    if c[3] == 255 { line.fill([c[2], c[1], c[0], 255]); } else { for d in line { over(d, c); } }
                }
                (_, Some(t)) => {
                    let c: [(f32, f32); 4] = std::array::from_fn(|c| { let (at, step) = mix(&|i| ink[i][c]); (at * t[c] / 255., step * t[c] / 255.) });
                    for (n, d) in line.iter_mut().enumerate() { over(d, std::array::from_fn(|i| (c[i].0 + c[i].1 * n as f32 + 0.5) as u8)); }
                }
                _ => {
                    let (u, vv) = (mix(&|i| v[i].uv.x), mix(&|i| v[i].uv.y));
                    let c: [(f32, f32); 4] = std::array::from_fn(|c| if flat { (ink[0][c], 0.) } else { mix(&|i| ink[i][c]) });
                    for (n, d) in line.iter_mut().enumerate() {
                        let n = n as f32;
                        let mut t = sheet.at(u.0 + u.1 * n, vv.0 + vv.1 * n);
                        if t[3] == 0. { continue; }
                        if let Some((power, _)) = thin.filter(|(_, own)| t[3] < 255. && d[3] == 255 && d[0] as f32 + d[1] as f32 + d[2] as f32 > *own) { t = [255. * (t[3] / 255.).powf(power); 4]; }
                        over(d, std::array::from_fn(|i| ((c[i].0 + c[i].1 * n) * t[i] / 255. + 0.5) as u8));
                    }
                }
            }
        }
    }
}

/// Lays a colour (red, green, blue, cover) over a dot. No colour is ever stronger than what it covers: Windows draws that wrong.
#[inline]
fn over(dot: &mut [u8; 4], c: [u8; 4]) {
    let rest = 255 - c[3] as u32;
    let mix = |under: u8, own: u8| { let n = under as u32 * rest + 127; (own as u32 + (n + (n >> 8) + 1 >> 8)).min(255) as u8 };
    let cover = mix(dot[3], c[3]);
    *dot = [mix(dot[0], c[2]).min(cover), mix(dot[1], c[1]).min(cover), mix(dot[2], c[0]).min(cover), cover];
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Rect};

    fn sheets() -> Sheets {
        let mut s = Sheets::default();
        s.all.insert(TextureId::default(), Sheet { wide: 2, high: 1, dots: vec![[255; 4], [0; 4]], changes: 0, letters: false });
        s
    }
    fn part(mesh: egui::Mesh) -> egui::ClippedPrimitive { egui::ClippedPrimitive { clip_rect: Rect::from_min_size(Pos2::ZERO, vec2(100., 100.)), primitive: Primitive::Mesh(mesh) } }
    fn paint(parts: &[egui::ClippedPrimitive], wide: usize, high: usize, from: [i32; 2]) -> Vec<[u8; 4]> {
        let mut dots = vec![[0; 4]; wide * high];
        Paper { dots: &mut dots, row: wide, wide, high, from }.draw(parts, &sheets(), 1.);
        dots
    }

    #[test]
    fn a_half_clear_field_is_painted_once_everywhere() {
        let mut m = egui::Mesh::default();
        m.add_colored_rect(Rect::from_min_size(pos2(1., 1.), vec2(7., 5.)), Color32::from_rgba_premultiplied(100, 50, 20, 128));
        let dots = paint(&[part(m)], 10, 8, [0, 0]);
        for y in 0..8 { for x in 0..10 {
            let inside = (1..8).contains(&x) && (1..6).contains(&y);
            assert_eq!(dots[y * 10 + x], if inside { [20, 50, 100, 128] } else { [0; 4] }, "{x} {y}");
        } }
    }

    #[test]
    fn a_fan_of_corners_leaves_no_gap_and_no_seam() {
        // A round field of many corners around one middle, turned both ways.
        for way in [1., -1.] {
            let mut m = egui::Mesh::default();
            let c = Color32::from_rgba_premultiplied(60, 60, 60, 120);
            m.colored_vertex(pos2(20.3, 20.7), c);
            for i in 0..23 { let a = way * i as f32 / 23. * std::f32::consts::TAU; m.colored_vertex(pos2(20.3 + 15. * a.cos(), 20.7 + 15. * a.sin()), c); }
            for i in 0..23 { m.add_triangle(0, 1 + i, 1 + (i + 1) % 23); }
            let dots = paint(&[part(m)], 40, 40, [0, 0]);
            for y in 0..40 { for x in 0..40 {
                let far = pos2(x as f32 + 0.5, y as f32 + 0.5).distance(pos2(20.3, 20.7));
                let d = dots[y * 40 + x];
                if far < 14.5 { assert_eq!(d, [60, 60, 60, 120], "{x} {y}"); }
                if far > 15.1 { assert_eq!(d, [0; 4], "{x} {y}"); }
            } }
        }
    }

    #[test]
    fn a_part_of_the_window_shows_what_lies_there() {
        let mut m = egui::Mesh::default();
        m.add_colored_rect(Rect::from_min_size(pos2(50., 40.), vec2(4., 3.)), Color32::RED);
        let all = [part(m)];
        assert_eq!(bounds(&all, 1., [100, 100]), Some([49, 39, 55, 44]));
        let dots = paint(&all, 6, 5, [49, 39]);
        assert_eq!(dots.iter().filter(|d| **d == [0, 0, 255, 255]).count(), 12);
        assert_eq!((dots[0], dots[7]), ([0; 4], [0, 0, 255, 255]));
        assert_eq!(bounds(&[], 1., [100, 100]), None);
    }

    #[test]
    fn the_same_picture_is_known_again() {
        let mut m = egui::Mesh::default();
        m.add_colored_rect(Rect::from_min_size(pos2(1., 1.), vec2(4., 3.)), Color32::RED);
        let a = [part(m.clone())];
        assert!(same(&a, &[part(m.clone())]));
        m.vertices[0].color = Color32::BLUE;
        assert!(!same(&a, &[part(m)]) && !same(&a, &[]));
    }

    #[test]
    fn only_what_is_new_is_painted_and_it_looks_as_if_all_were() {
        let (wide, high) = (300, 200);
        let dot = |x: f32, y: f32, c: Color32| { let mut m = egui::Mesh::default(); m.add_colored_rect(Rect::from_min_size(pos2(x, y), vec2(21.5, 17.3)), c); egui::ClippedPrimitive { clip_rect: Rect::from_min_size(Pos2::ZERO, vec2(290., 190.)), primitive: Primitive::Mesh(m) } };
        let half = Color32::from_rgba_premultiplied(90, 20, 60, 130);
        let mut tiles = Tiles::default();
        let mut kept = vec![[0; 4]; wide * high];
        let mut counts = vec![];
        for x in [10.2, 13.9, 13.9, 240.] {
            let parts = [dot(3., 3., Color32::WHITE), dot(x, 60.4, half), dot(100., 150., half), dot(110., 155., Color32::RED)];
            counts.push(tiles.paint(Paper { dots: &mut kept, row: wide, wide, high, from: [0, 0] }, [9, 9, 9, 255], &parts, &sheets(), 1.));
            let mut whole = vec![[0; 4]; wide * high];
            let mut paper = Paper { dots: &mut whole, row: wide, wide, high, from: [0, 0] };
            paper.clear([9, 9, 9, 255]);
            paper.draw(&parts, &sheets(), 1.);
            assert!(kept == whole, "{x}");
        }
        assert_eq!((counts[0], counts[2]), (70, 0));
        assert!(counts[1] < 7 && counts[3] < 10, "{counts:?}");
    }

    #[test]
    fn a_colour_is_never_stronger_than_its_cover() {
        let mut d = [0; 4];
        over(&mut d, [200, 10, 0, 0]);
        assert_eq!(d, [0; 4]);
        over(&mut d, [255, 255, 255, 255]);
        over(&mut d, [0, 0, 0, 128]);
        assert_eq!(d, [127, 127, 127, 255]);
    }
}
