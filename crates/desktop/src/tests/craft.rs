//! Drawing with an app's own tools, and typing what is shown: whole steps on a small paint app and
//! a typing test that exist only here.
use super::*;
use crate::{capture::shot::{Rgb, Shot, Thumb}, platform::Mouse};
use std::sync::{Arc, Mutex};

const PLACE: [f64; 4] = [100., 50., 400., 300.];
const PAPER: [u8; 3] = [255; 3];
#[derive(Default)]
struct World {
    name: &'static str,
    paper: Vec<[u8; 3]>,
    before: Vec<Vec<[u8; 3]>>,
    pouring: bool,
    pen: Option<Point>,
    log: Vec<String>,
    /// Single clicks on its paper.
    dabs: Vec<Point>,
    /// This app asks the system for the real button; and whether the real pointer is in use.
    picky: bool,
    lent: bool,
    lendable: bool,
    /// It is known beforehand that lines of our own mouse are none there.
    known: bool,
    /// The person takes over after so many moves.
    patience: Option<usize>,
    nodes: Vec<Node>,
    /// The colours it shows below its paper, the chosen one, and how many clicks on tools and colours get lost.
    colours: Vec<[u8; 3]>,
    colour: [u8; 3],
    lost: usize,
    /// Its tools are chosen with keys: F and B.
    keys: bool,
    /// So many colours are taken only a picture later. The one that is coming; the last press on each tool and
    /// colour; and the window that a double click has opened: it stands in front of all.
    late: usize,
    next: Option<[u8; 3]>,
    pressed: Vec<(usize, std::time::Instant)>,
    opened: bool,
    /// Nothing moves on this page for so long after its fill tool was chosen: it saves the picture.
    saves: Duration,
    still: Option<(std::time::Instant, Rgb)>,
    /// Its pen draws this much broader to each side.
    broad: usize,
    /// Paint comes this many pictures after the click, while a tool lights up at once.
    slow: usize,
    coming: Option<(usize, Point)>,
    /// The words of a typing test, and what was typed.
    words: Vec<&'static str>,
    typed: String,
    /// It is busy for a moment, and misses these moves of the pen.
    busy: std::ops::Range<usize>,
    moves: usize,
    /// The paper ends at this row, and the app itself is below it. 0: it goes to the edge.
    ends: usize,
}
impl World {
    fn off(&self, y: f64) -> bool { self.ends > 0 && y as usize >= self.ends }
    fn set(&mut self, x: f64, y: f64, c: [u8; 3]) { if (0. ..400.).contains(&x) && (0. ..300.).contains(&y) && !self.off(y) { self.paper[y as usize * 400 + x as usize] = c; } }
    fn line(&mut self, a: Point, b: Point) {
        let n = (a.0 - b.0).hypot(a.1 - b.1).ceil().max(1.);
        let (side, c) = (3 + 2 * self.broad, self.colour);
        for i in 0..=n as usize { for k in 0..side * side { let (t, off) = (i as f64 / n, (side / 2) as f64); self.set(a.0 + (b.0 - a.0) * t + (k % side) as f64 - off, a.1 + (b.1 - a.1) * t + (k / side) as f64 - off, c); } }
    }
    /// Where a colour is to be seen: small boxes in rows.
    fn swatch(i: usize) -> [usize; 4] { [40 + 16 * (i % 8), 262 + 16 * (i / 8), 13, 13] }
    /// Is there a tool or a colour at this point? Then a press chooses it.
    fn choose(&mut self, (x, y): Point) -> bool {
        let on = |[a, b, w, h]: [f64; 4]| x >= a && x < a + w && y >= b && y < b + h;
        let tool = self.nodes.iter().position(|n| n.click && n.rect.is_some_and(|[a, b, w, h]| on([a - PLACE[0], b - PLACE[1], w, h])));
        let colour = (0..self.colours.len()).find(|i| on(Self::swatch(*i).map(|v| v as f64)));
        if tool.is_none() && colour.is_none() { return false; }
        if self.lost > 0 { self.lost -= 1; return true; }
        let which = tool.unwrap_or(100 + colour.unwrap_or(0));
        self.opened |= self.pressed.iter().any(|p| p.0 == which && p.1.elapsed() < Duration::from_millis(450));
        self.pressed.push((which, std::time::Instant::now()));
        if let Some(i) = tool { self.pick(i); }
        if let Some(i) = colour { if self.late > 0 { self.late -= 1; self.next = Some(self.colours[i]); } else { self.colour = self.colours[i]; } }
        true
    }
    fn pick(&mut self, i: usize) {
        if self.nodes[i].name.starts_with("Fill") && !self.pouring && !self.saves.is_zero() { self.still = Some((std::time::Instant::now() + self.saves, self.picture())); }
        self.pouring = self.nodes[i].name.starts_with("Fill");
        self.broad = if self.nodes[i].name == "Brush" { 9 } else { 0 };
        for (k, n) in self.nodes.iter_mut().enumerate() { n.value = if k == i { "chosen".into() } else { String::new() }; }
    }
    fn pour(&mut self, at: Point) {
        let (from, mut todo) = (self.paper[at.1 as usize * 400 + at.0 as usize], vec![at.1 as usize * 400 + at.0 as usize]);
        let to = if self.colours.is_empty() { [200, 30, 30] } else { self.colour };
        if from == to || self.off(at.1) { return; }
        while let Some(i) = todo.pop() {
            if self.paper[i] != from { continue; }
            self.paper[i] = to;
            if i % 400 > 0 { todo.push(i - 1); }
            if i % 400 < 399 { todo.push(i + 1); }
            if i >= 400 { todo.push(i - 400); }
            if i + 400 < self.paper.len() { todo.push(i + 400); }
        }
    }
    fn picture(&self) -> Rgb {
        let mut img = Rgb { w: 400, h: 300, px: self.paper.iter().flatten().copied().collect() };
        for (i, c) in self.colours.iter().enumerate() {
            let [x, y, w, h] = Self::swatch(i);
            for y in y - 1..=y + h { for x in x - 1..=x + w { let edge = x + 1 == Self::swatch(i)[0] || y + 1 == Self::swatch(i)[1] || x == Self::swatch(i)[0] + w || y == Self::swatch(i)[1] + h; img.px[(y * 400 + x) * 3..][..3].copy_from_slice(if edge { &[128; 3] } else { c }); } }
        }
        for [x, y, w, h] in self.nodes.iter().filter(|n| self.slow > 0 && n.value == "chosen").filter_map(|n| n.rect) {
            for y in (y - PLACE[1]) as usize..(y + h - PLACE[1]) as usize { let row = (y * 400 + (x - PLACE[0]) as usize) * 3; img.px[row..row + w as usize * 3].fill(150); }
        }
        img
    }
    fn at(&self, x: usize, y: usize) -> [u8; 3] { self.paper[y * 400 + x] }
    /// Two lines of three words are to be seen; the first goes when both are typed. Then the result.
    fn read(&self) -> Vec<Node> {
        let mut out = self.nodes.clone();
        let text = |k: String, name: &str, r: [f64; 4]| { let mut n = Node::new(&k, "text", name, ""); n.rect = Some(r); n };
        let done = self.typed.split(' ').count().saturating_sub(1);
        if !self.words.is_empty() && self.typed.split_whitespace().count() >= self.words.len() && self.typed.ends_with(self.words[self.words.len() - 1]) {
            for (i, (name, value)) in [("wpm", "151"), ("acc", "99%")].iter().enumerate() {
                out.push(text(name.to_string(), name, [120. + 100. * i as f64, 90., 40., 14.]));
                out.push(text(format!("{name} is"), value, [120. + 100. * i as f64, 110., 40., 20.]));
            }
            return out;
        }
        let top = done / 3;
        for (i, w) in self.words.iter().enumerate().skip(top.saturating_sub(1) * 3).take(6) {
            out.push(text(format!("w{i}"), w, [120. + 90. * (i % 3) as f64, 120. + 34. * (i / 3 - top.saturating_sub(1)) as f64, 70., 24.]));
        }
        out
    }
}
#[derive(Clone)]
struct Easel(Arc<Mutex<World>>);
impl Hands for Easel {
    fn place(&self) -> [f64; 4] { PLACE }
    fn frame(&mut self, _: usize) -> Result<Rgb> {
        let mut w = self.0.lock().unwrap();
        if let Some((until, old)) = &w.still { if std::time::Instant::now() < *until { return Ok(Rgb { w: old.w, h: old.h, px: old.px.clone() }); } }
        if let Some(c) = w.next.take() { w.colour = c; }
        if let Some((left, at)) = w.coming.take() { if left == 0 { w.pour(at) } else { w.coming = Some((left - 1, at)) } }
        Ok(w.picture())
    }
    fn key(&mut self, key: &str, down: bool) -> Result<()> {
        let mut w = self.0.lock().unwrap();
        if w.keys { if down && (key == "f" || key == "b") { w.pouring = key == "f"; } return Ok(()); }
        if down { w.typed.push_str(if key == "space" { " " } else { key }); let n = w.typed.len(); w.set((n % 390) as f64, 80., [9; 3]); w.set((n % 390) as f64, 81., [9; 3]); }
        Ok(())
    }
    fn mouse(&mut self, what: Mouse, _: bool, at: Point) -> Result<()> {
        let mut w = self.0.lock().unwrap();
        let p = (at.0 - PLACE[0], at.1 - PLACE[1]);
        w.log.push(format!("{what:?}"));
        if what == Mouse::Down && (w.opened || w.choose(p)) { return Ok(()); }
        if w.picky && !w.lent { return Ok(()); }
        match what {
            Mouse::Down => { let now = w.paper.clone(); w.before.push(now); if w.pouring && w.slow > 0 { w.coming = Some((w.slow, p)) } else if w.pouring { w.pour(p) } else { w.line(p, p); w.pen = Some(p); } }
            Mouse::Drag => if let Some(from) = w.pen {
                w.moves += 1;
                if !w.busy.contains(&(w.moves - 1)) { w.line(from, p); w.pen = Some(p); }
            },
            Mouse::Up => w.pen = None,
            _ => {}
        }
        Ok(())
    }
    fn turn(&mut self, _: i32, _: i32) -> Result<()> { Ok(()) }
    fn wheel(&mut self, _: i32) -> Result<()> { Ok(()) }
    fn lend(&mut self, real: bool) -> Result<bool> { let mut w = self.0.lock().unwrap(); w.lent = real && w.lendable; Ok(w.lent) }
    fn free(&mut self) -> Result<()> {
        let w = self.0.lock().unwrap();
        if w.patience.is_some_and(|n| w.log.len() >= n) { Err("You took over the mouse".into()) } else { Ok(()) }
    }
}
impl Desktop for Easel {
    fn own_drag(&self) -> bool { !self.0.lock().unwrap().known }
    fn can_play(&self) -> bool { true }
    fn hands(&mut self) -> Result<Box<dyn Hands>> { Ok(Box::new(self.clone())) }
    fn capture_rgb(&mut self) -> Result<(Rgb, [f64; 4])> { Ok((self.0.lock().unwrap().picture(), PLACE)) }
    fn capture(&mut self, _: bool) -> Result<Shot> { Ok(Shot { jpeg: vec![1], size: (400, 300), rect: PLACE, thumb: Thumb { w: 4, h: 3, px: vec![1; 12] }, ..Default::default() }) }
    fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> {
        let mut w = self.0.lock().unwrap();
        let p = (x - PLACE[0], y - PLACE[1]);
        w.dabs.push(p);
        if w.pouring { w.pour(p) } else { w.line(p, p) }
        Ok(())
    }
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { self.0.lock().unwrap().name.into() }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.0.lock().unwrap().read()) }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        let mut w = self.0.lock().unwrap();
        match (i, op) {
            (Some(i), Op::Click) if w.nodes[i].name == "Start" => { w.name = "Browser — Keys | Typing test"; w.words = WORDS.to_vec(); }
            (Some(i), Op::Click) => w.pick(i),
            (_, Op::Key(k)) if k == "cmd+z" => if let Some(old) = w.before.pop() { w.paper = old; },
            (_, Op::Type(t)) => w.typed.push_str(t),
            _ => {}
        }
        Ok(())
    }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
}
fn button(name: &str, r: [f64; 4]) -> Node { let mut n = Node::new(name, "button", name, ""); (n.click, n.rect) = (true, Some(r)); n }
fn field(name: &str) -> Node { let mut n = Node::new("field", "textfield", name, ""); (n.edit, n.rect) = (true, Some([120., 300., 200., 24.])); n }
fn world(name: &'static str, request: &str, nodes: Vec<Node>, words: Vec<&'static str>) -> (Arc<Mutex<World>>, Session) {
    let w = Arc::new(Mutex::new(World { name, paper: vec![PAPER; 400 * 300], nodes, words, ..Default::default() }));
    let mut s = Session::new(Box::new(Easel(w.clone())), true);
    s.approve = Approve::Risky;
    s.user_request = request.into();
    s.observe(None, &Allow).unwrap();
    (w, s)
}
fn paint(request: &str) -> (Arc<Mutex<World>>, Session) {
    world("Paint", request, vec![button("Pencil", [104., 60., 20., 20.]), button("Fill", [104., 90., 20., 20.])], vec![])
}
fn draw(s: &mut Session, area: [u32; 4], shapes: &str, gate: &dyn Gate) -> Result<Value> { s.run(&Step::Sketch { area, shapes: shapes.into() }, gate) }
fn pick(s: &mut Session, name: &str) { let id = s.find(name, |n| n.click).unwrap(); s.run(&Step::Click { id, expect: None }, &Allow).unwrap(); }

#[test]
fn a_picture_is_drawn_and_painted() {
    let (w, mut s) = paint("draw a wall with a window");
    assert!(draw(&mut s, [100, 50, 200, 200], "rect 0 0 100 100", &Allow).unwrap_err().contains("look first"));
    s.run(&Step::Look, &Allow).unwrap();
    let gate = Ask::new(false);
    // Nobody has to be asked: this is what the request is about.
    let v = draw(&mut s, [100, 50, 200, 200], "rect 0 0 100 100; rect 30 30 20 20; line 70 0 70 100", &gate).unwrap();
    assert!(v["verified"] == true && gate.1.borrow().is_empty(), "{v}");
    { let w = w.lock().unwrap(); assert!(w.at(200, 50) == [0; 3] && w.at(120, 70) == PAPER && w.pen.is_none() && w.log.last().unwrap() == "Up"); }
    pick(&mut s, "Fill");
    // One dot paints the whole wall, on both sides of the line, and leaves the window.
    let v = draw(&mut s, [100, 50, 200, 200], "dot 10 10", &Allow).unwrap();
    { let w = w.lock().unwrap(); assert!(w.at(120, 70) == [200, 30, 30] && w.at(270, 150) == [200, 30, 30] && w.at(180, 130) == PAPER && w.at(50, 20) == PAPER, "{v}"); }
    let white = s.unpainted();
    assert!(white.is_empty(), "small ones are left out: {white:?}");
    // Outside of all shapes it would run over the page, unless that is what it is for.
    let v = draw(&mut s, [0, 0, 400, 300], "dot 5 95", &Allow).unwrap();
    assert!(v["note"].as_str().unwrap().contains("taken back") && w.lock().unwrap().at(20, 285) == PAPER, "{v}");
    draw(&mut s, [0, 0, 400, 300], "back 5 95", &Allow).unwrap();
    assert!(w.lock().unwrap().at(20, 285) == [200, 30, 30]);
}

const RED: [u8; 3] = [255, 14, 0];
const YELLOW: [u8; 3] = [250, 255, 8];
const GREEN: [u8; 3] = [0, 121, 2];
const BROWN: [u8; 3] = [120, 59, 0];
const SKY: [u8; 3] = [118, 254, 255];
/// A paint program with colours that have no names, as most have.
fn colours(request: &str, tools: &[&str]) -> (Arc<Mutex<World>>, Session) {
    let nodes = tools.iter().enumerate().map(|(i, name)| button(name, [104., 60. + 24. * i as f64, 20., 20.])).collect();
    let (w, mut s) = world("Paint", request, nodes, vec![]);
    w.lock().unwrap().colours = vec![[0; 3], [120; 3], [121, 3, 0], GREEN, [10, 0, 120], BROWN, [123, 0, 119], [40, 111, 254], PAPER, [187; 3], RED, YELLOW, [0, 255, 11], SKY, [255, 0, 254], [255, 125, 54]];
    s.run(&Step::Look, &Allow).unwrap();
    (w, s)
}
/// A house: its door stands in the wall, the roof hides the top of the wall, a sun, grass and the sky.
const HOUSE: &str = "rect 30 45 40 45 yellow; triangle 22 50 50 12 78 50 red; rect 45 65 10 25 brown; circle 88 14 7 #ffe600; line 80 40 95 40 blue; circle 36 60 1.5 black; back light blue";

/// Tools that are only little pictures, tools that only keys choose, and none but the pen that is in the hand:
/// every part gets its colour all the same.
#[test]
fn tools_without_a_name_colour_it_too() {
    const PARTS: &str = "rect 10 40 40 45 yellow; circle 75 30 14 red; rect 65 60 20 30 green";
    for (name, tools, keys, by_hand) in [("Google Chrome", &["✏\u{fe0f}", "Fill"][..], false, false), ("Google Chrome", &[][..], true, false), ("Google Chrome", &[][..], false, true), ("Paint", &[][..], false, true)] {
        let (w, mut s) = colours("draw a sign", tools);
        { let mut w = w.lock().unwrap(); (w.name, w.keys) = (name, keys); }
        let v = draw(&mut s, [40, 10, 340, 240], PARTS, &Allow).unwrap();
        let w = w.lock().unwrap();
        let share = |[l, t, r, b]: [f64; 4], c: [u8; 3]| { let all: Vec<bool> = (0..400).map(|i| w.at((40. + (l + (r - l) * (i % 20) as f64 / 19.) * 3.4) as usize, (10. + (t + (b - t) * (i / 20) as f64 / 19.) * 2.4) as usize) == c).collect(); all.iter().filter(|x| **x).count() };
        let got = [share([14., 44., 46., 80.], YELLOW), share([70., 25., 80., 35.], RED), share([68., 64., 82., 86.], GREEN)];
        assert!(got.iter().all(|n| *n > if by_hand { 170 } else { 395 }), "{name} {tools:?} {keys}: {got:?} {v}");
        assert!(!v["note"].as_str().unwrap_or_default().contains("did not get their colour") && v["note"].is_null() != by_hand, "{name} {tools:?} {keys}: {v}");
        assert!(!w.keys || !w.pouring || w.pen.is_none());
    }
}

/// One line of the model, and every part has its colour: tools and colours are found by code.
#[test]
fn a_picture_with_colours_takes_one_sketch() {
    let (w, mut s) = colours("draw a house", &["Pencil", "Fill With Color"]);
    let gate = Ask::new(false);
    let v = draw(&mut s, [40, 10, 340, 240], HOUSE, &gate).unwrap();
    let w = w.lock().unwrap();
    // On the grid of the box: 3.4 pixels across and 2.4 down.
    let at = |x: f64, y: f64| w.at((40. + x * 3.4) as usize, (10. + y * 2.4) as usize);
    assert!(v["verified"] == true && v["note"].is_null() && gate.1.borrow().is_empty(), "{v}");
    assert_eq!([at(60., 80.), at(50., 35.), at(50., 78.), at(88., 14.), at(5., 5.), at(5., 95.), at(75., 80.)], [YELLOW, RED, BROWN, YELLOW, SKY, SKY, SKY], "wall, roof, door, sun, and the sky all around");
    // The roof hides the edge of the wall behind it: no line runs through its red.
    assert!((35..65).all(|x| at(x as f64, 45.) == RED), "{:?}", (35..65).map(|x| at(x as f64, 45.)).collect::<Vec<_>>());
    assert!(at(87., 40.) == [40, 111, 254] && at(36., 60.) == [0; 3], "a line has its colour, a small one is filled with the pen");
    assert!(w.pen.is_none() && w.log.iter().filter(|l| *l == "Down").count() < 30, "{}", w.log.iter().filter(|l| *l == "Down").count());
}

/// A tool that lights up is no paint: what comes a moment later is not poured twice.
#[test]
fn a_background_that_comes_late_is_poured_once() {
    let (w, mut s) = colours("fill the canvas yellow", &["Pencil", "Fill"]);
    w.lock().unwrap().slow = 3;
    let v = draw(&mut s, [40, 10, 340, 240], "back yellow", &Allow).unwrap();
    let w = w.lock().unwrap();
    assert!(v["verified"] == true && w.at(200, 100) == YELLOW, "{v}");
    assert_eq!(w.log.iter().filter(|l| *l == "Down").count(), 3, "the tool, the colour and the paint");
}

/// A picture that somebody else drew: a wall, a door that stands in it, a roof and a red ring.
fn theirs(request: &str, tools: &[&str]) -> (Arc<Mutex<World>>, Session) {
    let (w, mut s) = colours(request, tools);
    {
        let mut w = w.lock().unwrap();
        let mut trace = |c: [u8; 3], line: &[Point]| { w.colour = c; for p in line.windows(2) { w.line(p[0], p[1]); } };
        trace([0; 3], &[(100., 120.), (240., 120.), (240., 230.), (100., 230.), (100., 120.)]);
        trace([0; 3], &[(150., 230.), (150., 170.), (180., 170.), (180., 230.)]);
        trace([0; 3], &[(90., 120.), (170., 50.), (250., 120.), (90., 120.)]);
        let ring: Vec<Point> = (0..=40).map(|i| { let a = i as f64 / 40. * std::f64::consts::TAU; (320. + 30. * a.cos(), 80. + 30. * a.sin()) }).collect();
        trace(RED, &ring);
        w.colour = [0; 3];
    }
    s.run(&Step::Look, &Allow).unwrap();
    (w, s)
}
fn many(w: &World, c: [u8; 3]) -> usize { w.paper.iter().filter(|p| **p == c).count() }

/// What is there already gets its colour from edge to edge, whoever drew it: not a dot, not the
/// line that was hit, and not everything around it.
#[test]
fn a_picture_of_somebody_else_is_coloured() {
    let tools = ["Pencil", "Fill With Color"];
    let (lines, ring) = { let (w, _) = theirs("", &tools); let w = w.lock().unwrap(); (many(&w, [0; 3]), many(&w, RED)) };
    // The point, where the fill ought to be seen, where it ought not to, and how much of it at least.
    std::thread::scope(|all| for (request, area, shapes, colour, there, least) in [
        ("make the door blue", [145, 165, 40, 70], "fill 50 50 blue", [40, 111, 254], (165, 200), 1500),
        ("make the roof green", [90, 48, 160, 75], "fill 50 60 green", GREEN, (170, 90), 4200),
        // On its line, and on the edge of the box.
        ("make the door blue", [150, 170, 30, 60], "fill 0 40 blue", [40, 111, 254], (165, 200), 1500),
        ("fill the circle with yellow", [285, 45, 70, 70], "fill 50 50 yellow", YELLOW, (320, 80), 2000),
        // The wall, and not its door: the box is the one of the wall.
        ("colour the wall brown", [98, 118, 145, 115], "fill 12 50 brown", BROWN, (120, 200), 12000),
        // Written as a shape once more: it is not drawn on top of it.
        ("make the door blue", [0, 0, 400, 300], "rect 37.5 56.7 7.5 20 blue", [40, 111, 254], (165, 200), 1500),
        ("make the roof green", [90, 50, 160, 70], "triangle 0 100 50 0 100 100 green", GREEN, (170, 90), 4200),
    ] { for lost in [0, 1, 2] { all.spawn(move || {
        let (w, mut s) = theirs(request, &tools);
        w.lock().unwrap().lost = lost;
        let v = draw(&mut s, area, shapes, &Allow).unwrap();
        let w = w.lock().unwrap();
        assert!(v["verified"] == true && v["note"].is_null() && w.at(there.0, there.1) == colour, "{request} {shapes} {lost}: {v}");
        let n = many(&w, colour);
        assert!(n >= least && n < least * 3 / 2 + 900 && many(&w, [0; 3]) == lines && many(&w, RED) == ring && w.at(20, 20) == PAPER, "{request} {shapes} {lost}: {n}, {} of {lines}", many(&w, [0; 3]));
    }); } });
    // Its line only, aimed at from the middle or on the line. Its edges are soft in most apps.
    std::thread::scope(|all| for (at, soft) in [("50 50", false), ("50 4", false), ("50 50", true), ("50 4", true), ("50 0", true)] { all.spawn(move || {
        let (w, mut s) = theirs("make the outline of the circle green", &tools);
        if soft {
            let mut w = w.lock().unwrap();
            let old = w.paper.clone();
            let red = |x: usize, y: usize| old[y * 400 + x] == RED;
            for y in 40..120 { for x in 280..360 { if !red(x, y) && (red(x - 1, y) || red(x + 1, y) || red(x, y - 1) || red(x, y + 1)) { let far = (x * 7 + y * 3) % 5; w.set(x as f64, y as f64, [255, 120 + 15 * far as u8, 118 + 15 * far as u8]); } } }
            drop(w);
            s.run(&Step::Look, &Allow).unwrap();
        }
        let v = draw(&mut s, [288, 48, 64, 64], &format!("outline {at} green"), &Allow).unwrap();
        let w = w.lock().unwrap();
        assert!(v["verified"] == true && many(&w, RED) == 0 && many(&w, GREEN) == ring && w.at(320, 80) == PAPER && many(&w, [0; 3]) == lines, "{at} {soft}: {v}");
    }); });
    // The box is the one of the wall, and the point in it hits the door: the wall is meant.
    let (w, mut s) = theirs("colour the wall brown", &tools);
    let v = draw(&mut s, [100, 120, 140, 110], "fill 46 70 brown", &Allow).unwrap();
    { let w = w.lock().unwrap(); assert!(v["verified"] == true && w.at(120, 200) == BROWN && w.at(165, 200) == PAPER, "{v}"); }
    // It has that colour by now: that is done, and nothing is poured over it.
    let clicks = w.lock().unwrap().log.len();
    let v = draw(&mut s, [100, 120, 140, 110], "fill 80 50 brown", &Allow).unwrap();
    assert!(v["verified"] == true && w.lock().unwrap().log.len() == clicks, "{v}");
    // The background is what goes to the edge of the paper, and no wall, roof or circle, white as they are.
    let (w, mut s) = theirs("change the background to light blue", &tools);
    let v = draw(&mut s, [0, 0, 400, 255], "back light blue", &Allow).unwrap();
    { let w = w.lock().unwrap(); assert!(v["verified"] == true && [w.at(20, 20), w.at(390, 240), w.at(280, 200)] == [SKY; 3] && [w.at(120, 200), w.at(165, 200), w.at(170, 90), w.at(320, 80)] == [PAPER; 4], "{v}"); }
    // A line that goes on in others is not only the one that is meant.
    let (w, mut s) = theirs("make the outline of the door green", &tools);
    let v = draw(&mut s, [148, 168, 34, 64], "outline 50 50 green", &Allow).unwrap();
    assert!(v["verified"] != true && v["note"].as_str().unwrap().contains("part of a larger one") && many(&w.lock().unwrap(), [0; 3]) == lines, "{v}");
    // Aimed beside it: nothing is painted, and it is told why.
    let (w, mut s) = theirs("make the door blue", &tools);
    let v = draw(&mut s, [10, 10, 60, 60], "fill 50 50 blue", &Allow).unwrap();
    assert!(v["verified"] != true && v["note"].as_str().unwrap().contains("no closed area") && many(&w.lock().unwrap(), [40, 111, 254]) == 0, "{v}");
}

/// A house as small models write it: with the names that web pages have for colours, in one word.
const COTTAGE: &str = "rect 15 40 70 50 burlywood; triangle 8 42 50 8 92 42 red; rect 42 62 16 28 saddlebrown; rect 21 48 14 16 lightblue; rect 65 48 14 16 lightblue; line 28 48 28 64 black; line 21 56 35 56 black";

/// Every part gets its colour, however that is written, and what is no colour is told.
#[test]
fn colours_of_web_pages_are_understood() {
    let (w, mut s) = colours("draw a house with a red roof", &["Pencil", "Fill"]);
    let v = draw(&mut s, [20, 10, 360, 240], COTTAGE, &Allow).unwrap();
    let at = |x: f64, y: f64| w.lock().unwrap().at((20. + x * 3.6) as usize, (10. + y * 2.4) as usize);
    assert!(v["verified"] == true && v["note"].is_null(), "{v}");
    assert!(at(50., 30.) == RED && ![at(18., 80.), at(50., 80.), at(24., 52.), at(31., 60.), at(72., 60.)].contains(&PAPER), "{:?}", [at(18., 80.), at(50., 80.), at(24., 52.), at(31., 60.), at(72., 60.)]);
    // All four panes of the window with the cross, and the wall is another colour than its door.
    assert!(at(24., 52.) == at(31., 52.) && at(24., 60.) == at(31., 60.) && at(24., 52.) == at(72., 60.) && at(18., 80.) != at(50., 80.));
    let (_, mut s) = colours("draw a ball", &["Pencil", "Fill"]);
    let v = draw(&mut s, [20, 10, 360, 240], "circle 30 50 20 blurple; circle 70 50 20 octarine", &Allow).unwrap();
    assert!(v["note"].as_str().is_some_and(|n| n.contains("\"blurple\" and \"octarine\" are no colours I know")), "{v}");
}

/// A touch-up of its own picture: each point in the box of the picture is for the part that is there, and
/// neither for the background nor for the largest thing. What has its colour keeps it.
#[test]
fn its_own_picture_is_touched_up_at_the_points() {
    let red = |w: &World| many(w, RED);
    for shapes in ["fill 50 80 blue; fill 28 56 yellow; fill 72 56 yellow; fill 50 25 gray", "fill 200 202 blue; fill 121 144 yellow; fill 279 144 yellow; fill 200 70 gray"] {
        let (w, mut s) = colours("draw a house with a red roof", &["Pencil", "Fill"]);
        // The door and the windows have got no colour yet.
        draw(&mut s, [20, 10, 360, 240], &COTTAGE.replace(" saddlebrown", "").replace(" lightblue", ""), &Allow).unwrap();
        s.run(&Step::Look, &Allow).unwrap();
        let (roof, begun) = (red(&w.lock().unwrap()), Instant::now());
        let at = |x: f64, y: f64| w.lock().unwrap().at((20. + x * 3.6) as usize, (10. + y * 2.4) as usize);
        let wall = at(18., 80.);
        // On the grid, and once more in the pixels of the screenshot.
        let v = draw(&mut s, [20, 10, 360, 240], shapes, &Allow).unwrap();
        assert!(wall != PAPER && v["verified"] == true && at(50., 80.) == [40, 111, 254] && [at(24., 52.), at(31., 60.), at(72., 60.)] == [YELLOW; 3], "{shapes}: {v} {:?}", [at(50., 80.), at(24., 52.), at(31., 60.), at(72., 60.)]);
        assert!(red(&w.lock().unwrap()) == roof && at(18., 80.) == wall && at(3., 5.) == PAPER && v["note"].as_str().is_some_and(|n| n.contains("keeps it")), "{shapes}: {v}");
        assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
        // Nor does the wall get the colour of the door, or the red that is for the roof.
        let v = draw(&mut s, [20, 10, 360, 240], "fill 18 80 sienna; fill 18 80 red", &Allow).unwrap();
        assert!(v["verified"] == true && at(18., 80.) == wall, "{v}");
        // Beside the house there is only paper, and `fill` is not for that.
        let v = draw(&mut s, [20, 10, 360, 240], "fill 3 80 green", &Allow).unwrap();
        assert!(v["verified"] == false && at(3., 80.) == PAPER && many(&w.lock().unwrap(), GREEN) == 0, "{v}");
    }
    // The person says something new, or the red one was forgotten.
    for (first, then) in [(COTTAGE, "\nno, make the roof green"), (COTTAGE, "\nother colours please"), (&*COTTAGE.replace(" red", " yellow"), "")] {
        let (w, mut s) = colours("draw a house with a red roof", &["Pencil", "Fill"]);
        draw(&mut s, [20, 10, 360, 240], first, &Allow).unwrap();
        s.user_request.push_str(then);
        let new = if then.is_empty() { ("red", RED) } else { ("green", GREEN) };
        let v = draw(&mut s, [20, 10, 360, 240], &format!("fill 50 25 {}", new.0), &Allow).unwrap();
        assert!(w.lock().unwrap().at(200, 80) == new.1 && many(&w.lock().unwrap(), new.1) > 3000, "{then} {v}");
    }
    // It was wiped away: what is there now is looked at, and not what was.
    let (w, mut s) = colours("draw a house with a red roof", &["Pencil", "Fill"]);
    draw(&mut s, [20, 10, 360, 240], COTTAGE, &Allow).unwrap();
    w.lock().unwrap().paper = vec![PAPER; 400 * 300];
    s.run(&Step::Look, &Allow).unwrap();
    let v = draw(&mut s, [140, 150, 100, 90], "fill 50 50 blue", &Allow).unwrap();
    assert!(v["verified"] == false && many(&w.lock().unwrap(), PAPER) == 400 * 300, "{v}");
}

/// A scripted model that looks at screenshots.
struct Seeing(Script);
impl crate::providers::Model for Seeing {
    fn label(&self) -> String { self.0.label() }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on: &mut dyn FnMut(&str) -> bool) -> Result<String> { self.0.turn(user, gate, on) }
    fn sees(&self) -> bool { true }
}

/// A small model likes to go on improving. One correction is taken, and when that one fails the
/// picture is still there: it does not end with "Stopped".
#[test]
fn a_finished_picture_is_not_spoiled() {
    let (w, mut s) = colours("draw a house with a red roof", &["Pencil", "Fill"]);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Seeing(Script { replies: vec!["look", "sketch 20 10 360 240 \"rect 15 40 70 50 yellow; triangle 8 42 50 8 92 42 red\"", "sketch 20 10 360 240 \"fill 2 50 gray; fill 50 25 blurple\"", "sketch 20 10 360 240 \"fill 50 60 gray\"", "done \"x\""], prompts: prompts.clone() });
    let out = crate::agent::run(&mut s, &Allow, "draw a house with a red roof", &mut model).unwrap();
    { let w = w.lock().unwrap(); assert!(w.at(200, 70) == RED && w.at(100, 200) == YELLOW && w.at(27, 130) == PAPER, "{}", out.message); }
    assert!(out.ok && out.message.starts_with("Here is your picture") && prompts.borrow().len() == 3, "{} {}", out.message, prompts.borrow().len());
    // All of it is there, and it says so: it is not looked at again. A white wall is one that was to be white.
    for (shapes, end) in [("rect 15 40 70 50 yellow; triangle 8 42 50 8 92 42 red", "\ndone \"A house\""), ("rect 15 40 70 50 white; triangle 8 42 50 8 92 42 red", "\ndone \"A house\""), ("rect 15 40 70 50 yellow; triangle 8 42 50 8 92 42 red", "\nsketch 20 10 360 240 \"done \"")] {
        let (_, mut s) = colours("draw a house with a red roof", &["Pencil", "Fill"]);
        let prompts = Rc::new(RefCell::new(vec![]));
        let first: &str = Box::leak(format!("sketch 20 10 360 240 \"{shapes}\"{end}").into_boxed_str());
        let mut model = Seeing(Script { replies: vec!["look", first, "done \"seen\"", "done \"seen\""], prompts: prompts.clone() });
        let out = crate::agent::run(&mut s, &Allow, "draw a house with a red roof", &mut model).unwrap();
        assert!(out.ok && prompts.borrow().len() == 2 && !out.message.contains("seen"), "{shapes}: {} {}", out.message, prompts.borrow().len());
    }
    // One wall has no colour: that is worth a look.
    let (_, mut s) = colours("draw a house with a red roof", &["Pencil", "Fill"]);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Seeing(Script { replies: vec!["look", "sketch 20 10 360 240 \"rect 15 40 70 50; triangle 8 42 50 8 92 42 red\"\ndone \"A house\"", "done \"seen\"", "done \"seen\""], prompts: prompts.clone() });
    let out = crate::agent::run(&mut s, &Allow, "draw a house with a red roof", &mut model).unwrap();
    assert!(out.ok && prompts.borrow().len() == 3 && prompts.borrow()[2].contains("still white"), "{} {:?}", out.message, prompts.borrow().last());
    // There is more to do than the picture: that goes on, and the picture stays as it is.
    let request = "draw a house with a red roof, then click Save";
    let (w, mut s) = colours(request, &["Pencil", "Fill", "Save"]);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Seeing(Script { replies: vec!["look", "sketch 20 10 360 240 \"rect 15 40 70 50; triangle 8 42 50 8 92 42 red\"", "sketch 20 10 360 240 \"fill 50 60 brown\"", "sketch 20 10 360 240 \"fill 50 60 gray\"", "click \"Save\"\ndone \"Drawn and saved\"", "done \"Drawn and saved\"", "done \"Drawn and saved\""], prompts: prompts.clone() });
    let out = crate::agent::run(&mut s, &Allow, request, &mut model).unwrap();
    assert!(out.ok && w.lock().unwrap().at(100, 200) == BROWN && w.lock().unwrap().nodes[2].value == "chosen" && prompts.borrow().iter().any(|p| p.contains("the picture is finished and stays as it is")), "{} {:?}", out.message, w.lock().unwrap().at(100, 200));
}

/// Lines of other colours lie on the paint. Before it they would cut the outline open, and a white one would
/// be painted over. Nor is the picture drawn twice, when the model writes all of it once more.
#[test]
fn lines_come_after_the_paint() {
    let (w, mut s) = colours("draw a car", &["Pencil", "Fill"]);
    let car = "ellipse 50 50 40 30 blue; circle 30 80 10 black; circle 70 80 10 black; line 2 50 98 50 white; line 50 5 50 95 red; rect 40 30 20 10 light blue";
    let v = draw(&mut s, [20, 10, 360, 240], car, &Allow).unwrap();
    let at = |x: f64, y: f64| w.lock().unwrap().at((20. + x * 3.6) as usize, (10. + y * 2.4) as usize);
    let blue = [40, 111, 254];
    assert!(v["verified"] == true && v["note"].is_null() && [at(25., 40.), at(75., 40.), at(25., 60.), at(75., 60.)] == [blue; 4], "{v} {:?}", [at(25., 40.), at(75., 40.), at(25., 60.), at(75., 60.)]);
    assert!(at(25., 50.) == PAPER && at(50., 60.) == RED && at(3., 5.) == PAPER && at(97., 95.) == PAPER, "{:?}", [at(25., 50.), at(50., 60.), at(3., 5.)]);
    let (before, pressed) = { let w = w.lock().unwrap(); (w.paper.clone(), w.log.iter().filter(|l| *l == "Down").count()) };
    s.run(&Step::Look, &Allow).unwrap();
    let v = draw(&mut s, [20, 10, 360, 240], &car.replace("40 30 blue", "39 31 blue"), &Allow).unwrap();
    { let w = w.lock().unwrap(); assert!(v["verified"] == true && v["note"].as_str().is_some_and(|n| n.contains("not drawn again")) && w.paper == before && w.log.iter().filter(|l| *l == "Down").count() == pressed, "{v}"); }
    // Something new in it is drawn, and so is all of it when the person asks once more.
    draw(&mut s, [20, 10, 360, 240], "circle 90 12 6 yellow", &Allow).unwrap();
    assert!(at(90., 12.) == YELLOW);
    s.user_request.push_str("\nagain, please");
    let v = draw(&mut s, [20, 10, 360, 240], car, &Allow).unwrap();
    assert!(v["note"].as_str().is_none_or(|n| !n.contains("not drawn again")), "{v}");
}
/// An app that is busy for a moment misses a corner. That is closed before paint can run out there, and
/// the line that cut it off is painted over.
#[test]
fn a_corner_that_was_missed_is_closed() {
    for busy in [2..5, 6..8, 9..12] {
        let (w, mut s) = colours("draw a sign", &["Pencil", "Fill"]);
        w.lock().unwrap().busy = busy.clone();
        let v = draw(&mut s, [20, 10, 360, 240], "rect 10 10 80 80 red; rect 40 40 20 20 yellow", &Allow).unwrap();
        let w = w.lock().unwrap();
        let at = |x: f64, y: f64| w.at((20. + x * 3.6) as usize, (10. + y * 2.4) as usize);
        assert!(v["verified"] == true && v["note"].is_null() && [at(4., 4.), at(96., 4.), at(96., 96.), at(4., 96.)] == [PAPER; 4], "{busy:?} {v}");
        // Red up to its corners, and nothing dark within.
        for (x, y) in [(13., 14.), (87., 14.), (87., 86.), (13., 86.), (25., 25.), (75., 25.), (75., 75.), (25., 75.)] { assert!(at(x, y) == RED, "{busy:?}: {x} {y} {:?}", at(x, y)); }
        let dark = (0..76).flat_map(|i| (0..76).map(move |j| (12. + i as f64, 12. + j as f64))).filter(|(x, y)| !((37. ..63.).contains(x) && (37. ..63.).contains(y)) && at(*x, *y) == [0; 3]).count();
        // The line across had about a thousand. Close to the outline a bit of it stays.
        assert!(dark < 130, "{busy:?}: {dark}");
    }
}
/// The sun in an orange sky is another yellow, also where both would get the same one.
#[test]
fn things_of_two_colours_stay_two() {
    let (w, mut s) = colours("draw a sunset", &["Pencil", "Fill"]);
    let v = draw(&mut s, [20, 10, 360, 240], "rect 5 5 90 60 #ffb347; circle 50 40 15 #ffd34f; line 5 60 95 60 darkblue", &Allow).unwrap();
    let at = |x: f64, y: f64| w.lock().unwrap().at((20. + x * 3.6) as usize, (10. + y * 2.4) as usize);
    assert!(v["verified"] == true && at(12., 15.) != at(50., 40.) && ![at(12., 15.), at(50., 40.)].contains(&PAPER), "{v} {:?}", [at(12., 15.), at(50., 40.)]);
    assert!(at(20., 60.) == [10, 0, 120], "{:?}", at(20., 60.));
}

/// Without a fill tool a large area is covered all over by hand, or not at all: no stripes.
#[test]
fn nobody_wants_stripes() {
    let (w, mut s) = theirs("add a tree beside the house", &["Pencil", "Eraser"]);
    let before = w.lock().unwrap().paper.clone();
    let v = draw(&mut s, [98, 118, 145, 115], "fill 12 50 brown", &Allow).unwrap();
    assert!(v["verified"] == false && v["note"].as_str().is_some_and(|n| n.contains("too thin to cover it")) && w.lock().unwrap().paper == before, "{v}");
}

/// "The whole house": what was forgotten is named, with its box, and nothing that was not asked for.
#[test]
fn parts_that_were_forgotten_are_named() {
    let tools = ["Pencil", "Fill"];
    let (_, mut s) = theirs("color in the whole house", &tools);
    draw(&mut s, [145, 165, 40, 70], "fill 50 50 blue", &Allow).unwrap();
    draw(&mut s, [98, 118, 145, 115], "fill 12 50 brown", &Allow).unwrap();
    let left = s.unpainted();
    // The roof. The ring stands apart from the house.
    assert!(left.len() == 1 && left[0].split(' ').map(|n| n.parse::<f64>().unwrap()).zip([94., 53., 152., 66.]).all(|(a, b)| (a - b).abs() < 6.), "{left:?}");
    draw(&mut s, [90, 48, 160, 75], "fill 50 60 green", &Allow).unwrap();
    assert!(s.unpainted().is_empty(), "{:?}", s.unpainted());
    let (_, mut s) = theirs("make the door blue", &tools);
    draw(&mut s, [145, 165, 40, 70], "fill 50 50 blue", &Allow).unwrap();
    assert!(s.unpainted().is_empty(), "only the door was asked for");
}

/// One part of two was missed: that is told, and it is no app that takes no lines.
#[test]
fn a_part_that_was_missed_is_done_after_all() {
    let (w, mut s) = theirs("make the roof green and the door blue", &["Pencil", "Fill"]);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["sketch 90 48 160 75 \"fill 50 60 green\"\nsketch 0 0 60 60 \"fill 50 50 blue\"\ndone \"Coloured\"", "sketch 145 165 40 70 \"fill 50 50 blue\"\ndone \"The roof is green and the door is blue 🎨\"", "done \"The roof is green and the door is blue 🎨\"", "done \"The roof is green and the door is blue 🎨\""], prompts: prompts.clone() };
    let out = crate::agent::run(&mut s, &Allow, "make the roof green and the door blue", &mut model).unwrap();
    let w = w.lock().unwrap();
    assert!(out.ok && !out.message.contains("Stopped") && w.at(170, 90) == GREEN && w.at(165, 200) == [40, 111, 254] && w.at(30, 30) == PAPER, "{}", out.message);
    assert!(prompts.borrow()[1].contains("no closed area is at that point"), "{}", prompts.borrow()[1]);
    // The same in one line: one of the two is there, and that is known.
    let (_, mut s) = theirs("make the roof green and the door blue", &["Pencil", "Fill"]);
    let v = draw(&mut s, [90, 48, 160, 190], "fill 50 20 green; fill 2 5 blue", &Allow).unwrap();
    assert!(v["verified"] == false && v["drew"] == true && v["note"].as_str().unwrap().contains("the other 1 of 2 are done"), "{v}");
}

/// Where the line has a gap, the paint of the fill tool runs out: it is taken back, and the pen does it.
#[test]
fn paint_does_not_run_out_through_a_gap() {
    std::thread::scope(|all| for (tools, gap, lost) in [(&["Pencil", "Fill"][..], 6, 0), (&["Pencil", "Fill"][..], 6, 1), (&["Pencil", "Fill"][..], 6, 2), (&["Pencil", "Eraser"][..], 0, 0), (&["Pencil", "Eraser"][..], 0, 2)] { all.spawn(move || {
        let (w, mut s) = theirs("make the door blue", tools);
        { let mut w = w.lock().unwrap(); for y in 200..200 + gap { for x in 146..154 { w.set(x as f64, y as f64, PAPER); } } }
        s.run(&Step::Look, &Allow).unwrap();
        let lines = many(&w.lock().unwrap(), [0; 3]);
        w.lock().unwrap().lost = lost;
        let v = draw(&mut s, [145, 165, 40, 70], "fill 50 50 blue", &Allow).unwrap();
        let w = w.lock().unwrap();
        let blue = |x: std::ops::Range<usize>, y: std::ops::Range<usize>| y.flat_map(|y| x.clone().map(move |x| (x, y))).filter(|(x, y)| w.at(*x, *y) == [40, 111, 254]).count();
        assert!(v["verified"] == true && blue(152..179, 172..229) > 1100 && blue(102..146, 122..229) < 40 && w.at(20, 20) == PAPER && w.at(120, 200) == PAPER && many(&w, [0; 3]) == lines, "{tools:?} {lost} {} {}: {v}", blue(152..179, 172..229), blue(102..146, 122..229));
    }); });
}

/// "Make the roof red" with a picture in front: one reply that says which part, and no shape is drawn.
#[test]
fn a_part_of_a_picture_gets_another_colour_in_one_reply() {
    let (w, mut s) = theirs("make the roof green and the door blue", &["Pencil", "Fill"]);
    let lines = many(&w.lock().unwrap(), [0; 3]);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["sketch 90 48 160 75 \"fill 50 60 green\"\nsketch 145 165 40 70 \"fill 50 50 blue\"\ndone \"Coloured 🎨\"", "done \"The roof is green and the door is blue 🎨\""], prompts: prompts.clone() };
    let out = crate::agent::run(&mut s, &Allow, "make the roof green and the door blue", &mut model).unwrap();
    let w = w.lock().unwrap();
    assert!(out.ok && w.at(170, 90) == GREEN && w.at(165, 200) == [40, 111, 254] && many(&w, [0; 3]) == lines, "{} {:?}", out.message, prompts.borrow().last());
    assert!(prompts.borrow()[0].contains("COLOURING.") && !prompts.borrow()[0].contains("DRAWING."), "{}", prompts.borrow()[0]);
}

/// "Paint the house", and one stands there: that one gets the colours, and the parts that were left out
/// are named. On bare paper the same words ask for a picture.
#[test]
fn what_stands_there_is_painted_and_not_drawn_again() {
    let first = |request: &str, there: bool| {
        let (w, mut s) = if there { theirs(request, &["Pencil", "Fill"]) } else { colours(request, &["Pencil", "Fill"]) };
        let (lines, prompts) = (many(&w.lock().unwrap(), [0; 3]), Rc::new(RefCell::new(vec![])));
        let mut replies = vec!["sketch 145 165 40 70 \"fill 50 50 blue\"\ndone \"Painted\"", "sketch 90 48 160 75 \"fill 50 60 green\"\ndone \"Painted it\""];
        replies.extend(["done \"Painted it\""; 12]);
        let mut model = Seeing(Script { replies, prompts: prompts.clone() });
        let _ = crate::agent::run(&mut s, &Allow, request, &mut model);
        let (w, said) = (w.lock().unwrap(), prompts.borrow().clone());
        (said, w.at(170, 90) == GREEN && w.at(165, 200) == [40, 111, 254] && many(&w, [0; 3]) == lines)
    };
    let (said, painted) = first("paint the house", true);
    assert!(said[0].contains("COLOURING.") && said[0].contains("nowhere in the picture") && !said[0].contains("DRAWING."), "{}", said[0]);
    assert!(said[1].contains("no colour yet") && painted, "{}", said[1]);
    let bare = &first("paint the house", false).0[0];
    assert!(bare.contains("DRAWING."), "{bare}");
    // What is to go beside a thing is told where that stands and what is free there.
    let beside = &first("draw a tree next to the house", true).0[0];
    assert!(beside.contains("DRAWING.") && beside.contains("stands in the picture already") && beside.contains("free left of it") && !beside.contains("largest free area of the screenshot"), "{beside}");
    assert!(first("draw a tree next to the house", false).0[0].contains("largest free area of the screenshot"));
}

/// A click that got lost, a dab where paint should be, and the colour from before are all noticed.
#[test]
fn paint_that_did_not_come_is_poured_again() {
    for lost in 1..=4 {
        let (w, mut s) = colours("draw a box", &["Pencil", "Fill"]);
        draw(&mut s, [40, 10, 340, 240], "rect 5 5 20 20 green", &Allow).unwrap();
        // The pen and its black, or the fill tool, or the colour are not taken by the app.
        w.lock().unwrap().lost = lost;
        let v = draw(&mut s, [40, 10, 340, 240], "rect 30 30 40 40 red; rect 75 30 20 40 yellow", &Allow).unwrap();
        let w = w.lock().unwrap();
        if lost < 3 { assert!(w.at(40 + 170, 10 + 120) == RED && w.at(40 + 289, 10 + 120) == YELLOW, "{lost}: {v}"); }
        else { assert!(w.at(40 + 170, 10 + 120) == RED || v["note"].is_string(), "{lost}: {v}"); }
    }
    // A page that stands still as a whole has not lost the click: nothing is pressed twice.
    let downs = |saves: u64| {
        let (w, mut s) = colours("draw a box", &["Pencil", "Fill"]);
        w.lock().unwrap().saves = Duration::from_millis(saves);
        let v = draw(&mut s, [40, 10, 340, 240], "rect 30 30 40 40 red; rect 75 30 20 40 yellow", &Allow).unwrap();
        let w = w.lock().unwrap();
        assert!(w.at(40 + 170, 10 + 120) == RED && w.at(40 + 289, 10 + 120) == YELLOW, "{saves}: {v}");
        w.log.iter().filter(|l| *l == "Down").count()
    };
    assert_eq!(downs(600), downs(0));
    // A busy app took the colour too late. It is chosen once more, but not so soon that it is a double click.
    for late in 1..=3 {
        let (w, mut s) = colours("draw a box", &["Pencil", "Fill"]);
        draw(&mut s, [40, 10, 340, 240], "rect 5 5 20 20 green", &Allow).unwrap();
        (w.lock().unwrap().late, w.lock().unwrap().pressed) = (late, vec![]);
        let v = draw(&mut s, [40, 10, 340, 240], "rect 30 30 40 40 red; rect 75 30 20 40 yellow", &Allow).unwrap();
        let w = w.lock().unwrap();
        assert!(!w.opened && w.at(40 + 170, 10 + 120) == RED && w.at(40 + 289, 10 + 120) == YELLOW, "{late}: {} {v}", w.opened);
    }
}

/// Without a fill tool a shape is shaded with the pen in its colour, and what stands in front stays free.
/// A snowman whose lowest ball goes on below the paper: what is not there gets no paint, neither with the
/// fill tool nor by hand, and the ball keeps its line.
#[test]
fn what_lies_beyond_the_paper_is_left_alone() {
    let (w, mut s) = colours("draw a snowman", &["Pencil", "Fill with color"]);
    { let mut w = w.lock().unwrap(); w.ends = 210; w.paper[210 * 400..258 * 400].fill([49, 131, 221]); }
    let v = draw(&mut s, [120, 30, 160, 170], "circle 50 25 18 white; circle 50 88 40 white; circle 50 70 3 red", &Allow).unwrap();
    let w = w.lock().unwrap();
    assert!(v["verified"] == true && !v["note"].as_str().unwrap_or_default().contains("shaded"), "{v}");
    assert!(w.dabs.iter().all(|p| p.1 < 210.) && many(&w, RED) > 20, "{:?}", w.dabs);
    // Its line is whole on both sides, just above the end of the paper.
    let ink = |xs: std::ops::Range<usize>| xs.into_iter().any(|x| w.at(x, 205)[0] < 60);
    assert!(ink(100..200) && ink(200..300) && w.at(200, 200) == PAPER);
}
/// Only a pen: the ground is a line around what stands on it, and nothing runs through the house.
#[test]
fn the_ground_is_a_line_where_there_is_only_a_pen() {
    let scene = "sketch 30 10 360 240 \"rect 0 0 100 100 #cfe9f7; rect 0 70 100 30 green\"\nsketch 30 10 360 240 \"rect 30 40 30 50 yellow; triangle 26 40 45 15 64 40 red\"\ndone \"A house\"";
    for (request, crossed) in [("draw a house on the grass", false), ("draw a flag of three stripes", true)] {
        let (w, mut s) = world("Paint", request, vec![button("Pencil", [104., 60., 20., 20.])], vec![]);
        s.run(&Step::Look, &Allow).unwrap();
        let prompts = Rc::new(RefCell::new(vec![]));
        let mut model = Seeing(Script { replies: vec![scene, "done \"A house\"", "done \"A house\""], prompts: prompts.clone() });
        let out = crate::agent::run(&mut s, &Allow, request, &mut model).unwrap();
        let w = w.lock().unwrap();
        // The edge of the ground is at y = 10 + 0.7 * 240 = 178, the wall from x = 138 to 246.
        let ink = |xs: std::ops::Range<usize>| xs.into_iter().filter(|x| (175..=181).any(|y| w.at(*x, y)[0] < 60)).count();
        assert!(out.ok && ink(50..125) > 60 && ink(260..370) > 90 && (ink(150..235) > 40) == crossed, "{request}: {} {} {} {}", out.message, ink(50..125), ink(150..235), ink(260..370));
        // No side of a box down to the end of the picture.
        if !crossed { assert!((190..240).all(|y| (26..42).all(|x| w.at(x, y) == PAPER)), "a side of the ground"); }
    }
}
#[test]
fn without_a_fill_tool_it_is_shaded_by_hand() {
    let (w, mut s) = colours("draw a box", &["Pencil", "Eraser"]);
    let v = draw(&mut s, [40, 10, 340, 240], "rect 20 20 50 50 green; rect 35 35 20 20 yellow", &Allow).unwrap();
    let w = w.lock().unwrap();
    let count = |x: std::ops::Range<usize>, y: std::ops::Range<usize>, c: [u8; 3]| y.flat_map(|y| x.clone().map(move |x| (x, y))).filter(|(x, y)| w.at(*x, *y) == c).count();
    assert!(count(115..155, 62..90, GREEN) > 700 && count(165..220, 100..138, YELLOW) > 1200 && count(165..220, 100..138, GREEN) == 0, "{v} {}", count(115..155, 62..90, GREEN));
    assert!(v["note"].as_str().unwrap().contains("shaded"), "{v}");
}

/// A brush as broad as a finger is no pen for outlines, and an app without colours says so.
#[test]
fn a_pen_that_fits_is_taken() {
    let (w, mut s) = colours("draw a gift", &["Brush", "Pencil", "Fill"]);
    let v = draw(&mut s, [40, 10, 340, 240], "rect 20 20 50 50 green", &Allow).unwrap();
    { let w = w.lock().unwrap(); assert_eq!([w.at(100, 80), w.at(108, 80), w.at(116, 80)], [PAPER, [0; 3], GREEN], "{v}"); }
    // A plain shape is of one colour, its edge too.
    let (w, mut s) = colours("draw a green box", &["Brush", "Pencil", "Fill"]);
    let v = draw(&mut s, [40, 10, 340, 240], "rect 20 20 50 50 green", &Allow).unwrap();
    { let w = w.lock().unwrap(); assert_eq!([w.at(100, 80), w.at(108, 80), w.at(116, 80)], [PAPER, GREEN, GREEN], "{v}"); }
    let (w, mut s) = colours("draw a gift", &["Pencil", "Fill"]);
    w.lock().unwrap().colours.clear();
    let v = draw(&mut s, [40, 10, 340, 240], "rect 20 20 50 50 green", &Allow).unwrap();
    assert!(v["note"].as_str().unwrap().contains("no colours") && w.lock().unwrap().at(150, 80) == PAPER && w.lock().unwrap().at(108, 80) == [0; 3], "{v}");
}

/// The pen that the request names, however broad it is. Without a name one that fits is taken.
#[test]
fn the_pen_that_is_named_is_taken() {
    for (request, broad) in [("draw two pencil strokes", false), ("draw a line with the brush", true), ("draw two lines", false)] {
        let (w, mut s) = colours(request, &["Brush", "Pencil", "Fill"]);
        draw(&mut s, [40, 10, 340, 240], "line 10 50 90 50 black", &Allow).unwrap();
        // The brush of this app draws nine points more to each side.
        assert_eq!(w.lock().unwrap().at(200, 138) != PAPER, broad, "{request}");
    }
}

/// "Click the empty canvas" before the first line leaves a dot there: it is left out, in every reply
/// that draws, but not for someone who asks for it again, for a dot, or with another tool.
#[test]
fn a_click_on_the_empty_paper_is_left_out() {
    let canvas = || { let mut n = Node::new("canvas", "image", "", ""); n.rect = Some([140., 60., 340., 240.]); n };
    let run = |request: &'static str, replies: Vec<&'static str>| {
        let (w, mut s) = world("Paint", request, vec![button("Pencil", [104., 60., 20., 20.]), button("Fill", [104., 90., 20., 20.]), canvas()], vec![]);
        s.run(&Step::Look, &Allow).unwrap();
        let prompts = Rc::new(RefCell::new(vec![]));
        let mut model = Script { replies: [replies, vec!["done \"It is there\"\n"; 6]].concat(), prompts: prompts.clone() };
        let _ = crate::agent::plan(&mut s, &Allow, request, &mut model, &mut Default::default());
        // One that shows nothing here is sent twice, the second time with the real mouse.
        let clicked = !w.lock().unwrap().dabs.is_empty();
        let said = prompts.borrow().join("\n");
        (clicked, said, w)
    };
    let line = "click_at 200 150 \"blank drawing canvas\"\nsketch 100 50 200 200 \"line 0 0 100 100\"\nlook\n";
    let (clicked, said, w) = run("draw two pencil lines", vec![line, "click 3\nsketch 100 50 200 200 \"line 0 100 100 0\"\nlook\n"]);
    assert!(!clicked && said.contains("only leaves a dot") && w.lock().unwrap().log.iter().filter(|l| *l == "Down").count() == 2, "{said}");
    // The very same line a second time, in the same reply or a later one, but not after "undo".
    let downs = |request, replies| run(request, replies).2.lock().unwrap().log.iter().filter(|l| *l == "Down").count();
    let one = "sketch 100 50 200 200 \"line 0 0 100 100\"\n";
    assert_eq!([downs("draw a line", vec![one, one]), downs("draw a line", vec![one, "click \"Pencil\"\n", one]), downs("draw a line and go over it again", vec![one, one])], [1, 2, 2]);
    // Asked for again, without anything drawn in between.
    assert!(run("draw two pencil lines", vec!["click_at 200 150 \"canvas\"\n", "click_at 200 150 \"canvas\"\n"]).0);
    // Meant: a dot, or paint.
    assert!(run("draw a pencil dot in the middle", vec!["click_at 200 150 \"middle\"\n"]).0);
    assert!(run("draw the canvas in red", vec!["click \"Fill\"\n", "click_at 200 150 \"canvas\"\n"]).0);
    assert!(!run("draw the canvas in red", vec!["click \"Fill\"\n", "click \"Pencil\"\n", "click_at 200 150 \"canvas\"\n"]).0);
}

/// Some apps see the lines of our own mouse as a pointer that only passes by.
#[test]
fn an_app_that_wants_the_real_button_gets_it_and_no_app_is_drawn_on_blindly() {
    let (w, mut s) = paint("draw a wall");
    { let mut w = w.lock().unwrap(); (w.picky, w.lendable) = (true, true); }
    s.run(&Step::Look, &Allow).unwrap();
    let shapes = "rect 0 0 100 100; line 10 10 90 90; line 10 90 90 10";
    let v = draw(&mut s, [100, 50, 200, 200], shapes, &Allow).unwrap();
    { let w = w.lock().unwrap(); assert!(v["verified"] == true && w.at(200, 50) == [0; 3] && w.at(120, 70) == [0; 3], "{v}"); assert_eq!(w.log.iter().filter(|l| *l == "Down").count(), 4, "only the first is made twice"); }
    // Known from then on.
    draw(&mut s, [100, 50, 200, 200], "line 50 0 50 100", &Allow).unwrap();
    assert_eq!(w.lock().unwrap().log.iter().filter(|l| *l == "Down").count(), 5);
    // In Firefox it is known before the first line.
    let (w, mut s) = paint("draw a wall");
    { let mut w = w.lock().unwrap(); (w.picky, w.lendable, w.known) = (true, true, true); }
    s.run(&Step::Look, &Allow).unwrap();
    assert!(draw(&mut s, [100, 50, 200, 200], shapes, &Allow).unwrap()["verified"] == true && w.lock().unwrap().log.iter().filter(|l| *l == "Down").count() == 3);
    // Where not even that helps, it stops after the first line and says so.
    let (w, mut s) = paint("draw a wall");
    w.lock().unwrap().picky = true;
    s.run(&Step::Look, &Allow).unwrap();
    let v = draw(&mut s, [100, 50, 200, 200], shapes, &Allow).unwrap();
    assert!(v["verified"] == false && w.lock().unwrap().log.iter().filter(|l| *l == "Down").count() == 1, "{v}");
}

/// What was forgotten is told with its place on the screenshot, but only in a picture with colours.
#[test]
fn white_shapes_are_noticed() {
    let (_, mut s) = paint("draw two boxes");
    s.run(&Step::Look, &Allow).unwrap();
    draw(&mut s, [100, 50, 280, 200], "rect 0 0 40 60; rect 55 0 40 60; circle 20 20 5", &Allow).unwrap();
    assert!(s.unpainted().is_empty());
    pick(&mut s, "Fill");
    draw(&mut s, [100, 50, 280, 200], "dot 30 50", &Allow).unwrap();
    let white = s.unpainted();
    let at: Vec<f64> = white.join(" ").split(' ').filter_map(|n| n.parse().ok()).collect();
    assert!(at.len() == 2 && (254. ..366.).contains(&at[0]) && (50. ..170.).contains(&at[1]), "{white:?}");
}

#[test]
fn a_drawing_keeps_off_the_controls_and_stops_with_the_person() {
    let (w, mut s) = paint("draw a cat");
    s.run(&Step::Look, &Allow).unwrap();
    let e = draw(&mut s, [0, 0, 200, 200], "line 6 10 50 50", &Allow).unwrap_err();
    assert!(e.contains("Pencil") && e.contains("free area") && w.lock().unwrap().log.is_empty(), "{e}");
    s.mode = Mode::DryRun;
    assert!(draw(&mut s, [100, 50, 200, 200], "rect 0 0 100 100", &Allow).unwrap()["preview"] == true && w.lock().unwrap().log.is_empty());
    s.mode = Mode::Run;
    w.lock().unwrap().patience = Some(9);
    let e = draw(&mut s, [100, 50, 200, 200], "circle 50 50 45", &Allow).unwrap_err();
    let w = w.lock().unwrap();
    assert!(e.starts_with("Paused: You took over") && w.pen.is_none() && w.log.last().unwrap() == "Up" && w.log.len() < 16, "{e} {:?}", w.log);
}

#[test]
fn drawing_for_an_agent_that_connected_by_itself_is_asked_first() {
    for request in ["", "tidy up this page"] {
        let (w, mut s) = paint(request);
        s.run(&Step::Look, &Allow).unwrap();
        let gate = Ask::new(false);
        let done = draw(&mut s, [100, 50, 200, 200], "rect 0 0 100 100", &gate);
        if request.is_empty() { assert!(done.unwrap_err().starts_with("Denied") && gate.1.borrow()[0].starts_with("Let Openfall draw") && w.lock().unwrap().log.is_empty()); }
        else { assert!(done.is_ok() && gate.1.borrow().is_empty(), "{done:?}"); }
    }
}

const WORDS: [&str; 9] = ["one", "Two", "three", "four", "five", "six", "seven", "it's", "over"];
#[test]
fn the_words_of_a_typing_test_are_typed_to_the_end() {
    let (w, mut s) = world("Keys", "do the typing test", vec![button("15", [300., 60., 20., 14.])], WORDS.to_vec());
    let gate = Ask::new(false);
    let v = s.run(&Step::CopyType, &gate).unwrap();
    assert_eq!(w.lock().unwrap().typed, WORDS.join(" "));
    assert!(v["result"] == "151 words per minute, 99% accuracy" && gate.1.borrow().is_empty(), "{v}");
}

/// A field to search the site is no place for the words.
#[test]
fn a_search_field_is_left_alone() {
    let (w, mut s) = world("Keys", "do the typing test", vec![field("Search this site")], WORDS.to_vec());
    s.run(&Step::CopyType, &Allow).unwrap();
    assert!(w.lock().unwrap().log.is_empty() && w.lock().unwrap().typed == WORDS.join(" "));
}

#[test]
fn nothing_is_copied_to_people_or_into_secrets() {
    let refused = |name, request: &str, nodes: Vec<Node>| {
        let (w, mut s) = world(name, request, nodes, WORDS.to_vec());
        let e = s.run(&Step::CopyType, &Allow).unwrap_err();
        assert!(w.lock().unwrap().typed.is_empty() && w.lock().unwrap().log.is_empty(), "{e}");
        e
    };
    let test = "type the words that are shown";
    assert!(refused("Keys", "tell me a joke", vec![]).contains("only for a request"));
    assert!(refused("Chat", test, vec![field(""), button("Send", [330., 300., 40., 24.])]).contains("other people"));
    assert!(refused("Keys", test, vec![field("Message #general")]).contains("other people"));
    // A field without a name and an arrow beside it, or times and names of a list of messages.
    assert!(refused("Juniper", test, vec![field(""), button("➤", [330., 300., 40., 24.])]).contains("other people"));
    let text = |t: &str| { let mut n = Node::new(t, "text", t, ""); n.rect = Some([110., 320., 20., 10.]); n };
    assert!(refused("Juniper", test, vec![field(""), text("10:12 AM"), text("10:16 AM"), text("9:05")]).contains("other people"));
    assert!(refused("Juniper", test, vec![text("⌄ Direct messages"), text("# Threads"), text("10:12 AM"), text("10:16 AM"), text("9:05")]).contains("other people"));
    assert!(refused("Browser — Inbox (3)", test, vec![]).contains("other people"));
    assert!(refused("Keys", test, vec![field("Password")]).contains("secret"));
}

/// The model writes the words itself: code types them all the same, and nobody has to ask it how it went.
#[test]
fn a_typing_test_takes_one_reply() {
    let (w, mut s) = world("Keys", "do the typing test", vec![button("15", [300., 60., 20., 14.])], WORDS.to_vec());
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["type \"one Two three four five six\"\nkey enter\ndone \"typed it\"\n"], prompts: prompts.clone() };
    let out = crate::agent::plan(&mut s, &Allow, "do the typing test", &mut model, &mut Default::default()).unwrap();
    assert!(out.ok && out.message.starts_with("151 words per minute, 99% accuracy"), "{}", out.message);
    assert!(prompts.borrow().len() == 1 && prompts.borrow()[0].contains("copytype") && !prompts.borrow()[0].contains("sketch x y w h"));
    assert_eq!(w.lock().unwrap().typed, WORDS.join(" "));
}

/// Its title may say nothing of typing: then the single words in lines tell, but only for a test.
#[test]
fn a_page_of_single_words_is_a_typing_test() {
    let page = |names: &[&str], wide: f64| (0..40).map(|i| { let mut n = Node::new(&format!("w{i}"), "text", names[i % names.len()], ""); n.rect = Some([110. + wide * (i % 8) as f64, 100. + 30. * (i / 8) as f64, 40., 20.]); n }).collect::<Vec<_>>();
    let (_, s) = world("Browser — Stack", "", page(&["look", "which", "over"], 50.), vec![]);
    assert!(s.copies("do the 15 second test") && !s.copies("play the game") && !s.copies("close this tab"));
    // A table, and sentences.
    let (_, s) = world("Browser — Stack", "", page(&["look", "which", "over"], 160.), vec![]);
    assert!(!s.copies("do the 15 second test"));
    let (_, s) = world("Browser — Stack", "", page(&["Which one is right?", "The first of them"], 50.), vec![]);
    assert!(!s.copies("do the 15 second test"));
}

/// A request that only names the site: what to do there is told as soon as its page is seen.
#[test]
fn the_page_tells_that_it_is_a_typing_test() {
    let (w, mut s) = world("Browser — Links", "open keys and do the 30 second test", vec![button("Start", [300., 60., 20., 14.])], vec![]);
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click \"Start\"\n", "copytype\n"], prompts: prompts.clone() };
    let out = crate::agent::plan(&mut s, &Allow, "open keys and do the 30 second test", &mut model, &mut Default::default()).unwrap();
    // Both in one reply: nothing has to be planned again.
    let (once, mut t) = world("Browser — Links", "open keys and do the 30 second test", vec![button("Start", [300., 60., 20., 14.])], vec![]);
    let asked = Rc::new(RefCell::new(vec![]));
    let mut quick = Script { replies: vec!["click \"Start\"\ncopytype\n"], prompts: asked.clone() };
    let done = crate::agent::plan(&mut t, &Allow, "open keys and do the 30 second test", &mut quick, &mut Default::default()).unwrap();
    assert!(done.ok && asked.borrow().len() == 1 && once.lock().unwrap().typed == WORDS.join(" "), "{} {:?}", done.message, asked.borrow().len());
    let said = prompts.borrow();
    assert!(said.len() == 2 && !said[0].contains("copytype") && said[1].contains("copytype"), "{said:?}");
    assert!(out.ok && out.message.starts_with("151 words per minute") && w.lock().unwrap().typed == WORDS.join(" "), "{}", out.message);
}

/// The marks on top of the screen are no drawing in the app, and the notes come only when needed.
#[test]
fn a_real_drawing_is_not_only_marked() {
    let (w, mut s) = paint("draw a cat");
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["draw circle #1\ndone \"drawn\"\n", "look\n", "sketch 100 50 200 200 \"circle 50 50 40; dot\"\ndone \"a cat\"\n"], prompts: prompts.clone() };
    let out = crate::agent::plan(&mut s, &Allow, "draw a cat", &mut model, &mut Default::default());
    let said = prompts.borrow();
    assert!(said[0].contains("sketch x y w h") && !said[0].contains("copytype") && said[1].contains("only marks the screen"), "{}", said[1]);
    assert!(out.is_ok_and(|o| o.ok) && w.lock().unwrap().log.contains(&"Drag".to_string()));
}

#[test]
fn a_refused_roof_before_the_walls_is_not_a_finished_house() {
    let request = "draw a house with a red roof";
    let (_, mut s) = colours(request, &["Pencil", "Fill"]);
    let mut model = Seeing(Script { replies: vec!["look", "sketch 900 900 360 240 \"triangle 8 42 50 8 92 42 red\"", "sketch 20 10 360 240 \"rect 15 40 70 50 yellow\"\ndone \"A house\"", "done \"A house\"", "done \"A house\"", "done \"A house\""], prompts: Default::default() });
    let out = crate::agent::run(&mut s, &Allow, request, &mut model).unwrap();
    assert!(!out.ok, "{}", out.message);
}
