use super::*;

impl Native {
    pub(super) fn keys(&mut self, chord: &str) -> Result<()> {
        self.front()?;
        self.press(chord)
    }
    /// The same, in a window that has to be in front already.
    pub(super) fn press(&mut self, chord: &str) -> Result<()> {
        let c = keys::parse(chord)?;
        let sym = symbol(&c.key)?;
        // X modifier masks: Shift 1, Control 4, Mod1 (Alt) 8, Mod4 (Super) 64.
        let mask = (c.mods.shift as u32) | (c.mods.ctrl as u32) << 2 | (c.mods.alt as u32) << 3 | (c.mods.cmd as u32) << 6;
        if wayland() {
            return self.remote(self.extents()?)?.keys(mask, sym);
        }
        self.keyboard_target()?;
        let dec = self.dec()?;
        let gen = |code: i32, s: &str, kind: u32| -> Result<()> { dec.call("GenerateKeyboardEvent", &(code, s, kind)).map_err(e) };
        if mask != 0 {
            gen(mask as i32, "", 5)?; // KEY_LOCKMODIFIERS
        }
        let sent = gen(sym, "", 3); // KEY_SYM press+release
        if mask != 0 {
            gen(mask as i32, "", 6)?; // KEY_UNLOCKMODIFIERS
        }
        sent
    }
}
