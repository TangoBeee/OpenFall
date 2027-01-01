//! Pictures drawn in the app in front: shapes on a small grid become strokes of its own pencil,
//! and clicks of its own fill tool. What an app offers for drawing is used as it is, so this works
//! wherever a hand with a mouse can draw. A shape that says its colour gets it without another word
//! from the model: tools and colours are found, chosen and checked here.
use super::{
    paint::{alike, apart, bare, colour, deepest, differ, differs, ground, leaks, missed, mostly, nearest, open, plain, poured, shown_in, sides, slivers, spilled, stripe, things, Part},
    palette::{closest, near, says, tell_apart, word, Swatch},
    shapes::{backdrop, earth, beside, by_tool, closed, covered, edges, fitted, inner, inside, length, on_grid, path, pieces, said, size, visible, within, Old, Piece, STEP},
    *,
};
use crate::{capture::shot::Rgb, engine::live::sketch, platform::Mouse};

type Paint = [u8; 3];
const NOTHING: &str = "a dot changed nothing (that colour already, or no fill tool chosen)";
const BEHIND: &str = "no closed area is at that point, only the background: aim fill x y colour well inside the part that is meant, with a box that fits closely around it. For the background it is: back colour";
/// One frame of a screen. Apps look at the pointer once in each.
const FRAME: Duration = Duration::from_micros(16_700);
/// Two clicks in less than this are a double click, and that opens a window on a colour or a tool.
const TWICE: Duration = Duration::from_millis(520);
/// What apps call the tools this needs, the best for a picture first.
const PENS: [&str; 14] = ["brush", "paintbrush", "paint brush", "brushes", "pencil", "pen", "marker", "freehand", "freehand draw", "free draw", "freedraw", "draw", "sketch", "crayon"];
const FILLS: [&str; 13] = ["fill", "fill with color", "fill with colour", "paint bucket", "bucket", "bucket fill", "paint bucket fill", "fill bucket", "flood fill", "floodfill", "color fill", "colour fill", "paint can"];
/// A pen that draws broader than this is none for outlines, in points.
const BROAD: f64 = 14.;

/// The name of a tool without what is said about it: "Pencil (P)", "Brush tool", "Draw — P or 7".
fn called(name: &str) -> String {
    let l = name.trim().to_lowercase();
    // Many pages show a tool only as a little picture.
    if let Some(w) = pictured(&l) { return w.into(); }
    let l = l.split(['(', '[', ':', ',', '\n', '—', '–']).next().unwrap_or_default().split(" - ").next().unwrap_or_default().trim();
    l.strip_suffix(" tool").unwrap_or(l).trim().to_string()
}

/// What a name that is nothing but one little picture stands for.
fn pictured(name: &str) -> Option<&'static str> {
    Some(match name.trim_matches(|c: char| c.is_whitespace() || c == '\u{fe0f}') {
        "🪣" | "🫗" => "bucket",
        "✏" | "🖊" | "🖋" | "✒" | "🖍" | "✍" => "pen",
        "🖌" => "brush",
        "↩" | "↶" | "⟲" | "↺" | "⤺" => "undo",
        "🧽" | "🧼" => "eraser",
        _ => return None,
    })
}

/// A word for a pen without what does not matter: "paint brush", "paintbrushes" and "brush" are one.
fn plainly(pen: &str) -> &str {
    let w = pen.strip_prefix("paint").unwrap_or(pen).trim();
    w.strip_suffix("es").or(w.strip_suffix('s')).unwrap_or(w)
}
/// Does the request name this pen? To draw and to sketch is what any of them does.
fn wanted(request: &str, pen: &str) -> bool {
    !matches!(pen, "draw" | "sketch") && request.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && plainly(w) == plainly(pen))
}
/// The name of something that is held instead of a pen, or that marks what is there already.
fn another(name: &str) -> bool {
    const TOOLS: &[&str] = &["select", "selection", "lasso", "marquee", "hand", "pan", "move", "grab", "cursor", "pointer", "text", "type", "fill", "bucket", "gradient", "eraser", "erase", "rubber", "spray", "airbrush", "picker",
        "eyedropper", "dropper", "magnifier", "zoom", "line", "curve", "polygon", "rectangle", "rect", "square", "ellipse", "oval", "circle", "triangle", "diamond", "arrow", "star", "heart", "shape", "shapes", "note", "notes",
        "sticky", "sticker", "stamp", "frame", "laser", "connector", "crop", "wand", "smudge", "blur", "clone", "highlighter", "insert", "paste", "table", "emoji", "comment"];
    name.split(|c: char| !c.is_alphanumeric()).any(|w| TOOLS.contains(&w))
}
/// Is a click on the picture itself, or a point on it, what the person asked for?
fn wants_dots(request: &str) -> bool {
    request.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "click" | "clicks" | "tap" | "taps" | "press" | "dot" | "dots" | "dotted" | "point" | "points" | "spot" | "spots" | "speck" | "specks"))
}

/// An outline that was drawn here before, closed, in global points.
pub(super) struct Outline {
    line: Vec<Point>,
    /// The part of it that was drawn: shapes in front may hide the rest.
    seen: Vec<Point>,
    /// Between which looks and by which sketch it got its colour, and how far from its middle the
    /// dot for that was.
    painted: Option<(u32, u32, f64)>,
    /// The colour that it was to have, and has, and how long the request was by then.
    paint: Option<(Paint, usize)>,
}
/// Closed shapes drawn for a request, so that paint finds its place, and how often since then it
/// was looked at, and drawn.
#[derive(Default)]
pub(super) struct Drawn {
    asked: String,
    all: Vec<Outline>,
    /// The boxes in which something was drawn.
    boxes: Vec<[f64; 4]>,
    /// All that the pen left, and in which sketch.
    lines: Vec<(u32, Vec<Point>)>,
    looks: u32,
    sketches: u32,
    /// The pen that was clicked by its name, and whether another tool was chosen here since.
    pen: Option<String>,
    took: bool,
    /// The bucket was chosen by its key and is still in the hand.
    bucket: bool,
    /// The model took something else than a pen: a click on the paper then has a reason.
    other: bool,
    /// What a colour looks like here: this app's "yellow" is a little greener than another's.
    shades: Vec<(Paint, [i32; 3])>,
    /// Parts of somebody else's picture that got a colour: where they are, and which one they had.
    over: Vec<([f64; 4], [i32; 3])>,
    /// The request that means things which stood there already.
    pub(super) theirs: Option<String>,
    /// Where paint has just run out of an outline.
    gaps: Vec<Vec<Point>>,
    /// A click got lost here: from then on each is held for longer.
    slow: bool,
    /// The fill tool has painted something here: whatever goes wrong later, it is one.
    pours: bool,
    /// The upper edge of the ground, from where to where. It is drawn last, around what stands on it.
    ground: Option<[Point; 2]>,
    /// The last clicks: where, and when.
    taps: Vec<(Point, Instant)>,
}
impl Drawn {
    /// A new sheet: what was drawn before is gone from it.
    pub(super) fn fresh(&mut self) { self.asked.clear(); }
    pub(super) fn looked(&mut self) { self.looks += 1; }
    pub(super) fn forget(&mut self) { self.all.clear(); self.lines.clear(); self.boxes.clear(); self.ground = None; (self.pen, self.took, self.other) = (None, false, false); }
    /// What lies in this outline and is left alone by its paint: windows in a wall, and what has its
    /// own colour already.
    fn holes(&self, which: usize) -> Vec<usize> {
        let line = &self.all[which].line;
        (0..self.all.len()).filter(|i| *i != which && size(&self.all[*i].line) < size(line) * 0.9 && (self.all[*i].painted.is_some() || within(&self.all[*i].line, line))).collect()
    }
}

/// How the fill tool is chosen.
#[derive(Clone, Copy)]
enum Tool { At(Point), Key(&'static str) }
/// Where the tools and colours of an app are, and which of them were chosen last.
struct Kit {
    pens: Vec<Point>,
    /// The first of them is one that the request names: it may be as broad as it likes.
    asked: bool,
    fill: Option<Tool>,
    /// None of its tools has a name. What drew the outlines is a pen, and most of these programs know the keys
    /// F for the fill tool and B for the brush.
    bare: bool,
    /// Such a key was pressed: the pen has to be taken again.
    keyed: bool,
    paints: Vec<Swatch>,
    /// The fill tool, or the pen.
    holds: Option<bool>,
    colour: Option<Paint>,
    /// Colours that came out of the fill tool.
    came: Vec<[i32; 3]>,
    /// What outlines are drawn with.
    ink: Option<Paint>,
}
/// A shape to paint: which one, where in it to begin, the colour that is chosen for that, what lies
/// in it or in front of it, whether one click is meant, and whether it may be shaded with the pen. The
/// picture shows where paint would run out. `shut`: that was seen to, now only the tool itself can tell.
struct Job { which: usize, aim: Option<Point>, want: Option<Paint>, holes: Vec<usize>, single: bool, pen: bool, shut: bool }
/// How it went with the fill tool. All but the first two were taken back.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Flood { Done, Nothing, Dab, Leak, Other([i32; 3]) }

/// The pen goes up again, whatever happens.
struct Pen<'a> { hands: &'a mut dyn Hands, down: Option<Point> }
impl Pen<'_> {
    fn to(&mut self, what: Mouse, at: Point) -> Result<()> {
        self.hands.mouse(what, false, at)?;
        match what { Mouse::Up => self.down = None, Mouse::Down | Mouse::Drag => self.down = Some(at), _ => {} }
        Ok(())
    }
}
impl Drop for Pen<'_> {
    fn drop(&mut self) { if let Some(at) = self.down.take() { let _ = self.hands.mouse(Mouse::Up, false, at); } }
}
/// The page, as large as it is: what was drawn is measured on it.
fn look(hands: &mut Box<dyn Hands>) -> Rgb { hands.frame(4096).unwrap_or_default() }
fn scale(img: &Rgb, place: [f64; 4]) -> Point { (img.w as f64 / place[2], img.h as f64 / place[3]) }

impl Session {
    /// The request is for a picture in an app. One is in front when it says so, or shows such tools.
    pub fn draws(&self) -> bool { !self.show_only() && crate::agent::craft::draws(&self.user_request, self.easel()) }
    /// Something to draw in is in front.
    pub fn easel(&self) -> bool {
        let tools = |n: &Node| n.click && matches!(called(&n.name).as_str(), "pencil" | "brush" | "pen" | "eraser" | "paintbrush" | "marker" | "crayon" | "highlighter");
        crate::agent::craft::place(&self.desk.app()) || self.nodes.iter().filter(|n| tools(n)).count() > 1
    }

    /// Remember which tool of a drawing app was chosen: shapes are drawn differently with each.
    pub(super) fn tool_chosen(&mut self, name: &str) {
        let l = called(name);
        if PENS.contains(&l.as_str()) { (self.sketched.pen, self.sketched.other) = (Some(l.clone()), false); }
        // A colour stays in the pen that is held.
        else if another(&l) && super::palette::named(name).is_none() { self.sketched.other = true; }
        let l = l.as_str();
        if matches!(l, "line" | "straight line" | "arrow" | "rectangle" | "rect" | "square" | "ellipse" | "oval" | "circle") { self.tool = Some(l.rsplit(' ').next().unwrap_or(l).to_string()); }
        else if ["pencil", "brush", "pen", "eraser", "fill", "bucket", "marker", "crayon", "spray", "select", "text", "hand", "move"].iter().any(|t| l.split(|c: char| !c.is_alphanumeric()).any(|w| w == *t || w.strip_prefix("paint") == Some(t))) { self.tool = None; }
        else { return; }
        self.sketched.took = false;
    }

    /// A click on the empty paper with a pen in the hand: all that comes of it is a dot. Models like
    /// to "begin" there, while `sketch` puts the pen down by itself.
    pub fn only_dots(&mut self, step: &Step) -> bool {
        let at = match step {
            Step::ClickAt { x, y, .. } => self.shot.as_ref().and_then(|s| s.to_screen(*x as f64, *y as f64)),
            Step::Click { id, .. } => self.index(*id).ok().map(|i| &self.nodes[i]).filter(|n| !n.edit && matches!(n.role.as_str(), "image" | "canvas" | "group" | "graphic"))
                .and_then(|n| n.rect).map(|[x, y, w, h]| (x + w / 2., y + h / 2.)),
            _ => None,
        };
        at.is_some_and(|at| !self.sketched.other && !wants_dots(&self.user_request) && self.easel() && self.on_control(at).is_none() && self.around(at).is_none() && self.empty_at(at))
    }
    /// A click on the picture, with whatever tool is chosen, as a place on the last screenshot: only
    /// the picture itself shows what comes of it.
    pub fn on_paper(&self, step: &Step) -> Option<Step> {
        let Step::Click { id, .. } = step else { return None };
        let n = &self.nodes[self.index(*id).ok()?];
        if n.edit || !matches!(n.role.as_str(), "image" | "canvas" | "graphic") { return None; }
        let ([x, y, w, h], shot) = (n.rect?, self.shot.as_ref()?);
        let to = |v: f64, from: f64, size: u32, all: f64| ((v - from) * f64::from(size) / all).max(0.) as u32;
        Some(Step::ClickAt { x: to(x + w / 2., shot.rect[0], shot.size.0, shot.rect[2]), y: to(y + h / 2., shot.rect[1], shot.size.1, shot.rect[3]), label: "the picture".into() })
    }
    /// Does this click land on the picture, and not on a tool beside it?
    pub fn hits_paper(&self, step: &Step) -> bool {
        let Step::ClickAt { x, y, .. } = step else { return false };
        let Some(at) = self.shot.as_ref().and_then(|s| s.to_screen(f64::from(*x), f64::from(*y))) else { return false };
        self.on_control(at).is_none() && self.nodes.iter().filter(|n| matches!(n.role.as_str(), "image" | "canvas" | "graphic")).filter_map(|n| n.rect)
            .any(|[x, y, w, h]| w > 200. && h > 150. && at.0 >= x && at.0 < x + w && at.1 >= y && at.1 < y + h)
    }
    /// Is there nothing but paper around this point?
    fn empty_at(&mut self, at: Point) -> bool {
        let Ok((img, place)) = self.desk.capture_rgb() else { return false };
        let Some([x, y, w, h]) = plain(&img) else { return false };
        let paper = colour(&img, (x + w / 2) as f64, (y + h / 2) as f64);
        let (kx, ky) = scale(&img, place);
        let on = |a: f64, b: f64| { let (x, y) = ((at.0 - place[0] + a) * kx, (at.1 - place[1] + b) * ky); x >= 0. && y >= 0. && x < img.w as f64 && y < img.h as f64 && alike(colour(&img, x, y), paper) };
        (-3..=3).all(|a| (-3..=3).all(|b| on(a as f64 * 3., b as f64 * 3.)))
    }

    /// Where there is room to draw, on the last screenshot.
    pub fn free_area(&mut self) -> Option<[usize; 4]> {
        let shot = self.shot.as_ref()?;
        let (size, rect) = (shot.size, shot.rect);
        let (img, window) = self.desk.capture_rgb().ok()?;
        if window != rect || img.w == 0 || img.h == 0 { return None; }
        let [x, y, w, h] = plain(&img)?;
        let (kx, ky) = (size.0 as f64 / img.w as f64, size.1 as f64 / img.h as f64);
        Some([x as f64 * kx, y as f64 * ky, w as f64 * kx, h as f64 * ky].map(|v| v.round() as usize))
    }

    /// The paper, and what stands on it, the largest first: boxes on the screen, with the colour of each.
    fn drawn_there(&mut self) -> Option<([f64; 4], Vec<([f64; 4], &'static str)>)> {
        let (img, place) = self.desk.capture_rgb().ok()?;
        let free = plain(&img)?;
        let (kx, ky) = scale(&img, place);
        let mid = (place[0] + (free[0] + free[2] / 2) as f64 / kx, place[1] + (free[1] + free[3] / 2) as f64 / ky);
        // The sheet itself, where the app says which part of the window that is.
        let sheet = self.nodes.iter().filter(|n| matches!(n.role.as_str(), "image" | "canvas" | "graphic")).filter_map(|n| n.rect)
            .filter(|[x, y, w, h]| *w > 200. && *h > 150. && mid.0 >= *x && mid.0 < x + w && mid.1 >= *y && mid.1 < y + h).min_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3])))
            .map_or([0, 0, img.w, img.h], |[x, y, w, h]| { let (l, t) = (((x - place[0]) * kx).max(0.), ((y - place[1]) * ky).max(0.)); [l as usize, t as usize, (w * kx) as usize, (h * ky) as usize] });
        let on_screen = |[x, y, w, h]: [usize; 4]| [place[0] + x as f64 / kx, place[1] + y as f64 / ky, w as f64 / kx, h as f64 / ky];
        let (sheet, all) = things(&img, free, sheet);
        // Buttons, and the colours to choose from, may lie on the same white.
        let paints = self.paints(&img, place, &|_| false);
        let palette = |[x, y, w, h]: [f64; 4]| { let n = paints.iter().filter(|s| s.at.0 >= x && s.at.0 < x + w && s.at.1 >= y && s.at.1 < y + h).count(); n > 2 || n > 0 && w < 60. && h < 60. };
        let paper = colour(&img, (free[0] + free[2] / 2) as f64, (free[1] + free[3] / 2) as f64);
        let all = all.into_iter().map(|b| (on_screen(b), b)).filter(|(b, _)| b[2] >= 16. && b[3] >= 16. && self.on_control((b[0] + b[2] / 2., b[1] + b[3] / 2.)).is_none() && !palette(*b))
            .take(12).map(|(b, own)| (b, mostly(&img, own, paper).map_or("", word))).collect();
        Some((on_screen(sheet), all))
    }
    /// Where the things of the picture are and what is free beside each, on the last screenshot.
    pub fn whereabouts(&mut self) -> Option<String> {
        let (sheet, all) = self.drawn_there()?;
        let shot = self.shot.as_ref()?;
        let (kx, ky) = (shot.size.0 as f64 / shot.rect[2], shot.size.1 as f64 / shot.rect[3]);
        let told = |[x, y, w, h]: [f64; 4]| format!("{:.0} {:.0} {:.0} {:.0}", (x - shot.rect[0]) * kx, (y - shot.rect[1]) * ky, w * kx, h * ky);
        let (all, colours): (Vec<_>, Vec<_>) = all.into_iter().unzip();
        let part = |at: f64, from: f64, size: f64, [low, high]: [&'static str; 2]| if at < from + size * 0.38 { low } else if at > from + size * 0.62 { high } else { "" };
        let lines: Vec<String> = (0..all.len().min(4)).map(|i| {
            let [x, y, w, h] = all[i];
            let place = [part(y + h / 2., sheet[1], sheet[3], ["top", "bottom"]), part(x + w / 2., sheet[0], sheet[2], ["left", "right"])].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
            let free = ["left of it", "right of it", "above it", "below it"].iter().zip(sides(&all, i, sheet, 8., 40.)).filter_map(|(side, b)| Some(format!("{side} {}", told(b?)))).collect::<Vec<_>>().join(", ");
            format!("{} ({}, {}){}", told(all[i]), colours[i], if place.is_empty() { "middle" } else { &place }, if free.is_empty() { String::new() } else { format!("   free {free}") })
        }).collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
    /// "Paint the house", and something stands there: that is what gets the colours.
    pub fn means_what_is_there(&mut self) -> bool {
        let means = crate::agent::craft::paints_it(&self.user_request) && self.drawn_there().is_some_and(|(_, all)| !all.is_empty());
        self.sketched.theirs = means.then(|| self.user_request.clone());
        means
    }
    /// Are parts of a picture that is there already to get another colour?
    pub fn recolours(&self) -> bool { crate::agent::craft::recolours(&self.user_request) || self.sketched.theirs.as_ref() == Some(&self.user_request) }

    /// Large closed shapes of this picture that are as white as the paper, while others have a
    /// colour: where they are on the last screenshot.
    pub fn unpainted(&mut self) -> Vec<String> {
        if !self.sketched.over.is_empty() { return self.forgotten().unwrap_or_default(); }
        let all = &self.sketched.all;
        let largest = all.iter().map(|o| size(&o.line)).fold(0., f64::max);
        if !all.iter().any(|o| o.painted.is_some()) { return vec![]; }
        let Some((shot, (img, _))) = self.shot.as_ref().zip(self.desk.capture_rgb().ok()) else { return vec![] };
        let (kx, ky) = (img.w as f64 / shot.rect[2], img.h as f64 / shot.rect[3]);
        let lines: Vec<Vec<Point>> = all.iter().map(|o| o.line.iter().map(|p| ((p.0 - shot.rect[0]) * kx, (p.1 - shot.rect[1]) * ky)).collect()).collect();
        let Some(paper) = plain(&img).map(|[x, y, w, h]| colour(&img, (x + w / 2) as f64, (y + h / 2) as f64)) else { return vec![] };
        let mut out = vec![];
        // What was to be white is.
        for i in (0..all.len()).filter(|i| all[*i].painted.is_none() && all[*i].paint.is_none() && size(&all[*i].line) > largest * 0.06) {
            let holes: Vec<Vec<Point>> = lines.iter().enumerate().filter(|(k, l)| *k != i && size(l) < size(&lines[i])).map(|(_, l)| l.clone()).collect();
            let ink = colour(&img, lines[i][0].0, lines[i][0].1);
            let parts = bare(&img, &lines[i], &holes, None, &[ink]);
            // Most of it, and in the colour of the paper.
            let Some(Part { area, mid: at, .. }) = parts.first() else { continue };
            if *area > size(&lines[i]) * 0.3 && alike(colour(&img, at.0, at.1), paper) {
                out.push(format!("{:.0} {:.0}", at.0 / kx * shot.size.0 as f64 / shot.rect[2], at.1 / ky * shot.size.1 as f64 / shot.rect[3]));
            }
        }
        out.truncate(5);
        out
    }

    /// "Colour the whole house": closed parts in and around what was painted for it that look as that
    /// did before, as boxes on the last screenshot. Whether they are meant, the model can see.
    fn forgotten(&mut self) -> Option<Vec<String>> {
        if !crate::agent::craft::all_of_it(&self.user_request) && self.sketched.theirs.is_none() { return None; }
        let (shot, (img, _)) = (self.shot.as_ref()?, self.desk.capture_rgb().ok()?);
        let (kx, ky) = (img.w as f64 / shot.rect[2], img.h as f64 / shot.rect[3]);
        let ([mut l, mut t, mut r, mut b], had) = (self.sketched.over.iter().fold([f64::MAX, f64::MAX, 0., 0.], |e, o| { let [x, y, w, h] = o.0; [e[0].min(x), e[1].min(y), e[2].max(x + w), e[3].max(y + h)] }), self.sketched.over[0].1);
        // The roof stands on the wall: beyond what was painted too.
        let (w, h) = (r - l, b - t);
        (l, t, r, b) = (l - w * 0.4, t - h * 0.7, r + w * 0.4, b + h * 0.7);
        let around = [(l - shot.rect[0]).max(0.) * kx, (t - shot.rect[1]).max(0.) * ky, (r - l) * kx, (b - t) * ky];
        let spots = ground(&img, around, &[], Some(had));
        let (open, mut closed) = apart(&img, &spots, &mut None, kx);
        // On coloured paper the white parts are none of it, not even the largest of them.
        let paper = plain(&img).map(|[x, y, w, h]| colour(&img, (x + w / 2) as f64, (y + h / 2) as f64))?;
        if !alike(paper, had) { closed.extend(open); }
        closed.retain(|a| f64::from(a.deep) > 5. * kx);
        // What touches a part of it belongs to it. What stands apart is another thing.
        let mut its: Vec<[f64; 4]> = self.sketched.over.iter().map(|o| [(o.0[0] - shot.rect[0]) * kx, (o.0[1] - shot.rect[1]) * ky, o.0[2] * kx, o.0[3] * ky]).collect();
        let mut near = vec![false; closed.len()];
        while let Some(i) = (0..closed.len()).find(|i| !near[*i] && { let [x, y, w, h] = closed[*i].bounds.map(|v| v as f64); let room = 10. * kx; its.iter().any(|o| x < o[0] + o[2] + room && o[0] < x + w + room && y < o[1] + o[3] + room && o[1] < y + h + room) }) {
            near[i] = true;
            its.push(closed[i].bounds.map(|v| v as f64));
        }
        let mut keep = near.into_iter();
        closed.retain(|_| keep.next() == Some(true));
        closed.sort_by_key(|a| std::cmp::Reverse(a.n));
        closed.truncate(5);
        let (sx, sy) = (shot.size.0 as f64 / shot.rect[2] / kx, shot.size.1 as f64 / shot.rect[3] / ky);
        Some(closed.iter().map(|a| { let [x, y, w, h] = a.bounds.map(|v| v as f64); format!("{:.0} {:.0} {:.0} {:.0}", x * sx, y * sy, w * sx, h * sy) }).collect())
    }

    /// What a press for drawing must not land on: the app's own controls. A shape that was drawn
    /// before is none, and neither is what is as large as the page.
    fn on_control(&self, at: Point) -> Option<String> {
        let page = self.desk.view().or(self.window).map_or(f64::MAX, |r| r[2] * r[3]);
        self.nodes.iter().filter(|n| (n.click || n.edit) && (n.edit || !matches!(n.role.as_str(), "image" | "canvas" | "group" | "shape" | "graphic" | "text")))
            .find(|n| n.rect.is_some_and(|[x, y, w, h]| w * h < page * 0.4 && at.0 >= x && at.0 < x + w && at.1 >= y && at.1 < y + h))
            .map(|n| format!("{} {:?}", n.role, clip(&self.disclosure.mask(&n.name), 40)))
    }

    /// The line of the ground, once all that stands on it is there: only where nothing is in front of it.
    pub fn draw_ground(&mut self, gate: &dyn Gate) -> Result<()> {
        let Some(line) = self.sketched.ground.take() else { return Ok(()) };
        let front: Vec<&[Point]> = self.sketched.all.iter().map(|o| o.line.as_slice()).collect();
        let parts = visible(&line, &front);
        let mut hands = self.hands_for(true, false, gate)?;
        if self.pens.get(&self.app_name()) == Some(&true) { hands.lend(true)?; }
        let mut shown = Instant::now();
        for part in parts {
            gate.check()?;
            self.stroke(&mut hands, &path(&part), &mut shown, gate)?;
            self.sketched.lines.push((self.sketched.sketches, part));
        }
        Ok(())
    }
    pub(super) fn sketch(&mut self, area: [u32; 4], shapes: &str, gate: &dyn Gate) -> Result<Value> {
        let text = said(shapes);
        self.show.status(&text);
        let shot = self.shot.clone().ok_or("Use look first: sketch aims at the last screenshot.")?;
        let [x, y, mut w, mut h] = area.map(f64::from);
        let (wide, high) = (shot.size.0 as f64, shot.size.1 as f64);
        // Two corners instead of a corner and a size.
        if (x + w > wide || y + h > high) && w > x && h > y && w <= wide && h <= high { (w, h) = (w - x, h - y); }
        if x >= wide || y >= high || w < 2. || h < 2. { return Err(format!("That box is not on the last screenshot ({wide}x{high} pixels). Use sketch x y w h \"shapes\".")); }
        let (kx, ky) = (shot.rect[2] / wide, shot.rect[3] / high);
        let [left, top, bw, bh] = [shot.rect[0] + x * kx, shot.rect[1] + y * ky, w.min(wide - x) * kx, h.min(high - y) * ky];
        let (all, wrong) = match pieces(shapes, bw, bh) {
            Err(e) => on_grid(shapes, [x, y, w, h]).and_then(|s| pieces(&s, bw, bh).ok()).ok_or(e)?,
            Ok(all) => all,
        };
        let all = fitted(all);
        self.show.aim([left, top, bw, bh], &text);
        let before = self.read(gate)?;
        self.adopt(before.clone());
        if self.mode != Mode::Run { return self.preview(&before, &Risk::Safe, gate); }
        let asked = self.draws() || crate::agent::guard::live(&self.user_request);
        let mut hands = self.hands_for(asked, false, gate)?;
        self.shot = Some(shot);
        let place = hands.place();
        let [px, py, pw, ph] = place;
        let global = |p: &Point| ((left + p.0 / 100. * bw).clamp(px + 1., px + pw - 2.), (top + p.1 / 100. * bh).clamp(py + 1., py + ph - 2.));
        let mut all: Vec<Piece> = all.into_iter().map(|p| Piece { lines: p.lines.iter().map(|l| l.iter().map(global).collect()).collect(), ..p }).collect();
        let coloured = all.iter().any(|p| p.colour.is_some());
        if let Some(tool) = self.tool.as_ref().filter(|_| !coloured) { all = all.into_iter().map(|p| by_tool(p, tool)).collect::<Result<_>>()?; }
        if let Some((at, what)) = all.iter().flat_map(|p| &p.lines).filter_map(|l| l.first()).find_map(|at| self.on_control(*at).map(|w| (*at, w))) {
            let free = self.free_area().map(|[x, y, w, h]| format!(" The free area is about {x} {y} {w} {h}.")).unwrap_or_default();
            return Err(format!("Nothing was drawn: {:.0},{:.0} is on the {what}. Keep the box inside the drawing area.{free}", (at.0 - self.shot_left()) / kx, (at.1 - self.shot_top()) / ky));
        }
        let begun = Instant::now();
        let mut was = look(&mut hands);
        let first = was.clone();
        let (sx, sy) = scale(&first, place);
        // Outlines of an earlier request are no concern of this one.
        if !self.user_request.starts_with(&self.sketched.asked) || self.sketched.asked.is_empty() {
            self.sketched = Drawn { asked: self.user_request.clone(), pen: self.sketched.pen.take(), took: self.sketched.took, bucket: self.sketched.bucket, other: self.sketched.other, shades: std::mem::take(&mut self.sketched.shades), theirs: self.sketched.theirs.take(), ..Default::default() };
        }
        // The box of each says what it is a part of. Paint at several places in one box: that is the box of
        // the whole picture, and so is one that was drawn in. Then only the point tells which part it is for.
        let mut boxes = vec![[left, top, bw, bh]; all.len()];
        let spots: Vec<Point> = all.iter().filter(|p| p.old.is_some()).filter_map(|p| p.lines.first()?.first().copied()).collect();
        let drawn_in = self.sketched.boxes.iter().any(|b| [(b[0] - left, bw), (b[1] - top, bh), (b[0] + b[2] - left - bw, bw), (b[1] + b[3] - top - bh, bh)].iter().all(|(off, side)| off.abs() < side * 0.06 + 6.));
        let sure = drawn_in || spots.iter().any(|p| (p.0 - spots[0].0).hypot(p.1 - spots[0].1) > 8.);
        // Most of it stands there already, just so: a small model likes to write a whole picture once more.
        if drawn_in && self.user_request == self.sketched.asked {
            let new: Vec<[f64; 4]> = all.iter().filter_map(|p| p.outline()).map(|l| edges(l)).collect();
            let there = |n: &[f64; 4]| (0..self.sketched.all.len()).find(|k| { let o = edges(&self.sketched.all[*k].line); (0..4).all(|i| (o[i] - n[i]).abs() < (n[2 + i % 2] - n[i % 2]) * 0.12 + 5.) });
            let same: Vec<usize> = new.iter().filter_map(there).collect();
            // It may have been wiped away since then.
            if new.len() > 3 && same.len() * 5 >= new.len() * 3 && same.iter().filter(|k| self.stands(**k, &was, place)).count() * 3 >= same.len() {
                return Ok(json!({"verified": true, "drew": true, "note": "(not drawn again: this picture stands there already. Write only what is new in it, or done.)"}));
            }
        }
        if all.iter().any(|p| !p.dot) { self.sketched.boxes.push([left, top, bw, bh]); }
        // "Make the door blue", and the door is written as a shape once more: it stands there already,
        // and all it gets is its colour.
        if self.recolours() {
            for (p, own) in all.iter_mut().zip(&mut boxes).filter(|(p, _)| p.colour.is_some()) {
                let Some(line) = p.outline().map(|l| l.iter().map(|q| ((q.0 - px) * sx, (q.1 - py) * sy)).collect::<Vec<Point>>()) else { continue };
                let ([l, t, r, b], mid) = (edges(&line), deepest(&line, &[]).0);
                if !super::paint::area(&was, mid, [l, t, r - l, b - t], sx, false).is_some_and(|a| a.within(&line)) { continue; }
                *own = [px + l / sx, py + t / sy, (r - l) / sx, (b - t) / sy];
                *p = Piece { fill: false, dot: true, around: false, old: Some(Old::Area), boxed: false, colour: p.colour, lines: vec![vec![(px + mid.0 / sx, py + mid.1 / sy)]] };
            }
        }
        // Only in its box: the app also shows which tool was just chosen.
        let boxed = [(left - px) * sx - 6., (top - py) * sy - 6., bw * sx + 12., bh * sy + 12.].map(|v| v.max(0.) as usize);
        let mut notes: Vec<String> = wrong.map(|w| format!("left out: {w}")).into_iter().collect();
        let (mut done, mut shown, mut stopped) = (0, Instant::now(), false);
        self.sketched.sketches += 1;
        // Does this app take lines from a mouse of our own? Some ask the system whether the real
        // button is down. The first line tells, and then it is known.
        let app = self.app_name();
        if !self.desk.own_drag() { self.pens.entry(app.clone()).or_insert(true); }
        if self.pens.get(&app) == Some(&true) { hands.lend(true)?; }

        // Its tools and colours are chosen here, when a shape says its colour or that was so before.
        let mut kit = (coloured || self.sketched.took || all.iter().any(|p| p.old.is_some())).then(|| self.kit(&was, place));
        // One pen and no paint: the sky would only be a frame around everything.
        if all.len() > 1 && kit.as_ref().is_some_and(|k| k.paints.is_empty()) {
            for p in all.iter_mut().filter(|p| backdrop(p, [left, top, bw, bh])) { (p.colour, p.fill) = (None, false); p.lines.clear(); }
            // The ground hides nothing here and would run through all that stands on it.
            if bw > pw * 0.4 && !crate::agent::craft::in_bands(&self.user_request) {
                for p in all.iter_mut() {
                    let Some(y) = earth(p, [left, top, bw, bh]) else { continue };
                    self.sketched.ground = Some([(left.max(px + 1.), y), ((left + bw).min(px + pw - 2.), y)]);
                    (p.colour, p.fill) = (None, false);
                    p.lines.clear();
                }
            }
        } else if kit.is_some() { self.sketched.ground = None; }
        // It was only sky and ground: their line comes when all that stands on it is there.
        if self.sketched.ground.is_some() && all.iter().all(|p| p.lines.is_empty()) { return Ok(json!({"verified": true, "drew": true, "note": "(the line of the ground is drawn at the end)"})); }
        let paints = |c: Paint| kit.as_ref().and_then(|k| closest(&k.paints, c)).map(|s| s.colour);
        let mut got: Vec<Option<Paint>> = all.iter().map(|p| p.colour.and_then(paints)).collect();
        if let Some(kit) = &kit { for i in 1..all.len() {
            let (Some(own), Some(line)) = (all[i].colour, all[i].outline()) else { continue };
            // What it stands on.
            let Some(k) = (0..i).rev().find(|k| all[*k].outline().is_some_and(|l| size(l) > size(line) && inside(l, deepest(line, &[]).0))) else { continue };
            if let (true, Some(other)) = (got[k] == got[i], all[k].colour) { if let Some(c) = tell_apart(&kit.paints, own, other) { got[i] = Some(c); } }
        } }
        let ink = paints([0; 3]).filter(|c| c.iter().all(|v| *v < 110));
        if let Some(kit) = &mut kit { kit.ink = ink; }
        if let Some(kit) = &kit {
            if kit.paints.is_empty() && coloured { notes.push("no colours to choose from are in sight here, so it has the colour that was chosen. If the app shows them after a click, open them and sketch once more".into()); }
            else if let Some(n) = Some((0..all.len()).filter(|i| all[*i].colour.is_some() && got[*i].is_none()).count()).filter(|n| *n > 0) { notes.push(format!("{n} without paint: the app shows no such colour")); }
        }
        // What has a colour is solid: it hides the lines behind it. Later shapes are in front, and so
        // is what lies in another as a whole.
        let solid: Vec<Option<&Vec<Point>>> = all.iter().map(|p| p.colour.and_then(|_| p.outline())).collect();
        let front = |i: usize| -> Vec<&[Point]> {
            (i + 1..all.len()).filter_map(|k| solid[k]).filter(|s| !all[i].lines.iter().all(|l| within(l, s))).map(|s| s.as_slice()).collect()
        };
        // Too small for a click of the fill tool: that is coloured with the pen.
        let small = |i: usize| all[i].outline().is_some_and(|l| { let [l, t, r, b] = edges(l); (r - l).min(b - t) < 9. });
        // "A red rectangle" is red all over. The lines of a picture are dark: they keep its things apart.
        let alone = (0..all.len()).filter(|i| all[*i].outline().is_some()).count() <= crate::agent::craft::plain_shapes(&self.user_request);
        let pen_colour = |i: usize| if got[i].is_some() && (alone || all[i].outline().is_none() || small(i)) { got[i] } else { ink };
        let mut inks = vec![ink];
        for i in (0..all.len()).filter(|i| !all[*i].dot) { let c = pen_colour(i); if !inks.contains(&c) { inks.push(c); } }
        let mut which: Vec<Option<usize>> = vec![None; all.len()];
        let (mut proven, mut inked, mut width) = (kit.is_none() && self.pens.contains_key(&app), 0., None);
        // Outlines first, then their paint, and last what is drawn on that, as anyone does it. A line of another
        // colour would cut the outline open that keeps the paint in, and a white one would not be seen at all.
        // Paint for a place, though, may need every line there as its border.
        let filled = kit.as_ref().is_some_and(|k| k.fill.is_some()) && (0..all.len()).any(|i| got[i].is_some() && (all[i].around || all[i].outline().is_some() && !small(i)));
        let pointed = all.iter().any(|p| p.dot && !p.lines.is_empty());
        let later = |i: usize| filled && !pointed && got[i].is_some() && got[i] != ink && (all[i].outline().is_none() || small(i));
        let (mut by_hand, mut failed, mut lost) = (0, 0, 0);
        for last in [false, true] {
            let mut drawn: Vec<(Option<Paint>, Vec<Point>)> = vec![];
            'all: for ink in inks.iter().copied() {
                for i in (0..all.len()).filter(|i| !all[*i].dot && later(*i) == last && pen_colour(*i) == ink) {
                    gate.check()?;
                    if gate.waiting() { stopped = true; break 'all; }
                    if let Some(kit) = &mut kit { self.take(&mut hands, kit, false, ink, gate)?; }
                    let behind = front(i);
                    for line in all[i].lines.iter().filter(|l| !l.is_empty()) {
                        let seen = visible(line, &behind);
                        for part in &seen {
                            self.stroke(&mut hands, &path(part), &mut shown, gate)?;
                            self.sketched.lines.push((self.sketched.sketches, part.clone()));
                            drawn.push((ink, part.clone()));
                            inked += length(part);
                            if proven { continue; }
                            proven = true;
                            let known = self.pens.get(&app).copied();
                            let mut real = known == Some(true);
                            // The same pen once more, for a click that got lost, and then the others.
                            let mut next: VecDeque<Point> = kit.as_ref().map(|k| k.pens.iter().copied().collect()).unwrap_or_default();
                            loop {
                                let line = self.left_a_line(&mut hands, &was, part, gate)?;
                                let fits = line.is_some_and(|l| l.0 < if kit.as_ref().is_some_and(|k| k.asked) { 60. } else { BROAD });
                                // Its colour is another one: then that click got lost.
                                let off = fits && ink.zip(line).is_some_and(|(ink, l)| (0..3).any(|c| (l.1[c] - i32::from(ink[c])).abs() > 110)) && kit.as_ref().is_some_and(|k| k.colour.is_some()) && !next.is_empty();
                                if fits && !off { break; }
                                if line.is_none() && known.is_none() && !real && hands.lend(true)? { real = true; }
                                else if let Some((kit, pen)) = kit.as_mut().zip(next.pop_front()) {
                                    if line.is_some() { self.take_back(&mut hands, &mut was, gate)?; }
                                    self.sketched.slow = true;
                                    if off { (kit.colour, next) = (None, VecDeque::new()); } else { (kit.pens, kit.asked, kit.holds) = (vec![pen], false, None); }
                                    self.take(&mut hands, kit, false, ink, gate)?;
                                // It is the only one there is. What runs over the page is no line at all.
                                } else if line.is_some_and(|l| l.0 < 60.) { break; }
                                else {
                                    if line.is_some() { self.take_back(&mut hands, &mut was, gate)?; }
                                    hands.lend(known == Some(true))?;
                                    break 'all;
                                }
                                self.stroke(&mut hands, &path(part), &mut shown, gate)?;
                            }
                            self.pens.insert(app.clone(), real);
                        }
                        if closed(line) && size(line) > 30. {
                            let painted = all[i].fill.then_some((self.sketched.looks, self.sketched.sketches, 0.));
                            self.sketched.all.push(Outline { line: line.clone(), seen: seen.concat(), painted, paint: None });
                            which[i] = Some(self.sketched.all.len() - 1);
                        }
                    }
                    if all[i].fill || small(i) && got[i].is_some() {
                        // How wide the pen is shows in what it has just drawn.
                        let wide = match width { Some(w) => w, None => { gate.sleep(Duration::from_millis(40))?; let w = broadness(&first, &look(&mut hands), boxed, inked, (sx, sy)); if inked > 60. { width = Some(w); } w } };
                        for l in all[i].lines.iter().filter(|l| closed(l)) {
                            if !small(i) { self.shade(&mut hands, l, &behind, wide, &mut shown, gate)?; continue; }
                            // An eye, a button, a star: its line covers most of it.
                            for l in inner(l, wide) { for part in visible(&l, &behind) { self.stroke(&mut hands, &path(&part), &mut shown, gate)?; } }
                        }
                        if let Some(k) = which[i] { self.sketched.all[k].painted = Some((self.sketched.looks, self.sketched.sketches, 0.)); }
                    }
                    done += 1;
                }
            }

            // An app that was busy for a moment missed a part of a line. Paint would run out there.
            if let (Some(kit), false) = (&mut kit, stopped || drawn.is_empty()) {
                gate.sleep(Duration::from_millis(30))?;
                let now = look(&mut hands);
                if width.is_none() && !last && inked > 60. { width = Some(broadness(&first, &now, boxed, inked, (sx, sy))); }
                let lines: Vec<(Option<[i32; 3]>, Vec<Point>)> = drawn.iter().map(|(ink, l)| (ink.map(|c| c.map(i32::from)), l.iter().map(|p| ((p.0 - px) * sx, (p.1 - py) * sy)).collect())).collect();
                let gaps = missed(&was, &now, &lines, sx);
                for (k, gap) in &gaps {
                    gate.check()?;
                    let gap: Vec<Point> = gap.iter().map(|p| (px + p.0 / sx, py + p.1 / sy)).collect();
                    let hand: Vec<Point> = path(&drawn[*k].1).into_iter().map(|p| p.0).collect();
                    self.take(&mut hands, kit, false, drawn[*k].0, gate)?;
                    self.stroke(&mut hands, &path(&gap), &mut shown, gate)?;
                    // It cut that corner off instead: this line goes when the shape gets its paint.
                    if let (Some(a), Some(b)) = (gap.first().map(|p| nearest(&hand, *p).0), gap.last().map(|p| nearest(&hand, *p).0)) {
                        if gap.iter().any(|p| beside(&[a, b], *p) > 3.) { self.sketched.lines.push((0, vec![a, b])); }
                    }
                }
                if !gaps.is_empty() { crate::agent::trace(begun, &format!("closed {} gaps in lines", gaps.len())); }
                was = if gaps.is_empty() { now } else { gate.sleep(Duration::from_millis(30))?; look(&mut hands) };
            }
            if last || stopped { break; }

            // Paint, one colour after the other. All outlines are there by now, so it stays where it belongs.
            let to_paint = |i: &usize| all[*i].dot && !all[*i].around || which[*i].is_some() && got[*i].is_some() && !small(*i);
            let mut order: Vec<usize> = (0..all.len()).filter(|i| to_paint(i)).collect();
            order.sort_by_key(|i| (0..all.len()).find(|k| to_paint(k) && got[*k] == got[*i]));
            order.extend((0..all.len()).filter(|i| all[*i].around));
            if !order.is_empty() && kit.is_none() { gate.sleep(Duration::from_millis(30))?; was = look(&mut hands); }
            let mut over = vec![];
            for i in order {
                gate.check()?;
                if stopped || gate.waiting() { stopped = true; break; }
                let at = all[i].lines.first().and_then(|l| l.first()).copied();
                if let (Some(old), Some(at), Some(kit)) = (all[i].old, at, kit.as_mut().filter(|_| got[i].is_some() || all[i].colour.is_none())) {
                    let mut say = |note: &str| if !notes.iter().any(|n| n == note) { notes.push(note.into()) };
                    // What was drawn here itself is known by its outline, and has no need to be found.
                    if let Some(shape) = self.around(at).filter(|k| old == Old::Area && got[i].is_some() && self.stands(*k, &was, place)) {
                        if self.keeps(shape, all[i].colour) {
                            say("what has its colour keeps it");
                            done += 1;
                            continue;
                        }
                        // Aimed at its middle all of it is meant, and otherwise the part there, if lines divide it.
                        let [l, t, r, b] = edges(&self.sketched.all[shape].line);
                        let single = (at.0 - (l + r) / 2.).abs() > (r - l) * 0.2 || (at.1 - (t + b) / 2.).abs() > (b - t) * 0.2;
                        let wide = *width.get_or_insert_with(|| broadness(&first, &was, boxed, inked, (sx, sy)));
                        let job = Job { which: shape, aim: Some(at), want: got[i], holes: self.sketched.holes(shape), single, pen: kit.fill.is_none(), shut: false };
                        match self.fill_in(&mut hands, kit, job, wide, &mut was, &mut shown, gate)? {
                            Some(tool) => { (done, by_hand) = (done + 1, by_hand + usize::from(!tool)); self.sketched.all[shape].paint = all[i].colour.map(|c| (c, self.user_request.len())); }
                            None => { lost += 1; say("the fill tool did not colour that, and what it did was taken back"); }
                        }
                        continue;
                    }
                    // In a picture of its own, beside all that is in it.
                    if old == Old::Area && drawn_in && !self.sketched.all.is_empty() && self.around(at).is_none() { lost += 1; say(BEHIND); continue; }
                    match self.recolour(&mut hands, kit, (at, old), (boxes[i], sure && boxes[i] == [left, top, bw, bh]), got[i], &mut was, &mut shown, gate)? {
                        None => done += 1,
                        Some(note) => { lost += 1; say(note); }
                    }
                    continue;
                }
                let mut kit = kit.as_mut().filter(|_| got[i].is_some());
                if kit.is_none() && all[i].colour.is_some() { failed += 1; continue; }
                // A dot with a colour is for the smallest shape around it, as one without is.
                let shape = which[i].or_else(|| at.filter(|_| !all[i].around).and_then(|at| self.around(at)));
                if let (Some(kit), Some(shape)) = (&mut kit, shape) {
                    let holes = if which[i].is_none() { self.sketched.holes(shape) } else {
                        // What was drawn just now lies in front of it by the rules of this picture.
                        let own = |k: usize| which.iter().position(|w| *w == Some(k));
                        let line = all[i].outline();
                        (0..self.sketched.all.len()).filter(|k| *k != shape && match own(*k) {
                            Some(j) => line.zip(all[j].outline()).is_some_and(|(mine, other)| within(other, mine) || solid[j].is_some() && j > i && !within(mine, other)),
                            None => self.sketched.holes(shape).contains(k),
                        }).collect()
                    };
                    let wide = *width.get_or_insert_with(|| broadness(&first, &was, boxed, inked, (sx, sy)));
                    if which[i].is_some() { over.push((i, shape, Vec::clone(&holes))); }
                    match self.fill_in(&mut hands, kit, Job { which: shape, aim: at.filter(|_| all[i].dot), want: got[i], holes, single: false, pen: true, shut: false }, wide, &mut was, &mut shown, gate)? {
                        Some(tool) => { (done, by_hand) = (done + 1, by_hand + usize::from(!tool)); self.sketched.all[shape].paint = all[i].colour.map(|c| (c, self.user_request.len())); }
                        None => failed += 1,
                    }
                    continue;
                }
                if let (Some(kit), true) = (&mut kit, all[i].around) {
                    if self.behind(&mut hands, kit, got[i], at, [left, top, bw, bh], &mut was, gate)? { done += 1; } else { failed += 1; }
                    continue;
                }
                let Some(at) = at else { continue };
                if let Some(kit) = kit { self.take(&mut hands, kit, true, got[i], gate)?; }
                let mut note = self.pour(&mut hands, at, all[i].around, &mut was, &mut shown, gate)?;
                if note.as_deref() == Some(NOTHING) && !self.pens.contains_key(&app) && hands.lend(true)? {
                    note = self.pour(&mut hands, at, all[i].around, &mut was, &mut shown, gate)?;
                    if note.is_none() { self.pens.insert(app.clone(), true); } else { hands.lend(false)?; }
                }
                if let Some(note) = note { if !notes.contains(&note) { notes.push(note); } } else { done += 1; }
            }
            // What stood there before is behind these shapes now: its lines are painted over.
            if let (Some(kit), false) = (&mut kit, stopped) {
                let wide = width.unwrap_or(2.);
                for (i, shape, holes) in over {
                    let Some(paint) = got[i] else { continue };
                    let on = |l: &[Point]| l.iter().map(|p| ((p.0 - px) * sx, (p.1 - py) * sy)).collect::<Vec<Point>>();
                    let line = on(&self.sketched.all[shape].line);
                    let holes: Vec<Vec<Point>> = holes.iter().map(|k| on(&self.sketched.all[*k].line)).collect();
                    let still = |p: Point| (0..3).any(|c| (colour(&was, p.0, p.1)[c] - i32::from(paint[c])).abs() > 60);
                    let mut old: Vec<Vec<Point>> = vec![];
                    for (sketch, l) in self.sketched.lines.iter().filter(|l| l.0 != self.sketched.sketches) {
                        // Where an app cut a corner is only known to a pixel or so.
                        let off: &[f64] = if *sketch == 0 { &[0., -1., 1.] } else { &[0.] };
                        for l in covered(&on(l), &line, &holes, (wide + 1.) * sx, &still) {
                            let (a, b) = (l[0], l[l.len() - 1]);
                            let far = (b.0 - a.0).hypot(b.1 - a.1).max(1.);
                            old.extend(off.iter().map(|o| l.iter().map(|p| (px + p.0 / sx - (b.1 - a.1) / far * o, py + p.1 / sy + (b.0 - a.0) / far * o)).collect()));
                        }
                    }
                    for l in old {
                        gate.check()?;
                        self.take(&mut hands, kit, false, got[i], gate)?;
                        self.stroke(&mut hands, &path(&l), &mut shown, gate)?;
                    }
                }
            }
        }
        // The pen is what they find in the hand: a bucket left there would paint all of it at the next line.
        if let Some(kit) = kit.as_mut().filter(|k| k.keyed) { self.take(&mut hands, kit, false, None, gate)?; }
        self.sketched.took = kit.is_some();
        self.last_act = Some(Instant::now());
        gate.sleep(Duration::from_millis(40))?;
        let changed = differ(&first, &look(&mut hands), boxed).0;
        drop(hands);
        let only_dots = all.iter().all(|p| p.dot);
        // Of all these lines, how much is there? A tool for boxes that is led around one leaves only a speck.
        let long: f64 = all.iter().filter(|p| !p.dot).flat_map(|p| &p.lines).map(|l| length(l)).sum::<f64>() * sx;
        // A tool that lights up is no paint.
        let verified = lost == 0 && (changed as f64 > (long * 0.15).max(3.) && !(only_dots && done == 0 && coloured) || only_dots && done > 0) || stopped;
        if by_hand > 0 { notes.push(format!("{by_hand} shaded with the pen, because the fill tool did not colour them")); }
        if failed > 0 { notes.push(format!("{failed} did not get their colour")); }
        if stopped { notes.push(format!("stopped after {done} of {} shapes: the person said something new", all.len())); }
        if lost > 0 && done > 0 { notes.push(format!("the other {done} of {} are done", all.len())); }
        if !verified && lost == 0 { notes.push("little or nothing can be seen of it: choose the pencil or brush first, and a colour that shows, and keep the box inside the drawing area".into()); }
        // Of several parts some may be there.
        let mut v = json!({"verified": verified, "drew": verified || done > 0 && lost > 0});
        if !notes.is_empty() { v["note"] = json!(format!("({})", notes.join("; "))); }
        Ok(v)
    }

    /// The tools and colours that can be seen in this app.
    fn kit(&self, img: &Rgb, place: [f64; 4]) -> Kit {
        let all: Vec<(String, Point)> = self.nodes.iter().filter(|n| (n.click || pictured(&n.name.to_lowercase()).is_some()) && n.enabled && !n.toolbar)
            .filter_map(|n| n.rect.filter(|r| r[2] < 300. && r[3] < 130.).map(|[x, y, w, h]| (called(&n.name), (x + w / 2., y + h / 2.)))).collect();
        let find = |name: &str| all.iter().find(|a| a.0 == name).map(|a| a.1);
        // The one that was clicked for this comes first, then the one that the request names.
        let named: Vec<Point> = PENS.into_iter().filter(|p| wanted(&self.user_request, p)).filter_map(find).collect();
        let mut pens: Vec<Point> = self.sketched.pen.as_deref().and_then(find).into_iter().chain(named.iter().copied()).chain(PENS.into_iter().filter_map(find)).collect();
        let mut had = vec![];
        pens.retain(|p| { let new = !had.contains(p); had.push(*p); new });
        pens.truncate(3);
        let drawn = |p: Point| self.sketched.all.iter().any(|o| inside(&o.line, p));
        let asked = pens.first().is_some_and(|p| named.contains(p));
        let (paints, fill) = (self.paints(img, place, &drawn), FILLS.into_iter().find_map(find).map(Tool::At));
        let bare = pens.is_empty() && fill.is_none() && !paints.is_empty();
        Kit { pens, asked, fill: fill.or((bare && self.in_browser()).then_some(Tool::Key("f"))), bare, keyed: self.sketched.bucket, paints, holds: None, colour: None, came: vec![], ink: None }
    }
    /// Choose the pen or the fill tool, and a colour, unless they are chosen already.
    fn take(&mut self, hands: &mut Box<dyn Hands>, kit: &mut Kit, fill: bool, colour: Option<Paint>, gate: &dyn Gate) -> Result<()> {
        if kit.holds != Some(fill) {
            // A key goes to the picture, not to a field: a click on a colour, or the outline before it, has seen to that.
            match if fill { kit.fill } else { kit.pens.first().map(|p| Tool::At(*p)).or(kit.keyed.then_some(Tool::Key("b"))) } {
                Some(Tool::At(at)) => self.tap(hands, at, gate)?,
                Some(Tool::Key(k)) => { hands.key(k, true)?; gate.sleep(Duration::from_millis(25))?; hands.key(k, false)?; (kit.keyed, self.sketched.bucket) = (fill, fill); gate.sleep(Duration::from_millis(25))?; }
                None => {}
            }
            kit.holds = Some(fill);
        }
        if let Some(c) = colour.filter(|c| kit.colour != Some(*c)) {
            if let Some(at) = kit.paints.iter().find(|s| s.colour == c).map(|s| s.at) { self.tap(hands, at, gate)?; }
            kit.colour = Some(c);
        }
        Ok(())
    }
    /// The smallest shape that was drawn around this point.
    fn around(&self, at: Point) -> Option<usize> {
        self.sketched.all.iter().enumerate().filter(|(_, o)| inside(&o.line, at)).min_by(|a, b| size(&a.1.line).total_cmp(&size(&b.1.line))).map(|(i, _)| i)
    }

    /// A part of its own picture that has its colour is no part to improve, as long as the person says
    /// nothing new. Only a colour that the request names and that nothing has yet is a reason.
    fn keeps(&self, which: usize, new: Option<Paint>) -> bool {
        let Some((_, then)) = self.sketched.all[which].paint else { return false };
        let missing = |c: Paint| says(&self.user_request, c) && !self.sketched.all.iter().filter_map(|o| o.paint).any(|(p, _)| near(p, c));
        then == self.user_request.len() && !new.is_some_and(missing)
    }
    /// Is the line of this shape still to be seen? It may have been undone, or wiped away.
    fn stands(&self, which: usize, img: &Rgb, place: [f64; 4]) -> bool {
        let (sx, sy) = scale(img, place);
        let to = |p: &Point| ((p.0 - place[0]) * sx, (p.1 - place[1]) * sy);
        let shape = &self.sketched.all[which];
        let mut seen: Vec<[i32; 3]> = sketch::even(&shape.seen, 6.).iter().map(|p| { let p = to(p); colour(img, p.0, p.1) }).collect();
        seen.sort_unstable();
        let Some(ink) = seen.get(seen.len() / 2).copied() else { return false };
        let line: Vec<Point> = shape.line.iter().map(to).collect();
        // There is more in it than this line. In the middle of a window its cross may stand.
        !bare(img, &line, &[], None, &[ink]).is_empty() && seen.iter().filter(|c| alike(**c, ink)).count() * 10 > seen.len() * 6
    }

    /// Give a shape its colour for sure: with the fill tool, once more where that or the colour was
    /// not chosen after all, and otherwise by hand. False when it was by hand, None when it has none.
    #[allow(clippy::too_many_arguments)]
    fn fill_in(&mut self, hands: &mut Box<dyn Hands>, kit: &mut Kit, mut job: Job, width: f64, was: &mut Rgb, shown: &mut Instant, gate: &dyn Gate) -> Result<Option<bool>> {
        let colour = job.want;
        for turn in 0..3 {
            if kit.fill.is_none() { break; }
            self.take(hands, kit, true, colour, gate)?;
            match self.flood(hands, &job, was, gate)? {
                Flood::Done => { kit.came.extend(job.want.map(|c| c.map(i32::from))); return Ok(Some(true)); }
                // Once that has worked, the tool is not the reason.
                Flood::Nothing | Flood::Dab => { (kit.holds, self.sketched.slow) = (None, true); if turn > 0 { if kit.came.is_empty() && !self.sketched.pours { kit.fill = None; } break; } }
                Flood::Leak => {
                    let gaps = std::mem::take(&mut self.sketched.gaps);
                    if gaps.is_empty() || kit.pens.is_empty() || job.shut { break; }
                    self.take(hands, kit, false, kit.ink, gate)?;
                    for gap in gaps { self.stroke(hands, &path(&gap), shown, gate)?; }
                    gate.sleep(Duration::from_millis(30))?;
                    *was = look(hands);
                    job.shut = true;
                }
                Flood::Other(c) => {
                    (kit.colour, self.sketched.slow) = (None, true);
                    // Twice the same, and new: that is how this app shows it.
                    if turn > 0 { if kit.came.iter().any(|o| alike(*o, c)) || c.iter().all(|v| *v < 60) { return Ok(None); } job.want = Some(c.map(|v| v as u8)); }
                }
            }
        }
        if kit.pens.is_empty() && !kit.bare || !job.pen { return Ok(None); }
        self.take(hands, kit, false, colour, gate)?;
        let line = self.sketched.all[job.which].line.clone();
        let holes: Vec<Vec<Point>> = job.holes.iter().map(|i| self.sketched.all[*i].line.clone()).collect();
        self.shade(hands, &line, &holes.iter().map(Vec::as_slice).collect::<Vec<_>>(), width, shown, gate)?;
        self.sketched.all[job.which].painted = Some((self.sketched.looks, self.sketched.sketches, 0.));
        *was = look(hands);
        Ok(Some(false))
    }
    /// Paint for what is in the picture already, whoever drew it: the closed area, or the line, that is
    /// meant by this point, as a part of what stands in this box. The fill tool does it. Where paint runs
    /// out of it, or there is no such tool, the pen does. A note says why nothing came of it.
    #[allow(clippy::too_many_arguments)]
    fn recolour(&mut self, hands: &mut Box<dyn Hands>, kit: &mut Kit, (at, old): (Point, Old), (thing, sure): ([f64; 4], bool), want: Option<Paint>, was: &mut Rgb, shown: &mut Instant, gate: &dyn Gate) -> Result<Option<&'static str>> {
        let place = hands.place();
        let (sx, sy) = scale(was, place);
        let aim = ((at.0 - place[0]) * sx, (at.1 - place[1]) * sy);
        let thing = [(thing[0] - place[0]) * sx, (thing[1] - place[1]) * sy, thing[2] * sx, thing[3] * sy];
        let from = |p: Point| (place[0] + p.0 / sx, place[1] + p.1 / sy);
        let Some(part) = (match old { Old::Area => super::paint::area(was, aim, thing, sx, sure), Old::Line => stripe(was, aim, thing, sx) }) else {
            return Ok(Some(if old == Old::Line { "no line of its own is there: it is part of a larger one, or none at all. The area in it is painted with fill x y colour" }
                else { BEHIND }));
        };
        // It has that colour already.
        if want.is_some_and(|w| alike(w.map(i32::from), part.colour) || self.sketched.shades.iter().any(|s| s.0 == w && alike(s.1, part.colour))) { return Ok(None); }
        let near = |new: [i32; 3]| want.is_none_or(|w| (0..3).all(|c| (i32::from(w[c]) - new[c]).abs() <= 60));
        let (mut other, mut idle) = (None::<[i32; 3]>, 0);
        for _ in 0..if part.gap || kit.fill.is_none() { 0 } else { 3 } {
            gate.check()?;
            self.take(hands, kit, true, want, gate)?;
            self.tap(hands, from(part.spot), gate)?;
            let (after, n) = change(hands, was, part.bounds, part.n as f64, gate)?;
            let new = colour(&after, part.spot.0, part.spot.1);
            let (own, out) = part.painted(was, &after, new);
            // The soft edges of a line are of other colours: those stay.
            let (whole, kept) = (own * 10 >= part.n * if old == Old::Line { 4 } else { 8 }, out <= own / 12 + (150. * sx) as usize);
            // Twice the same other colour, and it came with a new choice: that is how this app shows it.
            if whole && kept && (near(new) || other.is_some_and(|o| alike(o, new)) && new.iter().any(|v| *v > 60) && !kit.came.iter().any(|c| alike(*c, new))) {
                *was = after;
                kit.came.push(new);
                if let Some(w) = want { self.sketched.shades.push((w, new)); }
                let ([l, t, w, h], at) = (part.bounds.map(|v| v as f64), at);
                let (x, y) = from((l, t));
                self.sketched.over.push(([x, y, w / sx, h / sy], part.colour));
                if let Some(k) = self.around(at) { self.sketched.all[k].painted = Some((self.sketched.looks, self.sketched.sketches, 0.)); }
                return Ok(None);
            }
            if n > 0 || out > 0 { self.take_back(hands, was, gate)?; }
            // Paint on the same paint changes nothing.
            idle += usize::from(n == 0 && out == 0);
            if idle > 1 && want.is_some() && near(part.colour) { return Ok(None); }
            // It ran out through a gap that is too small to be seen.
            if whole && !kept { break; }
            // Another colour, a dab of the pen, or nothing at all: a click on the tools got lost.
            if whole { (other, kit.colour) = (Some(new), None); } else { (kit.holds, kit.colour) = (None, None); }
        }
        if old == Old::Line || kit.pens.is_empty() && !kit.bare { return Ok(Some("the fill tool did not colour that, and what it did was taken back")); }
        // By hand, in lines from side to side.
        let all = part.rows(3. * sx, 3. * sx);
        let Some(longest) = all.iter().max_by(|a, b| (a[1].0 - a[0].0).total_cmp(&(b[1].0 - b[0].0))).copied() else { return Ok(Some("that area is too small for the pen")) };
        let first = longest.map(from).to_vec();
        // The first one shows how broad the pen is, and whether it is the pen, in that colour, at all.
        let (mut broad, mut seen) = (None, None::<(f64, [i32; 3])>);
        for _ in 0..3 {
            gate.check()?;
            self.take(hands, kit, false, want, gate)?;
            self.stroke(hands, &path(&first), shown, gate)?;
            let line = self.left_a_line(hands, was, &first, gate)?;
            if let Some((b, new)) = line {
                // Broader than there is room for, it would paint over the lines around it.
                let (b, same) = (b.max(1.) * sx, seen.is_some_and(|s| alike(s.1, new)) && new.iter().any(|v| *v > 60));
                if b <= f64::from(part.deep) * 1.8 && (near(new) || same) { broad = Some(b); break; }
                self.take_back(hands, was, gate)?;
            }
            seen = line;
            (kit.holds, kit.colour) = (None, None);
        }
        let Some(broad) = broad else {
            return Ok(Some(match seen {
                Some((_, new)) if near(new) => "the pen is too broad for that area, and what it did was taken back. Choose a thinner one first",
                Some(_) => "that colour could not be chosen in this app, and what was painted was taken back",
                None => "neither the fill tool nor the pen left any colour there",
            }));
        };
        // A thin pen takes long to cover it. Who asked for that colour can wait for it a little. Nobody wants
        // stripes, so it is all of it or nothing.
        let rows = part.rows(broad, (broad * 0.85).max(1.5));
        let takes = rows.iter().map(|r| 6. + (r[1].0 - r[0].0) / sx / STEP.1).sum::<f64>() * FRAME.as_secs_f64();
        if takes > if self.recolours() { 15. } else { 3. } {
            self.take_back(hands, was, gate)?;
            return Ok(Some("the fill tool cannot colour that, since its outline is open or there is no such tool, and the pen is too thin to cover it. Choose a broad brush first"));
        }
        for line in rows {
            gate.check()?;
            if gate.waiting() { break; }
            self.stroke(hands, &path(&line.map(from)), shown, gate)?;
        }
        gate.sleep(Duration::from_millis(40))?;
        let after = look(hands);
        let own = part.painted(was, &after, want.map_or([0; 3], |w| w.map(i32::from))).0;
        *was = after;
        Ok((own * 2 < part.n).then_some("only a part of that area took the colour"))
    }
    /// Cover a shape with lines of the pen, but not what is in front of it.
    fn shade(&mut self, hands: &mut Box<dyn Hands>, line: &[Point], front: &[&[Point]], width: f64, shown: &mut Instant, gate: &dyn Gate) -> Result<()> {
        // A thin pen would take forever to cover it: then it is shaded, as one does by hand.
        let gap = (width * 0.85).max(size(line) / 6000.).max(2.);
        for s in sketch::hatch(line, gap, if gap > width { 45. } else { 0. }) {
            for part in visible(&s, front) { self.stroke(hands, &path(&part), shown, gate)?; }
        }
        Ok(())
    }

    /// Paint one closed shape with the fill tool that is chosen. Where lines cross it, that takes
    /// several clicks. Paint that ran out of it, a dab, or another colour than wanted is taken back.
    fn flood(&mut self, hands: &mut Box<dyn Hands>, job: &Job, was: &mut Rgb, gate: &dyn Gate) -> Result<Flood> {
        let place = hands.place();
        let (sx, sy) = scale(was, place);
        let to = |p: &Point| ((p.0 - place[0]) * sx, (p.1 - place[1]) * sy);
        let from = |p: Point| (place[0] + p.0 / sx, place[1] + p.1 / sy);
        let on = |l: &[Point]| l.iter().map(to).collect::<Vec<Point>>();
        let line = on(&self.sketched.all[job.which].line);
        let holes: Vec<Vec<Point>> = job.holes.iter().map(|i| on(&self.sketched.all[*i].line)).collect();
        let (own, [l, t, r, b]) = (size(&line), edges(&line));
        let bounds = [l, t, r - l, b - t].map(|v| v.max(0.) as usize);
        // What most of a line shows is ink. What most of this shape shows is none.
        let mut inks: Vec<[i32; 3]> = self.sketched.all.iter().map(|o| { let mut all: Vec<_> = on(&o.seen).iter().map(|p| colour(was, p.0, p.1)).collect(); all.sort_unstable(); all.get(all.len() / 2).copied().unwrap_or_default() }).collect();
        inks.sort_unstable();
        inks.dedup();
        let (deep, room) = deepest(&line, &holes);
        let base = shown_in(was, &line, &holes, &inks, sx).unwrap_or(colour(was, deep.0, deep.1));
        let dark = inks.iter().any(|i| alike(*i, base));
        inks.retain(|i| !alike(*i, base));
        let want = job.want.map(|c| c.map(i32::from));
        let known = job.want.and_then(|w| self.sketched.shades.iter().rev().find(|s| s.0 == w)).map(|s| s.1);
        // Where its line left no ink there is no paper: what lies beside that is not for painting.
        let edge = { let seen = on(&self.sketched.all[job.which].seen); let mut all: Vec<_> = seen.iter().map(|p| colour(was, p.0, p.1)).collect(); all.sort_unstable();
            let ink = all.get(all.len() / 2).copied().unwrap_or_default();
            seen.into_iter().map(|p| { let c = colour(was, p.0, p.1); (p, (0..3).all(|k| (c[k] - ink[k]).abs() <= 60)) }).collect::<Vec<_>>() };
        let beyond = |p: &Part| {
            if p.area > own * 0.5 { return false; }
            let by: Vec<bool> = edge.iter().filter(|e| nearest(&p.cells, e.0).1 < 8. * sx).map(|e| e.1).collect();
            by.len() > 5 && by.iter().filter(|i| **i).count() * 5 < by.len()
        };
        let mut parts = bare(was, &line, &holes, known.or(want), &inks);
        parts.retain(|p| !beyond(p));
        // Others cover nearly all of it: what still shows is the line, and no place for paint.
        if dark && want.is_some_and(|w| !alike(w, base)) && parts.iter().map(|p| p.area).sum::<f64>() < own * 0.06 { return Ok(Flood::Done); }
        if let (true, Some(w)) = (parts.is_empty() && own < 1200. && room > 2., want) {
            if (0..3).any(|c| (w[c] - base[c]).abs() > 60) { parts.push(Part { cells: vec![deep], mid: deep, area: (room - 2.).powi(2) }); }
        }
        let aim = job.aim.as_ref().map(to);
        if let Some(aim) = aim { parts.sort_by(|a, b| nearest(&a.cells, aim).1.total_cmp(&nearest(&b.cells, aim).1)); }
        let Some(part) = parts.first() else { return Ok(if want.is_some() { Flood::Done } else { Flood::Nothing }) };
        // Where it was aimed at, if that is a plain place. Never on a line: all lines would take the colour.
        let mut spot = aim.map(|a| nearest(&part.cells, a)).filter(|n| n.1 < 6.).map_or(part.mid, |n| n.0);
        let (mut due, mut gone, mut paint) = (part.area, 0, None);
        let (much, mut left_out) = (own * 0.06 + 150., vec![]);
        let holes_in = |was: &Rgb, now: &Rgb, new| leaks(was, now, &line, new, sx).into_iter().map(|g| g.into_iter().map(from).collect()).collect::<Vec<Vec<Point>>>();
        // The next one that is still bare. A corner so sharp that its paint would run out stays as it is.
        let next = |was: &Rgb, new: [i32; 3], but: &[Point]| {
            let fresh = |all: Vec<Part>| all.into_iter().find(|p| !but.contains(&p.mid) && !beyond(p)).map(|p| (p.mid, p.area));
            fresh(bare(was, &line, &holes, Some(new), &inks)).or_else(|| (!dark && !alike(base, new)).then(|| fresh(slivers(was, &line, &holes, base))).flatten())
        };
        for _ in 0..16 {
            // The picture shows it beforehand.
            let mark = colour(was, spot.0, spot.1).map(|v| if v > 127 { 0 } else { 255 });
            let then = poured(was, spot, &line, mark);
            let out = spilled(was, &then, &line, mark) as f64 > much;
            let minor = paint.filter(|_| due < own * 0.15);
            if let (true, Some(new)) = (out, minor) {
                left_out.push(spot);
                match next(was, new, &left_out) { Some(p) => { (spot, due) = p; continue }, None => break }
            }
            if out && !job.shut {
                self.sketched.gaps = holes_in(was, &then, mark);
                if !self.sketched.gaps.is_empty() { return Ok(Flood::Leak); }
            }
            self.tap(hands, from(spot), gate)?;
            let (after, n) = change(hands, was, bounds, due, gate)?;
            if n == 0 { break; }
            let new = colour(&after, spot.0, spot.1);
            if spilled(was, &after, &line, new) as f64 > much {
                let gaps = holes_in(was, &after, new);
                self.take_back(hands, was, gate)?;
                if let Some(new) = minor {
                    left_out.push(spot);
                    match next(was, new, &left_out) { Some(p) => { (spot, due) = p; continue }, None => break }
                }
                self.sketched.gaps = gaps;
                return Ok(Flood::Leak);
            }
            // A pencil or a spray only leaves a dab. Someone may want just that.
            if (n as f64) < due * 0.4 {
                if want.is_some() { self.take_back(hands, was, gate)?; } else { *was = after; }
                return Ok(Flood::Dab);
            }
            if want.is_some_and(|w| (0..3).any(|c| (w[c] - new[c]).abs() > 60)) { self.take_back(hands, was, gate)?; return Ok(Flood::Other(new)); }
            if let Some(w) = job.want.filter(|w| !self.sketched.shades.iter().any(|s| s.0 == *w && alike(s.1, new))) { self.sketched.shades.push((w, new)); }
            (*was, self.sketched.pours, paint) = (after, true, Some(new));
            gone += n;
            if job.single { break; }
            match next(was, new, &left_out) { Some(p) => (spot, due) = p, None => break }
        }
        if gone == 0 { return Ok(Flood::Nothing); }
        let far = aim.map_or(0., |a| { let n = line.len() as f64; let mid = line.iter().fold((0., 0.), |m, p| (m.0 + p.0 / n, m.1 + p.1 / n)); (a.0 - mid.0).hypot(a.1 - mid.1) });
        self.sketched.all[job.which].painted = Some((self.sketched.looks, self.sketched.sketches, far));
        Ok(Flood::Done)
    }

    /// Paint for the background: at the place that was named, or all of it that shows in this box.
    #[allow(clippy::too_many_arguments)]
    fn behind(&mut self, hands: &mut Box<dyn Hands>, kit: &mut Kit, colour_: Option<Paint>, at: Option<Point>, area: [f64; 4], was: &mut Rgb, gate: &dyn Gate) -> Result<bool> {
        if kit.fill.is_none() { return Ok(false); }
        let place = hands.place();
        let (sx, sy) = scale(was, place);
        let to = |p: Point| ((p.0 - place[0]) * sx, (p.1 - place[1]) * sy);
        let from = |p: Point| (place[0] + p.0 / sx, place[1] + p.1 / sy);
        let area = { let (l, t) = to((area[0], area[1])); [l, t, area[2] * sx, area[3] * sy] };
        let lines: Vec<Vec<Point>> = self.sketched.all.iter().map(|o| o.line.iter().map(|p| to(*p)).collect()).collect();
        let want = colour_.map(|c| c.map(i32::from));
        let (mut paper, mut done, mut again, mut sheet) = (None, false, true, None);
        // A picture that somebody else drew: which of its white places are things, only its lines tell.
        let theirs = lines.is_empty() || self.recolours();
        for _ in 0..10 {
            let all = ground(was, area, &lines, paper);
            let all = if theirs { open(was, all, &mut sheet, sx) } else { all };
            let named = at.map(to).filter(|_| !done).map(|p| nearest(&all.iter().map(|g| g.0).collect::<Vec<_>>(), p)).filter(|n| n.1 < 60. * sx).map(|n| n.0);
            let Some((spot, c)) = named.map(|p| (p, colour(was, p.0, p.1))).or(all.first().copied().filter(|_| at.is_none() || !done)) else { break };
            if want.is_some_and(|w| alike(w, c)) || colour_.is_some_and(|w| self.sketched.shades.iter().any(|s| s.0 == w && alike(s.1, c))) { return Ok(true); }
            paper.get_or_insert(c);
            self.take(hands, kit, true, colour_, gate)?;
            self.tap(hands, from(spot), gate)?;
            // Only there: a tool that was just chosen lights up, and that is no paint.
            let (after, n) = change(hands, was, area.map(|v| v.max(0.) as usize), area[2] * area[3] * 0.02, gate)?;
            let new = colour(&after, spot.0, spot.1);
            let right = want.is_none_or(|w| (0..3).all(|c| (w[c] - new[c]).abs() <= 60));
            // A dab, or the colour that was chosen before.
            if n < 400 || !right || alike(new, c) {
                if n > 0 && !alike(new, c) { self.take_back(hands, was, gate)?; }
                // Twice nothing came of it, since it looks like that already.
                if n < 400 && !again && right && want.is_some() && alike(new, c) { return Ok(true); }
                if !std::mem::take(&mut again) { break; }
                (kit.holds, kit.colour, self.sketched.slow) = (None, None, true);
                continue;
            }
            if let Some(w) = colour_ { self.sketched.shades.push((w, new)); }
            (*was, done) = (after, true);
        }
        Ok(done)
    }

    /// Paint for one closed shape, with the fill tool that is chosen. A note says what did not work.
    fn pour(&mut self, hands: &mut Box<dyn Hands>, at: Point, around: bool, was: &mut Rgb, shown: &mut Instant, gate: &dyn Gate) -> Result<Option<String>> {
        let Some(which) = self.around(at).filter(|_| !around) else {
            self.stroke(hands, &[(at, 3)], shown, gate)?;
            gate.sleep(Duration::from_millis(90))?;
            let now = look(hands);
            let n = differ(was, &now, [0, 0, was.w, was.h]).0;
            // Outside of all that was drawn, the paint runs over everything. As anyone would, take it back.
            if !around && !self.sketched.all.is_empty() && n > was.w * was.h / 12 {
                self.take_back(hands, was, gate)?;
                return Ok(Some("a dot was outside of every closed shape: the paint ran over the background and was taken back with cmd+z. Put it inside its shape, or write back x y for a coloured background".into()));
            }
            *was = now;
            return Ok((n == 0).then(|| NOTHING.into()));
        };
        let line = &self.sketched.all[which].line;
        let n = line.len() as f64;
        let mid = line.iter().fold((0., 0.), |m, p| (m.0 + p.0 / n, m.1 + p.1 / n));
        let (now, sx) = ((self.sketched.looks, self.sketched.sketches), scale(was, hands.place()).0);
        let mut single = false;
        // It has got a colour just before. A dot closer to its middle is meant for it even more.
        if let Some(then) = self.sketched.all[which].painted.filter(|then| then.0 == now.0) {
            if then.1 == now.1 { return Ok(None); }
            if (at.0 - mid.0).hypot(at.1 - mid.1) * sx > then.2 + 4. {
                // Otherwise a small part of it is meant, if lines keep that apart.
                let to = |p: &Point| ((p.0 - hands.place()[0]) * sx, (p.1 - hands.place()[1]) * sx);
                let line: Vec<Point> = line.iter().map(to).collect();
                let own = size(&line);
                let ink = { let mut all: Vec<_> = line.iter().map(|p| colour(was, p.0, p.1)).collect(); all.sort_unstable(); all[all.len() / 2] };
                let part = bare(was, &line, &[], None, &[ink]).into_iter().min_by(|a, b| nearest(&a.cells, to(&at)).1.total_cmp(&nearest(&b.cells, to(&at)).1));
                if part.is_some_and(|p| p.area > own * 0.4) { return Ok(Some("a dot was left out: that shape has its colour, and no closed outline is around the part that is meant".into())); }
                single = true;
            }
        }
        let job = Job { which, aim: Some(at), want: None, holes: self.sketched.holes(which), single, pen: false, shut: true };
        Ok(match self.flood(hands, &job, was, gate)? {
            Flood::Done | Flood::Dab | Flood::Other(_) => None,
            Flood::Nothing => Some(NOTHING.into()),
            Flood::Leak => Some("the paint ran out of its shape and was taken back with cmd+z: that outline has a gap".into()),
        })
    }
    /// Is anything to be seen where this line was just drawn, how broad is it, in points, and which
    /// colour has it? Slow apps get a moment.
    fn left_a_line(&mut self, hands: &mut Box<dyn Hands>, was: &Rgb, line: &[Point], gate: &dyn Gate) -> Result<Option<(f64, [i32; 3])>> {
        let place = hands.place();
        let (sx, sy) = scale(was, place);
        let [l, t, r, b] = edges(line);
        // With room for a broad one.
        let (x, y) = ((l - place[0] - 24.).max(0.), (t - place[1] - 24.).max(0.));
        let area = [x * sx, y * sy, (r - place[0] + 24. - x) * sx, (b - place[1] + 24. - y) * sy].map(|v| v.max(0.) as usize);
        for wait in [25, 35, 70, 130, 200] {
            gate.sleep(Duration::from_millis(wait))?;
            let now = look(hands);
            let n = differ(was, &now, area).0 as f64;
            if n <= (length(line) * sx * 0.15).max(3.) { continue; }
            let mut seen: Vec<[i32; 3]> = sketch::even(line, 6.).iter().map(|p| colour(&now, (p.0 - place[0]) * sx, (p.1 - place[1]) * sy)).collect();
            seen.sort_unstable();
            // Of a very short one the ends count for more than its length.
            return Ok(Some((if length(line) < 30. { 1. } else { n / (length(line) * sx) / sy }, seen[seen.len() / 2])));
        }
        Ok(None)
    }
    fn take_back(&mut self, hands: &mut Box<dyn Hands>, was: &mut Rgb, gate: &dyn Gate) -> Result<()> {
        self.deliver(None, &Op::Key("cmd+z".into()))?;
        gate.sleep(Duration::from_millis(140))?;
        *was = look(hands);
        Ok(())
    }
    fn shot_left(&self) -> f64 { self.shot.as_ref().map_or(0., |s| s.rect[0]) }
    fn shot_top(&self) -> f64 { self.shot.as_ref().map_or(0., |s| s.rect[1]) }

    /// One click, no longer than apps need it. What comes of it is looked at: only where one got lost they are held.
    fn tap(&mut self, hands: &mut Box<dyn Hands>, at: Point, gate: &dyn Gate) -> Result<()> {
        gate.check()?;
        self.sketched.taps.retain(|t| t.1.elapsed() < TWICE);
        if let Some(t) = self.sketched.taps.iter().rev().find(|t| (t.0.0 - at.0).hypot(t.0.1 - at.1) < 5.) { gate.sleep(TWICE.saturating_sub(t.1.elapsed()))?; }
        self.sketched.taps.push((at, Instant::now()));
        hands.free().map_err(theirs)?;
        // A frame has to pass before the next one: a tool that was just chosen is not there at once.
        let (before, held) = if self.sketched.slow { (FRAME, FRAME * 3) } else { (FRAME / 3, FRAME / 2) };
        let mut pen = Pen { hands: &mut **hands, down: None };
        self.show.at(at, false);
        pen.to(Mouse::Move, at)?;
        thread::sleep(before);
        pen.to(Mouse::Down, at)?;
        thread::sleep(held);
        pen.to(Mouse::Up, at)?;
        thread::sleep(FRAME);
        Ok(())
    }
    /// A drag while they draw or play, from nothing to nothing: a line, and no thing that is moved somewhere. Quick, because
    /// the next one follows, and whatever it is called ("fence post") it goes to nobody. None: not one of these.
    pub(super) fn line_drawn(&mut self, shot: &crate::capture::shot::Shot, from: (u32, u32), to: (u32, u32), text: &str, gate: &dyn Gate) -> Option<Result<Value>> {
        if self.mode != Mode::Run || self.approve == Approve::All || self.ordered() || !(self.playing || self.draws() || crate::agent::guard::live(&self.user_request)) { return None; }
        let (a, b) = (shot.to_screen(from.0 as f64, from.1 as f64)?, shot.to_screen(to.0 as f64, to.1 as f64)?);
        if self.nodes.is_empty() || self.on_control(a).is_some() || self.on_control(b).is_some() { return None; }
        Some(self.line(shot, a, b, text, gate))
    }
    fn line(&mut self, shot: &crate::capture::shot::Shot, a: Point, b: Point, text: &str, gate: &dyn Gate) -> Result<Value> {
        self.show.status(text);
        let mut hands = self.hands_for(true, false, gate)?;
        self.shot = Some(shot.clone());
        let place = hands.place();
        let inside = |p: Point| p.0 > place[0] && p.1 > place[1] && p.0 < place[0] + place[2] - 1. && p.1 < place[1] + place[3] - 1.;
        if !inside(a) || !inside(b) { return Err("That line leaves the window.".into()); }
        let was = look(&mut hands);
        let steps = ((b.0 - a.0).hypot(b.1 - a.1) / 26.).ceil().clamp(3., 40.) as usize;
        let points: Vec<(Point, u32)> = (0..=steps).map(|i| { let t = i as f64 / steps as f64; ((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), 1) }).collect();
        self.stroke(&mut hands, &points, &mut Instant::now(), gate)?;
        let (sx, sy) = scale(&was, place);
        let near = |lo: f64, hi: f64, from: f64, k: f64| (((lo - from - 6.) * k).max(0.) as usize, ((hi - from + 6.) * k).max(1.) as usize);
        let ((l, r), (t, d)) = (near(a.0.min(b.0), a.0.max(b.0), place[0], sx), near(a.1.min(b.1), a.1.max(b.1), place[1], sy));
        let (_, n) = change(&mut hands, &was, [l, t, r - l, d - t], 60., gate)?;
        self.steps += 1;
        Ok(json!({"verified": n > 0, "drew": n > 0, "note": if n > 0 { "" } else { "Nothing is to be seen of that line. Is it your turn to draw, and is a pen chosen?" }}))
    }
    /// One line without lifting the pen. It goes up at once when the person takes over or stops it.
    fn stroke(&mut self, hands: &mut Box<dyn Hands>, points: &[(Point, u32)], shown: &mut Instant, gate: &dyn Gate) -> Result<()> {
        let Some(&(from, _)) = points.first() else { return Ok(()) };
        hands.free().map_err(theirs)?;
        let mut pen = Pen { hands: &mut **hands, down: None };
        self.show.at(from, false);
        pen.to(Mouse::Move, from)?;
        thread::sleep(FRAME / 3);
        pen.to(Mouse::Down, from)?;
        thread::sleep(FRAME * points[0].1);
        for (i, &(p, frames)) in points.iter().enumerate().skip(1) {
            pen.to(Mouse::Drag, p)?;
            if shown.elapsed() > Duration::from_millis(30) { self.show.at(p, true); *shown = Instant::now(); }
            thread::sleep(FRAME * frames);
            if i % 4 == 0 {
                pen.hands.free().map_err(theirs)?;
                gate.check()?;
            }
        }
        let last = points.last().map_or(from, |p| p.0);
        pen.to(Mouse::Up, last)?;
        self.show.at(last, false);
        thread::sleep(FRAME / 3);
        Ok(())
    }
}

/// What is said when the person takes the mouse.
fn theirs(e: String) -> String { if e.starts_with("You took over") { format!("Paused: {e}. Say “continue” to go on.") } else { e } }
/// How broad the pen is, in points: by all that changed since the first line, and how long the lines are.
fn broadness(first: &Rgb, now: &Rgb, area: [usize; 4], inked: f64, (sx, sy): Point) -> f64 {
    if inked < 1. { return 2.; }
    (differ(first, now, area).0 as f64 / (inked * sx.max(0.1)).max(1.) / sy.max(0.1)).clamp(1., 80.)
}
/// The picture once a click has done its work, and how much of it changed there. Mostly that is so at
/// once; slow apps get a moment. A page where nothing moves at all, not even the tool that was just
/// chosen, is busy (one saves the picture now and then): it has the click still to come.
fn change(hands: &mut Box<dyn Hands>, was: &Rgb, area: [usize; 4], due: f64, gate: &dyn Gate) -> Result<(Rgb, usize)> {
    let (begun, mut last) = (Instant::now(), 0);
    loop {
        gate.sleep(Duration::from_millis(25))?;
        let now = look(hands);
        let n = differs(was, &now, area, 14).0;
        // All of it, or no more than at the last look.
        if n as f64 >= due * 0.9 || n > 0 && n == last || begun.elapsed() > Duration::from_millis(if n == 0 && now.px == was.px { 1000 } else { 400 }) { return Ok((now, n)); }
        last = n;
    }
}

#[test]
fn tools_are_known_by_their_names() {
    for (name, is) in [("Pencil (P)", "pencil"), ("Brush Tool", "brush"), ("Fill With Color", "fill with color"), ("Draw — P or 7", "draw"), ("Pen [B]", "pen"), ("Paint Bucket - G", "paint bucket")] { assert_eq!(called(name), is); }
    assert!(!PENS.contains(&called("Brush size").as_str()) && !FILLS.contains(&called("Fill out the form").as_str()));
    let named = |r: &str| PENS.into_iter().filter(|p| wanted(r, p)).collect::<Vec<_>>();
    assert_eq!(named("Draw two pencil strokes, then undo the second."), ["pencil"]);
    assert_eq!(named("open paint and sketch a cat with crayons"), ["crayon"]);
    assert!(named("use the brush").contains(&"paint brush") && named("draw a house in the paint app").is_empty());
    for (name, is) in [("Rectangle", true), ("Fill With Color", true), ("Text tool", true), ("Eraser/Color Eraser", true), ("Undo", false), ("Brush size", false), ("Clear", false), ("OK", false)] { assert_eq!(another(&called(name)), is, "{name}"); }
}
