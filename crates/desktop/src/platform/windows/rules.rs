//! Rules for Windows that need no Windows, so that they are tested on every system.

/// What people call an app, from the name of its program file and the title of its window. The other
/// systems say it themselves; here a window only has a title, and "Inbox - Google Chrome" is none.
pub(super) fn app_name(exe: &str, title: &str) -> String {
    let title = clean(title);
    // Every program has its own way to put its name last: "Page - Google Chrome", "Page — Firefox".
    let last = [" - ", " — ", " – "].iter().filter_map(|s| title.rsplit_once(s)).map(|(_, end)| end.trim()).min_by_key(|end| end.len()).unwrap_or(&title);
    let exe = exe.trim();
    let known = match exe.to_lowercase().trim_end_matches(".exe") {
        "chrome" if last == "Chromium" => "Chromium",
        "chrome" => "Google Chrome",
        "msedge" => "Microsoft Edge",
        "firefox" => "Firefox",
        "brave" => "Brave",
        "opera" => "Opera",
        "vivaldi" => "Vivaldi",
        "winword" => "Word",
        "excel" => "Excel",
        "powerpnt" => "PowerPoint",
        "onenote" => "OneNote",
        "outlook" | "olk" => "Outlook",
        "hxoutlook" => "Mail",
        "ms-teams" | "teams" => "Microsoft Teams",
        "code" => "Visual Studio Code",
        "explorer" => "File Explorer",
        "notepad" => "Notepad",
        "mspaint" => "Paint",
        "windowsterminal" | "openconsole" => "Windows Terminal",
        "cmd" | "conhost" => "Command Prompt",
        "powershell" => "Windows PowerShell",
        "taskmgr" => "Task Manager",
        // One process holds the windows of every Store app of the older kind.
        "applicationframehost" => last,
        _ => "",
    };
    if !known.is_empty() { return known.into(); }
    let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    // The title writes the same name the way people do.
    if !last.is_empty() && plain(last) == plain(exe) { last.into() } else if exe.is_empty() { title } else { exe.into() }
}

/// The number Windows has for a key of this name, and whether it is one of those that old keyboards
/// did not have: games tell the arrows from the number pad by that. Of a pair it is the left one.
pub(super) fn named_key(name: &str) -> Option<(u16, bool)> {
    Some(match name {
        "shift" => (0xA0, false), "ctrl" | "control" => (0xA2, false), "alt" | "option" => (0xA4, false),
        "enter" => (0x0D, false), "tab" => (0x09, false), "space" => (0x20, false), "backspace" => (0x08, false), "escape" => (0x1B, false),
        "pageup" => (0x21, true), "pagedown" => (0x22, true), "end" => (0x23, true), "home" => (0x24, true),
        "left" => (0x25, true), "up" => (0x26, true), "right" => (0x27, true), "down" => (0x28, true), "delete" => (0x2E, true),
        f => (0x6F + f.strip_prefix('f')?.parse::<u16>().ok().filter(|n| (1..=12).contains(n))?, false),
    })
}

/// Is one of the keys and mouse buttons that are `down` the person's? `ours` are down because of us, or
/// were a moment ago. `before` were down when we began: they count again once they have been let go of.
pub(super) fn theirs(down: &[u16], ours: &[u16], before: &mut Vec<u16>) -> bool {
    before.retain(|k| down.contains(k));
    // Both keys of a pair go by a common number as well.
    let common = |k: u16| match k { 0xA0 | 0xA1 => 0x10, 0xA2 | 0xA3 => 0x11, 0xA4 | 0xA5 => 0x12, k => k };
    down.iter().any(|k| !before.contains(k) && !ours.iter().any(|o| o == k || common(*o) == *k))
}

/// Edge writes its name with a character of no width in it, which no other text matches.
pub(super) fn clean(title: &str) -> String {
    title.chars().filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{feff}')).collect::<String>().trim().to_owned()
}

/// Does this title say that its window is the app `want`? Only at its end, after a separator:
/// "How to use Word - Google Chrome" is not Word.
pub(super) fn titled(title: &str, want: &str) -> bool {
    let title = clean(title).to_lowercase();
    title.strip_suffix(want).is_some_and(|before| before.is_empty() || before.ends_with([' ', '-', '—', '–', '|']))
}

/// Names and ids of apps, from lines that each hold an id, a tab and a name.
pub(super) fn listed(lines: &str) -> Vec<(String, String)> {
    lines.lines().filter_map(|l| l.trim_start_matches('\u{feff}').trim_end().split_once('\t'))
        .filter(|(id, name)| !id.is_empty() && !name.trim().is_empty())
        .map(|(id, name)| (name.trim().to_owned(), id.to_owned())).collect()
}

/// Can what has this ARIA description hold several lines?
pub(super) fn many_lines(properties: &str) -> bool { properties.split(';').any(|p| p.trim() == "multiline=true") }

/// Invisible resize borders (`[left, top, right, bottom]`) between `GetWindowRect` and
/// `DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)`.
pub(super) fn border_insets(window: [f64; 4], visible: [f64; 4]) -> [f64; 4] {
    [
        (visible[0] - window[0]).max(0.),
        (visible[1] - window[1]).max(0.),
        ((window[0] + window[2]) - (visible[0] + visible[2])).max(0.),
        ((window[1] + window[3]) - (visible[1] + visible[3])).max(0.),
    ]
}

/// Expand a desired visible frame by `[left, top, right, bottom]` invisible borders
/// so `SetWindowPos` places the visible frame at `target`.
pub(super) fn with_border(target: [f64; 4], border: [f64; 4]) -> [f64; 4] {
    [
        target[0] - border[0],
        target[1] - border[1],
        target[2] + border[0] + border[2],
        target[3] + border[1] + border[3],
    ]
}

#[test]
fn invisible_border_compensation_fits_visible_frame() {
    let border = border_insets([93., 100., 814., 607.], [100., 100., 800., 600.]);
    assert_eq!(border, [7., 0., 7., 7.]);
    let left = with_border([0., 0., 960., 1040.], border);
    let right = with_border([960., 0., 960., 1040.], border);
    assert_eq!(left, [-7., 0., 974., 1047.]);
    assert_eq!(right, [953., 0., 974., 1047.]);
    let vis = |r: [f64; 4]| [r[0] + border[0], r[1] + border[1], r[2] - border[0] - border[2], r[3] - border[1] - border[3]];
    assert_eq!(vis(left), [0., 0., 960., 1040.]);
    assert_eq!(vis(right), [960., 0., 960., 1040.]);
    assert_eq!(with_border([0., 0., 960., 1040.], [0.; 4]), [0., 0., 960., 1040.]);
}

#[test]
fn an_app_has_the_name_people_use() {
    let name = |exe: &str, title: &str| app_name(exe, title);
    assert_eq!(name("chrome", "Inbox (3) - ana@example.com - Google Chrome"), "Google Chrome");
    assert_eq!(name("chrome", "Page - Chromium"), "Chromium");
    assert_eq!(name("msedge", "Page and 2 more pages - Personal - Microsoft\u{200b} Edge"), "Microsoft Edge");
    assert_eq!(name("firefox", "Page — Mozilla Firefox"), "Firefox");
    assert_eq!(name("WINWORD", "report.docx - Word"), "Word");
    assert_eq!(name("ApplicationFrameHost", "Settings"), "Settings");
    assert_eq!(name("notepad++", "new 1 - Notepad++"), "Notepad++");
    assert_eq!(name("Spotify", "Spotify Premium"), "Spotify");
    assert_eq!(name("Slack", "general (Channel) - Acme - Slack"), "Slack");
    assert_eq!(name("", "Untitled"), "Untitled");
    // The rules for risky keys and for browsers know the apps by these names.
    for (exe, title) in [("chrome", "x"), ("msedge", "x"), ("firefox", "x"), ("brave", "x"), ("opera", "x"), ("vivaldi", "x")] {
        assert!(crate::platform::is_browser(&app_name(exe, title)), "{exe}");
    }
    assert!(!crate::platform::is_browser(&app_name("notepad", "Edge cases - Notepad")));
}

#[test]
fn every_key_a_game_uses_has_a_number() {
    for k in ["space", "enter", "escape", "tab", "f1", "f12", "shift", "ctrl", "alt"] { assert_eq!(named_key(k).map(|k| k.1), Some(false), "{k}"); }
    for k in ["up", "down", "left", "right"] { assert_eq!(named_key(k).map(|k| k.1), Some(true), "{k}"); }
    assert_eq!([named_key("f1"), named_key("f12"), named_key("f13"), named_key("w"), named_key("cmd"), named_key("")], [Some((0x70, false)), Some((0x7B, false)), None, None, None, None]);
}

#[test]
fn the_persons_keys_are_told_from_ours() {
    let (w, shift, right_shift, common, escape, button) = (0x57, 0xA0, 0xA1, 0x10, 0x1B, 1);
    let none = &mut vec![];
    assert!(!theirs(&[], &[], none) && !theirs(&[w, shift, common, button], &[w, shift, button], none));
    assert!(theirs(&[w, escape], &[w], none));
    assert!(theirs(&[shift, right_shift, common], &[shift], none), "the other shift is theirs");
    assert!(theirs(&[button], &[w], none));
    // The Return that sent the request may still be down when we begin.
    let mut before = vec![0x0D];
    assert!(!theirs(&[0x0D, w], &[w], &mut before));
    assert!(!theirs(&[], &[], &mut before));
    assert!(theirs(&[0x0D], &[], &mut before), "pressed again");
}

#[test]
fn a_title_names_its_app_at_its_end() {
    assert!(titled("report.docx - Word", "word") && titled("Settings", "settings"));
    assert!(titled("Page - Microsoft\u{200b} Edge", "microsoft edge"));
    assert!(!titled("How to use Word - Google Chrome", "word") && !titled("Crossword", "word"));
}

#[test]
fn store_apps_come_with_their_ids() {
    let apps = listed("\u{feff}windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel\tSettings\r\n\r\nno tab here\r\n{1AC14E77}\\calc.exe\tCalculator \r\n");
    assert_eq!(apps.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["Settings", "Calculator"]);
    assert_eq!(apps[1].1, "{1AC14E77}\\calc.exe");
}

#[test]
fn a_field_of_many_lines() {
    assert!(many_lines("readonly=false;multiline=true;required=false"));
    assert!(!many_lines("multiline=false") && !many_lines(""));
}

#[test]
fn risky_keys_are_judged_by_the_app_and_not_by_the_page() {
    use crate::engine::{risk::{assess, Risk}, session::{Node, Op}};
    let enter = |title: &str| {
        let mut field = Node::new("f", "textfield", "Your text", "hi");
        field.edit = true;
        assess(&Op::Key("enter".into()), Some(&field), &[], &format!("{} — {title}", app_name("chrome", title)), false)
    };
    assert!(matches!(enter("(3) WhatsApp - Google Chrome"), Risk::Ask(_)));
    assert_eq!(enter("Online headlines - Google Chrome"), Risk::Safe);
}

/// Pick the monitor matching `wanted` (from `MonitorFromWindow`), falling back to `primary`.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn pick_monitor<T>(wanted: Option<isize>, monitors: Vec<(isize, T)>, primary: T) -> T {
    let Some(wanted) = wanted.filter(|&h| h != 0) else { return primary };
    monitors.into_iter().find_map(|(h, m)| (h == wanted).then_some(m)).unwrap_or(primary)
}

#[test]
fn recording_picks_the_front_windows_monitor() {
    let list = || vec![(101, "primary"), (202, "second")];
    assert_eq!(pick_monitor(Some(202), list(), "primary"), "second");
    assert_eq!(pick_monitor(Some(101), list(), "primary"), "primary");
    assert_eq!(pick_monitor(None, list(), "primary"), "primary");
    assert_eq!(pick_monitor(Some(0), list(), "primary"), "primary");
    assert_eq!(pick_monitor(Some(303), list(), "primary"), "primary");
}
