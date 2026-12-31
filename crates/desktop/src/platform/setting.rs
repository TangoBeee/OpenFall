use super::{command::{self,Ran}, Result};
use std::{process::Command,time::Duration};

const FAILED: &str = "Could not confirm that system setting.";
type Call<'a> = dyn FnMut(&str,&[&str]) -> Result<String> + 'a;

pub fn requested(words: &str) -> Option<String> {
    requested_for(words, std::env::consts::OS)
}

fn requested_for(words: &str, os: &str) -> Option<String> {
    let words = words.trim().trim_end_matches(['.','!']).to_ascii_lowercase();
    let s = words.strip_prefix("please ").unwrap_or(&words);
    if os == "android" { if let Some(what) = on_phone(s) { return Some(what); } }
    if matches!(os,"windows"|"linux") {
        if let Some(volume) = crate::agent::shortcuts::volume_setting(s) { return Some(volume); }
    }
    if matches!(os,"macos"|"windows"|"linux") && matches!(s, "screenshot" | "take a screenshot" | "take screenshot" | "take a screenshot of the screen" | "take a screenshot of my screen"
        | "take a screenshot of this" | "screenshot this" | "screenshot the screen" | "capture the screen" | "capture my screen" | "take a picture of the screen" | "take a picture of my screen") {
        return Some("screenshot screen".into());
    }
    if matches!(os, "linux" | "windows") {
        let theme = ["switch to ", "change to ", "set appearance to ", "set the appearance to "].iter()
            .find_map(|prefix| s.strip_prefix(prefix));
        match theme {
            Some("light mode" | "light theme") => return Some("dark off".into()),
            Some("dark mode" | "dark theme") => return Some("dark on".into()),
            _ => {}
        }
    }
    // "Turn dark mode off again", "turn it back on" with its name.
    let s = [" again", " now", " please"].iter().fold(s, |s, end| s.strip_suffix(end).unwrap_or(s));
    let back = s.strip_suffix(" back on").map(|n| format!("{n} on")).or_else(|| s.strip_suffix(" back off").map(|n| format!("{n} off")));
    let s = back.as_deref().unwrap_or(s);
    // "Turn wi fi on", "dark mode off", "switch on the wifi".
    let bare = s.strip_prefix("turn ").or_else(|| s.strip_prefix("switch ")).unwrap_or(s);
    let (name,on) = if let Some(s) = bare.strip_prefix("on ").filter(|_| bare != s).or_else(|| s.strip_prefix("enable ")) { (s,true) }
        else if let Some(s) = bare.strip_prefix("off ").filter(|_| bare != s).or_else(|| s.strip_prefix("disable ")) { (s,false) }
        else if let Some(s) = bare.strip_suffix(" on") { (s,true) }
        else if let Some(s) = bare.strip_suffix(" off") { (s,false) }
        else {
            let s = s.strip_prefix("set ")?;
            let (what,n) = s.strip_prefix("the ").unwrap_or(s).split_once(" to ")?;
            let n = n.strip_suffix('%').or_else(|| n.strip_suffix(" percent")).unwrap_or(n).parse::<u8>().ok()?;
            return match what {
                "brightness" | "screen brightness" if n > 0 && n <= 100 && matches!(os,"macos"|"linux"|"windows"|"android") => Some(format!("brightness {n}")),
                "volume" | "system volume" if n <= 100 && matches!(os,"linux"|"windows"|"android") => Some(format!("volume {n}")),
                _ => None,
            };
        };
    let name = name.strip_prefix("the ").unwrap_or(name);
    let state = if on { "on" } else { "off" };
    match name.strip_prefix("system ").unwrap_or(name) {
        "dark mode" | "dark theme" if matches!(os,"macos"|"linux"|"windows"|"android") => Some(format!("dark {state}")),
        "light mode" | "light theme" if on && matches!(os,"macos"|"linux"|"windows"|"android") => Some("dark off".into()),
        "do not disturb" if matches!(os,"linux"|"android") => Some(format!("quiet {state}")),
        "dnd" if os == "android" => Some(format!("quiet {state}")),
        "flashlight" | "torch" | "flash light" if os == "android" => Some(format!("torch {state}")),
        "auto rotate" | "auto-rotate" | "autorotate" | "auto rotation" | "screen rotation" if os == "android" => Some(format!("rotate {state}")),
        "rotation lock" | "portrait lock" if os == "android" => Some(format!("rotate {}", if on { "off" } else { "on" })),
        "silent mode" | "silent" if os == "android" => Some(format!("ringer {}", if on { "silent" } else { "normal" })),
        "vibrate mode" | "vibration mode" | "vibrate" if os == "android" => Some(format!("ringer {}", if on { "vibrate" } else { "normal" })),
        "wi-fi" | "wifi" | "wi fi" if os == "android" || on && matches!(os,"macos"|"linux"|"windows") => Some(format!("wifi {state}")),
        "bluetooth" if os == "android" || on && matches!(os,"linux"|"windows") => Some(format!("bluetooth {state}")),
        _ => None,
    }
}

/// What a phone has one sure way for in every app. Only whole sentences: "mute Ana" and "skip the ad" are something else.
fn on_phone(s: &str) -> Option<String> {
    match s { "mute" => return Some("volume mute".into()), "unmute" => return Some("volume unmute".into()), _ => {} }
    if let Some(volume) = crate::agent::shortcuts::volume_setting(s) { return Some(volume); }
    let words: Vec<&str> = s.split_whitespace().filter(|w| !matches!(*w, "the" | "my" | "this" | "a" | "current")).collect();
    let said = words.join(" ");
    let what = match said.as_str() {
        "screenshot" | "take screenshot" | "take screen shot" | "take screenshot of" | "take screenshot of screen" | "take screenshot of phone" | "take screenshot of page" | "screenshot screen"
            | "screenshot page" | "capture screen" | "take picture of screen" => "screenshot screen",
        "lock screen" | "lock phone" | "lock device" | "turn off screen" | "turn screen off" | "switch off screen" | "switch screen off" => "lock screen",
        // Android lets no app do this by itself: its own menu comes up, and the person taps.
        "turn off phone" | "turn phone off" | "switch off phone" | "switch phone off" | "shut down phone" | "shut phone down" | "power off" | "power off phone" | "restart phone" | "reboot phone" | "reboot"
            | "open power menu" | "show power menu" => "power menu",
        "put phone on silent" | "set phone to silent" | "silence phone" | "phone on silent" | "make phone silent" => "ringer silent",
        "put phone on vibrate" | "set phone to vibrate" | "phone on vibrate" => "ringer vibrate",
        "take phone off silent" | "turn on ringer" | "turn ringer on" | "unsilence phone" => "ringer normal",
        "brightness up" | "increase brightness" | "raise brightness" | "turn up brightness" | "turn brightness up" | "more brightness" | "brighter" | "make it brighter" | "make screen brighter" | "brighten screen"
            | "increase screen brightness" => "brightness up",
        "brightness down" | "decrease brightness" | "reduce brightness" | "lower brightness" | "turn down brightness" | "turn brightness down" | "less brightness" | "dim screen" | "make screen dimmer"
            | "make screen darker" | "reduce screen brightness" => "brightness down",
        "full brightness" | "max brightness" | "maximum brightness" | "brightness max" | "brightness full" | "set brightness to max" | "set brightness to maximum" | "set brightness to full"
            | "turn brightness all way up" => "brightness 100",
        "minimum brightness" | "lowest brightness" | "set brightness to minimum" | "turn brightness all way down" => "brightness 5",
        _ => "",
    };
    if !what.is_empty() { return Some(what.into()); }
    if let ["brightness", rest @ ..] = words.as_slice() {
        let n = match rest { ["to" | "at", n] | [n] | [n, "percent"] | ["to" | "at", n, "percent"] => n.trim_end_matches('%').parse::<u8>().ok()?, _ => return None };
        return (1..=100).contains(&n).then(|| format!("brightness {n}"));
    }
    let sound = |w: &str| matches!(w, "music" | "song" | "track" | "podcast" | "playback" | "audio" | "audiobook");
    let one = |w: &str| matches!(w, "song" | "track" | "episode");
    Some(match words.as_slice() {
        ["pause" | "stop", w] if sound(w) => "media pause",
        ["stop", "playing", w] if sound(w) => "media pause",
        ["resume" | "continue" | "unpause", w] if sound(w) => "media play",
        ["next", w] | ["play" | "skip", "next", w] | ["skip" | "go", "to", "next", w] | ["skip", w] if one(w) => "media next",
        ["previous", w] | ["play", "previous", w] | ["go", "to", "previous", w] | ["go", "back", "to", "previous", w] if one(w) => "media previous",
        _ => return None,
    }.into())
}

/// How loud it is and whether it is muted, after setting what is given.
type Volume<'a> = dyn FnMut(Option<u8>, Option<bool>) -> Result<(u8, bool)> + 'a;

/// "30", "up 12", "down 12", "mute", "unmute": done and read again.
fn loudness(what: &str, volume: &mut Volume) -> Result<()> {
    let (to, muted) = match what.split_once(' ') {
        None if what == "mute" => (None, Some(true)),
        None if what == "unmute" => (None, Some(false)),
        None => { let n = parse_percent("volume", what)?; (Some(n), (n > 0).then_some(false)) }
        Some((way, by)) => {
            let by = parse_percent("volume", by)?;
            let (now, _) = volume(None, None)?;
            // What was muted stays so when it is turned down.
            match way {
                "up" => (Some(now.saturating_add(by).min(100)), Some(false)),
                "down" => (Some(now.saturating_sub(by)), None),
                _ => return Err(FAILED.into()),
            }
        }
    };
    let (n, off) = volume(to, muted)?;
    if to.is_none_or(|t| t == n) && muted.is_none_or(|m| m == off) { Ok(()) } else { Err(FAILED.into()) }
}

/// Newer systems have the first tool, older ones the second.
fn linux_volume(new: bool, to: Option<u8>, muted: Option<bool>, call: &mut Call) -> Result<(u8, bool)> {
    let tool = if new { "/usr/bin/wpctl" } else { "/usr/bin/pactl" };
    let at = if new { "@DEFAULT_AUDIO_SINK@" } else { "@DEFAULT_SINK@" };
    if let Some(n) = to { call(tool, &[if new { "set-volume" } else { "set-sink-volume" }, at, &format!("{n}%")])?; }
    if let Some(m) = muted { call(tool, &[if new { "set-mute" } else { "set-sink-mute" }, at, if m { "1" } else { "0" }])?; }
    let read = call(tool, &[if new { "get-volume" } else { "get-sink-volume" }, at])?;
    let n = if new { read.split_whitespace().nth(1).and_then(|s| s.parse::<f64>().ok()).map(|v| v * 100.) }
        else { read.split_whitespace().find_map(|w| w.strip_suffix('%')?.parse::<f64>().ok()) }.filter(|n| (0. ..=250.).contains(n)).ok_or(FAILED)?;
    let off = if new { read.contains("[MUTED]") } else { call(tool, &["get-sink-mute", at])?.ends_with("yes") };
    Ok((n.round() as u8, off))
}

#[cfg(test)]
fn volume_matches(got: f32, want: u8) -> bool {
    got.is_finite() && (got * 100.).round() == f32::from(want)
}

#[cfg(any(test, target_os = "macos"))]
fn brightness_matches(got: f32, want: u8) -> bool {
    got.is_finite() && ((got * 100.).round() - f32::from(want)).abs() <= 2.0
}

fn parse_percent(key: &str, value: &str) -> Result<u8> {
    value.parse::<u8>().ok().filter(|n| *n <= 100 && (*n > 0 || key == "volume")).ok_or_else(|| FAILED.into())
}

#[cfg(windows)]
fn notify_theme_change() {
    use windows::Win32::{Foundation::{HWND, LPARAM, WPARAM}, UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE}};
    let name: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
    // Broadcast with a short timeout so a hung window never blocks us.
    let mut _res = 0usize;
    unsafe {
        let _ = SendMessageTimeoutW(HWND(-1isize as *mut _), WM_SETTINGCHANGE, WPARAM(0), LPARAM(name.as_ptr() as isize), SMTO_ABORTIFHUNG, 500, Some(&mut _res));
    }
}

#[cfg(any(test, windows))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RadioTarget { Wifi, Bluetooth }

#[cfg(any(test, windows))]
impl RadioTarget {
    fn key(self) -> &'static str { match self { Self::Wifi => "wifi", Self::Bluetooth => "bluetooth" } }
    fn label(self) -> &'static str { match self { Self::Wifi => "Wi-Fi", Self::Bluetooth => "Bluetooth" } }
    fn page(self) -> &'static str { match self { Self::Wifi => "ms-settings:network-wifi", Self::Bluetooth => "ms-settings:bluetooth" } }
}

#[cfg(any(test, windows))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RadioOutcome { Confirmed, Denied, Missing, Failed }

#[cfg(any(test, windows))]
fn finish_windows_radio(target: RadioTarget, on: bool, outcome: RadioOutcome, open_page: impl FnOnce(&str) -> Result<()>) -> Result<Ran> {
    let state = if on { "on" } else { "off" };
    match outcome {
        RadioOutcome::Confirmed => Ok(Ran { out: format!("Confirmed {} {state}", target.key()).into_bytes(), code: Some(0), ..Default::default() }),
        RadioOutcome::Denied => {
            open_page(target.page())?;
            Ok(Ran { out: format!("Opened {} settings because Windows did not allow changing {}.", target.label(), target.label()).into_bytes(), code: Some(1), ..Default::default() })
        }
        RadioOutcome::Missing => {
            open_page(target.page())?;
            Ok(Ran { out: format!("Opened {} settings because no {} radio was found.", target.label(), target.label()).into_bytes(), code: Some(1), ..Default::default() })
        }
        RadioOutcome::Failed => Err(FAILED.into()),
    }
}

#[cfg(any(test, windows))]
fn confirm_windows_radio(
    mut check: impl FnMut() -> std::result::Result<bool, ()>,
    stop: impl Fn() -> bool,
    timeout: Duration,
    mut sleep: impl FnMut(Duration),
) -> RadioOutcome {
    let begun = std::time::Instant::now();
    loop {
        if stop() || begun.elapsed() >= timeout { return RadioOutcome::Failed; }
        match check() {
            Ok(true) => return RadioOutcome::Confirmed,
            Ok(false) => {}
            Err(()) => return RadioOutcome::Failed,
        }
        if stop() || begun.elapsed() >= timeout { return RadioOutcome::Failed; }
        sleep(Duration::from_millis(50));
    }
}

#[cfg(windows)]
fn set_windows_radio(target: RadioTarget, on: bool, stop: &dyn Fn() -> bool) -> RadioOutcome {
    use std::sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc};
    use windows::{
        Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
        Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    };
    let kind = match target { RadioTarget::Wifi => RadioKind::WiFi, RadioTarget::Bluetooth => RadioKind::Bluetooth };
    let want = if on { RadioState::On } else { RadioState::Off };
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancel = cancelled.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    // Run WinRT radio calls on a fresh MTA thread so COM apartment state never collides and timeouts still work.
    std::thread::spawn(move || {
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            let _ = tx.send(RadioOutcome::Failed);
            return;
        }
        let res = (|| -> windows::core::Result<RadioOutcome> {
            if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
                return Ok(RadioOutcome::Denied);
            }
            let radios = Radio::GetRadiosAsync()?.join()?;
            let mut found = false;
            for i in 0..radios.Size()? {
                let radio = radios.GetAt(i)?;
                if radio.Kind()? != kind { continue; }
                found = true;
                let change = radio.State()? != want;
                if cancel.load(Ordering::Acquire) { return Ok(RadioOutcome::Failed); }
                if change && radio.SetStateAsync(want)?.join()? != RadioAccessStatus::Allowed {
                    return Ok(RadioOutcome::Denied);
                }
            }
            if !found { return Ok(RadioOutcome::Missing); }
            Ok(confirm_windows_radio(
                || {
                    let radios = Radio::GetRadiosAsync().and_then(|op| op.join()).map_err(|_| ())?;
                    let (mut seen, mut any_want, mut all_want) = (false, false, true);
                    for i in 0..radios.Size().map_err(|_| ())? {
                        let radio = radios.GetAt(i).map_err(|_| ())?;
                        if radio.Kind().map_err(|_| ())? != kind { continue; }
                        seen = true;
                        let matches = radio.State().map_err(|_| ())? == want;
                        any_want |= matches;
                        all_want &= matches;
                    }
                    Ok(seen && if on { any_want } else { all_want })
                },
                || cancel.load(Ordering::Acquire),
                Duration::from_secs(2),
                std::thread::sleep,
            ))
        })();
        unsafe { RoUninitialize() };
        let _ = tx.send(res.unwrap_or(RadioOutcome::Failed));
    });
    let begun = std::time::Instant::now();
    while begun.elapsed() < Duration::from_secs(5) {
        if stop() {
            cancelled.store(true, Ordering::Release);
            return RadioOutcome::Failed;
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(outcome) => return outcome,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => return RadioOutcome::Failed,
        }
    }
    cancelled.store(true, Ordering::Release);
    RadioOutcome::Failed
}

#[cfg(windows)]
fn set_windows_volume(what: &str) -> Result<()> {
    use windows::Win32::{
        Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
        System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED},
    };
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let uninit = hr.is_ok();
    let res = (|| -> Result<()> {
        let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|_| FAILED)?;
        let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.map_err(|_| FAILED)?;
        let vol: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(|_| FAILED)?;
        loudness(what, &mut |to, muted| {
            // SetMute says "nothing to do" where it is so already.
            if let Some(n) = to { unsafe { vol.SetMasterVolumeLevelScalar(f32::from(n) / 100.0, std::ptr::null()) }.map_err(|_| FAILED)?; }
            if let Some(m) = muted { let _ = unsafe { vol.SetMute(m, std::ptr::null()) }; }
            let got = unsafe { vol.GetMasterVolumeLevelScalar() }.map_err(|_| FAILED)?;
            if !got.is_finite() { return Err(FAILED.into()); }
            Ok(((got * 100.).round() as u8, unsafe { vol.GetMute() }.map_err(|_| FAILED)?.as_bool()))
        })
    })();
    if uninit { unsafe { CoUninitialize() }; }
    res
}

/// Light or dark by the system's own call: System Events would need a permission of its own, and is slower.
#[cfg(target_os = "macos")]
fn set_macos_dark(on: bool) -> Result<()> {
    let lib = unsafe { libc::dlopen(c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight".as_ptr(), libc::RTLD_LAZY) };
    if lib.is_null() { return Err(FAILED.into()); }
    let (set, get) = unsafe { (libc::dlsym(lib, c"SLSSetAppearanceThemeLegacy".as_ptr()), libc::dlsym(lib, c"SLSGetAppearanceThemeLegacy".as_ptr())) };
    if set.is_null() || get.is_null() { return Err(FAILED.into()); }
    let set: unsafe extern "C" fn(bool) = unsafe { std::mem::transmute(set) };
    let get: unsafe extern "C" fn() -> bool = unsafe { std::mem::transmute(get) };
    unsafe { if get() != on { set(on); } }
    for _ in 0..20 {
        if unsafe { get() } == on { return Ok(()); }
        std::thread::sleep(Duration::from_millis(25));
    }
    Err(FAILED.into())
}

#[cfg(target_os = "macos")]
fn set_macos_brightness(n: u8) -> Result<()> {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" { fn CGMainDisplayID() -> u32; }
    type SetFn = unsafe extern "C" fn(u32, f32) -> i32;
    type GetFn = unsafe extern "C" fn(u32, *mut f32) -> i32;
    let lib = unsafe { libc::dlopen(c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices".as_ptr(), libc::RTLD_LAZY) };
    if lib.is_null() { return Err(FAILED.into()); }
    let res = (|| -> Result<()> {
        let set_sym = unsafe { libc::dlsym(lib, c"DisplayServicesSetBrightness".as_ptr()) };
        let get_sym = unsafe { libc::dlsym(lib, c"DisplayServicesGetBrightness".as_ptr()) };
        if set_sym.is_null() || get_sym.is_null() { return Err(FAILED.into()); }
        let set_fn: SetFn = unsafe { std::mem::transmute(set_sym) };
        let get_fn: GetFn = unsafe { std::mem::transmute(get_sym) };
        let id = unsafe { CGMainDisplayID() };
        if unsafe { set_fn(id, f32::from(n) / 100.0) } != 0 { return Err(FAILED.into()); }
        let mut got = -1.0f32;
        if unsafe { get_fn(id, &mut got) } != 0 { return Err(FAILED.into()); }
        if brightness_matches(got, n) { Ok(()) } else { Err(FAILED.into()) }
    })();
    unsafe { libc::dlclose(lib) };
    res
}

fn change(what: &str, os: &str, call: &mut Call) -> Result<()> {
    let (key,value) = what.split_once(' ').ok_or(FAILED)?;
    let on = match value { "on" => true, "off" => false, _ if matches!(key,"brightness"|"volume") => false, _ => return Err(FAILED.into()) };
    let percent = || parse_percent(key, value);
    let ok = match (os,key) {
        ("macos","dark") => {
            let state = on.to_string();
            call("/usr/bin/osascript",&["-e",&format!("tell application \"System Events\" to set dark mode of appearance preferences to {state}")])?;
            call("/usr/bin/osascript",&["-e","tell application \"System Events\" to get dark mode of appearance preferences"])? == state
        }
        ("macos","wifi") if on => {
            let tool = "/usr/sbin/networksetup";
            let ports = call(tool,&["-listallhardwareports"])?;
            let dev = ports.lines().zip(ports.lines().skip(1)).find_map(|(p,d)| {
                if p.trim() != "Hardware Port: Wi-Fi" { return None; }
                d.strip_prefix("Device: en").and_then(|n| n.parse::<u16>().ok()).map(|n| format!("en{n}"))
            }).ok_or(FAILED)?;
            call(tool,&["-setairportpower",&dev,"on"])?;
            call(tool,&["-getairportpower",&dev])?.ends_with(": On")
        }
        ("linux","dark" | "quiet") => {
            let (schema,k,v) = if key == "dark" { ("org.gnome.desktop.interface","color-scheme",if on { "'prefer-dark'" } else { "'default'" }) }
                else { ("org.gnome.desktop.notifications","show-banners",if on { "false" } else { "true" }) };
            call("/usr/bin/gsettings",&["set",schema,k,v])?;
            call("/usr/bin/gsettings",&["get",schema,k])? == v
        }
        ("linux","wifi") if on => {
            call("/usr/bin/nmcli",&["radio","wifi","on"])?;
            call("/usr/bin/nmcli",&["radio","wifi"])? == "enabled"
        }
        ("linux","bluetooth") if on => {
            call("/usr/bin/bluetoothctl",&["power","on"])?;
            call("/usr/bin/bluetoothctl",&["show"])?.lines().any(|l| l.trim() == "Powered: yes")
        }
        ("linux","volume") => {
            if !matches!(value, "mute" | "unmute") { parse_percent(key, value.split(' ').next_back().unwrap_or_default())?; }
            let new = linux_volume(true, None, None, call).is_ok();
            loudness(value, &mut |to, muted| linux_volume(new, to, muted, call)).is_ok()
        }
        ("linux","brightness") => {
            let n = percent()?;
            call("/usr/bin/brightnessctl",&["-c","backlight","set",&format!("{n}%")])?;
            call("/usr/bin/brightnessctl",&["-c","backlight","-m","info"])?.split(',').nth(3) == Some(format!("{n}%").as_str())
        }
        ("windows","dark") => {
            let (val, want) = if on { ("0", "0x0") } else { ("1", "0x1") };
            let tool = r"C:\Windows\System32\reg.exe";
            let reg = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
            call(tool, &["add", reg, "/v", "AppsUseLightTheme", "/t", "REG_DWORD", "/d", val, "/f"])?;
            call(tool, &["add", reg, "/v", "SystemUsesLightTheme", "/t", "REG_DWORD", "/d", val, "/f"])?;
            #[cfg(windows)]
            notify_theme_change();
            let apps = call(tool, &["query", reg, "/v", "AppsUseLightTheme"])?;
            let sys = call(tool, &["query", reg, "/v", "SystemUsesLightTheme"])?;
            apps.split_whitespace().last() == Some(want) && sys.split_whitespace().last() == Some(want)
        }
        ("windows","brightness") => {
            let n = percent()?;
            let tool = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
            let mut ps = |s: &str| call(tool,&["-NoProfile","-NonInteractive","-Command",s]);
            ps(&format!(r"$ErrorActionPreference='Stop'; Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightnessMethods -Filter 'Active=True' | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=[uint32]0;Brightness=[byte]{n}}} | Out-Null"))?;
            let got = ps("(Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness -Filter 'Active=True').CurrentBrightness")?;
            !got.is_empty() && got.lines().all(|l| l.trim() == n.to_string())
        }
        _ => false,
    };
    if ok { Ok(()) } else { Err(FAILED.into()) }
}

pub fn run(what: &str,stop: &dyn Fn() -> bool) -> Result<Ran> {
    if stop() { return Err(FAILED.into()); }
    if cfg!(target_os="linux") && (what.starts_with("dark ") || what.starts_with("quiet ")) &&
        !std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|s| s.split(':').any(|d| d.eq_ignore_ascii_case("gnome"))) {
        return Err(FAILED.into());
    }
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    if what == "screenshot screen" {
        return super::screenshot::take(stop).map(|said| Ran { out: said.into_bytes(), code: Some(0), ..Default::default() });
    }
    let done = Ran { out:format!("Confirmed {what}").into_bytes(),code:Some(0),..Default::default() };
    #[cfg(windows)]
    if let Some(v) = what.strip_prefix("volume ") {
        set_windows_volume(v)?;
        return Ok(done);
    }
    #[cfg(windows)]
    if matches!(what, "wifi on" | "bluetooth on") {
        let target = if what.starts_with("wifi") { RadioTarget::Wifi } else { RadioTarget::Bluetooth };
        let outcome = set_windows_radio(target, true, stop);
        return finish_windows_radio(target, true, outcome, |page| {
            Command::new(r"C:\Windows\explorer.exe").arg(page).spawn().map(|_| ()).map_err(|_| FAILED.into())
        });
    }
    #[cfg(target_os = "macos")]
    if what.starts_with("dark ") && set_macos_dark(what == "dark on").is_ok() { return Ok(done); }
    #[cfg(target_os = "macos")]
    if let Some(v) = what.strip_prefix("brightness ") {
        set_macos_brightness(parse_percent("brightness", v)?)?;
        return Ok(done);
    }
    change(what,std::env::consts::OS,&mut |tool,args| {
        if stop() { return Err(FAILED.into()); }
        let mut cmd = Command::new(tool);
        cmd.args(args).env("LC_ALL","C");
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd,0x08000000);
        let ran = command::run(&mut cmd,Duration::from_secs(5),8192,stop).map_err(|_| FAILED)?;
        if ran.code != Some(0) || ran.cut || ran.late { return Err(FAILED.into()); }
        Ok(String::from_utf8_lossy(&ran.out).trim().to_owned())
    })?;
    Ok(done)
}

#[test]
fn explicit_theme_words_use_the_system_setting() {
    for os in ["windows", "linux"] {
        assert_eq!(requested_for("Switch to light mode.", os).as_deref(), Some("dark off"));
        assert_eq!(requested_for("Turn light theme on", os).as_deref(), Some("dark off"));
        assert_eq!(requested_for("Set appearance to dark theme", os).as_deref(), Some("dark on"));
        assert_eq!(requested_for("Switch to light mode in the editor", os), None);
    }
}

#[test]
fn a_phone_does_the_everyday_things_by_itself() {
    for (said, want) in [
        ("Volume 30.", "volume 30"), ("make it a bit louder", "volume up 6"), ("quieter", "volume down 12"), ("turn it up", "volume up 12"), ("full volume", "volume 100"), ("volume to half", "volume 50"),
        ("turn the volume all the way down", "volume 0"), ("mute", "volume mute"), ("unmute", "volume unmute"), ("mute the volume", "volume mute"),
        ("take a screenshot", "screenshot screen"), ("Screenshot this.", "screenshot screen"), ("take a screenshot of my screen", "screenshot screen"), ("capture the screen", "screenshot screen"),
        ("lock the screen", "lock screen"), ("lock my phone", "lock screen"), ("turn off the screen", "lock screen"),
        ("restart my phone", "power menu"), ("switch off the phone", "power menu"), ("power off", "power menu"),
        ("brightness up", "brightness up"), ("dim the screen", "brightness down"), ("make the screen brighter", "brightness up"), ("brightness 40", "brightness 40"), ("brightness to 70%", "brightness 70"),
        ("set the brightness to 40 percent", "brightness 40"), ("full brightness", "brightness 100"), ("minimum brightness", "brightness 5"),
        ("turn on auto rotate", "rotate on"), ("auto-rotate off", "rotate off"), ("turn on rotation lock", "rotate off"),
        ("put my phone on silent", "ringer silent"), ("turn off silent mode", "ringer normal"), ("vibrate mode on", "ringer vibrate"),
        ("pause the music", "media pause"), ("stop the music", "media pause"), ("resume the music", "media play"), ("next song", "media next"), ("play the next song", "media next"),
        ("skip this song", "media next"), ("skip to the next track", "media next"), ("previous song", "media previous"), ("go back to the previous track", "media previous"),
        ("flashlight on", "torch on"), ("switch off the torch", "torch off"), ("please turn on do not disturb", "quiet on"), ("dark mode off", "dark off"), ("wifi off", "wifi off"), ("bluetooth on", "bluetooth on"),
    ] { assert_eq!(requested_for(said, "android").as_deref(), Some(want), "{said}"); }
    for said in ["mute ana", "mute this chat", "volume of a box 3x4x5", "take a screenshot and send it to ana", "take a screenshot of the first chart", "lock", "lock the door", "lock this note", "restart", "restart the game",
        "turn off the phone at 10", "turn off the lights", "brightness", "brightness 0", "brightness 300", "increase the brightness of this photo", "pause", "pause the video", "pause for a minute", "play", "play some music",
        "stop", "stop the timer", "next", "next page", "skip", "skip the ad", "play the 5th song", "previous email", "rotate this photo", "silence", "screenshot folder", "turn it down to 20"] {
        assert_eq!(requested_for(said, "android"), None, "{said}");
    }
}

#[test]
fn only_named_settings_and_verified_changes() {
    for words in ["turn off Wi-Fi","turn off bluetooth","turn on wifi and send","set brightness to 101%","turn on dark mode in a document"] {
        for os in ["macos","linux","windows"] { assert_eq!(requested_for(words, os), None); }
    }
    assert_eq!(requested_for("set brightness to 60%", "macos").as_deref(), Some("brightness 60"));
    assert_eq!(requested_for("set volume to 35%", "windows").as_deref(), Some("volume 35"));
    assert_eq!(requested_for("turn on dark mode", "windows").as_deref(), Some("dark on"));
    assert_eq!(requested_for("turn off dark mode", "windows").as_deref(), Some("dark off"));
    for said in ["turn dark mode off again", "turn dark mode back off", "switch off dark mode now"] { assert_eq!(requested_for(said, "macos").as_deref(), Some("dark off"), "{said}"); }
    assert_eq!(requested_for("turn on Wi-Fi", "windows").as_deref(), Some("wifi on"));
    assert_eq!(requested_for("turn on bluetooth", "windows").as_deref(), Some("bluetooth on"));
    assert_eq!(requested_for("set volume to 35%", "macos"), None);
    for os in ["macos", "windows", "linux", "android"] { assert_eq!(requested_for("turn on light mode", os).as_deref(), Some("dark off"), "{os}"); }
    for (words, expected) in [
        ("volume up", "volume up 12"), ("turn down the volume.", "volume down 12"),
        ("mute", "volume mute"), ("unmute the volume", "volume unmute"),
        ("set volume to 50%", "volume 50"), ("set brightness to 70%", "brightness 70"),
        ("turn on the flashlight", "torch on"), ("turn off torch", "torch off"),
        ("turn on do not disturb", "quiet on"), ("turn off dnd", "quiet off"),
        ("turn on dark mode", "dark on"), ("turn off dark mode", "dark off"),
        ("turn on Wi-Fi", "wifi on"), ("turn off wifi", "wifi off"),
        ("turn on bluetooth", "bluetooth on"), ("turn off bluetooth", "bluetooth off"),
    ] {
        assert_eq!(requested_for(words, "android").as_deref(), Some(expected), "{words}");
    }
    assert_eq!(requested_for("set brightness to 0%", "android"), None);
    assert_eq!(requested_for("turn on wifi and send", "android"), None);
    for (os,what,answer,expected_calls) in [
        ("linux","dark on","'prefer-dark'",2),("linux","wifi on","enabled",2),("linux","quiet on","false",2),
        ("linux","bluetooth on","Powered: yes",2),("linux","volume 40","Volume: 0.40",4),("linux","brightness 40","panel,backlight,4,40%,10",2),
        ("macos","dark on","true",2),("windows","brightness 40","40",2),
        ("windows","dark on","    AppsUseLightTheme    REG_DWORD    0x0",4),
        ("windows","dark off","    AppsUseLightTheme    REG_DWORD    0x1",4),
    ] {
        let mut count = 0;
        change(what,os,&mut |_,_| { count += 1; Ok(answer.into()) }).unwrap();
        assert_eq!(count,expected_calls,"{os} {what}");
        assert!(change(what,os,&mut |_,_| Ok("wrong".into())).is_err());
    }
    for (said, want) in [("volume up", "volume up 12"), ("louder", "volume up 12"), ("turn the volume down a bit", "volume down 6"), ("mute the sound", "volume mute"),
        ("unmute the computer", "volume unmute"), ("volume 30%", "volume 30"), ("turn the volume all the way up", "volume 100"), ("take a screenshot", "screenshot screen")] {
        for os in ["windows", "linux"] { assert_eq!(requested_for(said, os).as_deref(), Some(want), "{said} {os}"); }
    }
    assert_eq!(requested_for("Take a screenshot.", "macos").as_deref(), Some("screenshot screen"));
    for said in ["take a screenshot and send it to ana", "take a screenshot of the first chart", "turn up the heat", "mute this chat", "unmute"] {
        for os in ["macos", "windows", "linux"] { assert_eq!(requested_for(said, os), None, "{said} {os}"); }
    }
    let mut now = (40u8, true);
    let mut set = |what: &str| { let r = loudness(what, &mut |n, m| { now = (n.unwrap_or(now.0), m.unwrap_or(now.1)); Ok(now) }); (r.is_ok(), now) };
    assert_eq!(set("down 12"), (true, (28, true)));
    assert_eq!(set("up 12"), (true, (40, false)));
    assert_eq!(set("mute"), (true, (40, true)));
    assert_eq!(set("up 90"), (true, (100, false)));
    assert_eq!(set("down 100"), (true, (0, false)));
    assert!(!set("sideways 3").0 && !set("300").0);
    assert!(loudness("30", &mut |_, _| Ok((55, false))).is_err() && loudness("mute", &mut |_, _| Ok((55, false))).is_err());
    let mut seen = vec![];
    let old = linux_volume(false, Some(30), None, &mut |tool, args| { seen.push(format!("{tool} {}", args.join(" "))); Ok(if args[0] == "get-sink-mute" { "Mute: yes" } else { "Volume: front-left: 19661 /  30% / -31.37 dB" }.into()) });
    assert_eq!(old, Ok((30, true)));
    assert_eq!(seen[0], "/usr/bin/pactl set-sink-volume @DEFAULT_SINK@ 30%");
    assert_eq!(linux_volume(true, None, None, &mut |_, _| Ok("Volume: 0.55 [MUTED]".into())), Ok((55, true)));
    assert!(volume_matches(0.4, 40) && !volume_matches(0.5, 40) && !volume_matches(f32::NAN, 40));
    assert!(brightness_matches(0.61, 60) && !brightness_matches(0.5, 60));
    for key in ["wifi off","bluetooth off","volume 201","brightness 0"] {
        assert!(change(key,"linux",&mut |_,_| panic!()).is_err());
    }
    let mut opened = None;
    let ran = finish_windows_radio(RadioTarget::Wifi, true, RadioOutcome::Confirmed, |p| { opened = Some(p.to_owned()); Ok(()) }).unwrap();
    assert_eq!(ran.code, Some(0));
    assert_eq!(String::from_utf8(ran.out).unwrap(), "Confirmed wifi on");
    assert_eq!(opened, None);

    let ran = finish_windows_radio(RadioTarget::Wifi, true, RadioOutcome::Denied, |p| { opened = Some(p.to_owned()); Ok(()) }).unwrap();
    assert_eq!(ran.code, Some(1));
    assert_eq!(opened.as_deref(), Some("ms-settings:network-wifi"));
    assert_eq!(String::from_utf8(ran.out).unwrap(), "Opened Wi-Fi settings because Windows did not allow changing Wi-Fi.");

    opened = None;
    let ran = finish_windows_radio(RadioTarget::Bluetooth, true, RadioOutcome::Missing, |p| { opened = Some(p.to_owned()); Ok(()) }).unwrap();
    assert_eq!(ran.code, Some(1));
    assert_eq!(opened.as_deref(), Some("ms-settings:bluetooth"));
    assert_eq!(String::from_utf8(ran.out).unwrap(), "Opened Bluetooth settings because no Bluetooth radio was found.");

    assert!(finish_windows_radio(RadioTarget::Wifi, true, RadioOutcome::Failed, |_| panic!()).is_err());

    let mut checks = 0;
    let mut sleeps = 0;
    assert_eq!(confirm_windows_radio(|| { checks += 1; Ok(checks >= 3) }, || false, Duration::from_secs(2), |_| sleeps += 1), RadioOutcome::Confirmed);
    assert_eq!((checks, sleeps), (3, 2));
    assert_eq!(confirm_windows_radio(|| panic!("already stopped"), || true, Duration::from_secs(2), |_| panic!("should stop")), RadioOutcome::Failed);
    assert_eq!(confirm_windows_radio(|| Err(()), || false, Duration::from_secs(2), |_| panic!("should fail")), RadioOutcome::Failed);
}
