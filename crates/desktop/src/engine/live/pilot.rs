//! A pilot for all that has to steer clear of things, or to meet them. Nobody tells it how a game works:
//! it presses a key, watches how its own thing answers, and keeps that. From then on it tries out a few
//! hundred ways to go on in its head with every picture, and takes the one that stays clearest.
use super::{eyes::Area, scene::{kind, of_colour, Thing}};

/// Seconds of one step of a plan, and how many steps it looks ahead.
const STEP: f64 = 1. / 30.;
const AHEAD: usize = 45;
/// How long keys are pressed while it learns: a tap, and a longer one.
const PRESSES: [f64; 2] = [0.05, 0.22];

/// Something in the picture: what is at this place, or all of this colour.
#[derive(Clone, Debug, PartialEq)]
pub enum What { Place(f64, f64), Colour(String) }

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Setup {
    pub me: Option<What>,
    pub keys: Vec<String>,
    /// What to keep away from. Nothing given: all that moves.
    pub avoid: Vec<What>,
    pub ignore: Vec<What>,
    pub get: Vec<What>,
    pub area: Option<Area>,
    /// The key that starts it, and starts it again, or "click".
    pub start: Option<String>,
}

/// What the hands are to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Do { Press(String, f64), Hold(String), Release(String), Mouse(f64, f64), Click }

/// A thing that is followed from picture to picture.
#[derive(Clone, Debug)]
struct Track { x: f64, y: f64, w: f64, h: f64, rgb: [u8; 3], tints: Vec<[u8; 3]>, vx: f64, vy: f64, seen: f64, hidden: bool }
impl Track {
    fn of(t: &Thing, at: f64) -> Self { Self { x: t.x, y: t.y, w: t.area[2] as f64, h: t.area[3] as f64, rgb: t.rgb, tints: vec![t.rgb], vx: 0., vy: 0., seen: at, hidden: false } }
    /// The same thing in a new picture, where it is expected `to` be.
    fn follow(&mut self, things: &[Thing], at: f64, to: (f64, f64), fixed: (bool, bool), flies: bool) {
        let dt = (at - self.seen).max(0.001);
        // What flies is none of the things that stand.
        let flies = flies && self.vx.hypot(self.vy) > 80.;
        let far = |t: &Thing| (t.x - to.0).hypot(t.y - to.1).min((t.x - self.x).hypot(t.y - self.y) + 6.);
        let alike = |t: &Thing| {
            let part = |a: f64, b: f64| (a / b).max(b / a);
            let (w, h) = (part(t.area[2] as f64 + 4., self.w + 4.), part(t.area[3] as f64 + 4., self.h + 4.));
            let tint = self.tints.iter().map(|c| tint(*c, t.rgb)).fold(f64::MAX, f64::min);
            // What never went to the side does not begin with it now.
            let side = if fixed.0 { 2. * (t.x - self.x).abs() } else { 0. } + if fixed.1 { 2. * (t.y - self.y).abs() } else { 0. };
            (w < 1.7 && h < 1.7 && tint < 115. && side < 50.).then_some(30. * (w + h - 2.) + 0.3 * tint + side)
        };
        let near = things.iter().filter(|t| !(flies && t.age > 4 && t.vx.hypot(t.vy) < 10.)).filter_map(|t| Some((alike(t)?, t))).filter(|(_, t)| far(t) < 30. + 1100. * dt).min_by(|a, b| (a.0 + far(a.1)).total_cmp(&(b.0 + far(b.1))));
        match near {
            Some((_, t)) => {
                let k = if self.hidden || dt > 0.2 { 1. } else { 0.6 };
                self.vx += ((t.x - self.x) / dt - self.vx) * k;
                self.vy += ((t.y - self.y) / dt - self.vy) * k;
                // The same thing in the same place in other colours: it turns, or flaps its wings.
                if self.tints.len() < 6 && !self.hidden && (t.x - to.0).hypot(t.y - to.1) < 9. && self.tints.iter().all(|c| tint(*c, t.rgb) > 25.) { self.tints.push(t.rgb); }
                (self.x, self.y, self.seen, self.hidden) = (t.x, t.y, at, false);
                self.w += (t.area[2] as f64 - self.w) * 0.1;
                self.h += (t.area[3] as f64 - self.h) * 0.1;
            }
            // Behind something, or grown together with it: where it should be by now.
            None => { if at - self.seen < 0.4 { (self.x, self.y) = to; } self.hidden = true; }
        }
    }
}

/// How the pilot's thing goes on after a press of so many seconds.
#[derive(Clone, Debug)]
struct Move {
    key: usize,
    secs: f64,
    /// Where it is, step by step, seen from where it was at the press.
    path: Vec<(f64, f64)>,
    /// Steps until the press shows.
    lag: usize,
    /// It came to rest at the end. Else it goes on, falling for example.
    rests: bool,
}
impl Move {
    fn end(&self) -> (f64, f64) { self.path.last().copied().unwrap_or_default() }
    /// How far it goes in step `i`.
    fn part(&self, i: usize) -> (f64, f64) {
        let n = self.path.len();
        if i == 0 || n < 2 { return (0., 0.); }
        if i < n { return (self.path[i].0 - self.path[i - 1].0, self.path[i].1 - self.path[i - 1].1); }
        if self.rests { return (0., 0.); }
        // Beyond what was seen it goes on as it did last: with the same speed, and what that gained.
        let speed = |a: usize, b: usize| ((self.path[b].0 - self.path[a].0) / (b - a) as f64, (self.path[b].1 - self.path[a].1) / (b - a) as f64);
        let (m, q) = (n - 1 - n / 4, n - 1 - n / 2);
        if q >= m || m >= n - 1 { return speed(n - 2, n - 1); }
        let (late, early) = (speed(m, n - 1), speed(q, m));
        let span = (n - 1 - q) as f64 / 2.;
        let more = (i as f64 - (m + n - 1) as f64 / 2.) / span;
        (late.0 + (late.0 - early.0) * more, late.1 + (late.1 - early.1) * more)
    }
}

/// What is known of a key.
#[derive(Clone, Debug, Default)]
struct Key { name: String, tries: [u8; 2], dead: u8, odd: u8, drive: Option<Drive>, step: bool }
impl Key {
    fn sideways(&self) -> bool { matches!(self.name.as_str(), "left" | "right" | "a" | "d") }
}
/// A key that moves it as long as it is held: how fast, how quickly it gets there and stops again.
#[derive(Clone, Copy, Debug)]
struct Drive { v: (f64, f64), pull: f64, lag: usize }

/// A press that is under way.
#[derive(Clone, Debug)]
struct Flight { key: usize, secs: f64, since: f64, from: (f64, f64), before: (f64, f64), rec: Vec<(f64, f64, f64)>, known: Option<usize>, then: Vec<Thing> }

#[derive(Clone, Copy, Debug)]
struct Moving { l: f64, t: f64, r: f64, b: f64, vx: f64, vy: f64 }

/// Presses at steps from now, and keys held from one step to another.
#[derive(Clone, Debug, Default)]
struct Plan { presses: Vec<(usize, usize)>, holds: Vec<(usize, usize, usize)> }

/// Where something to get will be when it comes to the line on which the pilot's thing moves.
#[derive(Clone, Copy, Debug)]
struct Meet { step: f64, to: f64, along_x: bool }

/// Things that look the same: by colour and size.
#[derive(Clone, Debug)]
struct Sort { colour: &'static str, w: f64, h: f64 }
impl Sort {
    fn of(t: &Thing) -> Self { Self { colour: kind(t.rgb), w: t.area[2] as f64, h: t.area[3] as f64 } }
    fn is(&self, o: &Sort) -> bool { self.colour == o.colour && alike((self.w, self.h), (o.w, o.h), 0.25) }
}
fn alike(a: (f64, f64), b: (f64, f64), by: f64) -> bool { (a.0 - b.0).abs() <= 3. + by * b.0 && (a.1 - b.1).abs() <= 3. + by * b.1 }

pub struct Pilot {
    pub setup: Setup,
    keys: Vec<Key>,
    moves: Vec<Move>,
    me: Option<Track>,
    home: Option<Track>,
    goal: Option<Track>,
    flight: Option<Flight>,
    plan: Plan,
    planned: f64,
    held: Vec<usize>,
    /// Where it died without anything near: it goes no further than that. Left, top, right, bottom.
    limits: [f64; 4],
    /// Where it stops though its key is held: left, top, right, bottom.
    stops: [f64; 4],
    pushed: usize,
    speeds: Vec<(f64, f64)>,
    size: (f64, f64),
    /// Colours it ran into, though nobody had named them.
    learned: Vec<String>,
    /// Sorts of things that touched its own while the round went on: how often, and when last.
    met: Vec<(Sort, u32, f64)>,
    /// What touches it just now, since when.
    touching: Vec<(Sort, f64)>,
    /// How big the things are that it was told to avoid.
    foes: Vec<(f64, f64)>,
    /// How far its own thing has been, lately: left, top, right, bottom, and for how many pictures.
    range: ([f64; 4], usize),
    /// The mouse is tried out first: how far that is, and what was there before.
    tried: (u8, f64, Vec<Thing>),
    votes: Vec<(f64, f64)>,
    last: Option<(Track, Vec<Moving>, f64)>,
    /// What else was near its own thing then.
    around: Vec<Thing>,
    near_at: f64,
    begun: Option<f64>,
    started: f64,
    calm: f64,
    /// Whether its thing goes along with the mouse from left to right (or up and down), and where that is.
    mouse: Option<(bool, f64)>,
    /// Where the ball turned round: from left to right, down, to the left, up.
    turns: [Vec<f64>; 4],
    /// The ball in the last picture: place, speed, when, and how many pictures without a jump.
    flew: (f64, f64, f64, f64, f64, u32),
    /// Things that were near its own and are hidden by it now.
    ghosts: Vec<(Moving, f64)>,
    side: f64,
    seed: u64,
    pub notes: Vec<String>,
    /// Since when its own thing is not to be found.
    missing: Option<f64>,
    rounds: usize,
    #[cfg(test)]
    trail: Vec<String>,
}

impl Pilot {
    pub fn new(setup: Setup) -> Self {
        let keys = setup.keys.iter().filter(|k| *k != "mouse").map(|k| Key { name: k.clone(), ..Default::default() }).collect();
        Self { setup, keys, moves: vec![], me: None, home: None, goal: None, flight: None, plan: Plan::default(), planned: 0., held: vec![], limits: [f64::MIN, f64::MIN, f64::MAX, f64::MAX], stops: [f64::MIN, f64::MIN, f64::MAX, f64::MAX], pushed: 0, speeds: vec![], size: (1., 1.), learned: vec![], met: vec![], touching: vec![], foes: vec![], range: ([0.; 4], 0), tried: (0, 0., vec![]), votes: vec![],
            last: None, around: vec![], near_at: 0., begun: None, started: -9., calm: 0., mouse: None, turns: Default::default(), flew: Default::default(), ghosts: vec![], side: 1., seed: 0x9e37_79b9, notes: vec![], missing: None, rounds: 0, #[cfg(test)] trail: vec![] }
    }
    /// Another description of the same game: what was learned about the keys stays.
    pub fn change(&mut self, setup: Setup) {
        let old = std::mem::replace(self, Pilot::new(setup));
        if old.setup.keys != self.setup.keys { return; }
        (self.keys, self.moves, self.limits, self.stops, self.turns, self.rounds) = (old.keys, old.moves, old.limits, old.stops, old.turns, old.rounds);
        (self.learned, self.notes, self.mouse, self.tried, self.limits) = (old.learned, old.notes, old.mouse, old.tried, old.limits);
        (self.met, self.foes) = (old.met, old.foes);
        // It answered to the keys: that is the one, wherever it was when the model looked.
        if old.setup.me == self.setup.me || !self.moves.is_empty() || self.mouse.is_some() || self.keys.iter().any(|k| k.drive.is_some()) { (self.me, self.home, self.flight, self.range, self.held) = (old.me, old.home, old.flight, old.range, old.held); }
    }
    /// Its own thing was never there: the description is wrong.
    pub fn lost(&self, at: f64) -> bool { self.home.is_none() && self.missing.is_some_and(|m| at - m > 1.) }
    fn random(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17;
        (self.seed % n.max(1) as u64) as usize
    }

    /// One picture: what stands out in it, `at` which second, how long nothing has moved.
    pub fn frame(&mut self, things: &[Thing], size: (f64, f64), at: f64, still: f64) -> Vec<Do> {
        let mut out = vec![];
        self.size = size;
        if self.tried.0 < 3 && self.setup.keys.iter().any(|k| k == "mouse") { return self.try_mouse(things, at); }
        if still > 0.7 { self.over(at); }
        // Over, or not begun: press what starts it.
        if still > 0.8 && at - self.started > 1.2 {
            self.started = at;
            self.flight = None;
            let start = self.setup.start.clone().or(self.keys.first().map(|k| k.name.clone())).unwrap_or("click".into());
            out.extend(self.held.drain(..).map(|k| Do::Release(self.keys[k].name.clone())));
            out.push(if start.contains("click") || start.contains("mouse") { Do::Click } else { Do::Press(start, PRESSES[0]) });
            return out;
        }
        // What the mouse holds is where the mouse is: nothing has to be found for that.
        if let (Some((x, to)), Some(me)) = (self.mouse, &mut self.me) { me.seen = at; if x { me.x = to } else { me.y = to } }
        else if !self.find(things, at) { self.missing.get_or_insert(at); return out; }
        self.missing = None;
        // It stands still: over, or a pause. What a press does now says nothing.
        if still > 0.12 { self.flight = None; return out; }
        if self.begun.is_none() { self.begun = Some(at); }
        let area = self.setup.area.map_or([0., 0., size.0, size.1], |a| a.map(|v| v as f64));
        self.record(at);
        self.other(things, at);
        let me = self.me.clone().unwrap();
        self.meeting(things, &me, at);
        let mut bad = self.bad(things, area, &me);
        self.remember(&mut bad, &me, at);
        self.speeds.push((me.vx, me.vy));
        if self.speeds.len() > 9 { self.speeds.remove(0); }
        self.stop(&me, still);
        self.last = Some((me.clone(), bad.clone(), at));
        let near: Vec<Thing> = things.iter().filter(|o| o.size > 60 && o.vx.hypot(o.vy) > 25. && (o.x - me.x).hypot(o.y - me.y) > 6. && ((o.x - me.x).abs() - (o.area[2] as f64 + me.w) / 2.).max((o.y - me.y).abs() - (o.area[3] as f64 + me.h) / 2.) < 30.).cloned().collect();
        if !near.is_empty() || at - self.near_at > 0.35 { (self.around, self.near_at) = (near, at); }
        let meets = self.meets(things, area, at, &me);
        if self.setup.keys.iter().any(|k| k == "mouse") { return self.by_mouse(&me, &meets, &bad, area, at); }
        // Not known yet what a key does: try it, the first time at once and later when nothing is near.
        self.calm = if me.vx.hypot(me.vy) < 20. && self.flight.is_none() { self.calm + STEP } else { 0. };
        let idle = self.path(&Plan::default(), at);
        let safe = self.worth(&idle, &Plan::default(), &bad, &[], area) > -1000. + 300.;
        if self.flight.is_none() && self.held.is_empty() && at - self.started > 0.25 {
            if let Some((k, long)) = self.untried().filter(|_| self.calm > 0.12 && (safe || self.moves.is_empty()) || self.moves.is_empty() && at - self.started > 0.6) {
                self.keys[k].tries[long] += 1;
                self.fly(k, PRESSES[long], at, None);
                if let Some(f) = &mut self.flight { f.then = things.to_vec(); }
                out.push(Do::Press(self.keys[k].name.clone(), PRESSES[long]));
                return out;
            }
        }
        // The plans worth a thought, and the best of them.
        let shifted = ((at - self.planned) / STEP).round() as usize;
        self.plan.presses.retain(|p| p.0 >= shifted);
        for p in &mut self.plan.presses { p.0 -= shifted; }
        self.plan.holds.retain(|h| h.1 > shifted);
        for h in &mut self.plan.holds { (h.0, h.1) = (h.0.saturating_sub(shifted), h.1 - shifted); }
        self.planned = at;
        let ready = self.ready(at);
        let mut best = (f64::MIN, Plan::default());
        for p in self.ideas(ready) {
            let w = self.worth(&self.path(&p, at), &p, &bad, &meets, area);
            if w > best.0 { best = (w, p); }
        }
        self.plan = best.1;
        #[cfg(test)]
        if std::env::var("PILOT_LOG").is_ok() { eprintln!("P {at:.2} still {still:.2} me {:.0},{:.0} {:.0}x{:.0} v {:.0},{:.0}{} worth {:.0} do {:?} plan {:?} {:?} flight {:?} bad {:?}", me.x, me.y, me.w, me.h, me.vx, me.vy, if me.hidden { " HIDDEN" } else { "" }, best.0, out, self.plan.presses, self.plan.holds, self.flight.as_ref().map(|f| ((at - f.since * 1.).max(0.), f.known)), bad.iter().map(|b| [b.l, b.t, b.r, b.b, b.vx, b.vy].map(|v| v as i64)).collect::<Vec<_>>()); }
        #[cfg(test)]
        { self.trail.push(format!("{at:.2} me {:.0},{:.0} v {:.0},{:.0} hid {} ready {ready} worth {:.0} plan {:?} {:?} held {:?} flight {:?} bad {:?}", me.x, me.y, me.vx, me.vy, me.hidden, best.0, self.plan.presses, self.plan.holds, self.held, self.flight.as_ref().map(|f| (at - f.since, f.known)), bad.iter().map(|b| [b.l, b.t, b.r, b.b, b.vx, b.vy].map(|v| v as i64)).collect::<Vec<_>>())); if self.trail.len() > 25 { self.trail.remove(0); } }
        if let Some(&(0, m)) = self.plan.presses.first() {
            let (key, secs) = (self.moves[m].key, self.moves[m].secs);
            self.done(false);
            self.fly(key, secs, at, Some(m));
            out.push(Do::Press(self.keys[key].name.clone(), secs));
            self.plan.presses.remove(0);
        }
        let now: Vec<usize> = self.plan.holds.iter().filter(|h| h.0 == 0).map(|h| h.2).collect();
        for k in std::mem::take(&mut self.held) { if !now.contains(&k) { out.push(Do::Release(self.keys[k].name.clone())); } }
        out.extend(now.iter().map(|k| Do::Hold(self.keys[*k].name.clone())));
        self.held = now;
        out
    }

    /// The mouse goes to two places: what goes along with it is its own thing, whatever was said.
    fn try_mouse(&mut self, things: &[Thing], at: f64) -> Vec<Do> {
        const TO: [(f64, f64); 2] = [(0.35, 0.35), (0.6, 0.62)];
        let place = |i: u8| (self.size.0 * TO[i as usize].0, self.size.1 * TO[i as usize].1);
        let (n, since, first) = (self.tried.0, self.tried.1, std::mem::take(&mut self.tried.2));
        if n == 0 { self.tried = (1, at, vec![]); let p = place(0); return vec![Do::Mouse(p.0, p.1)]; }
        if at - since < 0.3 { self.tried.2 = first; return vec![]; }
        if n == 1 { self.tried = (2, at, things.to_vec()); let p = place(1); return vec![Do::Mouse(p.0, p.1)]; }
        self.tried = (3, at, vec![]);
        let (a, b) = (place(0), place(1));
        let near = |list: &[Thing], v: f64, x: bool| list.iter().filter(|t| t.size > 40 && ((if x { t.x } else { t.y }) - v).abs() < 9.).cloned().collect::<Vec<Thing>>();
        let mut found: Vec<(f64, Thing, bool)> = vec![];
        for x in [true, false] {
            let (from, to) = (near(&first, if x { a.0 } else { a.1 }, x), near(things, if x { b.0 } else { b.1 }, x));
            for t in &to { for f in &from {
                if t.area[2].abs_diff(f.area[2]) < 6 && t.area[3].abs_diff(f.area[3]) < 6 && kind(t.rgb) == kind(f.rgb) {
                    // It goes along on one line, or on both.
                    let across = if x { (t.y - f.y).abs() } else { (t.x - f.x).abs() };
                    found.push((across.min(60.) - (t.size as f64).sqrt() * 0.2, t.clone(), x));
                }
            } }
        }
        if let Some((_, t, x)) = found.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
            self.mouse = Some((x, if x { b.0 } else { b.1 }));
            self.notes.push(format!("the mouse moves the {} thing {}x{} at {:.0},{:.0}", kind(t.rgb), t.area[2], t.area[3], t.x, t.y));
            self.me = Some(Track::of(&t, at));
            self.home = self.me.clone();
        }
        vec![]
    }

    /// What touches its own thing, and the round goes on: that does no harm.
    fn meeting(&mut self, things: &[Thing], me: &Track, at: f64) {
        let (past, now): (Vec<_>, Vec<_>) = std::mem::take(&mut self.touching).into_iter().partition(|t| at - t.1 > 0.7);
        self.touching = now;
        for (sort, _) in past {
            if let Some(m) = self.met.iter_mut().find(|m| m.0.is(&sort)) { (m.1, m.2) = (m.1 + 1, at); } else if self.met.len() < 40 { self.met.push((sort, 1, at)); }
        }
        for o in things.iter().filter(|o| o.size > 30 && (o.x - me.x).hypot(o.y - me.y) > 6.) {
            // Half of the smaller one is inside of the other, in both directions: that is no near miss.
            let (dx, dy) = (o.x + o.vx * 0.04 - me.x - me.vx * 0.04, o.y + o.vy * 0.04 - me.y - me.vy * 0.04);
            let (ow, oh) = (o.area[2] as f64, o.area[3] as f64);
            let deep = (((ow + me.w) / 2. - dx.abs()) / ow.min(me.w)).min(((oh + me.h) / 2. - dy.abs()) / oh.min(me.h));
            let sort = Sort::of(o);
            if deep > 0.5 && !self.touching.iter().any(|t| t.0.is(&sort)) { self.touching.push((sort, at)); }
        }
    }
    /// How often a thing like this touched its own without harm.
    fn harmless(&self, o: &Thing) -> u32 { let s = Sort::of(o); self.met.iter().find(|m| m.0.is(&s)).map_or(0, |m| m.1) }

    /// What touches its own thing grows together with it in the picture, and is gone from the list: it
    /// goes on for a moment as it did.
    fn remember(&mut self, bad: &mut Vec<Moving>, me: &Track, at: f64) {
        let mut lost: Vec<(Moving, f64)> = vec![];
        for (b, seen) in std::mem::take(&mut self.ghosts) {
            let dt = at - self.last.as_ref().map_or(at, |l| l.2);
            let b = Moving { l: b.l + b.vx * dt, r: b.r + b.vx * dt, t: b.t + b.vy * dt, b: b.b + b.vy * dt, ..b };
            let near = (b.l - me.x - me.w / 2.).max(me.x - me.w / 2. - b.r).max((b.t - me.y - me.h / 2.).max(me.y - me.h / 2. - b.b)) < 14.;
            let there = bad.iter().any(|c| c.l < b.r && c.r > b.l && c.t < b.b && c.b > b.t);
            if near && !there && at - seen < 0.45 { lost.push((b, seen)); }
        }
        self.ghosts = bad.iter().map(|b| (*b, at)).chain(lost.iter().copied()).collect();
        bad.extend(lost.iter().map(|l| l.0));
    }

    /// A key is held and nothing comes of it: there is the wall.
    fn stop(&mut self, me: &Track, still: f64) {
        // Past it: there was none.
        let s = &mut self.stops;
        if me.x < s[0] - 2. { s[0] = f64::MIN; }
        if me.x > s[2] + 2. { s[2] = f64::MAX; }
        if me.y < s[1] - 2. { s[1] = f64::MIN; }
        if me.y > s[3] + 2. { s[3] = f64::MAX; }
        if still > 0.02 { self.pushed = 0; return; }
        let v = self.held.iter().filter_map(|k| self.keys[*k].drive).fold((0., 0.), |a, d| (a.0 + d.v.0, a.1 + d.v.1));
        if me.vx.hypot(me.vy) > 25. { self.pushed = 0; return; }
        if v.0.hypot(v.1) < 40. { return; }
        self.pushed += 1;
        if self.pushed < 5 { return; }
        if v.0 < -40. { self.stops[0] = me.x; } else if v.0 > 40. { self.stops[2] = me.x; }
        if v.1 < -40. { self.stops[1] = me.y; } else if v.1 > 40. { self.stops[3] = me.y; }
    }

    /// Its own thing in this picture.
    fn find(&mut self, things: &[Thing], at: f64) -> bool {
        let to = match (&self.me, &self.flight) {
            (Some(me), Some(f)) => match f.known { Some(m) => { let d = self.along(&self.moves[m], at - f.since); (f.from.0 + d.0, f.from.1 + d.1) } None => (me.x + me.vx * (at - me.seen), me.y + me.vy * (at - me.seen)) },
            (Some(me), None) => (me.x + me.vx * (at - me.seen).min(0.1), me.y + me.vy * (at - me.seen).min(0.1)),
            _ => (0., 0.),
        };
        if let Some(me) = &mut self.me {
            let (r, n) = self.range;
            // With keys for one direction only, it never leaves its line in the other.
            let sideways = self.setup.keys.iter().filter(|k| matches!(k.as_str(), "left" | "right" | "a" | "d")).count();
            let line = match &self.home { Some(h) if (me.x - h.x).abs() < 12. && sideways == 0 => (true, false), Some(h) if (me.y - h.y).abs() < 12. && sideways > 0 && sideways == self.setup.keys.len() => (false, true), _ => (false, false) };
            me.follow(things, at, to, (line.0 || n > 25 && r[2] - r[0] < 6. && r[3] - r[1] > 25., line.1 || n > 25 && r[3] - r[1] < 6. && r[2] - r[0] > 25.), false);
            if !me.hidden { let r = &mut self.range; r.0 = if r.1 == 0 { [me.x, me.y, me.x, me.y] } else { [r.0[0].min(me.x), r.0[1].min(me.y), r.0[2].max(me.x), r.0[3].max(me.y)] }; r.1 += 1; }
            if at - me.seen < 0.8 { return true; }
        }
        // Lost, or not known yet: the one that was named, or one like it.
        let like = |t: &&Thing, h: &Track| (t.area[2] as f64 / h.w - 1.).abs() < 0.35 && (t.area[3] as f64 / h.h - 1.).abs() < 0.35 && kind(t.rgb) == kind(h.rgb);
        let found = match (&self.home, &self.setup.me) {
            (Some(h), _) => things.iter().filter(|t| like(t, h)).min_by(|a, b| (a.x - h.x).hypot(a.y - h.y).total_cmp(&(b.x - h.x).hypot(b.y - h.y))),
            (None, Some(What::Place(x, y))) => things.iter().filter(|t| t.size > 30).min_by(|a, b| gap(a, *x, *y).total_cmp(&gap(b, *x, *y))).filter(|t| gap(t, *x, *y) < 60.),
            (None, Some(What::Colour(c))) => { let is = of_colour(c); things.iter().find(|t| is(t.rgb)) }
            _ => None,
        };
        let Some(t) = found else { return false };
        self.me = Some(Track::of(t, at));
        self.home.get_or_insert_with(|| Track::of(t, at));
        self.flight = None;
        true
    }

    /// What to keep away from, and how it moves.
    fn bad(&mut self, things: &[Thing], [l, t, w, h]: [f64; 4], me: &Track) -> Vec<Moving> {
        if self.setup.avoid.is_empty() && !self.setup.get.is_empty() { return vec![]; }
        let is = |list: &[What], o: &Thing| list.iter().any(|w| match w { What::Colour(c) => of_colour(c)(o.rgb), What::Place(x, y) => gap(o, *x, *y) < 8. });
        let edge = |o: &Thing| o.area[0] as f64 <= l + 2. || o.area[1] as f64 <= t + 2. || (o.area[0] + o.area[2]) as f64 >= l + w - 2. || (o.area[1] + o.area[3]) as f64 >= t + h - 2.;
        let mine = |o: &Thing| (o.x - me.x).abs() < me.w * 0.5 && (o.y - me.y).abs() < me.h * 0.5;
        let least = (me.w * me.h * 0.02).clamp(16., 90.) as usize;
        let within: Vec<&Thing> = things.iter().filter(|o| o.x > l && o.x < l + w && o.y > t && o.y < t + h && o.size > least && !mine(o) && !is(&self.setup.ignore, o) && !is(&self.setup.get, o))
            .filter(|o| (o.area[2] as f64) < 0.7 * w || (o.area[3] as f64) < 0.5 * h).collect();
        let named = |o: &Thing| if self.setup.avoid.is_empty() { (o.vx.hypot(o.vy) > 15. || edge(o)) && self.harmless(o) < 1 } else { is(&self.setup.avoid, o) && self.harmless(o) < 3 };
        let sized: Vec<(f64, f64)> = within.iter().filter(|o| !self.setup.avoid.is_empty() && named(o) && !edge(o) && o.age > 2 && o.vx.hypot(o.vy) > 40.).map(|o| (o.area[2] as f64, o.area[3] as f64)).collect();
        let all: Vec<&Thing> = within.iter().filter(|o| named(o) || self.learned.iter().any(|c| c == kind(o.rgb)) && self.harmless(o) < 1 && (o.vx.hypot(o.vy) > 15. || edge(o))).copied().collect();
        // What comes in at the edge seems slower than it is, and what is new has no speed yet: it goes
        // as the others do.
        let middle = |mut v: Vec<f64>| { v.sort_by(f64::total_cmp); v.get(v.len() / 2).copied() };
        let sure: Vec<&&Thing> = all.iter().filter(|o| !edge(o) && o.age > 2).collect();
        let flow = middle(sure.iter().map(|o| o.vx).collect()).zip(middle(sure.iter().map(|o| o.vy).collect()));
        // As big as those it has to avoid, and coming the same way, only in another colour: one of them.
        let more: Vec<&Thing> = within.iter().filter(|o| o.age > 2 && !edge(o) && o.size > 150 && self.harmless(o) < 1 && !all.iter().any(|a| a == *o) && self.foes.iter().any(|f| alike((o.area[2] as f64, o.area[3] as f64), *f, 0.06)))
            .filter(|o| flow.map_or(o.vx.hypot(o.vy) > 60., |f| (o.vx - f.0).hypot(o.vy - f.1) < 0.3 * f.0.hypot(f.1) && f.0.hypot(f.1) > 60.)).copied().collect();
        let all: Vec<&Thing> = all.into_iter().chain(more).collect();
        for f in sized { if self.foes.len() < 24 && !self.foes.iter().any(|g| alike(f, *g, 0.04)) { self.foes.push(f); } }
        // Where the world goes by, what stays is a part of the picture behind it.
        let goes = flow.is_some_and(|f| f.0.hypot(f.1) > 60.);
        all.iter().filter(|o| !(goes && o.age > 5 && o.vx.hypot(o.vy) < 12.)).map(|o| {
            let (vx, vy) = flow.filter(|_| edge(o) || o.age <= 2).unwrap_or((o.vx, o.vy));
            Moving { l: o.area[0] as f64, t: o.area[1] as f64, r: (o.area[0] + o.area[2]) as f64, b: (o.area[1] + o.area[3]) as f64, vx, vy }
        }).collect()
    }

    /// Where the things to get come to the line of the pilot's thing, soonest first.
    fn meets(&mut self, things: &[Thing], [l, t, w, h]: [f64; 4], at: f64, me: &Track) -> Vec<Meet> {
        if self.setup.get.is_empty() { return vec![]; }
        let mut all: Vec<Track> = vec![];
        for g in self.setup.get.clone() {
            match g {
                What::Colour(c) if { let is = of_colour(&c); things.iter().filter(|o| is(o.rgb) && o.size > 12 && o.age > 1 && o.vx.hypot(o.vy) > 60. && (o.x - me.x).hypot(o.y - me.y) > 20.).count() == 1 } || self.goal.as_ref().is_some_and(|g| at - g.seen < 0.3 && g.vx.hypot(g.vy) > 60.) => {
                    let is = of_colour(&c);
                    let fresh = things.iter().find(|o| is(o.rgb) && o.age > 1 && o.vx.hypot(o.vy) > 60. && (o.x - me.x).hypot(o.y - me.y) > 20.);
                    match &mut self.goal {
                        Some(g) if at - g.seen < 0.3 => { let to = (g.x + g.vx * (at - g.seen), g.y + g.vy * (at - g.seen)); g.follow(things, at, to, (false, false), true); }
                        _ => self.goal = fresh.map(|o| { let mut g = Track::of(o, at); (g.vx, g.vy) = (o.vx, o.vy); g }),
                    }
                    all.extend(self.goal.clone());
                }
                What::Colour(c) => { let is = of_colour(&c); all.extend(things.iter().filter(|o| is(o.rgb) && o.size > 12 && (o.x - me.x).abs() + (o.y - me.y).abs() > 4. && o.x > l && o.x < l + w && o.y > t && o.y < t + h && (o.area[2] as f64) < w * 0.3).map(|o| { let mut g = Track::of(o, at); (g.vx, g.vy) = (o.vx, o.vy); g })) }
                What::Place(x, y) => {
                    match &mut self.goal {
                        Some(g) => { let to = (g.x + g.vx * (at - g.seen), g.y + g.vy * (at - g.seen)); g.follow(things, at, to, (false, false), true); if at - g.seen > 0.7 { let one = things.iter().filter(|o| (o.area[2] as f64 / g.w - 1.).abs() < 0.4 && (o.area[3] as f64 / g.h - 1.).abs() < 0.4 && kind(o.rgb) == kind(g.rgb)).max_by(|a, b| a.vx.hypot(a.vy).total_cmp(&b.vx.hypot(b.vy))); if let Some(o) = one { *g = Track::of(o, at); } } }
                        None => self.goal = things.iter().filter(|o| gap(o, x, y) < 40. && (o.x - me.x).hypot(o.y - me.y) > 4.).min_by(|a, b| gap(a, x, y).total_cmp(&gap(b, x, y))).map(|o| Track::of(o, at)),
                    }
                    // Not there, or it never moves while something small and round flies about: that is it.
                    if self.goal.as_ref().is_none_or(|g| g.vx.hypot(g.vy) < 20. || at - g.seen > 0.3) {
                        let one = things.iter().filter(|o| o.age > 2 && o.vx.hypot(o.vy) > 70. && o.size < 2500 && o.area[2].abs_diff(o.area[3]) <= 3 + o.area[2] / 3 && (o.x - me.x).hypot(o.y - me.y) > 20.).max_by(|a, b| a.age.cmp(&b.age));
                        if let Some(o) = one { let mut g = Track::of(o, at); (g.vx, g.vy) = (o.vx, o.vy); self.goal = Some(g); }
                    }
                    all.extend(self.goal.clone());
                }
            }
        }
        let r = all.first().map_or(0., |g| g.w / 2.);
        let edges = [l + r, t + r, l + w - r, t + h - r];
        // Where the ball turned round in the middle of its flight there may be a wall.
        if let Some(g) = &self.goal {
            let dt = at - self.flew.4;
            let f = &mut self.flew;
            let on = !g.hidden && dt < 0.2 && (g.x - f.0).hypot(g.y - f.1) < 14. + 1.7 * f.2.hypot(f.3) * dt;
            f.5 = if on { f.5 + 1 } else { 0 };
            if f.5 > 3 {
                for (i, (before, now, place)) in [(f.2, g.vx, g.x), (f.3, g.vy, g.y), (-f.2, -g.vx, g.x), (-f.3, -g.vy, g.y)].into_iter().enumerate() {
                    if before < -50. && now > 50. { self.turns[i].push(place); }
                }
            }
            *f = (g.x, g.y, g.vx, g.vy, at, f.5);
        }
        // Twice at the same place, or once near the edge: that is one. The one furthest out counts.
        let wall = |i: usize| {
            let (turns, edge, out) = (&self.turns[i], edges[i], if i < 2 { 1. } else { -1. });
            let near = if i % 2 == 0 { w } else { h } * 0.07;
            turns.iter().filter(|a| (**a - edge).abs() < near || turns.iter().filter(|b| (**a - **b).abs() < 9.).count() > 1).copied().min_by(|a, b| (a * out).total_cmp(&(b * out))).unwrap_or(edge)
        };
        let walls = [wall(0), wall(1), wall(2), wall(3)];
        let along_x = self.mouse.map_or(me.w >= me.h, |m| m.0);
        let mut out: Vec<Meet> = all.iter().filter_map(|g| {
            let (mut x, mut y, mut vx, mut vy) = (g.x, g.y, g.vx, g.vy);
            // Along the line it bounces between the walls; across it, off the far one.
            let (line, half) = if along_x { (me.y, (me.h + g.h) / 2.) } else { (me.x, (me.w + g.w) / 2.) };
            let before = if along_x { (y - line).abs() } else { (x - line).abs() };
            if before < half { return None; }
            for i in 1..=90 {
                (x, y) = (x + vx * STEP, y + vy * STEP);
                let (lo, hi) = if along_x { (walls[0], walls[2]) } else { (walls[1], walls[3]) };
                let (p, v) = if along_x { (&mut x, &mut vx) } else { (&mut y, &mut vy) };
                if *p < lo && *v < 0. { *p = 2. * lo - *p; *v = -*v; }
                if *p > hi && *v > 0. { *p = 2. * hi - *p; *v = -*v; }
                let off = if along_x { (y - line).abs() } else { (x - line).abs() };
                if off <= half { return Some(Meet { step: i as f64, to: if along_x { x } else { y }, along_x }); }
            }
            None
        }).collect();
        out.sort_by(|a, b| a.step.total_cmp(&b.step));
        out.truncate(3);
        if out.is_empty() {
            // It goes away: be where it is now, roughly, for when it comes back.
            if let Some(g) = all.first() { out.push(Meet { step: 60., to: if along_x { g.x } else { g.y }, along_x }); }
        }
        out
    }

    fn by_mouse(&mut self, me: &Track, meets: &[Meet], bad: &[Moving], [l, t, w, h]: [f64; 4], at: f64) -> Vec<Do> {
        let _ = at;
        #[cfg(test)]
        if std::env::var("PILOT_LOG").is_ok() { eprintln!("P mouse {at:.2} me {:.0},{:.0}{} goal {:?} meets {:?} walls {:?}", me.x, me.y, if me.hidden { " HIDDEN" } else { "" }, self.goal.as_ref().map(|g| (g.x as i64, g.y as i64, g.vx as i64, g.vy as i64, g.hidden)), meets.iter().map(|m| (m.step, m.to as i64)).collect::<Vec<_>>(), self.turns); }
        let along_x = self.mouse.map_or_else(|| meets.first().map_or(me.w >= me.h, |m| m.along_x), |m| m.0);
        let (size, now) = if along_x { (me.w, me.x) } else { (me.h, me.y) };
        let to = match meets.first() {
            // Not always with its middle: what is sent back the same way every time comes back the same way.
            Some(m) => { if m.step < 3. { self.side = -self.side; } m.to + if m.step < 40. { self.side * size * 0.22 } else { 0. } }
            None => {
                // Away from what comes: the place on its line with the most room.
                let (lo, hi) = if along_x { (l + size / 2., l + w - size / 2.) } else { (t + size / 2., t + h - size / 2.) };
                let room = |p: f64| { let (x, y) = if along_x { (p, me.y) } else { (me.x, p) }; let path = vec![(x, y); AHEAD]; self.worth(&path, &Plan::default(), bad, &[], [l, t, w, h]) - (p - now).abs() * 0.02 };
                (0..=40).map(|i| lo + (hi - lo) * i as f64 / 40.).max_by(|a, b| room(*a).total_cmp(&room(*b))).unwrap_or(now)
            }
        };
        let to = to.clamp(size * 0.3, if along_x { self.size.0 } else { self.size.1 } - size * 0.3);
        if let Some(m) = &mut self.mouse { m.1 = to; }
        vec![if along_x { Do::Mouse(to, me.y) } else { Do::Mouse(me.x, to) }]
    }

    fn untried(&self) -> Option<(usize, usize)> {
        // One key after the other: the first may tell enough of the second.
        for (k, key) in self.keys.iter().enumerate() { for long in 0..2 {
            let known = key.drive.is_some() || self.moves.iter().any(|m| m.key == k && (m.secs - PRESSES[long]).abs() < 0.01);
            // What does not come to rest answers to the press and not to its length.
            let flaps = self.moves.iter().any(|m| m.key == k && !m.rests);
            if !known && !(long == 1 && flaps) && key.tries[long] < 3 && key.dead < 4 { return Some((k, long)); }
        } }
        None
    }
    fn fly(&mut self, key: usize, secs: f64, at: f64, known: Option<usize>) {
        let me = self.me.as_ref().unwrap();
        self.flight = Some(Flight { key, secs, since: at, from: (me.x, me.y), before: (me.vx, me.vy), rec: vec![(0., 0., 0.)], known, then: vec![] });
    }
    /// How a press goes on, seen from its beginning.
    fn along(&self, m: &Move, secs: f64) -> (f64, f64) {
        let (i, part) = ((secs / STEP).max(0.) as usize, (secs / STEP).max(0.).fract());
        let at = |i: usize| if i < m.path.len() { m.path[i] } else { let mut p = m.end(); for j in m.path.len()..=i { let d = m.part(j); p = (p.0 + d.0, p.1 + d.1); } p };
        let (a, b) = (at(i), at(i + 1));
        (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part)
    }

    /// Its thing does not answer to a key, and another one does, twice: that one it is.
    fn other(&mut self, things: &[Thing], at: f64) {
        let (Some(f), Some(me)) = (&mut self.flight, &self.me) else { return };
        let t = at - f.since;
        if f.then.is_empty() || t < 0.16 { return; }
        let then = std::mem::take(&mut f.then);
        if f.rec.iter().any(|r| (r.1 - f.before.0 * r.0).hypot(r.2 - f.before.1 * r.0) > 5.) { self.votes.clear(); return; }
        let upright = !self.keys[f.key].sideways();
        let Some((o, _)) = super::scene::answers(&then, things, upright, t).filter(|(o, _)| (o.x - me.x).hypot(o.y - me.y) > 12.) else { return };
        self.votes.push((o.area[2] as f64, o.area[3] as f64));
        if self.votes.iter().filter(|v| (v.0 - o.area[2] as f64).abs() < 8. && (v.1 - o.area[3] as f64).abs() < 8.).count() < 2 { return; }
        self.notes.retain(|n| !n.starts_with("not what"));
        self.notes.push(format!("not what was given as me answers to the keys but the {} thing {}x{} at {:.0},{:.0}: it plays with that", kind(o.rgb), o.area[2], o.area[3], o.x, o.y));
        (self.me, self.home, self.flight) = (Some(Track::of(&o, at)), Some(Track::of(&o, at)), None);
        for k in &mut self.keys { (k.dead, k.odd, k.tries) = (0, 0, [0, 0]); }
        self.range.1 = 0;
        self.votes.clear();
    }

    /// What the thing does after a press is written down until it rests, or a second is over.
    fn record(&mut self, at: f64) {
        let Some(me) = &self.me else { return };
        let (hidden, x, y) = (me.hidden, me.x, me.y);
        let Some(f) = &mut self.flight else { return };
        let t = at - f.since;
        if !hidden {
            // Put back to its place, by a new round for example: that was no answer to the key.
            if f.rec.last().is_some_and(|r| (x - f.from.0 - r.1).hypot(y - f.from.1 - r.2) > 45. + 1500. * (t - r.0 - STEP).max(0.)) { self.flight = None; return; }
            f.rec.push((t, x - f.from.0, y - f.from.1));
        }
        let recent: Vec<&(f64, f64, f64)> = f.rec.iter().rev().take_while(|r| t - r.0 < 0.15).collect();
        let span = |k: fn(&(f64, f64, f64)) -> f64| recent.iter().map(|r| k(r)).fold(f64::MIN, f64::max) - recent.iter().map(|r| k(r)).fold(f64::MAX, f64::min);
        // What goes by behind it makes its outline tremble: that is no way across the key's direction.
        let (along, across) = if self.keys[f.key].sideways() { (span(|r| r.1), span(|r| r.2)) } else { (span(|r| r.2), span(|r| r.1)) };
        let rests = recent.len() > 3 && along < 2. && across < 7.;
        let moved = f.rec.iter().any(|r| r.1.hypot(r.2) > 4.);
        if rests && t > f.secs + if moved { 0.14 } else { 0.4 } { self.done(true); } else if t > 1.2 { self.done(false); }
    }
    fn done(&mut self, rests: bool) {
        let Some(f) = self.flight.take() else { return };
        let long = f.rec.last().map_or(0., |r| r.0);
        let mut f = f;
        let sideways = self.keys[f.key].sideways();
        // Trembling across the key's direction is left out.
        let across = f.rec.iter().map(|r| if sideways { r.2 } else { r.1 }.abs()).fold(0., f64::max);
        if across < 7. { for r in &mut f.rec { if sideways { r.2 = 0. } else { r.1 = 0. } } }
        let shows = f.rec.iter().position(|r| (r.1 - f.before.0 * r.0).hypot(r.2 - f.before.1 * r.0) > 3.);
        let Some(shows) = shows else {
            if rests && f.known.is_none() { self.keys[f.key].dead += 1; }
            return;
        };
        if f.known.is_none() && self.keys[f.key].odd < 4 {
            let most = |k: fn(&(f64, f64, f64)) -> f64| f.rec.iter().map(|r| k(r).abs()).fold(0., f64::max);
            let (x, y) = (most(|r| r.1), most(|r| r.2));
            let (along, across) = if sideways { (x, y) } else { (y, x) };
            // Hardly anything, and it never comes to rest; or it went where this key does not lead: once more.
            if !rests && x.hypot(y) < 12. || across > 12. && across > 0.4 * along {
                let key = &mut self.keys[f.key];
                key.odd += 1;
                key.tries = key.tries.map(|t| t.saturating_sub(1));
                return;
            }
        }
        if long < 0.2 || !rests && f.known.is_none() && long < 0.45 { return; }
        let steps = (long / STEP) as usize;
        let at = |t: f64| {
            let j = f.rec.iter().position(|r| r.0 >= t).unwrap_or(f.rec.len() - 1).max(1);
            let (a, b) = (f.rec[j - 1], f.rec[j]);
            let k = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0., 1.) } else { 1. };
            (a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k)
        };
        let path: Vec<(f64, f64)> = (0..=steps).map(|i| at(i as f64 * STEP)).collect();
        let lag = ((f.rec[shows].0 / STEP) as usize).saturating_sub(1).min(6);
        match f.known {
            // It goes a little differently now, or was seen better.
            Some(m) => {
                let m = &mut self.moves[m];
                if !rests && m.rests || path.len() < lag + 6 { return; }
                // Step by step: where the last press had left it is no part of this one.
                let (old, n) = (m.path.clone(), if m.rests { m.path.len() } else { m.path.len().max(path.len()) });
                let part = |all: &[(f64, f64)], i: usize| if i < all.len() { Some((all[i].0 - all[i - 1].0, all[i].1 - all[i - 1].1)) } else { None };
                m.path.truncate(1);
                for i in 1..n {
                    let d = match (part(&old, i), part(&path, i).filter(|_| i > m.lag)) { (Some(a), Some(b)) => (a.0 * 0.7 + b.0 * 0.3, a.1 * 0.7 + b.1 * 0.3), (Some(a), None) => a, (None, Some(b)) => b, _ => break };
                    let l = m.path[i - 1];
                    m.path.push((l.0 + d.0, l.1 + d.1));
                }
            }
            None => {
                self.moves.push(Move { key: f.key, secs: f.secs, path, lag, rests });
                self.know(f.key);
            }
        }
    }
    /// Two presses of a key tell what kind it is: does it go further the longer it is held?
    fn know(&mut self, k: usize) {
        let far = |secs: f64, all: &[Move]| all.iter().find(|m| m.key == k && (m.secs - secs).abs() < 0.01 && m.rests).cloned();
        if let (Some(a), Some(b)) = (far(PRESSES[0], &self.moves), far(PRESSES[1], &self.moves)) {
            let (da, db) = (a.end().0.hypot(a.end().1), b.end().0.hypot(b.end().1));
            if db > 8. && db > 1.7 * da {
                let speed = |i: usize| (b.path[i + 2].0 - b.path[i].0).hypot(b.path[i + 2].1 - b.path[i].1) / (2. * STEP);
                let v = (0..b.path.len() - 2).map(speed).fold(0., f64::max);
                // From letting go to standing still: the way that takes tells how hard it brakes.
                let let_go = b.path[((b.secs / STEP).round() as usize + b.lag).min(b.path.len() - 1)];
                let rest = (b.end().0 - let_go.0).hypot(b.end().1 - let_go.1);
                let pull = if rest < 3. { f64::MAX } else { v * v / (2. * rest) };
                self.keys[k].drive = Some(Drive { v: (v * b.end().0 / db, v * b.end().1 / db), pull, lag: b.lag });
                self.moves.retain(|m| m.key != k);
                // The key for the other way does the same the other way, as long as nothing else is seen.
                let other = match self.keys[k].name.as_str() { "left" => "right", "right" => "left", "up" => "down", "down" => "up", "a" => "d", "d" => "a", "w" => "s", "s" => "w", _ => "" };
                if let Some(o) = self.keys.iter().position(|q| q.name == other && q.drive.is_none()) {
                    let d = self.keys[k].drive.unwrap();
                    self.keys[o].drive = Some(Drive { v: (-d.v.0, -d.v.1), ..d });
                    self.moves.retain(|m| m.key != o);
                }
                self.plan = Plan::default();
            } else if db > 8. { self.keys[k].step = true; }
        }
        let all: Vec<String> = self.keys.iter().enumerate().filter_map(|(i, key)| {
            if let Some(d) = key.drive { return Some(format!("{} held moves it {:.0},{:.0} pixels a second", key.name, d.v.0, d.v.1)); }
            let m = self.moves.iter().rfind(|m| m.key == i)?;
            let top = m.path.iter().map(|p| p.1).fold(0., f64::min);
            Some(if m.rests { format!("{} for {:.2} s moves it up {:.0} and leaves it {:.0},{:.0} away after {:.1} s", key.name, m.secs, -top, m.end().0, m.end().1, m.path.len() as f64 * STEP) } else { format!("{} pushes it up {:.0}, then it falls", key.name, -top) })
        }).collect();
        self.notes.retain(|n| !n.starts_with("keys:"));
        self.notes.push(format!("keys: {}", all.join("; ")));
    }

    /// The first step at which a press does something: not before the last one has come to its rest.
    fn ready(&self, at: f64) -> usize {
        let Some((f, m)) = self.flight.as_ref().and_then(|f| Some((f, &self.moves[f.known?]))) else { return if self.flight.is_some() { AHEAD } else { 0 } };
        let gone = (at - f.since) / STEP;
        if m.rests { (m.path.len() as f64 - 3. - gone).max(0.) as usize } else { (4. - gone).max(0.) as usize }
    }

    /// Ways to go on.
    fn ideas(&mut self, ready: usize) -> Vec<Plan> {
        let mut all = vec![Plan::default(), self.plan.clone()];
        let n = self.moves.len();
        let drives: Vec<usize> = (0..self.keys.len()).filter(|k| self.keys[*k].drive.is_some()).collect();
        if n > 0 {
            for m in 0..n { for d in 0..26 {
                all.push(Plan { presses: vec![(ready + d, m)], holds: vec![] });
            } }
            for i in 0..220 {
                let mut p = Plan::default();
                let mut s = ready + self.random(16);
                for _ in 0..7 {
                    if s >= AHEAD { break; }
                    let m = self.random(n);
                    p.presses.push((s, m));
                    s += if self.moves[m].rests { self.moves[m].path.len().saturating_sub(3) + self.random(14) } else { 4 + self.random(if i % 2 == 0 { 22 } else { 14 }) };
                }
                all.push(p);
            }
            // The last plan with other times.
            for _ in 0..60 {
                let mut p = self.plan.clone();
                let by = self.random(5) as i64 - 2;
                for q in &mut p.presses { q.0 = (q.0 as i64 + by).max(ready as i64) as usize; }
                if !p.presses.is_empty() { let i = self.random(p.presses.len()); let by = self.random(7) as i64 - 3; p.presses[i].0 = (p.presses[i].0 as i64 + by).max(ready as i64) as usize; }
                p.presses.sort();
                all.push(p);
            }
        }
        for &k in &drives {
            for len in [1, 2, 4, 6, 9, 13, 18, 25, 35] { for from in [0, 4, 9, 16] { all.push(Plan { presses: vec![], holds: vec![(from, from + len, k)] }); } }
        }
        if !drives.is_empty() {
            for i in 0..120 {
                let mut p = if n > 0 && i % 2 == 0 { let k = 2 + self.random(n * 26); all[k].clone() } else { Plan::default() };
                let mut s = self.random(3) * self.random(10);
                for _ in 0..3 { let len = 1 + self.random(16); p.holds.push((s, s + len, drives[self.random(drives.len())])); s += len + self.random(10); }
                all.push(p);
            }
        }
        all
    }

    /// Where the pilot's thing goes with a plan.
    fn path(&self, plan: &Plan, at: f64) -> Vec<(f64, f64)> {
        let me = self.me.as_ref().unwrap();
        let (mut x, mut y) = (me.x, me.y);
        let mut now = self.flight.as_ref().and_then(|f| Some((&self.moves[f.known?], (at - f.since) / STEP)));
        let free = self.flight.is_none() && self.moves.iter().any(|m| !m.rests);
        let drive = self.keys.iter().find_map(|k| k.drive);
        // A press under way that moves it along the same line tells of that speed already.
        let told = now.as_ref().is_some_and(|(m, _)| m.end().0.hypot(m.end().1) > 5.);
        let mut v = if told { (0., 0.) } else if drive.is_some_and(|d| d.v.0.abs() > d.v.1.abs()) { (me.vx, 0.) } else { (0., me.vy) };
        let mut out = Vec::with_capacity(AHEAD);
        for i in 1..=AHEAD {
            for &(s, m) in &plan.presses { let m = &self.moves[m]; if i == s + m.lag.max(1) { now = Some((m, m.lag as f64 - i as f64)); } }
            if let Some((m, off)) = &now {
                let j = (i as f64 + off).max(0.);
                let (a, b) = (m.part(j as usize), m.part(j as usize + 1));
                let k = j.fract();
                (x, y) = (x + a.0 + (b.0 - a.0) * k, y + a.1 + (b.1 - a.1) * k);
            } else if free { (x, y) = (x + me.vx * STEP, y + me.vy * STEP); }
            if let Some(d) = drive {
                // What is held now goes on until a change shows.
                let mut to = (0., 0.);
                for k in 0..self.keys.len() {
                    let Some(d) = self.keys[k].drive else { continue };
                    let on = if i <= d.lag { self.held.contains(&k) } else { plan.holds.iter().any(|h| h.2 == k && i > h.0 + d.lag && i <= h.1 + d.lag) };
                    if on { to = (to.0 + d.v.0, to.1 + d.v.1); }
                }
                let most = d.pull * STEP;
                v = (v.0 + (to.0 - v.0).clamp(-most, most), v.1 + (to.1 - v.1).clamp(-most, most));
                (x, y) = ((x + v.0 * STEP).clamp(self.stops[0], self.stops[2]), (y + v.1 * STEP).clamp(self.stops[1], self.stops[3]));
            }
            out.push((x, y));
        }
        out
    }

    /// How good a way is: clear of everything first, then near to what it wants, then with few presses.
    fn worth(&self, path: &[(f64, f64)], plan: &Plan, bad: &[Moving], meets: &[Meet], [l, _, w, _]: [f64; 4]) -> f64 {
        let me = self.me.as_ref().unwrap();
        let (hw, hh) = (me.w * 0.48, me.h * 0.48);
        let mut near = 34f64;
        for (i, &(x, y)) in path.iter().enumerate() {
            let s = (i + 1) as f64 * STEP;
            let late = i as f64 * 0.25;
            if y > self.limits[3] || y < self.limits[1] || x < self.limits[0] || x > self.limits[2] || y > self.size.1 || y < 0. || x < 0. || x > self.size.0 { return -1000. + 10. * i as f64; }
            for b in bad {
                let dx = (b.l + b.vx * s - x - hw).max(x - hw - b.r - b.vx * s);
                let dy = (b.t + b.vy * s - y - hh).max(y - hh - b.b - b.vy * s);
                // To brush against it is bad, to run into it is the end: games are often kind at the
                // edges of a thing, and a narrow way is better than none.
                let d = if dx < 0. && dy < 0. { let deep = -dx.max(dy); if deep > 7. { return -1000. + 10. * i as f64; } -20. * deep } else { dx.max(0.).hypot(dy.max(0.)) + late };
                near = near.min(d);
            }
            near = near.min((self.limits[3] - y).min(y - self.limits[1]) * 0.5 + late);
        }
        let mut worth = near - 1.5 * plan.presses.len() as f64 - 0.05 * plan.holds.iter().map(|h| (h.1 - h.0) as f64 + 4.).sum::<f64>();
        // From the middle there are more ways out than from the edge.
        if self.keys.iter().any(|k| k.drive.is_some()) && meets.is_empty() { let end = path[AHEAD - 1]; worth -= 0.015 * (end.0 - l - w / 2.).abs(); }
        for (n, m) in meets.iter().enumerate() {
            let p = path[(m.step as usize).clamp(1, AHEAD) - 1];
            let (at, half) = if m.along_x { (p.0, me.w / 2.) } else { (p.1, me.h / 2.) };
            let off = ((at - m.to).abs() - half * 0.4).max(0.);
            worth -= off * if m.step > 45. { 0.15 } else { 1.5 } / (n + 1) as f64;
        }
        worth
    }

    /// A round has ended: what was it?
    fn over(&mut self, at: f64) {
        let Some(begun) = self.begun.take() else { return };
        self.flight = None;
        self.plan = Plan::default();
        let Some((mut me, bad, when)) = self.last.take() else { return };
        // The picture stands still a moment before that is noticed: how fast it was before.
        if let Some(v) = self.speeds.iter().max_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1))) { (me.vx, me.vy) = *v; }
        self.speeds.clear();
        self.rounds += 1;
        let secs = when - begun;
        let _ = at;
        if secs < 0.4 { return; }
        let gap_to = |b: &Moving| ((b.l - me.x - me.w / 2.).max(me.x - me.w / 2. - b.r)).max((b.t - me.y - me.h / 2.).max(me.y - me.h / 2. - b.b));
        let hit = bad.iter().min_by(|a, b| gap_to(a).total_cmp(&gap_to(b))).filter(|b| gap_to(b) < 16. + 0.04 * b.vx.hypot(b.vy));
        // Never what has touched it before and did nothing, nor what only drifts by behind.
        let (met, ignore, flow) = (self.met.clone(), self.setup.ignore.clone(), bad.iter().map(|b| b.vx.hypot(b.vy)).fold(0., f64::max));
        let suspect = |o: &Thing| { let s = Sort::of(o); !met.iter().any(|m| m.0.is(&s)) && !ignore.contains(&What::Colour(s.colour.into())) && o.vx.hypot(o.vy) > flow * 0.5 };
        self.touching.clear();
        let why = match hit {
            Some(b) => {
                format!("it ran into a thing {:.0}x{:.0} at {:.0},{:.0}", b.r - b.l, b.b - b.t, (b.l + b.r) / 2., (b.t + b.b) / 2.)
            }
            // Something that nobody named: from now on it is avoided too.
            None if self.around.iter().any(|o| suspect(o)) => {
                let o = self.around.iter().filter(|o| suspect(o)).min_by(|a, b| gap(a, me.x, me.y).total_cmp(&gap(b, me.x, me.y))).unwrap();
                let c = kind(o.rgb).to_string();
                let says = format!("it ran into something {c} that was not named, {}x{} at {:.0},{:.0}: it avoids {c} too now", o.area[2], o.area[3], o.x, o.y);
                if !self.learned.contains(&c) { self.learned.push(c); }
                says
            }
            None => {
                // Nothing was near: it is the place that ends it.
                if me.vy > 60. { self.limits[3] = self.limits[3].min(me.y - 6.); } else if me.vy < -60. { self.limits[1] = self.limits[1].max(me.y + 6.); }
                format!("nothing that it avoids was near: it was at {:.0},{:.0}", me.x, me.y)
            }
        };
        #[cfg(test)]
        if std::env::var("PILOT_DIES").is_ok() { eprintln!("--- round {} {secs:.1} s: {why}\n{}", self.rounds, self.trail.join("\n")); }
        self.notes.retain(|n| !n.starts_with("last round:"));
        self.notes.push(format!("last round: {secs:.1} s, {why}"));
    }
}

fn tint(a: [u8; 3], b: [u8; 3]) -> f64 { (0..3).map(|i| (a[i] as f64 - b[i] as f64).powi(2)).sum::<f64>().sqrt() }

fn gap(t: &Thing, x: f64, y: f64) -> f64 {
    let [l, u, w, h] = t.area.map(|v| v as f64);
    (l - x).max(x - l - w).max(0.).hypot((u - y).max(y - u - h).max(0.))
}


#[cfg(test)]
mod tests {
    use super::*;
    #[derive(PartialEq, Clone, Copy, Debug)]
    enum Game { Runner, Bird, Lanes, Paddle }
    /// Small games with everyday physics, in their own time: 60 steps a second, seen 30 times.
    struct World { game: Game, t: f64, me: (f64, f64), v: (f64, f64), boxes: Vec<[f64; 4]>, speed: f64, next: f64, down: Vec<(String, f64)>, over: Option<f64>, seed: u64, lasted: f64, ball: (f64, f64, f64, f64), hits: usize, rounds: Vec<f64>, moved: f64 }
    impl World {
        fn new(game: Game, seed: u64) -> Self {
            let mut w = World { game, t: 0., me: (0., 0.), v: (0., 0.), boxes: vec![], speed: 0., next: 0., down: vec![], over: Some(-9.), seed: seed * 7919 + 13, lasted: 0., ball: (0., 0., 0., 0.), hits: 0, rounds: vec![], moved: -9. };
            w.reset();
            w.over = Some(-9.);
            w
        }
        fn rnd(&mut self) -> f64 { self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17; (self.seed % 10007) as f64 / 10007. }
        fn reset(&mut self) {
            (self.me, self.speed) = match self.game { Game::Runner => ((122., 428.), 346.), Game::Bird => ((288., 335.), 197.), Game::Lanes => ((413., 560.), 278.), Game::Paddle => ((40., 300.), 0.) };
            (self.v, self.boxes, self.next, self.over, self.lasted) = ((0., 0.), vec![], 0.6, None, 0.);
            self.ball = (480., 300., -330., 190.);
        }
        fn held(&self, k: &str) -> bool { self.down.iter().any(|d| d.0 == k && d.1 > self.t) }
        fn press(&mut self, k: &str, secs: f64) {
            let new = !self.held(k);
            self.down.retain(|d| d.0 != k);
            self.down.push((k.into(), self.t + secs));
            if !new { return; }
            if self.over.is_some_and(|o| self.t - o > 0.5) { self.reset(); }
            if self.over.is_some() { return; }
            if self.game == Game::Runner && self.me.1 >= 428. { self.v.1 = -672.; }
            if self.game == Game::Bird { self.v.1 = -339.; }
        }
        fn step(&mut self, dt: f64) {
            self.t += dt;
            if self.over.is_some() { return; }
            self.moved = self.t;
            self.lasted += dt;
            self.next -= dt;
            let (w, h) = match self.game { Game::Runner => (45., 50.), Game::Bird => (36., 30.), Game::Lanes => (46., 80.), Game::Paddle => (14., 90.) };
            match self.game {
                Game::Runner => {
                    self.speed += 3. * dt;
                    self.v.1 += dt * if self.v.1 < 0. && self.held("space") { 1730. } else { 2400. };
                    self.me.1 = (self.me.1 + self.v.1 * dt).min(428.);
                    if self.me.1 >= 428. { self.v.1 = 0.; }
                    for b in &mut self.boxes { b[0] -= self.speed * dt; }
                    if self.next <= 0. {
                        let (n, h) = (1. + (self.rnd() * 3.).floor(), if self.rnd() < 0.5 { 42. } else { 59. });
                        self.boxes.push([960., 454. - h, 20. * n + 5. * (n - 1.), h]);
                        self.next = 0.98 + self.rnd() * 0.7 + 70. / self.speed;
                    }
                }
                Game::Bird => {
                    self.v.1 += 1075. * dt;
                    self.me.1 += self.v.1 * dt;
                    for b in &mut self.boxes { b[0] -= self.speed * dt; }
                    if self.next <= 0. {
                        let top = 110. + self.rnd() * 230.;
                        self.boxes.push([960., 14., 87., top - 14.]);
                        self.boxes.push([960., top + 178., 87., 610. - top - 178.]);
                        self.next = 1.6;
                    }
                }
                Game::Lanes => {
                    self.speed = (self.speed + 7. * dt).min(660.);
                    let steer = self.held("right") as i32 as f64 - self.held("left") as i32 as f64;
                    self.v.0 += (steer * 422. - self.v.0).clamp(-3168. * dt, 3168. * dt);
                    self.me.0 = (self.me.0 + self.v.0 * dt).clamp(240., 720.);
                    for b in &mut self.boxes { b[1] += self.speed * dt; }
                    if self.next <= 0. {
                        let (a, b) = ((self.rnd() * 4.).floor(), (self.rnd() * 4.).floor());
                        self.boxes.push([211. + 134. * a + 44., -80., 46., 80.]);
                        if b != a { self.boxes.push([211. + 134. * b + 44., -80., 46., 80.]); }
                        self.next = 300. / self.speed;
                    }
                }
                Game::Paddle => {
                    let b = &mut self.ball;
                    (b.0, b.1) = (b.0 + b.2 * dt, b.1 + b.3 * dt);
                    if b.1 < 30. && b.3 < 0. || b.1 > 570. && b.3 > 0. { b.3 = -b.3; }
                    if b.0 > 900. && b.2 > 0. { b.2 = -b.2; }
                    if b.0 < 52. && b.2 < 0. { if (b.1 - self.me.1).abs() < h / 2. + 7. { b.2 = -b.2 * 1.04; b.3 += (b.1 - self.me.1) * 2.; self.hits += 1; } else { self.over = Some(self.t); } }
                }
            }
            let (x, y) = self.me;
            let hit = self.boxes.iter().any(|b| x + w / 2. > b[0] && x - w / 2. < b[0] + b[2] && y + h / 2. > b[1] && y - h / 2. < b[1] + b[3]);
            if hit || self.game == Game::Bird && !(20. ..590.).contains(&y) { self.over = Some(self.t); }
            if self.over.is_some() { self.rounds.push(self.lasted); }
            self.boxes.retain(|b| b[0] + b[2] > 0. && b[1] < 700.);
        }
        /// What the eyes make of it: whole pixels, cut off at the edges, speeds from picture to picture.
        fn seen(&self, before: &[Thing], dt: f64) -> Vec<Thing> {
            let (w, h, c) = match self.game { Game::Runner => (56., 57., [80, 80, 90]), Game::Bird => (50., 42., [250, 170, 50]), Game::Lanes => (50., 84., [40, 90, 230]), Game::Paddle => (14., 90., [40, 90, 230]) };
            let mut all = vec![([self.me.0 - w / 2., self.me.1 - h / 2., w, h], c)];
            all.extend(self.boxes.iter().map(|b| (*b, if self.game == Game::Runner { [84, 84, 86] } else { [90, 180, 60] })));
            if self.game == Game::Paddle { all.push(([self.ball.0 - 7., self.ball.1 - 7., 14., 14.], [250, 250, 250])); all.push(([900., 200., 14., 90.], [230, 60, 60])); }
            all.into_iter().filter_map(|([x, y, w, h], rgb)| {
                let (l, t, r, b) = (x.max(0.).round(), y.max(0.).round(), (x + w).min(960.).round(), (y + h).min(700.).round());
                if r - l < 2. || b - t < 2. { return None; }
                let mut o = Thing { x: (l + r) / 2., y: (t + b) / 2., area: [l as usize, t as usize, (r - l) as usize, (b - t) as usize], size: ((r - l) * (b - t)) as usize, rgb, vx: 0., vy: 0., age: 0 };
                if let Some(p) = before.iter().filter(|p| p.rgb == rgb && p.area[2].abs_diff(o.area[2]) < 20 && p.area[3].abs_diff(o.area[3]) < 20).min_by(|a, b| (a.x - o.x).hypot(a.y - o.y).total_cmp(&(b.x - o.x).hypot(b.y - o.y))).filter(|p| (p.x - o.x).hypot(p.y - o.y) < 60.) {
                    let k = if p.age > 1 { 0.5 } else { 1. };
                    (o.vx, o.vy, o.age) = (p.vx + ((o.x - p.x) / dt - p.vx) * k, p.vy + ((o.y - p.y) / dt - p.vy) * k, p.age + 1);
                }
                Some(o)
            }).collect()
        }
    }
    /// Plays for so many seconds: how long each round lasted, and the pilot.
    fn play(game: Game, seed: u64, secs: f64) -> (World, Pilot) {
        let mut w = World::new(game, seed);
        let word = |s: &str| s.to_string();
        let mut p = Pilot::new(match game {
            Game::Runner => Setup { me: Some(What::Place(122., 428.)), keys: vec![word("space")], avoid: vec![What::Colour(word("grey"))], ..Default::default() },
            Game::Bird => Setup { me: Some(What::Place(288., 335.)), keys: vec![word("space")], avoid: vec![What::Colour(word("green"))], ..Default::default() },
            Game::Lanes => Setup { me: Some(What::Place(413., 560.)), keys: vec![word("left"), word("right")], avoid: vec![What::Colour(word("green"))], area: Some([200, 0, 560, 700]), ..Default::default() },
            Game::Paddle => Setup { me: Some(What::Place(40., 300.)), keys: vec![word("mouse")], get: vec![What::Colour(word("white"))], ..Default::default() },
        });
        let mut things: Vec<Thing> = vec![];
        // What is seen is two steps old, and so is what the hands do then.
        let mut late: std::collections::VecDeque<Vec<Do>> = vec![vec![]].into();
        for k in 0..(secs * 30.) as usize {
            for _ in 0..2 { w.step(1. / 60.); }
            things = w.seen(&things, 1. / 30.);
            late.push_back(p.frame(&things, (960., 700.), k as f64 / 30., if w.over.is_some() { w.t - w.moved } else { 0. }));
            for d in late.pop_front().unwrap() { match d {
                Do::Press(k, s) => w.press(&k, s), Do::Hold(k) => w.press(&k, 0.2), Do::Release(k) => w.down.retain(|d| d.0 != k),
                Do::Mouse(_, y) => if w.over.is_none() { w.me.1 = y.clamp(45., 555.) }, Do::Click => w.press("click", 0.05),
            } }
        }
        if w.over.is_none() { let l = w.lasted; w.rounds.push(l); }
        (w, p)
    }
    #[test]
    fn it_learns_to_play() {
        let secs = if cfg!(debug_assertions) { 25. } else { 90. };
        let mut poor = false;
        for game in [Game::Runner, Game::Bird, Game::Lanes, Game::Paddle] {
            for seed in 1..=if cfg!(debug_assertions) { 1 } else { 4 } {
                let (w, p) = play(game, seed, secs);
                let most = w.rounds.iter().copied().fold(0., f64::max);
                println!("PILOT {game:?} {seed}: rounds {:?} hits {} | {}", w.rounds.iter().map(|r| r.round()).collect::<Vec<_>>(), w.hits, p.notes.join(" | "));
                poor |= most < secs * if game == Game::Lanes { 0.2 } else { 0.5 };
            }
        }
        assert!(!poor);
    }
}
