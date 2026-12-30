//! Eyes and hands for what moves by itself. Windows has one keyboard and one pointer for everybody:
//! before each press it is made sure that the window is still in front, and as soon as the person
//! touches theirs, all is let go of.
use super::{capture::{black, pixels}, *};
use crate::engine::session::Hands;

#[repr(C)]
struct CursorInfo {
    size: u32,
    flags: u32,
    cursor: isize,
    at: Pt,
}
#[link(name = "user32")]
extern "system" {
    fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn ClientToScreen(hwnd: isize, p: *mut Pt) -> i32;
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetCursorInfo(info: *mut CursorInfo) -> i32;
    fn GetKeyboardLayout(thread: u32) -> isize;
    fn VkKeyScanExW(c: u16, layout: isize) -> i16;
    fn MapVirtualKeyExW(code: u32, how: u32, layout: isize) -> u32;
}

const AWAY: &str = "The window is not in front any more";
/// What we let go of may be called down for so long after.
const AFTER: Duration = Duration::from_millis(150);

pub(super) struct Quick {
    hwnd: isize,
    pid: u32,
    win: Area,
    /// The page in a browser, all that is inside the frame of the window elsewhere.
    part: Area,
    /// Password fields, never in a picture.
    hidden: Vec<Area>,
    /// The app's own keyboard: which key makes which letter.
    layout: isize,
    /// Keys that are down because of us, with their other number and flag.
    down: Vec<(u16, u16, u32)>,
    /// A button that is down: Some(true) is the right one.
    button: Option<bool>,
    /// Keys and buttons that we let go of, and when.
    up: Vec<(u16, Instant)>,
    /// What was down when we began.
    before: Vec<u16>,
    pointer: Shared,
    /// Where the person's pointer was, when we have used it.
    back: Option<Pt>,
    theirs: bool,
    escaped: Option<Instant>,
    checked: Option<Instant>,
    data: Vec<u8>,
}

impl Native {
    pub(super) fn quick(&mut self) -> Result<Quick> {
        let _px = PhysicalPixels::new();
        self.confirm_identity()?;
        if unsafe { GetForegroundWindow() } != self.hwnd {
            unsafe {
                if IsIconic(self.hwnd) != 0 { ShowWindowAsync(self.hwnd, 9); } // SW_RESTORE
                SetForegroundWindow(self.hwnd);
            }
            let begun = Instant::now();
            while unsafe { GetForegroundWindow() } != self.hwnd {
                if begun.elapsed() > Duration::from_millis(1500) { return Err(format!("{} did not come to the front. Click on it once, then ask again.", self.name)); }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        let win = self.geometry().ok_or("The window closed. Observe again.")?;
        // Fields it cannot place are a reason to look at nothing, as with any other picture.
        if self.secure.rects(win).is_err() { self.read()?; }
        let hidden = self.secure.rects(win)?.to_vec();
        self.confirm_identity()?;
        let part = self.page.filter(|p| p[2] > 80. && p[3] > 80.).or_else(|| inside(self.hwnd)).unwrap_or(win);
        let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(self.hwnd, std::ptr::null_mut())) };
        let mut q = Quick { hwnd: self.hwnd, pid: self.pid, win, part, hidden, layout, down: vec![], button: None, up: vec![], before: held(),
            pointer: Shared::default(), back: None, theirs: false, escaped: None, checked: None, data: vec![] };
        // Better known now than after a while of playing blind.
        let begun = Instant::now();
        loop {
            q.look()?;
            if !black(&q.data) { return Ok(q); }
            if begun.elapsed() > Duration::from_millis(700) { return Err("Windows gives no picture of this window, only black. A game that fills the screen by itself has to be set to run in a window.".into()); }
            std::thread::sleep(Duration::from_millis(60));
        }
    }
}

/// What is inside the frame of a window, below its title.
fn inside(hwnd: isize) -> Option<Area> {
    let (mut r, mut at) = (Rect::default(), Pt::default());
    (unsafe { GetClientRect(hwnd, &mut r) != 0 && ClientToScreen(hwnd, &mut at) != 0 } && r.right > 80 && r.bottom > 80)
        .then(|| [at.x as f64, at.y as f64, r.right as f64, r.bottom as f64])
}
/// The keys and mouse buttons that are down, or were since the last look. Without those that are no
/// keys: 0xE7 stands for text that a program writes.
fn held() -> Vec<u16> { (1..=0xFEu16).filter(|k| !matches!(k, 3 | 7 | 0xE7) && unsafe { GetAsyncKeyState(*k as i32) } != 0).collect() }
/// Where the pointer is. None while an app hides it, as games do that turn the view with it.
fn pointer_seen() -> Option<Pt> {
    let mut info = CursorInfo { size: std::mem::size_of::<CursorInfo>() as u32, flags: 0, cursor: 0, at: Pt::default() };
    (unsafe { GetCursorInfo(&mut info) } != 0 && info.flags == 1).then_some(info.at)
}
fn within(r: &Area, p: Pt) -> bool {
    let (x, y) = (p.x as f64, p.y as f64);
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

impl Quick {
    fn front(&self) -> Result<()> {
        if unsafe { GetForegroundWindow() } == self.hwnd { return Ok(()); }
        if crate::engine::acting_lock::shared() {
            unsafe { SetForegroundWindow(self.hwnd) };
            for _ in 0..6 {
                std::thread::sleep(Duration::from_millis(10));
                if unsafe { GetForegroundWindow() } == self.hwnd { return Ok(()); }
            }
        }
        Err(AWAY.into())
    }
    fn look(&mut self) -> Result<()> {
        let now = frame_of(self.hwnd).filter(|_| owner(self.hwnd) == self.pid).ok_or("The window is gone")?;
        if now[2..] != self.win[2..] { return Err("The window moved".into()); }
        if !pixels(self.hwnd, (now[2] as i32, now[3] as i32), &mut self.data)? { return Err("The window cannot be seen".into()); }
        Ok(())
    }
    /// The numbers of a key: for apps, for games, and the flag of those that old keyboards lack.
    fn code(&self, key: &str) -> Result<(u16, u16, u32)> {
        let (vk, new) = match named_key(key) {
            Some(k) => k,
            None => match keys::parse(key)?.key {
                Key::Named(n) => named_key(n).ok_or_else(|| format!("No key for {n}"))?,
                Key::Char(c) => match unsafe { VkKeyScanExW(c.to_ascii_lowercase() as u16, self.layout) } {
                    // A keyboard of another script still has these keys, by the same numbers.
                    -1 if c.is_ascii_alphanumeric() => (c.to_ascii_uppercase() as u16, false),
                    -1 => return Err(format!("No key for {c:?}")),
                    // Above it stands what else has to be down for this character.
                    k => (k as u16 & 0xFF, false),
                },
            },
        };
        Ok((vk, unsafe { MapVirtualKeyExW(vk as u32, 0, self.layout) } as u16, new as u32))
    }
    /// Our own pointer is the person's: it goes back to where it was in the end.
    fn put(&mut self, p: Pt) -> Result<()> {
        let mut now = Pt::default();
        if unsafe { GetCursorPos(&mut now) } != 0 { self.back.get_or_insert(now); }
        // Between two of our own moves their hand shows as well.
        self.theirs |= self.astray();
        if unsafe { SetCursorPos(p.x, p.y) == 0 || GetCursorPos(&mut now) == 0 } { return Err("Windows does not let the pointer move".into()); }
        // Where a window hangs out of the screen, it stops at the edge.
        self.pointer.put((now.x as f64, now.y as f64));
        Ok(())
    }
    fn let_go(&mut self) -> Result<()> {
        let Some(right) = self.button.take() else { return Ok(()) };
        self.up.push((if right { 2 } else { 1 }, Instant::now()));
        mouse(if right { 16 } else { 4 })
    }
    /// Have they moved the pointer away from where we put it?
    fn astray(&mut self) -> bool {
        match pointer_seen() {
            Some(p) => self.pointer.taken((p.x as f64, p.y as f64)),
            None => { self.pointer.lose(); false }
        }
    }
    /// Is one of the keys or buttons that are down the person's, or have they moved the mouse?
    fn taken(&mut self) -> bool {
        let mut ours: Vec<u16> = self.down.iter().map(|k| k.0).chain(self.up.iter().map(|k| k.0)).collect();
        ours.extend(self.button.map(|right| if right { 2 } else { 1 }));
        // What came up is ours for one look at least, however long that took to come.
        self.up.retain(|(_, at)| at.elapsed() < AFTER);
        theirs(&held(), &ours, &mut self.before) || self.astray()
    }
}

impl Hands for Quick {
    fn place(&self) -> Area { self.part }
    fn frame(&mut self, most: usize) -> Result<Rgb> {
        let _px = PhysicalPixels::new();
        self.look()?;
        let [x, y, w, h] = self.win;
        let part = [self.part[0] - x, self.part[1] - y, self.part[2], self.part[3]];
        let mut img = Rgb::from_bgra_part(w as usize, h as usize, &self.data, part, most).ok_or("The window cannot be seen")?;
        mask(&mut img, self.part, &self.hidden);
        Ok(img)
    }
    fn key(&mut self, key: &str, down: bool) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        let code = self.code(key)?;
        if !down {
            self.down.retain(|k| k.0 != code.0);
            self.up.push((code.0, Instant::now()));
            return one_key(code.0, code.1, code.2 | 2); // KEYEVENTF_KEYUP
        }
        self.front()?;
        if code.0 == 0x1B {
            // The person's own way to stop everything, and Windows does not say whose key it was.
            if self.escaped.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) { return Err("escape twice within a second would stop Openfall: wait(1) between them".into()); }
            self.escaped = Some(Instant::now());
        }
        one_key(code.0, code.1, code.2)?;
        if !self.down.contains(&code) { self.down.push(code); }
        Ok(())
    }
    fn letter(&mut self, c: char) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        self.front()?;
        input::letters(c.encode_utf8(&mut [0; 4]))
    }
    fn mouse(&mut self, what: Mouse, right: bool, at: Point) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        // Whatever else there is: a button that is down has to come up again.
        if what == Mouse::Up { return self.let_go(); }
        let _px = PhysicalPixels::new();
        let p = Pt { x: at.0.round() as i32, y: at.1.round() as i32 };
        // Outside of its own window there is nothing for it.
        if !within(&self.win, p) { return Err("That point is outside the window".into()); }
        self.front()?;
        if what != Mouse::Down {
            crate::platform::check_pointer(what, || covered_by(self.hwnd, self.pid, p), || {})?;
            return self.put(p);
        }
        // A game that holds the pointer takes the button where it is. Moving it would turn the view.
        let ours = self.pointer.placed() || pointer_seen().is_some();
        if ours { self.put(p)?; }
        let mut now = Pt::default();
        if unsafe { GetCursorPos(&mut now) } == 0 || ours && (now.x.abs_diff(p.x) > 2 || now.y.abs_diff(p.y) > 2) { return Err("The pointer does not get to that point".into()); }
        crate::platform::check_pointer(what, || covered_by(self.hwnd, self.pid, now), || raise_for_pointer(self.hwnd, self.pid))?;
        mouse(if right { 8 } else { 2 })?;
        self.button = Some(right);
        Ok(())
    }
    fn turn(&mut self, dx: i32, dy: i32) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        self.front()?;
        self.pointer.lose();
        mouse_by(1, (dx, dy), 0)
    }
    fn wheel(&mut self, lines: i32) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(true)?;
        let _px = PhysicalPixels::new();
        self.front()?;
        // It goes to what is under the pointer.
        if pointer_seen().is_some_and(|now| !within(&self.part, now)) {
            let [x, y, w, h] = self.part;
            self.put(Pt { x: (x + w / 2.) as i32, y: (y + h / 2.) as i32 })?;
        }
        mouse_by(0x800, (0, 0), -120 * lines.clamp(-30, 30))
    }
    fn free(&mut self) -> Result<()> {
        if crate::ui::show::stopped() { return Err("Stopped".into()); }
        if self.checked.is_some_and(|c| c.elapsed() < Duration::from_millis(60)) { return Ok(()); }
        self.checked = Some(Instant::now());
        let _px = PhysicalPixels::new();
        if self.theirs || self.taken() {
            self.theirs = true;
            return Err("You took over, so I let go of the controls".into());
        }
        match frame_of(self.hwnd).filter(|_| owner(self.hwnd) == self.pid && unsafe { IsWindowVisible(self.hwnd) } != 0) {
            None => Err("The window is gone".into()),
            Some(_) if self.front().is_err() => Err(AWAY.into()),
            Some(r) if r != self.win => Err("The window moved".into()),
            Some(_) => Ok(()),
        }
    }
}
impl Drop for Quick {
    /// A key that stays down goes on in the next app, and it is the person's keyboard.
    fn drop(&mut self) {
        let _ = self.let_go();
        for (vk, scan, flags) in std::mem::take(&mut self.down) { let _ = one_key(vk, scan, flags | 2); }
        // After taking over they have it in their hand already.
        if let Some(p) = self.back.take().filter(|_| !self.theirs) {
            let _px = PhysicalPixels::new();
            unsafe { SetCursorPos(p.x, p.y) };
        }
    }
}
