//! A notification only wakes a read. The read decides what happened.
use super::*;
use std::sync::mpsc::{sync_channel, Receiver, TrySendError};
use core_foundation::runloop::{CFRunLoopAddSource, CFRunLoopGetCurrent, CFRunLoopRunInMode, kCFRunLoopDefaultMode};

pub(super) struct Changes {
    pid: i32,
    wake: Receiver<()>,
    stop: std::sync::mpsc::SyncSender<()>,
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
        Self { pid, wake, stop }
    }
}
impl Drop for Changes {
    fn drop(&mut self) { let _ = self.stop.try_send(()); }
}

impl Native {
    pub(super) fn wait_for_change(&mut self, d: Duration, gate: &dyn Gate) -> Result<()> {
        let end = Instant::now() + d;
        if self.pid <= 0 || !self.in_front() { return gate.sleep(end.saturating_duration_since(Instant::now())); }
        if self.changes.as_ref().is_none_or(|c| c.pid != self.pid) { self.changes = Some(Changes::start(self.pid)); }
        let wake = &self.changes.as_ref().unwrap().wake;
        loop {
            gate.check()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() { return Ok(()); }
            match wake.recv_timeout(left.min(Duration::from_millis(20))) {
                Ok(()) => return gate.check(),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return gate.sleep(left),
                Err(_) => (),
            }
        }
    }
}
