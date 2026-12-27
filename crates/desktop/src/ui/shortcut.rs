#![cfg_attr(target_os = "macos", allow(dead_code))]
//! Global shortcut resident agent, login autostart, summon voice/typing logic, and single-instance handoff.
use std::{
    io,
    path::{Path, PathBuf},
};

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
    format!(
        "Wayland shortcut portal unavailable. Bind `{} --summoned` in your desktop's keyboard shortcuts.",
        exe.display()
    )
}

/// XDG autostart `.desktop` file contents for Linux.
#[allow(dead_code)]
pub fn linux_desktop_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Openfall Shortcut\nExec=\"{}\" --shortcut-agent\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exe.display()
    )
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
        return SummonMode::Type { reason: "Voice needs Realtime or whisper.cpp. Type your request." };
    }
    SummonMode::Listen
}

/// First typed key while listening cancels listening immediately and keeps the typed characters.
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
    let path = dir.join("summon.signal");
    let Ok(content) = std::fs::read_to_string(&path) else {
        return false;
    };
    let trimmed = content.trim();
    if trimmed.is_empty() || trimmed == last_seen {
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
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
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
    let has_cli = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| ["whisper-cli", "whisper-cpp"].map(|name| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))))
        .any(|path| path.is_file());
    let has_model = std::env::var_os("OPENFALL_WHISPER_MODEL")
        .map(PathBuf::from)
        .or_else(|| crate::providers::config_dir().map(|dir| dir.join("ggml-base.bin")))
        .is_some_and(|path| path.is_file());
    has_cli && has_model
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
    let Ok(exe) = std::env::current_exe() else { return };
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

#[cfg(not(target_os = "macos"))]
pub fn run_agent() -> Result<(), String> {
    use std::time::Duration;
    let Some(_guard) = try_lock("shortcut-agent.lock") else { return Ok(()); };
    let dir = crate::providers::config_dir().ok_or("No settings directory")?;
    let mut bound_key = String::new();
    let mut poll: Option<super::summon::Poll> = None;
    loop {
        if !dir.join("shortcut-after-quit").exists() {
            return Ok(());
        }
        if bar_running() {
            // Yield the global hotkey while the bar itself is open.
            poll = None;
            bound_key.clear();
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        let wanted = std::fs::read_to_string(dir.join("summon-shortcut"))
            .ok()
            .map(|s| s.trim().to_owned())
            .unwrap_or_else(|| "Alt-Space".into());
        if wanted == "Off" {
            poll = None;
            bound_key.clear();
            std::thread::sleep(Duration::from_millis(400));
            continue;
        }
        if wanted != bound_key || poll.is_none() {
            poll = None;
            bound_key = wanted.clone();
            if let Ok((p, _)) = super::summon::bind_global(&wanted) {
                poll = Some(p);
            } else {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        }
        if let Some(read) = &mut poll {
            match read() {
                Ok(true) => {
                    if bar_running() {
                        let _ = signal_summon(&dir);
                    } else if let Ok(exe) = std::env::current_exe() {
                        let mut cmd = std::process::Command::new(exe);
                        cmd.arg("--summoned")
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null());
                        #[cfg(windows)]
                        {
                            use std::os::windows::process::CommandExt;
                            cmd.creation_flags(0x08000000);
                        }
                        let _ = cmd.spawn();
                        poll = None;
                        bound_key.clear();
                        std::thread::sleep(Duration::from_millis(400));
                    }
                }
                Ok(false) => std::thread::sleep(Duration::from_millis(40)),
                Err(()) => {
                    poll = None;
                    bound_key.clear();
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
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
        assert!(matches!(summon_mode(true, true, false, false), SummonMode::Type { reason } if reason.contains("whisper.cpp")));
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
        let exe = PathBuf::from("/usr/local/bin/openfall");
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
        assert_eq!(windows_run_value(Path::new(r"C:\openfall.exe")), r#""C:\openfall.exe" --shortcut-agent"#);
        assert!(alsa_capture_running("state: RUNNING\nowner_pid : 42\n"));
        assert!(!alsa_capture_running("closed\n"));

        let tmp = std::env::temp_dir().join(format!("openfall-signal-test-{}", std::process::id()));
        let mut seen = String::new();
        assert!(!take_summon_signal(&tmp, &mut seen));
        signal_summon(&tmp).unwrap();
        assert!(take_summon_signal(&tmp, &mut seen));
        assert!(!take_summon_signal(&tmp, &mut seen));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
