use super::*;
use crate::platform::{Mouse, Point};

/// A pretend game: boxes come from the right, and one on the left jumps when space goes down.
struct World {
    log: Vec<(f64, String)>,
    block: Option<(mpsc::Sender<()>,mpsc::Receiver<()>)>,
    begun: Instant,
    jumped: Option<Instant>,
    crashed: bool,
    down: Vec<String>,
    gone: Option<&'static str>,
    kind: Kind,
    paddle: f64,
    view: (f64, f64),
    /// The tile that lights up from a press, and since when.
    lit: Option<(usize, Instant)>,
}
#[derive(PartialEq)]
enum Kind { Runner, Still, Paddle, Around, Tiles, Button }
#[derive(Clone)]
struct Stage(Arc<Mutex<World>>);
const PLACE: [f64; 4] = [100., 50., 960., 600.];

fn stage(kind: Kind) -> Stage {
    Stage(Arc::new(Mutex::new(World { log: vec![], block: None, begun: Instant::now(), jumped: None, crashed: false, down: vec![], gone: None, kind, paddle: 250., view: (0., 0.), lit: None })))
}
fn speckle(x: i64, y: i64) -> u8 {
    let n = ((x.div_euclid(6) * 7919) ^ (y.div_euclid(6) * 104_729)) as u32;
    (n.wrapping_mul(2_654_435_761) >> 24) as u8
}
impl World {
    fn note(&mut self, what: String) { let t = self.begun.elapsed().as_secs_f64(); self.log.push((t, what)); }
    fn picture(&mut self) -> Rgb {
        let (w, h) = (480usize, 300usize);
        if self.kind == Kind::Around {
            let (l, t) = (self.view.0.round() as i64, self.view.1.round() as i64);
            let px = (0..w * h).flat_map(|i| { let v = speckle((i % w) as i64 + l, (i / w) as i64 + t); [v; 3] }).collect();
            return Rgb { w, h, px };
        }
        let mut px: Vec<u8> = (0..w * h).flat_map(|i| if i / w >= 250 { [80, 80, 80] } else { [235, 240, 245] }).collect();
        let mut put = |x: f64, y: f64, bw: usize, bh: usize, c: [u8; 3]| for j in 0..bh { for i in 0..bw {
            let (a, b) = (x as i64 + i as i64, y as i64 + j as i64);
            if (0..w as i64).contains(&a) && (0..h as i64).contains(&b) { px[(b as usize * w + a as usize) * 3..][..3].copy_from_slice(&c); }
        } };
        match self.kind {
            Kind::Runner => {
                let t = self.begun.elapsed().as_secs_f64();
                let up = self.jumped.map_or(0., |j| { let s = j.elapsed().as_secs_f64() / 0.55; if s < 1. { 90. * 4. * s * (1. - s) } else { 0. } });
                put(60., 220. - up, 24, 30, [230, 120, 30]);
                for k in 0..20 {
                    let x = 520. + 420. * k as f64 - 330. * t;
                    if x < 480. && x > -20. { put(x, 222., 16, 28, [30, 130, 50]); }
                    if x < 84. && x + 16. > 60. && up < 28. { self.crashed = true; }
                }
            }
            // Three tiles. The third, the first and the third again light up, half a second each; a press lights one, too.
            Kind::Tiles => {
                let t = self.begun.elapsed().as_secs_f64();
                let shown = [(0.8, 2), (1.3, 0), (1.8, 2)].iter().find(|s| (s.0..s.0 + 0.4).contains(&t)).map(|s| s.1);
                let own = self.lit.filter(|l| l.1.elapsed().as_secs_f64() < 0.2).map(|l| l.0);
                for k in 0..3 { put(60. + 130. * k as f64, 90., 100, 100, if shown == Some(k) || own == Some(k) { [255, 255, 255] } else { [30, 80, 170] }); }
            }
            Kind::Paddle => { put(20., self.paddle * 0.5, 10, 60, [40, 70, 220]); put(450., 100., 10, 60, [40, 70, 220]); }
            Kind::Button => if self.lit.is_none_or(|l| l.1.elapsed().as_secs_f64() < 0.1) { put(200., 130., 80, 40, [30, 80, 170]); put(225., 146., 30, 8, [255, 255, 255]); },
            _ => put(200., 100., 40, 40, [200, 40, 40]),
        }
        Rgb { w, h, px }
    }
}
impl Hands for Stage {
    fn place(&self) -> [f64; 4] { PLACE }
    fn frame(&mut self, _: usize) -> Result<Rgb> {
        let mut world = self.0.lock().unwrap();
        if let Some((entered,resume)) = world.block.take() {
            entered.send(()).unwrap();
            let _ = resume.recv_timeout(Duration::from_secs(3));
        }
        Ok(world.picture())
    }
    fn key(&mut self, key: &str, down: bool) -> Result<()> {
        let mut w = self.0.lock().unwrap();
        w.note(format!("{} {key}", if down { "down" } else { "up" }));
        if down { w.down.push(key.into()); } else { w.down.retain(|k| k != key); }
        if down && key == "space" && w.jumped.is_none_or(|j| j.elapsed().as_secs_f64() > 0.55) { w.jumped = Some(Instant::now()); }
        if down && key == "s" { w.paddle += 80.; }
        Ok(())
    }
    fn mouse(&mut self, what: Mouse, right: bool, at: Point) -> Result<()> {
        let mut w = self.0.lock().unwrap();
        if !matches!(what, Mouse::Move | Mouse::Drag) || w.kind == Kind::Still { w.note(format!("{what:?}{} {:.0},{:.0}", if right { " right" } else { "" }, at.0, at.1)); }
        // For a while after they have been shown it takes no press.
        if w.kind == Kind::Tiles && what == Mouse::Down && w.begun.elapsed().as_secs_f64() > 3.4 {
            let k = ((at.0 - PLACE[0]) / 2. - 60.) / 130.;
            if (0. ..3.).contains(&k) { w.note(format!("took {}", k as usize)); w.lit = Some((k as usize, Instant::now())); }
        }
        if w.kind == Kind::Button && what == Mouse::Down && w.lit.is_none() { w.lit = Some((0, Instant::now())); }
        Ok(())
    }
    fn turn(&mut self, dx: i32, dy: i32) -> Result<()> { let mut w = self.0.lock().unwrap(); w.view.0 += dx as f64 * 0.3; w.view.1 += dy as f64 * 0.3; Ok(()) }
    fn wheel(&mut self, n: i32) -> Result<()> { self.0.lock().unwrap().note(format!("wheel {n}")); Ok(()) }
    fn free(&mut self) -> Result<()> { self.0.lock().unwrap().gone.map_or(Ok(()), |g| Err(g.into())) }
}
impl Stage {
    fn live(&self) -> Live { Live::start(Box::new(self.clone()), vec![], true) }
    fn log(&self) -> Vec<String> { self.0.lock().unwrap().log.iter().map(|l| l.1.clone()).collect() }
}
fn until(live: &Live, most: f64, ok: impl Fn(&Report) -> bool) -> Report {
    let begun = Instant::now();
    loop {
        let r = live.report();
        if ok(&r) { return r; }
        assert!(begun.elapsed().as_secs_f64() < most, "waited too long: {:?}", (r.name, r.running, r.fault, r.tells, r.gone, r.left));
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn nap(secs: f64) { std::thread::sleep(Duration::from_secs_f64(secs)); }

#[test]
fn a_program_does_on_time_what_no_reply_could() {
    let (idle, played) = (stage(Kind::Runner), stage(Kind::Runner));
    let (a, b) = (idle.live(), played.live());
    b.program("jump", "function frame(t) { if (eta(90, 215, 380, 30, \"left\") < 0.16) tap(\"space\") }");
    nap(4.2);
    let r = b.report();
    drop((a, b));
    assert!(idle.0.lock().unwrap().crashed);
    let jumps = played.log().iter().filter(|l| *l == "down space").count();
    assert!(!played.0.lock().unwrap().crashed && jumps >= 3, "{jumps} {:?} {:?}", r.fault, r.tells);
    assert!(r.frames > 80 && r.running && r.acts["tap space"] == jumps, "{r:?}");
}
#[test]
fn nothing_stays_down_when_it_ends() {
    for how in 0..4 {
        let s = stage(Kind::Still);
        let live = s.live();
        live.program("run", "function frame(t) { hold('right'); down(100, 100) }");
        until(&live, 2., |r| r.held.len() == 2);
        match how {
            0 => live.halt(),
            1 => live.program("other", "function frame(t) { }"),
            2 => s.0.lock().unwrap().gone = Some("You took over"),
            _ => {}
        }
        if how < 3 { nap(0.15); } else { drop(live); }
        let log = s.log();
        assert!(log.contains(&"up right".into()) && log.iter().any(|l| l.starts_with("Up ")), "{how}: {log:?}");
        assert!(s.0.lock().unwrap().down.is_empty());
    }
}
#[test]
fn it_lets_go_when_the_person_takes_over() {
    let s = stage(Kind::Still);
    let live = s.live();
    live.program("tap", "function frame(t) { tap('a') }");
    until(&live, 2., |r| r.frames > 5);
    s.0.lock().unwrap().gone = Some("You took over");
    let r = until(&live, 1., |r| r.gone.is_some());
    assert_eq!(r.gone.as_deref(), Some("You took over"));
    let sent = s.log().len();
    live.act(Act::Tap("b".into()), None);
    live.program("again", "tap('c')");
    nap(0.1);
    assert_eq!(s.log().len(), sent, "nothing more is sent");
}
#[test]
fn controls_of_the_page_are_left_alone() {
    let s = stage(Kind::Still);
    // The whole picture is 480 pixels wide and 960 points: 100,100 is 301,251 on the screen.
    let live = Live::start(Box::new(s.clone()), vec![[290., 240., 40., 30.]], true);
    live.program("click", "click(100, 100); wait(0.1); click(200, 100); wait(0.1)");
    let r = until(&live, 2., |r| r.finished);
    let log = s.log();
    assert_eq!(log.iter().filter(|l| l.starts_with("Down")).collect::<Vec<_>>(), ["Down 501,251"], "{log:?}");
    assert!(r.tells[0].starts_with("the click at 100,100 was left out"), "{:?}", r.tells);
    for bad in ["cmd", "tab", "ctrl", "f4", "hyper"] {
        live.program("key", &format!("tap('{bad}')"));
        let r = until(&live, 1., |r| r.fault.is_some());
        assert!(r.fault.unwrap().starts_with("line 1: "), "{bad}");
    }
}
#[test]
fn a_list_of_what_to_do_runs_in_its_order_and_time() {
    let s = stage(Kind::Still);
    let live = s.live();
    live.program("moves", "for (let i = 0; i < 2; i++) { tap('a'); wait(0.1) }\nhold('d', 0.1); wait(0.2)\nif (find('red')) tell('red at ' + Math.round(find('red').x))");
    let r = until(&live, 3., |r| r.finished);
    assert_eq!(s.log(), ["down a", "up a", "down a", "up a", "down d", "up d"]);
    assert_eq!((r.tells, r.running), (vec!["red at 220".to_string()], false));
    // Asked for one by one: what is held goes on while the next ones run.
    s.0.lock().unwrap().log.clear();
    for a in [Act::Hold("w".into(), Some(0.4)), Act::Wait(0.1), Act::Tap("space".into()), Act::Click { x: 10., y: 10., right: true }] { live.act(a, None); }
    let r = live.report();
    assert!(r.left < 0.5);
    // A busy computer may take a little longer over it.
    for _ in 0..150 { if s.log().iter().any(|l| l == "up w") { break; } nap(0.02); }
    let log = s.log();
    let at = |what: &str| log.iter().position(|l| l.starts_with(what)).unwrap_or_else(|| panic!("{what} in {log:?}"));
    assert!(at("down w") < at("down space") && at("up space") < at("up w") && at("Down right") < at("up w"));
}
#[test]
fn a_mistake_in_it_is_told_with_its_line() {
    let s = stage(Kind::Still);
    let live = s.live();
    live.program("bad", "let a = 1\nfunction frame(t) {\n  jump()\n}");
    let r = until(&live, 1., |r| r.fault.is_some());
    assert_eq!((r.fault.as_deref(), r.running), (Some("line 3: nothing is called jump"), false));
    live.program("bad", "function frame(t) {");
    assert!(until(&live, 1., |r| r.fault.is_some()).fault.unwrap().starts_with("line 1"));
    // One that never ends is stopped, and the hands are free again.
    live.program("loop", "function frame(t) { while (true) {} }");
    assert!(until(&live, 3., |r| r.fault.is_some()).fault.unwrap().contains("too long"));
    live.program("waits", "while (true) { tap('a'); wait(0.02) }");
    nap(0.3);
    assert!(live.report().running, "time that passes is no work");
    live.program("next", "tap('b')");
    until(&live, 1., |r| r.finished);
}
#[test]
fn a_place_comes_to_the_middle() {
    let s = stage(Kind::Around);
    let live = s.live();
    until(&live, 1., |r| r.picture.is_some());
    // Seen at 380,110: 140 to the right of the middle and 40 above it. A point turns the view by 0.3.
    for (x, y) in [(380., 110.), (140., 200.)] {
        let was = s.0.lock().unwrap().view;
        live.act(Act::Aim(x, y), None);
        nap(0.9);
        let now = s.0.lock().unwrap().view;
        assert!((now.0 - was.0 - (x - 240.)).abs() < 8. && (now.1 - was.1 - (y - 150.)).abs() < 8., "{was:?} {now:?}");
    }
}
#[test]
fn it_finds_out_which_key_moves_what() {
    let s = stage(Kind::Paddle);
    let live = s.live();
    until(&live, 1., |r| r.picture.is_some());
    live.probe();
    live.facts();
    let r = until(&live, 6., |r| r.probe.is_some() && r.facts.is_some());
    let probe = r.probe.unwrap();
    assert!(probe.lines().any(|l| l.starts_with("s moves down: blue")) && !probe.contains("mouse"), "{probe}");
    assert_eq!(r.facts.unwrap().lines().count(), 2);
}
#[test]
fn rounds_are_counted_from_start_to_standstill() {
    let s = stage(Kind::Still);
    let live = s.live();
    until(&live, 3., |r| r.still > 0.3);
    s.0.lock().unwrap().kind = Kind::Runner;
    s.0.lock().unwrap().begun = Instant::now();
    nap(1.);
    assert!(live.report().moves);
    s.0.lock().unwrap().kind = Kind::Still;
    let r = until(&live, 3., |r| !r.rounds.is_empty());
    assert!((r.rounds[0] - 1.).abs() < 0.35, "{:?}", r.rounds);
}

/// What the person sees has to come before what it brings, or together with it.
#[test]
fn the_pointer_is_there_when_the_button_goes_down() {
    let s = stage(Kind::Still);
    let told = Arc::new(Mutex::new(vec![]));
    let mut body = Body::new(Box::new(s.clone()), vec![], true);
    body.pointer = crate::ui::show::Pointer::logged(told.clone());
    let begun = s.0.lock().unwrap().begun;
    let live = Live::with(body);
    until(&live, 2., |r| r.picture.is_some());
    live.act(Act::Click { x: 50., y: 60., right: false }, None);
    live.act(Act::Click { x: 400., y: 250., right: false }, None);
    live.act(Act::Drag((400., 250.), (60., 40.)), None);
    until(&live, 3., |_| s.log().iter().filter(|l| l.starts_with("Up")).count() == 3);
    drop(live);
    let told = told.lock().unwrap().clone();
    let world = s.0.lock().unwrap();
    let downs: Vec<f64> = world.log.iter().filter(|l| l.1.starts_with("Down")).map(|l| l.0).collect();
    let at = |t: Instant| t.duration_since(begun).as_secs_f64();
    let flights: Vec<(f64, f64)> = told.iter().filter(|e| e.1["ev"] == "aim").map(|e| (at(e.0), at(e.0) + e.1["land"].as_f64().unwrap() - (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() - e.0.elapsed().as_secs_f64()))).collect();
    assert_eq!((downs.len(), flights.len()), (3, 2), "the drag begins where the pointer is already");
    for ((left, lands), down) in flights.iter().zip(&downs) {
        assert!(left < down && lands - down < 0.045 && down - lands < 0.06, "left {left:.3}, there {lands:.3}, pressed {down:.3}");
    }
    let presses: Vec<f64> = told.iter().filter(|e| e.1["ev"] == "click").map(|e| at(e.0)).collect();
    assert!(presses.len() == 3 && presses.iter().zip(&downs).all(|(a, b)| (a - b).abs() < 0.02), "{presses:?} {downs:?}");
    // Along the way of the drag it is where the mouse is, many times.
    let way: Vec<(f64, bool)> = told.iter().filter(|e| e.1["ev"] == "at").map(|e| (e.1["x"].as_f64().unwrap(), e.1["down"] == true)).collect();
    assert!(way.len() > 15 && way.iter().filter(|w| w.1).count() + 1 >= way.len() && way.windows(2).all(|w| w[1].0 <= w[0].0), "{way:?}");
}
/// A slow computer comes to the second click when the first one should have been let go long ago.
#[test]
fn a_late_click_does_not_call_the_pointer_back() {
    let s = stage(Kind::Still);
    let told = Arc::new(Mutex::new(vec![]));
    let mut body = Body::new(Box::new(s.clone()), vec![], true);
    body.pointer = crate::ui::show::Pointer::logged(told.clone());
    body.size = (480., 300.);
    for (at, late) in [((50., 60.), 0.07), ((400., 250.), 0.), ((90., 200.), 0.07)] {
        body.approach(at).and_then(|_| body.click(None, false)).unwrap();
        nap(late);
    }
    let evs: Vec<_> = told.lock().unwrap().iter().filter(|e| e.1["ev"] != "aim").map(|e| e.1["ev"].clone()).collect();
    assert_eq!(evs, ["click"; 3], "the pointer went somewhere else in between");
}
/// An answer goes into its field and is handed in, wherever the cursor is; nowhere when no field is for that.
#[test]
fn a_guess_is_written_and_handed_in() {
    let s = stage(Kind::Still);
    let live = s.live();
    until(&live, 1., |r| r.picture.is_some());
    live.field(Some([600., 400., 200., 30.]));
    live.act(Act::Write("ice".into(), true), None);
    nap(0.4);
    assert!(!s.log().iter().any(|l| l.starts_with("down") || l.starts_with("Down")), "not allowed yet: {:?}", s.log());
    live.writes(true);
    live.act(Act::Write("ice".into(), true), None);
    live.act(Act::Write("fog".into(), true), None);
    nap(1.4);
    let log: Vec<String> = s.log().into_iter().filter(|l| l.starts_with("down") || l.starts_with("Down")).collect();
    assert_eq!(log, ["Down 661,416", "down i", "down c", "down e", "down enter", "Down 661,416", "down f", "down o", "down g", "down enter"]);
}
/// What lights up is pressed in the same order, and a press that the game did not take is given again.
#[test]
fn tiles_that_light_up_are_pressed_in_their_order() {
    let s = stage(Kind::Tiles);
    let live = s.live();
    until(&live, 1., |r| r.picture.is_some());
    live.program("tiles", "while (true) { const o = flashes(0, 0, W, H); if (!o.length) break; tell(o.length); tell(\"pressed \" + press(o)); break }");
    let r = until(&live, 8., |r| r.finished || r.fault.is_some());
    let log = s.log();
    let took: Vec<&String> = log.iter().filter(|l| l.starts_with("took")).collect();
    assert_eq!(took, ["took 2", "took 0", "took 2"], "{:?} {:?}", r.fault, r.tells);
    assert!(log.iter().filter(|l| l.starts_with("Down")).count() > 3 && r.tells == ["3", "pressed 3"], "{:?}", r.tells);
}
/// A new line at the end of an answer hands it in; more than one line is refused.
#[test]
fn an_answer_is_handed_in_by_a_program() {
    let s = stage(Kind::Still);
    let live = s.live();
    until(&live, 1., |r| r.picture.is_some());
    live.writes(true);
    live.program("a", "write(\"47\\n\")");
    until(&live, 3., |r| r.finished || r.fault.is_some());
    assert_eq!(s.log().into_iter().filter(|l| l.starts_with("down")).collect::<Vec<_>>(), ["down 4", "down 7", "down enter"]);
    live.program("b", "write(\"4\\n7\")");
    assert!(until(&live, 3., |r| r.finished || r.fault.is_some()).fault.is_some_and(|f| f.contains("one line")));
}
/// A long wait is for something to happen: it ends early when that is so, and never at once.
#[test]
fn a_long_wait_ends_when_something_is_new() {
    for (kind, early) in [(Kind::Runner, true), (Kind::Still, false)] {
        let s = stage(kind);
        let live = s.live();
        until(&live, 1., |r| r.picture.is_some());
        // Two of them are one.
        for _ in 0..2 { live.act(Act::Wait(5.), None); }
        live.act(Act::Tap("a".into()), None);
        nap(0.9);
        assert!(!s.log().contains(&"down a".into()), "{early}");
        nap(2.);
        assert_eq!(s.log().contains(&"down a".into()), early);
    }
}

/// Over is over: a program that clicks on and on where nothing comes of it is stopped, and says so. One that
/// clicks where something moves is not.
#[test]
fn clicks_that_bring_nothing_come_to_an_end() {
    let s = stage(Kind::Still);
    let live = s.live();
    until(&live, 1., |r| r.picture.is_some());
    live.program("on and on", "while (true) { click(480, 300); wait(0.3) }");
    let r = until(&live, 5., |r| r.fault.is_some());
    assert!(r.fault.as_deref().is_some_and(|f| f.contains("nothing changed")), "{:?}", r.fault);
    let clicks = s.log().iter().filter(|l| l.starts_with("Down")).count();
    assert!((3..7).contains(&clicks), "{clicks}");
    let s = stage(Kind::Runner);
    let live = s.live();
    until(&live, 1., |r| r.picture.is_some());
    live.program("busy", "while (true) { click(480, 300); wait(0.3) }");
    nap(3.);
    assert!(live.report().fault.is_none(), "{:?}", live.report().fault);
}
/// A button that went with the first click is not clicked again where it was: what is shown there now would get it.
#[test]
fn a_button_that_went_is_not_clicked_again() {
    let s = stage(Kind::Button);
    let live = s.live();
    until(&live, 1., |r| r.picture.is_some());
    live.program("next", "const b = {text: \"Next\", x: 240, y: 150}; press(b); press(b); click(b); tell(\"through\")");
    let r = until(&live, 3., |r| !r.tells.is_empty());
    assert_eq!(r.tells, ["through"]);
    assert_eq!(s.log().iter().filter(|l| l.starts_with("Down")).count(), 1, "{:?}", s.log());
}

#[test]
fn finished_report_survives_a_slow_frame() {
    let s = stage(Kind::Still);
    let live = s.live();
    live.program("note", "tell('ready')");
    until(&live, 2., |r| r.finished);
    let pause = || {
        let (entered, inside) = mpsc::channel();
        let (resume, blocked) = mpsc::channel();
        s.0.lock().unwrap().block = Some((entered,blocked));
        inside.recv_timeout(Duration::from_secs(2)).unwrap();
        resume
    };
    let resume = pause();
    let during = live.report();
    live.heard();
    resume.send(()).unwrap();
    assert!(during.finished);
    assert_eq!(during.tells, ["ready"]);
    let resume = pause();
    assert!(live.report().tells.is_empty());
    resume.send(()).unwrap();
}

/// The same stage behind glass: a finger is all there is, and a press lets the runner jump.
struct Glass(Stage);
impl Hands for Glass {
    fn place(&self) -> [f64; 4] { PLACE }
    fn touch(&self) -> bool { true }
    fn frame(&mut self, most: usize) -> Result<Rgb> { self.0.frame(most) }
    fn key(&mut self, key: &str, down: bool) -> Result<()> { if down { Err(format!("no key {key}")) } else { Ok(()) } }
    fn mouse(&mut self, what: Mouse, right: bool, at: Point) -> Result<()> {
        self.0.mouse(what, right, at)?;
        let mut w = self.0.0.lock().unwrap();
        if what == Mouse::Down && w.jumped.is_none_or(|j| j.elapsed().as_secs_f64() > 0.55) { w.jumped = Some(Instant::now()); }
        Ok(())
    }
    fn turn(&mut self, _: i32, _: i32) -> Result<()> { Err("no".into()) }
    fn wheel(&mut self, _: i32) -> Result<()> { Ok(()) }
    fn free(&mut self) -> Result<()> { Ok(()) }
}

#[test]
fn on_glass_keys_are_taps_and_swipes() {
    let s = stage(Kind::Still);
    let live = Live::start(Box::new(Glass(s.clone())), vec![], false);
    until(&live, 2., |r| r.picture.is_some());
    for act in [Act::Tap("space".into()), Act::Tap("left".into()), Act::Tap("left".into()), Act::Hold("up".into(), Some(0.3)), Act::Tap("x".into())] { live.act(act, None); }
    let r = until(&live, 4., |r| r.left == 0. && r.held.is_empty() && !r.tells.is_empty());
    assert!(r.gone.is_none() && r.tells[0].contains("no key \"x\""), "{r:?}");
    drop(live);
    let log = s.log();
    let place = |l: &String| { let (x, y) = l.rsplit_once(' ').unwrap().1.split_once(',').unwrap(); (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap()) };
    let touches: Vec<Vec<&String>> = log.split(|l| l.starts_with("Down")).skip(1).map(|t| t.iter().filter(|l| l.starts_with("Up")).collect()).collect();
    let downs: Vec<_> = log.iter().filter(|l| l.starts_with("Down")).map(place).collect();
    let ups: Vec<_> = touches.iter().map(|t| { assert_eq!(t.len(), 1, "{log:?}"); place(t[0]) }).collect();
    let mid = (PLACE[0] + PLACE[2] / 2., PLACE[1] + PLACE[3] / 2.);
    assert!(downs.len() == 4 && downs.iter().all(|d| (d.0 - mid.0).abs() < 3. && (d.1 - mid.1).abs() < 3.), "{log:?}");
    assert!(ups[0] == downs[0] && ups[1].0 < mid.0 - 50. && ups[2].0 < mid.0 - 50. && ups[3].1 < mid.1 - 50. && (ups[3].0 - mid.0).abs() < 3., "{log:?}");
}

#[test]
fn on_glass_a_program_jumps_on_time() {
    let s = stage(Kind::Runner);
    let live = Live::start(Box::new(Glass(s.clone())), vec![], false);
    live.program("jump", "function frame(t) { if (eta(90, 215, 380, 30, \"left\") < 0.16) tap(\"space\") }");
    nap(3.);
    let r = live.report();
    drop(live);
    assert!(!s.0.lock().unwrap().crashed && r.running && s.log().iter().filter(|l| l.starts_with("Down")).count() >= 2, "{r:?} {:?}", s.log());
}
