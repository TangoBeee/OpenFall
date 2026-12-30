use std::{process::Command, time::Duration};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Fact { Clipboard, Disk, Battery, Memory }
use Fact::*;

pub(crate) fn asked(text: &str) -> Option<Fact> {
    let lower = text.to_lowercase();
    if !["clipboard", "copy", "battery", "memory", "ram", "storage", "disk", "space", "heaviest"].iter().any(|w| lower.contains(w)) { return None; }
    let words = crate::agent::early::trim_fillers(&lower).replace(['’', '\''], "");
    Some(match words.as_str() {
        "what is in the clipboard" | "whats in the clipboard" | "what is on the clipboard" | "whats on the clipboard" | "what is in my clipboard" | "whats in my clipboard" | "what is on my clipboard" | "whats on my clipboard" | "show my clipboard" | "show me my clipboard" | "what did i copy" => Clipboard,
        "how much disk space is left" | "free disk space" | "how much disk space is free" | "how much free disk space do i have" | "how much disk space do i have left" | "how much storage is left" | "how much storage do i have" | "how much storage do i have left" | "how much space is left" | "how much space do i have left" | "how much free space do i have" => Disk,
        "how much battery do i have left" | "battery" | "battery level" | "battery percentage" | "whats my battery level" | "what is my battery level" | "how much battery is left" | "how much battery do i have" | "how much battery" | "battery status" | "whats the battery" | "what is the battery level" | "whats the battery level" => Battery,
        "which app uses the most memory" | "which app is using the most memory" | "what is using the most ram" | "heaviest app" => Memory,
        _ => return None,
    })
}

fn read(program: &str, args: &[&str], stop: &dyn Fn() -> bool) -> Option<String> {
    let r = super::command::run(Command::new(program).args(args), Duration::from_millis(1200), 2_000_000, stop).ok()?;
    if r.code != Some(0) || r.cut { return None; }
    String::from_utf8(r.out).ok()
}

fn format_answer(fact: Fact, raw: &str) -> Option<String> {
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(400).collect::<String>();
    match fact {
        Clipboard if raw.trim().is_empty() => Some("No clipboard text.".into()),
        Clipboard => Some(format!("Clipboard text: {}", clean(&raw.split_whitespace().take(400).collect::<Vec<_>>().join(" ")))),
        Battery => {
            let n = raw.split('%').next()?.split(|c: char| !c.is_ascii_digit()).filter(|w| !w.is_empty()).next_back()?.parse::<u8>().ok()?;
            (n <= 100).then(|| format!("Battery at {n}%."))
        }
        Disk => {
            let kb = raw.trim().parse::<u64>().ok().or_else(|| raw.lines().last()?.split_whitespace().nth(3)?.parse().ok())?;
            Some(format!("{:.1} GiB free.", kb as f64 / 1048576.))
        }
        Memory => {
            let (kb, name) = raw.lines().filter_map(|l| {
                let (n, name) = l.trim().split_once(char::is_whitespace)?;
                Some((n.parse::<u64>().ok()?, name.trim().rsplit('/').next()?))
            }).max_by_key(|p| p.0)?;
            Some(format!("Largest process is {} at {} MiB.", clean(name), kb / 1024))
        }
    }
}

#[cfg(windows)]
fn raw(fact: Fact, stop: &dyn Fn() -> bool) -> Option<String> {
    let script = match fact {
        Clipboard => "Get-Clipboard -Raw",
        Disk => "[long]((Get-PSDrive -Name $env:SystemDrive.TrimEnd(':')).Free / 1KB)",
        Battery => "(Get-CimInstance Win32_Battery | Select-Object -First 1).EstimatedChargeRemaining",
        Memory => "$p=Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 1; '{0} {1}' -f [long]($p.WorkingSet64 / 1KB),$p.ProcessName",
    };
    read("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", script], stop)
}

#[cfg(not(windows))]
fn raw(fact: Fact, stop: &dyn Fn() -> bool) -> Option<String> {
    match fact {
        Disk => read("/bin/df", &["-Pk", "/"], stop),
        Memory => read("/bin/ps", &["-A", "-o", "rss=", "-o", "comm="], stop),
        #[cfg(target_os = "macos")]
        Clipboard => read("/usr/bin/pbpaste", &[], stop),
        #[cfg(target_os = "macos")]
        Battery => read("/usr/bin/pmset", &["-g", "batt"], stop).filter(|s| s.contains('%')),
        #[cfg(not(target_os = "macos"))]
        Clipboard => read("wl-paste", &["--type", "text"], stop).or_else(|| read("xclip", &["-selection", "clipboard", "-o"], stop)),
        #[cfg(not(target_os = "macos"))]
        Battery => std::fs::read_dir("/sys/class/power_supply").ok()?.flatten().find_map(|e| {
            let dir = e.path();
            if std::fs::read_to_string(dir.join("type")).ok()?.trim() != "Battery" { return None; }
            std::fs::read_to_string(dir.join("capacity")).ok()
        }),
    }
}

pub(crate) fn answer(fact: Fact, stop: &dyn Fn() -> bool) -> Option<String> {
    format_answer(fact, &raw(fact, stop)?)
}

#[test]
fn native_facts_from_fixtures() {
    assert_eq!(format_answer(Disk, "disk 20 30 1048576 33% /").unwrap(), "1.0 GiB free.");
    assert_eq!(format_answer(Battery, "Battery-0 81%; charging").unwrap(), "Battery at 81%.");
    assert_eq!(format_answer(Memory, "2048 /tmp/Petal\n3072 Silver Finch").unwrap(), "Largest process is Silver Finch at 3 MiB.");
    assert_eq!(format_answer(Clipboard, "fern\n\u{1}tick").unwrap(), "Clipboard text: fern tick");
    assert_eq!(asked("send my clipboard"), None);
}
