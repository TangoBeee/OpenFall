//! Rules for Linux that need no bus, so that they are tested on every system.
use crate::{engine::session::Result, platform::keys::Key};

pub(super) fn before_typing(edit: bool, focused: Result<()>, wait: impl FnOnce() -> Result<()>) -> Result<()> {
    if edit { focused?; wait()?; }
    Ok(())
}

#[test]
fn direct_insert_fallback_needs_focus() {
    assert!(before_typing(true, Err("failed".into()), || panic!()).is_err());
    assert!(before_typing(true, Ok(()), || Err("wrong field".into())).is_err());
}

// AtspiStateType: which bit a state is, in the first word and in the second.
pub(super) const ACTIVE: u32 = 1 << 1;
pub(super) const CHECKED: u32 = 1 << 4;
pub(super) const EDITABLE: u32 = 1 << 7;
const ENABLED: u32 = 1 << 8;
pub(super) const FOCUSED: u32 = 1 << 12;
pub(super) const MODAL: u32 = 1 << 16;
pub(super) const MULTI_LINE: u32 = 1 << 17;
pub(super) const SELECTED: u32 = 1 << 23;
const SENSITIVE: u32 = 1 << 24;
pub(super) const SHOWING: u32 = 1 << 25;
const READ_ONLY: u32 = 1 << (43 - 32);

/// Can a control be used, or is it greyed out? One toolkit says only "sensitive", another only
/// "enabled", and a browser says neither of a field that can be read but not changed.
pub(super) fn enabled(states: [u32; 2]) -> bool { states[0] & (ENABLED | SENSITIVE) != 0 || states[1] & READ_ONLY != 0 }

/// The names of roles differ between toolkits: "push button" in most, "button" in newer ones.
pub(super) fn simple_role(role: &str) -> &'static str {
    match role {
        "push button" | "toggle button" | "button" | "push button menu" => "button",
        "link" => "link",
        "entry" | "text" | "text box" => "textfield",
        "search box" => "searchfield",
        "combo box" => "combobox",
        "label" | "static" | "paragraph" => "text",
        "heading" => "heading",
        "check box" | "checkbox" | "check menu item" | "menu item checkbox" => "checkbox",
        "radio button" | "radio" | "radio menu item" | "menu item radio" => "radio",
        "page tab" | "tab" => "tab",
        "menu item" => "menuitem",
        "menu" => "menu",
        "list item" | "table row" | "row" | "option" => "row",
        "table cell" | "cell" | "grid cell" => "cell",
        "tree item" => "treeitem",
        "slider" => "slider",
        "spin button" => "stepper",
        "image" | "icon" => "image",
        "switch" => "switch",
        _ => "",
    }
}
/// Something a person clicks or fills in.
pub(super) fn control(role: &str) -> bool {
    matches!(role, "button" | "link" | "textfield" | "searchfield" | "combobox" | "checkbox" | "radio" | "tab" | "menuitem" | "slider" | "stepper" | "switch")
}
/// What is in one of these is what its name says already. In a menu, a list or a tree it is more.
pub(super) fn whole(role: &str) -> bool {
    matches!(role, "button" | "link" | "textfield" | "searchfield" | "textarea" | "checkbox" | "radio" | "tab" | "slider" | "stepper" | "switch" | "image")
}
/// What everything in an open dialog or menu belongs to. An alert is a dialog of the desktop; on a
/// page it is only a line of text that has just appeared.
pub(super) fn layer(role: &str, web: bool) -> Option<&'static str> {
    match role {
        "dialog" | "file chooser" | "color chooser" | "font chooser" => Some("dialog"),
        "alert" if !web => Some("dialog"),
        "menu" | "popup menu" => Some("menu"),
        _ => None,
    }
}

/// Does an action of this name do what a click does? The names for programs, not those for people.
/// "clickAncestor" is what the text in a button has: the button is there itself.
pub(super) fn clicks(action: &str) -> bool {
    matches!(action.trim().to_lowercase().as_str(), "click" | "press" | "activate" | "jump" | "toggle" | "select" | "check" | "uncheck"
        | "cycle" | "open" | "close" | "switch" | "expand" | "collapse" | "expand or contract" | "sort")
}

/// How long a text is, the way the app counts: the interface says in bytes, and one toolkit takes it
/// for the units of its own strings.
pub(super) fn length(text: &str, toolkit: &str) -> i32 {
    (if toolkit.eq_ignore_ascii_case("qt") { text.encode_utf16().count() } else { text.len() }) as i32
}

/// Is the window that has its inside at `client` the one that the app says is at `rect`? Some
/// toolkits count the frame (left, right, top, bottom) that the window manager puts around it.
pub(super) fn same_place(client: [f64; 4], frame: [f64; 4], rect: [f64; 4]) -> bool {
    let [x, y, w, h] = client;
    let [left, right, top, bottom] = frame;
    rect == client || rect == [x - left, y - top, w + left + right, h + top + bottom]
}

/// The number X11 has for what a key writes or does.
pub(super) fn symbol(key: &Key) -> Result<i32> {
    Ok(match *key {
        Key::Char(ch) => ch as i32,
        Key::Named(n) => match n {
            "enter" => 0xff0d,
            "tab" => 0xff09,
            "space" => 0x20,
            "backspace" => 0xff08,
            "delete" => 0xffff,
            "escape" => 0xff1b,
            "left" => 0xff51,
            "up" => 0xff52,
            "right" => 0xff53,
            "down" => 0xff54,
            "home" => 0xff50,
            "end" => 0xff57,
            "pageup" => 0xff55,
            "pagedown" => 0xff56,
            f if f.starts_with('f') => 0xffbe + f[1..].parse::<i32>().map_err(|_| "Bad key")? - 1,
            _ => return Err(format!("Unknown key {n}")),
        },
    })
}

/// Other names that an app may have on the accessibility bus, in small letters: its id, the last part
/// of that, and its program. Not a program that starts many apps.
pub(super) fn other_names(id: &str, exec: &str) -> Vec<String> {
    let last = id.rsplit('.').next().unwrap_or(id);
    let shared = ["", "flatpak", "snap", "env", "sh", "bash", "python", "python3", "java", "electron", "gapplication"].contains(&exec);
    let mut out: Vec<String> = [id, last].into_iter().chain((!shared).then_some(exec)).filter(|n| n.len() > 1).map(str::to_lowercase).collect();
    out.dedup();
    out
}

/// Is a window on the current workspace? `0xFFFFFFFF` means every workspace;
/// a missing property on either side lets the window stay.
pub(super) fn on_workspace(window: Option<u32>, current: Option<u32>) -> bool {
    match (window, current) {
        (Some(0xFFFF_FFFF), _) | (None, _) | (_, None) => true,
        (Some(w), Some(c)) => w == c,
    }
}

pub(super) fn rect_fits(actual: [f64; 4], target: [f64; 4]) -> bool {
    actual.into_iter().zip(target).all(|(x, y)| (x - y).abs() <= 24.)
}

/// Poll a window's rectangle until it fits `target` or `wait` says time is up.
pub(super) fn poll_until_fits(
    target: [f64; 4],
    mut read: impl FnMut() -> Option<[f64; 4]>,
    mut wait: impl FnMut() -> bool,
) -> Option<[f64; 4]> {
    let mut last = None;
    loop {
        let done = wait();
        if let Some(rect) = read() {
            if rect_fits(rect, target) { return Some(rect); }
            last = Some(rect);
        }
        if done { return last; }
    }
}

#[test]
fn workspace_filter_and_move_resize_polling() {
    assert!(on_workspace(Some(0), Some(0)));
    assert!(!on_workspace(Some(1), Some(0)));
    assert!(on_workspace(Some(0xFFFF_FFFF), Some(0)));
    assert!(on_workspace(None, Some(0)));
    assert!(on_workspace(Some(2), None));

    let target = [0., 0., 960., 1040.];
    assert!(rect_fits([10., 0., 950., 1040.], target));
    assert!(!rect_fits([30., 0., 960., 1040.], target));

    // Stops early as soon as the window manager finishes placing the window.
    let tries = std::cell::Cell::new(0usize);
    let placed = poll_until_fits(
        target,
        || Some(if tries.get() >= 3 { [2., 0., 958., 1040.] } else { [200., 200., 600., 400.] }),
        || { tries.set(tries.get() + 1); tries.get() >= 30 },
    );
    assert_eq!(tries.get(), 3);
    assert_eq!(placed, Some([2., 0., 958., 1040.]));

    // Gives up at the deadline and returns the last seen rectangle.
    let mut tries = 0usize;
    let stuck = poll_until_fits(
        target,
        || Some([200., 200., 600., 400.]),
        || { tries += 1; tries >= 5 },
    );
    assert_eq!(tries, 5);
    assert_eq!(stuck, Some([200., 200., 600., 400.]));
}

#[test]
fn states_are_the_right_bits() {
    assert_eq!([ACTIVE, CHECKED, EDITABLE, FOCUSED, MODAL, MULTI_LINE, SELECTED, SHOWING], [2, 0x10, 0x80, 0x1000, 0x1_0000, 0x2_0000, 0x80_0000, 0x200_0000]);
    assert!(enabled([ENABLED, 0]) && enabled([SENSITIVE, 0]) && enabled([0, READ_ONLY]));
    assert!(!enabled([SHOWING | FOCUSED, 0]));
}

#[test]
fn roles_of_all_toolkits() {
    // In the order: the classic names, and those of the newest.
    for (old, new, is) in [("push button", "button", "button"), ("check box", "checkbox", "checkbox"), ("entry", "text box", "textfield"),
        ("page tab", "tab", "tab"), ("icon", "image", "image"), ("table cell", "grid cell", "cell"), ("table row", "row", "row"), ("radio button", "radio", "radio")] {
        assert_eq!([simple_role(old), simple_role(new)], [is, is]);
    }
    assert_eq!(simple_role("search box"), "searchfield");
    assert!(control("button") && !control("text") && !control("row") && !control(""));
    assert!(whole("link") && !whole("menuitem") && !whole("row") && !whole("text"));
    assert_eq!([layer("dialog", true), layer("alert", false), layer("alert", true), layer("popup menu", true), layer("panel", false)], [Some("dialog"), Some("dialog"), None, Some("menu"), None]);
}

#[test]
fn a_click_has_many_names() {
    assert!(["click", "Press", "jump", "toggle", "expand or contract"].into_iter().all(clicks));
    assert!(!["clickAncestor", "click ancestor", "SetFocus", "ShowMenu", "", "drücken"].into_iter().any(clicks));
}

#[test]
fn a_length_is_what_the_app_counts() {
    assert_eq!([length("Grüße 👍", "gtk"), length("Grüße 👍", "Qt"), length("abc", "")], [12, 8, 3]);
}

#[test]
fn every_key_a_game_uses_has_a_number() {
    let of = |key: &str| symbol(&crate::platform::keys::parse(key).unwrap().key).unwrap();
    assert_eq!([of("w"), of("1"), of("space"), of("enter"), of("escape"), of("left"), of("down"), of("f1"), of("f12")],
        [0x77, 0x31, 0x20, 0xff0d, 0xff1b, 0xff51, 0xff54, 0xffbe, 0xffc9]);
}

#[test]
fn a_window_is_found_with_and_without_its_frame() {
    let (client, frame) = ([101., 137., 800., 600.], [1., 1., 37., 1.]);
    assert!(same_place(client, frame, client) && same_place(client, frame, [100., 100., 802., 638.]));
    assert!(!same_place(client, frame, [100., 100., 800., 600.]));
    assert!(same_place(client, [0.; 4], client));
}

#[test]
fn an_app_has_more_names_than_one() {
    assert_eq!(other_names("org.gnome.Nautilus", "nautilus"), ["org.gnome.nautilus", "nautilus"]);
    assert_eq!(other_names("com.spotify.Client", "flatpak"), ["com.spotify.client", "client"]);
    assert_eq!(other_names("google-chrome", "google-chrome-stable"), ["google-chrome", "google-chrome-stable"]);
}
