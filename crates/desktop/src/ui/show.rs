//! Client for the on-screen overlay that shows the work as it happens: a ghost
//! cursor that flies to each target, a ring around it, a caption, and a live
//! step list with verified / failed marks. The overlay is click-through,
//! never takes focus and is hidden from screen capture. Escape twice on the
//! overlay host stops the running task.
//!
//! Protocol: one JSON object per line on the helper's stdin. The helper prints
//! `stop` on stdout when the person asks to stop.
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

static WINDOW: std::sync::Mutex<Option<[f64; 4]>> = std::sync::Mutex::new(None);
/// The attached window, in global screen points.
pub(crate) fn tracked() -> Option<[f64; 4]> {
    *WINDOW.lock().unwrap()
}
pub(crate) fn track(rect: [f64; 4]) {
    *WINDOW.lock().unwrap() = Some(rect);
}

use crate::platform::rhythm::slow;
/// How long a press stays down before it is let go: an app that looks at the button once for every
/// picture it draws has to see it. By hand it takes longer, and a person can follow it then.
pub(crate) fn hold() -> Duration { Duration::from_millis(if slow() { 70 } else { 24 }) }
/// From announcing a press to the button being fully down: time for the overlay to show it.
const LEAD: Duration = Duration::from_millis(50);
/// What a press brings is seen a moment later: the app has to draw it, and the screen to show it. A
/// pointer that is only this far from its place when the button goes down is there in time.
const GLIMPSE: Duration = Duration::from_millis(35);

/// The moment `after` from now on the clock that every process on this machine shares.
fn moment(after: Duration) -> f64 {
    (std::time::SystemTime::now() + after).duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

static STOP: AtomicBool = AtomicBool::new(false);
/// True once the person pressed Stop or a platform emergency shortcut.
pub fn stopped() -> bool {
    STOP.load(Ordering::SeqCst)
}
pub(crate) fn stop() {
    STOP.store(true, Ordering::SeqCst);
}
pub fn reset() {
    STOP.store(false, Ordering::SeqCst)
}

/// Where events go: to the overlay of the bar, which reads them from stderr, or to a helper of our own.
#[derive(Clone, Default)]
struct Line {
    input: Arc<Mutex<Option<ChildStdin>>>,
    /// The command bar owns one overlay for its whole life; events go to it through stderr.
    bar: bool,
    #[cfg(test)]
    log: Option<Arc<Mutex<Vec<(Instant, Value)>>>>,
}
/// The one that is open now, for whoever moves the pointer without a `Show` at hand.
static LINE: Mutex<Option<Line>> = Mutex::new(None);

static COLOUR: Mutex<Option<Value>> = Mutex::new(None);

pub(crate) fn colour(data:&str) {
    let Ok((task,rgb)) = serde_json::from_str::<(String,[u8;3])>(data) else { return };
    let event = json!({"ev":"colour","task":task,"rgb":rgb});
    let mut current = COLOUR.lock().unwrap();
    if current.as_ref()==Some(&event) { return; }
    *current=Some(event.clone());
    if let Some(line) = LINE.lock().unwrap().as_ref() { line.send(event); }
}

impl Line {
    fn held(&self) -> std::sync::MutexGuard<'_, Option<ChildStdin>> { self.input.lock().unwrap_or_else(|e| e.into_inner()) }
    /// Somebody looks.
    fn watched(&self) -> bool {
        #[cfg(test)]
        if self.log.is_some() { return true; }
        self.bar || self.held().is_some()
    }
    fn send(&self, mut v: Value) {
        #[cfg(test)]
        if let Some(log) = &self.log { log.lock().unwrap().push((Instant::now(), v)); return; }
        v["window"] = json!(*WINDOW.lock().unwrap());
        if self.bar { eprintln!("\u{1}overlay {v}"); return; }
        let mut input = self.held();
        if input.as_mut().is_some_and(|i| writeln!(i, "{v}").and_then(|_| i.flush()).is_err()) { *input = None; }
    }
}

/// The pointer goes along with something that is dragged.
pub fn along((x, y): (f64, f64), down: bool) {
    let line = LINE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(line) = line { line.send(json!({"ev":"at","x":x.round(),"y":y.round(),"down":down})); }
}

/// The pointer, for hands that work on a thread of their own. It sets out before a press, so that both
/// come together, and is where these hands are in all else they do.
#[derive(Default)]
pub struct Pointer {
    line: Option<Line>,
    at: Option<(f64, f64)>,
    down: bool,
    /// It flew here, and here the press is shown.
    flown: bool,
    told: Option<Instant>,
}
impl Pointer {
    pub fn new() -> Self { Self { line: LINE.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(Line::watched), ..Default::default() } }
    #[cfg(test)]
    pub fn logged(log: Arc<Mutex<Vec<(Instant, Value)>>>) -> Self { Self { line: Some(Line { log: Some(log), ..Default::default() }), ..Default::default() } }
    /// Off to where something will be pressed. How long until it is about there.
    pub fn fly(&mut self, to: (f64, f64)) -> Duration {
        warn_bar(to);
        let Some(line) = &self.line else { return Duration::ZERO };
        let takes = flight(self.at.map_or(400., |(x, y)| (to.0 - x).hypot(to.1 - y)));
        (self.at, self.down, self.flown) = (Some(to), false, true);
        if !takes.is_zero() { line.send(json!({"ev":"aim","rect":[to.0, to.1, 0., 0.],"text":"","land":moment(takes)})); }
        takes.saturating_sub(GLIMPSE)
    }
    /// These hands are here now.
    pub fn at(&mut self, to: (f64, f64), down: bool) {
        let Some(line) = &self.line else { return };
        let near = self.at.is_some_and(|(x, y)| (to.0 - x).hypot(to.1 - y) < 0.6);
        let turned = down != self.down;
        if near && !turned { return; }
        if near && self.flown {
            if down { line.send(json!({"ev":"click","rect":[to.0, to.1, 0., 0.],"down":moment(Duration::ZERO),"up":moment(hold())})); }
        // Told a hundred times a second is enough for the eye.
        } else if turned || self.told.is_none_or(|t| t.elapsed() > Duration::from_millis(9)) {
            line.send(json!({"ev":"at","x":to.0.round(),"y":to.1.round(),"down":down}));
            self.told = Some(Instant::now());
        } else { return; }
        self.flown &= near;
        (self.at, self.down) = (Some(to), down);
    }
}

pub struct Show {
    child: Option<Child>,
    line: Line,
    /// Extra time for the pointer beyond its flight, for whoever wants to follow each step. None: a press
    /// comes together with it, and nothing else waits.
    pace: Option<Duration>,
    /// Where the pointer was last sent, and how long that flight takes.
    at: Option<(f64, f64)>,
    flight: Duration,
    /// When it gets there.
    lands: Option<Instant>,
    /// Also print every event as a JSON line on stdout (live mode, for the bar).
    pub mirror: bool,
}

impl Show {
    pub fn off() -> Self {
        Self::on(None, Line::default(), None)
    }
    fn on(child: Option<Child>, line: Line, pace: Option<Duration>) -> Self {
        Self { child, line, pace, at: None, flight: Duration::ZERO, lands: None, mirror: false }
    }
    #[cfg(test)]
    pub fn recorded(log: Arc<Mutex<Vec<(Instant, Value)>>>) -> Self { Self::on(None, Line { log: Some(log), ..Default::default() }, None) }
    /// The pointer takes its time, but nobody draws it.
    #[cfg(test)]
    pub fn unseen() -> Self { Self::on(None, Line { bar: true, ..Default::default() }, Some(Duration::from_millis(15))) }
    /// Start the overlay helper. Missing helpers are not an error: the work
    /// still runs and is still reported in text.
    pub fn start() -> Self {
        let pace = (!cfg!(target_os = "android") && slow()).then_some(Duration::from_millis(15));
        if std::env::var("OPENFALL_OVERLAY").as_deref() == Ok("0") {
            return Self::off();
        }
        if std::env::var("OPENFALL_BAR_OVERLAY").as_deref() == Ok("1") {
            return Self::open(None, Line { bar: true, ..Default::default() }, pace);
        }
        let Ok(exe) = std::env::current_exe() else { return Self::off() };
        #[cfg(target_os = "macos")]
        let mut cmd = Command::new(exe.with_file_name("openfall-overlay"));
        #[cfg(not(target_os = "macos"))]
        let mut cmd = {
            let mut c = Command::new(&exe);
            c.arg("--overlay");
            c
        };
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let Ok(mut child) = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
            return Self::off();
        };
        let line = Line { input: Arc::new(Mutex::new(child.stdin.take())), ..Default::default() };
        if let Some(out) = child.stdout.take() {
            thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(|l| l.ok()) {
                    if line.trim() == "stop" {
                        stop();
                    }
                }
            });
        }
        Self::open(Some(child), line, pace)
    }
    fn open(child: Option<Child>, line: Line, pace: Option<Duration>) -> Self {
        *LINE.lock().unwrap_or_else(|e| e.into_inner()) = Some(line.clone());
        if let Some(event) = COLOUR.lock().unwrap().clone() { line.send(event); }
        Self::on(child, line, pace)
    }
    fn send(&mut self, v: Value) {
        if self.mirror {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{v}");
            let _ = out.flush();
        }
        if self.line.watched() { self.line.send(v); }
    }
    pub fn status(&mut self, text: &str) {
        let text = plain_step(crate::agent::public_text(text));
        bar_line(&text);
        self.send(json!({"ev":"status","text":text}));
    }
    /// One-based, in input order. An empty list clears the badges.
    #[allow(dead_code)]
    pub fn badges(&mut self, rects: &[[f64; 4]]) {
        self.send(badge_event(rects));
    }
    pub fn aim(&mut self, rect: [f64; 4], text: &str) {
        warn_bar((rect[0] + rect[2] / 2., rect[1] + rect[3] / 2.));
        let rect = spot(rect, std::process::id());
        let to = (rect[0] + rect[2] / 2., rect[1] + rect[3] / 2.);
        // On its way there already.
        if self.at == Some(to) && self.lands.is_some_and(|t| t > Instant::now()) { return; }
        // From an unknown spot, allow for a middling distance.
        let d = self.at.map_or(500., |(x, y)| (to.0 - x).hypot(to.1 - y));
        self.flight = flight(d);
        self.at = Some(to);
        self.lands = Some(Instant::now() + self.flight);
        // Both sides work from one timeline, so a slow start does not make the pointer late.
        self.send(json!({"ev":"aim","rect":rect,"text":text,"land":moment(self.flight)}));
    }
    /// Where the pointer of live control is now. It is moved many times a second, so there is no flight.
    pub fn at(&mut self, (x, y): (f64, f64), down: bool) {
        self.at = Some((x, y));
        self.send(json!({"ev":"at","x":x.round(),"y":y.round(),"down":down}));
    }
    /// Hands on a thread of their own have left it here.
    pub fn left(&mut self, at: (f64, f64)) { (self.at, self.lands) = (Some(at), None); }
    /// Press here. Returns when the pointer is seen to be down, so a real button press
    /// belongs right after; something that acts on release also waits for `release`.
    pub fn press(&mut self, rect: [f64; 4]) {
        warn_bar((rect[0] + rect[2] / 2., rect[1] + rect[3] / 2.));
        let rect = spot(rect, std::process::id());
        let lead = if self.shown() { LEAD } else { Duration::ZERO };
        self.send(json!({"ev":"click","rect":rect,"down":moment(lead),"up":moment(lead + hold())}));
        thread::sleep(lead);
    }
    pub fn release(&self) {
        if self.shown() { thread::sleep(hold()); }
    }
    /// Is anyone watching the pointer, with the work waiting for it?
    fn shown(&self) -> bool {
        self.pace.is_some() && self.line.watched()
    }
    pub fn can_draw(&self) -> bool { self.line.watched() || self.mirror }
    /// Shapes in global screen points; see engine::session::draw.
    pub fn draw(&mut self, shapes: Vec<Value>) {
        let mut ev = json!({"ev":"draw","shapes":shapes});
        if let Some(w) = tracked() { ev["window"] = json!(w); }
        self.send(ev);
    }
    /// Remove drawings here and in any overlay still showing them.
    pub fn clear(&mut self) {
        self.send(json!({"ev":"clear"}));
    }
    /// state: run | ok | warn | fail | ask
    pub fn step(&mut self, n: usize, text: &str, state: &str) {
        let text = crate::agent::public_text(text);
        if state == "ask" { bar_line("Waiting for your approval"); }
        self.send(json!({"ev":"step","id":n,"text":text,"state":state}));
    }
    pub fn say(&mut self, text: &str) {
        let text = crate::agent::public_text(text);
        bar_line(text);
        self.send(json!({"ev":"say","text":text}));
    }
    /// idle | listening | thinking | working | loading | asking | approval | done | error
    pub fn state(&mut self, state: &str) {
        self.send(json!({"ev":"state","state":state}));
    }
    pub fn end(&mut self, text: &str) {
        reset_live();
        let text = crate::agent::public_text(text);
        self.send(json!({"ev":"end","text":text}));
    }
    /// Let the cursor arrive so the person sees where the action lands.
    pub fn pause(&self) {
        thread::sleep(self.arrival());
    }
    /// How long until a press at the last aim comes together with the pointer.
    pub fn arrival(&self) -> Duration {
        if cfg!(target_os = "android") { return Duration::ZERO; }
        let Some(lands) = self.lands.filter(|_| self.line.watched()) else { return Duration::ZERO };
        let left = lands.saturating_duration_since(Instant::now());
        match self.pace { Some(extra) => left + extra, None => left.saturating_sub(GLIMPSE) }
    }
}

fn warn_bar(point: (f64, f64)) {
    if cfg!(any(windows, target_os = "linux")) && std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
        eprintln!("\u{1}aim {}", json!(point));
    }
}

#[cfg(any(test, windows, target_os = "linux"))]
pub(crate) fn clear_point([x,y,w,h]: [f64;4], [px,py]: [f64;2], scale: f64, screens: impl FnOnce() -> Vec<(String,[f64;4])>) -> Option<[f64;2]> {
    let (px,py) = (px / scale, py / scale);
    if !(x..=x+w).contains(&px) || !(y..=y+h).contains(&py) { return None; }
    let [left,top,width,height] = choose(&screens(), Some([x*scale,y*scale,w*scale,h*scale]))?;
    let (left,top,right,bottom) = (left/scale,top/scale,(left+width)/scale,(top+height)/scale);
    if y+h+16. <= bottom-h { Some([x,bottom-h-12.]) }
    else if y >= top+h+16. { Some([x,top+12.]) }
    else if x+w+16. <= right-w { Some([right-w-12.,y]) }
    else if x >= left+w+16. { Some([left+12.,y]) }
    else { None }
}

#[test]
fn bar_only_moves_for_a_covered_point_on_its_display() {
    for scale in [1.,1.25,1.5,2.] {
        let bar = [-600.,30.,350.,46.];
        let screens = || vec![("left".into(),[-1600.,0.,1600.,1200.])];
        assert_eq!(clear_point(bar,[-500.*scale,40.*scale],scale,screens), Some([-600.,1200./scale-58.]));
        assert_eq!(clear_point(bar,[500.,40.],scale,|| panic!()),None);
        assert_eq!(clear_point(bar,[-500.*scale,40.*scale],scale,Vec::new),None);
    }
}

/// A hand never lands on the exact middle of a button. The same control moved a little, so that
/// its middle is where the pointer goes: always the same place for the same control, well inside
/// it. Small things and points on a picture are met exactly.
fn spot(rect: [f64; 4], seed: u32) -> [f64; 4] {
    let [x, y, w, h] = rect;
    if w <= 30. { return rect; }
    let mut n = u64::from(seed) ^ 0x9e37_79b9_7f4a_7c15;
    for v in rect { n = (n ^ (v.round() as i64 as u64)).wrapping_mul(0xff51_afd7_ed55_8ccd); n ^= n >> 32; }
    let part = |n: u64| (n % 1000) as f64 / 500. - 1.;
    [x + part(n) * (w * 0.18).min(24.), y + part(n >> 20) * (h * 0.15).min(6.), w, h]
}

#[test]
fn the_pointer_lands_inside_and_not_always_in_the_middle() {
    let middle = |r: [f64; 4]| (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    let mut off = 0;
    for i in 0..200 {
        let r = [i as f64 * 7., i as f64 * 3., 40. + i as f64, 18. + (i % 30) as f64];
        let (a, b) = (middle(r), middle(spot(r, 7)));
        assert!((a.0 - b.0).abs() <= r[2] * 0.18 && (a.1 - b.1).abs() <= r[3] * 0.15, "{r:?}");
        assert_eq!(spot(r, 7), spot(r, 7));
        off += usize::from((a.0 - b.0).abs() > 2.);
    }
    assert!(off > 140);
    assert_eq!(spot([5., 5., 28., 28.], 7), [5., 5., 28., 28.]);
}

/// Seconds the pointer takes to something `d` points away: a dart that the eye can still follow, or
/// as long as a hand takes. Keep in step with `flightTime` in native/macos/Overlay.swift.
fn flight(d: f64) -> Duration { flies(d, slow()) }
fn flies(d: f64, by_hand: bool) -> Duration {
    if d <= 1.5 { return Duration::ZERO; }
    let far = (d / 20. + 1.).log2();
    Duration::from_secs_f64(if by_hand { (0.11 + 0.05 * far).min(0.6) } else { (0.05 + 0.016 * far).min(0.15) })
}

#[test]
fn a_press_comes_together_with_the_pointer() {
    let click = |show: &mut Show, x: f64| {
        let begun = Instant::now();
        show.aim([x, 300., 40., 20.], "Click");
        show.pause();
        let late = show.lands.unwrap().saturating_duration_since(Instant::now());
        show.press([x, 300., 40., 20.]);
        show.release();
        (begun.elapsed(), late)
    };
    let ms = Duration::from_millis;
    let mut quick = Show::on(None, Line { bar: true, ..Default::default() }, None);
    for x in [100., 900., 200.] {
        let (all, late) = click(&mut quick, x);
        assert!(all > ms(30) && all < ms(180) && late <= GLIMPSE, "{all:?} {late:?}");
    }
    // It is there already, or nobody looks: then nothing waits.
    assert!(click(&mut quick, 200.).0 < ms(20));
    let mut alone = Show::off();
    let (all, begun) = (3, Instant::now());
    for x in 0..all { click(&mut alone, x as f64 * 400.); }
    assert!(begun.elapsed() < ms(30), "{:?}", begun.elapsed());
    assert!(flies(800., false) < flies(800., true) / 2 && flies(20., false) > Duration::from_millis(30));
    let mut followed = Show::unseen();
    followed.aim([900., 300., 40., 20.], "Click");
    assert!(followed.arrival() > Duration::from_millis(50));
}

impl Drop for Show {
    fn drop(&mut self) {
        // Closing stdin tells the helper to fade out and exit on its own,
        // so the last result stays visible for a moment after we finish.
        self.line.held().take();
        let mut open = LINE.lock().unwrap_or_else(|e| e.into_inner());
        if open.as_ref().is_some_and(|l| Arc::ptr_eq(&l.input, &self.line.input)) { *open = None; }
        self.child.take();
    }
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn double_escape(previous: &mut Option<u32>, time: u32) -> bool {
    // X server timestamps are wrapping milliseconds.
    previous.replace(time).is_some_and(|t| time.wrapping_sub(t) < 600)
}

#[test]
fn escape_timing() {
    let mut last = None;
    assert!(!double_escape(&mut last, 100));
    assert!(!double_escape(&mut last, 900));
    assert!(double_escape(&mut last, 1100));
    assert!(double_escape(&mut Some(u32::MAX - 80), 100));
}

fn badge_event(rects: &[[f64; 4]]) -> Value {
    json!({"ev":"badges","rects":rects})
}

#[test]
fn badge_numbers_follow_input_order_and_clear() {
    let rects = [[120., 20., 80., 24.], [-300., -60., 90., 20.]];
    let event = badge_event(&rects);
    assert_eq!(event["ev"], "badges");
    assert_eq!(event["rects"][1], json!(rects[1]));
    assert_eq!(badge_event(&[])["rects"], json!([]));
}

/// Physical desktop coordinates. Prefer the display containing most of the window.
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) fn choose(screens: &[(String, [f64; 4])], window: Option<[f64; 4]>) -> Option<[f64; 4]> {
    let [x, y, w, h] = window.unwrap_or([0., 0., 1., 1.]);
    let mut best = None;
    let mut area = 0.;
    for &(_, rect @ [left, top, width, height]) in screens {
        let dx = (x + w).min(left + width) - x.max(left);
        let dy = (y + h).min(top + height) - y.max(top);
        if dx > 0. && dy > 0. && dx * dy > area {
            area = dx * dy;
            best = Some(rect);
        }
    }
    best
}

#[test]
fn monitor_changes_and_negative_origins() {
    let screens = [("left".into(), [-1920., -500., 1920., 1080.]), ("main".into(), [0., 0., 1280., 1024.])];
    assert_eq!(choose(&screens, None), Some(screens[1].1));
    assert_eq!(choose(&screens, Some([-400., -100., 500., 500.])), Some(screens[0].1));
    assert_eq!(choose(&screens[1..], Some([-400., -100., 200., 200.])), None);
}

/// Tell the bar how many of the things the person added were taken up.
pub fn took(count: usize) {
    if count > 0 && std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}took {count}"); }
}

/// Tell the bar that the task ends with a question: what the person says next answers it.
pub fn asks() {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}asks"); }
}

/// Tell the bar that this task waits for something new to come, or that it goes on: while it waits, what is said
/// in the room is most likely not for it.
pub fn awaits(waits: bool) {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}awaits{}", if waits { "" } else { " over" }); }
}

/// Tell the bar that a tick says all of it.
pub fn tick() {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}tick"); }
}

/// Tell the bar that words of which nobody knew whether they were for Openfall are for it.
pub fn meant() {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}meant"); }
}

/// Tell the bar that the request was talk with someone else: it shows nothing for it.
pub fn nothing() {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}nothing"); }
}

/// A step that only the person can allow: the bar asks them out loud, and they answer in words. The
/// number goes back with the answer, so that a late one never belongs to another question.
pub fn confirm(n: usize, question: &str, about: &str) {
    let plain = |s: &str, most: usize| s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(most).collect::<String>();
    eprintln!("\u{1}confirm {}", serde_json::json!({"n": n, "question": plain(question, 200), "about": plain(about, crate::engine::session::REVIEW_LIMIT)}));
}
/// That question is over, answered or not.
pub fn settled(n: usize) { eprintln!("\u{1}settled {n}"); }

/// Tell the bar that the person said yes to turning on Automatic tasks.
pub fn automatic_on(mirror: bool) {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
        eprintln!("\u{1}automatic on");
    }
    if mirror {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{}", json!({"ev": "automatic"}));
        let _ = out.flush();
    }
}

/// Tell the bar which site the answer is from.
pub fn source(site: &str) {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}from {}", site.chars().filter(|c| !c.is_control()).take(60).collect::<String>()); }
}

/// The pictures that belong to the answer that comes next (see `agent::picture`).
pub fn explain(scene: &Value) {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}explain {scene}"); }
}

/// Live task status kept in memory for quiet-stretch ticks and instant "what are you doing?" answers.
pub(crate) struct LiveStatus {
    verified: usize,
    failures: usize,
    items: Option<(usize, usize, Instant, usize)>,
    what: String,
    since: Instant,
    moved: Instant,
    seq: u64,
    last_bar: String,
}
impl Default for LiveStatus {
    fn default() -> Self {
        let now = Instant::now();
        Self { verified: 0, failures: 0, items: None, what: "Starting".into(), since: now, moved: now, seq: 0, last_bar: String::new() }
    }
}
/// Reset live status between tasks so stale phase or quiet durations never carry over.
pub fn reset_live() {
    let task = crate::agent::private_flag();
    *task.live.lock().unwrap_or_else(|e| e.into_inner()) = LiveStatus::default();
}

/// Record real progress so stall/status answers know something just moved.
pub fn note_moved() {
    let task = crate::agent::private_flag();
    let mut live = task.live.lock().unwrap_or_else(|e| e.into_inner());
    live.moved = Instant::now();
    live.verified += 1;
}

pub fn note_failure() {
    crate::agent::private_flag().live.lock().unwrap_or_else(|e| e.into_inner()).failures += 1;
}

pub fn note_items(done: usize, total: usize) {
    let task = crate::agent::private_flag();
    let mut live = task.live.lock().unwrap_or_else(|e| e.into_inner());
    live.items = match live.items {
        Some((n, count, start, first)) if count == total && n <= done => Some((done, total, start, first)),
        _ if total > 1 => Some((done, total, Instant::now(), done)),
        _ => None,
    };
}

/// Set the live status phase directly (used by tests and quiet-stretch helpers).
pub fn set_live(what: &str) {
    let task = crate::agent::private_flag();
    let mut live = task.live.lock().unwrap_or_else(|e| e.into_inner());
    if live.what != what {
        live.what = what.to_string();
        live.since = Instant::now();
        live.seq = live.seq.wrapping_add(1);
    }
}

/// Answer "what are you doing?" / "are you stuck?" at once from live state, without a model.
pub fn answer_status(said: &str) -> Option<String> {
    let clean: Vec<String> = said
        .to_lowercase()
        .replace('’', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect();
    if clean.is_empty() || clean.len() > 10 { return None; }
    let trimmed: Vec<&str> = clean.iter().map(String::as_str)
        .skip_while(|w| matches!(*w, "hey" | "hi" | "ok" | "okay" | "openfall" | "wait" | "actually" | "so" | "um" | "uh" | "yo"))
        .collect();
    let phrase = trimmed.join(" ");
    let asks_stuck = matches!(phrase.as_str(), "are you stuck" | "is it stuck" | "you stuck" | "stuck" | "did you freeze" | "are you frozen" | "did it freeze" | "is it frozen" | "are you hung" | "still stuck");
    let asks_doing = matches!(phrase.as_str(), "what are you doing" | "what are you doing right now" | "what are you doing now" | "what's happening" | "whats happening" | "what is happening" | "what's going on" | "whats going on" | "what is going on" | "what are you up to" | "still working" | "are you still working" | "how is it going" | "how's it going" | "hows it going" | "status" | "what step are you on" | "where are you at");
    let progress = matches!(phrase.as_str(), "how far are you" | "how far along are you" | "how much is done" | "how much is left" | "progress" | "progress update");
    if !progress && !asks_stuck && !asks_doing { return None; }
    if crate::agent::is_private() { return Some("Working in a private window.".into()); }
    let task = crate::agent::private_flag();
    let live = task.live.lock().unwrap_or_else(|e| e.into_inner());
    let phase_s = live.since.elapsed().as_secs();
    let quiet_s = live.moved.elapsed().as_secs();
    let what = live.what.trim_end_matches('.');
    let what = if what.is_empty() { "Working on your request" } else { what };
    if progress {
        let mut line = format!("{what}. {} step{} verified", live.verified, if live.verified == 1 { "" } else { "s" });
        if let Some((done, total, start, first)) = live.items {
            line.push_str(&format!(", actions verified on {done} of {total} items"));
            if done >= first + 3 && done < total && start.elapsed().as_secs() >= 60 {
                let mins = start.elapsed().as_secs_f64() / (done - first) as f64 * (total - done) as f64 / 60.;
                line.push_str(&format!(", about {:.0} min left", mins.ceil()));
            }
        }
        if live.failures > 0 { line.push_str(&format!(", {} failed attempts", live.failures)); }
        Some(line + ".")
    } else if asks_stuck {
        if quiet_s >= 18 {
            Some(format!("Nothing has moved for {quiet_s}s — trying another way."))
        } else if phase_s >= 2 {
            Some(format!("Not stuck — {what} ({phase_s}s)."))
        } else {
            Some(format!("Not stuck — {what}."))
        }
    } else if phase_s >= 2 {
        Some(format!("{what} ({phase_s}s)."))
    } else {
        Some(format!("{what}."))
    }
}

/// Emit a short status line immediately from any thread (for instant status answers during a long wait).
pub fn say_now(text: &str) {
    let text = crate::agent::public_text(text);
    if std::env::var_os("OPENFALL_BAR_STATUS").is_some() && !text.trim().is_empty() {
        eprintln!("\u{1}status {}", text.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
    }
}

/// The bar's line changes calmly: each one stands long enough to be read, and of several that came at once only the
/// newest is shown. What the person has to do is shown at once.
#[derive(Default)]
struct Pace { at: Option<Instant>, last: String, next: Option<String>, busy: bool }
const LEAST: Duration = Duration::from_millis(900);
static PACE: std::sync::Mutex<Pace> = std::sync::Mutex::new(Pace { at: None, last: String::new(), next: None, busy: false });
impl Pace {
    /// The line to show now, if it is not to wait.
    fn take(&mut self, line: String, now: Instant) -> Option<String> {
        let urgent = ["Waiting for you", "Paused", "Please "].iter().any(|k| line.starts_with(k));
        if !urgent && self.at.is_some_and(|at| now.duration_since(at) < LEAST) { self.next = Some(line); return None; }
        self.next = None;
        if self.last == line { return None; }
        (self.at, self.last) = (Some(now), line.clone());
        Some(line)
    }
}
fn tell(line: &str) {
    if std::env::var_os("OPENFALL_BAR_STATUS").is_none() { return; }
    let line = line.chars().filter(|c| !c.is_control()).take(120).collect::<String>();
    let mut pace = PACE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(line) = pace.take(line, Instant::now()) { eprintln!("\u{1}status {line}"); }
    if pace.next.is_none() || std::mem::replace(&mut pace.busy, true) { return; }
    drop(pace);
    thread::spawn(|| loop {
        let left = PACE.lock().unwrap_or_else(|e| e.into_inner()).at.map_or(Duration::ZERO, |at| LEAST.saturating_sub(at.elapsed()));
        if !left.is_zero() { thread::sleep(left); continue; }
        let mut pace = PACE.lock().unwrap_or_else(|e| e.into_inner());
        pace.busy = false;
        if let Some(line) = pace.next.take().and_then(|l| pace.take(l, Instant::now())) { eprintln!("\u{1}status {line}"); }
        return;
    });
}
#[test]
fn the_line_changes_calmly() {
    let (mut p, t) = (Pace::default(), Instant::now());
    let at = |ms| t + Duration::from_millis(ms);
    assert_eq!(p.take("Thinking".into(), at(0)).as_deref(), Some("Thinking"));
    assert_eq!(p.take("Clicking".into(), at(200)), None);
    assert_eq!(p.take("Typing".into(), at(500)), None);
    assert_eq!(p.next.as_deref(), Some("Typing"));
    let next = p.next.take().unwrap();
    assert_eq!(p.take(next, at(900)).as_deref(), Some("Typing"));
    assert_eq!(p.take("Waiting for you".into(), at(950)).as_deref(), Some("Waiting for you"));
    assert_eq!(p.take("Waiting for you".into(), at(3000)), None);
}

/// What stands there while the model thinks: a few small words that change slowly, no clock.
fn pondering(first: bool, ms: u64) -> Option<&'static str> {
    Some(match ms {
        0..1200 => return None,
        1200..4000 => if first { "Thinking" } else { "Looking it over" },
        4000..9000 => "Thinking it through",
        9000..18000 => "Still thinking",
        18000..45000 => "Taking a bit longer",
        _ => "Still waiting for the AI",
    })
}
pub fn thinking(first: bool) -> Stretch { quiet("Thinking", move |ms| pondering(first, ms)) }
#[test]
fn it_thinks_in_small_words() {
    assert_eq!((pondering(true, 0), pondering(true, 1500), pondering(false, 1500)), (None, Some("Thinking"), Some("Looking it over")));
    let all: Vec<_> = [2000, 5000, 10_000, 20_000, 60_000].into_iter().filter_map(|t| pondering(false, t)).collect();
    assert!(all.windows(2).all(|w| w[0] != w[1]) && all.iter().all(|w| w.len() <= 24 && !w.contains(char::is_numeric)));
}

/// Guard that keeps the bar's line alive during a quiet stretch (long model reply or command).
/// Fast calls emit nothing extra and finish immediately on drop.
pub struct Stretch {
    done: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Drop for Stretch {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        let _ = self.thread.take();
    }
}

/// The same for a command that runs: what it does, and after a while that it still does.
pub fn stretch(what: &str) -> Stretch {
    let label = plain_step(what);
    let shown = label.clone();
    quiet(&label, move |ms| match ms { 0..2000 => None, 2000..20_000 => Some(shown.clone()), _ => Some("Still running".into()) })
}
fn quiet<T: Into<String>>(label: &str, words: impl Fn(u64) -> Option<T> + Send + 'static) -> Stretch {
    let private = crate::agent::private_flag();
    set_live(label);
    let done = Arc::new(AtomicBool::new(false));
    if std::env::var_os("OPENFALL_BAR_STATUS").is_none() {
        return Stretch { done, thread: None };
    }
    let flag = done.clone();
    let handle = thread::spawn(move || {
        let _privacy = crate::agent::Privacy::share(private);
        let begun = Instant::now();
        let mut last = String::new();
        loop {
            thread::sleep(Duration::from_millis(100));
            if flag.load(Ordering::SeqCst) { break; }
            let Some(text) = words(begun.elapsed().as_millis() as u64) else { continue };
            let text = if crate::agent::is_private() { "Working in a private window".into() } else { text.into() };
            if text != last { tell(&text); last = text; }
        }
    });
    Stretch { done, thread: Some(handle) }
}

/// Turn a step into a few generic plain words for the island, never leaking raw element or file labels.
pub fn step_words(step: &crate::engine::session::Step, _described: &str, app: &str) -> String {
    use crate::engine::session::Step;
    if crate::agent::is_private() { return "Working in a private window".into(); }
    let short_app = app.split(" — ").next().unwrap_or(app).trim();
    let safe_app = |raw: &str| -> Option<String> {
        let s = raw.trim().trim_matches(['"', '“', '”']);
        if s.is_empty() || s.chars().count() > 28 || s.contains('@') || s.contains("://") || s.contains('/') || s.contains('\\') || s.contains('\n') { return None; }
        Some(s.to_string())
    };
    match step {
        Step::Open { app } => format!("Opening {}", safe_app(app).unwrap_or_else(|| "app".into())),
        Step::Quit { app } => format!("Closing {}", safe_app(app).unwrap_or_else(|| "app".into())),
        Step::Goto { url, .. } => {
            let host = crate::net::navigation::normalize_url(url).ok().map(|u| u.host).unwrap_or_default();
            let host = host.strip_prefix("www.").unwrap_or(&host);
            if host.is_empty() { "Opening website".into() } else { format!("Opening {host}") }
        }
        Step::Click { .. } | Step::Gesture { .. } | Step::ClickAt { .. } | Step::GestureAt { .. } => {
            if short_app.is_empty() { "Clicking".into() } else { format!("Clicking in {short_app}") }
        }
        Step::Fill { .. } | Step::Type { .. } | Step::Cell { .. } => {
            if short_app.is_empty() { "Typing".into() } else { format!("Typing in {short_app}") }
        }
        Step::Menu { .. } => "Choosing menu item".into(),
        Step::Key { .. } => "Pressing a key".into(),
        Step::Scroll { .. } => "Scrolling".into(),
        Step::Focus { .. } => "Selecting field".into(),
        Step::Look | Step::Zoom(_) | Step::ZoomAt(_) => {
            if short_app.is_empty() { "Looking at the screen".into() } else { format!("Looking at {short_app}") }
        }
        Step::Wait { .. } | Step::Pause { .. } => "Waiting".into(),
        Step::Find { .. } => "Finding on page".into(),
        Step::Run { line } => {
            if line.starts_with("files ") { "Working with files in the background".into() }
            else { "Running command in the background".into() }
        }
        Step::Web { .. } => "Searching the web in the background".into(),
        Step::ToolInfo { target } => format!("Checking tool {}", crate::engine::session::clip(target, 40)),
        Step::ToolCall { target, .. } => format!("Using tool {}", crate::engine::session::clip(target, 40)),
        Step::Sketch { .. } | Step::Draw { .. } => "Drawing".into(),
        Step::CopyType => "Typing".into(),
        Step::Point { .. } => "Pointing".into(),
        Step::Numbers | Step::Select(_) => "Selecting item".into(),
        Step::Hold { .. } => "Holding control".into(),
        Step::TextRange { edit: true } => "Editing text".into(),
        Step::TextRange { edit: false } => "Reading text".into(),
    }
}

/// Convert raw status text into a short plain line for the island, never a bare "Working" or raw UI label.
pub(crate) fn plain_step(text: &str) -> String {
    if crate::agent::is_private() { return "Working in a private window".into(); }
    let t = text.trim();
    if t.is_empty() { return "Thinking".into(); }
    if t.starts_with("Waiting for your") { return "Waiting for you".into(); }
    if t.starts_with("Paused") { return "Paused for you".into(); }
    if t.starts_with("Waiting — ") || t.starts_with("Please ") || t.starts_with("Preview only") {
        return t.chars().filter(|c| !c.is_control()).take(120).collect();
    }
    if t == "Thinking about the next step" { return "Thinking".into(); }
    if t.starts_with("Using ") { return "Thinking".into(); }
    if t == "Working" || t == "Working…" { return "Doing the next step".into(); }
    if t.starts_with("Looking at the game") || t.starts_with("Trying the controls") || t.starts_with("Working out how to play") {
        return "Playing".into();
    }
    if t.contains(['“', '”', '"']) {
        let low = t.to_lowercase();
        if low.starts_with("click") || low.starts_with("double") || low.starts_with("right") { return "Clicking".into(); }
        if low.starts_with("fill") || low.starts_with("type") { return "Typing".into(); }
        if low.starts_with("choose") || low.starts_with("menu") { return "Choosing menu item".into(); }
        if low.starts_with("focus") || low.starts_with("select") { return "Selecting field".into(); }
        if low.starts_with("wait") { return "Waiting".into(); }
    }
    t.chars().filter(|c| !c.is_control()).take(72).collect()
}

/// Record a status line and report whether it differs from the last emitted bar line.
pub(crate) fn update_bar_line(text: &str) -> Option<String> {
    if text.trim().is_empty() { return None; }
    let line = plain_step(text);
    let task = crate::agent::private_flag();
    let mut live = task.live.lock().unwrap_or_else(|e| e.into_inner());
    if live.what != line {
        live.what = line.clone();
        live.since = Instant::now();
        live.seq = live.seq.wrapping_add(1);
    }
    if live.last_bar == line { return None; }
    live.last_bar = line.clone();
    Some(line)
}

/// The Mac bar shows one line of progress text. It reads these marked lines from stderr.
fn bar_line(text: &str) {
    update_bar_line(text);
    // Between two steps it thinks for a moment each time: that is told only when it takes longer (`thinking`).
    if text.trim().is_empty() || text == "Thinking about the next step" { return; }
    tell(&plain_step(text));
}

#[test]
fn the_bar_shows_plain_step_words() {
    assert_eq!(plain_step("Opening Notes"), "Opening Notes");
    assert_eq!(plain_step("Waiting for your approval"), "Waiting for you");
    assert_eq!(plain_step("Paused — you're using this window"), "Paused for you");
    assert_eq!(plain_step("Please do the human check, then I'll carry on"), "Please do the human check, then I'll carry on");
    assert_eq!(plain_step("Working…"), "Doing the next step");
    assert_eq!(plain_step("Looking at the game"), "Playing");
    set_live("Adding music");
    assert!(answer_status("What are you doing?").unwrap().contains("Adding music"));
    assert!(answer_status("Are you stuck?").unwrap().contains("Not stuck"));
    assert!(answer_status("open safari").is_none());
}

#[test]
fn long_task_progress() {
    reset_live();
    set_live("Editing");
    note_moved();
    let line = answer_status("How far are you?").unwrap();
    assert!(line.contains("1 step verified") && line.contains("Editing"));
    note_items(20, 120);
    note_items(40, 120);
    let line = answer_status("progress").unwrap();
    assert!(line.contains("40 of 120") && !line.contains("min left"));
    let task = crate::agent::private_flag();
    task.live.lock().unwrap().items.as_mut().unwrap().2 -= Duration::from_secs(100); // more than that a computer that has just started may not know
    assert!(answer_status("progress").unwrap().contains("min left"));
    reset_live();
    assert!(!answer_status("How far are you?").unwrap().contains("1 step"));
}
