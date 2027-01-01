//! The hands with what they hold: which keys are down and until when, where the mouse is, and what
//! it may not touch.
use crate::{engine::session::{Hands, Result}, platform::Mouse, ui::show::Pointer};
use std::{collections::{BTreeMap, VecDeque}, time::{Duration, Instant}};

/// A short press, long enough for a game that looks at its keys twenty times a second.
const TAP: f64 = 0.06;
/// Until a turn of the mouse is seen in a picture: the game has to draw it first.
const LAG: Duration = Duration::from_millis(45);
/// Pages react to the pointer arriving before they react to a click.
const HOVER: Duration = Duration::from_millis(30);

/// From letter to letter: quick, and no page loses one.
const LETTER: Duration = Duration::from_millis(24);

pub struct Body {
    pub hands: Box<dyn Hands>,
    pub place: [f64; 4],
    /// Of the pictures: places are given in their pixels.
    pub size: (f64, f64),
    held: Vec<(String, Option<Instant>)>,
    button: Option<(bool, Option<Instant>)>,
    pub at: (f64, f64),
    /// Controls that need the person's yes, or lead away: global rectangles.
    pub fences: Vec<[f64; 4]>,
    browser: bool,
    /// Something here takes an answer, and it goes to nobody.
    pub writes: bool,
    pub acts: BTreeMap<String, usize>,
    /// When something was last sent.
    pub sent: Option<Instant>,
    /// Points the mouse has to go for the view to turn by one pixel, as far as it is known.
    pub gain: f64,
    /// How far the view has been turned in all, in points of the mouse, and when lately.
    pub turned: (f64, f64),
    turns: VecDeque<(Instant, (f64, f64))>,
    /// The last thing was an answer, so enter hands it in.
    wrote: bool,
    /// What the person sees of the mouse.
    pub pointer: Pointer,
}

/// One name for a key, however it was written, or why it is not for a game.
pub fn named(key: &str, browser: bool) -> Result<String> {
    let k = if key == " " { "space".into() } else { key.trim().to_lowercase() };
    let k = k.strip_prefix("arrow").or(k.strip_prefix("key").filter(|r| r.len() == 1)).or(k.strip_prefix("digit")).unwrap_or(&k);
    let k = match k {
        "spacebar" => "space", "return" => "enter", "esc" => "escape", "control" | "controlleft" | "ctrlleft" => "ctrl", "shiftleft" | "shiftright" => "shift",
        "option" | "altleft" => "alt", "leftclick" | "left click" | "left mouse" | "mouse left" | "left button" | "mouse1" | "lmb" => "mouse",
        "rightclick" | "right click" | "right mouse" | "mouse right" | "right button" | "mouse2" | "rmb" => "right mouse", k => k,
    };
    let own = matches!(k, "ctrl" | "alt" | "tab") || k.len() > 1 && k.starts_with('f') && k[1..].parse::<u8>().is_ok_and(|n| n <= 12);
    let plain = matches!(k, "space" | "enter" | "escape" | "up" | "down" | "left" | "right" | "shift" | "mouse" | "right mouse") || k.chars().count() == 1 && !k.starts_with(char::is_control);
    if plain || own && !browser { return Ok(k.into()); }
    Err(if own || matches!(k, "cmd" | "command" | "meta" | "backspace" | "delete") { format!("{k} is not for playing: it works the app itself") }
        else { format!("no key is called {key:?}; there are a-z, 0-9, space, enter, escape, up, down, left, right, shift and mouse") })
}

impl Body {
    pub fn new(hands: Box<dyn Hands>, fences: Vec<[f64; 4]>, browser: bool) -> Self {
        Self { place: hands.place(), hands, size: (1., 1.), held: vec![], button: None, at: (0., 0.), fences, browser, writes: false, acts: Default::default(), sent: None, gain: 1., turned: (0., 0.), turns: VecDeque::new(), wrote: false, pointer: Pointer::new() }
    }
    fn global(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let along = |v: f64, size: f64, start: f64, long: f64| start + ((v + 0.5) / size * long).clamp(1., (long - 1.).max(1.));
        (along(x, self.size.0, self.place[0], self.place[2]), along(y, self.size.1, self.place[1], self.place[3]))
    }
    /// Where the pointer is on the screen, and whether a button is down.
    pub fn pointer(&self) -> ((f64, f64), bool) { (self.global(self.at), self.button.is_some()) }
    pub fn scale(&self) -> f64 { self.place[2] / self.size.0 }
    fn did(&mut self, what: String) {
        self.sent = Some(Instant::now());
        if self.acts.len() < 40 || self.acts.contains_key(&what) { *self.acts.entry(what).or_default() += 1; }
    }
    /// The picture is not from before a tap: a program that sees that one again would tap again. A phone
    /// gives its pictures late, a computer does not.
    pub fn settled(&self) -> bool {
        let lifts = |b: &(bool, Option<Instant>)| b.1.is_some_and(|t| t.saturating_duration_since(Instant::now()) < Duration::from_millis(100));
        !self.hands.touch() || !self.button.as_ref().is_some_and(lifts) && self.hands.fresh()
    }
    /// No button is down.
    pub fn lifted(&self) -> bool { self.button.is_none() }
    pub fn holding(&self) -> Vec<String> {
        self.held.iter().map(|h| h.0.clone()).chain(self.button.map(|b| if b.0 { "right mouse" } else { "mouse" }.to_string())).collect()
    }
    pub fn press(&mut self, key: &str, secs: Option<f64>) -> Result<()> {
        let key = named(key, self.browser)?;
        // Together with these a key closes the window or the app.
        let with = |k: &str| self.held.iter().any(|h| h.0 == k);
        if with("ctrl") && matches!(key.as_str(), "q" | "escape") || with("alt") && matches!(key.as_str(), "f4" | "tab" | "space") { return Err("not that key together with ctrl or alt".into()); }
        let until = secs.map(|s| Instant::now() + Duration::from_secs_f64(s.clamp(0.02, 60.)));
        let touch = self.hands.touch();
        if key.ends_with("mouse") {
            let at = (touch && self.at == (0., 0.)).then(|| self.middle());
            return self.down(at, key.starts_with("right"), until);
        }
        if let Some(h) = self.held.iter_mut().find(|h| h.0 == key) { h.1 = until; return Ok(()); }
        if touch && !(key == "enter" && self.wrote) { return self.finger(key, until); }
        self.hands.key(&key, true)?;
        self.did(format!("{} {key}", if secs.is_some_and(|s| s <= TAP) { "tap" } else { "hold" }));
        self.held.push((key, until));
        Ok(())
    }
    fn middle(&self) -> (f64, f64) { ((self.size.0 / 2.).floor(), (self.size.1 / 2.).floor()) }
    /// What a key does in a game is done on a phone by a tap or a swipe.
    fn finger(&mut self, key: String, until: Option<Instant>) -> Result<()> {
        let mid = self.middle();
        let (dx, dy) = match key.as_str() {
            "space" | "enter" => {
                // Said again as long as it is held.
                if let Some(b) = self.button.as_mut().filter(|_| self.at == mid) { b.1 = until; return Ok(()); }
                return self.down(Some(mid), false, until);
            }
            "up" | "w" => (0., -1.), "down" | "s" => (0., 1.), "left" | "a" => (-1., 0.), "right" | "d" => (1., 0.),
            _ => return Err(format!("a phone has no key {key:?}: there are click, drag, space (a tap in the middle) and the arrows (a swipe)")),
        };
        let far = self.size.0.min(self.size.1) * 0.25;
        self.down(Some(mid), false, None)?;
        for i in 1..=4 {
            std::thread::sleep(Duration::from_millis(12));
            let k = far * i as f64 / 4.;
            self.go((mid.0 + dx * k, mid.1 + dy * k))?;
        }
        std::thread::sleep(Duration::from_millis(12));
        self.up()?;
        // One swipe, however long it is held.
        self.held.push((key, until));
        Ok(())
    }
    /// An answer into the field for it, wherever the cursor is just now.
    pub fn answer(&mut self, text: &str, field: Option<[f64; 4]>, enter: bool) -> Result<()> {
        if !self.writes { return self.write(text); }
        if let Some([x, y, w, h]) = field {
            let [l, t, wide, high] = self.place;
            // In a long field at its left, where nothing else lies.
            let at = ((x + (w / 2.).min(60.) - l) / wide * self.size.0, (y + h / 2. - t) / high * self.size.1);
            if at.0 < 0. || at.1 < 0. || at.0 >= self.size.0 || at.1 >= self.size.1 { return Err("the field for answers is out of sight: scroll to it first".into()); }
            self.click(Some(at), false)?;
            self.sleep(Instant::now() + Duration::from_millis(60))?;
        }
        self.write(text)?;
        if enter { self.sleep(Instant::now() + Duration::from_millis(30))?; self.tap("enter")?; }
        Ok(())
    }
    pub fn tap(&mut self, key: &str) -> Result<()> {
        let name = named(key, self.browser)?;
        if name.ends_with("mouse") { return self.click(None, name.starts_with("right")); }
        // Still down from the last time: that press has to end first.
        if self.held.iter().any(|h| h.0 == name) {
            if !self.hands.touch() { return Ok(()); }
            self.held.retain(|h| h.0 != name);
        }
        self.press(&name, Some(TAP))
    }
    /// Words, letter by letter, where the cursor is: an answer that a game asks for.
    pub fn write(&mut self, text: &str) -> Result<()> {
        if !self.writes { return Err("write is not possible here: nothing in front takes an answer, or it would go to other people".into()); }
        // An answer that ends with a new line is sent off.
        let (text, sent) = text.strip_suffix('\n').map_or((text, false), |t| (t, true));
        if text.chars().count() > 400 || text.contains(['\n', '\r']) { return Err("write takes one line of at most 400 letters".into()); }
        self.release(None)?;
        for c in text.chars() {
            let begun = Instant::now();
            self.hands.letter(c)?;
            self.sleep(begun + LETTER)?;
        }
        self.did("write".into());
        self.wrote = true;
        if sent { self.tap("enter")?; }
        Ok(())
    }
    pub fn release(&mut self, key: Option<&str>) -> Result<()> {
        let key = key.map(|k| named(k, self.browser)).transpose()?;
        let touch = self.hands.touch();
        if key.as_deref().is_none_or(|k| k.ends_with("mouse") || touch && matches!(k, "space" | "enter")) { self.up()?; }
        while let Some(i) = self.held.iter().position(|h| key.as_deref().is_none_or(|k| k == h.0)) {
            let (k, _) = self.held.remove(i);
            if !touch { self.hands.key(&k, false)?; }
        }
        Ok(())
    }
    pub fn go(&mut self, to: (f64, f64)) -> Result<()> {
        if !to.0.is_finite() || !to.1.is_finite() { return Ok(()); }
        self.at = (to.0.clamp(0., self.size.0 - 1.), to.1.clamp(0., self.size.1 - 1.));
        self.sent = Some(Instant::now());
        let at = self.global(self.at);
        match self.button { Some((right, _)) => self.hands.mouse(Mouse::Drag, right, at), None => self.hands.mouse(Mouse::Move, false, at) }?;
        self.pointer.at(at, self.button.is_some());
        Ok(())
    }
    /// Go where something will be pressed, as somebody does who is watched: the pointer is there when it happens.
    pub fn approach(&mut self, to: (f64, f64)) -> Result<()> {
        if !to.0.is_finite() || !to.1.is_finite() { return Ok(()); }
        // The press before is over first. Let go on the way, it would call the pointer back to where it was.
        if let Some((_, Some(over))) = self.button { self.sleep(over)?; }
        let spot = self.global((to.0.clamp(0., self.size.0 - 1.), to.1.clamp(0., self.size.1 - 1.)));
        let wait = self.pointer.fly(spot).saturating_sub(HOVER);
        self.sleep(Instant::now() + wait)?;
        self.go(to)?;
        self.sleep(Instant::now() + HOVER)
    }
    /// What is there that a click must not touch.
    fn fenced(&self) -> bool {
        let (x, y) = self.global(self.at);
        self.fences.iter().any(|[l, t, w, h]| x >= *l && x < l + w && y >= *t && y < t + h)
    }
    pub fn down(&mut self, at: Option<(f64, f64)>, right: bool, until: Option<Instant>) -> Result<()> {
        if let Some(b) = &mut self.button { if b.0 == right && at.is_none() { b.1 = until; return Ok(()); } }
        self.up()?;
        if let Some(at) = at { self.go(at)?; }
        if self.fenced() { return Err(format!("the click at {:.0},{:.0} was left out: a control of the page is there that is not part of this", self.at.0, self.at.1)); }
        self.hands.mouse(Mouse::Down, right, self.global(self.at))?;
        self.wrote = false;
        self.pointer.at(self.global(self.at), true);
        self.button = Some((right, until));
        self.did(if right { "right click" } else { "click" }.into());
        Ok(())
    }
    pub fn up(&mut self) -> Result<()> {
        let Some((right, _)) = self.button.take() else { return Ok(()) };
        self.pointer.at(self.global(self.at), false);
        self.hands.mouse(Mouse::Up, right, self.global(self.at))
    }
    pub fn click(&mut self, at: Option<(f64, f64)>, right: bool) -> Result<()> { self.down(at, right, Some(Instant::now() + Duration::from_millis(45))) }
    /// The view turned by this many pixels of the picture, in small steps as a hand does.
    pub fn turn(&mut self, dx: f64, dy: f64) -> Result<()> {
        if !dx.is_finite() || !dy.is_finite() { return Ok(()); }
        let k = self.scale() * self.gain;
        let (dx, dy) = ((dx * k).clamp(-6000., 6000.), (dy * k).clamp(-3000., 3000.));
        let steps = (dx.hypot(dy) / 40.).ceil().clamp(1., 24.) as i32;
        let part = |v: f64, i: i32| (v * i as f64 / steps as f64).round() as i32;
        for i in 1..=steps {
            let by = (part(dx, i) - part(dx, i - 1), part(dy, i) - part(dy, i - 1));
            self.hands.turn(by.0, by.1)?;
            self.turned = (self.turned.0 + by.0 as f64, self.turned.1 + by.1 as f64);
            self.turns.push_back((Instant::now(), self.turned));
            if self.turns.len() > 200 { self.turns.pop_front(); }
            if i < steps { self.sleep(Instant::now() + Duration::from_millis(5))?; }
        }
        self.did("turn".into());
        Ok(())
    }
    /// How far it was turned in the picture that is there now.
    pub fn view(&self) -> (f64, f64) {
        let shown = self.turns.partition_point(|(at, _)| at.elapsed() >= LAG);
        if shown > 0 { return self.turns[shown - 1].1; }
        // All of them are too new, or the older ones are forgotten.
        self.turns.front().map_or(self.turned, |first| if self.turns.len() >= 200 { first.1 } else { (0., 0.) })
    }
    /// Seconds until the last of what is held for a time is let go.
    pub fn lasts(&self) -> f64 {
        self.held.iter().filter_map(|h| h.1).chain(self.button.and_then(|b| b.1)).max().map_or(0., |t| t.saturating_duration_since(Instant::now()).as_secs_f64())
    }
    /// Let go of what was only to be held until now.
    pub fn due(&mut self) -> Result<()> {
        let now = Instant::now();
        while let Some(i) = self.held.iter().position(|h| h.1.is_some_and(|t| t <= now)) {
            let (k, _) = self.held.remove(i);
            self.hands.key(&k, false)?;
        }
        if self.button.is_some_and(|b| b.1.is_some_and(|t| t <= now)) { self.up()?; }
        Ok(())
    }
    /// Wait, and let go of keys at their time meanwhile.
    pub fn sleep(&mut self, until: Instant) -> Result<()> {
        loop {
            self.due()?;
            let now = Instant::now();
            if now >= until { return Ok(()); }
            let next = self.held.iter().filter_map(|h| h.1).chain(self.button.and_then(|b| b.1)).min().map_or(until, |t| t.min(until));
            std::thread::sleep(next.saturating_duration_since(now).min(Duration::from_millis(40)));
        }
    }
}
impl Drop for Body {
    fn drop(&mut self) {
        // Every one, whatever happens to the others: a key that stays down goes on in the next app.
        let _ = self.up();
        for (k, _) in std::mem::take(&mut self.held) { let _ = self.hands.key(&k, false); }
    }
}
