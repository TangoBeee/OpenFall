//! What a program can see and do. Everything else of the computer is out of its reach.
use super::{body::Body, eyes::{Area, Side}, pilot::{Do, Pilot, Setup, What}, scene::{self, Scene, Thing}, script::{Host, Value}, Shared};
use crate::capture::shot::Rgb;
use std::{sync::{atomic::Ordering::SeqCst, Arc}, time::{Duration, Instant}};

pub const NAMES: [&str; 40] = ["board", "flashes", "rings", "press", "objects", "text", "words", "spot", "write", "go", "mine", "use", "pilot", "grid", "way", "things", "find", "blobs", "eta", "ahead", "changed", "color", "colour", "tap", "hold", "release", "move", "click", "down", "up", "turn", "aim", "wheel",
    "wait", "tell", "log", "W", "H", "time", "still"];

pub struct Wired<'a> {
    pub scene: &'a mut Scene,
    pub body: &'a mut Body,
    pub pilot: &'a mut Option<Pilot>,
    pub tells: &'a mut Vec<String>,
    pub shared: &'a Arc<Shared>,
    /// Which program this is: a newer one ends it.
    pub version: u64,
    pub begun: Instant,
    pub since: Instant,
    pub still: &'a mut Still,
    pub read: &'a mut Reading,
    pub rested: bool,
    /// Why the hands had to let go.
    pub gone: Option<String>,
}

/// How long nothing has moved.
pub struct Still { pub since: Option<Instant>, pub vain: Option<Vain>, pub last: Option<((f64, f64), Instant)> }
/// Clicks at one place that brought nothing: where, how it looked at the first of them, since when, how many.
pub struct Vain { at: (f64, f64), was: Arc<Rgb>, since: Instant, clicks: usize }
impl Still {
    pub fn secs(&self) -> f64 { self.since.map_or(0., |s| s.elapsed().as_secs_f64()) }
    pub fn note(&mut self, moves: bool) { if moves { self.since = None } else if self.since.is_none() { self.since = Some(Instant::now()) } }
}

/// A line that was read: its words, and where they stand in the picture that programs see.
pub type Line = (String, [f64; 4]);
/// What was read last. As long as a place looks the same, nobody has to read it again: a program may
/// ask with every picture.
#[derive(Default)]
pub struct Reading { places: Vec<(Area, Rgb, Vec<Line>)>, /// How large targets are, how late a press shows, and how fast rings close.
    pub rings: (Vec<f64>, [Vec<f64>; 2], Vec<f64>),
    /// Looks out for rings as long as no program knows of them, and how many have met their target.
    spy: super::rings::Rings, met: usize, spying: bool, told: bool }
impl Reading {
    /// `sharp`: a picture of the same with more pixels. Letters need them.
    pub(super) fn of(&mut self, now: &Rgb, at: Area, sharp: impl FnOnce() -> Result<Rgb, String>) -> Result<Vec<Line>, String> {
        let cut = |img: &Rgb, [x, y, w, h]: Area| { let (a, b) = (img.w as f64, img.h as f64); img.part([x as f64 / a, y as f64 / b, w as f64 / a, h as f64 / b]) };
        if at[2] < 4 || at[3] < 4 { return Ok(vec![]); }
        let seen = cut(now, at);
        // Pictures differ a little from one to the next. Words that fade away do too, near their end: a small square of
        // them changes as a whole then, which noise does not.
        let same = |old: &Rgb| (old.w, old.h) == (seen.w, seen.h) && old.px.iter().zip(&seen.px).all(|(a, b)| a.abs_diff(*b) < 24) && alike(old, &seen, 4);
        if let Some(i) = self.places.iter().position(|p| p.0 == at && same(&p.1)) { let p = self.places.remove(i); let all = p.2.clone(); self.places.push(p); return Ok(all); }
        let big = sharp()?;
        let k = big.w as f64 / now.w as f64;
        // A little more around it: letters at the very edge are not read.
        let part = [at[0] as f64 * k, at[1] as f64 * k, at[2] as f64 * k, at[3] as f64 * k];
        let part = cut(&big, part.map(|v| v.round() as usize));
        // The sharp picture is a moment younger. When something came or went in between, what is read in it says
        // nothing about the other one, and must not be remembered as if it did: a button would stay long after it went.
        let both = alike(&seen, &part, 24);
        let edge = (part.h / 3).clamp(12, 60);
        let mut all: Vec<Line> = crate::capture::ocr::read_marks(&framed(&part, edge)).into_iter()
            .map(|(t, [x, y, w, h])| (t.split_whitespace().collect::<Vec<_>>().join(" "), [at[0] as f64 + (x - edge as f64) / k, at[1] as f64 + (y - edge as f64) / k, w / k, h / k])).collect();
        // What moves beside a word can make it read as another one. Where nothing has changed there stands what stood there.
        if let Some((_, old, lines)) = self.places.iter().rev().find(|p| both && p.0 == at && (p.1.w, p.1.h) == (seen.w, seen.h)) {
            steady(&mut all, lines, |r| {
                let [x, y, w, h] = [r[0] - at[0] as f64 - 2., r[1] - at[1] as f64 - 2., r[2] + 4., r[3] + 4.];
                let (l, t) = (x.max(0.) as usize, y.max(0.) as usize);
                let (r, b) = (((x + w).max(0.) as usize).min(seen.w), ((y + h).max(0.) as usize).min(seen.h));
                l < r && t < b && alike(&cut(old, [l, t, r - l, b - t]), &cut(&seen, [l, t, r - l, b - t]), 4) && (t..b).all(|y| { let row = (y * seen.w + l) * 3..(y * seen.w + r) * 3; old.px[row.clone()].iter().zip(&seen.px[row]).all(|(a, b)| a.abs_diff(*b) < 24) })
            }, |[x, y, w, h]| {
                // Two readings of the same: a third one, of nothing but that.
                let near = [(x - at[0] as f64 - h / 4.).max(0.) * k, (y - at[1] as f64 - h / 4.).max(0.) * k, (w + h / 2.) * k, (h * 1.5) * k].map(|v| v.round() as usize);
                let one = cut(&part, near);
                crate::capture::ocr::read_marks(&framed(&one, (one.h / 3).clamp(12, 60))).into_iter().map(|l| l.0).collect::<Vec<_>>().join(" ")
            });
        }
        in_order(&mut all);
        self.places.retain(|p| p.0 != at);
        if both { self.places.push((at, seen, all.clone())); }
        if self.places.len() > 12 { self.places.remove(0); }
        Ok(all)
    }
}
/// Do a picture and a sharper one of the same place show the same? Each small square is compared by its mean colour.
fn alike(a: &Rgb, b: &Rgb, most: i32) -> bool {
    if a.w == 0 || a.h == 0 || b.w < a.w || b.h < a.h { return true; }
    let mean = |p: &Rgb, [l, t, r, d]: [usize; 4]| {
        let (mut sum, mut n) = ([0u32; 3], 0);
        let step = (p.w / a.w).max(1);
        for y in (t..d).step_by(step) { for x in (l..r).step_by(step) { let k = (y * p.w + x) * 3; for c in 0..3 { sum[c] += p.px[k + c] as u32; } n += 1; } }
        sum.map(|s| (s / n.max(1)) as i32)
    };
    (0..a.h).step_by(8).all(|y| (0..a.w).step_by(8).all(|x| {
        let (r, d) = ((x + 8).min(a.w), (y + 8).min(a.h));
        let there = [x * b.w / a.w, y * b.h / a.h, r * b.w / a.w, d * b.h / a.h];
        // A narrow rest at the edge says little: half a pixel is a lot of it.
        r - x < 4 || d - y < 4 || mean(a, [x, y, r, d]).iter().zip(mean(b, there)).all(|(p, q)| (p - q).abs() < most)
    }))
}
#[test]
fn a_reading_belongs_to_what_it_was_read_in() {
    let draw = |k: usize, shown: bool| { let (w, h) = (200 * k, 80 * k); Rgb { w, h, px: (0..w * h).flat_map(|i| { let (x, y) = (i % w / k, i / w / k); if shown && (80..120).contains(&x) && (30..46).contains(&y) && x / 3 % 2 == 0 { [250u8; 3] } else { [40, 130, 210] } }).collect() } };
    assert!(alike(&draw(1, true), &draw(2, true), 24) && alike(&draw(1, false), &draw(3, false), 24));
    assert!(!alike(&draw(1, false), &draw(2, true), 24) && !alike(&draw(1, true), &draw(2, false), 24));
    // Words that have all but faded are not the same as none.
    let mut faint = draw(1, false);
    for (p, q) in faint.px.iter_mut().zip(draw(1, true).px) { if q == 250 { *p = p.saturating_add(18); } }
    assert!(!alike(&faint, &draw(1, false), 4) && alike(&faint, &faint.clone(), 4));
    // The button came between the two pictures: it is read, and not remembered for the picture without it.
    let mut read = Reading::default();
    let all = [0, 0, 200, 80];
    read.of(&draw(1, false), all, || Ok(draw(2, true))).unwrap();
    assert!(read.places.is_empty());
    let mut asked = false;
    read.of(&draw(1, false), all, || { asked = true; Ok(draw(2, false)) }).unwrap();
    assert!(asked && read.places.len() == 1);
    read.of(&draw(1, false), all, || panic!("known already")).unwrap();
}
/// Lines that were read before, at places where nothing has changed: read differently now, `again` decides, and
/// without a clear word from it the first reading stays.
fn steady(all: &mut Vec<Line>, before: &[Line], same: impl Fn([f64; 4]) -> bool, mut again: impl FnMut([f64; 4]) -> String) {
    let plain = |t: &str| t.split_whitespace().collect::<String>();
    let mut asked = 0;
    for (text, at) in before {
        let has = |[x, y, w, h]: [f64; 4], px: f64, py: f64| px >= x && px <= x + w && py >= y && py <= y + h;
        let over: Vec<usize> = (0..all.len()).filter(|i| { let o = all[*i].1; has(*at, o[0] + o[2] / 2., o[1] + o[3] / 2.) || has(o, at[0] + at[2] / 2., at[1] + at[3] / 2.) }).collect();
        // One line that reaches further has more in it than this.
        if over.iter().any(|i| all[*i].1[2] > at[2] * 1.4 || all[*i].1[3] > at[3] * 1.6) || !same(*at) { continue; }
        let now = over.iter().map(|i| all[*i].0.as_str()).collect::<Vec<_>>().join(" ");
        if plain(&now) == plain(text) { continue; }
        asked += 1;
        if asked > 4 { return; }
        if !now.is_empty() && plain(&again(*at)) == plain(&now) { continue; }
        for i in over.into_iter().rev() { all.remove(i); }
        all.push((text.clone(), *at));
    }
}
#[test]
fn what_stands_still_reads_the_same() {
    let l = |t: &str, x: f64, w: f64| -> Line { (t.into(), [x, 100., w, 40.]) };
    let texts = |a: &[Line]| a.iter().map(|l| l.0.clone()).collect::<Vec<_>>();
    // Misread the second time.
    let mut now = vec![l("10", 98., 30.), l("Next", 300., 80.)];
    steady(&mut now, &[l("9", 100., 24.)], |_| true, |_| "9".into());
    assert_eq!(texts(&now), ["Next", "9"]);
    // The first time it was the wrong one.
    let mut now = vec![l("10", 98., 30.)];
    steady(&mut now, &[l("1", 100., 24.)], |_| true, |_| "10".into());
    assert_eq!(texts(&now), ["10"]);
    // Another word stands there now, or none.
    let mut now = vec![l("8", 100., 24.)];
    steady(&mut now, &[l("9", 100., 24.)], |_| false, |_| panic!());
    assert_eq!(texts(&now), ["8"]);
    // Left out this time, though it is there.
    let mut now = vec![];
    steady(&mut now, &[l("9", 100., 24.)], |_| true, |_| panic!());
    assert_eq!(texts(&now), ["9"]);
}
/// As one reads: line by line, from the left.
fn in_order(all: &mut [Line]) {
    all.sort_by(|a, b| (a.1[1] + a.1[3] / 2.).total_cmp(&(b.1[1] + b.1[3] / 2.)));
    let mut from = 0;
    while from < all.len() {
        let first = all[from].1;
        let to = from + all[from..].iter().take_while(|l| (l.1[1] + l.1[3] / 2.) - (first[1] + first[3] / 2.) < first[3] * 0.5).count().max(1);
        all[from..to].sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        from = to;
    }
}
/// The same with a plain edge in the colour of its corner.
fn framed(img: &Rgb, edge: usize) -> Rgb {
    let (w, h) = (img.w + 2 * edge, img.h + 2 * edge);
    let ground: Vec<u8> = img.px.get(..3).unwrap_or(&[255; 3]).to_vec();
    let mut px = ground.repeat(w * h);
    for y in 0..img.h { px[((y + edge) * w + edge) * 3..][..img.w * 3].copy_from_slice(&img.px[y * img.w * 3..][..img.w * 3]); }
    Rgb { w, h, px }
}
/// Where these words stand: the line that says just that before one that only has them in it.
pub(super) fn spot(lines: &[Line], what: &str) -> Option<Line> {
    let plain = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let want = plain(what);
    if want.is_empty() { return lines.iter().find(|l| l.0.trim() == what.trim() && !what.trim().is_empty()).cloned(); }
    lines.iter().find(|l| plain(&l.0) == want).cloned().or_else(|| lines.iter().find_map(|(t, [x, y, w, h])| {
        let has = plain(t);
        let i = has.windows(want.len()).position(|p| p == want.as_slice())?;
        // Of "SEEN NEW", read as one line, only its own half.
        let letters = |w: &[String]| w.iter().map(|w| w.chars().count() + 1).sum::<usize>() as f64;
        let all = letters(&has);
        Some((what.trim().to_string(), [x + w * letters(&has[..i]) / all, *y, w * letters(&want) / all, *h]))
    }))
}
fn line((t, [x, y, w, h]): &Line) -> Value {
    let n = Value::Num;
    Value::object(&[("text", Value::str(t)), ("x", n(x + w / 2.)), ("y", n(y + h / 2.)), ("left", n(*x)), ("top", n(*y)), ("right", n(x + w)), ("bottom", n(y + h)), ("w", n(*w)), ("h", n(*h))])
}

fn number(args: &[Value], i: usize) -> Option<f64> { args.get(i).filter(|v| !matches!(v, Value::Undefined | Value::Null)).map(Value::num).filter(|n| !n.is_nan()) }
/// The four numbers from `i` on, as an area of the picture: what is left out is all of it.
fn area(args: &[Value], i: usize, (w, h): (f64, f64)) -> Area {
    let left = number(args, i).unwrap_or(0.).clamp(0., w);
    let top = number(args, i + 1).unwrap_or(0.).clamp(0., h);
    [left, top, number(args, i + 2).unwrap_or(w).clamp(0., w - left), number(args, i + 3).unwrap_or(h).clamp(0., h - top)].map(|v| v.round() as usize)
}
fn side(args: &[Value]) -> Side {
    match args.iter().rev().find_map(|a| if let Value::Str(s) = a { Some(s.to_lowercase()) } else { None }).as_deref() {
        Some("right") => Side::Right, Some("top" | "up") => Side::Top, Some("bottom" | "down") => Side::Bottom, _ => Side::Left,
    }
}
fn object(x: f64, y: f64, [l, t, w, h]: Area, size: usize, rgb: Option<[u8; 3]>, v: (f64, f64)) -> Value {
    let n = |v: usize| Value::Num(v as f64);
    let mut all = vec![("x", Value::Num(x)), ("y", Value::Num(y)), ("left", n(l)), ("top", n(t)), ("right", n(l + w)), ("bottom", n(t + h)), ("w", n(w)), ("h", n(h)),
        ("size", n(size)), ("vx", Value::Num(v.0)), ("vy", Value::Num(v.1))];
    if let Some(c) = rgb { all.extend([("color", Value::str(scene::kind(c))), ("hex", Value::str(&scene::hex(c)))]); }
    Value::object(&all)
}
/// A place, a thing with a place, or a colour; and lists of them.
fn whats(v: &Value) -> Vec<What> {
    let pair = |a: f64, b: f64| (a.is_finite() && b.is_finite()).then_some(What::Place(a, b));
    match v {
        Value::Str(s) => s.split([',', '|']).map(str::trim).filter(|s| !s.is_empty()).map(|s| What::Colour(s.into())).collect(),
        Value::List(_) => {
            let all = v.items();
            if all.len() == 2 && all.iter().all(|n| matches!(n, Value::Num(_))) { return pair(all[0].num(), all[1].num()).into_iter().collect(); }
            all.iter().flat_map(whats).collect()
        }
        Value::Object(_) => pair(v.get("x").num(), v.get("y").num()).into_iter().chain(whats(&v.get("color"))).take(1).collect(),
        _ => vec![],
    }
}
fn setup(o: &Value, dims: (f64, f64)) -> Result<Setup, String> {
    let words = |v: Value| -> Vec<String> { match &v { Value::Str(s) => s.split([',', ' ']).filter(|s| !s.is_empty()).map(String::from).collect(), _ => v.items().iter().map(Value::text).collect() } };
    let me = whats(&o.get("me")).into_iter().next().ok_or("pilot needs me: the place of your own thing, like me: [122, 428]")?;
    let keys = words(o.get("keys")).iter().map(|k| if k.contains("mouse") { Ok("mouse".into()) } else { super::body::named(k, true) }).collect::<Result<Vec<String>, String>>()?;
    if keys.is_empty() { return Err("pilot needs keys, like keys: [\"space\"], or keys: [\"mouse\"]".into()); }
    let area = Some(o.get("area").items()).filter(|a| a.len() == 4).map(|a| area(&a, 0, dims));
    let start = Some(o.get("start")).filter(|s| matches!(s, Value::Str(_))).map(|s| s.text().to_lowercase());
    Ok(Setup { me: Some(me), keys, avoid: whats(&o.get("avoid")), ignore: whats(&o.get("ignore")), get: whats(&o.get("get")), area, start })
}
fn thing(t: &Thing) -> Value { object(t.x, t.y, t.area, t.size, Some(t.rgb), (t.vx, t.vy)) }

impl Wired<'_> {
    fn dims(&self) -> (f64, f64) { (self.scene.now.w as f64, self.scene.now.h as f64) }
    fn over(&self) -> bool { self.shared.stop.load(SeqCst) || self.shared.version.load(SeqCst) != self.version }
    /// Time passes: look again when it is over.
    pub fn rest(&mut self, secs: f64) -> Result<(), String> {
        let until = Instant::now() + Duration::from_secs_f64(if secs.is_finite() { secs.clamp(0., 30.) } else { 0. });
        loop {
            if self.over() { return Err("ended".into()); }
            if let Err(e) = self.body.hands.free() { self.gone = Some(e.clone()); return Err(e); }
            let next = until.min(Instant::now() + super::TICK);
            self.body.sleep(next)?;
            self.shared.rule(self.body);
            self.look()?;
            let (ran, acts, tells) = (self.since.elapsed().as_secs_f64(), self.body.acts.clone(), std::mem::take(self.tells));
            self.shared.with(|r| if r.running && !self.over() {
                super::publish(&mut r.tells, tells);
                (r.ran, r.acts) = (ran, acts);
                r.frames += 1;
            });
            let now = Instant::now();
            if now >= until && (self.body.settled() || now >= until + Duration::from_millis(700)) { self.rested = true; return Ok(()); }
        }
    }
    pub fn look(&mut self) -> Result<(), String> {
        let picture = self.body.hands.frame(super::SIDE)?;
        self.body.size = (picture.w as f64, picture.h as f64);
        self.scene.see(picture, self.begun.elapsed().as_secs_f64());
        self.still.note(self.scene.moves());
        self.spy();
        self.shared.show(self.scene, self.body, self.still);
        Ok(())
    }
}

impl Wired<'_> {
    /// Rules of its own come too late for rings that close on targets, and not every model sees what they are: then
    /// it is told so, once.
    fn spy(&mut self) {
        if self.read.told { return; }
        if !self.read.spying { (self.read.spying, self.read.spy) = (true, super::rings::Rings::of([0, 0, usize::MAX, usize::MAX])); }
        let t = self.begun.elapsed().as_secs_f64();
        self.read.spy.see(&self.scene.now, t);
        self.read.met += self.read.spy.met(t);
        if self.read.met < 3 { return; }
        (self.read.told, self.read.spy) = (true, Default::default());
        self.note("Rings close on targets here. Only rings(0, 0, W, H) presses them in time: write a reflex with it".into());
    }
    /// Words that were clicked a moment ago, and are to be clicked once more.
    fn again(&self, what: Option<&Value>, at: (f64, f64)) -> bool {
        what.is_some_and(|v| matches!(v, Value::Object(_)) && matches!(v.get("text"), Value::Str(_)))
            && self.still.last.is_some_and(|(p, t)| (p.0 - at.0).hypot(p.1 - at.1) < 14. && t.elapsed().as_secs_f64() < 2.5)
    }
    /// Did they go with the first click? They were read from a picture that is older than what came of it, and a click
    /// there now would go to whatever is shown next.
    fn went(&mut self, at: Option<(f64, f64)>) -> Result<bool, String> { self.look()?; Ok(at.is_some_and(|at| bare(&self.scene.now, at))) }
    /// A program that clicks on and on where nothing comes of it: the game is over, or that is no button. Where only
    /// something beside it moves by itself, an advert or a clock, it takes longer to be sure.
    fn vain(&mut self, at: (f64, f64)) -> Result<(), String> {
        let now = self.scene.now.clone();
        if let Some(v) = self.still.vain.as_mut().filter(|v| (v.at.0 - at.0).hypot(v.at.1 - at.1) < 14.) {
            let secs = v.since.elapsed().as_secs_f64();
            if self.scene.calm.stir() + 0.05 >= secs && super::calm::there(&v.was, &now, at) {
                v.clicks += 1;
                if v.clicks > 3 && secs > 1. && self.still.since.is_some_and(|s| s.elapsed().as_secs_f64() + 0.05 >= secs) || v.clicks > 5 && secs > 12. {
                    self.still.vain = None;
                    return Err(format!("it clicked {:.0},{:.0} again and again and nothing changed: it is over, or there is nothing to click. Look at the picture, and take the result if it shows one", at.0, at.1));
                }
                return Ok(());
            }
        }
        self.still.vain = Some(Vain { at, was: now, since: Instant::now(), clicks: 1 });
        Ok(())
    }
}
impl Host for Wired<'_> {
    fn has(&self, name: &str) -> bool { NAMES.contains(&name) }
    fn rested(&mut self) -> bool { std::mem::take(&mut self.rested) }
    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, String> {
        let dims = self.dims();
        let word = |i: usize| args.get(i).map(Value::text).unwrap_or_default();
        // A thing that was found stands for its middle: click(spot("Next")).
        let place = args.first().filter(|v| matches!(v, Value::Object(_))).map(|v| (v.get("x").num(), v.get("y").num())).filter(|p| p.0.is_finite() && p.1.is_finite());
        if matches!(name, "click" | "move" | "down" | "aim") && matches!(args.first(), Some(Value::Null | Value::Undefined)) { return Err(format!("{name} got nothing: what it should go to was not found. Look whether it is there first")); }
        let at = |i: usize| place.filter(|_| i == 0).or_else(|| number(args, i).zip(number(args, i + 1)));
        let right = args.iter().any(|a| matches!(a, Value::Str(s) if s.eq_ignore_ascii_case("right")));
        let none = Ok(Value::Undefined);
        // A click that has to be left out is said once, and the program goes on.
        macro_rules! may { ($e:expr) => { match $e { Err(e) if e.starts_with("the click") => { self.note(e); } r => r? } } }
        match name {
            "W" => return Ok(Value::Num(dims.0)),
            "H" => return Ok(Value::Num(dims.1)),
            "time" => return Ok(Value::Num(self.since.elapsed().as_secs_f64())),
            "still" => return Ok(Value::Num(self.still.secs())),
            "things" => return Ok(Value::list(self.scene.things_in(area(args, 0, dims)).iter().map(thing).collect())),
            "objects" => return Ok(Value::list(super::flash::objects(&self.scene.now, area(args, 0, dims)).iter().take(64).map(|b| object(b.x, b.y, b.area, b.size, None, (0., 0.))).collect())),
            "flashes" => {
                let quiet = number(args, 4).unwrap_or(0.7).clamp(0.2, 5.);
                return Ok(Value::list(self.flashes(area(args, 0, dims), quiet)?.iter().map(|f| object(f.x, f.y, f.area, f.area[2] * f.area[3], None, (0., 0.))).collect()));
            }
            "rings" => {
                let quiet = number(args, 4).unwrap_or(5.).clamp(0.5, 30.);
                return Ok(Value::Num(self.rings(area(args, 0, dims), quiet)? as f64));
            }
            "press" => {
                let again = at(0).is_some_and(|to| self.again(args.first(), to));
                if again && self.went(at(0))? { return Ok(Value::Num(0.)); }
                let list: Vec<(f64, f64)> = match args.first() {
                    Some(l @ Value::List(_)) => l.items().iter().flat_map(whats).filter_map(|w| if let What::Place(x, y) = w { Some((x, y)) } else { None }).collect(),
                    _ => at(0).into_iter().collect(),
                };
                let (mut done, alone) = (0, list.len() == 1);
                let mut own: Vec<((f64, f64), Instant)> = vec![];
                for to in list {
                    // The same place again: what the last press lit up there has to be gone, else it hides this one.
                    let was = own.iter().rev().find(|o| (o.0.0 - to.0).hypot(o.0.1 - to.1) < 12.).map_or(1., |o| o.1.elapsed().as_secs_f64());
                    if was < 0.45 { self.rest(0.45 - was)?; }
                    if !self.press_sure(to, again)? { break; }
                    self.still.last = Some((to, Instant::now()));
                    own.push((to, Instant::now()));
                    done += 1;
                }
                // A button shows at once that it is pressed; what it brings comes a moment later.
                if alone && done == 1 { self.rest(0.15)?; }
                return Ok(Value::Num(done as f64));
            }
            "blobs" | "find" => {
                let is = scene::of_colour(&word(0));
                let list = super::eyes::blobs(&self.scene.now, area(args, 1, dims), is, 12, true);
                let mut all = list.iter().map(|b| object(b.x, b.y, b.area, b.size, None, (0., 0.)));
                return Ok(if name == "find" { all.next().unwrap_or(Value::Null) } else { Value::list(all.collect()) });
            }
            "text" | "words" | "spot" => {
                let from = usize::from(name == "spot");
                let big = self.body.hands.as_mut();
                let lines = self.read.of(&self.scene.now, area(args, from, dims), || big.frame(super::SHARP))?;
                return Ok(match name {
                    "text" => Value::str(&lines.iter().map(|l| l.0.as_str()).collect::<Vec<_>>().join(" ")),
                    "words" => Value::list(lines.iter().map(line).collect()),
                    _ => spot(&lines, &word(0)).as_ref().map_or(Value::Null, line),
                });
            }
            "write" => {
                let text = word(0);
                // The field came up a moment ago: the page is looked at once more for it.
                if !self.body.writes {
                    self.shared.wants.store(true, std::sync::atomic::Ordering::SeqCst);
                    let from = Instant::now();
                    while !self.body.writes && from.elapsed().as_secs_f64() < 2. && self.shared.wants.load(std::sync::atomic::Ordering::SeqCst) { self.rest(0.02)?; }
                    self.shared.rule(self.body);
                }
                self.body.write(&text)?;
            }
            "pilot" => {
                let setup = setup(args.first().ok_or("pilot needs {me: ..., keys: [...]}")?, dims)?;
                match self.pilot { Some(p) if p.setup == setup => {} Some(p) => p.change(setup), None => *self.pilot = Some(Pilot::new(setup)) }
                let (at, still) = (self.begun.elapsed().as_secs_f64(), self.still.secs());
                let todo = self.pilot.as_mut().map(|p| p.frame(self.scene.things(), dims, at, still)).unwrap_or_default();
                if self.pilot.as_ref().is_some_and(|p| p.lost(at)) { return Err(format!("the pilot finds nothing at the place given as me ({}): take one from the list of things", args[0].get("me").text())); }
                for d in todo { match d {
                    Do::Press(k, secs) => may!(self.body.press(&k, Some(secs))),
                    // Only for a moment: said again with every picture as long as it holds.
                    Do::Hold(k) => may!(self.body.press(&k, Some(0.2))),
                    Do::Release(k) => self.body.release(Some(&k))?,
                    // What follows the mouse follows a finger only while that is on the glass.
                    Do::Mouse(x, y) if self.body.hands.touch() && self.body.lifted() => may!(self.body.down(Some((x, y)), false, None)),
                    Do::Mouse(x, y) => self.body.go((x, y))?,
                    Do::Click => may!(self.body.click(Some((dims.0 / 2., dims.1 / 2.)), false)),
                } }
            }
            "board" => {
                let count = |i: usize| number(args, i).filter(|n| (3. ..=20.).contains(n)).map(|n| n as usize);
                let Some((columns, rows)) = count(4).zip(count(5)) else { return Err("board needs a place and the numbers of columns and rows".into()) };
                let board = super::table::Table { area: area(args, 0, dims), columns, rows }.read(&self.scene.now);
                return Ok(board.map_or(Value::Null, |b| Value::list(b.iter().map(|r| Value::list(r.iter().map(|c| Value::str(&c.to_string())).collect())).collect())));
            }
            "grid" => {
                let count = |i: usize| number(args, i).filter(|n| *n >= 1.).map(|n| n.min(100.) as usize);
                let board = self.scene.grid(area(args, 0, dims), count(4).zip(count(5)));
                return Ok(Value::list(board.iter().map(|r| Value::list(r.iter().map(|c| Value::str(c)).collect())).collect()));
            }
            "way" => {
                let board: Vec<Vec<String>> = args.first().map(Value::items).unwrap_or_default().iter().map(|r| r.items().iter().map(Value::text).collect()).collect();
                let cell = |i: usize| args.get(i).map(Value::items).filter(|c| c.len() == 2).map(|c| (c[0].num(), c[1].num())).filter(|c| c.0 >= 0. && c.1 >= 0.).map(|c| (c.0 as usize, c.1 as usize));
                let named = |i: usize| match args.get(i) { Some(Value::Str(s)) => Some(s.trim().to_lowercase()), _ => None };
                let free: Vec<String> = match args.get(3) { Some(Value::Str(s)) => s.split(',').map(|s| s.trim().to_string()).collect(), Some(v) => v.items().iter().map(Value::text).collect(), None => vec![] };
                let from = match named(1) { Some(c) => self.scene.newest(&c), None => Some(cell(1).ok_or("way needs a start, a colour or a cell: way(g, \"blue\", \"red\", [\"green\"])")?) };
                let Some(from) = from else { return Ok(Value::list(vec![])) };
                let (goal, colour) = (cell(2), named(2));
                let to = |c: (usize, usize)| Some(c) == goal || colour.as_ref().is_some_and(|n| board.get(c.1).and_then(|r| r.get(c.0)) == Some(n));
                return Ok(Value::list(scene::way(&board, from, &to, &free).into_iter().map(Value::str).collect()));
            }
            "eta" => return Ok(Value::Num(self.scene.eta(area(args, 0, dims), side(args)))),
            "ahead" => return Ok(Value::Num(self.scene.ahead(area(args, 0, dims), side(args)).map_or(f64::INFINITY, |d| d as f64))),
            "changed" => return Ok(Value::Num(self.scene.changed(area(args, 0, dims)))),
            "color" | "colour" => {
                let (x, y) = at(0).ok_or("color needs a place: color(x, y)")?;
                if dims.0 < 1. || dims.1 < 1. { return Ok(Value::str("#000000")); }
                let [x, y] = [x.clamp(0., dims.0 - 1.) as usize, y.clamp(0., dims.1 - 1.) as usize];
                return Ok(Value::str(&scene::hex(super::eyes::pixel(&self.scene.now, x, y))));
            }
            "tap" => match number(args, 1) { Some(secs) if secs > 0.06 => may!(self.body.press(&word(0), Some(secs))), _ => may!(self.body.tap(&word(0))) },
            "hold" => may!(self.body.press(&word(0), number(args, 1))),
            "release" => self.body.release(args.first().map(Value::text).as_deref())?,
            "move" => if let Some(to) = at(0) { self.body.go(to)? },
            "click" => {
                if at(0).is_some_and(|to| self.again(args.first(), to)) && self.went(at(0))? { return none; }
                if let Some(at) = at(0) { self.vain(at)?; self.still.last = Some((at, Instant::now())); }
                may!(self.body.click(at(0), right))
            }
            "down" => may!(self.body.down(at(0), right, None)),
            "up" => self.body.up()?,
            "turn" => self.body.turn(number(args, 0).unwrap_or(0.), number(args, 1).unwrap_or(0.))?,
            "aim" => { let to = at(0).ok_or("aim needs a place: aim(x, y)")?; super::aim(self, to)?; }
            "go" | "mine" | "use" => {
                let to = at(0).ok_or("this needs a place: go(x, y), mine(x, y, 3), use(x, y)")?;
                let says = match name { "go" => self.go_to(to, None, number(args, 2).unwrap_or(20.).clamp(0.5, 60.)), "mine" => self.mine(to, None, number(args, 2).unwrap_or(1.).clamp(1., 64.) as usize), _ => self.use_at(to, None) }?;
                self.note(says);
            }
            "wheel" => self.body.hands.wheel(number(args, 0).unwrap_or(1.).clamp(-20., 20.) as i32)?,
            "wait" => self.rest(number(args, 0).unwrap_or(0.))?,
            "tell" | "log" => { let text = args.iter().map(Value::text).collect::<Vec<_>>().join(" "); self.note(text); }
            _ => return Err(format!("nothing is called {name}")),
        }
        none
    }
}
impl Wired<'_> {
    fn note(&mut self, text: String) {
        let text = crate::engine::session::clip(&text, 120);
        if !self.tells.contains(&text) { self.tells.push(text); }
        if self.tells.len() > 12 { self.tells.remove(0); }
    }
    /// Look on until what lights up here has done so, and tell what it was.
    fn flashes(&mut self, area: Area, quiet: f64) -> Result<Vec<super::flash::Flash>, String> {
        let begun = Instant::now();
        let mut all = super::flash::Flashes::of(area);
        loop {
            let t = begun.elapsed().as_secs_f64();
            all.see(&self.scene.now, t);
            if let Some(found) = all.over(t, quiet) {
                if !found.is_empty() { return Ok(found); }
            }
            if t > 25. || t > 4. && self.still.secs() > 4. { return Ok(vec![]); }
            self.rest(0.01)?;
        }
    }
    /// Press each target at the moment its ring meets it, and hold and follow what slides away then. How long it takes
    /// until a press shows in a picture is measured as it goes, and made up for. Ends when no ring came for a while.
    fn rings(&mut self, area: Area, quiet: f64) -> Result<usize, String> {
        let mut eye = super::rings::Rings::of(area);
        // How large targets are here, and how long a press takes: known from the time before.
        self.read.told = true;
        (eye.sizes, eye.paces) = (std::mem::take(&mut self.read.rings.0), std::mem::take(&mut self.read.rings.2));
        let lags = std::mem::take(&mut self.read.rings.1);
        let done = self.ring_after_ring(&mut eye, area, lags, quiet);
        (self.read.rings.0, self.read.rings.2) = (std::mem::take(&mut eye.sizes), std::mem::take(&mut eye.paces));
        done
    }
    fn ring_after_ring(&mut self, eye: &mut super::rings::Rings, area: Area, mut lags: [Vec<f64>; 2], quiet: f64) -> Result<usize, String> {
        // How long until a picture shows what the hands did. Many games draw a pointer of their own, and that tells it
        // best: a target may go by itself just when it is pressed.
        let median = |all: &[Vec<f64>; 2]| {
            let mut l = if all[0].len() > 2 { all[0].clone() } else { all[1].clone() };
            l.sort_by(f64::total_cmp);
            l.get(l.len() / 2).map_or(0.045, |l| (l - 0.008).clamp(0.01, 0.2))
        };
        let mut went: Option<(f64, (f64, f64))> = None;
        let begun = self.begun;
        let now = || begun.elapsed().as_secs_f64();
        let (mut hits, mut late) = (0, median(&lags));
        let mut busy = now();
        // How it looks here while nothing is to be done, and since when something large stands in the middle that has
        // no ring to go by: a wheel, to be turned as long as it is there.
        let middle = (area[0] as f64 + area[2] as f64 / 2., area[1] as f64 + area[3] as f64 / 2.);
        let wide = area[3] as f64 * 0.2;
        let (mut plain, mut wheel) = (None::<Arc<Rgb>>, 0.);
        // What was pressed: when, where, whether that has shown yet, and what slid since.
        struct Held { still: bool, at: f64, x: f64, y: f64, shown: bool, slid: Option<(f64, (f64, f64), (f64, f64))> }
        let mut held: Option<Held> = None;
        loop {
            self.rest(0.004)?;
            let t = now();
            let new = eye.see(&self.scene.now, t);
            let usual = eye.usual();
            let size = usual.unwrap_or(40.);
            if eye.all.iter().any(|r| r.due(usual).is_some()) { busy = t; }
            if t - busy > quiet { self.body.release(None)?; self.read.rings.1 = lags; return Ok(hits); }
            // The next one, by its own time.
            let next = eye.all.iter().enumerate().filter(|(_, r)| !r.done).filter_map(|(i, r)| Some((i, r.due(usual)? - late))).filter(|n| n.1 > t - 0.1).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((at, to)) = went.filter(|_| new) {
                let seen = eye.stir(to, 6.) > 0.3;
                if seen { lags[0].push(t - at); if lags[0].len() > 15 { lags[0].remove(0); } late = median(&lags); }
                if seen || t - at > 0.2 { went = None; }
            }
            if let Some(h) = held.as_mut().filter(|_| new) {
                if !h.shown && h.still && t - h.at > 0.008 && t - h.at < 0.3 && eye.stir((h.x, h.y), size * 0.8) > 0.3 {
                    h.shown = true;
                    lags[1].push(t - h.at);
                    if lags[1].len() > 15 { lags[1].remove(0); }
                    late = median(&lags);
                }
                let from = h.slid.map_or((h.x, h.y), |s| s.1);
                if let Some(p) = eye.slides(from, size) {
                    let far = (p.0 - from.0).hypot(p.1 - from.1);
                    let way = h.slid.map_or((0., 0.), |s| { let d = (t - s.0).max(0.008); let k = 0.4; (s.2.0 * (1. - k) + (p.0 - from.0) / d * k, s.2.1 * (1. - k) + (p.1 - from.1) / d * k) });
                    if h.slid.is_some() || far > 1.5 { h.slid = Some((t, p, way)); self.body.go((p.0 + way.0 * late, p.1 + way.1 * late))?; }
                }
                let still = h.slid.map_or(t - h.at > 0.2, |s| t - s.0 > 0.12);
                if still { self.body.up()?; held = None; }
            }
            let soon = next.is_some_and(|n| n.1 - t < 0.13);
            if hits > 2 && held.is_none() && !soon && !eye.all.iter().any(|r| r.due(usual).is_some_and(|d| d < t + 0.13)) {
                let other = plain.as_ref().map_or(0., |p| apart(p, &self.scene.now, middle, wide));
                if other > 0.35 && t - busy > 0.3 {
                    if wheel == 0. { wheel = t; }
                    // Six times around in a second, held down.
                    for _ in 0..2 {
                        let a = (now() - wheel) * 6. * std::f64::consts::TAU;
                        let to = (middle.0 + a.cos() * wide * 0.6, middle.1 + a.sin() * wide * 0.6);
                        self.body.go(to)?;
                        if self.body.holding().is_empty() { match self.body.down(None, false, None) { Err(e) if e.starts_with("the click") => self.note(e), r => r? } }
                        self.body.sleep(Instant::now() + Duration::from_millis(5))?;
                    }
                    if t - wheel < 15. { continue; }
                }
            }
            if wheel > 0. { wheel = 0.; self.body.up()?; went = None; busy = t; }
            let Some((i, due)) = next else { continue };
            // Free for the next one a moment before it.
            if held.as_ref().is_some_and(|h| due - t < 0.07 && t - h.at > 0.03) { self.body.up()?; held = None; }
            if held.is_some() { continue; }
            let to = eye.place(&eye.all[i]);
            if (self.body.at.0 - to.0).hypot(self.body.at.1 - to.1) > 2. {
                let far = (self.body.at.0 - to.0).hypot(self.body.at.1 - to.1) > 50. && eye.stir(to, 6.) < 0.02;
                self.body.go(to)?;
                went = far.then(|| (now(), to));
            }
            if due - t > 0.022 { continue; }
            let calm = eye.stir(to, size * 0.8) < 0.08;
            self.body.sleep(begun + Duration::from_secs_f64(due.max(0.)))?;
            match self.body.down(Some(to), false, None) { Err(e) if e.starts_with("the click") => self.note(e), r => r? }
            // Whatever else was seen at this place is the same one, unless its time is much later.
            for r in &mut eye.all { let p = (r.x + area[0] as f64, r.y + area[1] as f64); if (p.0 - to.0).hypot(p.1 - to.1) < size * 0.6 && r.due(usual).map_or(r.now() < size * 1.25, |d| d - late < due + 0.07) { r.done = true; } }
            if let Some(v) = eye.all[i].speed() { eye.paces.push(v); if eye.paces.len() > 25 { eye.paces.remove(0); } }
            hits += 1;
            plain = Some(self.scene.now.clone());
            held = Some(Held { still: calm, at: now(), x: to.0, y: to.1, shown: false, slid: None });
        }
    }
    /// A click that counts only when something came of it there. Many games take none while they still show
    /// something: then once more, a moment later. False when nothing ever came of it.
    fn press_sure(&mut self, to: (f64, f64), again: bool) -> Result<bool, String> {
        for round in 0..9 {
            if again && round > 0 && bare(&self.scene.now, to) { return Ok(true); }
            let before = self.scene.now.clone();
            match self.body.click(Some(to), false) { Err(e) if e.starts_with("the click") => { self.note(e); return Ok(false); } r => r? }
            let from = Instant::now();
            while from.elapsed().as_secs_f64() < if round == 0 { 0.3 } else { 0.4 } {
                self.rest(0.01)?;
                if came(&before, &self.scene.now, to) { return Ok(true); }
            }
        }
        self.note(format!("press: nothing came of a click at {:.0},{:.0}", to.0, to.1));
        Ok(false)
    }
}
/// Nothing but one colour around this place.
fn bare(a: &Rgb, (x, y): (f64, f64)) -> bool {
    let (l, t) = ((x - 26.).max(0.) as usize, (y - 26.).max(0.) as usize);
    let (r, d) = ((l + 52).min(a.w), (t + 52).min(a.h));
    if l >= r || t >= d { return false; }
    let one = (t * a.w + l) * 3;
    let (mut other, mut all) = (0, 0);
    for j in (t..d).step_by(2) { for i in (l..r).step_by(2) { all += 1; let k = (j * a.w + i) * 3; other += usize::from((0..3).map(|c| a.px[k + c].abs_diff(a.px[one + c]) as u32).sum::<u32>() > 48); } }
    other * 50 < all
}
/// Which share of a disc looks otherwise in another picture.
fn apart(a: &Rgb, b: &Rgb, (x, y): (f64, f64), size: f64) -> f64 {
    if (a.w, a.h) != (b.w, b.h) { return 0.; }
    let (l, t) = ((x - size).max(0.) as usize, (y - size).max(0.) as usize);
    let (r, d) = (((x + size) as usize).min(a.w), ((y + size) as usize).min(a.h));
    let (mut other, mut all) = (0, 0);
    for j in (t..d).step_by(4) { for i in (l..r).step_by(4) {
        if (i as f64 - x).hypot(j as f64 - y) > size { continue; }
        all += 1;
        let k = (j * a.w + i) * 3;
        other += usize::from((0..3).map(|c| a.px[k + c].abs_diff(b.px[k + c]) as u32).sum::<u32>() > 48);
    } }
    other as f64 / all.max(1) as f64
}
/// Does it look otherwise around this place?
fn came(a: &Rgb, b: &Rgb, (x, y): (f64, f64)) -> bool {
    if (a.w, a.h) != (b.w, b.h) { return true; }
    let (l, t) = ((x - 26.).max(0.) as usize, (y - 26.).max(0.) as usize);
    let (r, d) = ((l + 52).min(a.w), (t + 52).min(a.h));
    let (mut other, mut all) = (0, 0);
    for j in (t..d).step_by(2) { for i in (l..r).step_by(2) { all += 1; let k = (j * a.w + i) * 3; other += usize::from((0..3).map(|c| a.px[k + c].abs_diff(b.px[k + c]) as u32).sum::<u32>() > 48); } }
    other * 25 > all
}
