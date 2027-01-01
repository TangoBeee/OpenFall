//! The keyboard shortcuts of the desktop itself, for desktops that keep Alt-Space or let no program take a key.
use std::process::{Command, Stdio};

const LIST: &str = "org.gnome.settings-daemon.plugins.media-keys";
const OURS: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/openfall/";

fn desktop(name: &str) -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case(name)))
}
fn ask(args: &[&str]) -> Option<String> {
    let out = Command::new("gsettings").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Whether the desktop itself answers to Alt-Space: with the menu of the window, or with its own search.
pub(crate) fn keeps_alt_space() -> bool {
    if desktop("KDE") { return true; }
    desktop("GNOME") && ask(&["get", "org.gnome.desktop.wm.keybindings", "activate-window-menu"]).is_some_and(|keys| keys.to_lowercase().contains("'<alt>space'"))
}

fn keys(name: &str) -> Option<&'static str> {
    Some(match name { "Alt-Space" => "<Alt>space", "Ctrl-Alt-Space" => "<Control><Alt>space", "Shift-Alt-Space" => "<Shift><Alt>space", _ => return None })
}

/// The paths of the list, with ours or without it.
fn listed(list: &str, ours: bool) -> String {
    let mut all: Vec<&str> = list.split('\'').skip(1).step_by(2).filter(|p| *p != OURS).collect();
    if ours { all.push(OURS); }
    if all.is_empty() { "@as []".into() } else { format!("[{}]", all.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", ")) }
}
fn text(value: &str) -> String { format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'")) }

/// The desktop starts "openfall --summoned" with these keys, also when Openfall is closed.
pub(crate) fn bind_key(name: &str, program: &std::path::Path) -> Option<()> {
    if !desktop("GNOME") || name == "Alt-Space" && keeps_alt_space() { return None; }
    let program = program.to_str().filter(|p| !p.contains(['\n', '\r']))?;
    let command = format!("'{}' --summoned", program.replace('\'', "'\\''"));
    let list = ask(&["get", LIST, "custom-keybindings"])?;
    let own = format!("{LIST}.custom-keybinding:{OURS}");
    for (key, value) in [("name", "Openfall"), ("command", command.as_str()), ("binding", keys(name)?)] { ask(&["set", &own, key, &text(value)])?; }
    ask(&["set", LIST, "custom-keybindings", &listed(&list, true)]).map(|_| ())
}

pub(crate) fn forget_key() {
    if !desktop("GNOME") { return; }
    if let Some(list) = ask(&["get", LIST, "custom-keybindings"]).filter(|l| l.contains(OURS)) {
        ask(&["set", LIST, "custom-keybindings", &listed(&list, false)]);
        ask(&["reset-recursively", &format!("{LIST}.custom-keybinding:{OURS}")]);
    }
}

#[test]
fn the_other_shortcuts_of_the_person_stay() {
    assert_eq!(listed("@as []", true), format!("['{OURS}']"));
    assert_eq!(listed("@as []", false), "@as []");
    assert_eq!(listed("['/a/custom0/', '/a/custom1/']", true), format!("['/a/custom0/', '/a/custom1/', '{OURS}']"));
    assert_eq!(listed(&format!("['/a/custom0/', '{OURS}']"), true), format!("['/a/custom0/', '{OURS}']"));
    assert_eq!(listed(&format!("['{OURS}', '/a/custom0/']"), false), "['/a/custom0/']");
    assert_eq!(text("'/home/a b/it'\\''s' --summoned"), "'\\'/home/a b/it\\'\\\\\\'\\'s\\' --summoned'");
}
