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

/// Is `r` visibly inside `view`?
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn shown(r: Area, view: Area) -> bool {
    r[2] > 4. && r[3] > 4.
        && r[0] + r[2] > view[0] + 2. && r[0] < view[0] + view[2] - 2.
        && r[1] + r[3] > view[1] + 2. && r[1] < view[1] + view[3] - 2.
}

/// Is `r` completely to the left or right of `view`?
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn beside(r: Area, view: Area) -> bool {
    r[0] + r[2] <= view[0] || r[0] >= view[0] + view[2]
}

/// Pick the `nth` match, preferring items aligned with the viewport over ones off to the side.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn pick_nth<T>(here: Vec<T>, side: Vec<T>, nth: usize) -> Option<T> {
    here.into_iter().chain(side).nth(nth)
}

/// Convert a Unicode scalar-value offset to a UTF-8 byte offset.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn char_to_byte(text: &str, char_off: usize) -> Option<usize> {
    if char_off == 0 { return Some(0); }
    let mut count = 0usize;
    for (byte_idx, _) in text.char_indices() {
        if count == char_off { return Some(byte_idx); }
        count += 1;
    }
    (count == char_off).then_some(text.len())
}

/// Convert a UTF-8 byte offset to a Unicode scalar-value offset.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn byte_to_char(text: &str, byte_off: usize) -> Option<usize> {
    text.get(..byte_off).map(|s| s.chars().count())
}

/// Non-empty byte range to sample formatting from (falls back to adjacent char for a caret).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn sample_range(text: &str, range: std::ops::Range<usize>) -> Option<std::ops::Range<usize>> {
    if range.start > range.end || range.end > text.len()
        || !text.is_char_boundary(range.start) || !text.is_char_boundary(range.end) {
        return None;
    }
    if !range.is_empty() { return Some(range); }
    if let Some((at, _)) = text[..range.start].char_indices().next_back() {
        Some(at..range.start)
    } else {
        Some(0..text.chars().next()?.len_utf8())
    }
}

/// Stable non-zero field hash for an element key string.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn field_hash(key: &str) -> usize {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut h);
    (h.finish() as usize).max(1)
}

/// Replace a character range via AT-SPI EditableText (`DeleteText` then `InsertText`).
/// Returns `Ok(false)` only if refused before any text changed; returns `Err` on any bus error
/// or if `InsertText` fails after `DeleteText` already succeeded (after attempting rollback).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn replace_editable(
    s_off: i32,
    e_off: i32,
    old: &str,
    with: &str,
    mut delete: impl FnMut(i32, i32) -> crate::engine::session::Result<bool>,
    mut insert: impl FnMut(i32, &str) -> crate::engine::session::Result<bool>,
) -> crate::engine::session::Result<bool> {
    let mut deleted = false;
    if s_off < e_off {
        if !delete(s_off, e_off)? {
            return Ok(false);
        }
        deleted = true;
    }
    if !with.is_empty() {
        match insert(s_off, with) {
            Ok(true) => {}
            Ok(false) if !deleted => return Ok(false),
            Ok(false) => {
                let _ = insert(s_off, old);
                return Err("The app refused to insert the replacement text".into());
            }
            Err(err) => {
                if deleted {
                    let _ = insert(s_off, old);
                }
                return Err(err);
            }
        }
    }
    Ok(true)
}

/// Outcome of checking one candidate field for focus.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) enum FocusCheck<T> {
    NotFocused,
    Password,
    Editable(T),
}

/// Find the focused editable field: check `cached` alone first; on miss, check handles that were
/// focused at the last read, then other handles, then `walk_tree`. Updates `cached`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn find_focused<Id: Clone + PartialEq, T>(
    cached: &mut Option<Id>,
    focused_handles: &[Id],
    other_handles: &[Id],
    mut check: impl FnMut(&Id) -> FocusCheck<T>,
    walk_tree: impl FnOnce(&mut dyn FnMut(&Id) -> FocusCheck<T>) -> Option<(Id, bool, Option<T>)>,
) -> Option<(Id, bool, Option<T>)> {
    if let Some(id) = cached.clone() {
        match check(&id) {
            FocusCheck::Editable(v) => return Some((id, false, Some(v))),
            FocusCheck::Password => {
                *cached = None;
                return Some((id, true, None));
            }
            FocusCheck::NotFocused => {
                *cached = None;
            }
        }
    }
    for id in focused_handles.iter().chain(other_handles.iter()) {
        match check(id) {
            FocusCheck::Editable(v) => {
                *cached = Some(id.clone());
                return Some((id.clone(), false, Some(v)));
            }
            FocusCheck::Password => {
                *cached = None;
                return Some((id.clone(), true, None));
            }
            FocusCheck::NotFocused => {}
        }
    }
    let found = walk_tree(&mut check)?;
    if !found.1 {
        *cached = Some(found.0.clone());
    } else {
        *cached = None;
    }
    Some(found)
}

/// On Linux, a window is treated as drawn when the last read found fewer than 8 clickable/editable controls.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn is_drawn_window(nodes: &[crate::engine::session::Node]) -> bool {
    nodes.iter().filter(|n| n.click || n.edit).count() < 8
}

/// On Linux, automatic per-turn OCR is enabled only on X11 for a drawn window, without probing OCR before a read.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn linux_sees(wayland: bool, drawn: bool, ocr_ready: impl FnOnce() -> bool) -> bool {
    !wayland && drawn && ocr_ready()
}

/// Result of `Desktop::bring`: `None` if scroll is unsupported/refused (caller falls back to wheel),
/// `Some(true)` if scrolled into view, `Some(false)` only if scroll was accepted but stayed out of view.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn bring_outcome(scroll_accepted: bool, visible: impl FnOnce() -> bool) -> Option<bool> {
    if !scroll_accepted { return None; }
    Some(visible())
}

/// Unknown password state must be treated as a password field (fail closed).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_password_or_unknown<E>(read: std::result::Result<bool, E>) -> bool {
    read.unwrap_or(true)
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
fn viewport_visibility_and_text_range_helpers() {
    let view = [100., 100., 800., 600.];
    assert!(shown([150., 200., 120., 30.], view));
    assert!(!shown([150., 200., 3., 30.], view));
    assert!(!shown([150., 710., 120., 30.], view));
    assert!(beside([10., 200., 80., 30.], view));
    assert!(beside([920., 200., 80., 30.], view));
    assert!(!beside([150., 200., 80., 30.], view));
    assert_eq!(pick_nth(vec!["a", "b"], vec!["side"], 0), Some("a"));
    assert_eq!(pick_nth(vec!["a", "b"], vec!["side"], 2), Some("side"));
    assert_eq!(pick_nth(vec!["a"], vec!["side"], 5), None);

    let text = "café ☕ ok";
    let cafe_end = "café".len();
    assert_eq!(char_to_byte(text, 0), Some(0));
    assert_eq!(char_to_byte(text, 4), Some(cafe_end));
    assert_eq!(byte_to_char(text, cafe_end), Some(4));
    assert_eq!(char_to_byte(text, 99), None);
    assert_eq!(byte_to_char(text, 4), None, "inside multibyte char");

    assert_eq!(sample_range(text, 0..cafe_end), Some(0..cafe_end));
    assert_eq!(sample_range(text, cafe_end..cafe_end), Some("caf".len()..cafe_end));
    assert_eq!(sample_range(text, 0..0), Some(0..1));
    assert_eq!(sample_range("", 0..0), None);
    assert_eq!(sample_range(text, 4..5), None);

    assert_ne!(field_hash("a"), 0);
    assert_eq!(field_hash("node-1"), field_hash("node-1"));
    assert_ne!(field_hash("node-1"), field_hash("node-2"));
}

#[test]
fn text_is_told_once() {
    assert!(repeats(Some("Ana Li  Lunch tomorrow?"), "Lunch tomorrow?"));
    assert!(!repeats(Some("Chapter 11"), "1"));
    assert!(!repeats(None, "1"));
}

#[test]
fn replace_editable_restores_old_text_and_errors_after_delete() {
    use std::cell::RefCell;
    // Insert refused after delete succeeded -> restores old text at same offset, returns Err,
    // so caller never falls through to a second replacement method.
    let buf = RefCell::new(String::from("hello world"));
    let ops = RefCell::new(Vec::new());
    let mut tried_second = false;
    let mut run_methods = || -> crate::engine::session::Result<bool> {
        let first = replace_editable(
            6, 11, "world", "earth",
            |s, e| {
                ops.borrow_mut().push(format!("del({s},{e})"));
                buf.borrow_mut().replace_range(s as usize..e as usize, "");
                Ok(true)
            },
            |at, text| {
                ops.borrow_mut().push(format!("ins({at},{text})"));
                if text == "earth" { return Ok(false); }
                buf.borrow_mut().insert_str(at as usize, text);
                Ok(true)
            },
        )?;
        if !first { tried_second = true; }
        Ok(first)
    };
    assert!(run_methods().is_err());
    assert!(!tried_second, "must not try a second method after Err");
    assert_eq!(*buf.borrow(), "hello world", "old selected text must be restored");
    assert_eq!(*ops.borrow(), ["del(6,11)", "ins(6,earth)", "ins(6,world)"]);

    // Refusal BEFORE anything was sent -> Ok(false) (caller may try next method).
    let ops = RefCell::new(Vec::new());
    let res = replace_editable(
        0, 5, "hello", "hi",
        |s, e| { ops.borrow_mut().push(format!("del({s},{e})")); Ok(false) },
        |at, text| { ops.borrow_mut().push(format!("ins({at},{text})")); Ok(true) },
    );
    assert_eq!(res, Ok(false));
    assert_eq!(*ops.borrow(), ["del(0,5)"]);

    // D-Bus error on delete -> Err (delivery unknown, not Ok(false)).
    let res = replace_editable(0, 5, "hello", "hi", |_, _| Err("timeout".into()), |_, _| Ok(true));
    assert!(res.is_err());

    // Empty selection: insert refused -> Ok(false); insert error -> Err.
    assert_eq!(replace_editable(3, 3, "", "x", |_, _| Ok(true), |_, _| Ok(false)), Ok(false));
    assert!(replace_editable(3, 3, "", "x", |_, _| Ok(true), |_, _| Err("dbus".into())).is_err());

    // Delete worked, insert errored -> restores old text, returns Err.
    let mut restored = String::new();
    let res = replace_editable(
        0, 3, "old", "new",
        |_, _| Ok(true),
        |_, t| if t == "new" { Err("timeout".into()) } else { restored = t.into(); Ok(true) },
    );
    assert!(res.is_err());
    assert_eq!(restored, "old");
}

#[test]
fn find_focused_uses_cache_then_focused_handles_first() {
    let mut cached = Some("f1");
    let mut probed = Vec::new();
    let mut walked = false;
    let hit = find_focused(
        &mut cached,
        &["h_foc"],
        &["h_other"],
        |id| { probed.push(*id); if *id == "f1" { FocusCheck::Editable(1) } else { FocusCheck::NotFocused } },
        |_| { walked = true; None },
    );
    assert_eq!(hit, Some(("f1", false, Some(1))));
    assert_eq!(probed, ["f1"], "cache hit must only probe cached id");
    assert!(!walked);

    // Cache stale -> probes focused handles BEFORE other handles, updates cache.
    probed.clear();
    let hit = find_focused(
        &mut cached,
        &["h_foc"],
        &["h_other"],
        |id| { probed.push(*id); if *id == "h_foc" { FocusCheck::Editable(2) } else { FocusCheck::NotFocused } },
        |_| { walked = true; None },
    );
    assert_eq!(hit, Some(("h_foc", false, Some(2))));
    assert_eq!(cached, Some("h_foc"));
    assert_eq!(probed, ["f1", "h_foc"]);
    assert!(!walked);

    // Cached field becomes password -> clears cache and reports password without walking.
    probed.clear();
    let hit = find_focused(
        &mut cached,
        &["h_foc"],
        &["h_other"],
        |id| { probed.push(*id); if *id == "h_foc" { FocusCheck::<i32>::Password } else { FocusCheck::NotFocused } },
        |_| { walked = true; None },
    );
    assert_eq!(hit, Some(("h_foc", true, None)));
    assert_eq!(cached, None);
    assert_eq!(probed, ["h_foc"]);
    assert!(!walked);
}

#[test]
fn linux_sees_requires_drawn_window_and_skips_probe_before_read() {
    let mut probed = false;
    assert!(!linux_sees(false, false, || { probed = true; true }));
    assert!(!probed, "must not probe OCR before a read or on rich windows");
    assert!(!linux_sees(true, true, || { probed = true; true }));
    assert!(!probed, "must not probe OCR on Wayland");
    assert!(linux_sees(false, true, || { probed = true; true }));
    assert!(probed);

    let mk = |click: bool| {
        let mut n = crate::engine::session::Node::new("k", "button", "ok", "");
        n.click = click;
        n
    };
    let seven: Vec<_> = (0..7).map(|_| mk(true)).collect();
    let eight: Vec<_> = (0..8).map(|_| mk(true)).collect();
    assert!(is_drawn_window(&seven));
    assert!(!is_drawn_window(&eight));
}

#[test]
fn bring_outcome_and_password_fail_closed() {
    let mut polled = false;
    assert_eq!(bring_outcome(false, || { polled = true; true }), None);
    assert!(!polled);
    assert_eq!(bring_outcome(true, || true), Some(true));
    assert_eq!(bring_outcome(true, || false), Some(false));

    assert!(is_password_or_unknown::<&str>(Err("unavailable")));
    assert!(is_password_or_unknown::<&str>(Ok(true)));
    assert!(!is_password_or_unknown::<&str>(Ok(false)));
}
