//! "Take a screenshot": the whole screen as a picture where the person keeps theirs. It stays on this
//! computer, and no model sees it.
use super::*;
use std::path::{Path, PathBuf};

const FAILED: &str = "The screenshot did not work.";

/// A new file in this folder, never one that is there.
fn place(dir: &Path, kind: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).map_err(|_| FAILED)?;
    let name = format!("Screenshot {}", chrono::Local::now().format("%Y-%m-%d at %H.%M.%S"));
    (1..100).map(|n| dir.join(if n == 1 { format!("{name}.{kind}") } else { format!("{name} ({n}).{kind}") }))
        .find(|p| !p.exists()).ok_or_else(|| FAILED.into())
}

fn told(file: &Path) -> String {
    let dir = file.parent().and_then(Path::file_name).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    match dir.as_str() {
        "" => "Took a screenshot 📸".into(),
        "Desktop" => "Took a screenshot 📸 It’s on your Desktop.".into(),
        _ => format!("Took a screenshot 📸 It’s in your {dir} folder."),
    }
}

#[cfg(any(test, not(target_os = "macos")))]
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn keep(img: &crate::capture::shot::Rgb, dir: &Path) -> Result<PathBuf> {
    use std::io::Write;
    let (w, h) = (u16::try_from(img.w).map_err(|_| FAILED)?, u16::try_from(img.h).map_err(|_| FAILED)?);
    let mut jpeg = vec![];
    jpeg_encoder::Encoder::new(&mut jpeg, 92).encode(&img.px, w, h, jpeg_encoder::ColorType::Rgb).map_err(|_| FAILED)?;
    let file = place(dir, "jpg")?;
    std::fs::OpenOptions::new().write(true).create_new(true).open(&file).and_then(|mut f| f.write_all(&jpeg)).map_err(|_| FAILED)?;
    Ok(file)
}

#[cfg(target_os = "macos")]
pub(crate) fn take(stop: &dyn Fn() -> bool) -> Result<String> {
    use std::process::{Command, Stdio};
    if !screen_allowed() {
        return Err("I need Screen Recording for that. Switch it on for Openfall in System Settings → Privacy & Security.".into());
    }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or(FAILED)?);
    // Where the person has their own screenshots put.
    let own = Command::new("/usr/bin/defaults").args(["read", "com.apple.screencapture", "location"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()
        .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .map(|s| s.strip_prefix("~/").map_or_else(|| PathBuf::from(&s), |rest| home.join(rest)))
        .filter(|p| p.is_absolute() && p.is_dir());
    let file = place(&own.unwrap_or_else(|| home.join("Desktop")), "png")?;
    if stop() { return Err(FAILED.into()); }
    let done = Command::new("/usr/sbin/screencapture").arg("-x").arg(&file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if done.is_ok_and(|s| s.success()) && file.metadata().is_ok_and(|m| m.len() > 0) { Ok(told(&file)) } else { Err(FAILED.into()) }
}

#[cfg(windows)]
pub(crate) fn take(stop: &dyn Fn() -> bool) -> Result<String> {
    use ::windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Screenshots, SHGetKnownFolderPath, KF_FLAG_CREATE}};
    let img = whole_screen()?;
    if stop() { return Err(FAILED.into()); }
    let dir = unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_CREATE, None).map_err(|_| FAILED)?;
        let dir = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const _));
        PathBuf::from(dir.map_err(|_| FAILED)?)
    };
    keep(&img, &dir).map(|f| told(&f))
}

#[cfg(target_os = "linux")]
pub(crate) fn take(stop: &dyn Fn() -> bool) -> Result<String> {
    // Under Wayland the desktop takes it, and says where it put it.
    if wayland() { return screenshot_by_the_desktop(stop).map(|f| told(&f)); }
    let img = whole_screen().ok_or(FAILED)?;
    if stop() { return Err(FAILED.into()); }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or(FAILED)?);
    let pictures = command::run(std::process::Command::new("xdg-user-dir").arg("PICTURES"), std::time::Duration::from_millis(500), 4096, stop).ok()
        .filter(|o| o.code == Some(0) && !o.late && !o.cut)
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.out).trim())).filter(|p| p.is_absolute() && *p != home);
    if stop() { return Err(FAILED.into()); }
    keep(&img, &pictures.unwrap_or_else(|| home.join("Pictures")).join("Screenshots")).map(|f| told(&f))
}

#[test]
fn a_screenshot_is_kept_beside_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let img = crate::capture::shot::Rgb { w: 4, h: 2, px: vec![200; 24] };
    let at = dir.path().join("Screenshots");
    let (one, two) = (keep(&img, &at).unwrap(), keep(&img, &at).unwrap());
    assert!(one != two && one.is_file() && two.is_file());
    let back = crate::capture::shot::Rgb::from_jpeg(&std::fs::read(&one).unwrap()).unwrap();
    assert_eq!((back.w, back.h), (4, 2));
    assert_eq!(told(&one), "Took a screenshot 📸 It’s in your Screenshots folder.");
    assert_eq!(told(Path::new("/x/Desktop/a.png")), "Took a screenshot 📸 It’s on your Desktop.");
}
