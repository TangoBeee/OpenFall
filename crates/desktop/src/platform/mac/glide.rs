//! The person's own pointer, moved the way a hand moves it.
//!
//! Openfall has a mouse of its own. The few apps that ignore that one get this: when the
//! person is not moving the pointer it travels to the control smoothly, clicks, and
//! travels back to where the person left it, without holding anything up. If the person
//! touches the mouse on the way, it is theirs: the trip ends where it is.
use super::*;
use std::sync::Mutex;

/// The trip in progress (a newer one replaces it) and where the person left the pointer.
static TRIP: Mutex<(u64, Option<Point>)> = Mutex::new((0, None));

pub(super) fn here() -> Point {
    unsafe {
        let probe = CGEventCreate(ptr::null());
        if probe.is_null() { return (0., 0.); }
        let p = CGEventGetLocation(probe);
        CFRelease(probe);
        (p.x, p.y)
    }
}
pub(super) fn put(p: Point) {
    unsafe {
        CGWarpMouseCursorPosition(CGPoint { x: p.0, y: p.1 });
        CGAssociateMouseAndMouseCursorPosition(true);
    }
}
fn begin(home: bool) -> (u64, Option<Point>) {
    let mut t = TRIP.lock().unwrap_or_else(|e| e.into_inner());
    t.0 += 1;
    if home { t.1.get_or_insert_with(here); }
    *t
}
fn current(trip: u64) -> bool {
    TRIP.lock().unwrap_or_else(|e| e.into_inner()).0 == trip
}

/// Position at time `t` (0 to 1) on a hand's path: smooth start, smooth stop, a slight arc.
pub(super) fn path(from: Point, to: Point, t: f64) -> Point {
    let go = t * t * t * (10. - 15. * t + 6. * t * t);
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let bow = 16. * t * t * (1. - t) * (1. - t) * 0.05_f64.min(30. / dx.hypot(dy).max(1.));
    (from.0 + dx * go - dy * bow, from.1 + dy * go + dx * bow)
}

/// False when the person moved the mouse or a newer trip took over.
fn travel(trip: u64, to: Point, takes: Duration) -> bool {
    let from = here();
    let start = Instant::now();
    let mut last = from;
    loop {
        if !current(trip) { return false; }
        let now = here();
        if (now.0 - last.0).hypot(now.1 - last.1) > 4. { return false; }
        let t = (start.elapsed().as_secs_f64() / takes.as_secs_f64().max(0.001)).min(1.);
        last = path(from, to, t);
        put(last);
        if t >= 1. { return true; }
        thread::sleep(Duration::from_millis(8));
    }
}

/// Wait until the person's hand is off the mouse, 5 s at most.
pub(super) fn wait_free() -> Result<()> {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if crate::ui::show::stopped() { return Err("Stopped".into()); }
        // Moving, dragging and scrolling, from the real mouse only.
        let still = [5, 6, 22].into_iter().map(|k| unsafe { CGEventSourceSecondsSinceLastEventType(1, k) }).fold(f64::MAX, f64::min);
        if still > 0.4 { return Ok(()); }
        if Instant::now() > end { return Err("This app only answers your own mouse, and you are using it. Nothing was clicked".into()); }
        thread::sleep(Duration::from_millis(50));
    }
}

pub(super) fn to(p: Point, takes: Duration) -> Result<()> {
    let (trip, _) = begin(true);
    if travel(trip, p, takes) { return Ok(()); }
    TRIP.lock().unwrap_or_else(|e| e.into_inner()).1 = None;
    Err("You moved the mouse, so nothing was clicked".into())
}

/// Back to where the person had it, while the work goes on.
pub(super) fn home() {
    let (trip, Some(back)) = begin(false) else { return };
    thread::spawn(move || {
        // A next click nearby is likely: do not swing back and forth between two of them.
        thread::sleep(Duration::from_millis(700));
        let done = current(trip) && { travel(trip, back, Duration::from_millis(350)); true };
        let mut t = TRIP.lock().unwrap_or_else(|e| e.into_inner());
        if done && t.0 == trip { t.1 = None; }
    });
}

#[test]
fn the_path_starts_and_stops_gently_and_lands_exactly() {
    let (a, b) = ((100., 100.), (900., 500.));
    assert_eq!(path(a, b, 0.), a);
    assert_eq!(path(a, b, 1.), b);
    let steps: Vec<f64> = (0..50).map(|i| {
        let (p, q) = (path(a, b, i as f64 / 50.), path(a, b, (i + 1) as f64 / 50.));
        (q.0 - p.0).hypot(q.1 - p.1)
    }).collect();
    let top = steps.iter().copied().fold(0., f64::max);
    assert!(steps[0] < top * 0.05 && steps[49] < top * 0.05, "no jump at either end");
    assert!(steps.windows(2).all(|w| (w[0] - w[1]).abs() < top * 0.12), "no jerk on the way");
}
