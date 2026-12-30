//! Eyes and hands for what moves by itself, on an X11 desktop. It has one keyboard and one pointer for
//! everybody: before each press it is made sure that the window is still in front, and as soon as the
//! person touches theirs, all is let go of. On Wayland nothing would tell when they do.
use super::{x11::Held, *};
use crate::engine::session::Hands;

const AWAY: &str = "The window is not in front any more";

pub(super) struct Quick {
    x: Held,
    /// The page in a browser, all that is inside the frame of the window elsewhere.
    part: Area,
    /// Password fields, never in a picture.
    hidden: Vec<Area>,
    /// Keys that are down because of us.
    down: Vec<u8>,
    /// A button that is down: Some(true) is the right one.
    button: Option<bool>,
    since: Instant,
    /// Has the person pressed something after this moment?
    pressed: Box<dyn Fn(Instant) -> bool + Send>,
    pointer: Shared,
    /// Where the person's pointer was, when we have used it.
    back: Option<(i16, i16)>,
    theirs: bool,
    checked: Option<Instant>,
}

impl Native {
    pub(super) fn quick(&mut self) -> Result<Quick> {
        if wayland() { return Err("Playing live needs an X11 session: on Wayland nothing tells Openfall when you take the keyboard or the mouse back.".into()); }
        let pressed = self.monitor.as_ref().and_then(|m| m.presses()).ok_or("This X server does not say when you take over (it has no XInput 2), so nothing is played live here.")?;
        self.confirm_identity()?;
        let front = |app: &str| format!("{app} did not come to the front. Click on it once, then ask again.");
        self.front().map_err(|_| front(&self.app))?;
        // Fields it cannot place are a reason to look at nothing, as with any other picture.
        if self.secure.rects(self.extents()?).is_err() { self.read()?; }
        let x = match Held::new(self.pid()?, &self.title, self.extents()?) {
            Some(x) => x,
            // Games write the score in their title.
            None => { self.read()?; Held::new(self.pid()?, &self.title, self.extents()?).ok_or("Cannot isolate this X11 window. Check XComposite and window bounds.")? }
        };
        let hidden = self.secure.rects(self.extents()?)?.to_vec();
        let begun = Instant::now();
        while !x.front() {
            if begun.elapsed() > Duration::from_millis(900) { return Err(front(&self.app)); }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.confirm_identity()?;
        let part = self.page.and_then(|p| cut(p, x.at)).or_else(|| cut(x.at, x.at)).ok_or("The window is not on screen")?;
        let mut q = Quick { x, part, hidden, down: vec![], button: None, since: Instant::now(), pressed: Box::new(pressed), pointer: Shared::default(), back: None, theirs: false, checked: None };
        // Better known now than after a while of playing blind.
        q.frame(64)?;
        Ok(q)
    }
}

/// The part of the window that a page covers, in whole pixels. None where that is next to nothing.
fn cut(page: Area, window: Area) -> Option<Area> {
    let [x, y] = [0, 1].map(|i| page[i].max(window[i]).round());
    let [w, h] = [0, 1].map(|i| (page[i] + page[i + 2]).min(window[i] + window[i + 2]).round());
    (w - x > 80. && h - y > 80.).then_some([x, y, w - x, h - y])
}
fn within(r: &Area, (x, y): (f64, f64)) -> bool { x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3] }

impl Quick {
    fn front(&self) -> Result<()> {
        if self.x.front() || (crate::engine::acting_lock::shared() && self.x.bring_front()) { Ok(()) } else { Err(AWAY.into()) }
    }
    /// Our own pointer is the person's: it goes back to where it was in the end.
    fn put(&mut self, p: (i16, i16)) -> Result<()> {
        if self.back.is_none() { self.back = self.x.pointer(); }
        // Between two of our own moves their hand shows as well.
        self.theirs |= self.astray();
        self.x.send(6, 0, p)?;
        // Where a window hangs out of the screen, it stops at the edge.
        let (x, y) = self.x.pointer().ok_or("The X server took no input")?;
        self.pointer.put((x.into(), y.into()));
        Ok(())
    }
    /// Have they moved the pointer away from where we put it?
    fn astray(&mut self) -> bool {
        if !self.pointer.placed() { return false; }
        if self.x.no_pointer() { self.pointer.lose(); return false; }
        self.x.pointer().is_some_and(|(x, y)| self.pointer.taken((x.into(), y.into())))
    }
    fn let_go(&mut self) -> Result<()> {
        self.button.take().map_or(Ok(()), |right| self.x.send(5, if right { 3 } else { 1 }, (0, 0)))
    }
}

impl Hands for Quick {
    fn place(&self) -> Area { self.part }
    fn frame(&mut self, most: usize) -> Result<Rgb> {
        let ([x, y, ..], [px, py, w, h]) = (self.x.at, self.part);
        let Some(data) = self.x.picture((px - x) as i16, (py - y) as i16, w as u16, h as u16) else {
            return Err(if self.x.place().is_some_and(|r| r != self.x.at) { "The window moved" } else { "The window cannot be seen" }.into());
        };
        let mut img = Rgb::from_bgra_part(w as usize, h as usize, &data, [0., 0., w, h], most).ok_or("The window cannot be seen")?;
        mask(&mut img, self.part, &self.hidden);
        Ok(img)
    }
    fn key(&mut self, key: &str, down: bool) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        let sym = match key {
            "shift" => 0xffe1, "ctrl" | "control" => 0xffe3, "alt" | "option" => 0xffe9,
            _ => symbol(&keys::parse(&key.to_lowercase())?.key)?,
        };
        let code = self.x.code(sym as u32).ok_or_else(|| format!("No key for {key:?}"))?;
        if down { self.front()?; }
        self.down.retain(|k| *k != code);
        if down { self.down.push(code); }
        self.x.send(if down { 2 } else { 3 }, code, (0, 0))
    }
    fn mouse(&mut self, what: Mouse, right: bool, at: Point) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        // Whatever else there is: a button that is down has to come up again.
        if what == Mouse::Up { return self.let_go(); }
        // Outside of its own window there is nothing for it.
        if !within(&self.x.at, at) { return Err("That point is outside the window".into()); }
        self.front()?;
        let p = (at.0.round() as i16, at.1.round() as i16);
        if what != Mouse::Down {
            crate::platform::check_pointer(what, || self.x.covered_by(p.0, p.1), || {})?;
            return self.put(p);
        }
        // A game that holds the pointer takes the button where it is. Moving it would turn the view.
        let ours = self.pointer.placed() || !self.x.no_pointer();
        if ours { self.put(p)?; }
        let Some((x, y)) = self.x.pointer().filter(|now| !ours || now.0.abs_diff(p.0) < 3 && now.1.abs_diff(p.1) < 3) else { return Err("The pointer does not get to that point".into()) };
        crate::platform::check_pointer(what, || self.x.covered_by(x, y), || self.x.raise_for_pointer())?;
        self.button = Some(right);
        self.x.send(4, if right { 3 } else { 1 }, (0, 0))
    }
    fn turn(&mut self, dx: i32, dy: i32) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        self.front()?;
        self.pointer.lose();
        self.x.send(6, 1, (dx.clamp(-9999, 9999) as i16, dy.clamp(-9999, 9999) as i16))
    }
    fn wheel(&mut self, lines: i32) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        self.front()?;
        // It goes to what is under the pointer.
        if self.x.pointer().is_some_and(|(x, y)| !within(&self.part, (x.into(), y.into()))) && !self.x.no_pointer() {
            let [x, y, w, h] = self.part;
            self.put(((x + w / 2.) as i16, (y + h / 2.) as i16))?;
        }
        let button = if lines > 0 { 5 } else { 4 };
        for _ in 0..lines.unsigned_abs().min(30) { self.x.send(4, button, (0, 0)).and_then(|_| self.x.send(5, button, (0, 0)))?; }
        Ok(())
    }
    fn free(&mut self) -> Result<()> {
        if crate::ui::show::stopped() { return Err("Stopped".into()); }
        if self.checked.is_some_and(|c| c.elapsed() < Duration::from_millis(60)) { return Ok(()); }
        self.checked = Some(Instant::now());
        if self.theirs || (self.pressed)(self.since) || self.astray() {
            self.theirs = true;
            return Err("You took over, so I let go of the controls".into());
        }
        match self.x.place() {
            None => Err("The window is gone".into()),
            Some(_) if !self.x.front() => Err(AWAY.into()),
            Some(r) if r != self.x.at => Err("The window moved".into()),
            Some(_) => Ok(()),
        }
    }
}
impl Drop for Quick {
    /// A key that stays down goes on in the next app, and it is the person's keyboard.
    fn drop(&mut self) {
        let _ = self.let_go();
        for code in std::mem::take(&mut self.down) { let _ = self.x.send(3, code, (0, 0)); }
        // After taking over they have it in their hand already.
        if let Some(p) = self.back.take().filter(|_| !self.theirs) { let _ = self.x.send(6, 0, p); }
        // An answer means that all of it has arrived.
        let _ = self.x.pointer();
    }
}
