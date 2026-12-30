#![cfg_attr(target_os = "macos", allow(dead_code))]
//! Automatic tasks and spoken timers: scheduler, event signals, file arrival settling, and OS probes.
use crate::agent::later::Task;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
use crate::agent::later::TOO_LATE;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub secs: i64,
    pub nanos: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub id: u64,
    pub file_id: u64,
    pub stamp: Option<Stamp>,
    pub at: i64,
}

/// Filter directory filenames: ignore hidden files, partial downloads, and their twins.
pub fn complete_files(names: &[String], suffix: &str) -> Vec<String> {
    const PARTIAL: &[&str] = &["part", "crdownload", "download", "tmp"];
    let ext_of = |name: &str| -> String {
        name.rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default()
    };
    let twins: HashSet<String> = names
        .iter()
        .filter_map(|name| {
            let (stem, ext) = name.rsplit_once('.')?;
            if PARTIAL.contains(&ext.to_ascii_lowercase().as_str()) {
                Some(stem.trim_matches('.').to_ascii_lowercase())
            } else {
                None
            }
        })
        .collect();
    let suffix = suffix.to_ascii_lowercase();
    names
        .iter()
        .filter(|name| {
            let ext = ext_of(name);
            !name.starts_with('.')
                && !PARTIAL.contains(&ext.as_str())
                && !twins.contains(&name.to_ascii_lowercase())
                && (suffix.is_empty() || ext == suffix)
        })
        .cloned()
        .collect()
}

/// Tracks arriving files until their size and mtime remain unchanged for 2 seconds.
#[derive(Default)]
pub struct Arrivals {
    pub seen: HashSet<u64>,
    pub settling: HashMap<u64, (Stamp, f64)>,
}

impl Arrivals {
    pub fn new(initial: HashSet<u64>) -> Self {
        Self { seen: initial, settling: HashMap::new() }
    }

    pub fn scan(&mut self, files: &HashMap<u64, Stamp>, now_secs: f64) -> Vec<u64> {
        let mut ready = Vec::new();
        self.seen.retain(|id| files.contains_key(id));
        self.settling.retain(|id, _| files.contains_key(id));
        for (&id, stamp) in files {
            if self.seen.contains(&id) {
                continue;
            }
            if let Some((last, since)) = self.settling.get(&id) {
                if last == stamp {
                    if now_secs - *since >= 2.0 {
                        self.seen.insert(id);
                        self.settling.remove(&id);
                        ready.push(id);
                    }
                    continue;
                }
            }
            self.settling.insert(id, (stamp.clone(), now_secs));
        }
        ready
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowWatchAction {
    Match,
    Retry,
    Cancel(String),
}

/// Pure decision: which window watches to start and which to stop, capped at `limit`.
pub fn window_watch_sync(
    rows: &[Task],
    running: &HashSet<u64>,
    pending_hits: &HashSet<u64>,
    limit: usize,
) -> (Vec<u64>, Vec<u64>) {
    let wanted: Vec<u64> = rows
        .iter()
        .filter(|t| !t.paused && t.event.as_ref().is_some_and(|e| e.is_window()))
        .map(|t| t.id)
        .take(limit)
        .collect();
    let wanted_set: HashSet<u64> = wanted.iter().copied().collect();
    let mut stop: Vec<u64> = running.iter().copied().filter(|id| !wanted_set.contains(id)).collect();
    stop.sort_unstable();
    let start: Vec<u64> = wanted
        .into_iter()
        .filter(|id| !running.contains(id) && !pending_hits.contains(id))
        .collect();
    (start, stop)
}

/// Pure decision: what one line (or unexpected exit) from `openfall later watch` leads to.
pub fn window_watch_outcome(line: Option<&str>, retries: u8) -> WindowWatchAction {
    let text = line.unwrap_or("").trim();
    if text == "matched" {
        return WindowWatchAction::Match;
    }
    if text == "closed" {
        return WindowWatchAction::Cancel("That window was closed, so I stopped watching it.".into());
    }
    if text == "expired" {
        return WindowWatchAction::Cancel("I stopped watching that window after 8 hours.".into());
    }
    if let Some(rest) = text.strip_prefix("refused") {
        let why = rest.trim();
        let msg = if why.is_empty() {
            "I can’t watch that window, so I stopped.".into()
        } else {
            why.to_owned()
        };
        return WindowWatchAction::Cancel(msg);
    }
    if retries < 1 {
        WindowWatchAction::Retry
    } else {
        WindowWatchAction::Cancel("The window watch stopped unexpectedly, so I cancelled it.".into())
    }
}

pub use crate::agent::later::{BeginAction, begin_action};

#[derive(Clone, Debug, Default)]
pub struct SystemSnapshot {
    pub apps: HashSet<String>,
    pub on_power: Option<bool>,
    pub online: Option<bool>,
    pub displays: usize,
}

/// Abstraction over OS state so event subscriptions can be tested on made-up systems.
pub trait SystemProbe {
    fn snapshot(&self, need_apps: bool, need_power: bool, need_net: bool, need_displays: bool) -> SystemSnapshot;
    fn scan_folder(&self, name: &str, suffix: &str) -> Option<HashMap<u64, Stamp>>;
    /// How full the battery is, in percent.
    fn battery(&self) -> Option<u8> { None }
}

#[derive(Default)]
pub struct Signals {
    rows: Vec<Task>,
    pub pending: Vec<Hit>,
    disarmed: HashSet<u64>,
    pub suppress_until: f64,
    prev_apps: Option<HashSet<String>>,
    prev_power: Option<bool>,
    prev_battery: Option<u8>,
    prev_online: Option<bool>,
    prev_displays: Option<usize>,
    folders: HashMap<u64, (String, String, Arrivals)>,
}

impl Signals {
    pub fn sync(&mut self, all: &[Task], probe: &dyn SystemProbe) {
        let next: Vec<Task> = all
            .iter()
            .filter(|t| t.event.is_some() && !t.paused)
            .cloned()
            .collect();
        let next_ids: HashSet<u64> = next.iter().map(|t| t.id).collect();
        self.pending.retain(|h| next_ids.contains(&h.id));
        self.disarmed.retain(|id| next_ids.contains(id));
        self.folders.retain(|id, _| next_ids.contains(id));

        let same = self.rows.len() == next.len()
            && self.rows.iter().zip(next.iter()).all(|(a, b)| a.id == b.id);
        if same {
            return;
        }
        self.rows = next;

        let has_kind = |kinds: &[&str]| {
            self.rows
                .iter()
                .any(|r| r.event.as_ref().is_some_and(|e| kinds.contains(&e.kind.as_str())))
        };
        let need_apps = has_kind(&["open", "quit"]);
        let need_power = has_kind(&["power", "battery"]);
        let need_net = has_kind(&["online", "offline"]);
        let need_displays = has_kind(&["display", "undisplay"]);
        let snap = probe.snapshot(need_apps, need_power, need_net, need_displays);
        if need_apps && self.prev_apps.is_none() { self.prev_apps = Some(snap.apps); }
        if !need_apps { self.prev_apps = None; }
        if need_power && self.prev_power.is_none() { self.prev_power = snap.on_power; }
        if !need_power { self.prev_power = None; }
        if need_net && self.prev_online.is_none() { self.prev_online = snap.online; }
        if !need_net { self.prev_online = None; }
        if need_displays && self.prev_displays.is_none() { self.prev_displays = Some(snap.displays); }
        if !need_displays { self.prev_displays = None; }

        for row in &self.rows {
            if let Some(ev) = &row.event {
                if ev.kind == "file" && !self.folders.contains_key(&row.id) {
                    let initial = probe
                        .scan_folder(&ev.name, &ev.suffix)
                        .map(|m| m.into_keys().collect())
                        .unwrap_or_default();
                    self.folders.insert(row.id, (ev.name.clone(), ev.suffix.clone(), Arrivals::new(initial)));
                }
            }
        }
    }

    fn enqueue(&mut self, hit: Hit) {
        if self.disarmed.contains(&hit.id)
            || self.pending.len() >= 10
            || self.pending.iter().any(|h| h.id == hit.id && h.file_id == hit.file_id)
        {
            return;
        }
        self.pending.push(hit);
    }

    fn emit(&mut self, kind: &str, name: &str, now_unix: i64) {
        let mut to_add = Vec::new();
        for row in &self.rows {
            let Some(ev) = &row.event else { continue };
            if !ev.name.eq_ignore_ascii_case(name) {
                continue;
            }
            if ev.kind == kind {
                to_add.push(Hit { id: row.id, file_id: 0, stamp: None, at: now_unix });
            } else if (kind == "open" && ev.kind == "quit") || (kind == "quit" && ev.kind == "open") {
                self.disarmed.remove(&row.id);
            }
        }
        for hit in to_add {
            self.enqueue(hit);
        }
    }

    pub fn poll(&mut self, probe: &dyn SystemProbe, now_unix: i64, now_mono: f64, busy_automatic: bool) {
        self.pending.retain(|h| now_unix >= h.at && now_unix - h.at <= 30);
        if self.rows.is_empty() || busy_automatic || now_mono < self.suppress_until {
            return;
        }
        let need_apps = self.prev_apps.is_some();
        let need_power = self.rows.iter().any(|r| r.event.as_ref().is_some_and(|e| matches!(e.kind.as_str(), "power" | "battery")));
        let need_net = self.rows.iter().any(|r| r.event.as_ref().is_some_and(|e| matches!(e.kind.as_str(), "online" | "offline")));
        let need_displays = self.prev_displays.is_some();

        if need_apps || need_power || need_net || need_displays {
            let snap = probe.snapshot(need_apps, need_power, need_net, need_displays);
            if let Some(prev) = self.prev_apps.replace(snap.apps.clone()) {
                for app in snap.apps.difference(&prev) {
                    self.emit("open", app, now_unix);
                }
                for app in prev.difference(&snap.apps) {
                    self.emit("quit", app, now_unix);
                }
            }
            if let Some(now_p) = snap.on_power {
                if let Some(was_p) = self.prev_power.replace(now_p) {
                    if was_p != now_p {
                        self.emit(if now_p { "power" } else { "battery" }, "", now_unix);
                    }
                }
            }
            if let Some(now_n) = snap.online {
                if let Some(was_n) = self.prev_online.replace(now_n) {
                    if was_n != now_n {
                        self.emit(if now_n { "online" } else { "offline" }, "", now_unix);
                    }
                }
            }
            if let Some(was_d) = self.prev_displays.replace(snap.displays) {
                if was_d != snap.displays {
                    self.emit(if snap.displays > was_d { "display" } else { "undisplay" }, "", now_unix);
                }
            }
        }

        if self.rows.iter().any(|r| r.event.as_ref().is_some_and(|e| e.kind == "battery_low")) {
            if let Some(now) = probe.battery() {
                let was = self.prev_battery.replace(now).unwrap_or(now);
                // Only on the way down, once: 19 after 20, not 18 after 19.
                let low: Vec<u64> = self.rows.iter().filter(|r| r.event.as_ref().is_some_and(|e| e.kind == "battery_low"
                    && e.name.parse::<u8>().is_ok_and(|limit| was >= limit && now < limit))).map(|r| r.id).collect();
                for id in low { self.enqueue(Hit { id, file_id: 0, stamp: None, at: now_unix }); }
            }
        } else { self.prev_battery = None; }

        let mut file_hits = Vec::new();
        for (&id, (name, suffix, arrivals)) in &mut self.folders {
            let Some(files) = probe.scan_folder(name, suffix) else { continue };
            for fid in arrivals.scan(&files, now_mono) {
                file_hits.push(Hit { id, file_id: fid, stamp: files.get(&fid).cloned(), at: now_unix });
            }
        }
        for hit in file_hits {
            self.enqueue(hit);
        }
    }

    pub fn pop_valid(&mut self, probe: &dyn SystemProbe) -> Option<Hit> {
        while !self.pending.is_empty() {
            let hit = self.pending.remove(0);
            if hit.file_id == 0 {
                return Some(hit);
            }
            if let Some((name, suffix, _)) = self.folders.get(&hit.id) {
                if probe.scan_folder(name, suffix).and_then(|m| m.get(&hit.file_id).cloned()) == hit.stamp {
                    return Some(hit);
                }
            }
        }
        None
    }

    pub fn mark_fired(&mut self, row: &Task, now_mono: f64) {
        self.suppress_until = now_mono + 3.0;
        if row.event.as_ref().is_some_and(|e| matches!(e.kind.as_str(), "open" | "quit")) {
            self.disarmed.insert(row.id);
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub struct NativeProbe;

#[cfg(not(target_os = "macos"))]
impl NativeProbe {
    fn home_dir() -> Option<std::path::PathBuf> {
        #[cfg(unix)]
        { std::env::var_os("HOME").map(std::path::PathBuf::from) }
        #[cfg(windows)]
        { std::env::var_os("USERPROFILE").map(std::path::PathBuf::from) }
    }

    #[cfg(target_os = "linux")]
    fn linux_apps() -> HashSet<String> {
        let mut out = HashSet::new();
        let Ok(entries) = std::fs::read_dir("/proc") else { return out };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) { continue; }
            if let Ok(comm) = std::fs::read_to_string(entry.path().join("comm")) {
                let app = comm.trim();
                if !app.is_empty() { out.insert(app.to_owned()); }
            }
        }
        out
    }

    #[cfg(target_os = "linux")]
    fn linux_power() -> Option<bool> {
        let entries = std::fs::read_dir("/sys/class/power_supply").ok()?;
        let mut saw_battery = false;
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(kind) = std::fs::read_to_string(p.join("type")) {
                let k = kind.trim();
                if k.eq_ignore_ascii_case("mains") {
                    if let Ok(online) = std::fs::read_to_string(p.join("online")) {
                        return Some(online.trim() == "1");
                    }
                } else if k.eq_ignore_ascii_case("battery") {
                    saw_battery = true;
                    if let Ok(status) = std::fs::read_to_string(p.join("status")) {
                        if status.trim().eq_ignore_ascii_case("discharging") {
                            return Some(false);
                        }
                    }
                }
            }
        }
        saw_battery.then_some(true)
    }

    #[cfg(target_os = "linux")]
    fn level() -> Option<u8> {
        std::fs::read_dir("/sys/class/power_supply").ok()?.flatten().find_map(|e| {
            let dir = e.path();
            // A mouse or headphones have one too, of their own.
            if std::fs::read_to_string(dir.join("type")).ok()?.trim() != "Battery"
                || std::fs::read_to_string(dir.join("scope")).is_ok_and(|s| s.trim() == "Device") { return None; }
            std::fs::read_to_string(dir.join("capacity")).ok()?.trim().parse().ok()
        })
    }

    #[cfg(target_os = "linux")]
    fn linux_online() -> Option<bool> {
        let entries = std::fs::read_dir("/sys/class/net").ok()?;
        let mut saw_any = false;
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name == "lo" { continue; }
            saw_any = true;
            if let Ok(state) = std::fs::read_to_string(entry.path().join("operstate")) {
                if state.trim().eq_ignore_ascii_case("up") {
                    return Some(true);
                }
            }
        }
        saw_any.then_some(false)
    }

    #[cfg(windows)]
    fn windows_apps() -> HashSet<String> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
        };
        let mut out = HashSet::new();
        let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else { return out };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
            loop {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                let stem = name.strip_suffix(".exe").or_else(|| name.strip_suffix(".EXE")).unwrap_or(&name);
                if !stem.is_empty() { out.insert(stem.to_owned()); }
                if unsafe { Process32NextW(snap, &mut entry) }.is_err() { break; }
            }
        }
        let _ = unsafe { CloseHandle(snap) };
        out
    }

    #[cfg(windows)]
    fn windows_power() -> Option<bool> {
        match Self::windows_battery()?.0 {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    #[cfg(windows)]
    fn level() -> Option<u8> { Self::windows_battery().map(|b| b.1).filter(|n| *n <= 100) }

    /// Whether it is plugged in, and how full the battery is.
    #[cfg(windows)]
    fn windows_battery() -> Option<(u8, u8)> {
        #[repr(C)]
        #[derive(Default)]
        struct SystemPowerStatus {
            ac_line_status: u8,
            battery_flag: u8,
            battery_life_percent: u8,
            system_status_flag: u8,
            battery_life_time: u32,
            battery_full_life_time: u32,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
        }
        let mut status = SystemPowerStatus::default();
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 { return None; }
        Some((status.ac_line_status, status.battery_life_percent))
    }

    #[cfg(windows)]
    fn windows_online() -> Option<bool> {
        #[link(name = "iphlpapi")]
        extern "system" {
            fn GetBestInterface(dest_addr: u32, best_if_index: *mut u32) -> u32;
        }
        let mut idx = 0u32;
        Some(unsafe { GetBestInterface(0x0101_0101, &mut idx) } == 0)
    }
}

#[cfg(not(target_os = "macos"))]
impl SystemProbe for NativeProbe {
    #[cfg(any(windows, target_os = "linux"))]
    fn battery(&self) -> Option<u8> { Self::level() }
    fn snapshot(&self, need_apps: bool, need_power: bool, need_net: bool, need_displays: bool) -> SystemSnapshot {
        #[cfg(target_os = "linux")]
        let (apps, on_power, online) = (
            if need_apps { Self::linux_apps() } else { HashSet::new() },
            if need_power { Self::linux_power() } else { None },
            if need_net { Self::linux_online() } else { None },
        );
        #[cfg(windows)]
        let (apps, on_power, online) = (
            if need_apps { Self::windows_apps() } else { HashSet::new() },
            if need_power { Self::windows_power() } else { None },
            if need_net { Self::windows_online() } else { None },
        );
        let displays = if need_displays { crate::platform::displays().len() } else { 0 };
        SystemSnapshot { apps, on_power, online, displays }
    }

    fn scan_folder(&self, name: &str, suffix: &str) -> Option<HashMap<u64, Stamp>> {
        if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', ':']) {
            return None;
        }
        let dir = Self::home_dir()?.join(name);
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&dir).ok()?.flatten() {
            if let Some(s) = entry.file_name().to_str() {
                names.push(s.to_owned());
            }
        }
        let mut out = HashMap::new();
        for file_name in complete_files(&names, suffix) {
            let path = dir.join(&file_name);
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if !meta.file_type().is_file() { continue; }
            let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).unwrap_or_default();
            let file_id = crate::agent::later::file_arrival_id(&file_name, &meta);
            out.insert(file_id, Stamp { size: meta.len(), secs: mtime.as_secs() as i64, nanos: mtime.subsec_nanos() });
        }
        Some(out)
    }
}

/// How long the bar may sleep before polling scheduled/automatic tasks again.
/// None when nothing can come. Otherwise a few seconds at most: another process may add a nearer task.
pub fn next_poll_wait(
    automatic: bool,
    tasks: &[Task],
    has_window_activity: bool,
    has_pending_signals: bool,
    now_unix: i64,
) -> Option<std::time::Duration> {
    if has_pending_signals {
        return Some(std::time::Duration::from_millis(200));
    }
    if has_window_activity {
        return Some(std::time::Duration::from_secs(1));
    }
    let has_event = automatic && tasks.iter().any(|t| !t.paused && t.event.is_some());
    if has_event {
        return Some(std::time::Duration::from_secs(1));
    }
    if tasks.is_empty() && !automatic { return None; }
    let next = tasks.iter().filter(|t| !t.paused && t.event.is_none()).map(|t| t.at - now_unix).min();
    Some(std::time::Duration::from_secs(next.map_or(5, |s| s.clamp(1, 5)) as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::later::{Event, Later, Place, Starts};
    use std::cell::RefCell;

    struct FakeProbe {
        snap: RefCell<SystemSnapshot>,
        folders: RefCell<HashMap<String, HashMap<u64, Stamp>>>,
    }

    impl FakeProbe {
        fn new() -> Self {
            Self { snap: RefCell::new(SystemSnapshot::default()), folders: RefCell::new(HashMap::new()) }
        }
    }

    impl SystemProbe for FakeProbe {
        fn snapshot(&self, _: bool, _: bool, _: bool, _: bool) -> SystemSnapshot {
            self.snap.borrow().clone()
        }
        fn scan_folder(&self, name: &str, _suffix: &str) -> Option<HashMap<u64, Stamp>> {
            self.folders.borrow().get(name).cloned()
        }
    }

    fn event_task(id: u64, kind: &str, name: &str, suffix: &str, text: &str) -> Task {
        let mut t: Task = serde_json::from_value(serde_json::json!({ "id": id, "at": 0, "text": text })).unwrap();
        t.event = Some(Event { kind: kind.into(), name: name.into(), suffix: suffix.into(), words: format!("{kind} {name}") });
        t
    }

    #[test]
    fn complete_files_skips_hidden_partial_and_twins() {
        let names = vec![
            ".hidden.pdf".into(),
            "report.pdf.crdownload".into(),
            "report.pdf".into(),
            "invoice.pdf".into(),
            "notes.txt".into(),
        ];
        assert_eq!(complete_files(&names, "pdf"), vec!["invoice.pdf"]);
        assert_eq!(complete_files(&names, ""), vec!["invoice.pdf", "notes.txt"]);
    }

    #[test]
    fn signals_detect_apps_power_network_and_file_arrivals_on_fake_system() {
        let probe = FakeProbe::new();
        probe.snap.borrow_mut().apps = HashSet::from(["Editor".into()]);
        probe.snap.borrow_mut().on_power = Some(false);
        probe.snap.borrow_mut().online = Some(false);
        probe.folders.borrow_mut().insert("Downloads".into(), HashMap::new());

        let rows = vec![
            event_task(1, "open", "Calculator", "", "say hi"),
            event_task(2, "quit", "Editor", "", "back up"),
            event_task(3, "power", "", "", "run sync"),
            event_task(4, "online", "", "", "check mail"),
            event_task(5, "file", "Downloads", "pdf", "summarize it"),
        ];

        let mut signals = Signals::default();
        signals.sync(&rows, &probe);
        // Baseline poll should not fire anything.
        signals.poll(&probe, 1000, 10.0, false);
        assert!(signals.pending.is_empty());

        // Trigger app open, app quit, power connect, network online, and a settling file arrival.
        probe.snap.borrow_mut().apps = HashSet::from(["Calculator".into()]);
        probe.snap.borrow_mut().on_power = Some(true);
        probe.snap.borrow_mut().online = Some(true);
        let stamp = Stamp { size: 42, secs: 1000, nanos: 0 };
        probe.folders.borrow_mut().get_mut("Downloads").unwrap().insert(99, stamp.clone());

        signals.poll(&probe, 1001, 11.0, false);
        // File is still settling (< 2s), other 4 events fired.
        let ids: HashSet<u64> = signals.pending.iter().map(|h| h.id).collect();
        assert_eq!(ids, HashSet::from([1, 2, 3, 4]));

        // After 2s with unchanged stamp, the file arrival fires.
        signals.poll(&probe, 1003, 13.5, false);
        assert!(signals.pending.iter().any(|h| h.id == 5 && h.file_id == 99 && h.stamp == Some(stamp.clone())));

        // Popping validates the file stamp.
        let mut popped = Vec::new();
        while let Some(hit) = signals.pop_valid(&probe) {
            popped.push(hit.id);
        }
        assert_eq!(popped.len(), 5);
    }

    #[test]
    fn spoken_timers_work_without_automatic_tasks_enabled() {
        let now = chrono::Local::now();
        let plan = crate::agent::later::plan("remind me in 5 minutes to stretch", now).unwrap();
        assert!(Starts::Off.allows(true, &plan));
        assert!(!Starts::Off.allows(false, &plan));

        let tmp = std::env::temp_dir().join(format!("openfall-timer-test-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let mut later = Later::at(tmp.clone());
        later.requested(plan, None, now, true).unwrap();
        assert_eq!(later.all().iter().filter(|t| t.timer()).count(), 1);
        let due = later.take_timer(now + chrono::Duration::minutes(6)).unwrap();
        assert!(due.remind);
        assert_eq!(begin_action(&due, "in 5 minutes", 60, false, true, None), BeginAction::Remind("⏰ stretch".into()));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn late_task_asks_instead_of_running_silently() {
        let mut task: Task = serde_json::from_value(serde_json::json!({ "id": 7, "at": 100, "text": "send weekly report" })).unwrap();
        assert!(matches!(begin_action(&task, "9:00", TOO_LATE + 10, false, true, None), BeginAction::AskLate { .. }));
        task.place = Some(Place { app: "Browser".into(), window: "Mail".into(), url: None });
        assert!(matches!(begin_action(&task, "9:00", TOO_LATE + 10, false, true, None), BeginAction::Refuse(_)));
    }

    #[test]
    fn window_watch_sync_and_outcome_decisions() {
        let win = |id: u64, paused: bool| -> Task {
            serde_json::from_value(serde_json::json!({
                "id": id, "at": 0, "text": "done", "paused": paused,
                "event": { "kind": "window", "name": "", "suffix": "", "words": "this window changes" }
            })).unwrap()
        };
        let other: Task = serde_json::from_value(serde_json::json!({
            "id": 99, "at": 0, "text": "open Notes",
            "event": { "kind": "open", "name": "Quill", "suffix": "", "words": "Quill opens" }
        })).unwrap();
        let rows = vec![win(1, false), win(2, true), win(3, false), win(4, false), win(5, false), other];
        // At most 3 active non-paused window watches; running #2 (paused) and #8 (gone) must stop; #4 is pending hit so not restarted.
        let running = HashSet::from([1, 2, 8]);
        let pending = HashSet::from([4]);
        let (start, stop) = window_watch_sync(&rows, &running, &pending, 3);
        assert_eq!(start, vec![3]);
        assert_eq!(stop, vec![2, 8]);

        assert_eq!(window_watch_outcome(Some("matched"), 0), WindowWatchAction::Match);
        assert_eq!(
            window_watch_outcome(Some("closed"), 0),
            WindowWatchAction::Cancel("That window was closed, so I stopped watching it.".into())
        );
        assert!(matches!(window_watch_outcome(Some("expired"), 0), WindowWatchAction::Cancel(m) if m.contains("8 hours")));
        assert_eq!(
            window_watch_outcome(Some("refused Private windows are never watched."), 0),
            WindowWatchAction::Cancel("Private windows are never watched.".into())
        );
        assert_eq!(window_watch_outcome(None, 0), WindowWatchAction::Retry);
        assert!(matches!(window_watch_outcome(None, 1), WindowWatchAction::Cancel(_)));
    }

    #[test]
    fn next_poll_wait_avoids_idle_1s_wakeups() {
        let now = 1_000_000;
        let secs = |n| Some(std::time::Duration::from_secs(n));
        let at = |seconds: i64| -> Task { serde_json::from_value(serde_json::json!({"id": 1, "at": now + seconds, "text": "remind"})).unwrap() };
        assert_eq!(next_poll_wait(false, &[], false, false, now), None);
        assert_eq!(next_poll_wait(true, &[], false, false, now), secs(5));
        assert_eq!(next_poll_wait(false, &[at(3600)], false, false, now), secs(5));
        assert_eq!(next_poll_wait(false, &[at(3600), at(2)], false, false, now), secs(2));
        assert_eq!(next_poll_wait(false, &[at(-9)], false, false, now), secs(1));
        // Active event watch polls every 1s when automatic is on.
        let ev: Task = serde_json::from_value(serde_json::json!({
            "id": 4, "at": 0, "text": "open Notes",
            "event": { "kind": "open", "name": "Quill", "suffix": "", "words": "Quill opens" }
        })).unwrap();
        assert_eq!(next_poll_wait(true, &[ev], false, false, now), Some(std::time::Duration::from_secs(1)));
        // Pending signal wakes promptly.
        assert_eq!(next_poll_wait(true, &[], false, true, now), Some(std::time::Duration::from_millis(200)));
    }
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn parse_linux_locked(info: &str) -> bool {
    info.lines().any(|l| l == "LockedHint=yes" || l == "Active=no")
}

#[test]
fn linux_lock_state_is_parsed() {
    assert!(parse_linux_locked("Active=yes\nLockedHint=yes\n"));
    assert!(parse_linux_locked("Active=no\nLockedHint=no\n"));
    assert!(!parse_linux_locked("Active=yes\nLockedHint=no\n"));
    assert!(!parse_linux_locked(""));
}
