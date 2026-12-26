//! What happens in a picture that stands still by itself: the other side of a game makes its move, a
//! window opens. What changes all the time, a clock or a blinking cursor, is no news.
use super::eyes;
use crate::capture::shot::Rgb;

/// Pixels on a side of the squares that are compared.
const CELL: usize = 16;
/// So many of them have to change, or so far apart. A digit of a clock does neither; a piece leaves
/// one square and is in another.
const MANY: usize = 9;
const APART: usize = 3;
/// Changes this close to each other are one.
const ONE: f64 = 0.14;

#[derive(Clone, Copy)]
struct Cell {
    last: f64,
    /// When this change began, and how many came one soon after the other.
    begun: f64,
    hits: u32,
    /// Until then nothing here counts.
    deaf: f64,
}

struct Run { since: f64, many: usize, from: (usize, usize), to: (usize, usize), told: bool }

#[derive(Default)]
pub struct Calm {
    size: (usize, usize),
    cells: Vec<Cell>,
    at: Option<f64>,
    /// The last change of any size, such as a digit that was typed.
    stirred: Option<f64>,
    /// Changes that came close to each other: since when, how many squares, from where to where. A
    /// piece that slides changes only a little from one picture to the next.
    run: Option<Run>,
    now: f64,
    /// Only what happens in this part of the picture counts: a board.
    only: Option<eyes::Area>,
    /// How often something has happened so far.
    pub times: usize,
}

impl Calm {
    pub fn of(area: eyes::Area) -> Self { Self { only: Some(area), ..Default::default() } }
    /// The next picture, `t` seconds after the first.
    pub fn see(&mut self, old: &Rgb, new: &Rgb, t: f64) {
        self.now = t;
        if self.size != (new.w, new.h) {
            self.size = (new.w, new.h);
            self.cells = vec![Cell { last: -9., begun: -9., hits: 0, deaf: -9. }; new.w.div_ceil(CELL) * new.h.div_ceil(CELL)];
        }
        if (old.w, old.h) != self.size || old.px == new.px { return; }
        let wide = new.w.div_ceil(CELL);
        if self.stirred.is_none_or(|at| t - at > ONE) { self.run = None; }
        for (i, c) in self.cells.iter_mut().enumerate() {
            if self.only.is_some_and(|[x, y, w, h]| { let (l, t) = (i % wide * CELL + CELL / 2, i / wide * CELL + CELL / 2); l < x || t < y || l >= x + w || t >= y + h }) { continue; }
            if !differs(old, new, i % wide * CELL, i / wide * CELL) { continue; }
            let (gap, was) = (t - c.last, c.last);
            if gap > 0.35 { (c.hits, c.begun) = (if gap < 1.3 { c.hits + 1 } else { 1 }, t); }
            c.last = t;
            // Every second, or without a pause: it does that by itself.
            if c.hits >= 4 || t - c.begun > 2. { c.deaf = t + 90.; }
            if t < c.deaf { continue; }
            let (x, y) = (i % wide, i / wide);
            let r = self.run.get_or_insert(Run { since: t, many: 0, from: (x, y), to: (x, y), told: false });
            r.many += usize::from(was < r.since);
            (r.from, r.to) = ((r.from.0.min(x), r.from.1.min(y)), (r.to.0.max(x), r.to.1.max(y)));
            self.stirred = Some(t);
        }
        let Some(r) = self.run.as_mut().filter(|_| self.stirred == Some(t)) else { return };
        // On a board a piece that is marked is enough.
        if r.many < if self.only.is_some() { 3 } else { MANY } && (r.to.0 - r.from.0).max(r.to.1 - r.from.1) < APART { return; }
        if !std::mem::replace(&mut r.told, true) { self.times += 1; }
        self.at = Some(t);
    }
    /// Seconds since something happened.
    pub fn rest(&self) -> f64 { self.at.map_or(self.now, |at| self.now - at) }
    /// Seconds since anything changed at all, however small.
    pub fn stir(&self) -> f64 { self.stirred.map_or(self.now, |at| self.now - at) }
}

/// Whether two pictures show the same, but for a digit or two.
pub fn alike(a: &Rgb, b: &Rgb) -> bool {
    if (a.w, a.h) != (b.w, b.h) { return false; }
    let mut other = 0;
    for y in (0..b.h).step_by(CELL) { for x in (0..b.w).step_by(CELL) { other += usize::from(differs(a, b, x, y)); if other > 5 { return false; } } }
    true
}

/// Whether the place where something is to be pressed looks as it did, whatever else has changed around it.
pub fn there(a: &Rgb, b: &Rgb, (x, y): (f64, f64)) -> bool {
    if (a.w, a.h) != (b.w, b.h) { return false; }
    let from = |v: f64, most: usize| (v - 1.5 * CELL as f64).clamp(0., most.saturating_sub(CELL) as f64) as usize;
    let (x, y) = (from(x, a.w), from(y, a.h));
    (0..3).flat_map(|j| (0..3).map(move |i| (x + i * CELL, y + j * CELL))).filter(|(x, y)| *x < a.w && *y < a.h && differs(a, b, *x, *y)).count() < 2
}

/// Whether more than a speck of this square is another colour. Every other pixel tells.
fn differs(a: &Rgb, b: &Rgb, x: usize, y: usize) -> bool {
    let mut n = 0;
    for j in (y..(y + CELL).min(b.h)).step_by(2) { for i in (x..(x + CELL).min(b.w)).step_by(2) {
        n += usize::from((eyes::luma(eyes::pixel(a, i, j)) - eyes::luma(eyes::pixel(b, i, j))).abs() > 20.);
        if n >= 3 { return true; }
    } }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    fn board(put: &[(usize, usize, usize, usize, u8)]) -> Rgb {
        let (w, h) = (640, 480);
        let mut px = vec![200u8; w * h * 3];
        for &(x, y, bw, bh, c) in put { for j in y..y + bh { for i in x..x + bw { px[(j * w + i) * 3..][..3].fill(c); } } }
        Rgb { w, h, px }
    }
    /// Pictures twenty times a second: what is there at each moment.
    fn film(calm: &mut Calm, from: f64, to: f64, what: impl Fn(f64) -> Rgb) {
        let mut old = what(from);
        let mut t = from;
        while t < to { t += 0.05; let new = what(t); calm.see(&old, &new, t); old = new; }
    }
    #[test]
    fn a_move_is_news_and_a_clock_is_not() {
        // A clock with a digit that changes every second, and a piece that goes to another place at 6 s.
        let scene = |t: f64| board(&[(600, 20, 12, 20, 40 + (t as u64 % 6) as u8 * 30), if t < 6. { (100, 100, 34, 40, 30) } else { (260, 100, 34, 40, 30) }]);
        let mut calm = Calm::default();
        film(&mut calm, 0., 5.9, scene);
        assert_eq!(calm.times, 0, "the clock alone");
        film(&mut calm, 5.9, 6.6, scene);
        assert!(calm.times == 1 && calm.rest() > 0.4 && calm.rest() < 0.7, "{} {}", calm.times, calm.rest());
        film(&mut calm, 6.6, 12., scene);
        assert_eq!(calm.times, 1);
    }
    #[test]
    fn a_clock_does_not_make_another_picture() {
        let at = |digit: usize, x: usize| board(&[(600, 20, digit, 20, 40), (x, 100, 34, 40, 30)]);
        assert!(alike(&at(4, 100), &at(12, 100)) && !alike(&at(4, 100), &at(4, 180)));
    }
    #[test]
    fn a_button_is_there_though_an_advert_changes() {
        let at = |x: usize, ad: u8| board(&[(x, 100, 90, 40, 30), (400, 200, 200, 200, ad)]);
        assert!(there(&at(100, 90), &at(100, 10), (145., 120.)) && !there(&at(100, 90), &at(180, 90), (110., 120.)) && !there(&at(100, 90), &at(100, 10), (500., 300.)));
    }
    #[test]
    fn what_goes_on_all_the_time_is_soon_no_news() {
        // An advert that never rests, as large as the board, beside a game by turns.
        let scene = |t: f64| board(&[(400, 100, 200, 200, ((t * 20.) as u64 * 97 % 251) as u8), if t < 8. { (40, 40, 40, 40, 30) } else { (40, 200, 40, 40, 30) }]);
        let mut calm = Calm::default();
        film(&mut calm, 0., 7.9, scene);
        let before = calm.times;
        assert!(calm.rest() > 4., "{}", calm.rest());
        film(&mut calm, 7.9, 8.5, scene);
        assert_eq!(calm.times, before + 1);
    }
    #[test]
    fn a_digit_that_is_typed_is_no_news_but_it_is_seen() {
        let scene = |t: f64| board(&[(100, 100, if t < 3. { 0 } else { 12 }, 14, 30)]);
        let mut calm = Calm::default();
        film(&mut calm, 0., 3.5, scene);
        assert!(calm.times == 0 && calm.rest() > 3. && calm.stir() < 0.6, "{} {}", calm.rest(), calm.stir());
    }
    #[test]
    fn two_moves_apart_are_two_and_a_slide_is_one() {
        let scene = |t: f64| { let x = if t < 1. { 40. } else if t < 1.4 { 40. + 400. * (t - 1.) } else { 200. }; board(&[(x as usize, 40, 40, 40, 30), if t < 2.2 { (40, 300, 40, 40, 30) } else { (200, 300, 40, 40, 30) }]) };
        let mut calm = Calm::default();
        film(&mut calm, 0., 1.9, scene);
        assert_eq!(calm.times, 1);
        film(&mut calm, 1.9, 3., scene);
        assert_eq!(calm.times, 2);
    }
}
