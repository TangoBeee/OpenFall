//! A picture written as shapes on a grid from 0 to 100, and the lines a hand makes of them.
use super::{clip, palette::meant, Result};
use crate::{engine::live::sketch, platform::Point};

/// The most from point to point in a curve, and on a straight line, where nothing between them can be missed.
pub(super) const STEP: (f64, f64) = (20., 120.);

/// What of a picture that is there already gets a colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Old { Area, Line }

/// One shape, on the grid of its box.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Piece {
    /// Shaded with the pen, inside its outline.
    pub fill: bool,
    /// Only a click: for a fill tool, or a dab.
    pub dot: bool,
    /// Paint for the background, around all objects.
    pub around: bool,
    /// Only paint, for what stands at this point in the picture, whoever drew it.
    pub old: Option<Old>,
    /// Fits a box, as the shape tools of apps draw it from corner to corner.
    pub boxed: bool,
    /// What a closed shape is painted with and a line is drawn with.
    pub colour: Option<[u8; 3]>,
    pub lines: Vec<Vec<Point>>,
}
impl Piece {
    /// Its closed outline, if it has one.
    pub fn outline(&self) -> Option<&Vec<Point>> { self.lines.iter().find(|l| closed(l)).filter(|_| !self.dot) }
}

/// A picture whose parts run out of its box, made smaller as a whole until it fits: at the edge of the
/// paper they would be cut off. And no part of it twice.
pub(super) fn fitted(all: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = vec![];
    for p in all { if p.dot || !out.contains(&p) { out.push(p); } }
    if out.iter().filter(|p| !p.dot).count() < 6 { return out; }
    let ends = |k: fn(&Point) -> f64| out.iter().filter(|p| !p.dot).flat_map(|p| p.lines.iter().flatten()).map(k).fold((0f64, 100f64), |(a, b), v| (a.min(v), b.max(v)));
    let ((l, r), (t, b)) = (ends(|p| p.0), ends(|p| p.1));
    let (wide, high) = (r - l, b - t);
    if wide.max(high) <= 102. || wide.max(high) > 290. { return out; }
    let k = 100. / wide.max(high);
    let (x, y) = ((100. - wide * k) / 2., (100. - high * k) / 2.);
    for p in out.iter_mut().filter(|p| !p.dot).flat_map(|p| p.lines.iter_mut().flatten()) { *p = (x + (p.0 - l) * k, y + (p.1 - t) * k); }
    out
}

const HOW: &str = "Shapes are line, poly, rect, circle, ellipse, triangle, back, or a path like M 0 50 Q 50 0 100 50, separated by ;";
const KINDS: [&str; 19] = ["line", "poly", "polyline", "polygon", "triangle", "rect", "rectangle", "box", "square", "circle", "ellipse", "oval", "dot", "point", "tap", "click", "back", "background", "path"];
/// Paint for the area, and for the line, that is there at a point.
const PAINTS: [&str; 9] = ["fill", "paint", "colour", "color", "recolour", "recolor", "pour", "bucket", "flood"];
const EDGES: [&str; 5] = ["outline", "stroke", "border", "edge", "contour"];

/// What the person is told while it is drawn: "Colouring it light brown".
pub(super) fn said(shapes: &str) -> String {
    let what = |part: &str| {
        let words: Vec<String> = part.split_whitespace().map(str::to_lowercase).collect();
        let is = |all: &[&str]| words.first().is_some_and(|w| all.contains(&w.as_str()));
        let thing = if is(&PAINTS) { "it" } else if is(&EDGES) { "the line" } else if is(&["back", "background"]) { "the background" } else { return None };
        let colour: Vec<&str> = words[1..].iter().map(String::as_str).filter(|w| w.chars().all(char::is_alphabetic)).collect();
        Some(format!("Colouring {thing} {}", colour.join(" ")).trim().to_string())
    };
    let mut all: Vec<Option<String>> = shapes.split([';', '\n']).filter(|p| !p.trim().is_empty()).map(what).collect();
    if all.is_empty() || all.contains(&None) { return "Drawing".into(); }
    if all.len() > 1 { "Colouring".into() } else { all.remove(0).unwrap_or_default() }
}

/// How a shape is to look, by the words around its numbers.
#[derive(Clone, Copy, Default)]
struct Look {
    colour: Option<[u8; 3]>,
    /// To be shaded.
    fill: bool,
    /// Only its line has that colour, and nothing is in it.
    hollow: bool,
}
/// The words for a colour among these: the longest that is one, and the last of those.
fn paint(said: &[String]) -> Option<[u8; 3]> { (1..=said.len()).rev().find_map(|n| said.windows(n).rev().find_map(|w| meant(&w.join(" ")))) }
/// What is no colour is given back.
fn looks(words: &[&str]) -> std::result::Result<Look, String> {
    let (mut fill, mut edge, mut part, mut said, mut line) = (false, false, None, vec![], vec![]);
    for w in words {
        match w.to_lowercase().as_str() {
            "fill" | "filled" | "solid" => (fill, edge) = (true, false),
            // How its outline should be is not what it is painted with: "yellow with a black outline".
            "stroke" | "outline" | "outlined" | "border" | "edge" => {
                let own = match part { Some(i) => i, None if meant(&said.join(" ")).is_some() => if fill { said.len() } else { 0 }, None => said.len().saturating_sub(1) };
                if !edge && paint(&said[own..]).is_some() { line = said.split_off(own); }
                edge = true;
            }
            "with" | "and" => part = Some(said.len()),
            "none" => fill = false,
            "in" | "color" | "colour" | "coloured" | "colored" | "the" | "using" | "closed" | "open" => {}
            w if edge => line.push(w.to_string()),
            w => said.push(w.to_string()),
        }
    }
    match paint(&said) {
        None if !said.is_empty() => Err(clip(&said.join(" "), 40)),
        // Lines are dark by themselves.
        None if !fill => Ok(paint(&line).filter(|c| c.iter().any(|v| *v > 60)).map_or(Look::default(), |c| Look { colour: Some(c), fill, hollow: true })),
        colour => Ok(Look { colour, fill, hollow: false }),
    }
}

/// Read shapes, forgiving about how they are written. `w` and `h` are those of the box in points: a
/// circle stays round in a box that is not square.
pub(super) fn pieces(shapes: &str, w: f64, h: f64) -> Result<(Vec<Piece>, Option<String>)> {
    let (mut out, mut wrong, mut strange) = (vec![], None, vec![]);
    for part in shapes.split([';', '\n', '\r', '|']) {
        let part = part.replace(['(', ')', ',', '=', ':', '"'], " ");
        let all: Vec<&str> = part.split_whitespace().collect();
        if all.is_empty() { continue; }
        let path = |w: &str| w.strip_prefix(['M', 'm']).is_some_and(|r| r.is_empty() || r.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '.')));
        let at = all.iter().position(|w| KINDS.contains(&w.to_lowercase().as_str()) || path(w))
            .or_else(|| all.iter().position(|w| EDGES.contains(&w.to_lowercase().as_str()))).or_else(|| all.iter().position(|w| PAINTS.contains(&w.to_lowercase().as_str()))).unwrap_or(0);
        let word = |w: &str| w.starts_with('#') || w.chars().count() > 2 && w.chars().all(char::is_alphabetic);
        let (said, words): (Vec<&str>, Vec<&str>) = all.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, w)| *w).partition(|w| word(w));
        let kind = all[at].to_lowercase();
        let named = kind.chars().count() > 1 && kind.chars().all(char::is_alphabetic);
        let paints = PAINTS.contains(&kind.as_str()) || EDGES.contains(&kind.as_str());
        let Look { colour, fill, hollow } = match looks(&said) {
            Ok(l) => l,
            Err(_) if !paints && !KINDS.contains(&kind.as_str()) && named => Look::default(),
            Err(e) => {
                if !strange.contains(&e) { strange.push(e); }
                // With whatever colour is chosen just now it would get a wrong one.
                if paints { continue; }
                Look::default()
            }
        };
        let mut n: Vec<f64> = vec![];
        if named && kind != "path" {
            n = words.iter().map_while(|w| w.parse().ok()).collect();
            // One value too many, or a point that was cut off.
            if kind.starts_with("poly") && n.len() % 2 == 1 { n.pop(); }
        }
        // How far this is out of the box. An ellipse is often written like a box, by its corner and
        // size, and a size as the far corner: what fits is meant.
        let over = |lo: f64, hi: f64| (-lo).max(0.) + (hi - 100.).max(0.);
        if let (true, [x, y, a, b, ..]) = (matches!(kind.as_str(), "ellipse" | "oval"), n.as_slice()) {
            if over(x - a, x + a) + over(y - b, y + b) > over(*x, x + a) + over(*y, y + b) + 10. { n = vec![x + a / 2., y + b / 2., a / 2., b / 2.]; }
        }
        if let (true, [x, y, a, b, ..]) = (matches!(kind.as_str(), "rect" | "rectangle" | "box"), n.as_mut_slice()) {
            for (from, size) in [(x, a), (y, b)] { if *from + *size > 104. && size > from && *size <= 104. { *size -= *from; } }
        }
        // Radii on the grid that look the same in both directions.
        let (rx, ry) = (w.min(h) / w, w.min(h) / h);
        let says = |n: &[f64]| n.iter().map(f64::to_string).collect::<Vec<_>>().join(" ");
        let click = |lines| Piece { fill: false, dot: true, around: kind.starts_with("back"), old: None, boxed: false, colour, lines };
        // "fill 50 60 red": what is there at that point, or in the middle of that box.
        if let (true, [x, y, more @ ..]) = (paints, n.as_slice()) {
            let at = if let [w, h, ..] = more { (x + w / 2., y + h / 2.) } else { (*x, *y) };
            out.push(Piece { old: Some(if EDGES.contains(&kind.as_str()) { Old::Line } else { Old::Area }), ..click(vec![vec![at]]) });
            continue;
        }
        let (text, close) = match (kind.as_str(), n.as_slice()) {
            ("dot" | "point" | "tap" | "click" | "back" | "background", [x, y, ..]) => { out.push(click(vec![vec![(*x, *y)]])); continue }
            // Where the background is can be seen.
            ("back" | "background", _) if colour.is_some() => { out.push(click(vec![])); continue }
            ("circle", [x, y, r, ..]) => (format!("ellipse {x} {y} {} {}", r * rx, r * ry), false),
            ("ellipse" | "oval", [x, y, a, b, ..]) => (format!("ellipse {x} {y} {a} {b}"), false),
            ("rect" | "rectangle" | "box", [x, y, a, b, ..]) => (format!("rect {x} {y} {a} {b}"), false),
            ("square", [x, y, a, ..]) => (format!("rect {x} {y} {} {}", a * 2. * rx.min(1.) / (rx + ry).min(2.).max(1.), a), false),
            ("line" | "poly" | "polyline", n) if n.len() >= 4 && n.len() % 2 == 0 => (format!("poly {}", says(n)), false),
            ("polygon" | "triangle", n) if n.len() >= 6 && n.len() % 2 == 0 => (format!("poly {}", says(n)), true),
            _ if named && kind != "path" => { wrong.get_or_insert(format!("{:?} is not a shape I can draw. {HOW}", clip(part.trim(), 60))); continue }
            _ => ((kind != "path").then_some(all[at]).into_iter().chain(words.iter().copied()).collect::<Vec<_>>().join(" "), false),
        };
        let mut lines = match sketch::strokes(&text) {
            Ok(lines) => lines,
            Err(e) => { wrong.get_or_insert(format!("{:?}: {e} {HOW}", clip(part.trim(), 60))); continue }
        };
        for l in &mut lines {
            // Shading needs an outline that is closed, and paint one without a gap.
            let (long, gap) = (length(l), l.first().zip(l.last()).map_or(0., |(a, b)| (a.0 - b.0).hypot(a.1 - b.1)));
            // A window of four corners was meant to be one, even without the way back to the first.
            let nearly = if kind.starts_with("poly") { 0.55 } else { 0.12 };
            if (close || fill || gap < long * nearly) && l.len() > 2 && l.first() != l.last() { l.push(l[0]); }
        }
        // Drawn in two lines it is nothing that paint belongs into.
        if hollow { lines = lines.into_iter().flat_map(|l| if closed(&l) { let k = l.len() / 2; vec![l[..=k].to_vec(), l[k..].to_vec()] } else { vec![l] }).collect(); }
        out.push(Piece { fill: fill && colour.is_none(), dot: false, around: false, old: None, boxed: text.starts_with("ellipse") || text.starts_with("rect"), colour, lines });
    }
    if !strange.is_empty() {
        let said = strange.iter().map(|s: &String| format!("{s:?}")).collect::<Vec<_>>().join(" and ");
        let said = format!("{said} {}: use plain words like light brown, or #c08040", if strange.len() > 1 { "are no colours I know" } else { "is no colour I know" });
        wrong = Some(wrong.map_or(said.clone(), |w| format!("{w}; {said}")));
    }
    if out.is_empty() { return Err(wrong.unwrap_or(format!("There is nothing to draw. {HOW}"))); }
    // One that is far out of the box is a slip. Many are another way to count.
    let (many, far) = (out.len(), |p: &Piece| p.lines.iter().flatten().any(|p| p.0.max(p.1) > 160. || p.0.min(p.1) < -60.));
    // A picture that simply grew over the edge is made smaller as a whole (see fitted).
    let grew = many > 5 && out.iter().filter(|p| far(p)).count() > 2 && out.iter().filter(|p| !far(p)).count() * 3 > many
        && out.iter().flat_map(|p| p.lines.iter().flatten()).all(|p| p.0.max(p.1) <= 230. && p.0.min(p.1) >= -60.);
    out.retain(|p| grew || !far(p));
    if out.len() < many { wrong.get_or_insert(format!("{} of the shapes reach far out of the box, where everything is from 0 to 100", many - out.len())); }
    if out.len() * 2 <= many {
        return Err("Inside the box everything is from 0 to 100: 0 0 is its top left, 100 100 its bottom right. Give the shapes on that grid, not in pixels.".into());
    }
    if out.iter().flat_map(|p| p.lines.iter().flatten()).count() > 12_000 { return Err("That drawing has too many points.".into()); }
    Ok((out, wrong))
}

/// Shapes that are counted in pixels of the screenshot, as everything else on it, put on the grid of this
/// box. None where that is not what they are.
pub(super) fn on_grid(shapes: &str, [x, y, w, h]: [f64; 4]) -> Option<String> {
    let mut out = vec![];
    for part in shapes.split([';', '\n', '|']) {
        let part = part.replace(['(', ')', ',', '=', ':', '"'], " ");
        if part.trim().is_empty() { continue; }
        let kind = part.split_whitespace().map(str::to_lowercase).find(|w| [KINDS.as_slice(), &EDGES, &PAINTS].iter().any(|all| all.contains(&w.as_str())))?;
        // The first two numbers are a place, and what follows is a size, or more places.
        let sized = PAINTS.contains(&kind.as_str()) || EDGES.contains(&kind.as_str()) || matches!(kind.as_str(), "circle" | "ellipse" | "oval" | "rect" | "rectangle" | "box" | "square");
        if kind == "path" { return None; }
        let (mut n, mut said) = (0, vec![]);
        for word in part.split_whitespace() {
            let Ok(v) = word.parse::<f64>() else { said.push(word.to_string()); continue };
            let (from, all) = if n % 2 == 0 { (x, w) } else { (y, h) };
            if sized && n > 1 { said.push(format!("{:.1}", v / if kind == "circle" { w.min(h) } else { all } * 100.)); }
            else if (from - 3. ..=from + all + 3.).contains(&v) { said.push(format!("{:.1}", ((v - from) / all * 100.).clamp(0., 100.))); }
            else { return None; }
            n += 1;
        }
        out.push(said.join(" "));
    }
    (!out.is_empty()).then(|| out.join("; "))
}

/// Is this the sky behind it all: a shape with a colour that is as large as the whole picture?
pub(super) fn backdrop(piece: &Piece, [l, t, w, h]: [f64; 4]) -> bool {
    piece.colour.is_some() && piece.outline().is_some_and(|o| {
        let e = edges(o);
        e[0] < l + w * 0.03 && e[1] < t + h * 0.03 && e[2] > l + w * 0.97 && e[3] > t + h * 0.97 && size(o) > w * h * 0.9
    })
}
/// Is this the ground or the sea: a shape with a colour from side to side, down to the end of the picture? Its upper edge, then.
pub(super) fn earth(piece: &Piece, [l, t, w, h]: [f64; 4]) -> Option<f64> {
    let e = edges(piece.outline().filter(|_| piece.colour.is_some())?);
    (e[0] < l + w * 0.03 && e[2] > l + w * 0.97 && e[3] > t + h * 0.97 && e[1] > t + h * 0.15 && size(piece.outline()?) > (e[2] - e[0]) * (e[3] - e[1]) * 0.9).then_some(e[1])
}
pub(super) fn length(l: &[Point]) -> f64 { l.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum() }
pub(super) fn size(l: &[Point]) -> f64 { l.windows(2).map(|p| p[0].0 * p[1].1 - p[1].0 * p[0].1).sum::<f64>().abs() / 2. }
pub(super) fn closed(l: &[Point]) -> bool { l.len() > 3 && l.first() == l.last() }
/// Left, top, right and bottom.
pub(super) fn edges(l: &[Point]) -> [f64; 4] {
    l.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |e, p| [e[0].min(p.0), e[1].min(p.1), e[2].max(p.0), e[3].max(p.1)])
}
pub(super) fn inside(l: &[Point], p: Point) -> bool {
    l.windows(2).filter(|e| (e[0].1 > p.1) != (e[1].1 > p.1) && p.0 < e[0].0 + (p.1 - e[0].1) * (e[1].0 - e[0].0) / (e[1].1 - e[0].1)).count() % 2 == 1
}
/// Does a line lie in this shape as a whole? A door that stands on the edge of its wall does.
pub(super) fn within(line: &[Point], shape: &[Point]) -> bool {
    let all = sketch::even(line, 3.);
    let n = all.len().max(1) as f64;
    let mid = all.iter().fold((0., 0.), |m, p| (m.0 + p.0 / n, m.1 + p.1 / n));
    all.iter().filter(|p| inside(shape, (p.0 + (mid.0 - p.0) * 0.05, p.1 + (mid.1 - p.1) * 0.05))).count() * 20 > all.len() * 19
}
/// What is seen of a line behind the shapes in front of it. It ends just under their edge, so that
/// paint finds no gap there.
pub(super) fn visible(line: &[Point], front: &[&[Point]]) -> Vec<Vec<Point>> {
    let all = if front.is_empty() { vec![] } else { sketch::even(line, 1.) };
    let hidden: Vec<bool> = all.iter().map(|p| front.iter().any(|f| inside(f, *p))).collect();
    if !hidden.contains(&true) { return vec![line.to_vec()]; }
    let (mut out, mut on): (Vec<Vec<Point>>, bool) = (vec![], false);
    for (i, p) in all.iter().enumerate() {
        let near = hidden[i.saturating_sub(1)..(i + 2).min(all.len())].contains(&false);
        if near && !on { out.push(vec![]); }
        if near { out.last_mut().unwrap().push(*p); }
        on = near;
    }
    out.retain(|l| length(l) > 2.5);
    // A closed one that was cut in the middle goes on where it began.
    sketch::order(out)
}

/// How far a point is from a line.
pub(super) fn beside(line: &[Point], p: Point) -> f64 {
    line.windows(2).map(|e| {
        let (dx, dy) = (e[1].0 - e[0].0, e[1].1 - e[0].1);
        let t = (((p.0 - e[0].0) * dx + (p.1 - e[0].1) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0., 1.);
        (p.0 - e[0].0 - t * dx).hypot(p.1 - e[0].1 - t * dy)
    }).fold(f64::MAX, f64::min)
}
/// The parts of a line that lie in this shape and in none of `holes`, at least `far` from their
/// edges, and that `still` shows: what is to be painted over when the shape came to stand in front of it.
pub(super) fn covered(line: &[Point], shape: &[Point], holes: &[Vec<Point>], far: f64, still: &dyn Fn(Point) -> bool) -> Vec<Vec<Point>> {
    let [l, t, r, b] = edges(shape);
    let (mut out, mut on): (Vec<Vec<Point>>, bool) = (vec![], false);
    for p in sketch::even(line, 1.5) {
        let is = p.0 > l && p.0 < r && p.1 > t && p.1 < b && inside(shape, p) && beside(shape, p) >= far
            && holes.iter().all(|h| !inside(h, p) && beside(h, p) >= far) && still(p);
        if is && !on { out.push(vec![]); }
        if is { out.last_mut().unwrap().push(p); }
        on = is;
    }
    out.retain(|l| l.len() > 1);
    out
}

/// With the app's own tool for lines, boxes or ellipses a shape is one drag, or one for each side.
pub(super) fn by_tool(piece: Piece, tool: &str) -> Result<Piece> {
    if piece.dot { return Ok(piece); }
    let lines: Vec<Vec<Point>> = if matches!(tool, "line" | "arrow") {
        piece.lines.iter().flat_map(|l| sketch::corners(l)).collect()
    } else if piece.boxed {
        let [l, t, r, b] = edges(&piece.lines.concat());
        vec![vec![(l, t), (r, b)]]
    } else { return Err(format!("Nothing was drawn: the {tool} tool of the app is chosen, and that shape needs its pencil or brush. Click that first.")); };
    Ok(Piece { fill: false, lines, ..piece })
}

/// What is left in a small shape once its line was drawn with a pen this broad: strokes along its
/// longer side.
pub(super) fn inner(line: &[Point], wide: f64) -> Vec<Vec<Point>> {
    let [l, t, r, b] = edges(line);
    let (w, h, mid) = (r - l - wide, b - t - wide, ((l + r) / 2., (t + b) / 2.));
    if w <= 0.5 || h <= 0.5 { return vec![]; }
    let rest: Vec<Point> = line.iter().map(|p| (mid.0 + (p.0 - mid.0) * w / (r - l), mid.1 + (p.1 - mid.1) * h / (b - t))).collect();
    let across = w.min(h);
    sketch::hatch(&rest, across / (across / wide.max(1.) - 0.2).ceil().max(1.) * 1.001, if h > w { 90. } else { 0. })
}

/// The points a hand goes through and how many frames it stays: as close in a curve as its bend
/// needs, wide apart on a straight line, and a frame longer at corners, so that none is cut off when
/// an app only sees the last of two.
pub(super) fn path(line: &[Point]) -> Vec<(Point, u32)> {
    let all = sketch::even(line, 2.);
    let (mut out, mut gone, mut turned) = (vec![], 0., 0.);
    for (i, &p) in all.iter().enumerate() {
        let far = |q: Point| (p.0 - q.0).hypot(p.1 - q.1);
        let end = i == 0 || i + 1 == all.len();
        let bend = if end { 0. } else { sketch::turn(all[i - 1], p, all[i + 1]) };
        if !end { (gone, turned) = (gone + far(all[i - 1]), turned + bend); }
        // In a tiny circle no single point is one that would be missed.
        let hold = !end && bend > 0.5 && out.last().is_some_and(|l: &(Point, u32)| beside(&[l.0, all[i + 1]], p) > 0.8);
        // Half a point beside the curve is not to be seen.
        if end || hold || turned * gone / 8. > 0.5 || (turned + bend) * (gone + 2.) / 8. > 0.9 || gone + far(all[i + 1]) > if turned > 0.01 { STEP.0 } else { STEP.1 } {
            out.push((p, if hold { 2 } else { 1 }));
            (gone, turned) = (0., 0.);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_sky_is_told_from_what_stands_in_it() {
        let all = pieces("rect 0 0 100 100 #bfe3f5; rect 0 68 100 32 #2f7fb5; rect 0 0 100 100; circle 50 50 50 red", 300., 200.).unwrap().0;
        assert_eq!(all.iter().map(|p| backdrop(p, [0., 0., 100., 100.])).collect::<Vec<_>>(), [true, false, false, false]);
        assert_eq!(all.iter().map(|p| earth(p, [0., 0., 100., 100.])).collect::<Vec<_>>(), [None, Some(68.), None, None]);
    }
    #[test]
    fn a_picture_that_runs_out_of_its_box_is_made_smaller() {
        let read = |s: &str| fitted(pieces(s, 100., 100.).unwrap().0);
        let cat = "circle 50 0 20 orange; rect 20 20 60 60 orange; line 10 30 40 30; line 60 30 90 30; circle 45 0 3 black; circle 55 0 3 black";
        let all = read(cat);
        assert_eq!(all.len(), 6);
        assert!(all.iter().flat_map(|p| p.lines.iter().flatten()).all(|p| p.1 >= -0.1 && p.1 <= 100.1), "{all:?}");
        assert_eq!(read(&format!("{cat}; circle 55 0 3 black; circle 55 0 3 black")).len(), 6);
        // Counted up to 200 for once: nothing of it is lost.
        let dog = "rect 20 30 160 70 brown; circle 95 45 32 brown; rect 40 92 15 48 brown; rect 130 92 15 48 brown; rect 150 92 15 53 brown; circle 78 40 5 black; circle 112 40 5 black; line 165 55 200 30 brown";
        let (all, wrong) = pieces(dog, 100., 100.).unwrap();
        assert!(wrong.is_none() && all.len() == 8, "{wrong:?}");
        assert!(fitted(all).iter().flat_map(|p| p.lines.iter().flatten()).all(|p| p.0 >= -0.1 && p.0 <= 100.1));
        // What fits stays where it was put, and so do a few plain shapes.
        assert_eq!(read("circle 50 0 20 red"), pieces("circle 50 0 20 red", 100., 100.).unwrap().0);
    }
    #[test]
    fn shapes_are_read_however_they_are_written() {
        let all = pieces("rect 10 40 80 60; fill circle(50, 50, 20)\ntriangle 0 40 50 0 100 40 | dot 5 6; path M 0 0 Q 50 50 100 0", 200., 100.).unwrap().0;
        assert_eq!(all.len(), 5);
        assert!(!all[0].fill && all[1].fill && all[3].dot);
        assert_eq!(all[2].lines[0].first(), all[2].lines[0].last(), "a triangle is closed");
        // Round in a box twice as wide as high: 10 across the grid is as far as 20 down it.
        let [l, t, r, b] = edges(&all[1].lines[0]);
        assert!(((r - l) * 2. - (b - t)).abs() < 0.5 && (b - t - 40.).abs() < 0.5, "{l} {t} {r} {b}");
        assert!(pieces("rect 250 330 200 150", 200., 150.).unwrap_err().contains("0 to 100"));
        assert!(pieces("star 5 5", 1., 1.).unwrap_err().contains("not a shape") && pieces("rect a b", 1., 1.).is_err() && pieces(" ; ", 1., 1.).is_err());
        // One that cannot be read does not cost the others, a value too many counts for nothing, and a small gap is closed.
        let (all, wrong) = pieces("star 5 5; poly 53 30 49 5 66 5 53; M 10 10 Q 90 10 90 90 Q 10 90 12 12", 100., 100.).unwrap();
        assert!(all.len() == 2 && wrong.is_some_and(|w| w.contains("star")) && all[0].lines[0].len() == 3 && all[1].lines[0].first() == all[1].lines[0].last());
    }
    #[test]
    fn a_shape_says_its_colour_anywhere() {
        let red = meant("red");
        for s in ["rect 10 10 50 50 red", "red rect 10 10 50 50", "rect 10 10 50 50 fill red", "rect(10, 10, 50, 50) fill=red stroke=black", "filled red rectangle 10 10 50 50", "M 10 10 H 60 V 60 H 10 Z red", "path M10 10H60V60H10Z fill:red outline black", "Rect 10 10 50 50 in the color red"] {
            let (all, wrong) = pieces(s, 100., 100.).unwrap();
            assert!(wrong.is_none() && all.len() == 1 && all[0].colour == red && !all[0].fill && all[0].outline().is_some(), "{s}: {all:?} {wrong:?}");
            assert_eq!(edges(&all[0].lines[0]), [10., 10., 60., 60.], "{s}");
        }
        let one = |s: &str| pieces(s, 100., 100.).unwrap().0.remove(0);
        assert_eq!((one("line 0 0 50 50 dark green").colour, one("circle 5 5 3 #ff8800").colour), (meant("dark green"), Some([255, 136, 0])));
        let back = one("back light blue");
        assert!(back.around && back.dot && back.lines.is_empty() && back.colour == meant("light blue") && one("back 5 90 green").lines == vec![vec![(5., 90.)]]);
        for (s, is) in [("fill 50 60 light brown", "Colouring it light brown"), ("back cyan", "Colouring the background cyan"), ("outline 50 50 green", "Colouring the line green"), ("fill 50 50 #ff0000", "Colouring it"), ("fill 1 2 red; fill 3 4 blue", "Colouring"), ("rect 0 0 9 9 red", "Drawing"), ("rect 0 0 9 9; back red", "Drawing")] { assert_eq!(said(s), is); }
        // Paint for what is there already. A shape that says "fill" is a shape.
        for (s, old, at) in [("fill 50 60 red", Old::Area, (50., 60.)), ("red fill 50, 60", Old::Area, (50., 60.)), ("paint roof 40 50 20 20 red", Old::Area, (50., 60.)), ("color(50, 60) = red", Old::Area, (50., 60.)), ("outline 50 60 red", Old::Line, (50., 60.)), ("color outline 50 60 red", Old::Line, (50., 60.))] {
            let p = one(s);
            assert!(p.old == Some(old) && p.dot && p.lines == vec![vec![at]] && p.colour == red && p.outline().is_none(), "{s}: {p:?}");
        }
        assert!(one("fill circle 50 50 20").old.is_none() && one("rect 10 10 50 50 fill red").old.is_none() && one("rect 1 1 5 5 outline black").old.is_none() && one("dot 5 5 red").old.is_none());
        // What is no colour does not cost the shape, and each of them is named.
        let (all, wrong) = pieces("circle 50 50 20 blurple; rect 1 1 9 9 lightblue; rect 1 1 9 9 octarine; back", 100., 100.).unwrap();
        assert!(all.len() == 3 && all[0].colour.is_none() && all[1].colour == meant("light blue") && wrong.as_ref().is_some_and(|w| w.contains("\"blurple\" and \"octarine\" are no colours")), "{wrong:?}");
        // Paint of a colour that nobody knows is left out: it would be whatever is chosen just now.
        let (all, wrong) = pieces("fill 50 50 blurple; fill 20 20 sienna", 100., 100.).unwrap();
        assert!(all.len() == 1 && all[0].colour == meant("sienna") && wrong.is_some_and(|w| w.contains("blurple")) && pieces("fill 50 50 blurple", 100., 100.).unwrap_err().contains("no colour I know"));
        // What it is called stands beside its colour.
        for s in ["fill 50 50 front door dark brown", "fill 50 50 dark brown door", "door fill 50 50 darkbrown"] { assert_eq!(one(s).colour, meant("dark brown"), "{s}"); }
    }
    #[test]
    fn pixels_of_the_screenshot_are_put_on_the_grid() {
        let area = [59., 104., 542., 323.];
        let on = |s: &str| on_grid(s, area).map(|s| pieces(&s, 542., 323.).unwrap().0);
        let all = on("fill 285 260 sienna; fill 195 288 lightblue; back 70 120 cyan").unwrap();
        let near = |p: Point, q: Point| (p.0 - q.0).abs() < 0.2 && (p.1 - q.1).abs() < 0.2;
        assert!(near(all[0].lines[0][0], (41.7, 48.3)) && near(all[1].lines[0][0], (25.1, 57.0)) && all[0].colour == meant("sienna") && all[0].old == Some(Old::Area), "{all:?}");
        let all = on("rect 330 265.5 54.2 32.3 red; circle 330 265.5 32.3; line 59 104 601 427").unwrap();
        let ([l, t, r, b], [cl, ct, cr, cb]) = (edges(&all[0].lines[0]), edges(&all[1].lines[0]));
        assert!(near((l, t), (50., 50.)) && near((r, b), (60., 60.)) && ((cb - ct) - 20.).abs() < 0.3 && ((cr - cl) - 20. * 323. / 542.).abs() < 0.3 && all[2].lines[0].last() == Some(&(100., 100.)), "{all:?}");
        // Somewhere else on the screen it is something else that is wrong.
        assert!(on_grid("fill 700 260 red", area).is_none() && on_grid("M 300 300 Q 310 310 320 320 red", area).is_none() && on_grid("", area).is_none());
    }
    #[test]
    fn a_line_can_have_a_colour_of_its_own() {
        let one = |s: &str| pieces(s, 100., 100.).unwrap().0.remove(0);
        // Painted, with a line of another colour.
        for s in ["circle 50 50 20 yellow with a black outline", "circle 50 50 20 yellow, red outline", "circle 50 50 20 fill yellow stroke red", "circle 50 50 20 yellow and a dark red border", "filled circle 50 50 20 yellow red outline"] {
            let p = one(s);
            assert!(p.colour == meant("yellow") && p.outline().is_some(), "{s}: {p:?}");
        }
        // Only its line, and that closes.
        for s in ["circle 50 50 20 red outline", "circle 50 50 20 outline red", "circle 50 50 20 fill none stroke red", "circle 50 50 20 with a red border", "rect 10 10 50 50 red outline"] {
            let p = one(s);
            assert!(p.colour == meant("red") && p.outline().is_none() && !p.fill && p.lines.len() == 2 && p.lines[0].last() == p.lines[1].first() && p.lines[1].last() == p.lines[0].first(), "{s}: {p:?}");
        }
        let plain = one("circle 50 50 20 outline black");
        assert!(plain.colour.is_none() && plain.outline().is_some());
    }
    #[test]
    fn what_was_meant_is_drawn() {
        let span = |s: &str| edges(&pieces(s, 100., 100.).unwrap().0.remove(0).lines.remove(0)).map(f64::round);
        assert_eq!(span("ellipse 50 60 30 34"), [20., 26., 80., 94.]);
        // Written as a box: its middle and radii would be far outside.
        assert_eq!(span("ellipse 18 28 64 60"), [18., 28., 82., 88.]);
        assert_eq!((span("rect 36 43 10 19"), span("rect 54 43 64 19")), ([36., 43., 46., 62.], [54., 43., 64., 62.]));
        // Four corners of a window make a window; a smile and a bird stay open.
        let shut = |s: &str| { let l = pieces(s, 100., 100.).unwrap().0.remove(0).lines.remove(0); l.first() == l.last() };
        assert!(shut("poly 34 19 43 19 43 42 26 42") && !shut("poly 40 60 45 66 50 68 55 66 60 60") && !shut("poly 10 10 15 15 20 10") && !shut("M 25 60 Q 50 90 75 60"));
        // One slip does not cost the picture.
        let (all, wrong) = pieces("ellipse 50 50 20 20; ellipse 50 92 190 172; line 0 0 9 9", 100., 100.).unwrap();
        assert!(all.len() == 2 && wrong.is_some());
    }
    #[test]
    fn a_hand_goes_fast_on_a_line_and_slower_in_a_curve() {
        let line = path(&[(0., 0.), (460., 0.)]);
        assert!(line.len() <= 6 && line.windows(2).all(|p| p[1].0.0 - p[0].0.0 <= STEP.1 + 4.), "{line:?}");
        let round = &pieces("circle 50 50 40", 200., 200.).unwrap().0[0].lines[0];
        let round: Vec<Point> = round.iter().map(|p| (p.0 * 2., p.1 * 2.)).collect();
        let round = path(&round);
        assert!(round.windows(2).all(|p| (p[1].0.0 - p[0].0.0).hypot(p[1].0.1 - p[0].0.1) <= STEP.0), "{round:?}");
        // A corner is held, and reached.
        let bent = path(&[(0., 0.), (100., 0.), (100., 100.)]);
        assert!(bent.contains(&((100., 0.), 2)) && bent.last() == Some(&((100., 100.), 1)));
        // A pupil takes no longer than it has to.
        let small = &pieces("circle 50 50 8", 100., 100.).unwrap().0[0].lines[0];
        assert!((8..=11).contains(&path(small).len()), "{}", path(small).len());
        for r in [3., 4., 6., 9.] {
            let dot: Vec<Point> = pieces(&format!("circle 50 50 {r}"), 100., 100.).unwrap().0[0].lines[0].clone();
            let way = path(&dot);
            let line: Vec<Point> = way.iter().map(|p| p.0).collect();
            assert!(way.iter().map(|p| p.1).sum::<u32>() <= 11 && dot.iter().all(|p| beside(&line, *p) < 1.), "{r}: {way:?}");
            // With what its line covers already, all of it is covered.
            for wide in [2., 3., 4.] {
                let more = inner(&dot, wide);
                let bare = (0..400).map(|i| (50. + (i % 20) as f64 - 10., 50. + (i / 20) as f64 - 10.)).filter(|p| inside(&dot, *p) && beside(&line, *p) > wide * 0.5 + 0.6 && more.iter().all(|l| beside(l, *p) > wide * 0.5 + 0.6)).count();
                assert!(bare == 0 && more.len() <= 1, "{r} {wide}: {bare} {more:?}");
            }
        }
        // A narrow one gets its strokes along it.
        let bar = inner(&[(0., 0.), (8., 0.), (8., 60.), (0., 60.), (0., 0.)], 2.);
        assert!(bar.len() == 1 && path(&bar[0]).len() < 16, "{bar:?}");
    }
    #[test]
    fn the_apps_own_tools_draw_from_corner_to_corner() {
        let one = |s: &str| pieces(s, 100., 100.).unwrap().0.remove(0);
        assert_eq!(by_tool(one("rect 10 20 30 40"), "rectangle").unwrap().lines, vec![vec![(10., 20.), (40., 60.)]]);
        assert_eq!(by_tool(one("poly 0 0 50 0 50 50 0 0"), "line").unwrap().lines.len(), 3);
        assert!(by_tool(one("poly 0 0 50 0 50 50"), "ellipse").is_err() && by_tool(one("dot 5 5"), "ellipse").is_ok());
    }
    #[test]
    fn what_stands_in_front_hides_what_is_behind_it() {
        let rect = |x: f64, y: f64, w: f64, h: f64| vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)];
        let (crown, trunk, door) = (rect(20., 0., 60., 50.), rect(40., 30., 20., 60.), rect(45., 60., 10., 30.));
        // The trunk is seen from the edge of the crown down, in one line.
        let seen = visible(&trunk, &[&crown]);
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert!(edges(&seen[0])[1] > 47. && edges(&seen[0])[1] <= 50. && edges(&seen[0])[3] == 90., "{seen:?}");
        assert_eq!((visible(&trunk, &[]), visible(&crown, &[&door])), (vec![trunk.clone()], vec![crown.clone()]));
        // Across it: a piece on either side.
        assert_eq!(visible(&[(0., 20.), (100., 20.)], &[&crown]).len(), 2);
        // What is painted over when the crown comes later: the trunk in it, but not up to its edge.
        let over = covered(&trunk, &crown, &[], 3., &|_| true);
        let [_, t, _, b] = edges(&over.concat());
        assert!(t == 30. && (44. ..=47.).contains(&b) && covered(&door, &crown, &[], 3., &|_| true).is_empty(), "{over:?}");
        // What is in front of the crown is left alone, and so is what shows no more.
        assert!(covered(&trunk, &crown, &[rect(30., 20., 40., 25.)], 3., &|_| true).is_empty() && covered(&trunk, &crown, &[], 3., &|p| p.0 > 90.).is_empty());
        // A door on the lower edge of its wall is in it, and a trunk under a crown is not.
        assert!(within(&door, &trunk) && !within(&trunk, &crown) && !within(&crown, &door));
    }
}

/// What a real model plans for some pictures, drawn as pen and paint would leave it: one page to look at.
/// `BENCH=openrouter BENCH_MODEL=… PICTURES="a cat|a house" LOOK=page.html cargo test pictures_by_a_model -- --ignored`.
/// `HOW` names a file with other instructions to try.
#[cfg(test)]
mod look {
    struct Yes;
    impl super::super::Gate for Yes { fn check(&self) -> Result<()> { Ok(()) } fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) } }
    use super::*;
    #[test]
    #[ignore]
    fn pictures_by_a_model() {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        let how = std::fs::read_to_string(var("HOW")).unwrap_or_else(|_| crate::agent::craft::DRAWING.into());
        let all: Vec<String> = var("PICTURES").split('|').map(str::to_owned).collect();
        let cells: Vec<String> = std::thread::scope(|s| {
            let jobs: Vec<_> = all.iter().map(|what| { let how = &how; s.spawn(move || {
                let begun = std::time::Instant::now();
                let mut m = crate::providers::connect(&std::env::var("BENCH").unwrap(), &std::env::var("BENCH_MODEL").unwrap_or_default(), &crate::agent::SYSTEM, &Yes).unwrap();
                let mut said = String::new();
                let ask = format!("Request: draw {what} here on this page\n\nApp in front: Browser, \"Drawing pad\"\n#1 image \"Drawing area\"\n\n{how}\nThe largest free area of the screenshot now, as x y w h: 38 134 872 472");
                m.turn(&ask, &Yes, &mut |t| { said.push_str(t); true }).unwrap();
                let secs = begun.elapsed().as_secs_f64();
                let (mut pen, mut paint, mut n) = (String::new(), String::new(), 0);
                for line in said.lines().filter_map(|l| l.trim().strip_prefix("sketch ")) {
                    let Some((at, shapes)) = line.split_once('"') else { continue };
                    let b: Vec<f64> = at.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                    if b.len() < 4 { continue; }
                    let Ok((all, _)) = pieces(shapes.trim_end_matches('"'), b[2], b[3]) else { continue };
                    let all: Vec<Piece> = fitted(all).into_iter().map(|p| Piece { lines: p.lines.iter().map(|l| l.iter().map(|q| (b[0] + q.0 / 100. * b[2] - 24., b[1] + q.1 / 100. * b[3] - 120.)).collect()).collect(), ..p }).collect();
                    let solid: Vec<Option<&Vec<Point>>> = all.iter().map(|p| p.colour.and_then(|_| p.outline())).collect();
                    for (i, p) in all.iter().enumerate().filter(|(_, p)| !p.dot) {
                        n += 1;
                        let front: Vec<&[Point]> = (i + 1..all.len()).filter_map(|k| solid[k]).filter(|s| !p.lines.iter().all(|l| within(l, s))).map(|s| s.as_slice()).collect();
                        let list = |l: &[Point]| l.iter().map(|q| format!("{:.1},{:.1}", q.0, q.1)).collect::<Vec<_>>().join(" ");
                        let c = p.colour.map_or("#111".into(), |c| format!("rgb({},{},{})", c[0], c[1], c[2]));
                        for l in &p.lines {
                            for part in visible(l, &front) { pen.push_str(&format!("<polyline points='{}' fill='none' stroke='#111' stroke-width='2'/>", list(&part))); }
                            let shut = p.outline().is_some();
                            paint.push_str(&format!("<polyline points='{}' fill='{}' stroke='{}' stroke-width='2'/>", list(l), if shut { &c } else { "none" }, if shut { "#111" } else { &c }));
                        }
                    }
                }
                println!("PICTURE {what}: {secs:.1} s, {n} shapes\n{said}\n");
                format!("<div><p>{what} {secs:.1}s {n}</p><svg viewBox='0 0 900 500'>{pen}</svg><svg viewBox='0 0 900 500'>{paint}</svg></div>")
            }) }).collect();
            jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| "<div>failed</div>".into())).collect()
        });
        std::fs::write(var("LOOK"), format!("<style>body{{margin:8px;font:12px sans-serif;display:grid;grid-template-columns:repeat(3,1fr);gap:8px}}svg{{width:49%;border:1px solid #ccc}}p{{margin:0}}</style>{}", cells.concat())).unwrap();
    }
}
