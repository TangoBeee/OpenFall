#![cfg_attr(target_os = "macos", allow(dead_code))]
//! Global shortcut resident agent, login autostart, summon voice/typing logic, and single-instance handoff.
use std::{
    io,
    path::{Path, PathBuf},
};

pub(super) fn typing_key(enabled: bool, bar: &str) -> &'static str {
    if enabled && bar != "Ctrl-Alt-Space" { "Ctrl-Alt-Space" } else { "Off" }
}

pub(super) fn held_for_typing(ms: u128) -> bool { ms >= 300 }

pub(super) fn release(id: i64, signal: &str) -> Option<bool> {
    let (started, elapsed) = signal.split_once(' ')?;
    (started.parse::<i64>().ok()? == id).then_some(held_for_typing(elapsed.parse().ok()?))
}

#[test]
fn typing_shortcut_handoff() {
    assert_eq!(typing_key(true,"Ctrl-Alt-Space"),"Off");
    assert_eq!(typing_key(true,"Off"),"Ctrl-Alt-Space");
    assert_eq!(typing_key(false,"Alt-Space"),"Off");
    assert_eq!(release(20,"20 299"),Some(false));
    assert_eq!(release(20,"20 300"),Some(true));
    assert_eq!(release(20,"19 500"),None);
    assert_eq!(release(20,"20 "),None);
}

/// Map a menu shortcut name to the XDG GlobalShortcuts portal trigger format.
#[allow(dead_code)]
pub fn portal_trigger(name: &str) -> Option<&'static str> {
    Some(match name {
        "Alt-Space" => "ALT+space",
        "Ctrl-Alt-Space" => "CTRL+ALT+space",
        "Shift-Alt-Space" => "SHIFT+ALT+space",
        _ => return None,
    })
}

/// Fallback guidance when a Wayland compositor does not provide the GlobalShortcuts portal.
#[allow(dead_code)]
pub fn wayland_hint(exe: &Path) -> String {
    let path = exe.to_string_lossy();
    let command = if path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)) {
        path.into_owned()
    } else { format!("'{}'", path.replace('\'', "'\\''")) };
    format!("Your desktop does not let Openfall set a shortcut. Bind `{command} --summoned` in your desktop’s keyboard shortcuts.")
}

#[cfg(not(target_os = "macos"))]
pub(super) fn launcher() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(image) = crate::net::upgrade::running_image() { return Ok(image); }
    std::env::current_exe()
}

/// It stays where it is, so the system may start it from there.
#[cfg(not(target_os = "macos"))]
pub(super) fn installed() -> bool {
    #[cfg(windows)]
    return std::env::current_exe().is_ok_and(|e| e.with_file_name("unins000.exe").is_file());
    #[cfg(not(windows))]
    return cfg!(target_os = "linux") && crate::net::upgrade::running_image().is_some();
}

/// XDG autostart `.desktop` file contents for Linux.
#[allow(dead_code)]
pub fn linux_desktop_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Openfall Shortcut\nExec=\"{}\" --shortcut-agent\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exe.to_string_lossy().replace('\\', r"\\\\").replace('"', r#"\\""#)
            .replace('$', r"\\$").replace('`', r"\\`").replace('%', "%%")
    )
}

/// So that the desktop knows the name and the picture of Openfall, and finds it in the list of apps.
#[cfg(target_os = "linux")]
pub(super) fn into_the_menu() {
    // A test, or a try beside the real one, leaves no traces.
    if std::env::var_os("OPENFALL_HOME").is_some() { return; }
    let Some(data) = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share"))) else { return };
    // A package has put it there already.
    if Path::new("/usr/share/applications/openfall.desktop").exists() { return; }
    let Ok(exe) = launcher() else { return };
    if exe.to_str().is_none_or(|s| s.contains(['\n','\r'])) { return; }
    let icon = data.join("icons/hicolor/scalable/apps/openfall.svg");
    for (path, text) in [(icon.clone(), include_str!("../../../../packaging/linux/openfall.svg").to_owned()), (data.join("applications/openfall.desktop"), linux_menu_entry(&exe, &icon))] {
        if std::fs::read_to_string(&path).is_ok_and(|old| old == text) { continue; }
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        let _ = std::fs::write(path, text);
    }
}

#[allow(dead_code)]
fn linux_menu_entry(exe: &Path, icon: &Path) -> String {
    let start = linux_desktop_entry(exe);
    let exec = start.lines().find_map(|l| l.strip_prefix("Exec=")).and_then(|l| l.strip_suffix(" --shortcut-agent")).unwrap_or("openfall").to_owned();
    format!("[Desktop Entry]\nType=Application\nName=Openfall\nComment=Tell your computer what to do\nExec={exec}\nIcon={}\nTerminal=false\nCategories=Utility;\nStartupWMClass=openfall\n", icon.display())
}

#[test]
fn the_menu_entry_starts_openfall_itself() {
    let entry = linux_menu_entry(Path::new("/home/a b/Openfall.AppImage"), Path::new("/home/a b/openfall.svg"));
    assert!(entry.contains("\nExec=\"/home/a b/Openfall.AppImage\"\n") && entry.contains("\nIcon=/home/a b/openfall.svg\n"));
}

#[allow(dead_code)]
pub fn linux_autostart_path(config_home: &Path) -> PathBuf {
    config_home.join("autostart").join("openfall-shortcut.desktop")
}

/// Windows HKCU Run registry value for the resident shortcut agent.
#[allow(dead_code)]
pub fn windows_run_value(exe: &Path) -> String {
    format!("\"{}\" --shortcut-agent", exe.display())
}

/// Write or remove the XDG autostart entry under `config_home`.
#[allow(dead_code)]
pub fn set_linux_autostart_in(config_home: &Path, exe: &Path, enabled: bool) -> io::Result<()> {
    let path = linux_autostart_path(config_home);
    if enabled {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if exe.to_str().is_none_or(|s| s.contains(['\n','\r'])) {
            return Err(io::Error::other("Cannot save this startup path."));
        }
        std::fs::write(path, linux_desktop_entry(exe))
    } else {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SummonMode {
    Listen,
    Type { reason: &'static str },
}

/// Decide whether summoning opens listening or opens directly for typing with a plain reason.
pub fn summon_mode(mic_compiled: bool, has_mic: bool, in_call: bool, voice_ready: bool) -> SummonMode {
    if !mic_compiled {
        return SummonMode::Type { reason: "Voice is not enabled in this build. Type your request." };
    }
    if !has_mic {
        return SummonMode::Type { reason: "No microphone found. Type your request." };
    }
    if in_call {
        return SummonMode::Type { reason: "Microphone is in use by a call. Type your request." };
    }
    if !voice_ready {
        return SummonMode::Type { reason: "Voice is not set up yet. Click the microphone to set it up, or type your request." };
    }
    SummonMode::Listen
}

/// First typed key while listening cancels listening immediately and keeps the typed characters.
#[allow(dead_code)]
pub fn interrupt_listening_with_typed(listening: &mut bool, draft: &mut String, typed: &str) -> bool {
    if !*listening || typed.is_empty() || !typed.chars().any(|c| !c.is_control()) {
        return false;
    }
    *listening = false;
    draft.push_str(typed);
    true
}

/// Signal an already-running bar to summon itself.
pub fn signal_summon(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::fs::write(dir.join("summon.signal"), now.to_string())
}

/// Consume a summon signal if a new one arrived.
pub fn take_summon_signal(dir: &Path, last_seen: &mut String) -> bool {
    take_signal(dir, "summon.signal", last_seen)
}

/// Signal an already-running bar to come to the front without changing listening state.
pub fn signal_show(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::fs::write(dir.join("show.signal"), now.to_string())
}

/// Consume a show signal if a new one arrived.
pub fn take_show_signal(dir: &Path, last_seen: &mut String) -> bool {
    take_signal(dir, "show.signal", last_seen)
}

fn take_signal(dir: &Path, file: &str, last_seen: &mut String) -> bool {
    let path = dir.join(file);
    let Ok(content) = std::fs::read_to_string(&path) else {
        return false;
    };
    let trimmed = content.trim();
    if trimmed.is_empty() || trimmed == last_seen {
        return false;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    if !trimmed.parse::<u128>().is_ok_and(|at| at <= now && now - at <= 10_000_000_000) {
        let _ = std::fs::remove_file(path);
        return false;
    }
    *last_seen = trimmed.to_owned();
    let _ = std::fs::remove_file(path);
    true
}

/// Parse Linux ALSA capture status text to detect whether another process is actively recording.
#[allow(dead_code)]
pub fn alsa_capture_running(status: &str) -> bool {
    status.lines().any(|l| l.trim().eq_ignore_ascii_case("state: running"))
}

#[cfg(not(target_os = "macos"))]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let exe = at_login().map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| Path::new(v).is_absolute())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok_or("No config directory for autostart")?;
        set_linux_autostart_in(&config_home, &exe, enabled).map_err(|e| e.to_string())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let mut cmd = Command::new("reg");
        cmd.creation_flags(0x08000000);
        if enabled {
            cmd.args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "OpenfallShortcut",
                "/t",
                "REG_SZ",
                "/d",
                &windows_run_value(&exe),
                "/f",
            ]);
        } else {
            cmd.args([
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "OpenfallShortcut",
                "/f",
            ]);
        }
        let status = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| e.to_string())?;
        if status.success() || !enabled { Ok(()) } else { Err("Could not update Windows startup entry.".into()) }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn mic_available() -> bool {
    #[cfg(feature = "mic")]
    {
        use cpal::traits::HostTrait;
        cpal::default_host().default_input_device().is_some()
    }
    #[cfg(not(feature = "mic"))]
    {
        false
    }
}

#[cfg(not(target_os = "macos"))]
pub fn in_call() -> bool {
    #[cfg(target_os = "linux")]
    {
        let Ok(cards) = std::fs::read_dir("/proc/asound") else { return false };
        for card in cards.flatten() {
            let name = card.file_name();
            if !name.to_string_lossy().starts_with("card") { continue; }
            let Ok(pcms) = std::fs::read_dir(card.path()) else { continue };
            for pcm in pcms.flatten() {
                let pname = pcm.file_name();
                let ps = pname.to_string_lossy();
                if !ps.starts_with("pcm") || !ps.ends_with('c') { continue; }
                let Ok(subs) = std::fs::read_dir(pcm.path()) else { continue };
                for sub in subs.flatten() {
                    if let Ok(text) = std::fs::read_to_string(sub.path().join("status")) {
                        if alsa_capture_running(&text) { return true; }
                    }
                }
            }
        }
        false
    }
    #[cfg(windows)]
    {
        false
    }
}

#[cfg(not(target_os = "macos"))]
pub fn whisper_ready() -> bool {
    crate::voice::whisper::model_status() == crate::voice::whisper::ModelStatus::Ready
}

#[cfg(not(target_os = "macos"))]
pub fn try_lock(name: &str) -> Option<std::fs::File> {
    use std::fs::OpenOptions;
    let dir = crate::providers::config_dir()?;
    let _ = std::fs::create_dir_all(&dir);
    let mut opts = OpenOptions::new();
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut opts, 3);
    let file = opts.read(true).write(true).create(true).truncate(false).open(dir.join(name)).ok()?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        extern "C" { fn flock(fd: i32, op: i32) -> i32; }
        if unsafe { flock(file.as_raw_fd(), 2 | 4) } == 0 { Some(file) } else { None }
    }
    #[cfg(windows)]
    {
        use std::{ffi::c_void, os::windows::io::AsRawHandle};
        #[repr(C)]
        #[derive(Default)]
        struct Overlapped { internal: [usize; 2], offset: [u32; 2], event: usize }
        #[link(name = "kernel32")]
        extern "system" {
            fn LockFileEx(file: *mut c_void, flags: u32, reserved: u32, low: u32, high: u32, state: *mut Overlapped) -> i32;
        }
        if unsafe { LockFileEx(file.as_raw_handle(), 2 | 1, 0, 1, 0, &mut Overlapped::default()) } != 0 {
            Some(file)
        } else {
            None
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn bar_running() -> bool {
    try_lock("bar.lock").is_none()
}

#[cfg(not(target_os = "macos"))]
pub fn spawn_agent() {
    let Ok(exe) = launcher() else { return };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--shortcut-agent")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let _ = cmd.spawn();
}

/// Is the desktop that this belongs to still there?
#[cfg(target_os = "linux")]
fn session_here() -> bool {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    match wayland_socket(var("WAYLAND_DISPLAY"), var("XDG_RUNTIME_DIR")) {
        Some(socket) => socket.exists(),
        None => x11rb::connect(None).is_ok(),
    }
}
#[cfg(windows)]
fn session_here() -> bool { true }

/// The name may be a whole path; otherwise it is in the folder of the session.
#[allow(dead_code)]
fn wayland_socket(display: Option<std::ffi::OsString>, runtime: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let display = PathBuf::from(display?);
    if display.is_absolute() { Some(display) } else { Some(PathBuf::from(runtime?).join(display)) }
}

/// What the login starts. On Windows that is the one that opens no console window.
#[cfg(not(target_os = "macos"))]
fn at_login() -> io::Result<PathBuf> {
    let exe = launcher()?;
    Ok(Some(exe.with_file_name("openfall-start.exe")).filter(|p| cfg!(windows) && p.is_file()).unwrap_or(exe))
}

#[cfg(not(target_os = "macos"))]
pub fn run_agent() -> Result<(), String> {
    use std::time::Duration;
    let Some(_guard) = try_lock("shortcut-agent.lock") else { return Ok(()); };
    let dir = crate::providers::config_dir().ok_or("No settings directory")?;
    let mut bar = super::summon::Shortcut::new(Default::default(), false);
    let mut typing = super::summon::Shortcut::new(Default::default(), true);
    let mut bound = None;
    let mut held = None;
    let mut looked = std::time::Instant::now();
    loop {
        if !dir.join("shortcut-after-quit").exists() { return Ok(()); }
        // One left over from before a log-out would keep the next one from starting.
        if looked.elapsed() > Duration::from_secs(5) {
            looked = std::time::Instant::now();
            if !session_here() { return Ok(()); }
        }
        let running = bar_running();
        if running && held.is_none() { return Ok(()); }
        let wanted = if running { "Off" } else {
            super::bar::shortcut(std::fs::read_to_string(dir.join("summon-shortcut")).unwrap_or_default().trim())
        };
        let dictate = held.is_some() || typing_key(!running && !dir.join("dictation-off").exists(),wanted) != "Off";
        if bound != Some((wanted,dictate)) {
            bar.set(wanted);
            typing.set(if dictate { "Ctrl-Alt-Space" } else { "Off" });
            bound = Some((wanted,dictate));
        }
        let mut launch = None;
        for (down,at) in typing.changes() {
            if !down {
                if let Some((id,when)) = held.take() {
                    let elapsed = at.saturating_duration_since(when).as_millis();
                    let _ = std::fs::write(dir.join("dictation-up"),format!("{id} {elapsed}"));
                }
            } else if dictate && !running && held.is_none() {
                let when = at;
                let id = chrono::Utc::now().timestamp_millis();
                if let Some(target) = super::bar::typing_target() {
                    held = Some((id,when));
                    launch = Some(vec!["--dictation".to_owned(),id.to_string(),target.to_string()]);
                }
            }
        }
        if bar.pressed() && wanted != "Off" {
            if bar_running() { let _ = signal_summon(&dir); }
            else { launch = Some(vec!["--summoned".into()]); }
        }
        if let Some((_,when)) = held {
            if when.elapsed() > Duration::from_secs(120) { held = None; }
        }
        if let Some(args) = launch {
            bar.set("Off");
            if held.is_none() { typing.set("Off"); }
            let mut cmd = std::process::Command::new(launcher().map_err(|e| e.to_string())?);
            cmd.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let _ = cmd.spawn();
            bound = None;
        }
        std::thread::sleep(Duration::from_millis(if running && held.is_none() { 250 } else { 35 }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summon_opens_listening_or_typing_with_reason() {
        assert_eq!(summon_mode(true, true, false, true), SummonMode::Listen);
        assert!(matches!(summon_mode(true, false, false, true), SummonMode::Type { reason } if reason.contains("No microphone")));
        assert!(matches!(summon_mode(true, true, true, true), SummonMode::Type { reason } if reason.contains("call")));
        assert!(matches!(summon_mode(true, true, false, false), SummonMode::Type { reason } if reason.contains("not set up yet")));
        assert!(matches!(summon_mode(false, true, false, true), SummonMode::Type { reason } if reason.contains("not enabled")));
    }

    #[test]
    fn first_typed_key_ends_listening_and_is_kept() {
        let mut listening = true;
        let mut draft = String::new();
        assert!(!interrupt_listening_with_typed(&mut listening, &mut draft, "\n"));
        assert!(listening);
        assert!(interrupt_listening_with_typed(&mut listening, &mut draft, "o"));
        assert!(!listening);
        assert_eq!(draft, "o");
    }

    #[test]
    fn autostart_entry_created_and_removed_cleanly() {
        let tmp = std::env::temp_dir().join(format!("openfall-autostart-test-{}", std::process::id()));
        let exe = PathBuf::from("/home/über files/100% $test/openfall");
        assert!(wayland_hint(&exe).contains("'/home/über files/100% $test/openfall' --summoned"));
        assert!(linux_desktop_entry(&exe).contains(r#"Exec="/home/über files/100%% \\$test/openfall" --shortcut-agent"#));
        set_linux_autostart_in(&tmp, &exe, true).unwrap();
        let entry = std::fs::read_to_string(linux_autostart_path(&tmp)).unwrap();
        assert!(entry.contains("--shortcut-agent"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true"));
        set_linux_autostart_in(&tmp, &exe, false).unwrap();
        assert!(!linux_autostart_path(&tmp).exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wayland_trigger_and_fallback_hint_and_signal_handoff() {
        assert_eq!(portal_trigger("Alt-Space"), Some("ALT+space"));
        assert_eq!(portal_trigger("Ctrl-Alt-Space"), Some("CTRL+ALT+space"));
        assert_eq!(portal_trigger("Off"), None);
        assert!(wayland_hint(Path::new("/bin/openfall")).contains("/bin/openfall --summoned"));
        assert!(!wayland_hint(Path::new("/bin/openfall")).contains("portal"));
        assert_eq!(windows_run_value(Path::new(r"C:\openfall.exe")), r#""C:\openfall.exe" --shortcut-agent"#);
        assert_eq!(wayland_socket(Some("wayland-0".into()), Some("/run/user/7".into())), Some(PathBuf::from("/run/user/7/wayland-0")));
        // Only a whole path where Wayland is.
        #[cfg(unix)]
        assert_eq!(wayland_socket(Some("/tmp/w".into()), None), Some(PathBuf::from("/tmp/w")));
        assert_eq!(wayland_socket(None, Some("/run/user/7".into())), None);
        assert!(alsa_capture_running("state: RUNNING\nowner_pid : 42\n"));
        assert!(!alsa_capture_running("closed\n"));

        let tmp = std::env::temp_dir().join(format!("openfall-signal-test-{}", std::process::id()));
        let mut seen = String::new();
        assert!(!take_summon_signal(&tmp, &mut seen));
        signal_summon(&tmp).unwrap();
        assert!(take_summon_signal(&tmp, &mut seen));
        assert!(!take_summon_signal(&tmp, &mut seen));
        std::fs::write(tmp.join("summon.signal"), "1").unwrap();
        assert!(!take_summon_signal(&tmp, &mut seen));
        let mut show_seen = String::new();
        assert!(!take_show_signal(&tmp, &mut show_seen));
        signal_show(&tmp).unwrap();
        assert!(take_show_signal(&tmp, &mut show_seen));
        assert!(!take_show_signal(&tmp, &mut show_seen));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
