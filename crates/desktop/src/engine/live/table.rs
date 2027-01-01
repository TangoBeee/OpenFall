//! Where the board of a game lies in a picture: a grid of equal squares around two places that were clicked.
//! What changes beside it, such as a clock, a speech bubble or a list of the moves, is no move.
use super::eyes::{self, Area};
use crate::capture::shot::Rgb;

#[derive(Clone, Debug, PartialEq)]
pub struct Table { pub area: Area, pub columns: usize, pub rows: usize }

/// No square of a board is smaller, in pixels of the picture.
const LEAST: usize = 14;
/// A letter for each colour of a piece.
const KINDS: [(char, &str); 12] = [('B', "black"), ('W', "white"), ('E', "grey"), ('R', "red"), ('O', "orange"), ('Y', "yellow"), ('G', "green"), ('C', "cyan"), ('U', "blue"), ('P', "purple"), ('K', "pink"), ('N', "brown")];

impl Table {
    /// The board on which a piece goes from `a` to `b`. Its squares end where straight lines run through the
    /// picture, as far apart as those around the first place.
    pub fn around(img: &Rgb, a: (f64, f64), b: (f64, f64)) -> Option<Table> {
        let inside = |p: (f64, f64)| p.0 >= 0. && p.1 >= 0. && p.0 < img.w as f64 && p.1 < img.h as f64;
        if !inside(a) || !inside(b) || (a.0 - b.0).hypot(a.1 - b.1) < LEAST as f64 / 2. { return None; }
        let strip = |p: f64, q: f64, len: usize| ((p.min(q) - 18.).max(0.) as usize, ((p.max(q) + 18.) as usize).min(len));
        let across = |(from, to)| comb(&lines(img.w, from, to, &|i, j| eyes::pixel(img, i, j)), a.0, b.0);
        let down = |(from, to)| comb(&lines(img.h, from, to, &|i, j| eyes::pixel(img, j, i)), a.1, b.1);
        // The whole squares that both places are in, and those between them.
        let cells = |c: &Comb, p: f64, q: f64| (c.0.iter().rfind(|l| **l <= p.min(q)).map_or(0, |l| *l as usize), c.0.iter().find(|l| **l > p.max(q)).map_or(0, |l| *l as usize));
        // First in the wider strip of the two, then each way along whole squares: there the rim of a piece is
        // not taken for a line of the board.
        let mut x = if (a.1 - b.1).abs() >= (a.0 - b.0).abs() {
            across(cells(&down(cells(&across(strip(a.1, b.1, img.h))?, a.0, b.0))?, a.1, b.1))?
        } else {
            across(cells(&down(strip(a.0, b.0, img.w))?, a.1, b.1))?
        };
        let y = down(cells(&x, a.0, b.0))?;
        x = across(cells(&y, a.1, b.1))?;
        // What lies around a board can end at such distances too, such as a headline, but it is not cut into the
        // same squares. So from the squares of both places on, as far as it is: is this row of `of` cut where
        // these lines run?
        let cut = |lines: &[f64], of: &Comb, i: usize, at: &dyn Fn(usize, usize) -> [u8; 3], len: usize| {
            let part = (of.0[i + 1] - of.0[i]) * 0.1;
            let (from, to) = ((of.0[i] + part) as usize, (of.0[i + 1] - part) as usize);
            lines.iter().filter(|line| {
                let line = line.round() as usize;
                let (first, last) = (line.saturating_sub(4), (line + 4).min(len - 1));
                let (n, all) = (from..to).step_by(2).fold((0, 0), |(n, all), j| (n + usize::from((first + 1..=last).any(|k| differ(at(j, k), at(j, first)))), all + 1));
                n * 2 >= all
            }).count() * 3 >= lines.len() * 2
        };
        let col = |lines: &[f64], i: usize| cut(lines, &x, i, &|j, k| eyes::pixel(img, j, k), img.h);
        let row = |lines: &[f64], i: usize| cut(lines, &y, i, &|j, k| eyes::pixel(img, k, j), img.w);
        let core = |c: &Comb, p: f64, q: f64| (c.0.iter().rposition(|l| *l <= p.min(q)).unwrap_or(0), c.0.iter().position(|l| *l > p.max(q)).unwrap_or(c.many()));
        let grown = |(mut from, mut to): (usize, usize), many: usize, ok: &dyn Fn(usize) -> bool| {
            while from > 0 && ok(from - 1) { from -= 1; }
            while to < many && ok(to) { to += 1; }
            (from, to)
        };
        let (mut c, mut r) = (core(&x, a.0, b.0), core(&y, a.1, b.1));
        for k in 0..3 {
            let was = (c, r);
            // At first the lines next to them as well: one column alone has only two.
            let used = |(from, to): (usize, usize), c: &Comb| if k == 0 { from.saturating_sub(1)..(to + 2).min(c.0.len()) } else { from..to + 1 };
            r = grown(r, y.many(), &|i| row(&x.0[used(c, &x)], i));
            c = grown(c, x.many(), &|i| col(&y.0[r.0..r.1 + 1], i));
            if was == (c, r) { break; }
        }
        let (mut x, mut y) = (Comb(x.0[c.0..=c.1].to_vec()), Comb(y.0[r.0..=r.1].to_vec()));
        // The rim of the picture lies behind its last pixel.
        for (c, len) in [(&mut x, img.w), (&mut y, img.h)] { if let Some(l) = c.0.last_mut().filter(|l| **l >= (len - 1) as f64) { *l = len as f64; } }
        // Squares, and no rows of a table or a list.
        let long = |c: &Comb| c.0.last().unwrap() - c.0[0];
        let (columns, rows) = (x.many(), y.many());
        if (long(&x) / columns as f64 / (long(&y) / rows as f64) - 1.).abs() > 0.15 || columns < 3 || rows < 3 { return None; }
        let t = Table { area: [x.0[0], y.0[0], long(&x), long(&y)].map(|v| v.round() as usize), columns, rows };
        (t.square(a).is_some() && t.square(b).is_some()).then_some(t)
    }
    /// The board of a picture in which nothing has been pressed yet: looked for from many places, and there when
    /// several of them find the same one.
    pub fn find(img: &Rgb) -> Option<Table> {
        let (w, h) = (img.w as f64, img.h as f64);
        let mut found: Vec<(Table, usize)> = vec![];
        for (fx, fy) in [(0.5, 0.5), (0.4, 0.55), (0.6, 0.45), (0.35, 0.4), (0.65, 0.6), (0.25, 0.5), (0.75, 0.5), (0.5, 0.3), (0.5, 0.7), (0.3, 0.7), (0.7, 0.3)] {
            for d in [34., 62., 110.] {
                let (x, y) = (w * fx, h * fy);
                let Some(t) = Table::around(img, (x, y), (x + d, y + d)).filter(|t| t.area[2].min(t.area[3]) >= 110 && t.columns.max(t.rows) <= 20) else { continue };
                match found.iter_mut().find(|f| (f.0.columns, f.0.rows) == (t.columns, t.rows) && (0..4).all(|i| f.0.area[i].abs_diff(t.area[i]) < 6)) { Some(f) => f.1 += 1, None => found.push((t, 1)) }
                if let Some(f) = found.iter().find(|f| f.1 >= 3 && f.0.read(img).is_some()) { return Some(f.0.clone()); }
            }
        }
        None
    }
    /// What stands on each square, row by row, by its colour alone: one letter each, "." where nothing does, "," for a
    /// small mark. None where the squares themselves differ, as tiles with numbers on them do.
    pub fn read(&self, img: &Rgb) -> Option<Vec<Vec<char>>> {
        let [l, t, w, h] = self.area.map(|v| v as f64);
        if l + w > img.w as f64 + 1. || t + h > img.h as f64 + 1. { return None; }
        let (w, h) = (w / self.columns as f64, h / self.rows as f64);
        let mut grounds = vec![];
        let mut rows = vec![];
        for r in 0..self.rows {
            let mut row = vec![];
            for c in 0..self.columns {
                let at = |x: f64, y: f64| eyes::pixel(img, ((l + w * (c as f64 + x)) as usize).min(img.w - 1), ((t + h * (r as f64 + y)) as usize).min(img.h - 1));
                let rim = [(0.1, 0.1), (0.5, 0.08), (0.9, 0.1), (0.08, 0.5), (0.92, 0.5), (0.1, 0.9), (0.5, 0.92), (0.9, 0.9)].map(|(x, y)| at(x, y));
                let ground = *rim.iter().max_by_key(|p| rim.iter().filter(|q| !differ(**p, **q)).count()).unwrap();
                grounds.push(ground);
                let (mut n, mut sum, mut core) = (0usize, [0usize; 3], 0);
                for j in 0..20 { for i in 0..20 {
                    let p = at(0.2 + 0.03 * (i as f64 + 0.5), 0.2 + 0.03 * (j as f64 + 0.5));
                    if (0..3).map(|k| p[k].abs_diff(ground[k]) as u32).sum::<u32>() > 60 {
                        n += 1;
                        for k in 0..3 { sum[k] += p[k] as usize; }
                        core += usize::from((8..12).contains(&i) && (8..12).contains(&j));
                    }
                } }
                row.push(if n < 10 { '.' } else if n < 60 && core > 7 { ',' } else {
                    let c = super::scene::kind(sum.map(|s| (s / n) as u8));
                    let letter = KINDS.iter().find(|k| k.1 == c).map_or('?', |k| k.0);
                    // A ring is another piece than a disc of that colour.
                    if core == 0 { letter.to_ascii_lowercase() } else { letter }
                });
            }
            rows.push(row);
        }
        // All of one colour, or two that take turns; but for the few that are marked.
        let plain = |side: Option<usize>| {
            let of: Vec<[u8; 3]> = grounds.iter().enumerate().filter(|(i, _)| side.is_none_or(|s| (i % self.columns + i / self.columns) % 2 == s)).map(|g| *g.1).collect();
            of.iter().map(|p| of.iter().filter(|q| differ(*p, **q)).count()).min().unwrap_or(0)
        };
        let odd = plain(None).min(plain(Some(0)) + plain(Some(1)));
        (odd <= grounds.len() / 12).then_some(rows)
    }
    /// That, as the model reads it: with the places to click beside it.
    pub fn told(&self, img: &Rgb) -> Option<String> {
        let rows = self.read(img)?;
        let [l, t, w, h] = self.area.map(|v| v as f64);
        let (w, h) = (w / self.columns as f64, h / self.rows as f64);
        let mut out = format!("y \\ x {}\n", (0..self.columns).map(|c| format!("{:>4.0}", l + w * (c as f64 + 0.5))).collect::<String>());
        for (r, row) in rows.iter().enumerate() { out.push_str(&format!("{:>5.0} {}\n", t + h * (r as f64 + 0.5), row.iter().map(|c| format!("   {c}")).collect::<String>())); }
        let mut seen: Vec<char> = rows.concat();
        seen.sort_unstable();
        seen.dedup();
        out.push_str(&seen.iter().map(|c| match c {
            '.' => ". nothing".into(), ',' => ", a small mark".into(), '?' => "? something".into(),
            c => { let of = KINDS.iter().find(|k| k.0 == c.to_ascii_uppercase()).map_or("", |k| k.1); format!("{c} {of}{}", if c.is_lowercase() { ", open in the middle" } else { "" }) }
        }).collect::<Vec<_>>().join("; "));
        Some(out)
    }
    /// The square at a place of the picture.
    pub fn square(&self, (x, y): (f64, f64)) -> Option<(usize, usize)> {
        let [l, t, w, h] = self.area.map(|v| v as f64);
        let (c, r) = ((x - l) / w * self.columns as f64, (y - t) / h * self.rows as f64);
        (c >= 0. && r >= 0. && c < self.columns as f64 && r < self.rows as f64).then_some((c as usize, r as usize))
    }
    /// The squares on which something else stands than before. One that is only marked, in another colour
    /// all over or by a ring, shows the same piece: such marks come and go with the moves of both sides.
    pub fn changed(&self, a: &Rgb, b: &Rgb) -> Vec<(usize, usize)> {
        if (a.w, a.h) != (b.w, b.h) { return vec![]; }
        let [l, t, w, h] = self.area.map(|v| v as f64);
        let (w, h) = (w / self.columns as f64, h / self.rows as f64);
        (0..self.rows).flat_map(|r| (0..self.columns).map(move |c| (c, r))).filter(|&(c, r)| {
            // Only its middle, where a piece stands: not a ring around it, nor one on its way over the board.
            let at = |x: f64, y: f64| ((l + w * (c as f64 + x)) as usize, (t + h * (r as f64 + y)) as usize);
            let ((x0, y0), (x1, y1)) = (at(0.24, 0.24), at(0.76, 0.76));
            let (x1, y1) = (x1.min(a.w), y1.min(a.h));
            // The colour that most of the places near its rim have.
            let ground = |img: &Rgb| {
                let rim: Vec<[u8; 3]> = [(0.08, 0.08), (0.5, 0.07), (0.92, 0.08), (0.07, 0.5), (0.93, 0.5), (0.08, 0.92), (0.5, 0.94), (0.92, 0.92)].iter()
                    .map(|&(x, y)| { let (x, y) = at(x, y); eyes::pixel(img, x.min(img.w - 1), y.min(img.h - 1)) }).collect();
                *rim.iter().max_by_key(|p| rim.iter().filter(|q| !differ(**p, **q)).count()).unwrap()
            };
            let (ga, gb) = (ground(a), ground(b));
            let (mut other, mut all) = (0, 0);
            for y in (y0..y1).step_by(2) { for x in (x0..x1).step_by(2) {
                let (p, q) = (eyes::pixel(a, x, y), eyes::pixel(b, x, y));
                all += 1;
                other += usize::from(match (differ(p, ga), differ(q, gb)) { (true, true) => (0..3).map(|i| p[i].abs_diff(q[i]) as u32).sum::<u32>() > 150, (one, two) => one != two });
            } }
            other * 12 > all.max(12)
        }).collect()
    }
}

fn differ(p: [u8; 3], q: [u8; 3]) -> bool { (0..3).map(|i| p[i].abs_diff(q[i]) as u32).sum::<u32>() > 30 }
/// Which part of a strip changes from one pixel to the next but one. It ends at the rim of the picture.
fn lines(len: usize, from: usize, to: usize, at: &dyn Fn(usize, usize) -> [u8; 3]) -> Vec<f64> {
    (0..len).map(|i| if i == 0 || i + 1 >= len { 1. } else { (from..to).filter(|&j| differ(at(i - 1, j), at(i + 1, j))).count() as f64 / (to.max(from + 1) - from) as f64 }).collect()
}

/// The places of lines at equal distances.
struct Comb(Vec<f64>);
impl Comb { fn many(&self) -> usize { self.0.len() - 1 } }
/// Lines at equal distances, with both places between them.
fn comb(v: &[f64], a: f64, b: f64) -> Option<Comb> {
    // The middle of each place where nearly all of the strip changes.
    let mut strong: Vec<f64> = vec![];
    let mut i = 0;
    while i < v.len() {
        if v[i] < 0.7 { i += 1; continue; }
        let from = i;
        while i < v.len() && v[i] >= 0.7 { i += 1; }
        strong.push((from + i - 1) as f64 / 2.);
    }
    // Lines as far apart as that, from there on to both sides, as long as one follows. One that a piece covers
    // may be missing.
    let grid = |start: f64, each: f64, tile: f64| {
        let near = |at: f64| {
            let r = (each * 0.07).max(2.);
            if at + r < 0. || at - r > v.len() as f64 - 1. { return None; }
            let (from, to) = ((at - r).round().max(0.) as usize, ((at + r).round() as usize + 1).min(v.len()));
            (from..to).filter(|i| v[*i] >= 0.3).max_by(|x, y| v[*x].total_cmp(&v[*y])).map(|i| i as f64)
        };
        let walk = |step: f64| {
            let (mut all, mut seen, mut at) = (vec![], 0, start);
            loop {
                if let Some(next) = near(at + step) { all.push(next); at = next; }
                else if let Some(next) = near(at + 2. * step) { all.extend([(at + next) / 2., next]); at = next; }
                else { return (all, seen); }
                seen += 1;
            }
        };
        let ((mut all, s), (after, t)) = (walk(-each), walk(each));
        all.reverse();
        all.push(start);
        all.extend(after);
        if (s + t) * 4 < (all.len() - 1) * 3 { return None; }
        // After the beginning of the last tile comes that tile itself.
        let last = *all.last().unwrap();
        if tile > 0. && near(last + tile).is_some() { all.push((last + each).min(v.len() as f64 - 1.)); }
        (all.len() > 3 && a.min(b) > all[0] && a.max(b) < *all.last().unwrap()).then_some(Comb(all))
    };
    // Two lines next to each other tell how far apart they are: those nearest to the first place.
    let mut pairs: Vec<(f64, f64)> = strong.windows(2).map(|w| (w[0], w[1])).filter(|p| p.1 - p.0 >= LEAST as f64).collect();
    pairs.sort_by(|p, q| ((p.0 + p.1) / 2. - a).abs().total_cmp(&((q.0 + q.1) / 2. - a).abs()));
    // Of those that fit, the one with the clearest lines, and of two as clear the finer one: it has the lines as
    // well that the other left out.
    let clear = |c: &Comb| {
        let all: f64 = c.0.iter().map(|at| (at.floor() as usize..=at.ceil() as usize).filter_map(|i| v.get(i)).copied().fold(0., f64::max)).sum();
        (all / c.0.len() as f64).powi(2) * c.many() as f64
    };
    pairs.iter().take(24).filter_map(|&(left, right)| {
        grid(left, right - left, 0.).or_else(|| {
            // Tiles can have room between them: then count from where one begins to where the next one does.
            let next = strong.iter().copied().find(|x| *x > right + 2. && *x - right < (right - left) * 0.35)?;
            grid(left, next - left, right - left)
        })
    }).max_by(|p, q| clear(p).total_cmp(&clear(q)))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A board of `n` by `n` squares at `at`, on a page of this colour, with pieces on its two first and last rows.
    fn page(n: usize, sq: usize, at: (usize, usize), ground: [u8; 3], light: [u8; 3], dark: [u8; 3], gap: usize) -> Rgb {
        let (w, h) = (900, 640);
        let mut img = Rgb { w, h, px: ground.repeat(w * h) };
        let mut fill = |x: usize, y: usize, bw: usize, bh: usize, c: [u8; 3]| for j in y..(y + bh).min(h) { for i in x..(x + bw).min(w) { img.px[(j * w + i) * 3..][..3].copy_from_slice(&c); } };
        for r in 0..n { for c in 0..n {
            let (x, y) = (at.0 + c * sq, at.1 + r * sq);
            fill(x, y, sq - gap, sq - gap, if (c + r) % 2 == 0 { light } else { dark });
            if r < 2 || r + 2 >= n { fill(x + sq / 4, y + sq / 5, sq / 2, sq * 3 / 5, if r < 2 { [40, 38, 36] } else { [250, 250, 250] }); }
        } }
        // Beside it: a list, a button, a headline.
        fill(at.0 + n * sq + 30, 60, 200, 300, [38, 36, 33]);
        for k in 0..8 { fill(at.0 + n * sq + 45, 80 + 30 * k, 90 + 7 * k, 12, [200, 200, 200]); }
        fill(at.0, 8, 160, 18, [220, 220, 220]);
        img
    }
    /// Eight by eight squares, and there but for a pixel or two.
    fn eight(t: &Option<Table>, area: Area) -> bool { t.as_ref().is_some_and(|t| (t.columns, t.rows) == (8, 8) && (0..4).all(|i| t.area[i].abs_diff(area[i]) < 3)) }
    #[test]
    fn a_board_is_found_around_a_move() {
        let (cream, green) = ([235, 236, 208], [115, 149, 82]);
        for (ground, light, dark) in [([48, 46, 43], cream, green), ([255, 255, 255], [240, 217, 181], [181, 136, 99]), ([255, 255, 255], [255, 255, 255], [120, 150, 190])] {
            let img = page(8, 64, (40, 60), ground, light, dark, 0);
            for (a, b) in [((4, 6), (4, 4)), ((6, 7), (5, 5)), ((0, 7), (0, 6)), ((3, 6), (3, 5)), ((2, 7), (7, 2))] {
                // Not quite in the middle, as a model points.
                let at = |(c, r): (usize, usize)| (40. + 64. * c as f64 + 27., 60. + 64. * r as f64 + 39.);
                let t = Table::around(&img, at(a), at(b)).unwrap_or_else(|| panic!("{ground:?} {light:?} {a:?} {b:?}"));
                assert!(t.columns == 8 && t.rows == 8 && t.area[0].abs_diff(40) < 3 && t.area[1].abs_diff(60) < 3 && t.area[2].abs_diff(512) < 4, "{t:?} {a:?} {b:?}");
                assert_eq!((t.square(at(a)), t.square(at(b)), t.square((700., 100.))), (Some(a), Some(b), None));
            }
        }
        // It fills the window, or lies one square away from its rim, or beside a panel at such a distance.
        for (at, sq) in [((0, 0), 80), ((64, 64), 64), ((0, 64), 64)] {
            let mut img = page(8, sq, at, [48, 46, 43], cream, green, 0);
            for y in 0..640 { for x in (at.0 + sq * 9)..900 { if (x / 9 + y / 14) % 5 > 1 { img.px[(y * 900 + x) * 3..][..3].copy_from_slice(&[90, 90, 90]); } } }
            let mid = |c: usize, r: usize| ((at.0 + sq * c + sq / 2) as f64, (at.1 + sq * r + sq / 3) as f64);
            for (a, b) in [((0, 6), (0, 4)), ((7, 7), (5, 7)), ((3, 6), (4, 5))] {
                let t = Table::around(&img, mid(a.0, a.1), mid(b.0, b.1));
                assert!(eight(&t, [at.0, at.1, 8 * sq, 8 * sq]), "{at:?} {a:?} {b:?} {t:?}");
            }
        }
        // A headline above it that ends where three more rows would, and rings around the pieces that can move.
        let mut img = page(8, 49, (286, 228), [0, 150, 0], [225, 200, 170], [145, 95, 45], 0);
        let mut fill = |x: usize, y: usize, bw: usize, bh: usize, c: [u8; 3]| for j in y..y + bh { for i in x..x + bw { img.px[(j * 900 + i) * 3..][..3].copy_from_slice(&c); } };
        for k in 0..24 { fill(290 + 17 * k, 82, 11, 40, [250, 250, 250]); }
        fill(120, 128, 700, 3, [250, 250, 250]);
        for k in 0..4 { for (x, y, w, h) in [(8, 6, 36, 4), (8, 40, 36, 4), (8, 6, 4, 38), (40, 6, 4, 38)] { fill(286 + 98 * k + x, 228 + 49 * 5 + y, w, h, [255, 240, 0]); } }
        for i in 0..64usize { for j in (0..64usize).filter(|j| *j != i && (i * 7 + j) % 5 == 0) {
            let place = |k: usize, n: usize| (286. + 49. * ((k % 8) as f64 + 0.36 + (n % 7) as f64 * 0.045), 228. + 49. * ((k / 8) as f64 + 0.36 + (n % 5) as f64 * 0.07));
            let t = Table::around(&img, place(i, i + j), place(j, i * 3 + j));
            assert!(eight(&t, [286, 228, 392, 392]), "{i} {j} {t:?}");
        } }
        // Tiles with room between them, and three by three with thin lines.
        let img = page(4, 110, (60, 80), [250, 248, 239], [205, 193, 180], [237, 224, 200], 12);
        assert!(Table::around(&img, (110., 130.), (220., 130.)).is_some_and(|t| (t.columns, t.rows) == (4, 4)), "{:?}", Table::around(&img, (110., 130.), (220., 130.)));
        let mut img = Rgb { w: 600, h: 500, px: vec![250; 600 * 500 * 3] };
        for k in 0..4 { for d in 0..3 { for j in 0..300 { for (x, y) in [(100 + 100 * k + d, 80 + j), (100 + j, 80 + 100 * k + d)] { img.px[(y * 600 + x) * 3..][..3].copy_from_slice(&[60, 60, 60]); } } } }
        let t = Table::around(&img, (150., 130.), (255., 235.));
        assert!(t.as_ref().is_some_and(|t| (t.columns, t.rows) == (3, 3) && t.square((390., 370.)) == Some((2, 2))), "{t:?}");
        // Two buttons of a page are none.
        let img = page(8, 64, (40, 60), [48, 46, 43], cream, green, 0);
        assert_eq!(Table::around(&img, (660., 85.), (660., 145.)), None);
        assert_eq!(Table::around(&img, (300., 300.), (302., 301.)), None);
    }
    /// A saved picture, to see what is found in it: BOARD_BMP=<24-bit file> BOARD_AT="x,y x,y", or, with the
    /// board's place as "x,y w,h all", how many of all pairs of its eight by eight squares find it.
    #[test]
    #[ignore = "needs a picture"]
    fn in_a_saved_picture() {
        let b = std::fs::read(std::env::var("BOARD_BMP").unwrap()).unwrap();
        let int = |i: usize| i32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let (from, w, h, bytes) = (int(10) as usize, int(18) as usize, int(22), b[28] as usize / 8);
        let (high, long) = (h.unsigned_abs() as usize, (w * bytes).div_ceil(4) * 4);
        let mut img = Rgb { w, h: high, px: vec![0; w * high * 3] };
        for y in 0..high { for x in 0..w {
            let at = from + if h > 0 { high - 1 - y } else { y } * long + x * bytes;
            for k in 0..3 { img.px[(y * w + x) * 3 + k] = b[at + 2 - k]; }
        } }
        let ask = std::env::var("BOARD_AT").unwrap();
        let at: Vec<(f64, f64)> = ask.split(' ').filter(|p| p.contains(',')).map(|p| { let (x, y) = p.split_once(',').unwrap(); (x.parse().unwrap(), y.parse().unwrap()) }).collect();
        if ask.ends_with("all") {
            let ((x, y), (w, h)) = (at[0], (at[1].0 / 8., at[1].1 / 8.));
            let (mut right, mut none, mut wrong) = (0, 0, vec![]);
            for i in 0..64usize { for j in (0..64usize).filter(|j| *j != i) {
                // Pointed at a little beside the middle, each time elsewhere.
                let place = |k: usize, n: usize| (x + w * ((k % 8) as f64 + 0.36 + (n % 7) as f64 * 0.045), y + h * ((k / 8) as f64 + 0.36 + (n % 5) as f64 * 0.07));
                match Table::around(&img, place(i, i + j), place(j, i * 3 + j)) {
                    Some(t) if (t.columns, t.rows) == (8, 8) && (t.area[0] as f64 - x).abs() < 5. && (t.area[1] as f64 - y).abs() < 5. && (t.area[2] as f64 - at[1].0).abs() < 8. => right += 1,
                    None => none += 1,
                    Some(t) => wrong.push((i, j, t)),
                }
            } }
            println!("-> {right} right, {none} not found, {} wrong, such as {:?}", wrong.len(), wrong.iter().take(4).collect::<Vec<_>>());
            return;
        }
        for p in at.chunks(2) { println!("{:?} -> {:?}: {:?}", p[0], p[1], Table::around(&img, p[0], p[1])); }
    }
    #[test]
    fn the_squares_that_changed() {
        let was = page(8, 64, (40, 60), [48, 46, 43], [235, 236, 208], [115, 149, 82], 0);
        let t = Table::around(&was, (40. + 64. * 4.5, 60. + 64. * 6.5), (40. + 64. * 4.5, 60. + 64. * 4.5)).unwrap();
        let mut now = was.clone();
        // A piece at another place, a clock beside the board, a glow at the rim of a square.
        let mut fill = |x: usize, y: usize, bw: usize, bh: usize, c: [u8; 3]| for j in y..y + bh { for i in x..x + bw { now.px[(j * 900 + i) * 3..][..3].copy_from_slice(&c); } };
        fill(40 + 64 * 4 + 16, 60 + 64 * 6 + 12, 32, 38, [235, 236, 208]);
        fill(40 + 64 * 4 + 16, 60 + 64 * 4 + 12, 32, 38, [250, 250, 250]);
        fill(700, 100, 60, 30, [255, 255, 255]);
        fill(40 + 64 * 2, 60 + 64 * 3, 64, 5, [255, 0, 0]);
        assert_eq!(t.changed(&was, &now), [(4, 4), (4, 6)]);
        // Marked squares, an empty one and one with a piece on it, are no move; one piece in the place of another is.
        let mut now = was.clone();
        let mut fill = |x: usize, y: usize, bw: usize, bh: usize, c: [u8; 3]| for j in y..y + bh { for i in x..x + bw { now.px[(j * 900 + i) * 3..][..3].copy_from_slice(&c); } };
        for (c, r) in [(3, 3), (5, 1)] { fill(40 + 64 * c, 60 + 64 * r, 64, 64, [245, 246, 130]); if r < 2 { fill(40 + 64 * c + 16, 60 + 64 * r + 12, 32, 38, [40, 38, 36]); } }
        fill(40 + 64 + 16, 60 + 12, 32, 38, [250, 250, 250]);
        // A ring around a piece.
        for (x, y, w, h) in [(8, 4, 48, 5), (8, 55, 48, 5), (8, 4, 5, 56), (51, 4, 5, 56)] { fill(40 + 64 * 6 + x, 60 + 64 * 7 + y, w, h, [255, 240, 0]); }
        assert_eq!(t.changed(&was, &now), [(1, 0)]);
    }
}
