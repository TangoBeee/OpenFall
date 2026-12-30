//! A notification only wakes a read. The read decides what happened.
use super::*;
use std::sync::mpsc::{sync_channel, Receiver, TrySendError};
use core_foundation::runloop::{CFRunLoopAddSource, CFRunLoopGetCurrent, CFRunLoopRunInMode, kCFRunLoopDefaultMode};

/// Minimum gap between consecutive notification wakes so noisy apps cannot spin callers.
const PACE: Duration = Duration::from_millis(15);

pub(super) struct Changes {
    pid: i32,
    wake: Receiver<()>,
    stop: std::sync::mpsc::SyncSender<()>,
    last_wake: Option<Instant>,
}

extern "C" fn changed(_: AXObserverRef, _: AXUIElementRef, _: core_foundation::string::CFStringRef, _: *mut c_void) {}

impl Changes {
    fn start(pid: i32) -> Self {
        let (send, wake) = sync_channel(1);
        let (stop, quit) = sync_channel(1);
        // Registration can block on the app. Create, use and release every AX object here.
        let _ = thread::Builder::new().name("window changes".into()).spawn(move || unsafe {
            let Some(app) = Element::app(pid) else { return };
            AXUIElementSetMessagingTimeout(app.raw(), 0.2);
            let mut raw = ptr::null_mut();
            if AXObserverCreate(pid, changed, &mut raw) != 0 { return; }
            let _observer = CFType::wrap_under_create_rule(raw.cast());
            let mut attached = false;
            for name in [
                "AXValueChanged", "AXFocusedUIElementChanged", "AXFocusedWindowChanged",
                "AXMainWindowChanged", "AXLayoutChanged", "AXCreated", "AXUIElementDestroyed",
                "AXWindowCreated", "AXSelectedChildrenChanged", "AXSelectedRowsChanged",
                "AXTitleChanged", "AXMenuOpened", "AXMenuClosed", "AXSheetCreated",
                "AXLoadComplete", "AXLayoutComplete",
            ] {
                if quit.try_recv().is_ok() { return; }
                let err = AXObserverAddNotification(raw, app.raw(), CFString::new(name).as_concrete_TypeRef(), ptr::null_mut());
                if err == kAXErrorCannotComplete { break; }
                attached |= err == 0;
            }
            if !attached { return; }
            CFRunLoopAddSource(CFRunLoopGetCurrent(), AXObserverGetRunLoopSource(raw), kCFRunLoopDefaultMode);
            while quit.try_recv().is_err() {
                match CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.25, 1) {
                    4 => if let Err(TrySendError::Disconnected(_)) = send.try_send(()) { break; },
                    3 => (),
                    _ => break,
                }
            }
        });
        Self { pid, wake, stop, last_wake: None }
    }
}
impl Drop for Changes {
    fn drop(&mut self) { let _ = self.stop.try_send(()); }
}

fn recv_paced(wake: &Receiver<()>, last_wake: &mut Option<Instant>, d: Duration, gate: &dyn Gate) -> Result<()> {
    let end = Instant::now() + d;
    if let Some(gap) = last_wake.and_then(|t| PACE.checked_sub(t.elapsed())) {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() { return gate.check(); }
        gate.sleep(gap.min(left))?;
        if Instant::now() >= end { return gate.check(); }
        if wake.try_recv().is_ok() {
            *last_wake = Some(Instant::now());
            return gate.check();
        }
    }
    loop {
        gate.check()?;
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() { return Ok(()); }
        match wake.recv_timeout(left.min(Duration::from_millis(20))) {
            Ok(()) => { *last_wake = Some(Instant::now()); return gate.check(); }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return gate.sleep(left),
            Err(_) => (),
        }
    }
}

impl Native {
    pub(super) fn wait_for_change(&mut self, d: Duration, gate: &dyn Gate) -> Result<()> {
        if self.pid <= 0 || !self.in_front() { return gate.sleep(d); }
        if self.changes.as_ref().is_none_or(|c| c.pid != self.pid) { self.changes = Some(Changes::start(self.pid)); }
        let changes = self.changes.as_mut().unwrap();
        recv_paced(&changes.wake, &mut changes.last_wake, d, gate)
    }
}

#[test]
fn rapid_notifications_are_paced_without_missing_the_first() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    struct CountSleep(AtomicUsize);
    impl Gate for CountSleep {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { unreachable!() }
        fn sleep(&self, _: Duration) -> Result<()> { self.0.fetch_add(1, Relaxed); Ok(()) }
    }
    let (tx, rx) = sync_channel(1);
    let mut last = None;
    let gate = CountSleep(AtomicUsize::new(0));
    tx.try_send(()).unwrap();
    recv_paced(&rx, &mut last, Duration::from_millis(100), &gate).unwrap();
    assert_eq!(gate.0.load(Relaxed), 0, "first notification wakes at once");
    assert!(last.is_some());
    tx.try_send(()).unwrap();
    recv_paced(&rx, &mut last, Duration::from_millis(100), &gate).unwrap();
    assert_eq!(gate.0.load(Relaxed), 1, "consecutive notification is paced");
}
