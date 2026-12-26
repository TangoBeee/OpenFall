//! A drawing written as shapes, and the strokes a hand makes of it.
use std::f64::consts::{PI, TAU};
pub type Point = (f64, f64);
const LIMIT: usize = 20000;
const BAD: &str = "The drawing has a missing or invalid number.";
const LARGE: &str = "The drawing is too large or too detailed.";
fn add(a: Point, b: Point) -> Point {
    (a.0 + b.0, a.1 + b.1)
}
fn sub(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}
fn mul(a: Point, k: f64) -> Point {
    (a.0 * k, a.1 * k)
}
fn len(a: Point) -> f64 {
    a.0.hypot(a.1)
}
fn mid(a: Point, b: Point) -> Point {
    add(mul(a, 0.5), mul(b, 0.5))
}
fn rotate(p: Point, (s, c): Point) -> Point {
    (p.0 * c - p.1 * s, p.0 * s + p.1 * c)
}
fn valid(p: Point) -> bool {
    p.0.is_finite() && p.1.is_finite()
}
type Res<T> = Result<T, &'static str>;

struct Input<'a>(&'a str);
impl Input<'_> {
    fn more(&mut self) -> bool {
        self.0 = self.0.trim_start();
        !self.0.is_empty()
    }
    fn take(&mut self, chars: &str) -> bool {
        if self
            .0
            .starts_with(|c: char| c.is_ascii() && chars.contains(c))
        {
            self.0 = &self.0[1..];
            true
        } else {
            false
        }
    }
    fn sep(&mut self) {
        self.more();
        if self.take(",") {
            self.more();
        }
    }
    fn digits(&mut self) {
        self.0 = self.0.trim_start_matches(|c: char| c.is_ascii_digit())
    }
    fn num(&mut self) -> Res<f64> {
        self.sep();
        let src = self.0;
        self.take("+-");
        self.digits();
        if self.take(".") {
            self.digits()
        }
        if self.take("eE") {
            self.take("+-");
            self.digits()
        }
        let x = src[..src.len() - self.0.len()]
            .parse::<f64>()
            .map_err(|_| BAD)?;
        if x.abs() > 1e12 || !x.is_finite() {
            return Err(LARGE);
        }
        Ok(x)
    }
    fn point(&mut self, base: Point) -> Res<Point> {
        Ok(add(base, (self.num()?, self.num()?)))
    }
    fn flag(&mut self) -> Res<bool> {
        self.sep();
        if self.take("0") {
            Ok(false)
        } else if self.take("1") {
            Ok(true)
        } else {
            Err("An arc flag must be zero or one.")
        }
    }
}
#[derive(Default)]
struct Pen {
    paths: Vec<Vec<Point>>,
    n: usize,
    p: Point,
}
impl Pen {
    fn start(&mut self, p: Point) -> Res<()> {
        if self.paths.len() >= 400 {
            return Err(LARGE);
        }
        self.paths.push(Vec::new());
        self.line(p)
    }
    fn line(&mut self, p: Point) -> Res<()> {
        if self.n >= LIMIT || !valid(p) {
            return Err(LARGE);
        }
        self.paths
            .last_mut()
            .ok_or("Start the path with M.")?
            .push(p);
        self.p = p;
        self.n += 1;
        Ok(())
    }
    /// Bound the error by the distance of the controls from a straight cubic.
    fn cubic(&mut self, b: Point, c: Point, d: Point, depth: u8) -> Res<()> {
        let a = self.p;
        if len(sub(b, add(a, mul(sub(d, a), 1. / 3.)))) <= 0.02
            && len(sub(c, add(d, mul(sub(a, d), 1. / 3.)))) <= 0.02
        {
            return self.line(d);
        }
        if depth == 0 {
            return Err(LARGE);
        }
        let ab = mid(a, b);
        let bc = mid(b, c);
        let cd = mid(c, d);
        let l = mid(ab, bc);
        let r = mid(bc, cd);
        self.cubic(ab, l, mid(l, r), depth - 1)?;
        self.cubic(r, cd, d, depth - 1)
    }
    /// The larger radius bounds the chord error after stretching a circle.
    fn ellipse(
        &mut self,
        center: Point,
        r: Point,
        rot: Point,
        start: f64,
        sweep: f64,
        end: Point,
    ) -> Res<()> {
        let count = (sweep.abs() * (r.0.max(r.1) / 0.16).sqrt()).ceil().max(1.) as usize;
        if count > LIMIT - self.n {
            return Err(LARGE);
        }
        for i in 1..count {
            let t = start + sweep * i as f64 / count as f64;
            self.line(add(center, rotate((r.0 * t.cos(), r.1 * t.sin()), rot)))?
        }
        self.line(end)
    }
    fn arc(&mut self, r: Point, degrees: f64, large: bool, forward: bool, end: Point) -> Res<()> {
        if end == self.p {
            return Ok(());
        }
        if r.0 == 0. || r.1 == 0. {
            return self.line(end);
        }
        let rot = (degrees % 360.).to_radians().sin_cos();
        let p = rotate(mul(sub(self.p, end), 0.5), (-rot.0, rot.1));
        let v = (p.0 / r.0.abs(), p.1 / r.1.abs());
        let k = len(v);
        if !k.is_finite() || k == 0. {
            return Err(LARGE);
        }
        let r = mul((r.0.abs(), r.1.abs()), k.max(1.));
        let u = mul(v, 1. / k.max(1.));
        let sign = if large == forward { -1. } else { 1. };
        let delta = mul((v.1, -v.0), sign * (1. - k * k).max(0.).sqrt() / k);
        let center = add(
            mid(self.p, end),
            rotate((delta.0 * r.0, delta.1 * r.1), rot),
        );
        let first = sub(u, delta);
        let start = first.1.atan2(first.0);
        let small = 2. * k.min(1.).asin();
        let sweep = if large { TAU - small } else { small } * if forward { 1. } else { -1. };
        self.ellipse(center, r, rot, start, sweep, end)
    }
    fn piece(&mut self, s: &str) -> Res<()> {
        let zero = (0., 0.);
        let (kind, args) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
        let mut input = Input(args);
        if matches!(kind, "line" | "poly" | "rect" | "circle" | "ellipse") {
            let p = input.point(zero)?;
            match kind {
                "line" | "poly" => {
                    self.start(p)?;
                    self.line(input.point(zero)?)?;
                    while kind == "poly" && input.more() {
                        self.line(input.point(zero)?)?
                    }
                }
                "rect" => {
                    let (w, h) = input.point(zero)?;
                    self.start(p)?;
                    for q in [(w, 0.), (w, h), (0., h), zero] {
                        self.line(add(p, q))?
                    }
                }
                _ => {
                    let rx = input.num()?;
                    let ry = if kind == "circle" { rx } else { input.num()? };
                    if rx <= 0. || ry <= 0. {
                        return Err("A radius must be positive.");
                    }
                    let q = add(p, (rx, 0.));
                    self.start(q)?;
                    self.ellipse(p, (rx, ry), (0., 1.), 0., TAU, q)?;
                }
            }
            if input.more() {
                return Err("There are extra values after the shape.");
            }
            return Ok(());
        }
        self.p = zero;
        input = Input(s);
        let mut cmd = ' ';
        let mut origin = None;
        let (mut cubic, mut quad) = (None, None);
        while input.more() {
            let ch = input.0.chars().next().ok_or(BAD)?;
            if ch.is_ascii_alphabetic() {
                cmd = ch;
                input.0 = &input.0[1..]
            }
            let op = cmd.to_ascii_uppercase();
            if origin.is_none() && op != 'M' {
                return Err("Start the path with M.");
            }
            let p = self.p;
            let base = if cmd.is_lowercase() { p } else { zero };
            let cb = cubic.take().unwrap_or(p);
            let qb = quad.take().unwrap_or(p);
            match op {
                'M' => {
                    let q = input.point(base)?;
                    self.start(q)?;
                    origin = Some(q);
                    cmd = if cmd == 'M' { 'L' } else { 'l' }
                }
                'L' => self.line(input.point(base)?)?,
                'H' => self.line((base.0 + input.num()?, p.1))?,
                'V' => self.line((p.0, base.1 + input.num()?))?,
                'C' | 'S' => {
                    let a = if op == 'C' { input.point(base)? } else { cb };
                    let b = input.point(base)?;
                    let d = input.point(base)?;
                    self.cubic(a, b, d, 36)?;
                    cubic = Some(add(d, sub(d, b)))
                }
                'Q' | 'T' => {
                    let b = if op == 'Q' { input.point(base)? } else { qb };
                    let d = input.point(base)?;
                    self.cubic(
                        add(p, mul(sub(b, p), 2. / 3.)),
                        add(d, mul(sub(b, d), 2. / 3.)),
                        d,
                        36,
                    )?;
                    quad = Some(add(d, sub(d, b)))
                }
                'A' => self.arc(
                    input.point(zero)?,
                    input.num()?,
                    input.flag()?,
                    input.flag()?,
                    input.point(base)?,
                )?,
                'Z' => {
                    let q = origin.ok_or(BAD)?;
                    if q != p {
                        self.line(q)?
                    }
                    cmd = ' ';
                }
                _ => return Err("The path contains an unknown or misplaced command."),
            }
        }
        Ok(())
    }
}
pub fn strokes(drawing: &str) -> Result<Vec<Vec<Point>>, String> {
    let mut pen = Pen::default();
    for s in drawing
        .split([';', '\n', '\r'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        pen.piece(s)?
    }
    Ok(pen.paths)
}
/// The straight parts of a line, each by itself, for tools that draw one at a time.
pub fn corners(stroke: &[Point]) -> Vec<Vec<Point>> {
    let mut out: Vec<Vec<Point>> = vec![];
    for p in stroke.windows(2).filter(|p| p[0] != p[1]) {
        match out.last_mut() {
            Some(last) if turn(last[0], last[1], p[1]) < 0.05 => last[1] = p[1],
            _ => out.push(vec![p[0], p[1]]),
        }
    }
    out
}
pub fn turn(a: Point, b: Point, c: Point) -> f64 {
    let u = sub(b, a);
    let v = sub(c, b);
    (u.0 * v.1 - u.1 * v.0).abs().atan2(u.0 * v.0 + u.1 * v.1)
}
/// Restart the spacing at corners to keep the pen from cutting across them.
pub fn even(stroke: &[Point], step: f64) -> Vec<Point> {
    if stroke.len() < 2 || !step.is_finite() || step <= 0. {
        return stroke.to_vec();
    }
    let mut points = stroke.to_vec();
    points.dedup();
    let mut out = vec![points[0]];
    let mut due = step;
    for i in 1..points.len() {
        let a = points[i - 1];
        let b = points[i];
        let d = sub(b, a);
        let length = len(d);
        if !length.is_finite() {
            return points;
        }
        while due < length {
            if out.len() >= LIMIT {
                return points;
            }
            out.push(add(a, mul(d, due / length)));
            due += step;
        }
        due -= length;
        if i + 1 == points.len() || turn(a, b, points[i + 1]) > PI / 6. || due <= step * 1e-10 {
            out.push(b);
            due = step
        }
    }
    out
}
fn edges(p: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}
fn cross(a: Point, b: Point) -> f64 {
    a.0 * b.1 - a.1 * b.0
}
/// Check the whole connector because its midpoint can miss a narrow notch.
fn inside(p: &[Point], a: Point, b: Point) -> bool {
    let d = sub(b, a);
    let m = mid(a, b);
    let mut odd = false;
    let mut boundary = false;
    for (u, v) in edges(p) {
        let edge = sub(v, u);
        let den = cross(d, edge);
        if den != 0. {
            let t = cross(sub(u, a), edge) / den;
            let s = cross(sub(u, a), d) / den;
            if t > 1e-9 && t < 1. - 1e-9 && (0.0..=1.).contains(&s) {
                return false;
            }
        }
        if (u.1 > m.1) != (v.1 > m.1) {
            let x = u.0 + (m.1 - u.1) / edge.1 * edge.0;
            if (x - m.0).abs() < 1e-9 {
                boundary = true;
            }
            if x > m.0 {
                odd = !odd
            }
        }
    }
    odd || boundary
}
/// Rotate into horizontal scan lines. The angle is in degrees.
pub fn hatch(outline: &[Point], gap: f64, angle: f64) -> Vec<Vec<Point>> {
    if outline.len() < 3 || gap <= 0. || !gap.is_finite() || !angle.is_finite() {
        return vec![];
    }
    let (s, c) = (angle % 360.).to_radians().sin_cos();
    let p: Vec<_> = outline.iter().map(|&q| rotate(q, (-s, c))).collect();
    if p.iter().any(|&v| !valid(v)) {
        return vec![];
    }
    let lo = p.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
    let hi = p.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
    let rows = ((hi - lo) / gap).ceil() as usize;
    if rows == 0 || rows > LIMIT / 2 {
        return vec![];
    }
    let mut out: Vec<Vec<Point>> = vec![];
    let mut xs = vec![];
    let mut count = 0;
    for row in 0..rows {
        let y = lo + ((hi - lo) - (rows - 1) as f64 * gap) / 2. + row as f64 * gap;
        xs.clear();
        for (a, b) in edges(&p) {
            if (a.1 > y) != (b.1 > y) {
                xs.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0))
            }
        }
        xs.sort_by(f64::total_cmp);
        if row % 2 == 1 {
            xs.reverse()
        }
        for pair in xs.chunks_exact(2) {
            let a = (pair[0], y);
            let b = (pair[1], y);
            if a == b || !valid(a) || !valid(b) {
                continue;
            }
            count += 2;
            if count > LIMIT {
                return vec![];
            }
            if let Some(path) = out.last_mut() {
                if path.last().is_some_and(|&last| inside(&p, last, a)) {
                    path.extend([a, b]);
                    continue;
                }
            }
            out.push(vec![a, b])
        }
    }
    for q in out.iter_mut().flatten() {
        *q = rotate(*q, (s, c))
    }
    out
}
pub fn order(mut strokes: Vec<Vec<Point>>) -> Vec<Vec<Point>> {
    strokes.retain(|s| !s.is_empty());
    let mut i = 0;
    while i < strokes.len() {
        let mut j = i + 1;
        while j < strokes.len() {
            let a = &strokes[i];
            let b = &strokes[j];
            let front = a.first() == b.first() || a.first() == b.last();
            if !front && a.last() != b.first() && a.last() != b.last() {
                j += 1;
                continue;
            }
            let mut b = strokes.remove(j);
            let a = &mut strokes[i];
            if front {
                if a.first() != b.last() {
                    b.reverse()
                }
                b.pop();
                b.append(a);
                *a = b;
            } else {
                if a.last() != b.first() {
                    b.reverse()
                }
                a.extend(b.into_iter().skip(1))
            }
            j = i + 1
        }
        i += 1
    }
    strokes
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        let p = strokes(
            "m10-5.5.5 3h4v2z; M0 0c0 10 10 10 10 0s10-10 10 0q5 10 10 0t10 0A5 5 0 0150 0",
        )
        .unwrap();
        assert_eq!(p[0][1], (10.5, -2.5));
        assert_eq!(p[0].first(), p[0].last());
        assert_eq!(p[1].last(), Some(&(50., 0.)));
        assert!(p[1].len() > 20);
        let shapes =
            strokes("line 0 1 2 3;rect 0 0 4 5\ncircle 0 0 10;ellipse 0 0 10 2;poly 1,2 3,4")
                .unwrap();
        assert_eq!(shapes.len(), 5);
        for q in shapes[2].windows(2) {
            assert!((len(mid(q[0], q[1])) - 10.).abs() <= 0.15)
        }
        for bad in [
            "M1",
            "M0 0A1 1 0 21 0 0",
            "L1 2",
            "M0 0X",
            "circle 0 0 1e99",
            "M1λ",
            "M1 2Z0",
        ] {
            assert!(strokes(bad).is_err())
        }
        assert!(strokes(&"M0 0;".repeat(401)).is_err());
        assert!(strokes(&format!("M0 0{}", " 1 2".repeat(20000))).is_err());
    }
    #[test]
    fn arc_and_limits() {
        let a = strokes("M0 0a10 10 0 0110 10").unwrap();
        for pair in a[0].windows(2) {
            let radius = len(sub(mid(pair[0], pair[1]), (0., 10.)));
            assert!((radius - 10.).abs() <= 0.15);
        }
        assert!(strokes("M0 0C1e12 1e12 0 0 0 1e12").is_err());
        assert_eq!(even(&a[0], f64::MIN_POSITIVE), a[0]);
        assert!(order(vec![vec![]]).is_empty());
    }
    #[test]
    fn pen() {
        let a = vec![(0., 0.), (3., 0.), (3., 4.)];
        let b = even(&a, 2.);
        assert_eq!(b, [(0., 0.), (2., 0.), (3., 0.), (3., 2.), (3., 4.)]);
        assert_eq!(order(vec![a[..2].to_vec(), vec![a[2], a[1]]]), vec![a]);
    }
    #[test]
    fn fill() {
        let rect = strokes("rect 0 0 10 10").unwrap();
        let h = hatch(&rect[0], 2., 0.);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].len(), 10);
        let u = strokes("M0 0H10V10H7V2H3V10H0Z").unwrap();
        assert!(hatch(&u[0], 2., 0.).len() > 1);
        assert!(hatch(&u[0], f64::MIN_POSITIVE, 90.).is_empty());
    }
}
