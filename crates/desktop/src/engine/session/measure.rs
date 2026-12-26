//! What came of a drag, measured in the pictures before and after it: where the thing lies now, where its
//! middle is, and how much is free beside it. A small model guesses such distances badly, and in an app
//! that draws everything itself (the timeline of a video editor) nothing else tells them.
use super::{paint::{alike, colour}, Session};
use crate::{capture::shot::Rgb, platform::Point};
use std::sync::Arc;

/// A drag that was just done: the picture before it, and both of its ends as parts of the window.
pub(super) struct Drag { pub was: Arc<Rgb>, pub from: Point, pub to: Point }
type Pixel = (usize, usize);
type Area = [usize; 4];
/// One and the same colour: in a dark window the row and the name before it differ by a few steps only.
fn same(a: [i32; 3], b: [i32; 3]) -> bool { (0..3).all(|c| (a[c] - b[c]).abs() <= 3) }

/// The plain field around a pixel: its colour, and the box around all of that colour that hangs together.
/// Not when that is most of the picture, or next to nothing.
fn field(img: &Rgb, at: Pixel) -> Option<([i32; 3], Area)> {
    let paper = colour(img, at.0 as f64, at.1 as f64);
    let mut seen = vec![false; img.w * img.h];
    let is = |x: usize, y: usize| same(colour(img, x as f64, y as f64), paper);
    // How many pixels hang together with this one, and from where to where they go.
    let mut spread = |at: Pixel| {
        let (mut next, mut n, mut e) = (vec![at], 0, [at.0, at.1, at.0, at.1]);
        *seen.get_mut(at.1 * img.w + at.0).filter(|s| !**s)? = true;
        while let Some((x, y)) = next.pop() {
            n += 1;
            e = [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)];
            for (x, y) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if x < img.w && y < img.h && !seen[y * img.w + x] && is(x, y) { seen[y * img.w + x] = true; next.push((x, y)); }
            }
        }
        Some((n, e))
    };
    let (mut n, [mut l, mut t, mut r, mut b]) = spread(at)?;
    // What lies in a row, and the line of a playhead, cut it into pieces: all that begin and end at the
    // same height are one row. The same for a column.
    let wide = r - l >= b - t;
    for k in 0..if wide { img.w } else { img.h } {
        let p = if wide { (k, (t + b) / 2) } else { ((l + r) / 2, k) };
        if !is(p.0, p.1) { continue; }
        let Some((more, e)) = spread(p) else { continue };
        let near = |a: usize, b: usize| a.abs_diff(b) < 4;
        if if wide { near(e[1], t) && near(e[3], b) } else { near(e[0], l) && near(e[2], r) } { n += more; [l, t, r, b] = [l.min(e[0]), t.min(e[1]), r.max(e[2]), b.max(e[3])]; }
    }
    let (w, h) = (r + 1 - l, b + 1 - t);
    (w * h * 2 < img.w * img.h && w.max(h) * 8 > img.w.min(img.h) && w.min(h) * 60 > img.h && n * 10 > w * h).then_some((paper, [l, t, w, h]))
}

/// The box around the pixels that `counts` names, those that hang together and are nearest to this one.
fn thing([x, y, w, h]: Area, near: Pixel, far: usize, counts: &dyn Fn(usize, usize) -> bool) -> Option<Area> {
    const GAP: usize = 3;
    let off = |i: usize, j: usize| i.abs_diff(near.0).max(j.abs_diff(near.1));
    let from = (y..y + h).flat_map(|j| (x..x + w).map(move |i| (i, j))).filter(|(i, j)| off(*i, *j) <= far && counts(*i, *j)).min_by_key(|(i, j)| off(*i, *j))?;
    let mut seen = vec![false; w * h];
    seen[(from.1 - y) * w + from.0 - x] = true;
    let (mut next, [mut l, mut t, mut r, mut b]) = (vec![from], [from.0, from.1, from.0, from.1]);
    while let Some((i, j)) = next.pop() {
        [l, t, r, b] = [l.min(i), t.min(j), r.max(i), b.max(j)];
        for j in j.saturating_sub(GAP).max(y)..=(j + GAP).min(y + h - 1) { for i in i.saturating_sub(GAP).max(x)..=(i + GAP).min(x + w - 1) {
            let k = (j - y) * w + i - x;
            if !seen[k] && counts(i, j) { seen[k] = true; next.push((i, j)); }
        } }
    }
    let (tw, th) = (r + 1 - l, b + 1 - t);
    (tw > 5 && th > 5 && (tw + 2 < w || th + 2 < h)).then_some([l, t, tw, th])
}

/// The thing that was dragged, and the plain field it lies in.
fn measured(was: &Rgb, now: &Rgb, from: Pixel, to: Pixel) -> Option<(Area, Area)> {
    if (was.w, was.h) != (now.w, now.h) { return None; }
    let at = |img: &Rgb, (x, y): Pixel| colour(img, x as f64, y as f64);
    let within = |[x, y, w, h]: Area, (i, j): Pixel| { let m = was.h / 90; i + m >= x && i < x + w + m && j + m >= y && j < y + h + m };
    let changed = |p: Pixel| !alike(at(was, p), at(now, p));
    // It was dropped on the field. Or an edge was pulled in, or it was pushed along, and the field shows
    // where it was before, at the end that was held or beside it; or it is where the field was before. Pictures
    // on it have any number of colours: what they hide in one of the two is plain to see in the other.
    let mut tried: [Vec<[i32; 3]>; 2] = Default::default();
    let mut all = vec![field(was, to)];
    let along = within([0, to.1, was.w, 1], from).then(|| (0..was.w).map(|x| (x, to.1))).into_iter().flatten();
    for p in std::iter::once(from).chain(along).filter(|p| changed(*p)) {
        for (img, tried) in [now, was].into_iter().zip(&mut tried) {
            let c = at(img, p);
            if tried.len() < 12 && !tried.iter().any(|t| alike(*t, c)) { tried.push(c); all.push(field(img, p).filter(|f| within(f.1, to))); }
        }
    }
    let (paper, area) = all.into_iter().flatten().max_by_key(|(_, [_, _, w, h])| w * h)?;
    let [x, y, w, h] = area;
    // A map or a page that moved as a whole has no such field any more.
    let (mut free, mut still) = (0, 0);
    for j in (y..y + h).step_by(2) { for i in (x..x + w).step_by(2) { if same(at(was, (i, j)), paper) { free += 1; still += usize::from(same(at(now, (i, j)), paper)); } } }
    if still * 4 < free { return None; }
    let other = |i: usize, j: usize| !same(at(now, (i, j)), paper);
    let far = was.h / 12;
    let it = if within(area, from) { thing(area, to, far, &other) }
        // It came from elsewhere: only what is new here, not what lay beside it before.
        else { thing(area, to, far, &|i, j| other(i, j) && changed((i, j))) }?;
    Some((it, area))
}

impl Session {
    /// Something was dragged to where only the picture tells what came of it, and that is not told yet.
    pub fn measures(&self) -> bool { self.dragged.is_some() }
    /// What the last drag brought, in the pixels of the new screenshot.
    pub fn dropped(&mut self) -> Option<String> {
        let drag = self.dragged.take()?;
        let shot = self.shot.as_ref()?;
        let now = shot.whole.as_ref()?;
        let pixel = |p: Point| (((p.0 * now.w as f64) as usize).min(now.w - 1), ((p.1 * now.h as f64) as usize).min(now.h - 1));
        let ([x, y, w, h], [fx, fy, fw, fh]) = measured(&drag.was, now, pixel(drag.from), pixel(drag.to))?;
        let (kx, ky) = (shot.size.0 as f64 / now.w as f64, shot.size.1 as f64 / now.h as f64);
        let (a, b) = (|v: usize| (v as f64 * kx).round(), |v: usize| (v as f64 * ky).round());
        let (side, room, on, all) = if fw >= fh { ("left", a(x - fx), a(fx + fw - x - w), a(fw)) } else { ("top", b(y - fy), b(fy + fh - y - h), b(fh)) };
        let mut beside = if fw >= fh { format!("In its row {room} pixels are free to the left of it and {on} to the right.") } else { format!("In its column {room} pixels are free above it and {on} below.") };
        if room > 3. && room * 6. < all { beside.push_str(&format!(" So it is not at the very {side} end: for that, drag it by its middle {room} pixels further.")); }
        Some(format!("(Measured in the picture: it lies at x {} to {} and y {} to {} now, its middle is {} {}. {beside} Work out places from these numbers.)",
            a(x), a(x + w), b(y), b(y + h), (kx * (x as f64 + w as f64 / 2.)).round(), (ky * (y as f64 + h as f64 / 2.)).round()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DARK: [u8; 3] = [24, 26, 34];
    const LANE: [u8; 3] = [46, 52, 64];
    fn fill(img: &mut Rgb, [x, y, w, h]: Area, c: [u8; 3]) { for j in y..y + h { for i in x..x + w { img.px[(j * img.w + i) * 3..][..3].copy_from_slice(&c); } } }
    /// A clip as editors draw them: a frame, a title bar, and small pictures.
    fn clip(img: &mut Rgb, [x, y, w, h]: Area) {
        fill(img, [x, y, w, h], [70, 150, 210]);
        fill(img, [x + 2, y + 16, w - 4, h - 18], [120, 60, 90]);
        for i in (x + 4..x + w - 30).step_by(40) { fill(img, [i, y + 20, 26, h - 26], [30, 160, 80]); }
    }
    /// Three tracks, 98 pixels from the left.
    fn tracks() -> Rgb {
        let mut img = Rgb { w: 960, h: 700, px: vec![0; 960 * 700 * 3] };
        fill(&mut img, [0, 0, 960, 700], DARK);
        for t in 0..3 { fill(&mut img, [98, 472 + t * 61, 862, 58], LANE); fill(&mut img, [0, 472 + t * 61, 98, 58], [40, 46, 58]); }
        fill(&mut img, [16, 200, 96, 54], [200, 90, 90]);
        img
    }
    #[test]
    fn where_a_clip_lies_after_it_was_dropped() {
        let (was, mut now) = (tracks(), tracks());
        clip(&mut now, [130, 535, 281, 54]);
        // The line of the playhead goes through all tracks.
        fill(&mut now, [98, 434, 2, 220], [250, 80, 90]);
        assert_eq!(measured(&was, &now, (60, 225), (130, 560)), Some(([130, 535, 281, 54], [98, 533, 862, 58])));
        // Beside one that lay there already, and touching it.
        let was = now.clone();
        clip(&mut now, [411, 535, 150, 54]);
        let (it, area) = measured(&was, &now, (60, 225), (420, 560)).unwrap();
        // The line at the very left has become the end of the row.
        assert!(it[0].abs_diff(411) < 4 && (it[0] + it[2]).abs_diff(561) < 2 && area == [100, 533, 860, 58], "{it:?} {area:?}");
    }
    #[test]
    fn where_it_lies_after_an_edge_was_pulled_in() {
        let (mut was, mut now) = (tracks(), tracks());
        clip(&mut was, [110, 474, 420, 54]);
        clip(&mut now, [110, 474, 211, 54]);
        assert_eq!(measured(&was, &now, (529, 500), (320, 500)), Some(([110, 474, 211, 54], [98, 472, 862, 58])));
        // The playhead goes through the whole height, and nothing was pulled in: it is as long as it was.
        let line = |img: &mut Rgb, x: usize| fill(img, [x, 434, 2, 220], [250, 80, 90]);
        let (mut before, mut after) = (was.clone(), was.clone());
        line(&mut before, 98);
        line(&mut after, 315);
        assert_eq!(measured(&before, &after, (529, 500), (315, 500)), Some(([110, 472, 420, 58], [98, 472, 862, 58])));
        // Moved along its own row.
        let mut now = tracks();
        clip(&mut now, [98, 474, 420, 54]);
        assert_eq!(measured(&was, &now, (300, 500), (288, 500)).map(|m| m.0), Some([98, 474, 420, 54]));
        // With photos on it, to the very start of its row and away from there again.
        let film = |x: usize| {
            let mut img = tracks();
            line(&mut img, 100);
            fill(&mut img, [x, 535, 282, 54], [250, 210, 90]);
            for i in 0..70 { fill(&mut img, [x + 1 + i * 4, 551, 4, 33], [(40 + i * 37 % 200) as u8, (30 + i * 91 % 200) as u8, (20 + i * 53 % 200) as u8]); }
            img
        };
        assert_eq!(measured(&film(148), &film(102), (290, 560), (244, 560)), Some(([100, 533, 284, 58], [98, 533, 862, 58])));
        assert_eq!(measured(&film(102), &film(148), (244, 560), (290, 560)), Some(([148, 535, 282, 54], [98, 533, 862, 58])));
    }
    #[test]
    fn a_page_that_moved_as_a_whole_tells_nothing() {
        let was = tracks();
        let mut now = Rgb { w: 960, h: 700, px: vec![90; 960 * 700 * 3] };
        fill(&mut now, [100, 100, 300, 300], [10, 200, 20]);
        assert_eq!(measured(&was, &now, (300, 560), (200, 560)), None);
        assert_eq!(measured(&was, &was, (60, 225), (130, 560)), None);
        // Nothing on one large sheet of paper.
        let sheet = Rgb { w: 960, h: 700, px: vec![255; 960 * 700 * 3] };
        assert_eq!(field(&sheet, (300, 300)), None);
    }
}
