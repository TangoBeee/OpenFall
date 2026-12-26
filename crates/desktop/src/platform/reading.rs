//! What reading a window has in common on Windows and Linux: what is out of view, and words that
//! an app says twice. It needs no window, so it is tested on every system.
use crate::engine::session::{LIMIT, MANY};
use std::time::Duration;

/// Left, top, width, height.
pub(crate) type Area = [f64; 4];

/// Rows, elements and time that a read may take. Web pages get more, the same as on the Mac.
pub(crate) fn budget(web: bool) -> (usize, usize, Duration) {
    if web { (600, 10_000, Duration::from_millis(1500)) } else { (LIMIT, 6000, Duration::from_millis(900)) }
}

/// What of the window its page is seen through, without the browser's own bars. Some browsers say
/// how long the whole page is, and some nothing at all.
pub(crate) fn port(page: Option<Area>, window: Area) -> Area {
    let Some([x, y, w, h]) = page else { return window };
    let (left, top) = (x.max(window[0]), y.max(window[1]));
    let (w, h) = ((x + w).min(window[0] + window[2]) - left, (y + h).min(window[1] + window[3]) - top);
    if w > 100. && h > 100. { [left, top, w, h] } else { window }
}

/// Which way to scroll to something that is out of view: 0 is up and 1 is down. None for what has no
/// place at all, such as a closed menu, and for what is beside the view.
pub(crate) fn way(r: Area, view: Area) -> Option<usize> {
    if r[2] <= 0. || r[3] <= 0. { None }
    else if r[1] + r[3] <= view[1] { Some(0) }
    else if r[1] >= view[1] + view[3] { Some(1) }
    else { None }
}

/// Is there more that way? A short look into the boxes that are out of view tells. `into` says how
/// many controls something is, and adds what is in it to the list. When the look ends early there is
/// at least one.
pub(crate) fn look<T>(mut boxes: Vec<T>, found: &mut usize, mut into: impl FnMut(T, &mut Vec<T>) -> usize, late: impl Fn() -> bool) {
    for looks in 0.. {
        let Some(next) = boxes.pop() else { break };
        if looks == 150 || *found >= MANY || late() {
            *found = (*found).max(1);
            break;
        }
        *found += into(next, &mut boxes);
    }
}

/// Where live control put the pointer that it shares with the person, and how far their own mouse has
/// carried it away since. A bump of the table is not yet a hand that wants it back.
#[derive(Default)]
pub(crate) struct Shared { put: Option<(f64, f64)>, far: f64 }
impl Shared {
    pub(crate) fn put(&mut self, at: (f64, f64)) { self.put = Some(at); }
    pub(crate) fn placed(&self) -> bool { self.put.is_some() }
    /// The app holds the pointer itself, as games in 3D do: where it is says nothing any more.
    pub(crate) fn lose(&mut self) { *self = Self::default(); }
    /// The pointer is seen here now. True when the person has taken it.
    pub(crate) fn taken(&mut self, now: (f64, f64)) -> bool {
        let Some(put) = self.put.replace(now) else { self.put = None; return false };
        let way = (now.0 - put.0).hypot(now.1 - put.1);
        self.far = if way > 2. { self.far + way } else { self.far * 0.7 };
        self.far > 40.
    }
}
#[test]
fn a_hand_on_the_mouse_is_told_from_a_bump() {
    let mut p = Shared::default();
    assert!(!p.taken((900., 900.)) && !p.placed(), "never put anywhere: it is theirs, and in nobody's way");
    p.put((100., 100.));
    assert!(!p.taken((100., 101.)), "rounded");
    // A bump, and it lies still again.
    assert!(!p.taken((112., 101.)));
    for _ in 0..50 { assert!(!p.taken((112., 101.))); }
    // Now and then a little is no hand either.
    for i in 0..40 { assert!(!p.taken((112. + f64::from(i / 8) * 9., 101.))); }
    // It is moved on and on, though each time it is put back to where we want it.
    let taken = (0..5).any(|_| { p.put((100., 100.)); p.taken((112., 104.)) });
    assert!(taken);
    // One wide sweep is enough.
    p.lose();
    p.put((100., 100.));
    assert!(p.taken((180., 100.)));
    p.lose();
    assert!(!p.taken((500., 500.)));
}

/// Has the row or control around it said this text already? Whole words only: the "1" beside
/// "Chapter 11" is news.
pub(crate) fn repeats(said: Option<&str>, text: &str) -> bool {
    let plain = |s: &str| format!(" {} ", s.split_whitespace().collect::<Vec<_>>().join(" "));
    said.is_some_and(|s| plain(s).contains(&plain(text)))
}

#[test]
fn what_is_out_of_view_is_above_or_below() {
    let window = [0., 0., 1200., 800.];
    let view = port(Some([0., 120., 1200., 680.]), window);
    assert_eq!(view, [0., 120., 1200., 680.]);
    assert_eq!(port(Some([0., -3000., 1200., 9000.]), window), window);
    assert_eq!(port(Some([0., 0., 0., 0.]), window), window);
    assert_eq!(port(None, window), window);
    assert_eq!(way([10., 60., 80., 20.], view), Some(0), "behind the browser's bars");
    assert_eq!(way([10., 800., 80., 20.], view), Some(1));
    assert_eq!(way([1300., 300., 80., 20.], view), None, "beside the view");
    assert_eq!(way([0., 0., 0., 0.], view), None, "a closed menu");
    assert_eq!(budget(false).0, LIMIT);
    assert!(budget(true).0 > LIMIT);
}

#[test]
fn a_look_counts_and_stops() {
    // A number is a box with so many controls in it, and nothing is a control.
    let count = |boxes: Vec<usize>, late: bool| {
        let mut found = 0;
        look(boxes, &mut found, |n, more| if n == 0 { 1 } else { more.extend(vec![0; n]); 0 }, || late);
        found
    };
    assert_eq!(count(vec![], false), 0);
    assert_eq!(count(vec![2, 3], false), 5);
    assert_eq!(count(vec![900], false), MANY);
    assert_eq!(count(vec![2], true), 1, "out of time, but there is something");
}

#[test]
fn text_is_told_once() {
    assert!(repeats(Some("Ana Li  Lunch tomorrow?"), "Lunch tomorrow?"));
    assert!(!repeats(Some("Chapter 11"), "1"));
    assert!(!repeats(None, "1"));
}
