use super::*;

impl Native {
    pub(super) fn remote(&mut self, rect: [f64; 4]) -> Result<&portal::Remote> {
        if self.remote.is_none() {
            let remote = portal::Remote::start()?;
            // The chooser authorizes a window but does not give us an AT-SPI
            // id. Reject known ambiguity before applying this window's masks.
            let bus = self.bus()?;
            let target = self.win.as_ref().ok_or("Attach first")?;
            for (app, _) in apps(bus)? {
                for id in children(&proxy(bus, &app, ACCESS)?) {
                    if id != *target && bounds(bus, &id, Place::Screen).is_some_and(|r| remote.matches(r)) {
                        return Err("Another window has the same size. Resize the attached window and try again.".into());
                    }
                }
            }
            self.confirm_identity()?;
            self.remote = Some(remote);
        }
        let win = self.win.as_ref().ok_or("Attach first")?;
        if !self.remote.as_ref().is_some_and(|s| s.matches(rect)) || self.extents()? != rect
            || state(&proxy(self.bus()?, win, ACCESS)?) & ACTIVE == 0
        {
            self.remote = None;
            return Err("Select the attached window in the Wayland portal and keep it active".into());
        }
        if crate::ui::show::stopped() {
            return Err("Stopped".into());
        }
        self.remote.as_ref().ok_or_else(|| "Wayland session ended".into())
    }
    /// Bring the window to the front, where keys go. Only an X11 desktop lets one app ask for that.
    pub(super) fn front(&self) -> Result<()> {
        if wayland() || self.keyboard_target().is_ok() { return Ok(()); }
        x11::raise(self.pid()?, &self.title);
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(20));
            if self.keyboard_target().is_ok() { return Ok(()); }
        }
        self.keyboard_target()
    }
    /// A browser moves the focus a moment after it has said yes. Keys before that go elsewhere.
    pub(super) fn wait_for_focus(&self, id: &Id) -> Result<()> {
        for _ in 0..40 {
            if state(&proxy(self.bus()?, id, ACCESS)?) & FOCUSED != 0 { return Ok(()); }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err("The app would not take focus".into())
    }
    pub(super) fn keyboard_target(&self) -> Result<()> {
        self.confirm_identity()?;
        let win = self.win.as_ref().ok_or("Attach first")?;
        if state(&proxy(self.bus()?, win, ACCESS)?) & ACTIVE == 0 {
            return Err("Focus the attached window before typing".into());
        }
        Ok(())
    }

    pub(super) fn type_text(&mut self, text: &str) -> Result<()> {
        if wayland() {
            let rect = self.extents()?;
            let (all, mut breaks) = (text.matches('\n').count(), 0);
            for (key, gap) in crate::platform::rhythm::beats(text) {
                for ch in key.chars() {
                breaks += usize::from(ch == '\n');
                let shift = ch == '\n' && self.soft && !(breaks == all && text.ends_with('\n'));
                let sym = match ch {
                    '\n' => 0xff0d,
                    '\t' => 0xff09,
                    c if c.is_control() => return Err("Unsupported control character".into()),
                    c if c as u32 <= 255 => c as i32,
                    c => 0x01000000 | c as i32,
                };
                self.keyboard_target()?;
                self.remote(rect)?.keys(u32::from(shift), sym)?;
                }
                std::thread::sleep(gap);
            }
            return Ok(());
        }
        self.front()?;
        let all = text.matches('\n').count();
        for (n, line) in text.split('\n').enumerate() {
            if n > 0 {
                self.press(if self.soft && !(n == all && line.is_empty()) { "shift+enter" } else { "enter" })?;
            }
            if !line.is_empty() {
                for (key, gap) in crate::platform::rhythm::beats(line) {
                    if crate::ui::show::stopped() { return Err("Stopped".into()); }
                    self.keyboard_target()?;
                    self.dec()?.call::<_, _, ()>("GenerateKeyboardEvent", &(0i32, key.as_str(), 4u32)).map_err(e)?; // KEY_STRING
                    std::thread::sleep(gap);
                }
            }
        }
        Ok(())
    }
}
