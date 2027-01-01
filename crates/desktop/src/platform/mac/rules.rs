//! The decisions the reader makes, with no accessibility calls so they can be tested.
use std::{path::{Path, PathBuf}, time::Duration};

/// Layer of an element: open dialogs and sheets, or menus and popovers.
pub(super) fn layer_of(role: &str, subrole: Option<&str>) -> Option<&'static str> {
    if matches!(subrole, Some("AXSystemDialog" | "AXApplicationDialog" | "AXApplicationAlertDialog")) {
        return Some("dialog");
    }
    match role {
        "AXSheet" | "AXDialog" => Some("dialog"),
        "AXMenu" | "AXPopover" => Some("menu"),
        _ => None,
    }
}

/// A browser's notice across the window ("Set as default", "Download ..."). It calls itself an open
/// dialog, and the page below it works all the same.
pub(super) fn notice_bar(role: &str, rect: Option<[f64; 4]>, window: Option<[f64; 4]>) -> bool {
    role == "AXGroup" && rect.zip(window).is_some_and(|(r, w)| r[3] <= 80. && r[2] >= w[2] * 0.8)
}

/// Is this one of a browser's own bars? What stands outside of a web page in any other app is the
/// app itself, with all its buttons.
pub(super) fn own_bar(browser: bool, web: bool) -> bool { browser && !web }
#[test]
fn return_in_a_native_dialog_is_what_its_button_does() {
    use crate::engine::{risk::{assess, Risk}, session::{Node, Op}};
    let node = |app: &str, role: &str, name: &str| {
        let mut n = Node::new(name, role, name, "");
        (n.click, n.edit, n.layer) = (role == "button", role == "textfield", Some("dialog"));
        n.toolbar = own_bar(crate::platform::is_browser(app), false);
        n
    };
    let enter = |app: &str, does: &str| {
        let screen = [node(app, "text", "Are you sure? You can't undo this action."), node(app, "button", "Cancel"), node(app, "button", does)];
        assess(&Op::Key("enter".into()), None, &screen, app, false)
    };
    for (app, does) in [("Finder", "Empty Trash"), ("Notes", "Delete Note"), ("App Store", "Buy")] { assert!(matches!(enter(app, does), Risk::Ask(_)), "{app}: {does}"); }
    // The bars of a browser are not its page.
    assert!(node("Firefox", "button", "Back").toolbar && !own_bar(true, true));
}

pub(super) enum Side {
    In,
    Above,
    Below,
    Aside,
}
/// Where a rect (x, y, w, h) sits against window bounds (x0, y0, x1, y1).
pub(super) fn side(r: [f64; 4], b: [f64; 4]) -> Side {
    if r[1] + r[3] <= b[1] {
        Side::Above
    } else if r[1] >= b[3] {
        Side::Below
    } else if r[0] + r[2] <= b[0] || r[0] >= b[2] {
        Side::Aside
    } else {
        Side::In
    }
}

/// Flattened to a line: wide but without height, or the other way round. A tiny square is
/// something else (a hidden checkbox behind a drawn one, which still works).
pub(super) fn squashed(r: [f64; 4]) -> bool {
    (r[3] <= 1. && r[2] > 4.) || (r[2] <= 1. && r[3] > 4.)
}

/// A letter that is drawn as one with the one before it, as the i of "fi", has no width of its own where each
/// letter of a page stands by itself. It is there all the same.
pub(super) fn joined(r: [f64; 4], text: &str, view: [f64; 4]) -> bool {
    r[2] <= 1. && r[3] > 4. && text.trim().chars().count() == 1 && r[0] > view[0] + 1. && r[0] < view[2] - 1. && r[1] >= view[1] && r[1] < view[3]
}

/// As large as an icon with or without its name beside it: more is a part of the page.
pub(super) fn small(r: [f64; 4]) -> bool { (8. ..=240.).contains(&r[2]) && (8. ..=120.).contains(&r[3]) }

/// A container without any height, though what is in it has one. A shop hangs all its results into
/// such a list, so when that line is scrolled away they may still be in full view.
pub(super) fn no_height(r: [f64; 4]) -> bool { r[3] < 1. && r[2] > 4. }

/// The part of the window a page is seen through: what lies behind the browser's bars is out of view.
pub(super) fn port(page: Option<[f64; 4]>, window: [f64; 4]) -> [f64; 4] {
    let Some([x, y, w, h]) = page.filter(|p| p[2] > 100. && p[3] > 100.) else { return window };
    let seen = [x.max(window[0]), y.max(window[1]), (x + w).min(window[2]), (y + h).min(window[3])];
    if seen[2] - seen[0] > 100. && seen[3] - seen[1] > 100. { seen } else { window }
}

/// How a finger turns the wheel for so many pages, each about two thirds of a screen: speeding up,
/// then slowing down. Far is a flick, with larger turns rather than more of them, but none beyond
/// the one screen that a browser goes at a time.
pub(super) fn turns(pages: f64) -> Vec<i32> {
    let far = 480. * pages;
    let n = ((10. * pages) as u32).clamp(6, 20).max((far / 500.).ceil() as u32);
    let slow = f64::from(n.min(16)) / 4.;
    let speed: Vec<f64> = (0..n).map(|i| ((f64::from(i.min(n - 1 - i)) + 0.7) / slow).min(1.)).collect();
    let all: f64 = speed.iter().sum();
    let (mut gone, mut so_far) = (0., 0);
    speed.iter().map(|v| {
        gone += v / all * far;
        let turn = gone.round() as i32 - so_far;
        so_far += turn;
        turn
    }).collect()
}

#[test]
fn a_far_scroll_is_a_flick() {
    for (pages, most, largest) in [(0.5, 6, 60), (1., 10, 70), (3., 20, 100), (10., 20, 320), (20., 24, 640)] {
        let t = turns(pages);
        assert_eq!(t.iter().sum::<i32>(), (480. * pages) as i32);
        assert!(t.len() <= most && t.iter().all(|v| (1..=largest).contains(v)) && t[0] < t[t.len() / 2] && t[t.len() - 1] < t[t.len() / 2], "{pages}: {t:?}");
    }
}

/// Where to look for what stays in view while a page scrolls: bars along its top and its bottom, a
/// window in its middle, a button in its corner.
pub(super) fn spots([x0, y0, x1, y1]: [f64; 4]) -> [(f64, f64); 6] {
    let (w, middle) = (x1 - x0, (y0 + y1) / 2.);
    [(x0 + w * 0.3, y0 + 24.), (x0 + w * 0.75, y0 + 24.), (x0 + w * 0.3, y1 - 24.), (x0 + w * 0.7, y1 - 24.), (x1 - 44., y1 - 44.), (x0 + w / 2., middle)]
}

/// Can a person see what is there, and click its middle?
pub(super) fn shown(r: [f64; 4], view: [f64; 4]) -> bool {
    let middle = r[1] + r[3] / 2.;
    matches!(side(r, view), Side::In) && (middle > view[1] && middle < view[3] || r[3] > view[3] - view[1])
}

#[test]
fn what_hangs_out_of_a_box_is_looked_for() {
    // A page as the browser says it: the window, its bars, and the page under them.
    let window = [0., 33., 1512., 982.];
    let view = port(Some([0., 118., 1512., 864.]), window);
    assert_eq!(view, [0., 118., 1512., 982.]);
    assert_eq!(port(Some([0., -9000., 1512., 14000.]), window), window, "some say how long the whole page is");
    assert_eq!(port(Some([0., 0., 0., 0.]), window), window);
    assert_eq!(port(None, window), window);
    // Products float under a heading 28 high, and what follows them is far down.
    assert!(crate::platform::runs_over(3370., view[1]));
    // Plain boxes one under the other: the next one begins above the view or at its edge.
    assert!(!crate::platform::runs_over(-240., view[1]) && !crate::platform::runs_over(130., view[1]));
    assert!(spots(view).iter().all(|&(x, y)| shown([x - 5., y - 5., 10., 10.], view)));
    assert!(shown([1217., 487., 269., 30.], view) && shown([0., -100., 1512., 1200.], view));
    assert!(!shown([1216., 57., 271., 24.], view), "behind the bars");
    assert!(!shown([1216., 100., 271., 24.], view) && !shown([1216., 975., 271., 24.], view), "its middle is out of reach");
}

#[test]
fn a_line_along_the_edge_is_out_of_view() {
    assert!(squashed([120., 260., 384., 1.]));
    let view = [0., 100., 900., 700.];
    assert!(joined([200., 260., 0., 21.], "i", view) && !joined([200., 260., 0., 21.], "in", view));
    assert!(!joined([900., 260., 0., 21.], "i", view) && !joined([200., 60., 0., 21.], "i", view));
    assert!(!squashed([120., 260., 1., 1.]) && !squashed([120., 260., 384., 2.]));
    assert!(no_height([291., -239., 1075., 0.]) && !no_height([291., -239., 1075., 20.]) && !no_height([0., 0., 0., 0.]));
}

/// Rows, visit count and time the reader may spend. Web pages get more.
pub(super) fn budget(web: bool) -> (usize, usize, Duration) {
    if web {
        (600, 10_000, Duration::from_millis(1500))
    } else {
        (crate::engine::session::LIMIT, 6000, Duration::from_millis(900))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Rank {
    pub layer: bool,
    pub actionable: bool,
    pub enabled: bool,
    /// Only holds the things that come after it, as the row of a table does.
    pub holder: bool,
}
/// Which items survive the row cap, in output order. Dialog and menu items are
/// never dropped for page content: layer, then enabled actionable, then disabled,
/// then text, then what only holds other things. How the page begins is kept whole, text and all:
/// the points of a story are as much asked for as its link. Layer items come out first; the rest
/// keep reading order.
pub(super) fn select(items: &[Rank], limit: usize) -> Vec<usize> {
    let begins = items.iter().enumerate().filter(|(_, r)| !r.layer && !r.holder).map(|(i, _)| i).nth(limit / 3).unwrap_or(items.len());
    let class = |i: usize| match (items[i].layer, items[i].holder, items[i].actionable, items[i].enabled) {
        (true, ..) => 0,
        (_, true, ..) => 5,
        _ if i < begins => 1,
        (_, _, true, true) => 2,
        (_, _, true, false) => 3,
        _ => 4,
    };
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| (class(i), i));
    order.truncate(limit);
    order.sort_by_key(|&i| (!items[i].layer, i));
    order
}

/// First non-blank of title, description, help (tooltip).
pub(super) fn name_from(title: Option<String>, description: Option<String>, help: Option<String>) -> String {
    [title, description, help].into_iter().flatten().map(|s| s.trim().to_owned()).find(|s| !s.is_empty()).unwrap_or_default()
}
/// Controls that borrow the label of a child when they have none.
pub(super) fn wants_child_name(kind: &str) -> bool {
    matches!(kind, "button" | "link" | "checkbox" | "switch" | "radio" | "tab" | "menubutton")
}
/// What a child says about its parent: static text, or an image's description.
pub(super) fn child_label(role: &str, text: Option<&str>, description: Option<&str>) -> Option<String> {
    let pick = match role {
        "AXStaticText" => text,
        "AXImage" => description,
        _ => None,
    };
    pick.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

/// Browsers whose pages stay hidden from accessibility until asked.
pub(super) fn is_chromium(app: &str) -> bool {
    let a = app.to_lowercase();
    ["google chrome", "chromium", "microsoft edge", "brave browser", "arc", "opera", "vivaldi"]
        .iter()
        .any(|n| a == *n || a.strip_prefix(n).is_some_and(|rest| rest.starts_with(' ')))
}
/// Firefox and what is built on it. A Firefox that was just started describes no page at all
/// until it is asked for, just like Chrome.
pub(super) fn is_firefox(app: &str) -> bool {
    let a = app.to_lowercase();
    ["firefox", "waterfox", "librewolf", "zen", "nightly", "floorp"].iter()
        .any(|n| a == *n || a.strip_prefix(n).is_some_and(|rest| rest.starts_with(' ')))
}
/// The outermost .app directory of an executable path.
pub(super) fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in exe.components() {
        out.push(part);
        if part.as_os_str().to_str().is_some_and(|p| p.ends_with(".app")) {
            return Some(out);
        }
    }
    None
}
pub(super) fn wants_web(exe: &Path, electron: impl Fn(&Path) -> bool) -> bool {
    let Some(bundle) = bundle_of(exe) else { return false };
    let stem = bundle.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    is_chromium(stem) || is_firefox(stem) || electron(&bundle)
}
pub(super) fn is_electron(bundle: &Path) -> bool {
    bundle.join("Contents/Frameworks/Electron Framework.framework").exists()
}

/// One accessibility flag Openfall turned on, so it can be turned back off.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Entry {
    pub pid: i32,
    pub started: u64,
    /// The Openfall process that flipped it.
    pub owner: i32,
}
pub(super) fn parse_ledger(text: &str) -> Vec<Entry> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str(text) else { return vec![] };
    items
        .iter()
        .filter_map(|i| Some(Entry { pid: i["pid"].as_i64()? as i32, started: i["started"].as_u64()?, owner: i["owner"].as_i64()? as i32 }))
        .collect()
}
pub(super) fn render_ledger(entries: &[Entry]) -> String {
    serde_json::Value::Array(entries.iter().map(|e| serde_json::json!({"pid": e.pid, "started": e.started, "owner": e.owner})).collect()).to_string()
}
/// Entries whose owner is gone (to restore) and entries still owned (to keep).
pub(super) fn split_stale(entries: Vec<Entry>, alive: impl Fn(i32) -> bool) -> (Vec<Entry>, Vec<Entry>) {
    entries.into_iter().partition(|e| !alive(e.owner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers() {
        assert_eq!(layer_of("AXSheet", None), Some("dialog"));
        assert_eq!(layer_of("AXMenu", None), Some("menu"));
        assert_eq!(layer_of("AXWindow", Some("AXSystemDialog")), Some("dialog"));
        assert_eq!(layer_of("AXWindow", Some("AXStandardWindow")), None);
        let window = Some([0., 0., 1200., 800.]);
        assert!(notice_bar("AXGroup", Some([0., 90., 1200., 40.]), window));
        // A question about a permission is a small box, and a sheet is a sheet.
        assert!(!notice_bar("AXGroup", Some([80., 90., 320., 180.]), window) && !notice_bar("AXSheet", Some([0., 90., 1200., 40.]), window));
    }

    #[test]
    fn off_screen_sides() {
        let b = [0., 100., 500., 600.];
        assert!(matches!(side([10., 700., 50., 20.], b), Side::Below));
        assert!(matches!(side([10., 50., 50., 20.], b), Side::Above));
        assert!(matches!(side([600., 200., 50., 20.], b), Side::Aside));
        assert!(matches!(side([10., 590., 50., 20.], b), Side::In));
    }

    #[test]
    fn cap_keeps_dialogs_then_enabled_then_disabled_then_text() {
        let r = |layer, actionable, enabled| Rank { layer, actionable, enabled, holder: false };
        let items = [
            r(false, true, true),  // 0 how it begins
            r(false, false, true), // 1 text
            r(false, true, false), // 2 disabled
            r(false, true, true),  // 3 enabled
            r(true, false, true),  // 4 dialog text
            r(false, true, true),  // 5 enabled
        ];
        assert_eq!(select(&items, 4), [4, 0, 3, 5]);
        assert_eq!(select(&items, 5), [4, 0, 2, 3, 5]);
        assert_eq!(select(&items, 10), [4, 0, 1, 2, 3, 5]);
        // A long table: a row, its cell, a link and its text, again and again.
        let table: Vec<Rank> = (0..400).map(|i| Rank { holder: i % 4 < 2, ..r(false, i % 4 != 3, true) }).collect();
        let kept = select(&table, 90);
        assert!(kept.iter().all(|i| i % 4 > 1) && (0..15).all(|k| kept.contains(&(4 * k + 3))), "{kept:?}");
    }

    #[test]
    fn web_pages_get_more_budget() {
        assert!(budget(true).0 > budget(false).0 && budget(true).2 > budget(false).2);
        assert_eq!(budget(true).0, 600);
    }

    #[test]
    fn naming_fallbacks() {
        let s = |x: &str| Some(x.to_owned());
        assert_eq!(name_from(s("  "), s("Close"), s("Tip")), "Close");
        assert_eq!(name_from(None, None, s("Shows the sidebar")), "Shows the sidebar");
        assert_eq!(name_from(s("OK"), s("x"), s("y")), "OK");
        assert_eq!(name_from(None, s(""), None), "");
        assert!(wants_child_name("link") && !wants_child_name("textfield"));
        assert_eq!(child_label("AXStaticText", Some(" Inbox "), None).as_deref(), Some("Inbox"));
        assert_eq!(child_label("AXImage", None, Some("Mail icon")).as_deref(), Some("Mail icon"));
        assert_eq!(child_label("AXImage", Some("x"), None), None);
        assert_eq!(child_label("AXGroup", Some("x"), Some("y")), None);
    }

    #[test]
    fn web_apps() {
        let no = |_: &Path| false;
        let chrome = Path::new("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
        assert!(wants_web(chrome, no));
        assert!(wants_web(Path::new("/Applications/Microsoft Edge Beta.app/Contents/MacOS/x"), no));
        assert!(wants_web(Path::new("/Applications/Arc.app/Contents/MacOS/Arc"), no));
        assert!(wants_web(Path::new("/Applications/Firefox.app/Contents/MacOS/firefox"), no));
        assert!(wants_web(Path::new("/Applications/Firefox Developer Edition.app/Contents/MacOS/firefox"), no));
        assert!(!wants_web(Path::new("/Applications/Zenith.app/Contents/MacOS/x"), no));
        assert!(!wants_web(Path::new("/Applications/Archive Utility.app/Contents/MacOS/x"), no));
        assert!(!wants_web(Path::new("/Applications/Notes.app/Contents/MacOS/Notes"), no));
        assert!(wants_web(Path::new("/Applications/Slack.app/Contents/MacOS/Slack"), |_| true));
        assert!(!wants_web(Path::new("/usr/bin/tool"), |_| true));
        assert_eq!(bundle_of(Path::new("/A/Foo.app/Contents/Frameworks/Foo Helper.app/x")), Some("/A/Foo.app".into()));
    }

    #[test]
    fn ledger_round_trip_and_stale() {
        let e = vec![Entry { pid: 10, started: 5, owner: 1 }, Entry { pid: 11, started: 6, owner: 2 }];
        assert_eq!(parse_ledger(&render_ledger(&e)), e);
        assert!(parse_ledger("garbage").is_empty());
        let (stale, keep) = split_stale(e, |owner| owner == 2);
        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0].pid, 10);
        assert_eq!(keep[0].pid, 11);
    }
}
