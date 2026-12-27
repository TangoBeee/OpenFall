//! Chromium, Electron and Firefox hide page content from accessibility until an assistive
//! tool asks (AXManualAccessibility). Openfall asks, records the pid in a small
//! ledger, and turns it back off when the session ends. A crashed run is cleaned
//! up by the next start.
use super::{rules::*, *};
use std::path::PathBuf;

fn ledger_path() -> Option<PathBuf> {
    #[cfg(test)]
    return Some(std::env::temp_dir().join(format!("test-ledger-{}.json", std::process::id())));
    #[cfg(not(test))]
    Some(crate::providers::config_dir()?.join("web-ledger.json"))
}
fn load() -> Vec<Entry> {
    ledger_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse_ledger(&t)).unwrap_or_default()
}
fn save(entries: &[Entry]) {
    let Some(path) = ledger_path() else { return };
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    if entries.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else if std::fs::write(&tmp, render_ledger(entries)).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}
fn alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 || *libc::__error() == libc::EPERM }
}
/// Current Chrome ignores AXManualAccessibility (attribute unsupported) and builds the
/// page tree only for AXEnhancedUserInterface, the flag screen readers set. Both are set
/// and both are restored. Chrome may report an error for the second and still apply it.
const FLAGS: [&str; 2] = ["AXManualAccessibility", "AXEnhancedUserInterface"];
fn set(pid: i32, on: bool) -> bool {
    let value = if on { CFBoolean::true_value() } else { CFBoolean::false_value() };
    Element::app(pid).is_some_and(|app| {
        let mut ok = false;
        for f in FLAGS {
            ok |= app.set(f, &value.as_CFType()) == 0;
        }
        ok || FLAGS.iter().any(|f| truth(&app.get(f)) == on)
    })
}

/// Who answers for the flag: the command bar when it started this engine. Each request is a new
/// engine, and an app that is asked anew takes up to two seconds to describe its page.
fn owner() -> i32 {
    std::env::var("OPENFALL_BAR_PID").ok().and_then(|p| p.parse().ok()).filter(|p| *p > 1 && alive(*p)).unwrap_or(std::process::id() as i32)
}

/// Firefox, and everything built on Chromium: both were measured to take clicks, drags and
/// scrolling addressed to their window, in front and in the background. Firefox tells its pages
/// what the real button does, though: a drag of ours reaches them as a pointer that passes by.
pub(super) fn own_mouse(pid: i32) -> bool {
    proc_info(pid).is_ok_and(|(_, exe)| wants_web(&exe, is_electron))
}

/// Firefox and all that is built like it. It asks the system whether the real button is down, so a
/// line drawn with ours is no line to its pages.
pub(super) fn gecko(pid: i32) -> bool {
    proc_info(pid).is_ok_and(|(_, exe)| exe.parent().is_some_and(|dir| dir.join("XUL").exists()))
}

/// Turn the flag on for a browser or Electron app that has it off.
/// True when this call flipped it (and recorded it).
pub(super) fn enable(app: &Element, pid: i32, started: u64, exe: &std::path::Path) -> bool {
    if !wants_web(exe, is_electron) { return false; }
    let Ok(_lock) = crate::engine::acting_lock::transaction("web-ledger.lock") else { return false };
    if FLAGS.iter().any(|f| truth(&app.get(f))) {
        return false;
    }
    // Chromium waits two seconds after the flag, but describes its page at once to a tool that
    // asks what the program is. The flag adds the last details, and is all that older ones know.
    let _ = app.string("AXRole");
    let on = CFBoolean::true_value().as_CFType();
    let manual = app.set(FLAGS[0], &on) == 0;
    let _ = app.set(FLAGS[1], &on);
    if !manual && !truth(&app.get(FLAGS[1])) {
        return false;
    }
    let mut all = load();
    all.retain(|e| e.pid != pid);
    all.push(Entry { pid, started, owner: owner() });
    save(&all);
    true
}

/// Put back what this process flipped.
pub(super) fn restore(pid: i32) {
    let Ok(_lock) = crate::engine::acting_lock::transaction("web-ledger.lock") else { return };
    let me = std::process::id() as i32;
    // The bar's: it stays on for the next request, until the bar has been idle or quits.
    if load().iter().any(|e| e.pid == pid && e.owner != me) { return; }
    set(pid, false);
    let mut all = load();
    all.retain(|e| !(e.pid == pid && e.owner == me));
    save(&all);
}

/// Put back everything the bar with this pid answers for.
pub(crate) fn release_for(owner: i32) {
    let Ok(_lock) = crate::engine::acting_lock::transaction("web-ledger.lock") else { return };
    let (mine, keep): (Vec<_>, Vec<_>) = load().into_iter().partition(|e| e.owner == owner);
    for e in &mine {
        if proc_info(e.pid).is_ok_and(|(started, _)| started == e.started) { set(e.pid, false); }
    }
    if !mine.is_empty() { save(&keep); }
}

/// At startup: undo flags left by an Openfall that is gone. Another running
/// Openfall keeps its own.
pub(super) fn restore_stale() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Ok(_lock) = crate::engine::acting_lock::transaction("web-ledger.lock") else { return };
        let (stale, keep) = split_stale(load(), alive);
        if stale.is_empty() {
            return;
        }
        for e in &stale {
            if proc_info(e.pid).is_ok_and(|(started, _)| started == e.started) {
                set(e.pid, false);
            }
        }
        save(&keep);
    });
}

#[test]
fn concurrent_ledger_updates() {
    let jobs: Vec<_> = (1..=8).map(|pid| thread::spawn(move || {
        let _lock = crate::engine::acting_lock::transaction("web-ledger.lock").unwrap();
        let mut all = load();
        thread::sleep(Duration::from_millis(2));
        all.push(Entry { pid, started: 3, owner: 9 });
        save(&all);
    })).collect();
    for job in jobs { job.join().unwrap(); }
    let mut ids: Vec<_> = load().into_iter().map(|entry| entry.pid).collect();
    save(&[]);
    ids.sort();
    assert_eq!(ids, (1..=8).collect::<Vec<_>>());
}
