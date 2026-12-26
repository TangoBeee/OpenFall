//! Getting an app ready to read: web accessibility on, a minimized window back.
use super::*;

impl Native {
    /// Ask a browser or Electron app to expose its pages. Remembered for restore.
    pub(super) fn enable_web(&mut self) {
        let Some(app) = self.app.as_ref() else { return };
        let Ok((started, exe)) = proc_info(self.pid) else { return };
        if self.flipped.contains(&self.pid) {
            return;
        }
        if web::enable(app, self.pid, started, &exe) {
            self.flipped.push(self.pid);
            self.web_wait = Some(Instant::now());
        }
    }
    /// Put back the apps this session switched on.
    pub(super) fn release_web(&mut self) {
        for pid in self.flipped.drain(..) {
            web::restore(pid);
        }
        self.web_wait = None;
    }

    /// An app whose only windows are minimized shows nothing: bring one back.
    pub(super) fn unminimize(&self) -> bool {
        let Some(app) = self.app.as_ref() else { return false };
        let Some(list) = app.get("AXWindows").and_then(|v| v.downcast_into::<CFArray>()) else { return false };
        let windows: Vec<Element> = list.iter().filter_map(|v| Element::from(unsafe { CFType::wrap_under_get_rule(*v) })).collect();
        if windows.is_empty() || !windows.iter().all(|w| truth(&w.get("AXMinimized"))) {
            return false;
        }
        windows[0].set("AXMinimized", &CFBoolean::false_value().as_CFType()) == 0
    }
}
impl Drop for Native {
    fn drop(&mut self) {
        self.release_web();
    }
}
