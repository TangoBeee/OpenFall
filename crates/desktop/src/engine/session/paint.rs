//! What the picture says about paint: which parts of a shape still want it, how much came of a
//! click, and where there is room.
use super::shapes::{beside, edges, inside, size};
use crate::{capture::shot::Rgb, engine::live::sketch, platform::Point};
use std::rc::Rc;

/// A part of a shape that has one colour: some points of it, and one near its middle.
pub(super) struct Part { pub cells: Vec<Point>, pub mid: Point, pub area: f64 }

pub(super) fn colour(img: &Rgb, x: f64, y: f64) -> [i32; 3] {
    let k = ((y.max(0.) as usize).min(img.h.max(1) - 1) * img.w + (x.max(0.) as usize).min(img.w.max(1) - 1)) * 3;
    [0, 1, 2].map(|c| img.px.get(k + c).copied().unwrap_or_default() as i32)
}
pub(super) fn alike(a: [i32; 3], b: [i32; 3]) -> bool { (0..3).all(|c| (a[c] - b[c]).abs() <= 12) }

/// Which cells of a grid lie in this outline: row by row, by where its edges cross.
fn cover(line: &[Point], from: Point, cell: f64, cols: usize, rows: usize) -> Vec<bool> {
    let mut out = vec![false; cols * rows];
    for r in 0..rows {
        let y = from.1 + (r as f64 + 0.5) * cell;
        let mut xs: Vec<f64> = line.windows(2).filter(|e| (e[0].1 > y) != (e[1].1 > y)).map(|e| e[0].0 + (y - e[0].1) * (e[1].0 - e[0].0) / (e[1].1 - e[0].1)).collect();
        xs.sort_by(f64::total_cmp);
        for p in xs.chunks_exact(2) {
            let [a, b] = [p[0], p[1]].map(|x| (((x - from.0) / cell - 0.5).ceil().max(0.) as usize).min(cols));
            if a < b { out[r * cols + a..r * cols + b].fill(true); }
        }
    }
    out
}

/// The parts inside of an outline that another colour still shows in, largest first: lines that
/// cross it make several of one shape. What lies in `holes` is left alone, and so are lines.
pub(super) fn bare(img: &Rgb, line: &[Point], holes: &[Vec<Point>], done: Option<[i32; 3]>, inks: &[[i32; 3]]) -> Vec<Part> {
    // A pupil or a hub is looked at more closely than a wall.
    let own = size(line);
    let grain = if own < 300. { (2., 1, 1) } else if own < 3000. { (2., 1, 3) } else { (4., 2, 3) };
    parts(img, line, holes, grain, &|c| !inks.iter().any(|ink| alike(c, *ink)) && done.is_none_or(|d| !alike(c, d)))
}
/// The colour that a shape shows inside of its line. Other lines may cross it, and in a narrow one they take
/// most of the room: ink is its own colour only when there is hardly anything else.
pub(super) fn shown_in(img: &Rgb, line: &[Point], holes: &[Vec<Point>], inks: &[[i32; 3]], scale: f64) -> Option<[i32; 3]> {
    let [l, t, r, b] = edges(line);
    let step = (size(line) / 700.).sqrt().max(1.);
    let count = |far: f64| (far / step).max(0.) as usize;
    let all: Vec<[i32; 3]> = (0..count(b - t)).flat_map(|j| (0..count(r - l)).map(move |i| (l + (i as f64 + 0.5) * step, t + (j as f64 + 0.5) * step)))
        .filter(|p| inside(line, *p) && beside(line, *p) >= 3. * scale && !holes.iter().any(|h| inside(h, *p) || beside(h, *p) < 3. * scale)).map(|p| colour(img, p.0, p.1)).collect();
    let bare: Vec<[i32; 3]> = all.iter().copied().filter(|c| !inks.iter().any(|i| alike(*i, *c))).collect();
    let of = if bare.len() * 7 >= all.len() && !bare.is_empty() { bare } else { all };
    of.iter().map(|c| (of.iter().filter(|o| alike(**o, *c)).count(), *c)).max_by_key(|c| c.0).map(|c| c.1)
}
/// What is left between lines, too narrow to be seen at first, such as a strip beside an ear: it still has
/// the colour that all of the shape had.
pub(super) fn slivers(img: &Rgb, line: &[Point], holes: &[Vec<Point>], base: [i32; 3]) -> Vec<Part> {
    parts(img, line, holes, (2., 1, 6), &|c| alike(c, base))
}
/// The parts of a shape in the colours that `takes` names, looked at in cells of this size, each with so many
/// pixels around it alike, and as many cells as that at least.
fn parts(img: &Rgb, line: &[Point], holes: &[Vec<Point>], (cell, block, least): (f64, i32, usize), takes: &dyn Fn([i32; 3]) -> bool) -> Vec<Part> {
    let [l, t, r, b] = edges(line);
    let (lo, hi) = ((l.max(0.), t.max(0.)), (r.min(img.w as f64), b.min(img.h as f64)));
    let (cols, rows) = (((hi.0 - lo.0) / cell).max(0.) as usize, ((hi.1 - lo.1) / cell).max(0.) as usize);
    let at = |i: usize| (lo.0 + ((i % cols) as f64 + 0.5) * cell, lo.1 + ((i / cols) as f64 + 0.5) * cell);
    let mut own = cover(line, lo, cell, cols, rows);
    for h in holes { for (o, h) in own.iter_mut().zip(cover(h, lo, cell, cols, rows)) { *o &= !h; } }
    let look = |i: usize| -> Option<[i32; 3]> {
        let p = at(i);
        let c = colour(img, p.0, p.1);
        (own[i] && takes(c)
            && (-block..=block).all(|y| (-block..=block).all(|x| alike(c, colour(img, p.0 + x as f64, p.1 + y as f64))))).then_some(c)
    };
    let mut cells: Vec<Option<[i32; 3]>> = (0..cols * rows).map(look).collect();
    let mut out = vec![];
    for i in 0..cells.len() {
        let Some(c) = cells[i].take() else { continue };
        let (mut part, mut k) = (vec![i], 0);
        while k < part.len() {
            let j = part[k];
            for n in [(j % cols > 0).then(|| j - 1), (j % cols + 1 < cols).then_some(j + 1), j.checked_sub(cols), Some(j + cols)].into_iter().flatten() {
                if cells.get(n).copied().flatten().is_some_and(|d| alike(c, d)) { cells[n] = None; part.push(n); }
            }
            k += 1;
        }
        if part.len() < least { continue; }
        let cells: Vec<Point> = part.iter().map(|i| at(*i)).collect();
        let area = cells.len() as f64 * cell * cell;
        let sum = cells.iter().fold((0., 0.), |a, p| (a.0 + p.0, a.1 + p.1));
        let mid = nearest(&cells, (sum.0 / cells.len() as f64, sum.1 / cells.len() as f64)).0;
        out.push(Part { cells, mid, area });
    }
    out.sort_by(|a, b| b.area.total_cmp(&a.area));
    out
}
/// The point of these that is closest to `to`, and how far that is.
pub(super) fn nearest(of: &[Point], to: Point) -> (Point, f64) {
    of.iter().map(|p| (*p, (p.0 - to.0).hypot(p.1 - to.1))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((to, f64::MAX))
}

/// An area of one colour in a picture, by its pixels: what a fill tool would paint there.
pub(super) struct Area {
    /// How far each pixel is from the next one of another colour, and which of them belong to it.
    depth: Rc<Vec<u16>>,
    on: Vec<bool>,
    wide: usize,
    pub n: usize,
    /// Left, top, width and height.
    pub bounds: [usize; 4],
    pub colour: [i32; 3],
    /// Where to click: well inside, and close to what was aimed at.
    pub spot: Point,
    /// How far its deepest place is from its edges.
    pub deep: u16,
    /// The lines around it leave a gap: paint would run out of it.
    pub gap: bool,
}
/// For each pixel how far it is from one that has not this colour, the edge of the picture included.
fn depths(img: &Rgb, c: [i32; 3]) -> Rc<Vec<u16>> { inward(img, |p| (0..3).all(|k| (p[k] - c[k]).abs() <= 12)) }
/// The same for all that `is` takes.
fn inward(img: &Rgb, is: impl Fn([i32; 3]) -> bool) -> Rc<Vec<u16>> {
    let (w, h) = (img.w, img.h);
    let mut d: Vec<u16> = img.px.chunks_exact(3).map(|p| if is([p[0], p[1], p[2]].map(i32::from)) { u16::MAX - 1 } else { 0 }).collect();
    let mut pass = |back: bool| for row in 0..h {
        let y = if back { h - 1 - row } else { row };
        for col in 0..w {
            let x = if back { w - 1 - col } else { col };
            let i = y * w + x;
            if d[i] == 0 { continue; }
            // The three of the row before, and the one just done. Outside of the picture there is nothing.
            let near = if row == 0 || col == 0 || col + 1 == w { 0 } else {
                let (r, side) = if back { (i + w, i + 1) } else { (i - w, i - 1) };
                d[r - 1].min(d[r]).min(d[r + 1]).min(d[side])
            };
            d[i] = d[i].min(near + 1);
        }
    };
    pass(false);
    pass(true);
    Rc::new(d)
}
impl Area {
    /// What is connected with this pixel, by ways that leave `k` pixels free on each side. 0 is for
    /// lines: they may go on from corner to corner.
    fn reach(depth: Rc<Vec<u16>>, wide: usize, colour: [i32; 3], seed: usize, k: u16) -> Self {
        let (mut on, mut todo) = (vec![false; depth.len()], vec![seed]);
        on[seed] = true;
        let mut i = 0;
        while i < todo.len() {
            let j = todo[i];
            let near = [j.wrapping_sub(1), j + 1, j.wrapping_sub(wide), j + wide, j.wrapping_sub(wide + 1), j.wrapping_sub(wide).wrapping_add(1), j + wide - 1, j + wide + 1];
            for &n in &near[..if k == 0 { 8 } else { 4 }] {
                if n < on.len() && !on[n] && depth[n] >= k.max(1) { on[n] = true; todo.push(n); }
            }
            i += 1;
        }
        // Back to its edges.
        let mut last = if k > 1 { todo.clone() } else { vec![] };
        for _ in 1..k {
            let mut next = vec![];
            for j in last { for n in [j.wrapping_sub(1), j + 1, j.wrapping_sub(wide), j + wide] { if n < on.len() && !on[n] && depth[n] > 0 { on[n] = true; next.push(n); } } }
            todo.extend(&next);
            last = next;
        }
        let e = todo.iter().fold([usize::MAX, usize::MAX, 0, 0], |e, j| { let (x, y) = (j % wide, j / wide); [e[0].min(x), e[1].min(y), e[2].max(x + 1), e[3].max(y + 1)] });
        let deep = todo.iter().map(|j| depth[*j]).max().unwrap_or(0);
        // As it was aimed at, if there is room around that, and otherwise the next place that has it.
        let (sx, sy, room) = ((seed % wide) as f64, (seed / wide) as f64, deep.min(9) - deep.min(9) / 4);
        let best = if depth[seed] >= room { seed } else {
            todo.iter().copied().filter(|j| depth[*j] >= room).min_by(|a, b| { let far = |j: &usize| ((j % wide) as f64 - sx).hypot((j / wide) as f64 - sy); far(a).total_cmp(&far(b)) }).unwrap_or(seed)
        };
        let spot = ((best % wide) as f64 + 0.5, (best / wide) as f64 + 0.5);
        Self { n: todo.len(), bounds: [e[0], e[1], e[2] - e[0], e[3] - e[1]], on, depth, wide, colour, spot, deep, gap: k > 1 }
    }
    /// One of its pixels.
    fn seed(&self) -> usize { self.spot.1 as usize * self.wide + self.spot.0 as usize }
    /// How well it fits a box: 1 is all of it and nothing else.
    pub fn fits(&self, [x, y, w, h]: [f64; 4]) -> f64 {
        let [l, t, a, b] = self.bounds.map(|v| v as f64);
        let both = ((l + a).min(x + w) - l.max(x)).max(0.) * ((t + b).min(y + h) - t.max(y)).max(0.);
        both / (a * b + w * h - both).max(1.)
    }
    /// Does it go far beyond this box? Then it is what lies around the thing in it.
    fn beyond(&self, [_, _, w, h]: [f64; 4]) -> bool { (self.bounds[2] * self.bounds[3]) as f64 > w * h * 1.8 && self.n as f64 > w * h * 0.9 }
    /// A line, however long: there is no room in it.
    fn thin(&self, scale: f64) -> bool { (self.deep as f64) < 4.5 * scale && self.n > 40 * (self.deep as usize).pow(2) }
    /// Is this what an outline goes around? As large, at the same place, and with as much of its box in it.
    pub fn within(&self, line: &[Point]) -> bool {
        let [l, t, r, b] = edges(line);
        let share = |n: f64, w: f64, h: f64| n / (w * h).max(1.);
        self.fits([l, t, r - l, b - t]) > 0.6 && (share(self.n as f64, self.bounds[2] as f64, self.bounds[3] as f64) - share(size(line), r - l, b - t)).abs() < 0.13
    }
    /// How much of it has changed its colour, and how much around it took the new one.
    pub fn painted(&self, was: &Rgb, now: &Rgb, new: [i32; 3]) -> (usize, usize) {
        let ([x, y, w, h], mut own, mut out) = (self.bounds, 0, 0);
        for j in y.saturating_sub(30)..(y + h + 30).min(was.h) { for i in x.saturating_sub(30)..(x + w + 30).min(was.w) {
            let k = j * was.w + i;
            if (0..3).map(|c| was.px[k * 3 + c].abs_diff(now.px[k * 3 + c]) as u32).sum::<u32>() <= 14 { continue; }
            // At its edge pixels are of both colours.
            if self.on[k] { own += 1; } else if !(self.on[k.saturating_sub(3)] || self.on.get(k + 3) == Some(&true) || self.on[k.saturating_sub(3 * self.wide)] || self.on.get(k + 3 * self.wide) == Some(&true))
                && (0..3).all(|c| (now.px[k * 3 + c] as i32 - new[c]).abs() <= 12) { out += 1; }
        } }
        (own, out)
    }
    /// Lines for a pen that is so broad, from side to side, `gap` apart.
    pub fn rows(&self, broad: f64, gap: f64) -> Vec<[Point; 2]> {
        let ([x, y, w, h], side) = (self.bounds, (broad / 2.).ceil().max(1.));
        let mut out = vec![];
        let mut row = y as f64 + side;
        while row < (y + h) as f64 {
            let mut from = None;
            for i in x..=x + w {
                let k = row as usize * self.wide + i;
                let is = i < x + w && self.on[k] && self.depth[k] as f64 > side;
                match (from, is) { (None, true) => from = Some(i), (Some(f), false) => { out.push([(f as f64, row), (i as f64 - 1., row)]); from = None; } _ => {} }
            }
            row += gap.max(1.);
        }
        out
    }
}

/// The area that is meant by this point: the plain one there, or the one beside the line that it hit.
/// `thing` is the box of what it should be a part of, and `scale` how many pixels a point has. `sure`: that
/// box is the one of a whole picture, and only the point tells which part is meant. None when only the
/// background is there.
pub(super) fn area(img: &Rgb, at: Point, thing: [f64; 4], scale: f64, sure: bool) -> Option<Area> {
    let mut found: Vec<(f64, Area)> = vec![];
    // Areas of the same colour share what is known of it.
    let mut maps: Vec<([i32; 3], Rc<Vec<u16>>)> = vec![];
    let mut grow = |p: Point, found: &[(f64, Area)]| -> Option<Area> {
        if p.0 < 3. || p.1 < 3. || p.0 + 3. >= img.w as f64 || p.1 + 3. >= img.h as f64 { return None; }
        let (seed, c) = (p.1 as usize * img.w + p.0 as usize, colour(img, p.0, p.1));
        if found.iter().any(|f| f.1.on[seed]) || (-2..=2).any(|y| (-2..=2).any(|x| !alike(c, colour(img, p.0 + x as f64, p.1 + y as f64)))) { return None; }
        let map = match maps.iter().find(|m| m.0 == c) { Some(m) => m.1.clone(), None => { maps.push((c, depths(img, c))); maps.last()?.1.clone() } };
        Some(Area::reach(map, img.w, c, seed, 1))
    };
    let all = sure || thing[2] * thing[3] > (img.w * img.h) as f64 * 0.35;
    let mut far = 0.;
    while far <= 14. * scale && found.len() < 4 {
        for i in 0..if far == 0. { 1 } else { 16 } {
            let turn = i as f64 / 16. * std::f64::consts::TAU;
            if let Some(a) = grow((at.0 + far * turn.cos(), at.1 + far * turn.sin()), &found) { found.push((far, a)); }
        }
        // Right there, and no line: that is it, unless it is only a small thing on what is meant.
        if far == 0. && found.first().is_some_and(|f| !f.1.thin(scale) && (all || f.1.fits(thing) > 0.1)) { break; }
        far += if far < 6. { 1. } else { 2. };
    }
    found.retain(|f| !f.1.thin(scale));
    // The box says more than the point: who aims at the middle of a wall may well hit its door.
    let near = found.iter().map(|f| f.1.fits(thing)).fold(0., f64::max);
    if !all && near < 0.5 {
        let mut other: Vec<(f64, Area)> = vec![];
        for k in 0..81 {
            if other.len() > 11 { break; }
            // From its middle to its edges.
            let k = if k % 2 == 0 { 40 + k / 2 } else { 40 - (k + 1) / 2 };
            let p = (thing[0] + thing[2] * ((k % 9) as f64 + 0.5) / 9., thing[1] + thing[3] * ((k / 9) as f64 + 0.5) / 9.);
            if other.iter().any(|o| o.1.on.get(p.1.max(0.) as usize * img.w + p.0.max(0.) as usize) == Some(&true)) { continue; }
            let Some(a) = grow(p, &found) else { continue };
            if !a.thin(scale) && a.fits(thing) > (near + 0.3).max(0.6) { return Some(a); }
            other.push((0., a));
        }
    }
    let best = found.iter().position(|f| f.0 == 0. && (all || f.1.fits(thing) > 0.1 || !found.iter().any(|o| o.1.fits(thing) > 0.5)))
        // Of the two sides of a line the one that fits. In a box around everything it is the smaller one.
        .or_else(|| (0..found.len()).max_by(|a, b| { let worth = |i: &usize| if all { -(found[*i].1.n as f64) } else { found[*i].1.fits(thing) }; worth(a).total_cmp(&worth(b)) }))?;
    let a = found.swap_remove(best).1;
    if !a.beyond(thing) { return Some(a); }
    // It runs out of there. With a small gap in its lines it is still to be seen what they go around.
    let seed = a.seed();
    for k in [2., 4., 7.] {
        let k = (k * scale) as u16;
        if a.depth[seed] < k { break; }
        let part = Area::reach(a.depth.clone(), img.w, a.colour, seed, k);
        if !part.beyond(thing) && part.fits(thing) > 0.3 { return Some(part); }
    }
    None
}

/// The line that is meant by this point: the one there, or of the first ones on the ways out from it
/// the one that fits this box best. Lines have soft edges: whatever is a mix of its colour and the one
/// beside it, and more of the first, belongs to it.
pub(super) fn stripe(img: &Rgb, at: Point, thing: [f64; 4], scale: f64) -> Option<Area> {
    let on = |p: Point| p.0 >= 1. && p.1 >= 1. && p.0 + 1. < img.w as f64 && p.1 + 1. < img.h as f64;
    if !on(at) { return None; }
    let less = |a: [i32; 3], b: [i32; 3]| [0, 1, 2].map(|c| f64::from(a[c] - b[c]));
    let times = |a: [f64; 3], b: [f64; 3]| (0..3).map(|c| a[c] * b[c]).sum::<f64>();
    // What most of the place there looks like, also when the line itself was hit.
    let round: Vec<[i32; 3]> = (-9..=9).flat_map(|y| (-9..=9).map(move |x| (at.0 + f64::from(x) * scale, at.1 + f64::from(y) * scale))).filter(|p| on(*p)).map(|p| colour(img, p.0, p.1)).collect();
    let ground = *round.iter().max_by_key(|c| round.iter().filter(|o| alike(**o, **c)).count())?;
    let differs = |p: Point| { let d = less(colour(img, p.0, p.1), ground); times(d, d) };
    let mut found: Vec<Area> = vec![];
    for i in 0..24 {
        let turn = i as f64 / 24. * std::f64::consts::TAU;
        let way = |far: f64| (at.0 + far * turn.cos(), at.1 + far * turn.sin());
        let mut gone = 0.;
        while on(way(gone)) && alike(colour(img, way(gone).0, way(gone).1), ground) && gone < thing[2].hypot(thing[3]) + 20. * scale { gone += 1.; }
        // Its own colour is where it differs most.
        let Some(p) = (0..=(7. * scale) as usize).map(|k| way(gone + k as f64)).filter(|p| on(*p)).max_by(|a, b| differs(*a).total_cmp(&differs(*b))) else { continue };
        let (seed, c) = (p.1 as usize * img.w + p.0 as usize, colour(img, p.0, p.1));
        let (own, all) = (less(c, ground), differs(p));
        if all < 2000. || found.len() > 5 || found.iter().any(|f| f.on[seed]) { continue; }
        let mask = inward(img, |q| { let v = less(q, ground); let much = times(v, own) / all; much > 0.5 && much < 1.4 && times(v, v) - much * much * all < 0.04 * all });
        found.push(Area::reach(mask, img.w, c, seed, 0));
    }
    // One that goes far beyond the box belongs to more than what is meant.
    found.retain(|f| f.thin(scale) && f.fits(thing) > 0.3);
    found.into_iter().max_by(|a, b| a.fits(thing).total_cmp(&b.fits(thing)))
}

/// Of these places of the background the ones that are open to the edge of the paper. The others lie
/// within things: a white wall is no background. The paper is where most of this colour is, and what a
/// line from edge to edge cut off from that. White panels beside it, with tools on them, are none.
pub(super) fn open(img: &Rgb, all: Vec<(Point, [i32; 3])>, sheet: &mut Option<[usize; 4]>, scale: f64) -> Vec<(Point, [i32; 3])> {
    let open = apart(img, &all, sheet, scale).0;
    all.into_iter().filter(|(p, _)| open.iter().any(|a| a.on[p.1 as usize * img.w + p.0 as usize])).collect()
}
/// The areas at these places: those of the background, and those that lie within things.
pub(super) fn apart(img: &Rgb, all: &[(Point, [i32; 3])], sheet: &mut Option<[usize; 4]>, scale: f64) -> (Vec<Area>, Vec<Area>) {
    let mut areas: Vec<Area> = vec![];
    let Some(map) = all.first().map(|a| depths(img, a.1)) else { return (vec![], vec![]) };
    for (p, c) in all {
        let seed = p.1 as usize * img.w + p.0 as usize;
        if !areas.iter().any(|a| a.on[seed]) { areas.push(Area::reach(map.clone(), img.w, *c, seed, 1)); }
    }
    let near = |a: usize, b: usize| a.abs_diff(b) <= (4. * scale) as usize;
    let next = |a: usize, b: usize| a >= b && a - b <= (14. * scale) as usize;
    let box_of = |a: &Area| { let [x, y, w, h] = a.bounds; [x, y, x + w, y + h] };
    let [l, t, r, b] = *sheet.get_or_insert_with(|| {
        let mut e = areas.iter().max_by_key(|a| a.n).map_or([0; 4], box_of);
        for _ in 0..4 { for [l, t, r, b] in areas.iter().map(box_of) {
            if near(l, e[0]) && near(r, e[2]) { if next(t, e[3]) { e[3] = b; } if next(e[1], b) { e[1] = t; } }
            if near(t, e[1]) && near(b, e[3]) { if next(l, e[2]) { e[2] = r; } if next(e[0], r) { e[0] = l; } }
        } }
        e
    });
    let room = (4. * scale) as usize;
    // Outside of the paper is neither.
    areas.retain(|a| { let [x, y, z, u] = box_of(a); x + room >= l && y + room >= t && z <= r + room && u <= b + room });
    areas.into_iter().partition(|a| { let [x, y, z, u] = box_of(a); near(x, l) || near(y, t) || near(z, r) || near(u, b) })
}

/// The place in this outline that is farthest from it and from what lies in it, and how far that is.
pub(super) fn deepest(line: &[Point], holes: &[Vec<Point>]) -> (Point, f64) {
    let [l, t, r, b] = edges(line);
    let mut best = (((l + r) / 2., (t + b) / 2.), 0.);
    for j in 0..15 { for i in 0..15 {
        let p = (l + (r - l) * (i as f64 + 0.5) / 15., t + (b - t) * (j as f64 + 0.5) / 15.);
        if !inside(line, p) || holes.iter().any(|h| inside(h, p)) { continue; }
        let far = holes.iter().map(|h| beside(h, p)).fold(beside(line, p), f64::min);
        if far > best.1 { best = (p, far); }
    } }
    best
}

/// About how many pixels near this outline, but outside of it, took this colour. What changes further
/// off is no paint, such as the button of a colour that was just chosen.
pub(super) fn spilled(a: &Rgb, b: &Rgb, line: &[Point], paint: [i32; 3]) -> usize {
    if a.w != b.w || a.h != b.h { return 0; }
    let mut n = 0;
    let [l, t, r, d] = edges(line);
    let near = |lo: f64, hi: f64, most: usize| ((lo - 30.).max(0.) as usize..((hi + 30.).max(0.) as usize).min(most)).step_by(2);
    for j in near(t, d, a.h) { for i in near(l, r, a.w) {
        let k = (j * a.w + i) * 3;
        if (0..3).map(|c| a.px[k + c].abs_diff(b.px[k + c]) as u32).sum::<u32>() <= 48 { continue; }
        let p = (i as f64, j as f64);
        if !alike(colour(b, p.0, p.1), paint) { continue; }
        if ![(0., 0.), (4., 0.), (-4., 0.), (0., 4.), (0., -4.)].iter().any(|d| inside(line, (p.0 + d.0, p.1 + d.1))) { n += 4; }
    } }
    n
}

/// What a fill tool will do at this point, as far as a little around this outline: the same picture, with
/// this paint in it.
pub(super) fn poured(img: &Rgb, at: Point, line: &[Point], paint: [i32; 3]) -> Rgb {
    let mut out = Rgb { w: img.w, h: img.h, px: img.px.clone() };
    let [l, t, r, b] = edges(line).map(|v| v.max(0.));
    let (left, top) = ((l as usize).saturating_sub(34), (t as usize).saturating_sub(34));
    let (right, low) = ((r as usize + 34).min(img.w), (b as usize + 34).min(img.h));
    let (x, y) = (at.0.max(0.) as usize, at.1.max(0.) as usize);
    if x < left || y < top || x >= right || y >= low { return out; }
    let (base, wide) = (colour(img, at.0, at.1), right - left);
    let mut seen = vec![false; wide * (low - top)];
    let mut todo = vec![(x, y)];
    while let Some((x, y)) = todo.pop() {
        if std::mem::replace(&mut seen[(y - top) * wide + x - left], true) || !alike(colour(img, x as f64, y as f64), base) { continue; }
        for c in 0..3 { out.px[(y * img.w + x) * 3 + c] = paint[c] as u8; }
        if x > left { todo.push((x - 1, y)); }
        if x + 1 < right { todo.push((x + 1, y)); }
        if y > top { todo.push((x, y - 1)); }
        if y + 1 < low { todo.push((x, y + 1)); }
    }
    out
}

/// Where paint ran through this outline: the parts of it that have taken this colour, a little longer than the gap.
pub(super) fn leaks(was: &Rgb, now: &Rgb, line: &[Point], paint: [i32; 3], scale: f64) -> Vec<Vec<Point>> {
    let points = sketch::even(line, scale);
    let through: Vec<bool> = points.iter().map(|p| alike(colour(now, p.0, p.1), paint) && !alike(colour(was, p.0, p.1), paint)).collect();
    runs(&through, 1).map(|(from, to)| points[from.saturating_sub(4)..(to + 4).min(points.len())].to_vec()).collect()
}
/// Where so many of these in a row are true, or more.
fn runs(all: &[bool], least: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || loop {
        while i < all.len() && !all[i] { i += 1; }
        if i >= all.len() { return None; }
        let from = i;
        while i < all.len() && all[i] { i += 1; }
        if i - from >= least { return Some((from, i)); }
    })
}
/// Which parts of these lines, each with its colour, cannot be seen after they were drawn: the number of
/// the line, and the gap with a bit of the line on either side. When most of them are missing it was no
/// hiccup of the app, and none are named.
pub(super) fn missed(was: &Rgb, now: &Rgb, lines: &[(Option<[i32; 3]>, Vec<Point>)], scale: f64) -> Vec<(usize, Vec<Point>)> {
    if was.w != now.w || was.h != now.h { return vec![]; }
    let r = (1.5 * scale).ceil() as i32;
    let (mut out, mut all, mut gone) = (vec![], 0, 0);
    for (k, (ink, line)) in lines.iter().enumerate() {
        let points = sketch::even(line, 2. * scale);
        let off: Vec<bool> = points.iter().map(|p| !(-r..=r).any(|y| (-r..=r).any(|x| {
            let at = (p.0 + f64::from(x), p.1 + f64::from(y));
            let (a, b) = (colour(was, at.0, at.1), colour(now, at.0, at.1));
            (0..3).any(|c| (a[c] - b[c]).abs() > 40) || ink.is_some_and(|i| (0..3).all(|c| (i[c] - b[c]).abs() <= 40))
        }))).collect();
        all += off.len();
        gone += off.iter().filter(|o| **o).count();
        out.extend(runs(&off, 3).map(|(from, to)| (k, points[from.saturating_sub(3)..(to + 3).min(points.len())].to_vec())));
    }
    if gone * 4 > all { return vec![]; }
    out
}

/// How many pixels of these two pictures differ, and the part of the picture where they do.
pub(super) fn differ(a: &Rgb, b: &Rgb, area: [usize; 4]) -> (usize, [usize; 4]) { differs(a, b, area, 48) }
/// The same, with how much all three colours of a pixel together have to change.
pub(super) fn differs(a: &Rgb, b: &Rgb, [x, y, w, h]: [usize; 4], least: u32) -> (usize, [usize; 4]) {
    if a.w != b.w || a.h != b.h { return (0, [0; 4]); }
    let (mut n, mut lo, mut hi) = (0, (usize::MAX, usize::MAX), (0, 0));
    for j in y.min(a.h)..(y + h).min(a.h) {
        for i in x.min(a.w)..(x + w).min(a.w) {
            let k = (j * a.w + i) * 3;
            if (0..3).map(|c| a.px[k + c].abs_diff(b.px[k + c]) as u32).sum::<u32>() > least {
                n += 1;
                lo = (lo.0.min(i), lo.1.min(j));
                hi = (hi.0.max(i + 1), hi.1.max(j + 1));
            }
        }
    }
    (n, if n == 0 { [0; 4] } else { [lo.0, lo.1, hi.0 - lo.0, hi.1 - lo.1] })
}

/// The largest plain area of a picture: where a drawing goes, mostly. Paper is white: the grey
/// around a sheet can be larger than the sheet.
pub(super) fn plain(img: &Rgb) -> Option<[usize; 4]> {
    const CELL: usize = 8;
    let (cols, rows) = (img.w / CELL, img.h / CELL);
    if cols < 4 || rows < 4 { return None; }
    let near = |a: [i32; 3], b: [i32; 3]| (0..3).all(|c| (a[c] - b[c]).abs() <= 7);
    let at = |x: usize, y: usize| { let k = (y * img.w + x) * 3; [0, 1, 2].map(|c| img.px[k + c] as i32) };
    let cell = |c: usize, r: usize| -> Option<[i32; 3]> {
        let first = at(c * CELL + CELL / 2, r * CELL + CELL / 2);
        (0..CELL * CELL).all(|i| near(first, at(c * CELL + i % CELL, r * CELL + i / CELL))).then_some(first)
    };
    let mut above: Vec<(Option<[i32; 3]>, usize)> = vec![(None, 0); cols];
    let mut best = (0, 0, [0; 4]);
    for r in 0..rows {
        for (c, up) in above.iter_mut().enumerate() {
            let now = cell(c, r);
            *up = (now, match (now, up.0) { (Some(a), Some(b)) if near(a, b) => up.1 + 1, (Some(_), _) => 1, _ => 0 });
        }
        for left in 0..cols {
            let Some(colour) = above[left].0 else { continue };
            let worth = if colour.iter().all(|c| *c > 246) { 4 } else { 1 };
            let mut high = usize::MAX;
            for right in left..cols {
                if above[right].0.is_none_or(|c| !near(c, colour)) { break; }
                high = high.min(above[right].1);
                let size = high * (right + 1 - left);
                if size * worth > best.0 { best = (size * worth, size, [left * CELL, (r + 1 - high) * CELL, (right + 1 - left) * CELL, high * CELL]); }
            }
        }
    }
    (best.1 * CELL * CELL > img.w * img.h / 12).then_some(best.2)
}

/// The paper, and what stands on it, each thing as one box, the largest first: all in this part of the
/// picture that the paper around it does not reach. `free` is a plain piece of the paper.
pub(super) fn things(img: &Rgb, free: [usize; 4], sheet: [usize; 4]) -> ([usize; 4], Vec<[usize; 4]>) {
    // Cells of two pixels, and all four of one have to be paper: a thin line holds it back too.
    const CELL: usize = 2;
    let (left, top) = (sheet[0] / CELL, sheet[1] / CELL);
    let (cols, rows) = ((sheet[2] / CELL).min((img.w / CELL).saturating_sub(left)), (sheet[3] / CELL).min((img.h / CELL).saturating_sub(top)));
    let mid = (free[0] + free[2] / 2, free[1] + free[3] / 2);
    let paper = colour(img, mid.0 as f64, mid.1 as f64);
    let plain = |c: usize, r: usize| (0..CELL * CELL).all(|i| alike(colour(img, ((left + c) * CELL + i % CELL) as f64, ((top + r) * CELL + i / CELL) as f64), paper));
    let (Some(c), Some(r)) = ((mid.0 / CELL).checked_sub(left).filter(|c| *c < cols), (mid.1 / CELL).checked_sub(top).filter(|r| *r < rows)) else { return (sheet, vec![]) };
    let mut seen = vec![false; cols * rows];
    let mut next = vec![r * cols + c];
    seen[next[0]] = true;
    let mut bounds = [c, r, c, r];
    while let Some(i) = next.pop() {
        let (c, r) = (i % cols, i / cols);
        bounds = [bounds[0].min(c), bounds[1].min(r), bounds[2].max(c), bounds[3].max(r)];
        for (c, r) in [(c.wrapping_sub(1), r), (c + 1, r), (c, r.wrapping_sub(1)), (c, r + 1)] {
            if c < cols && r < rows && !seen[r * cols + c] && plain(c, r) { seen[r * cols + c] = true; next.push(r * cols + c); }
        }
    }
    let mut all = vec![];
    let boxed = |e: [usize; 4]| [(left + e[0]) * CELL, (top + e[1]) * CELL, (e[2] + 1 - e[0]) * CELL, (e[3] + 1 - e[1]) * CELL];
    for start in 0..seen.len() {
        let inside = |c: usize, r: usize| (bounds[0]..=bounds[2]).contains(&c) && (bounds[1]..=bounds[3]).contains(&r);
        if seen[start] || !inside(start % cols, start / cols) { continue; }
        seen[start] = true;
        let (mut next, mut e) = (vec![start], [usize::MAX, usize::MAX, 0, 0]);
        while let Some(i) = next.pop() {
            let (c, r) = (i % cols, i / cols);
            e = [e[0].min(c), e[1].min(r), e[2].max(c), e[3].max(r)];
            // Strokes with a small gap between them are one thing.
            for r in r.saturating_sub(3)..=r + 3 { for c in c.saturating_sub(3)..=c + 3 {
                if inside(c, r) && !seen[r * cols + c] { seen[r * cols + c] = true; next.push(r * cols + c); }
            } }
        }
        all.push(boxed(e));
    }
    all.sort_by_key(|b| std::cmp::Reverse(b[2] * b[3]));
    (boxed(bounds), all)
}
/// The colour that most of what stands in this box has, apart from the paper.
pub(super) fn mostly(img: &Rgb, [x, y, w, h]: [usize; 4], paper: [i32; 3]) -> Option<[u8; 3]> {
    let mut all: std::collections::HashMap<[i32; 3], usize> = Default::default();
    for y in y..(y + h).min(img.h) { for x in x..(x + w).min(img.w) {
        let c = colour(img, x as f64, y as f64);
        if (0..3).any(|k| (c[k] - paper[k]).abs() > 60) { *all.entry(c.map(|v| v / 24)).or_default() += 1; }
    } }
    all.into_iter().max_by_key(|(c, n)| (*n, *c)).map(|(c, _)| c.map(|v| (v * 24 + 12).min(255) as u8))
}
/// What is free to the left and right of one of these things, above and below it: as high or as wide as
/// it is, up to the next thing or the edge of the paper.
pub(super) fn sides(all: &[[f64; 4]], which: usize, sheet: [f64; 4], gap: f64, least: f64) -> [Option<[f64; 4]>; 4] {
    let [x, y, w, h] = all[which];
    let others = || all.iter().enumerate().filter(move |(i, _)| *i != which).map(|(_, o)| *o);
    let rows = |o: &[f64; 4]| o[1] < y + h && y < o[1] + o[3];
    let columns = |o: &[f64; 4]| o[0] < x + w && x < o[0] + o[2];
    let left = others().filter(rows).filter(|o| o[0] < x).map(|o| (o[0] + o[2]).min(x)).fold(sheet[0], f64::max);
    let right = others().filter(rows).filter(|o| o[0] + o[2] > x + w).map(|o| o[0].max(x + w)).fold(sheet[0] + sheet[2], f64::min);
    let above = others().filter(columns).filter(|o| o[1] < y).map(|o| (o[1] + o[3]).min(y)).fold(sheet[1], f64::max);
    let below = others().filter(columns).filter(|o| o[1] + o[3] > y + h).map(|o| o[1].max(y + h)).fold(sheet[1] + sheet[3], f64::min);
    [[left + gap, y, x - left - gap * 2., h], [x + w + gap, y, right - x - w - gap * 2., h], [x, above + gap, w, y - above - gap * 2.], [x, y + h + gap, w, below - y - h - gap * 2.]]
        .map(|b| (b[2] >= least && b[3] >= least).then_some(b))
}

/// Where the background shows between things: points of this box in the colour that most of it has and
/// outside of all these outlines, the ones far from any line first.
pub(super) fn ground(img: &Rgb, [x, y, w, h]: [f64; 4], lines: &[Vec<Point>], paper: Option<[i32; 3]>) -> Vec<(Point, [i32; 3])> {
    let mut found: Vec<(Point, [i32; 3], f64)> = vec![];
    for j in 0..18 { for i in 0..28 {
        let p = (x + w * (i as f64 + 0.5) / 28., y + h * (j as f64 + 0.5) / 18.);
        if p.0 < 5. || p.1 < 5. || p.0 + 5. >= img.w as f64 || p.1 + 5. >= img.h as f64 { continue; }
        let c = colour(img, p.0, p.1);
        if (-4..=4).any(|b| (-4..=4).any(|a| !alike(c, colour(img, p.0 + a as f64, p.1 + b as f64)))) || lines.iter().any(|l| inside(l, p)) { continue; }
        let far = lines.iter().flat_map(|l| l.iter().step_by(3)).map(|q| (p.0 - q.0).hypot(p.1 - q.1)).fold(f64::MAX, f64::min);
        found.push((p, c, far.min(p.0 - x).min(p.1 - y).min(x + w - p.0).min(y + h - p.1)));
    } }
    let Some(paper) = paper.or_else(|| found.iter().map(|f| (f.1, found.iter().filter(|o| alike(o.1, f.1)).count())).max_by_key(|f| f.1).map(|f| f.0)) else { return vec![] };
    found.retain(|f| alike(f.1, paper));
    found.sort_by(|a, b| b.2.total_cmp(&a.2));
    found.into_iter().map(|f| (f.0, f.1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paint_goes_everywhere_in_its_shape_but_not_into_others() {
        let mut img = Rgb { w: 200, h: 200, px: vec![255; 200 * 200 * 3] };
        let wall = vec![(20., 20.), (180., 20.), (180., 180.), (20., 180.), (20., 20.)];
        let window = vec![(40., 40.), (80., 40.), (80., 80.), (40., 80.), (40., 40.)];
        let mut ink = |x: usize, y: usize| for c in 0..3 { img.px[(y * 200 + x) * 3 + c] = 0 };
        // A line across the wall makes two parts of it.
        for i in 20..180 { for t in 0..3 { ink(i, 20 + t); ink(i, 178 + t); ink(20 + t, i); ink(178 + t, i); ink(120 + t, i); } }
        for i in 40..80 { for t in 0..3 { ink(i, 40 + t); ink(i, 78 + t); ink(40 + t, i); ink(78 + t, i); } }
        let parts = bare(&img, &wall, &[window.clone()], None, &[[0; 3]]);
        assert!(parts.len() == 2 && parts[0].cells.len() > parts[1].cells.len() && parts[0].mid.0 < 120. && parts[1].mid.0 > 120. && !inside(&window, parts[0].mid));
        assert_eq!(bare(&img, &wall, &[], None, &[[0; 3]]).len(), 3);
        assert!(bare(&img, &wall, &[], Some([255; 3]), &[[0; 3]]).is_empty() && size(&window) == 1600.);
        let mut other = img.clone();
        // Ten rows across all of it: 32 pixels of each are clearly outside.
        for i in 100 * 200..110 * 200 { for c in 0..3 { other.px[i * 3 + c] = 90; } }
        assert!((280..=360).contains(&spilled(&img, &other, &wall, [90; 3])) && spilled(&img, &other, &wall, [7; 3]) == 0, "{}", spilled(&img, &other, &wall, [90; 3]));
        // Around it, and not in it.
        let around = ground(&img, [0., 0., 200., 200.], &[wall.clone()], None);
        assert!(!around.is_empty() && around.iter().all(|(p, c)| !inside(&wall, *p) && *c == [255; 3]));
    }
    #[test]
    fn paint_that_would_run_out_is_foreseen() {
        // A box with a hole in its side, and one without.
        for hole in [0, 3] {
            let mut img = Rgb { w: 200, h: 160, px: vec![255; 200 * 160 * 3] };
            for i in 0..=100 { for (x, y) in [(40 + i, 40), (40 + i, 120), (40, 40 + (i * 4 / 5)), (140, 40 + (i * 4 / 5))] {
                if x != 140 || y < 70 || y >= 70 + hole { let k = (y * 200 + x) * 3; img.px[k..k + 3].fill(0); }
            } }
            let line = [(40., 40.), (140., 40.), (140., 120.), (40., 120.), (40., 40.)];
            let then = poured(&img, (90., 80.), &line, [200, 0, 0]);
            assert_eq!((colour(&then, 60., 60.), colour(&then, 40., 80.)), ([200, 0, 0], [0; 3]));
            assert_eq!((spilled(&img, &then, &line, [200, 0, 0]) > 500, leaks(&img, &then, &line, [200, 0, 0], 1.).len()), (hole > 0, usize::from(hole > 0)));
        }
    }
    #[test]
    fn gaps_and_narrow_strips_are_found() {
        let mut img = Rgb { w: 200, h: 200, px: vec![255; 200 * 200 * 3] };
        let paper = img.clone();
        let wall = vec![(20., 20.), (180., 20.), (180., 180.), (20., 180.), (20., 20.)];
        let mut ink = |x: usize, y: usize| for c in 0..3 { img.px[(y * 200 + x) * 3 + c] = 0 };
        // A line beside its left edge leaves a strip of six pixels. The corner at the top right was cut off.
        for i in 19..182 { for t in 0..3 { if i < 150 { ink(i, 19 + t); } if i > 50 { ink(179 + t, i); } ink(i, 179 + t); ink(19 + t, i); ink(28 + t, i); } }
        for i in 0..32 { for t in 0..3 { ink(149 + i, 19 + i + t); } }
        // The strip is not among them, and what the corner cut off is.
        assert_eq!(bare(&img, &wall, &[], None, &[[0; 3]]).len(), 2);
        let mut painted = img.clone();
        for y in 22..179 { for x in 31..179 { if painted.px[(y * 200 + x) * 3] == 255 { painted.px[(y * 200 + x) * 3 + 1] = 90; } } }
        let left = slivers(&painted, &wall, &[], [255; 3]);
        assert!(left.len() == 1 && (22. ..28.).contains(&left[0].mid.0), "{:?}", left.iter().map(|p| (p.mid, p.area)).collect::<Vec<_>>());
        // What a shape shows, whatever crosses it, and also when it is painted with ink.
        let (thin, inks) = (vec![(26., 60.), (33., 60.), (33., 120.), (26., 120.), (26., 60.)], [[0; 3]]);
        assert_eq!((shown_in(&painted, &wall, &[], &inks, 1.), shown_in(&img, &wall, &[], &inks, 1.), shown_in(&img, &thin, &[], &inks, 1.)), (Some([255, 90, 255]), Some([255; 3]), Some([0; 3])));
        // It is known which part of the line is not there, and that one line is as it should be.
        let lines = [(Some([0; 3]), wall.clone()), (Some([0; 3]), vec![(29., 20.), (29., 180.)])];
        let gaps = missed(&paper, &img, &lines, 1.);
        assert!(gaps.len() == 1 && gaps[0].0 == 0 && gaps[0].1.iter().any(|p| (p.0 - 180.).hypot(p.1 - 20.) < 2.), "{gaps:?}");
        let [l, t, r, b] = edges(&gaps[0].1);
        assert!((135. ..152.).contains(&l) && t == 20. && r == 180. && (48. ..64.).contains(&b), "{l} {t} {r} {b}");
        // Nothing of it was drawn: that is another matter.
        assert!(missed(&paper, &paper, &lines, 1.).is_empty());
        // Paint ran out at the bottom.
        let mut out = img.clone();
        for y in 100..200 { for x in 60..70 { for c in 0..3 { out.px[(y * 200 + x) * 3 + c] = [9, 200, 9][c]; } } }
        let at = leaks(&img, &out, &wall, [9, 200, 9], 1.);
        assert!(at.len() == 1 && edges(&at[0])[0] < 60. && edges(&at[0])[2] > 69. && at[0].iter().all(|p| p.1 == 180.), "{at:?}");
    }
    #[test]
    fn a_small_ring_is_painted_in_its_middle() {
        let ring: Vec<Point> = (0..=24).map(|i| { let a = i as f64 / 24. * std::f64::consts::TAU; (50. + 8. * a.cos(), 40. + 8. * a.sin()) }).collect();
        let (at, far) = deepest(&ring, &[]);
        assert!((at.0 - 50.).hypot(at.1 - 40.) < 1. && (7. ..8.1).contains(&far), "{at:?} {far}");
        // Not where something else lies in it.
        let pupil: Vec<Point> = ring.iter().map(|p| (50. + (p.0 - 50.) * 0.4 + 3., 40. + (p.1 - 40.) * 0.4)).collect();
        assert!(deepest(&ring, &[pupil]).0.0 < 47.);
    }
    #[test]
    fn a_grid_is_covered_as_each_of_its_points_would_be() {
        let odd = [(3., 2.), (40., 9.), (22., 20.), (44., 41.), (5., 38.), (15., 21.), (3., 2.)];
        let all = cover(&odd, (0., 0.), 2., 25, 25);
        for (i, c) in all.iter().enumerate() { assert_eq!(*c, inside(&odd, ((i % 25) as f64 * 2. + 1., (i / 25) as f64 * 2. + 1.)), "{i}"); }
        assert!(all.iter().filter(|c| **c).count() > 100);
    }
    #[test]
    fn what_stands_on_the_paper_is_found() {
        let mut img = Rgb { w: 400, h: 300, px: vec![90; 400 * 300 * 3] };
        for y in 40..260 { for x in 80..380 { for c in 0..3 { img.px[(y * 400 + x) * 3 + c] = 255; } } }
        let all = [0, 0, 400, 300];
        assert_eq!(things(&img, plain(&img).unwrap(), all), ([80, 40, 300, 220], vec![]), "bare paper");
        // A house of thin lines with a door in it, a roof just above it, and a small sun with a colour.
        let mut line = |a: (usize, usize), b: (usize, usize)| for i in 0..=200 { let (x, y) = (a.0 as f64 + (b.0 as f64 - a.0 as f64) * i as f64 / 200., a.1 as f64 + (b.1 as f64 - a.1 as f64) * i as f64 / 200.); let k = (y.round() as usize * 400 + x.round() as usize) * 3; img.px[k..k + 3].fill(0); };
        for (a, b) in [((100, 180), (200, 180)), ((200, 180), (200, 250)), ((200, 250), (100, 250)), ((100, 250), (100, 180)), ((140, 210), (160, 210)), ((160, 210), (160, 250)), ((140, 250), (140, 210)), ((96, 176), (150, 130)), ((150, 130), (204, 176)), ((204, 176), (96, 176))] { line(a, b); }
        for y in 60..84 { for x in 330..354 { img.px[(y * 400 + x) * 3 + 2] = 0; } }
        let (sheet, found) = things(&img, plain(&img).unwrap(), all);
        assert_eq!(sheet, [80, 40, 300, 220]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!((94..=96).contains(&found[0][0]) && (128..=130).contains(&found[0][1]) && (108..=112).contains(&found[0][2]) && (120..=124).contains(&found[0][3]), "{found:?}");
        assert_eq!(found[1], [330, 60, 24, 24]);
        // Only this part of the picture is the sheet.
        assert_eq!(things(&img, plain(&img).unwrap(), [220, 40, 160, 220]).1, [[330, 60, 24, 24]]);
    }
    #[test]
    fn what_is_free_beside_a_thing() {
        let (sheet, house, sun, bush) = ([0., 0., 900., 600.], [400., 200., 200., 300.], [420., 20., 60., 60.], [100., 400., 120., 100.]);
        let all = [house, sun, bush];
        // The bush is in the way on the left, the sun above. Below there is too little room.
        assert_eq!(sides(&all, 0, sheet, 10., 120.), [Some([230., 200., 160., 300.]), Some([610., 200., 280., 300.]), None, None]);
        assert_eq!(sides(&all, 0, sheet, 10., 80.), [Some([230., 200., 160., 300.]), Some([610., 200., 280., 300.]), Some([400., 90., 200., 100.]), Some([400., 510., 200., 80.])]);
        // Where two overlap nothing is free between them.
        assert_eq!(sides(&[house, [560., 300., 200., 50.]], 0, sheet, 10., 20.)[1], None);
    }
    #[test]
    fn the_free_area_is_the_canvas() {
        let mut img = Rgb { w: 400, h: 300, px: vec![90; 400 * 300 * 3] };
        for y in 40..260 { for x in 80..380 { for c in 0..3 { img.px[(y * 400 + x) * 3 + c] = 255; } } }
        // Words on the grey part around it.
        for i in 0..400 * 40 { if i % 3 == 0 { img.px[i * 3] = 10; } }
        let [x, y, w, h] = plain(&img).unwrap();
        assert!((80..90).contains(&x) && (40..50).contains(&y) && w > 280 && h > 200, "{x} {y} {w} {h}");
        let mut other = img.clone();
        for x in 100..200 { other.px[(100 * 400 + x) * 3] = 0; }
        assert_eq!(differ(&img, &other, [0, 0, 400, 300]), (100, [100, 100, 100, 1]));
        // A small sheet on a large grey table.
        let mut img = Rgb { w: 800, h: 500, px: vec![128; 800 * 500 * 3] };
        for y in 20..240 { for x in 40..400 { for c in 0..3 { img.px[(y * 800 + x) * 3 + c] = 255; } } }
        let [x, y, w, h] = plain(&img).unwrap();
        assert!((40..50).contains(&x) && (20..30).contains(&y) && w > 340 && h > 200, "{x} {y} {w} {h}");
    }
}
