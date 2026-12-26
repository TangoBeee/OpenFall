//! What code can see in a picture without a model: colours, shapes, free lanes and motion.
use crate::capture::shot::Rgb;
pub type Area = [usize; 4];

/// Clip before adding offsets so even oversized requests are harmless.
pub fn within(img: &Rgb, [x, y, w, h]: Area) -> Area {
    let x = x.min(img.w);
    let y = y.min(img.h);
    [x, y, w.min(img.w - x), h.min(img.h - y)]
}
fn region(i: &Rgb, a: Area) -> Area {
    if i.w == 0 || i.h == 0 || i.h > i.px.len() / 3 / i.w {
        [0; 4]
    } else {
        within(i, a)
    }
}
#[inline]
pub fn pixel(i: &Rgb, x: usize, y: usize) -> [u8; 3] {
    let n = (y * i.w + x) * 3;
    [i.px[n], i.px[n + 1], i.px[n + 2]]
}
pub fn luma([r, g, b]: [u8; 3]) -> f64 {
    (77. * r as f64 + 150. * g as f64 + 29. * b as f64) / 256.
}

pub fn colour(name: &str) -> Option<[u8; 3]> {
    let name = name.trim().to_ascii_lowercase();
    let value: u32 = match name.as_str() {
        "black" => 0,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "blue" => 255,
        "yellow" => 0xffff00,
        "orange" => 0xffa500,
        "purple" => 0x800080,
        "pink" => 0xffc0cb,
        "brown" => 0xa52a2a,
        "gray" | "grey" => 0x808080,
        "dark grey" | "dark gray" => 0xa9a9a9,
        "light grey" | "light gray" => 0xd3d3d3,
        "silver" => 0xc0c0c0,
        "gold" => 0xffd700,
        "dark red" => 0x8b0000,
        "light blue" => 0xadd8e6,
        "dark blue" => 0x00008b,
        "dark green" => 0x006400,
        "light green" => 0x90ee90,
        "lime" => 0x00ff00,
        "cyan" | "aqua" => 0xffff,
        "magenta" | "fuchsia" => 0xff00ff,
        "navy" => 128,
        "teal" => 0x008080,
        "olive" => 0x808000,
        "maroon" => 0x800000,
        "violet" => 0xee82ee,
        "indigo" => 0x4b0082,
        "beige" => 0xf5f5dc,
        "turquoise" => 0x40e0d0,
        "coral" => 0xff7f50,
        s => {
            let hex = s.strip_prefix('#').unwrap_or(s);
            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let n = u32::from_str_radix(hex, 16).ok()?;
            match hex.len() {
                6 => n,
                3 => ((n & 0xf00) << 8 | (n & 240) << 4 | n & 15) * 17,
                _ => return None,
            }
        }
    };
    let [_, r, g, b] = value.to_be_bytes();
    Some([r, g, b])
}
/// Weight green more heavily because it contributes most to brightness.
pub fn like(a: [u8; 3], b: [u8; 3], tolerance: f64) -> bool {
    let [r, g, b] = [0, 1, 2].map(|k| {
        let d = a[k] as i32 - b[k] as i32;
        d * d
    });
    (3 * r + 5 * g + 2 * b) as f64 <= 650250. * tolerance.clamp(0., 1.).powi(2)
}
pub fn share(img: &Rgb, area: Area, colour: [u8; 3], tolerance: f64) -> f64 {
    let [x, y, w, h] = region(img, area);
    let mut count = 0;
    for j in y..y + h {
        for i in x..x + w {
            count += like(pixel(img, i, j), colour, tolerance) as usize
        }
    }
    count as f64 / (w * h).max(1) as f64
}
/// Sample large backgrounds to keep the histogram cheap.
pub fn backdrop(img: &Rgb, area: Area) -> [u8; 3] {
    let [x, y, w, h] = region(img, area);
    let mut bins = vec![[0usize; 4]; 4096];
    let step = ((w * h / 50000) as f64).sqrt() as usize + 1;
    for j in (y..y + h).step_by(step) {
        for i in (x..x + w).step_by(step) {
            let [r, g, b] = pixel(img, i, j).map(usize::from);
            let bin = &mut bins[(r >> 4) * 256 + (g >> 4) * 16 + (b >> 4)];
            bin[0] += 1;
            bin[1] += r;
            bin[2] += g;
            bin[3] += b;
        }
    }
    let bin = bins
        .iter()
        .max_by_key(|b| b[0])
        .copied()
        .unwrap_or_default();
    [1, 2, 3].map(|i| (bin[i] / bin[0].max(1)) as u8)
}
#[derive(Debug, Clone, Copy)]
pub struct Blob {
    pub x: f64,
    pub y: f64,
    pub area: Area,
    pub size: usize,
}
/// Flood through diagonals so small holes don't break a shape. Without `floors`, lines that run along
/// more than a third of the area are left out: a ground would join all that stands on it.
pub fn blobs(img: &Rgb, area: Area, is: impl Fn([u8; 3]) -> bool, min: usize, floors: bool) -> Vec<Blob> {
    let [x, y, w, h] = region(img, area);
    let mut mask = vec![false; (w + 2) * (h + 2)];
    let pitch = w + 2;
    for j in 0..h {
        let row = (j + 1) * pitch + 1;
        let mut run = 0;
        for i in 0..=w {
            if i < w && is(pixel(img, x + i, y + j)) {
                mask[row + i] = true;
                run += 1;
            } else {
                if !floors && run * 10 > w * 3 { mask[row + i - run..row + i].fill(false); }
                run = 0;
            }
        }
    }
    let mut stack = Vec::new();
    let mut out = Vec::new();
    for start in pitch..mask.len() - pitch {
        if !mask[start] {
            continue;
        }
        stack.push(start);
        let (mut sx, mut sy, mut n) = (0., 0., 0);
        let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
        // Visit a whole row span at once so solid regions need very little stack.
        while let Some(p) = stack.pop() {
            if !mask[p] {
                continue;
            }
            let mut left = p;
            while mask[left - 1] {
                left -= 1
            }
            let mut right = p;
            while mask[right + 1] {
                right += 1
            }
            mask[left..=right].fill(false);
            let i = left % pitch - 1;
            let j = left / pitch - 1;
            let count = right - left + 1;
            let end = i + count - 1;
            n += count;
            sx += (i + end) as f64 * count as f64 / 2.;
            sy += j as f64 * count as f64;
            l = l.min(i);
            r = r.max(end);
            t = t.min(j);
            b = b.max(j);
            for from in [left - pitch - 1, left + pitch - 1] {
                let mut prev = false;
                for (k, &hit) in mask[from..from + count + 2].iter().enumerate() {
                    if hit && !prev {
                        stack.push(from + k)
                    }
                    prev = hit;
                }
            }
        }
        if n >= min {
            let pos = out.partition_point(|v: &Blob| v.size >= n);
            if pos < 64 {
                out.insert(
                    pos,
                    Blob {
                        x: x as f64 + sx / n as f64,
                        y: y as f64 + sy / n as f64,
                        area: [x + l, y + t, r - l + 1, b - t + 1],
                        size: n,
                    },
                );
                out.truncate(64)
            }
        }
    }
    out
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}
pub fn ahead(img: &Rgb, lane: Area, near: Side, tolerance: f64) -> Option<usize> {
    let [x, y, w, h] = region(img, lane);
    let bg = backdrop(img, lane);
    let horizontal = matches!(near, Side::Left | Side::Right);
    let (depth, width) = if horizontal { (w, h) } else { (h, w) };
    let mut prev = false;
    for d in 0..depth {
        let p = if matches!(near, Side::Right | Side::Bottom) {
            depth - 1 - d
        } else {
            d
        };
        let mut n = 0;
        for k in 0..width {
            let (i, j) = if horizontal { (p, k) } else { (k, p) };
            n += !like(pixel(img, x + i, y + j), bg, tolerance) as usize;
        }
        let hit = n as f64 >= 0.12 * width as f64 && n > 0;
        if hit && prev {
            return Some(d - 1);
        }
        prev = hit
    }
    None
}
pub fn changed(a: &Rgb, b: &Rgb, area: Area) -> f64 {
    if (a.w, a.h) != (b.w, b.h) {
        return 1.;
    }
    let [x, y, w, h] = region(b, region(a, area));
    let mut count = 0;
    for j in y..y + h {
        for i in x..x + w {
            count += ((luma(pixel(a, i, j)) - luma(pixel(b, i, j))).abs() > 24.) as usize;
        }
    }
    count as f64 / (w * h).max(1) as f64
}
#[derive(Debug)]
pub struct Shift {
    pub dx: f64,
    pub dy: f64,
    pub sure: f64,
}

/// Subtract both means so a brightness change doesn't look like motion.
#[derive(Default)]
struct Corr {
    a: f64,
    b: f64,
    aa: f64,
    bb: f64,
    ab: f64,
    n: f64,
}
impl Corr {
    fn add(&mut self, a: f64, b: f64) {
        self.a += a;
        self.b += b;
        self.aa += a * a;
        self.bb += b * b;
        self.ab += a * b;
        self.n += 1.
    }
    fn score(self) -> f64 {
        let v = (self.n * self.aa - self.a * self.a) * (self.n * self.bb - self.b * self.b);
        if v > 0. {
            ((self.n * self.ab - self.a * self.b) / v.sqrt()).clamp(-1., 1.)
        } else {
            -1.
        }
    }
}
/// Keep several candidates so repetitive details can be resolved at finer scales.
fn keep(best: &mut Vec<(f64, isize, isize)>, s: f64, x: isize, y: isize) {
    if best.len() == 16 && s <= best[15].0 {
        return;
    }
    let k = best.partition_point(|v| v.0 >= s);
    if !best.contains(&(s, x, y)) {
        best.insert(k, (s, x, y));
        best.truncate(16)
    }
}
pub fn shift(a: &Rgb, b: &Rgb, area: Area) -> Option<Shift> {
    if (a.w, a.h) != (b.w, b.h) {
        return None;
    }
    let [x, y, w, h] = region(b, region(a, area));
    if w * h < 4 {
        return None;
    }
    // Average before decimating so a one-pixel offset still matches noisy texture.
    let mut width = w;
    let mut height = h;
    let mut levels = Vec::new();
    let mut pixels: Vec<[u16; 2]> = Vec::new();
    let source = |i: usize, j: usize| {
        [a, b].map(|img| {
            let [r, g, b] = pixel(img, x + i, y + j).map(u16::from);
            77 * r + 150 * g + 29 * b
        })
    };
    while width.max(height) > 64 && width.min(height) >= 4 {
        let mut small = Vec::with_capacity((width / 2) * (height / 2));
        for j in 0..height / 2 {
            for i in 0..width / 2 {
                let get = |u, v| {
                    if pixels.is_empty() {
                        source(u, v)
                    } else {
                        pixels[v * width + u]
                    }
                };
                let left = 2 * i;
                let top = 2 * j;
                let tl = get(left, top);
                let tr = get(left + 1, top);
                let bl = get(left, top + 1);
                let br = get(left + 1, top + 1);
                small.push([0, 1].map(|c| {
                    ((tl[c] as u32 + tr[c] as u32 + bl[c] as u32 + br[c] as u32) / 4) as u16
                }));
            }
        }
        levels.push((pixels, width, height));
        pixels = small;
        width /= 2;
        height /= 2;
    }
    levels.push((pixels, width, height));
    let mut best = Vec::new();
    for (level, (pixels, w, h)) in levels.into_iter().enumerate().rev() {
        let mx = (w as f64 * 0.45) as isize + isize::from(level > 0);
        let my = (h as f64 * 0.45) as isize + isize::from(level > 0);
        let stride = (w.max(h) / if level == 0 { 64 } else { 28 }).max(1);
        let old = std::mem::take(&mut best);
        let mut scan = |dx: isize, dy: isize| {
            if dx.abs() > mx || dy.abs() > my || best.iter().any(|&(_, i, j)| i == dx && j == dy) {
                return;
            }
            let mut c = Corr::default();
            let offset = dy * w as isize + dx;
            for j in ((-dy).max(0) as usize..h - dy.max(0) as usize).step_by(stride) {
                for i in ((-dx).max(0) as usize..w - dx.max(0) as usize).step_by(stride) {
                    if level == 0 {
                        c.add(
                            luma(pixel(a, x + i, y + j)),
                            luma(pixel(
                                b,
                                x + (i as isize + dx) as usize,
                                y + (j as isize + dy) as usize,
                            )),
                        );
                    } else {
                        let n = j * w + i;
                        c.add(
                            pixels[n][0] as f64,
                            pixels[(n as isize + offset) as usize][1] as f64,
                        );
                    }
                }
            }
            keep(&mut best, c.score(), dx, dy)
        };
        scan(0, 0);
        if old.is_empty() {
            for j in -my..=my {
                for i in -mx..=mx {
                    scan(i, j)
                }
            }
        } else {
            for (_, i, j) in old {
                for v in -1..=1 {
                    for u in -1..=1 {
                        scan(2 * i + u, 2 * j + v)
                    }
                }
            }
        }
    }
    let &(s, dx, dy) = best.first()?;
    if s < 0.6 {
        return None;
    }
    let other = best
        .iter()
        .skip(1)
        .find(|v| (v.1 - dx).abs() > 2 || (v.2 - dy).abs() > 2)
        .map_or(0., |v| v.0);
    Some(Shift {
        dx: dx as f64,
        dy: dy as f64,
        sure: ((s - other) / (1.000001 - other)).clamp(0., 1.),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    const ALL: Area = [0, 0, usize::MAX, usize::MAX];
    fn pic(w: usize, h: usize, f: impl Fn(usize, usize) -> u8) -> Rgb {
        let mut px = Vec::new();
        for j in 0..h {
            for i in 0..w {
                px.extend([f(i, j); 3])
            }
        }
        Rgb { w, h, px }
    }
    #[test]
    fn empty_and_invalid() {
        for a in [
            Rgb::default(),
            Rgb {
                w: usize::MAX,
                h: 0,
                px: vec![],
            },
            Rgb {
                w: usize::MAX,
                h: usize::MAX,
                px: vec![1],
            },
        ] {
            assert_eq!(backdrop(&a, ALL), [0; 3]);
            assert_eq!(share(&a, ALL, [0; 3], f64::NAN), 0.);
            assert!(ahead(&a, ALL, Side::Left, 0.).is_none());
            assert!(shift(&a, &a, ALL).is_none());
            assert!(blobs(&a, ALL, |_| true, 0, true).is_empty());
        }
        let dots = pic(
            50,
            50,
            |x, y| if x % 3 == 0 && y % 3 == 0 { 255 } else { 0 },
        );
        assert_eq!(blobs(&dots, ALL, |v| v[0] > 0, 1, true).len(), 64);
        assert_eq!(ahead(&dots, ALL, Side::Left, 0.), None);
    }
    #[test]
    fn colours() {
        assert_eq!(colour("#e33"), Some([238, 51, 51]));
        assert_eq!(colour("#e03030"), colour("e03030"));
        assert_eq!(colour("GRAY"), colour("grey"));
        assert!(colour("λ").is_none());
        assert!(like([0; 3], [255; 3], 1.));
        assert!(!like([1; 3], [0; 3], 0.));
        let a = pic(4, 4, |x, _| if x == 0 { 255 } else { x as u8 });
        assert_eq!(within(&a, [usize::MAX; 4]), [4, 4, 0, 0]);
        assert_eq!(share(&a, ALL, [255; 3], 0.), 0.25);
        assert_eq!(backdrop(&a, ALL), [2; 3]);
        assert_eq!(changed(&a, &pic(4, 4, |_, _| 0), ALL), 0.25);
        assert_eq!(changed(&a, &Rgb::default(), ALL), 1.);
    }
    #[test]
    fn a_ground_does_not_join_what_stands_on_it() {
        let a = pic(60, 20, |x, y| if y == 15 || (9..15).contains(&y) && (x / 5 == 2 || x / 5 == 6) { 255 } else { 0 });
        let count = |floors| blobs(&a, ALL, |p| p[0] > 0, 20, floors).len();
        assert_eq!((count(true), count(false)), (1, 2));
    }
    #[test]
    fn shapes() {
        let a = pic(20, 20, |x, y| {
            if (5..9).contains(&x) && (6..10).contains(&y) && (x, y) != (6, 7) || x == y && x < 2 {
                255
            } else {
                0
            }
        });
        let b = blobs(&a, ALL, |p| p[0] > 0, 1, true);
        assert_eq!(
            (b.len(), b[0].area, b[0].size, b[1].size),
            (2, [5, 6, 4, 4], 15, 2)
        );
        for (side, d) in [
            (Side::Left, 5),
            (Side::Right, 11),
            (Side::Top, 6),
            (Side::Bottom, 10),
        ] {
            assert_eq!(ahead(&a, ALL, side, 0.1), Some(d))
        }
    }
    fn noise(x: usize, y: usize) -> u8 {
        let n = (x + 937 * y) as u32;
        ((n.wrapping_mul(2654435761) ^ (n.wrapping_mul(n.wrapping_rem(137))).wrapping_mul(734729))
            >> 25) as u8
    }
    #[test]
    fn matching() {
        let a = pic(48, 40, noise);
        let b = pic(48, 40, |x, y| noise((x + 43) % 48, (y + 3) % 40) + 60);
        let s = shift(&a, &b, ALL).unwrap();
        assert_eq!((s.dx, s.dy), (5., -3.));
        let p = pic(9, 8, |x, y| noise(x + 7, y + 11));
        assert!(shift(&p, &a, ALL).is_none());
        let flat = pic(5, 5, |_, _| 7);
        assert!(shift(&flat, &flat, ALL).is_none());
    }
    #[test]
    fn large_motion() {
        let a = pic(320, 200, noise);
        let b = pic(320, 200, |x, y| noise((x + 283) % 320, (y + 23) % 200) + 40);
        let s = shift(&a, &b, ALL).unwrap();
        assert_eq!((s.dx, s.dy), (37., -23.));
    }
    #[test]
    #[ignore]
    fn timing() {
        let a = pic(
            1280,
            800,
            |x, y| if x < 600 && y < 400 { noise(x, y) } else { 0 },
        );
        macro_rules! time {
            ($e:expr) => {{
                let t = std::time::Instant::now();
                let _ = std::hint::black_box($e);
                println!("{} {:?}", stringify!($e), t.elapsed())
            }};
        }
        time!(within(&a, ALL));
        time!(colour("red"));
        time!(like([0; 3], [1; 3], 0.1));
        time!(share(&a, ALL, [0; 3], 0.1));
        time!(backdrop(&a, ALL));
        time!(blobs(&a, ALL, |p| p[0] > 64, 2, true));
        time!(ahead(&a, ALL, Side::Right, 0.1));
        time!(changed(&a, &a, ALL));
        time!(shift(&a, &a, ALL));
    }
}
