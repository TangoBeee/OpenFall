//! What lights up for a moment: tiles of a memory game, keys that play a tune. Looked at with every picture
//! and told afterwards, in its order, so that nobody has to guess colours, places and times beforehand.
use super::eyes::{self, Area, Blob};
use crate::capture::shot::Rgb;

/// Every other pixel is enough.
const STEP: usize = 2;
/// The smallest side of what counts, in pixels of the picture.
const LEAST: usize = 20;

/// Dark for less than this many seconds, it has not been dark.
const TURN: f64 = 0.13;
/// No game shows something so soon after a press.
const EARLY: f64 = 0.3;

#[derive(Clone, Debug, PartialEq)]
pub struct Flash { pub x: f64, pub y: f64, pub area: Area, pub at: f64 }

/// From when it stood, how it looked then, and how it looked in the end: a ground that fades back changes so
/// slowly that no picture differs from the one before.
struct Frame { at: f64, first: Rgb, late: Rgb }
#[derive(Default)]
pub struct Flashes { area: Area, frames: Vec<Frame>, asked: usize }
impl Flashes {
    pub fn of(area: Area) -> Self { Self { area, ..Default::default() } }
    /// The next picture. Only those that differ are kept.
    pub fn see(&mut self, now: &Rgb, t: f64) {
        let [x, y, w, h] = eyes::within(now, self.area);
        let (nw, nh) = (w / STEP, h / STEP);
        let mut px = Vec::with_capacity(nw * nh * 3);
        for j in 0..nh { for i in 0..nw { px.extend(eyes::pixel(now, x + i * STEP, y + j * STEP)); } }
        let small = Rgb { w: nw, h: nh, px };
        if let Some(l) = self.frames.last_mut().filter(|l| same(&l.late, &small)) { l.late = small; return; }
        self.frames.push(Frame { at: t, first: small.clone(), late: small });
        // More than anybody could remember.
        if self.frames.len() > 400 { self.frames.drain(..100); self.asked = 0; }
    }
    /// What has lit up, once all is dark again for so many seconds. None: not over yet, or nothing was there.
    pub fn over(&mut self, t: f64, quiet: f64) -> Option<Vec<Flash>> {
        let (n, rest) = (self.frames.len(), t - self.frames.last()?.at);
        // The same as before anything lit up, for a while and not in passing? Else it may just as well be lit right now.
        let dark = (0..n - 1).find(|i| self.frames[i + 1].at - self.frames[*i].at > 0.15 && same(&self.frames[*i].late, &self.frames[n - 1].late));
        if rest < if dark.is_some() { quiet } else { quiet.max(2.) } || self.asked == n { return None; }
        self.asked = n;
        let last = &self.frames[n - 1].late;
        let shown = match dark {
            Some(first) => &self.frames[first..],
            // It was lit from the start: what stood there for a while before this.
            None => { let i = (0..n - 1).rev().find(|i| self.frames[i + 1].at - self.frames[*i].at > 0.3)?; &self.frames[i..=i] }
        };
        // Each with the time it was last seen lit, how bright it was, and how dim it has become since.
        let mut all: Vec<(Flash, f64, u32, u32)> = vec![];
        for Frame { at, first: img, late } in shown {
            // Another page is no light on this one.
            let Some(lit) = lit(img, last).filter(|l| dark.is_some() || tiles(l, img, last)) else { continue };
            // It may have gone dark slowly while this picture stood.
            let after = self::lit(late, last);
            let end = |b: &Blob| if after.as_ref().is_none_or(|l| l.iter().any(|o| (o.x - b.x).hypot(o.y - b.y) < b.area[2].max(b.area[3]) as f64 * 0.4)) { until(shown, *at, t) } else { *at };
            for b in lit {
                // A tile that turns over is thin for a moment, and still the same.
                let bright = apart(img, last, &b);
                if let Some(f) = all.iter_mut().rev().find(|f| at - f.1 < TURN && near(&f.0, &b)) {
                    f.1 = end(&b);
                    if b.size > f.0.area[2] * f.0.area[3] { f.0.area = b.area; }
                    if bright > f.2 && f.3 == f.2 { (f.2, f.3) = (bright, bright); }
                    f.3 = f.3.min(bright);
                    // It went dimmer and is as bright again: the same one a second time.
                    if f.3 * 10 >= f.2 * 8 || bright * 10 < f.2 * 9 { continue; }
                }
                all.push((Flash { x: b.x, y: b.y, area: b.area, at: *at }, end(&b), bright, bright));
            }
        }
        // What the last press lit up, or what is left of the round before, is none of it.
        if all.iter().any(|f| f.0.at > EARLY) { all.retain(|f| f.0.at > EARLY); }
        let [x, y, ..] = self.area;
        let out: Vec<Flash> = all.into_iter().map(|(f, ..)| Flash { x: x as f64 + f.x * STEP as f64, y: y as f64 + f.y * STEP as f64, area: [x + f.area[0] * STEP, y + f.area[1] * STEP, f.area[2] * STEP, f.area[3] * STEP], at: f.at }).collect();
        (!out.is_empty()).then_some(out)
    }
}
/// A picture stands until the next one that differs.
fn until(all: &[Frame], at: f64, end: f64) -> f64 { all.iter().find(|f| f.at > at).map_or(end, |f| f.at) }
/// How far its middle is from what it looks like when it is dark.
fn apart(a: &Rgb, dark: &Rgb, b: &Blob) -> u32 { let at = |i: &Rgb| eyes::pixel(i, (b.x as usize).min(i.w - 1), (b.y as usize).min(i.h - 1)); let (a, d) = (at(a), at(dark)); (0..3).map(|c| a[c].abs_diff(d[c]) as u32).sum() }
/// Nothing else differs but some boxes of one size.
fn tiles(lit: &[Blob], a: &Rgb, dark: &Rgb) -> bool {
    let (most, least) = lit.iter().fold((0, usize::MAX), |(m, l), b| { let n = b.area[2] * b.area[3]; (m.max(n), l.min(n)) });
    let other = a.px.chunks_exact(3).zip(dark.px.chunks_exact(3)).filter(|(a, b)| far(a, b)).count();
    !lit.is_empty() && most * 2 <= least * 3 && lit.iter().map(|b| b.size).sum::<usize>() * 10 >= other * 9
}
fn near(f: &Flash, b: &Blob) -> bool { let [_, _, w, h] = f.area; (f.x - b.x).abs() < (w.max(b.area[2]) as f64) * 0.4 && (f.y - b.y).abs() < (h.max(b.area[3]) as f64) * 0.4 }
fn far(a: &[u8], b: &[u8]) -> bool { a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>() > 48 }
/// But for a digit that counts, or a pointer.
fn same(a: &Rgb, b: &Rgb) -> bool {
    if (a.w, a.h) != (b.w, b.h) { return false; }
    let other = a.px.chunks_exact(3).zip(b.px.chunks_exact(3)).filter(|(a, b)| far(a, b)).count();
    other * (STEP * STEP) < LEAST * LEAST / 2
}
/// What looks otherwise here than when all is dark: full boxes or discs. None when all of it does: then the
/// ground itself changed for a moment, and nothing can be told.
fn lit(img: &Rgb, dark: &Rgb) -> Option<Vec<Blob>> {
    if (img.w, img.h) != (dark.w, dark.h) { return None; }
    let px = img.px.chunks_exact(3).zip(dark.px.chunks_exact(3)).flat_map(|(a, b)| if far(a, b) { [255; 3] } else { [0; 3] }).collect();
    let mask = Rgb { w: img.w, h: img.h, px };
    let all = eyes::blobs(&mask, [0, 0, img.w, img.h], |c| c[0] > 0, 12, true);
    if all.iter().any(|b| b.area[2] * b.area[3] * 10 > img.w * img.h * 6) { return None; }
    Some(all.into_iter().filter(|b| b.area[2] * STEP >= LEAST && b.area[3] * STEP >= LEAST && b.size * 10 >= b.area[2] * b.area[3] * 6).collect())
}

/// What stands on the ground of this place, each as one whatever colours it has: a target with rings, a card.
pub fn objects(img: &Rgb, area: Area) -> Vec<Blob> {
    let ground = eyes::backdrop(img, area);
    eyes::blobs(img, area, |c| !eyes::like(c, ground, 0.07), 60, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn board(lit: &[usize], ground: u8) -> Rgb {
        let mut img = Rgb { w: 400, h: 400, px: [ground, 100, 200].repeat(160_000) };
        for i in 0..9 { let (x, y) = (20 + i % 3 * 125, 20 + i / 3 * 125); for j in y..y + 110 { for k in x..x + 110 { img.px[(j * 400 + k) * 3..][..3].copy_from_slice(if lit.contains(&i) { &[255; 3] } else { &[30, 80, 170] }); } } }
        img
    }
    fn at(f: &[Flash]) -> Vec<usize> { f.iter().map(|f| ((f.y - 20.) / 125.) as usize * 3 + ((f.x - 20.) / 125.) as usize).collect() }
    fn film(all: &[(f64, &[usize], u8)], quiet: f64) -> (f64, Vec<usize>) {
        let mut f = Flashes::of([0, 0, 400, 400]);
        let mut t = 0.;
        while t < 20. {
            let now = all.iter().rev().find(|s| s.0 <= t).unwrap();
            f.see(&board(now.1, now.2), t);
            if let Some(v) = f.over(t, quiet) { return (t, at(&v)); }
            t += 0.033;
        }
        (t, vec![])
    }
    #[test]
    fn what_lights_up_is_told_in_its_order() {
        // The same one twice counts twice.
        let (t, got) = film(&[(0., &[], 40), (1., &[4], 40), (1.4, &[], 40), (1.6, &[0], 40), (2., &[], 40), (2.2, &[0], 40), (2.6, &[], 40), (2.8, &[8], 40), (3.2, &[], 40)], 0.7);
        assert!(got == [4, 0, 0, 8] && (3.8..4.1).contains(&t), "{t} {got:?}");
        // All at once, and lit for longer than the pause: not told before they are dark again.
        let (t, mut got) = film(&[(0., &[], 40), (0.6, &[1, 5, 6], 40), (1.9, &[], 40)], 0.7);
        got.sort();
        assert!(got == [1, 5, 6] && t > 2.5, "{t} {got:?}");
        // Lit from the first picture on.
        let (t, mut got) = film(&[(0., &[2, 3], 40), (1.2, &[], 40)], 0.7);
        got.sort();
        assert!(got == [2, 3] && t > 2.5, "{t} {got:?}");
        // They turn over when they light up, and stand lit for longer than the pause.
        let (t, mut got) = film(&[(0., &[], 40), (0.6, &[1, 5], 40), (0.64, &[1], 40), (0.68, &[], 90), (0.72, &[1, 5], 40), (1.9, &[], 40)], 0.7);
        got.sort();
        assert!(got == [1, 5] && t > 2.5, "{t} {got:?}");
        // The same one twice, with a moment between in which it only gets dimmer.
        let mut f = Flashes::of([0, 0, 400, 400]);
        let (mut t, mut got) = (0., None);
        while t < 5. && got.is_none() {
            let mut img = board(if (0.5..1.5).contains(&t) { &[4] } else { &[] }, 40);
            if (1. ..1.05).contains(&t) { for p in img.px.chunks_exact_mut(3).filter(|p| p[0] == 255) { p.copy_from_slice(&[180, 190, 220]); } }
            f.see(&img, t);
            got = f.over(t, 0.7).map(|v| at(&v));
            t += 0.033;
        }
        assert_eq!(got, Some(vec![4, 4]));
        // Another page comes up and stays: nothing has lit up there.
        let mut f = Flashes::of([0, 0, 400, 400]);
        for i in 0..200 {
            let t = i as f64 * 0.033;
            let mut img = board(&[], 40);
            if t > 1. { img.px = [40, 100, 200].repeat(160_000); for y in 60..100 { for x in 100..300 { img.px[(y * 400 + x) * 3..][..3].copy_from_slice(&[255, 210, 85]); } } }
            f.see(&img, t);
            assert_eq!(f.over(t, 0.7), None, "{t}");
        }
        // The ground flashes in between: that is none of them. And nothing at all is nothing.
        let (_, got) = film(&[(0., &[], 40), (0.5, &[], 250), (0.7, &[], 40), (1.5, &[7], 40), (2., &[], 40)], 0.9);
        assert_eq!(got, [7]);
        assert_eq!(film(&[(0., &[], 40)], 0.5).1, Vec::<usize>::new());
    }
    /// The ground lights up as a whole after a round and fades back slowly, and the first of the next round is
    /// where the last press was.
    #[test]
    fn a_ground_that_fades_back_slowly_hides_nothing() {
        let mut f = Flashes::of([0, 0, 400, 400]);
        let (mut t, mut got) = (0., None);
        while t < 6. && got.is_none() {
            let ground = if t < 0.1 { 40. } else { 40. + 120. * (1. - (t - 0.1) / 0.8f64).max(0.) } as u8;
            let lit: &[usize] = if t < 0.2 || (1. ..1.5).contains(&t) { &[4] } else if (1.5..2.).contains(&t) { &[0] } else { &[] };
            f.see(&board(lit, ground), t);
            got = f.over(t, 0.7).map(|v| at(&v));
            t += 0.033;
        }
        assert_eq!(got, Some(vec![4, 0]));
    }
    /// What the last press lit up fades so slowly that no picture differs from the one before, and then the same
    /// one is the first of the next round.
    #[test]
    fn a_press_that_fades_slowly_is_not_the_next_light() {
        let mut f = Flashes::of([0, 0, 400, 400]);
        let (mut t, mut got) = (0., None);
        while t < 6. && got.is_none() {
            let mut img = board(if t < 0.6 || (1. ..1.5).contains(&t) { &[4] } else if (1.5..2.).contains(&t) { &[8] } else { &[] }, 40);
            // From white to dark in 0.5 s.
            if t < 0.6 { let k = 1. - (t / 0.55f64).min(1.); for p in img.px.chunks_exact_mut(3).filter(|p| p[0] == 255) { for (c, d) in p.iter_mut().zip([30., 80., 170.]) { *c = (d + (255. - d) * k) as u8; } } }
            f.see(&img, t);
            got = f.over(t, 0.7).map(|v| at(&v));
            t += 0.016;
        }
        assert_eq!(got, Some(vec![4, 8]));
    }
    #[test]
    fn a_target_with_rings_is_one_thing() {
        let mut img = Rgb { w: 600, h: 400, px: [43, 135, 209].repeat(240_000) };
        for y in 0..400usize { for x in 0..600usize {
            let d = (x as f64 - 420.).hypot(y as f64 - 250.);
            if d < 50. { let ring = d > 47. || (30. ..32.).contains(&d) || (14. ..16.).contains(&d) || x.abs_diff(420) < 2 || y.abs_diff(250) < 2; img.px[(y * 600 + x) * 3..][..3].copy_from_slice(if ring { &[255; 3] } else { &[149, 195, 232] }); }
        } }
        let all = objects(&img, [0, 0, 600, 400]);
        assert!(all.len() == 1 && (all[0].x - 420.).abs() < 2. && (all[0].y - 250.).abs() < 2., "{all:?}");
    }
}
