//! Verified app installation on Windows (winget / signed installers) and Linux (native package managers).
//! Nothing unsigned is ever started.
#![cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code, unused_imports))]
use super::{command::{self, Ran}, files::Installed, Result};
use std::{path::Path, process::Command, time::Duration};

const LONG: Duration = Duration::from_secs(30 * 60);

pub fn is_flatpak_id(id: &str) -> bool {
    id.len() >= 5 && id.len() <= 128
        && id.matches('.').count() >= 2
        && !id.contains("..")
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        && id.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
        && id.bytes().last().is_some_and(|b| b.is_ascii_alphanumeric())
}

pub fn valid_id(id: &str, os: &str) -> bool {
    let id = id.trim();
    if id.is_empty() || id.contains("..") || id.starts_with('-') || id.ends_with('-') { return false; }
    match os {
        "windows" => {
            id.len() >= 3 && id.len() <= 128
                && id.contains('.')
                && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'))
                && id.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
                && (id.bytes().last().is_some_and(|b| b.is_ascii_alphanumeric()) || id.ends_with("++"))
        }
        "linux" => {
            if is_flatpak_id(id) { return true; }
            id.len() >= 2 && id.len() <= 64
                && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_' | b'+'))
                && id.bytes().next().is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                && (id.bytes().last().is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) || id.ends_with("++"))
        }
        _ => false,
    }
}

#[cfg(any(windows, test))]
pub fn parse_winget_publisher(show_output: &str) -> Option<String> {
    show_output.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("Publisher:")?;
        let pub_name = rest.trim();
        (!pub_name.is_empty()).then(|| pub_name.to_owned())
    })
}

#[cfg(any(target_os = "linux", test))]
pub fn flatpakref_verified(text: &str) -> bool {
    let mut https_url = false;
    let mut has_gpg = false;
    for line in text.lines().map(str::trim) {
        if let Some(u) = line.strip_prefix("Url=") {
            https_url = u.trim().starts_with("https://");
        } else if let Some(k) = line.strip_prefix("GPGKey=") {
            has_gpg = k.trim().len() >= 32;
        }
    }
    https_url && has_gpg
}

#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum LinuxMgr { Apt, Dnf, Pacman, Zypper }

#[cfg(any(target_os = "linux", test))]
fn linux_mgr_args(mgr: LinuxMgr, id: &str, root: bool) -> (&'static str, Vec<String>) {
    let (bin, mut args): (&'static str, Vec<String>) = match mgr {
        LinuxMgr::Apt => ("/usr/bin/apt-get", vec!["install".into(), "-y".into(), "--no-remove".into(), "--".into(), id.into()]),
        LinuxMgr::Dnf => ("/usr/bin/dnf", vec!["install".into(), "-y".into(), "--".into(), id.into()]),
        LinuxMgr::Pacman => ("/usr/bin/pacman", vec!["-S".into(), "--noconfirm".into(), "--".into(), id.into()]),
        LinuxMgr::Zypper => ("/usr/bin/zypper", vec!["--non-interactive".into(), "install".into(), "--".into(), id.into()]),
    };
    if root {
        (bin, args)
    } else {
        args.insert(0, bin.into());
        ("/usr/bin/pkexec", args)
    }
}

#[cfg(target_os = "linux")]
fn detect_linux_mgr() -> Option<LinuxMgr> {
    use std::sync::OnceLock;
    static MGR: OnceLock<Option<LinuxMgr>> = OnceLock::new();
    *MGR.get_or_init(|| {
        [
            ("/usr/bin/apt-get", LinuxMgr::Apt),
            ("/usr/bin/dnf", LinuxMgr::Dnf),
            ("/usr/bin/pacman", LinuxMgr::Pacman),
            ("/usr/bin/zypper", LinuxMgr::Zypper),
        ]
        .into_iter()
        .find_map(|(p, m)| Path::new(p).is_file().then_some(m))
    })
}

#[cfg(target_os = "linux")]
fn flatpak_scope(stop: &dyn Fn() -> bool) -> &'static str {
    let mut cmd = Command::new("/usr/bin/flatpak");
    cmd.args(["remotes", "--user", "--columns=name"]).env("LC_ALL", "C");
    let user = command::run(&mut cmd, Duration::from_secs(10), 4096, stop)
        .is_ok_and(|r| r.code == Some(0) && String::from_utf8_lossy(&r.out).lines().any(|l| l.trim() == "flathub"));
    if user { "--user" } else { "--system" }
}

#[cfg(windows)]
fn winget_path() -> Option<std::path::PathBuf> {
    use std::sync::OnceLock;
    static BIN: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    BIN.get_or_init(|| {
        let local = std::env::var_os("LOCALAPPDATA")?;
        let p = std::path::PathBuf::from(local).join(r"Microsoft\WindowsApps\winget.exe");
        p.symlink_metadata().is_ok().then_some(p)
    }).clone()
}

/// Install a package by exact ID via winget (Windows) or the system package manager (Linux).
pub fn run(id: &str, stop: &dyn Fn() -> bool) -> Result<Ran> {
    let id = id.trim();
    if !valid_id(id, std::env::consts::OS) {
        return Err("Give the exact package ID to install.".into());
    }
    #[cfg(windows)]
    {
        let bin = winget_path().ok_or("winget is not available on this computer.")?;
        let mut show = Command::new(&bin);
        show.args(["show", "--exact", "--id", id, "--source", "winget", "--accept-source-agreements", "--disable-interactivity"]);
        std::os::windows::process::CommandExt::creation_flags(&mut show, 0x08000000);
        let info = command::run(&mut show, Duration::from_secs(30), 20_000, stop)
            .map_err(|e| format!("Could not check package {id}: {e}"))?;
        if info.code != Some(0) {
            return Err(format!("Could not verify exact package {id} in winget."));
        }
        let publisher = parse_winget_publisher(&String::from_utf8_lossy(&info.out));

        let mut cmd = Command::new(&bin);
        cmd.args([
            "install", "--exact", "--id", id, "--source", "winget",
            "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity",
        ]);
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x08000000);
        let ran = command::run(&mut cmd, LONG, 20_000, stop)
            .map_err(|e| format!("Could not install {id}: {e}"))?;
        if ran.code == Some(0) {
            let msg = match publisher {
                Some(p) => format!("Installed {id} by {p} via winget."),
                None => format!("Installed {id} via winget."),
            };
            return Ok(Ran { out: msg.into_bytes(), code: Some(0), ..Default::default() });
        }
        // APPINSTALLER_CLI_ERROR_UPDATE_NOT_APPLICABLE: it is here already, and up to date.
        if ran.code == Some(-1978335189) {
            return Ok(Ran { out: format!("{id} is installed already.").into_bytes(), code: Some(0), ..Default::default() });
        }
        return Err(format!("winget did not finish installing {id}."));
    }
    #[cfg(target_os = "linux")]
    {
        if is_flatpak_id(id) {
            if !Path::new("/usr/bin/flatpak").is_file() {
                return Err("Flatpak is not installed on this computer.".into());
            }
            let scope = flatpak_scope(stop);
            let mut cmd = Command::new("/usr/bin/flatpak");
            cmd.args(["install", "--noninteractive", scope, "flathub", id]);
            let ran = command::run(&mut cmd, LONG, 20_000, stop)
                .map_err(|e| format!("Could not install {id}: {e}"))?;
            if ran.code == Some(0) {
                return Ok(Ran { out: format!("Installed {id} via Flatpak.").into_bytes(), code: Some(0), ..Default::default() });
            }
            return Err(format!("Flatpak did not finish installing {id}."));
        }
        let mgr = detect_linux_mgr().ok_or("No supported system package manager was found.")?;
        if mgr == LinuxMgr::Apt {
            let mut check = Command::new("/usr/bin/apt-cache");
            check.args(["show", "--no-all-versions", "--", id]).env("LC_ALL", "C");
            let found = command::run(&mut check, Duration::from_secs(15), 4096, stop)
                .is_ok_and(|r| r.code == Some(0));
            if !found {
                return Err(format!("There is no package called {id}."));
            }
        }
        let root = unsafe { libc::geteuid() } == 0;
        if !root && !Path::new("/usr/bin/pkexec").is_file() {
            return Err("System authorization (pkexec) is not available to install packages.".into());
        }
        let (prog, args) = linux_mgr_args(mgr, id, root);
        let mut cmd = Command::new(prog);
        cmd.args(&args).env("LC_ALL", "C");
        let ran = command::run(&mut cmd, LONG, 20_000, stop)
            .map_err(|e| format!("Could not install {id}: {e}"))?;
        if ran.code == Some(0) {
            return Ok(Ran { out: format!("Installed {id} via the system package manager.").into_bytes(), code: Some(0), ..Default::default() });
        }
        return Err(format!("The package manager did not finish installing {id}."));
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = stop;
        Err("Package manager install is not used on this system.".into())
    }
}

/// Verify an Authenticode signature on Windows using WinVerifyTrust.
#[cfg(windows)]
fn windows_signature_valid(file: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[repr(C)]
    struct Guid { d1: u32, d2: u16, d3: u16, d4: [u8; 8] }
    #[repr(C)]
    struct WinTrustFileInfo {
        cb_struct: u32,
        file_path: *const u16,
        h_file: *mut std::ffi::c_void,
        known_subject: *mut Guid,
    }
    #[repr(C)]
    struct WinTrustData {
        cb_struct: u32,
        policy_callback: *mut std::ffi::c_void,
        sip_client_data: *mut std::ffi::c_void,
        ui_choice: u32,
        revocation_checks: u32,
        union_choice: u32,
        file_info: *mut WinTrustFileInfo,
        state_action: u32,
        state_data: *mut std::ffi::c_void,
        url_reference: *const u16,
        prov_flags: u32,
        ui_context: u32,
        signature_settings: *mut std::ffi::c_void,
    }
    #[link(name = "wintrust")]
    extern "system" {
        fn WinVerifyTrust(hwnd: isize, action: *mut Guid, data: *mut WinTrustData) -> i32;
    }
    // WINTRUST_ACTION_GENERIC_VERIFY_V2 {00AAC56B-CD44-11d0-8CC2-00C04FC295EE}
    let mut action = Guid { d1: 0x00AAC56B, d2: 0xCD44, d3: 0x11D0, d4: [0x8C, 0xC2, 0x00, 0xC0, 0x4F, 0xC2, 0x95, 0xEE] };
    let wide: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let mut info = WinTrustFileInfo {
        cb_struct: std::mem::size_of::<WinTrustFileInfo>() as u32,
        file_path: wide.as_ptr(),
        h_file: std::ptr::null_mut(),
        known_subject: std::ptr::null_mut(),
    };
    const WTD_UI_NONE: u32 = 2;
    const WTD_REVOKE_WHOLECHAIN: u32 = 1;
    const WTD_CHOICE_FILE: u32 = 1;
    const WTD_STATEACTION_VERIFY: u32 = 1;
    const WTD_STATEACTION_CLOSE: u32 = 2;
    let mut data = WinTrustData {
        cb_struct: std::mem::size_of::<WinTrustData>() as u32,
        policy_callback: std::ptr::null_mut(),
        sip_client_data: std::ptr::null_mut(),
        ui_choice: WTD_UI_NONE,
        revocation_checks: WTD_REVOKE_WHOLECHAIN,
        union_choice: WTD_CHOICE_FILE,
        file_info: &mut info,
        state_action: WTD_STATEACTION_VERIFY,
        state_data: std::ptr::null_mut(),
        url_reference: std::ptr::null(),
        prov_flags: 0,
        ui_context: 0,
        signature_settings: std::ptr::null_mut(),
    };
    let status = unsafe { WinVerifyTrust(-1, &mut action, &mut data) };
    data.state_action = WTD_STATEACTION_CLOSE;
    unsafe { WinVerifyTrust(-1, &mut action, &mut data) };
    status == 0
}

/// Verify and install a downloaded installer file on Windows or Linux.
/// Refuses unsigned files so nothing unsigned is ever started.
pub fn install_file(file: &Path, stop: &dyn Fn() -> bool) -> Result<Option<Installed>> {
    let kind = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let name = file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    #[cfg(windows)]
    {
        if !matches!(kind.as_str(), "msi" | "exe" | "msix" | "appx") { return Ok(None); }
        if !windows_signature_valid(file) {
            return Err(format!("Not installed: Windows could not verify who signed {name:?}. Nothing unsigned is started."));
        }
        if kind == "msi" {
            let mut cmd = Command::new(r"C:\Windows\System32\msiexec.exe");
            cmd.arg("/i").arg(file).args(["/passive", "/norestart"]);
            let ran = command::run(&mut cmd, LONG, 20_000, stop)
                .map_err(|e| format!("Could not run installer for {name:?}: {e}"))?;
            if matches!(ran.code, Some(0) | Some(3010)) {
                return Ok(Some(Installed { name, path: std::path::PathBuf::new(), new: true }));
            }
            return Err(format!("The installer for {name:?} did not complete."));
        }
        // Signed .exe / .msix / .appx: hand off to Windows to open normally.
        return Ok(None);
    }
    #[cfg(target_os = "linux")]
    {
        match kind.as_str() {
            "flatpakref" => {
                let text = std::fs::read_to_string(file).map_err(|e| format!("Cannot read {name:?}: {e}"))?;
                if !flatpakref_verified(&text) {
                    return Err(format!("Not installed: {name:?} has no HTTPS source or GPG key. Nothing unsigned is started."));
                }
                if !Path::new("/usr/bin/flatpak").is_file() {
                    return Err("Flatpak is not installed on this computer.".into());
                }
                let scope = flatpak_scope(stop);
                let mut cmd = Command::new("/usr/bin/flatpak");
                cmd.args(["install", "--noninteractive", scope]).arg(file);
                let ran = command::run(&mut cmd, LONG, 20_000, stop)
                    .map_err(|e| format!("Could not install {name:?}: {e}"))?;
                if ran.code == Some(0) {
                    return Ok(Some(Installed { name, path: std::path::PathBuf::new(), new: true }));
                }
                Err(format!("Flatpak did not finish installing {name:?}."))
            }
            "deb" | "rpm" => Ok(None),
            "appimage" => {
                Err(format!("Not installed: AppImage {name:?} is not signed by a system package manager. Install it through the system package manager or run it yourself."))
            }
            _ => Ok(None),
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (kind, name, stop);
        Ok(None)
    }
}

#[test]
fn package_id_and_signature_validation() {
    assert!(valid_id("VideoLAN.VLC", "windows"));
    assert!(valid_id("OBSProject.OBSStudio", "windows"));
    assert!(!valid_id("vlc", "windows"));
    assert!(!valid_id("--force", "windows"));
    assert!(!valid_id("Foo..Bar", "windows"));
    assert!(!valid_id("VideoLAN.VLC; calc", "windows"));

    assert!(valid_id("vlc", "linux"));
    assert!(valid_id("obs-studio", "linux"));
    assert!(valid_id("org.videolan.VLC", "linux"));
    assert!(valid_id("g++", "linux"));
    assert!(!valid_id("vlc-", "linux"));
    assert!(!valid_id("vlc+", "linux"));
    assert!(!valid_id("VideoLAN.VLC-", "windows"));
    assert!(!valid_id("VideoLAN.VLC+", "windows"));
    assert!(!valid_id("-y", "linux"));
    assert!(!valid_id("vlc; rm -rf /", "linux"));
    assert!(!valid_id("A", "linux"));

    let show = "Found VLC media player [VideoLAN.VLC]\nVersion: 3.0.21\nPublisher: VideoLAN\n";
    assert_eq!(parse_winget_publisher(show).as_deref(), Some("VideoLAN"));
    assert_eq!(parse_winget_publisher("Found Thing [A.B]\n"), None);

    assert!(flatpakref_verified("[Flatpak Ref]\nUrl=https://dl.flathub.org/repo/\nGPGKey=mQINBFx123456789012345678901234567890\n"));
    assert!(!flatpakref_verified("[Flatpak Ref]\nUrl=http://example.com/repo/\nGPGKey=mQINBFx123456789012345678901234567890\n"));
    assert!(!flatpakref_verified("[Flatpak Ref]\nUrl=https://dl.flathub.org/repo/\n"));

    for (mgr, expected_bin) in [
        (LinuxMgr::Apt, "/usr/bin/apt-get"),
        (LinuxMgr::Dnf, "/usr/bin/dnf"),
        (LinuxMgr::Pacman, "/usr/bin/pacman"),
        (LinuxMgr::Zypper, "/usr/bin/zypper"),
    ] {
        let (bin, args) = linux_mgr_args(mgr, "vlc", false);
        assert_eq!(bin, "/usr/bin/pkexec");
        assert_eq!(args[0], expected_bin);
        if mgr == LinuxMgr::Apt { assert!(args.iter().any(|a| a == "--no-remove")); }
        assert!(!args.iter().any(|a| a.contains("unauthenticated") || a.contains("nogpgcheck")));
        let (root_bin, _) = linux_mgr_args(mgr, "vlc", true);
        assert_eq!(root_bin, expected_bin);
    }
}
