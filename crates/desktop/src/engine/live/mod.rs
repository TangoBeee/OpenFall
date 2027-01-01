//! Live control: eyes and hands that do not wait for a model.
//!
//! A model needs a second for a reply. A game moves on thirty times in that second, so the model does
//! not press the keys: it writes down what to do when, a small program, and a thread of its own runs
//! that on every new picture. Meanwhile the model hears how it went and writes a better one. For games
//! where a few keys are held and the view is turned, it names those, and they go on while it thinks.
pub mod body;
pub mod calm;
pub mod copier;
pub mod eyes;
mod flash;
mod rings;
mod guide;
mod host;
mod pattern;
mod pilot;
pub mod scene;
pub mod script;
pub mod sketch;
pub mod table;

use crate::{capture::shot::Rgb, engine::session::{Hands, Result}};
use body::Body;
use host::{Still, Wired};
use scene::Scene;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst}, mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

/// The longer side of the pictures that programs and models work on.
pub const SIDE: usize = 960;
/// The same when a small part is to be read.
const SHARP: usize = 2400;
/// Thirty pictures a second.
const TICK: Duration = Duration::from_millis(33);
/// Without a change for this long, a round is over.
const OVER: f64 = 0.7;

/// A picture that somebody pointed at, and how far the view had been turned in it: what is meant is
/// found by that though the view has been turned since.
#[derive(Clone, Debug)]
pub struct Seen { pub picture: Arc<Rgb>, pub view: (f64, f64) }

/// Something to do at once, while the model thinks about what comes next.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Hold(String, Option<f64>),
    Tap(String),
    Release(Option<String>),
    Click { x: f64, y: f64, right: bool },
    Drag((f64, f64), (f64, f64)),
    Move(f64, f64),
    /// By so many pixels of the picture.
    Turn(f64, f64),
    /// Turn until this place is in the middle.
    Aim(f64, f64),
    /// Walk to what is there, for so many seconds at most.
    Go(f64, f64, f64),
    /// Break what is there, and so many of the same in all.
    Mine(f64, f64, usize),
    /// The right button on what is there.
    Use(f64, f64),
    Wheel(i32),
    Wait(f64),
    /// An answer into the field for it, and handed in with enter.
    Write(String, bool),
    /// A click on these words, wherever they stand in the picture.
    Named(String),
}
impl Act {
    /// Done by the guide: it takes as long as it takes, and tells how it ended.
    pub fn guided(&self) -> bool { matches!(self, Act::Go(..) | Act::Mine(..) | Act::Use(..)) }
}

enum Order {
    Program(u64, String),
    Act(Act, Option<Seen>),
    Halt,
    Facts,
    Probe,
    World,
    Close,
    Table(eyes::Area),
    /// What the hands may do has changed.
    Rules,
}

/// How it goes.
#[derive(Clone, Default, Debug)]
pub struct Report {
    pub picture: Option<Arc<Rgb>>,
    /// Where on the screen that is.
    pub place: [f64; 4],
    /// How far the view has been turned in it, in points of the mouse.
    pub view: (f64, f64),
    /// Seconds without any change.
    pub still: f64,
    /// How often something has happened, without what changes all the time, and seconds since the last.
    pub news: usize,
    pub rest: f64,
    /// Seconds since anything changed at all, however small.
    pub stir: f64,
    /// The same three on the board of a game, once it is known where that lies.
    pub table: Option<(usize, f64, f64)>,
    /// It changes though nothing is pressed.
    pub moves: bool,
    /// The program: its name, how long it has run, on how many pictures, and whether it still does.
    pub name: String,
    pub ran: f64,
    pub frames: usize,
    pub running: bool,
    /// It came to its end by itself.
    pub finished: bool,
    pub fault: Option<String>,
    pub acts: BTreeMap<String, usize>,
    pub tells: Vec<String>,
    /// The program leaves it to the pilot, and what that has found out.
    pub pilots: bool,
    pub pilot: Vec<String>,
    /// Seconds from each start to the standstill that ended it.
    pub rounds: Vec<f64>,
    /// Why the hands let go. Nothing more is done then.
    pub gone: Option<String>,
    /// Seconds until what was asked for is done.
    pub left: f64,
    /// The last thing it did was to wait: what came before that has long been drawn.
    pub waited: bool,
    /// On its way through a world, or breaking something: that takes as long as it takes.
    pub busy: bool,
    /// It walks: for so many seconds, and whether it surely sees where to. To point at that again
    /// meanwhile keeps it right.
    pub walks: Option<(f64, bool)>,
    pub held: Vec<String>,
    pub facts: Option<String>,
    pub probe: Option<String>,
    /// A world seen through one's own eyes: a turn of the mouse turns the view.
    pub world: Option<bool>,
    /// The lower middle part, sharp: there a game shows what one has.
    pub close: Option<Arc<Rgb>>,
    /// The pointer on the screen, and whether a button is down.
    pub pointer: Option<((f64, f64), bool)>,
}

#[derive(Default)]
pub struct Shared {
    report: Mutex<Report>,
    stop: AtomicBool,
    version: AtomicU64,
    /// What was pointed at while it walks. The newest wins.
    point: Mutex<Option<(Act, Option<Seen>)>>,
    /// Something else was asked for while it walks.
    cut: AtomicBool,
    /// What was asked for and is not done yet.
    asked: AtomicUsize,
    /// What the hands leave alone, and whether they may write an answer: a program that goes round by
    /// itself takes no orders, and needs both as they are now.
    rules: Mutex<(Option<Vec<[f64; 4]>>, Option<bool>)>,
    /// Where on the screen the field for answers is.
    field: Mutex<Option<[f64; 4]>>,
    /// A program wants to write and may not yet. The page is looked at again for it.
    wants: AtomicBool,
}
/// One of these, until it is done.
struct Asked(Arc<Shared>);
impl Drop for Asked { fn drop(&mut self) { self.0.asked.fetch_sub(1, SeqCst); } }
// Published messages stay readable while the next picture or script is in progress.
fn publish(tells: &mut Vec<String>, new: Vec<String>) {
    for text in new {
        if !tells.contains(&text) { tells.push(text); }
    }
    tells.drain(..tells.len().saturating_sub(12));
}

impl Shared {
    fn with<T>(&self, f: impl FnOnce(&mut Report) -> T) -> T { f(&mut self.report.lock().unwrap_or_else(|e| e.into_inner())) }
    fn rule(&self, body: &mut Body) {
        let mut rules = self.rules.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(all) = rules.0.take() { body.fences = all; }
        if let Some(may) = rules.1.take() { body.writes = may; }
    }
    fn show(&self, scene: &Scene, body: &Body, still: &Still) {
        self.with(|r| {
            (r.picture, r.view) = (Some(scene.now.clone()), body.view());
            r.still = still.secs();
            (r.news, r.rest, r.stir) = (scene.calm.times, scene.calm.rest(), scene.calm.stir());
            r.table = scene.table.as_ref().map(|t| (t.times, t.rest(), t.stir()));
            r.held = body.holding();
            r.pointer = Some(body.pointer());
            r.place = body.place;
        });
    }
}

pub struct Live {
    orders: mpsc::Sender<Order>,
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Live {
    /// `fences`: controls that these hands leave alone. In a `browser` they press fewer keys.
    pub fn start(hands: Box<dyn Hands>, fences: Vec<[f64; 4]>, browser: bool) -> Self { Self::with(Body::new(hands, fences, browser)) }
    fn with(body: Body) -> Self {
        let (orders, inbox) = mpsc::channel();
        let shared = Arc::new(Shared::default());
        let theirs = shared.clone();
        // Programs nest: the interpreter wants more room than a thread has by default.
        let thread = std::thread::Builder::new().name("live".into()).stack_size(16 << 20).spawn(move || {
            let end = Loop::new(body, theirs.clone()).run(&inbox);
            theirs.with(|r| { r.running = false; if let Err(e) = end { r.gone = Some(e); } });
        }).ok();
        Self { orders, shared, thread }
    }
    /// Run this instead of what runs now.
    pub fn program(&self, name: &str, source: &str) {
        let version = self.shared.version.fetch_add(1, SeqCst) + 1;
        self.shared.with(|r| *r = Report { picture: r.picture.take(), view: r.view, still: r.still, news: r.news, rest: r.rest, stir: r.stir, moves: r.moves, held: r.held.clone(), pointer: r.pointer, name: name.into(), running: true, pilots: source.contains("pilot("), ..Default::default() });
        let _ = self.orders.send(Order::Program(version, source.into()));
    }
    /// `seen`: the picture that its places are in. Of the walk that is on now a place only says anew
    /// where it goes; all else ends that walk.
    pub fn act(&self, act: Act, seen: Option<Seen>) {
        let (walks, guided) = (self.shared.with(|r| r.walks.is_some()), act.guided());
        if guided { self.shared.with(|r| r.busy = true); }
        if walks && guided { *self.shared.point.lock().unwrap_or_else(|e| e.into_inner()) = Some((act, seen)); return; }
        if walks { self.shared.cut.store(true, SeqCst); }
        self.shared.asked.fetch_add(1, SeqCst);
        if self.orders.send(Order::Act(act, seen)).is_err() { self.shared.asked.fetch_sub(1, SeqCst); }
    }
    /// What it told so far has been passed on.
    pub fn heard(&self) { self.shared.with(|r| r.tells.clear()); }
    /// End the program and let go of everything.
    pub fn halt(&self) {
        self.shared.version.fetch_add(1, SeqCst);
        let _ = self.orders.send(Order::Halt);
    }
    pub fn fences(&self, all: Vec<[f64; 4]>) { self.shared.rules.lock().unwrap_or_else(|e| e.into_inner()).0 = Some(all); let _ = self.orders.send(Order::Rules); }
    /// Whether a program may write an answer where the cursor is.
    pub fn writes(&self, may: bool) { self.shared.rules.lock().unwrap_or_else(|e| e.into_inner()).1 = Some(may); self.shared.wants.store(false, SeqCst); let _ = self.orders.send(Order::Rules); }
    pub fn field(&self, at: Option<[f64; 4]>) { *self.shared.field.lock().unwrap_or_else(|e| e.into_inner()) = at; }
    /// A program waits for that.
    pub fn wants(&self) -> bool { self.shared.wants.load(SeqCst) }
    /// From now on, what happens in this part of the picture is told apart.
    pub fn table(&self, area: eyes::Area) { let _ = self.orders.send(Order::Table(area)); }
    pub fn report(&self) -> Report {
        // First what is asked for: done in between, it is in the report.
        let asked = self.shared.asked.load(SeqCst);
        let mut r = self.shared.with(|r| r.clone());
        if asked > 0 { r.left = r.left.max(0.1); }
        if r.gone.is_none() && self.thread.as_ref().is_none_or(|t| t.is_finished()) { r.gone = Some("The live part ended unexpectedly".into()); }
        r
    }
    /// What is in the picture, in words. It takes a moment to tell how fast things are.
    pub fn facts(&self) { self.shared.with(|r| r.facts = None); let _ = self.orders.send(Order::Facts); }
    /// Try the usual keys and the mouse, and see what answers.
    pub fn probe(&self) { self.shared.with(|r| r.probe = None); let _ = self.orders.send(Order::Probe); }
    /// Turn the view a little and back, to see whether it is a world to walk in.
    pub fn world(&self) { self.shared.with(|r| r.world = None); let _ = self.orders.send(Order::World); }
    /// A sharp look at the lower middle part.
    pub fn close(&self) { self.shared.with(|r| r.close = None); let _ = self.orders.send(Order::Close); }
}
impl Drop for Live {
    fn drop(&mut self) {
        self.shared.stop.store(true, SeqCst);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

struct Running { version: u64, script: script::Program, since: Instant, last: f64 }

struct Loop {
    body: Body,
    shared: Arc<Shared>,
    scene: Scene,
    pilot: Option<pilot::Pilot>,
    read: host::Reading,
    begun: Instant,
    still: Still,
    program: Option<Running>,
    queue: VecDeque<(Act, Option<Seen>)>,
    /// The queue goes on then.
    /// Since when a long wait is on, and what had happened until then.
    waits: Option<(Instant, usize)>,
    /// How often something had changed before the last press.
    pressed: Option<usize>,
    pause: Option<Instant>,
    /// Pictures still to be looked at before the facts are told.
    facts: usize,
    /// When this round began to move, and whether it has ended.
    round: Option<Instant>,
    /// Changes without a hand in it, lately.
    /// Since when it has changed without our doing, and in how many pictures; and whether that goes on.
    alone: Option<(Instant, usize)>,
    moves: bool,
}

impl Loop {
    fn new(body: Body, shared: Arc<Shared>) -> Self {
        Self { pressed: None, body, shared, scene: Scene::default(), pilot: None, read: Default::default(), begun: Instant::now(), still: Still { since: None, vain: None, last: None }, program: None, queue: VecDeque::new(), pause: None, waits: None, facts: 0, round: None, alone: None, moves: false }
    }
    fn wired<'a>(&'a mut self, tells: &'a mut Vec<String>, version: u64, since: Instant) -> Wired<'a> {
        Wired { scene: &mut self.scene, body: &mut self.body, pilot: &mut self.pilot, tells, shared: &self.shared, version, begun: self.begun, since, still: &mut self.still, read: &mut self.read, rested: false, gone: None }
    }

    fn run(mut self, inbox: &mpsc::Receiver<Order>) -> Result<()> {
        while !self.shared.stop.load(SeqCst) {
            let tick = Instant::now();
            loop {
                match inbox.try_recv() {
                    Ok(o) => self.take(o)?,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                }
            }
            self.body.hands.free()?;
            self.body.due()?;
            let version = self.shared.version.load(SeqCst);
            let mut tells = vec![];
            let looked = self.wired(&mut tells, version, tick).look();
            if !tells.is_empty() {
                self.shared.with(|r| if self.shared.version.load(SeqCst) == version { publish(&mut r.tells, tells); });
            }
            looked?;
            self.watch();
            self.step()?;
            self.queue()?;
            if self.facts > 0 {
                self.scene.things();
                self.facts -= 1;
                if self.facts == 0 { let f = self.scene.facts(); self.shared.with(|r| r.facts = Some(f)); }
            }
            let calm = self.program.is_none() && self.queue.is_empty() && self.facts == 0 && self.still.secs() > 1.;
            self.body.sleep(tick + if calm { TICK * 2 } else { TICK })?;
        }
        Ok(())
    }

    fn take(&mut self, order: Order) -> Result<()> {
        match order {
            Order::Program(version, source) => {
                self.body.release(None)?;
                (self.program, self.round) = (None, None);
                self.body.acts.clear();
                match script::Program::parse(&source) {
                    Ok(script) => self.program = Some(Running { version, script, since: Instant::now(), last: 0. }),
                    Err(f) => self.fault(version, f),
                }
            }
            Order::Act(act, seen) => self.queue.push_back((act, seen)),
            Order::Halt => {
                (self.program, self.pause) = (None, None);
                self.shared.asked.fetch_sub(self.queue.len(), SeqCst);
                self.queue.clear();
                self.pointed();
                self.body.release(None)?;
                self.shared.with(|r| (r.running, r.busy) = (false, false));
            }
            Order::World => { let is = self.world()?; self.shared.with(|r| r.world = Some(is)); }
            Order::Close => {
                let big = self.body.hands.frame(SHARP)?;
                let part = big.part([0.2, 0.83, 0.6, 0.17]).fit(self.scene.now.w);
                self.shared.with(|r| r.close = Some(Arc::new(part)));
            }
            Order::Facts => self.facts = 10,
            Order::Table(area) => self.scene.table = Some(calm::Calm::of(area)),
            Order::Probe => { let found = self.probe()?; self.shared.with(|r| r.probe = Some(found)); }
            Order::Rules => self.shared.rule(&mut self.body),
        }
        Ok(())
    }

    fn fault(&mut self, version: u64, f: script::Fault) {
        if self.shared.version.load(SeqCst) != version { return; }
        self.shared.with(|r| (r.running, r.fault) = (false, Some(format!("line {}: {}", f.line, f.says))));
    }

    /// One picture of the program.
    fn step(&mut self) -> Result<()> {
        let Some(mut p) = self.program.take() else { return Ok(()) };
        if self.shared.version.load(SeqCst) != p.version { return self.body.release(None); }
        if !self.body.settled() { self.program = Some(p); return Ok(()); }
        let mut tells = vec![];
        let t = p.since.elapsed().as_secs_f64();
        let mut wired = self.wired(&mut tells, p.version, p.since);
        let mut done = p.script.start(&mut wired);
        let plays = p.script.defines("frame");
        if done.is_ok() && plays {
            done = p.script.call("frame", &[script::Value::Num(t), script::Value::Num(t - p.last)], &mut wired).map(drop);
        }
        let gone = wired.gone.take();
        p.last = t;
        let acts = self.body.acts.clone();
        let known = self.pilot.as_ref().map(|p| p.notes.clone()).unwrap_or_default();
        // One without `frame` has done all of it in this one step.
        let ran = if plays { t } else { p.since.elapsed().as_secs_f64() };
        self.shared.with(|r| if self.shared.version.load(SeqCst) == p.version {
            publish(&mut r.tells, tells);
            (r.ran, r.acts, r.pilot) = (ran, acts, known);
            r.frames += 1;
        });
        if let Some(why) = gone { return Err(why); }
        let newer = self.shared.version.load(SeqCst) != p.version;
        match done {
            Ok(()) if plays && !newer => self.program = Some(p),
            // A program without `frame` says what to do one after the other, and is through now.
            Ok(()) => { self.body.release(None)?; self.shared.with(|r| if self.shared.version.load(SeqCst) == p.version { (r.running, r.finished) = (false, true); }); }
            Err(f) => { self.body.release(None)?; self.fault(p.version, f); }
        }
        Ok(())
    }

    /// Something was pointed at just as the walk ended.
    fn pointed(&self) -> Option<(Act, Option<Seen>)> {
        self.shared.cut.store(false, SeqCst);
        self.shared.point.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// What was asked for directly, one after the other. Only a wait makes the next one wait.
    fn queue(&mut self) -> Result<()> {
        if let Some(p) = self.pointed() { self.shared.asked.fetch_add(1, SeqCst); self.queue.push_back(p); }
        // Where all has come to rest again it is over sooner than where something still moves.
        if self.waits.is_some_and(|(since, news)| self.scene.calm.times > news && { let t = since.elapsed().as_secs_f64(); t > 1.2 || t > 0.3 && self.scene.calm.rest() >= 0.3 }) {
            self.pause = None;
            // Several waits one below the other are one: there is something to see now.
            while matches!(self.queue.front(), Some((Act::Wait(_), _))) { self.queue.pop_front(); self.shared.asked.fetch_sub(1, SeqCst); }
        }
        while self.pause.is_none_or(|t| t <= Instant::now()) {
            (self.pause, self.waits) = (None, None);
            let Some((act, seen)) = self.queue.pop_front() else { break };
            let _asked = Asked(self.shared.clone());
            let version = self.shared.version.load(SeqCst);
            let mut tells = vec![];
            let body = &mut self.body;
            // What a wait is for may come at once, before it has begun.
            let waits = matches!(act, Act::Wait(_));
            let news = if waits { self.pressed.take().unwrap_or(self.scene.calm.times) } else { self.scene.calm.times };
            if !waits { self.pressed = Some(news); }
            self.shared.with(|r| r.waited = waits);
            let done = match act {
                Act::Hold(k, secs) => body.press(&k, secs),
                Act::Tap(k) => { let r = body.tap(&k); self.pause = Some(Instant::now() + Duration::from_millis(90)); r }
                Act::Release(k) => body.release(k.as_deref()),
                Act::Click { x, y, right } => { let r = body.approach((x, y)).and_then(|_| body.click(None, right)); self.pause = Some(Instant::now() + Duration::from_millis(80)); r }
                Act::Named(words) => {
                    let (now, all) = (self.scene.now.clone(), [0, 0, self.scene.now.w, self.scene.now.h]);
                    let hands = body.hands.as_mut();
                    let there = self.read.of(&now, all, || hands.frame(SHARP)).map(|lines| host::spot(&lines, &words));
                    self.pause = Some(Instant::now() + Duration::from_millis(80));
                    match there {
                        Ok(Some((_, [x, y, w, h]))) => body.approach((x + w / 2., y + h / 2.)).and_then(|_| body.click(None, false)),
                        Ok(None) => Err(format!("{words:?} does not stand in the picture: click its place instead")),
                        Err(e) => Err(e),
                    }
                }
                Act::Drag(a, b) => drag(body, a, b),
                Act::Move(x, y) => body.go((x, y)),
                Act::Turn(dx, dy) => body.turn(dx, dy),
                Act::Aim(x, y) => { let (x, y) = seen.map_or((x, y), |s| { let k = body.scale() * body.gain; (x - (body.turned.0 - s.view.0) / k, y - (body.turned.1 - s.view.1) / k) }); let mut w = self.wired(&mut tells, version, Instant::now()); let r = aim(&mut w, (x, y)); if let Some(why) = w.gone.take() { return Err(why); } r }
                Act::Go(..) | Act::Mine(..) | Act::Use(..) => {
                    let mut w = self.wired(&mut tells, version, Instant::now());
                    let r = match act { Act::Go(x, y, secs) => w.go_to((x, y), seen, secs), Act::Mine(x, y, n) => w.mine((x, y), seen, n), Act::Use(x, y) => w.use_at((x, y), seen), _ => Ok(String::new()) };
                    if let Some(why) = w.gone.take() { return Err(why); }
                    self.body.release(None)?;
                    if let Some(p) = self.pointed() { self.shared.asked.fetch_add(1, SeqCst); self.queue.push_front(p); }
                    let more = self.queue.iter().any(|(a, _)| a.guided());
                    self.shared.with(|s| { s.busy = more; if let Ok(says) = &r { s.tells.push(says.clone()); } });
                    // Something newer was asked for meanwhile.
                    if self.shared.version.load(SeqCst) != version { return Ok(()); }
                    r.map(drop)
                }
                Act::Wheel(n) => body.hands.wheel(n),
                Act::Write(text, enter) => {
                    let field = *self.shared.field.lock().unwrap_or_else(|e| e.into_inner());
                    let r = body.answer(&text, field, enter);
                    self.pause = Some(Instant::now() + Duration::from_millis(60));
                    r
                }
                // A long one is for something to happen. When it does, it is over.
                Act::Wait(secs) if secs >= 0.8 => { self.pause = Some(Instant::now() + Duration::from_secs_f64(secs.min(60.))); self.waits = Some((Instant::now(), news)); Ok(()) }
                Act::Wait(secs) => { self.pause = Some(Instant::now() + Duration::from_secs_f64(secs.clamp(0., 60.))); Ok(()) }
            };
            if let Err(e) = done { self.shared.with(|r| r.tells.push(e)); }
        }
        let waits: f64 = self.queue.iter().map(|(a, _)| if let Act::Wait(s) = a { *s } else { 0.05 }).sum();
        let left = self.pause.map_or(0., |t| t.saturating_duration_since(Instant::now()).as_secs_f64()) + waits;
        let left = if self.program.is_none() { left.max(self.body.lasts()) } else { left };
        let acts = self.program.is_none().then(|| self.body.acts.clone());
        self.shared.with(|r| { r.left = left; if let Some(acts) = acts { r.acts = acts; } });
        Ok(())
    }

    /// Does it move by itself, and how long did each round last?
    fn watch(&mut self) {
        let changed = self.scene.moves();
        let ours = !self.body.holding().is_empty() || self.body.sent.is_some_and(|t| t.elapsed().as_secs_f64() <= 0.5);
        if changed && !ours {
            let run = self.alone.get_or_insert((Instant::now(), 0));
            run.1 += 1;
            // Longer than a piece that slides to its place, or a window that opens.
            self.moves |= run.1 >= 4 && run.0.elapsed().as_secs_f64() > 0.8;
        } else if !changed && self.still.secs() > 1. { (self.alone, self.moves) = (None, false) } else if ours && !self.moves { self.alone = None }
        let moves = self.moves;
        let still = self.still.secs();
        let mut ended = None;
        match self.round {
            None if changed => self.round = Some(Instant::now()),
            Some(begun) if still > OVER => { ended = Some(begun.elapsed().as_secs_f64() - still); self.round = None; }
            _ => {}
        }
        self.shared.with(|r| {
            r.moves = moves;
            if let Some(secs) = ended.filter(|s| *s > 0.3) { r.rounds.push(secs); if r.rounds.len() > 20 { r.rounds.remove(0); } }
        });
    }

    /// Whether a turn of the mouse moves the whole picture the other way, and back again. How far it
    /// has to go for that is known from then on.
    fn world(&mut self) -> Result<bool> {
        let version = self.shared.version.load(SeqCst);
        let mut went = vec![];
        for way in [1., -1.] {
            let mut tells = vec![];
            let mut w = self.wired(&mut tells, version, Instant::now());
            let (wide, high) = (w.scene.now.w as f64, w.scene.now.h as f64);
            if wide < 80. || high < 80. { return Ok(false); }
            let (before, wanted) = (w.scene.now.clone(), 0.03 * wide * way);
            w.body.turn(wanted, 0.)?;
            if let Err(e) = w.rest(0.1) { return if w.gone.is_some() { Err(e) } else { Ok(false) }; }
            let area = [wide * 0.12, high * 0.12, wide * 0.76, high * 0.62].map(|v| v as usize);
            match eyes::shift(&before, &w.scene.now, area).filter(|s| s.sure > 0.05) {
                Some(s) if s.dx * way < -2. && s.dy.abs() < 3. + 0.25 * s.dx.abs() => went.push((wanted / -s.dx, s.dx.abs())),
                _ => return Ok(false),
            }
        }
        let (a, b) = (went[0], went[1]);
        let is = (a.1 - b.1).abs() < 3. + 0.35 * a.1.max(b.1);
        if is { self.body.gain = (self.body.gain * (a.0 + b.0) / 2.).clamp(0.05, 20.); }
        Ok(is)
    }

    /// A little of each key, and of the mouse, to see which thing goes with it.
    fn probe(&mut self) -> Result<String> {
        let (w, h) = self.body.size;
        let version = self.shared.version.load(SeqCst);
        let mut out = vec![];
        let see = |me: &mut Self, secs: f64| -> Result<Vec<scene::Thing>> {
            let mut tells = vec![];
            let mut wired = me.wired(&mut tells, version, Instant::now());
            // Two looks, so that what moves by itself is known to.
            for part in [0.6, 0.4] { if let Err(e) = wired.rest(secs * part) { return if wired.gone.is_some() { Err(e) } else { Ok(vec![]) }; } wired.scene.things(); }
            Ok(self::Scene::things(wired.scene).to_vec())
        };
        self.body.go((w * 0.5, h * 0.5))?;
        let mut a = see(self, 0.12)?;
        for (to, upright, says) in [((w * 0.5, h * 0.25), true, "mouse up and down moves"), ((w * 0.25, h * 0.25), false, "mouse left and right moves")] {
            self.body.go(to)?;
            let b = see(self, 0.14)?;
            if let Some((thing, _)) = scene::answers(&a, &b, upright, 0.14) { out.push(format!("{says}: {}", thing.says())); }
            a = b;
        }
        for key in ["up", "down", "left", "right", "w", "s", "a", "d", "space"] {
            self.body.press(key, Some(0.13))?;
            let b = see(self, 0.13)?;
            let upright = !matches!(key, "left" | "right" | "a" | "d");
            if let Some((thing, by)) = scene::answers(&a, &b, upright, 0.13) {
                let way = match (upright, by < 0.) { (true, true) => "up", (true, false) => "down", (false, true) => "left", (false, false) => "right" };
                out.push(format!("{key} moves {way}: {}", thing.says()));
            }
            self.body.release(None)?;
            a = see(self, 0.04)?;
        }
        Ok(out.join("\n"))
    }
}

fn drag(body: &mut Body, a: (f64, f64), b: (f64, f64)) -> Result<()> {
    body.approach(a)?;
    body.down(None, false, None)?;
    let steps = ((b.0 - a.0).hypot(b.1 - a.1) / 14.).ceil().clamp(2., 60.);
    for i in 1..=steps as usize {
        body.sleep(Instant::now() + Duration::from_millis(12))?;
        let k = i as f64 / steps;
        body.go((a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k))?;
    }
    body.sleep(Instant::now() + Duration::from_millis(40))?;
    body.up()
}

/// Turn the view until what is at this place of the picture is in the middle of it. How far the mouse
/// has to go for that differs from game to game: it is learned from how far the picture really moved.
fn aim(w: &mut Wired, to: (f64, f64)) -> Result<()> {
    let (width, height) = (w.scene.now.w as f64, w.scene.now.h as f64);
    let mut at = to;
    for _ in 0..5 {
        let off = (at.0 - width / 2., at.1 - height / 2.);
        if off.0.hypot(off.1) < 0.008 * width { break; }
        // What leaves the picture cannot be compared any more.
        let far = (off.0.abs() / (0.3 * width)).max(off.1.abs() / (0.3 * height)).max(1.);
        let go = (off.0 / far, off.1 / far);
        let before = w.scene.now.clone();
        w.body.turn(go.0, go.1)?;
        w.rest(0.07)?;
        let area = [width * 0.12, height * 0.12, width * 0.76, height * 0.62].map(|v| v as usize);
        let Some(s) = eyes::shift(&before, &w.scene.now, area).filter(|s| s.sure > 0.05) else {
            // Nothing to go by: trust what is known.
            at = (at.0 - go.0, at.1 - go.1);
            continue;
        };
        let (moved, wanted) = (s.dx.hypot(s.dy), go.0.hypot(go.1));
        at = (at.0 + s.dx, at.1 + s.dy);
        if wanted > 12. && moved > 2. { w.body.gain = (w.body.gain * (wanted / moved).clamp(0.33, 3.)).clamp(0.05, 20.); } else if moved <= 2. { w.body.gain = (w.body.gain * 2.).min(20.); }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
