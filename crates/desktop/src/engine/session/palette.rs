//! The colours an app offers. Drawing apps seldom give them names: they are rows of small plain
//! boxes, and only the picture tells where yellow is. Where controls are called like a colour, that
//! is taken instead.
use super::*;
use crate::{capture::shot::Rgb, engine::live::eyes};

type Paint = [u8; 3];

/// A place to choose a colour: where to press, and what it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Swatch { pub at: Point, pub colour: Paint }

/// How long the sides of such a box are, in points.
const SIDE: std::ops::RangeInclusive<usize> = 8..=44;

/// What a person means by a word for a colour. On the web some of them stand for another one: its
/// "green" is dark, and its "brown" is a red.
pub(super) fn known(w: &str) -> Option<Paint> {
    let hex = |v: u32| { let [_, r, g, b] = v.to_be_bytes(); [r, g, b] };
    Some(match w {
        "red" => hex(0xe51a1a), "green" => hex(0x1a9c2e), "blue" => hex(0x1f5fe0), "yellow" => hex(0xffe600), "orange" => hex(0xff8c1a),
        "brown" => hex(0x8b4a12), "purple" => hex(0x7e1e9c), "pink" => hex(0xff81c0), "skin" | "peach" | "skin tone" => hex(0xffcba4),
        "sky" | "sky blue" | "light blue" => hex(0x87ceeb), "cream" => hex(0xfff5d6), "tan" => hex(0xd2b48c), "dark brown" => hex(0x5c2e0a), "light brown" => hex(0xb5793c),
        "forest green" => hex(0x228b22), "crimson" => hex(0xdc143c), "salmon" => hex(0xfa8072), "lavender" => hex(0xb57edc), "khaki" => hex(0xf0e68c),
        "terracotta" | "terra cotta" => hex(0xe2725b), "brick" | "brick red" => hex(0xb5412f), "rust" => hex(0xb7410e), "scarlet" | "cherry" => hex(0xd2042d), "burgundy" | "wine" => hex(0x800020),
        "mustard" | "amber" => hex(0xe1ad01), "golden" => hex(0xffd700), "blonde" => hex(0xf0d98c), "apricot" => hex(0xfbceb1), "caramel" => hex(0xc68e4e), "wood" | "wooden" | "chestnut" => hex(0x9a5b2b),
        "stone" => hex(0xa9a39a), "slate" => hex(0x708090), "emerald" => hex(0x50c878), "leaf" | "leaf green" => hex(0x4a9d2f), "lilac" | "mauve" => hex(0xc8a2c8), "rose" => hex(0xff5c8a), "off white" | "offwhite" => hex(0xfaf9f6), "deep pink" => hex(0xff1493),
        "mint" => hex(0x98ff98), "ivory" => hex(0xfffff0), "charcoal" => hex(0x36454f), "grass" | "grass green" => hex(0x4caf30), "sand" => hex(0xe6cf9c),
        w if w.len() > 3 && !w.bytes().all(|b| b.is_ascii_hexdigit()) || matches!(w, "red" | "tan") => return eyes::colour(w),
        _ => return None,
    })
}
/// The names that web pages have for colours, in one word each. Models like to write them. Missing are
/// only a few that are as good as white, as "lightyellow".
const WEB: &str = "aliceblue f0f8ff antiquewhite faebd7 aquamarine 7fffd4 azure f0ffff bisque ffe4c4 blanchedalmond ffebcd blueviolet 8a2be2 burlywood deb887 \
    cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e cornflowerblue 6495ed cornsilk fff8dc darkcyan 008b8b darkgoldenrod b8860b darkkhaki bdb76b darkmagenta 8b008b \
    darkolivegreen 556b2f darkorange ff8c00 darkorchid 9932cc darksalmon e9967a darkseagreen 8fbc8f darkslateblue 483d8b darkslategray 2f4f4f darkslategrey 2f4f4f \
    darkturquoise 00ced1 darkviolet 9400d3 deepskyblue 00bfff dimgray 696969 dimgrey 696969 dodgerblue 1e90ff firebrick b22222 floralwhite fffaf0 gainsboro dcdcdc \
    ghostwhite f8f8ff goldenrod daa520 greenyellow adff2f honeydew f0fff0 hotpink ff69b4 indianred cd5c5c lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd \
    lightcoral f08080 lightpink ffb6c1 lightsalmon ffa07a lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 lightsteelblue b0c4de \
    limegreen 32cd32 linen faf0e6 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 mediumpurple 9370db mediumseagreen 3cb371 mediumslateblue 7b68ee \
    mediumspringgreen 00fa9a mediumturquoise 48d1cc mediumvioletred c71585 midnightblue 191970 mintcream f5fffa mistyrose ffe4e1 moccasin ffe4b5 navajowhite ffdead \
    oldlace fdf5e6 olivedrab 6b8e23 orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 paleturquoise afeeee palevioletred db7093 papayawhip ffefd5 \
    peachpuff ffdab9 peru cd853f plum dda0dd powderblue b0e0e6 rebeccapurple 663399 rosybrown bc8f8f royalblue 4169e1 saddlebrown 8b4513 sandybrown f4a460 seagreen 2e8b57 \
    seashell fff5ee sienna a0522d skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 snow fffafa springgreen 00ff7f steelblue 4682b4 thistle d8bfd8 \
    tomato ff6347 wheat f5deb3 whitesmoke f5f5f5 yellowgreen 9acd32 forestgreen 228b22";
fn web(name: &str) -> Option<Paint> {
    let mut all = WEB.split_ascii_whitespace();
    while let (Some(n), Some(c)) = (all.next(), all.next()) { if n == name { return eyes::colour(c); } }
    None
}
/// The colour that these words stand for, as people write them and as web pages do: "light blue",
/// "lightblue", "saddlebrown", "navy blue", "#c08040".
pub(super) fn meant(words: &str) -> Option<Paint> {
    const HOW: [&str; 9] = ["light", "pale", "soft", "dark", "deep", "bright", "vivid", "warm", "medium"];
    const HUES: [&str; 11] = ["red", "orange", "yellow", "green", "blue", "purple", "violet", "pink", "brown", "gray", "grey"];
    let words = words.trim().to_lowercase().replace(['-', '_'], " ");
    if let Some(h) = words.strip_prefix('#') { return h.bytes().all(|b| b.is_ascii_hexdigit()).then(|| eyes::colour(&words)).flatten(); }
    // Without its # a number would be read as a colour, and so would "bed".
    if words.is_empty() || !words.chars().all(|c| c.is_alphabetic() || c == ' ') { return None; }
    let one = !words.contains(' ');
    let (how, of) = words.split_once(' ').or_else(|| HOW.iter().find_map(|h| words.strip_prefix(h).filter(|r| r.len() > 2).map(|r| (*h, r)))).unwrap_or_default();
    known(&words).or_else(|| if one { known(&format!("{how} {of}")).or_else(|| web(&words)) } else { None })
        .or_else(|| {
            if !HOW.contains(&how) { return None; }
            let base = meant(of)?;
            Some(match how {
                "dark" | "deep" => base.map(|v| (v as f64 * 0.55) as u8),
                "light" | "pale" | "soft" => base.map(|v| (v as f64 + (255. - v as f64) * 0.5) as u8),
                _ => base,
            })
        })
        .or_else(|| web(&words.replace(' ', "")))
        // "Navy blue": the first word says which blue it is. "Yellow red" are two colours.
        .or_else(|| (HUES.contains(&of) && !HUES.contains(&how) && !matches!(how, "black" | "white")).then(|| known(how).or_else(|| web(how))).flatten())
}
/// Do these two look alike?
pub(super) fn near(a: Paint, b: Paint) -> bool { apart(a, b) < 30. }
/// Does this text name a colour that looks like this one?
pub(super) fn says(text: &str, colour: Paint) -> bool {
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric() && c != '#').filter(|w| !w.is_empty()).collect();
    (0..words.len()).any(|i| (1..=2).any(|n| words.get(i..i + n).and_then(|w| meant(&w.join(" "))).is_some_and(|c| near(c, colour))))
}

/// The colour that a control is called after: "Red", "Colour: #ff0000", "Blue pen", "rgb(255, 0, 0)".
pub(super) fn named(name: &str) -> Option<Paint> {
    let l = name.trim().to_lowercase();
    if l.is_empty() || l.chars().count() > 40 { return None; }
    if let Some(inner) = l.split_once("rgb").and_then(|(_, r)| r.split_once('(')).and_then(|(_, r)| r.split_once(')')) {
        let v: Vec<u8> = inner.0.split(',').take(3).filter_map(|n| n.trim().parse().ok()).collect();
        return v.try_into().ok();
    }
    let words: Vec<&str> = l.split(|c: char| !c.is_alphanumeric() && c != '#').filter(|w| !w.is_empty())
        .filter(|w| !matches!(*w, "color" | "colour" | "swatch" | "set" | "select" | "choose" | "pick" | "use" | "stroke" | "pen" | "marker" | "crayon" | "ink" | "foreground" | "to")).collect();
    meant(&words.join(" "))
}

/// How different two colours look, in CIE Lab: which hue it is counts most and how light it is least,
/// and a paler one is worse than a stronger one. A grey can never pass for a colour.
fn apart(want: Paint, have: Paint) -> f64 {
    let lab = |c: Paint| {
        let [r, g, b] = c.map(|v| { let v = v as f64 / 255.; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } });
        let f = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16. / 116. };
        let (x, y, z) = (f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047), f(0.2126 * r + 0.7152 * g + 0.0722 * b), f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883));
        (116. * y - 16., 500. * (x - y), 200. * (y - z))
    };
    let (p, q) = (lab(want), lab(have));
    let (strong, is) = (p.1.hypot(p.2), q.1.hypot(q.2));
    let grey = if strong > 12. && is < strong * 0.35 { 25. } else { 0. };
    let hue = ((p.1 - q.1).powi(2) + (p.2 - q.2).powi(2) - (is - strong).powi(2)).max(0.);
    // Someone who says dark or light means that too.
    let light = if (40. ..80.).contains(&p.0) { 0.5 } else { 1. };
    ((p.0 - q.0).powi(2) * light + ((is - strong) * if is < strong { 1. } else { 0.5 }).powi(2) + hue).sqrt() + grey
}

/// Where a colour is on the wheel of them, in degrees. A grey is nowhere.
/// The plain word for a colour.
pub(super) fn word(c: Paint) -> &'static str {
    let off = |w: &str| meant(w).map_or(f64::MAX, |have| apart(c, have));
    ["black", "gray", "red", "orange", "yellow", "green", "light blue", "blue", "purple", "pink", "brown"].into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or("black")
}
#[test]
fn a_colour_has_a_plain_word() {
    for (c, w) in [([0, 0, 0], "black"), ([250, 5, 5], "red"), ([20, 20, 24], "black"), ([255, 250, 10], "yellow"), ([0, 120, 10], "green"), ([130, 65, 30], "brown"), ([10, 20, 230], "blue"), ([125, 125, 125], "gray")] { assert_eq!(word(c), w, "{c:?}"); }
}
fn hue(c: Paint) -> Option<f64> {
    let [r, g, b] = c.map(f64::from);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    if hi - lo < 40. || hi - lo < hi * 0.25 { return None; }
    let turn = if hi == r { (g - b) / (hi - lo) } else if hi == g { 2. + (b - r) / (hi - lo) } else { 4. + (r - g) / (hi - lo) };
    Some((turn * 60.).rem_euclid(360.))
}
/// The one that comes closest to a colour, if any of them can pass for it, and otherwise the closest of the same
/// hue: who has no navy takes the darkest blue there is.
pub(super) fn closest(all: &[Swatch], want: Paint) -> Option<Swatch> {
    let best = |of: &dyn Fn(&Swatch) -> bool| all.iter().filter(|s| of(s)).map(|s| (*s, apart(want, s.colour))).min_by(|a, b| a.1.total_cmp(&b.1));
    best(&|_| true).filter(|s| s.1 < 62.).or_else(|| best(&|s| hue(want).zip(hue(s.colour)).is_some_and(|(a, b)| { let off = (a - b).abs(); off.min(360. - off) < 45. }))).map(|s| s.0)
}
/// Another colour for a thing that stands on one which gets the same here, although they were to differ:
/// otherwise the sun is not to be seen in its orange sky.
pub(super) fn tell_apart(all: &[Swatch], own: Paint, behind: Paint) -> Option<Paint> {
    if apart(own, behind) < 8. { return None; }
    let same = closest(all, own)?.colour;
    all.iter().filter(|s| apart(same, s.colour) > 12.).map(|s| (s.colour, apart(own, s.colour))).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|s| s.1 < 62.).map(|s| s.0)
}

/// A part of the picture with one colour all over, in points.
#[derive(Clone, Copy, Debug)]
struct Plain { x: usize, y: usize, w: usize, h: usize, area: usize, colour: Paint }
impl Plain {
    /// As large as this one, and next to it in the same row or column, or the next but one: that
    /// between them may have a mark.
    fn beside(&self, o: &Self) -> bool {
        let near = |a: usize, b: usize| a.abs_diff(b) <= 2;
        let next = |a: usize, b: usize, size: usize| (size..=size * 3 + 14).contains(&a.abs_diff(b));
        near(self.w, o.w) && near(self.h, o.h)
            && (near(self.y, o.y) && next(self.x, o.x, self.w.min(o.w)) || near(self.x, o.x) && next(self.y, o.y, self.h.min(o.h)))
    }
}

/// All small plain boxes and dots of a picture, `step` pixels of it being one point.
fn plains(img: &Rgb, step: usize) -> Vec<Plain> {
    let (w, h) = (img.w / step, img.h / step);
    let at = |x: usize, y: usize| eyes::pixel(img, x * step + step / 2, y * step + step / 2);
    // A picture that came over a wire is never quite even.
    let same = |a: Paint, b: Paint| (0..3).all(|c| a[c].abs_diff(b[c]) <= 10);
    let mut out = vec![];
    // Those that the row above belongs to, from left to right, and from where to where it goes there.
    let mut open: Vec<Option<(Plain, usize, usize)>> = vec![];
    for y in 0..=h {
        let (mut next, mut first, mut x) = (Vec::with_capacity(open.len()), 0, 0);
        while y < h && x < w {
            let (from, c) = (x, at(x, y));
            while x < w && same(at(x, y), c) { x += 1; }
            // Round ones begin and end with short rows.
            if !(4..=*SIDE.end()).contains(&(x - from)) { continue; }
            while open.get(first).is_some_and(|o| o.is_none_or(|o| o.2 <= from)) {
                if let Some(o) = open[first].take() { out.push(o.0); }
                first += 1;
            }
            let above = open[first..].iter_mut().take_while(|o| o.is_none_or(|o| o.1 < x)).find(|o| o.is_some_and(|o| same(o.0.colour, c))).and_then(Option::take);
            let p = match above {
                Some((p, ..)) => { let (left, right) = (p.x.min(from), (p.x + p.w).max(x)); Plain { x: left, w: right - left, h: y + 1 - p.y, area: p.area + x - from, ..p } }
                None => Plain { x: from, y, w: x - from, h: 1, area: x - from, colour: c },
            };
            next.push(Some((p, from, x)));
        }
        out.extend(open.drain(..).flatten().map(|o| o.0));
        open = next;
    }
    out.retain(|p| SIDE.contains(&p.w) && SIDE.contains(&p.h) && p.area * 10 >= p.w * p.h * 7);
    for p in &mut out { p.colour = at(p.x + p.w / 2, p.y + p.h / 2); }
    out
}

/// The colours to choose from in this picture: small plain boxes of one size, side by side in rows,
/// most of them different. `scale`: pixels of the picture for a point. The places are pixels of it.
pub(super) fn swatches(img: &Rgb, scale: f64) -> Vec<Swatch> {
    let step = (scale.round() as usize).max(1);
    let all = plains(img, step);
    let (mut taken, mut out) = (vec![false; all.len()], vec![]);
    for i in 0..all.len() {
        if std::mem::replace(&mut taken[i], true) { continue; }
        let (mut group, mut k) = (vec![all[i]], 0);
        while k < group.len() {
            for j in i + 1..all.len() {
                if !taken[j] && group[k].beside(&all[j]) { taken[j] = true; group.push(all[j]); }
            }
            k += 1;
        }
        let mut kinds: Vec<Paint> = vec![];
        for p in &group { if !kinds.iter().any(|c| (0..3).map(|i| c[i].abs_diff(p.colour[i]) as u32).sum::<u32>() < 40) { kinds.push(p.colour); } }
        let line = group.iter().all(|p| p.y.abs_diff(group[0].y) <= 2) || group.iter().all(|p| p.x.abs_diff(group[0].x) <= 2);
        if kinds.len() < 4 || group.len() < if line { 4 } else { 5 } { continue; }
        let marked = marked(img, step, &group);
        group.extend(marked);
        out.extend(group.iter().map(|p| Swatch { at: ((p.x as f64 + p.w as f64 / 2.) * step as f64, (p.y as f64 + p.h as f64 / 2.) * step as f64), colour: p.colour }));
    }
    out
}

/// The one that is chosen often carries a tick or a ring, so it is no plain box: but there is a gap in
/// the rows where it stands, and most of what is there has its colour.
fn marked(img: &Rgb, step: usize, group: &[Plain]) -> Vec<Plain> {
    // Where its rows and columns are, one that is missing between two others included.
    let line = |v: fn(&Plain) -> usize| {
        let mut all: Vec<usize> = group.iter().map(v).collect();
        all.sort_unstable();
        all.dedup_by(|a, b| a.abs_diff(*b) <= 2);
        let pitch = all.windows(2).map(|p| p[1] - p[0]).min().unwrap_or(0);
        let missing: Vec<usize> = all.windows(2).filter(|p| (p[1] - p[0]).abs_diff(pitch * 2) <= 3).map(|p| (p[0] + p[1]) / 2).collect();
        all.extend(missing);
        all.sort_unstable();
        all
    };
    let (xs, ys, size) = (line(|p| p.x), line(|p| p.y), group[0]);
    if xs.len() * ys.len() > 400 { return vec![]; }
    // What shows between them is no colour of the palette.
    let ground = group.iter().find_map(|p| (p.x > 2).then(|| eyes::pixel(img, (p.x - 2) * step, (p.y + p.h / 2) * step)));
    let near = |a: Paint, b: Paint| (0..3).all(|c| a[c].abs_diff(b[c]) <= 14);
    let there = |x: usize, y: usize| group.iter().any(|p| p.x.abs_diff(x) <= 2 && p.y.abs_diff(y) <= 2);
    let mut out = vec![];
    for (j, &y) in ys.iter().enumerate() { for (i, &x) in xs.iter().enumerate() {
        if there(x, y) || (x + size.w) * step > img.w || (y + size.h) * step > img.h { continue; }
        let area = [x * step, y * step, size.w * step, size.h * step];
        let colour = eyes::backdrop(img, area);
        if eyes::share(img, area, colour, 0.06) < 0.45 || ground.is_some_and(|g| near(g, colour)) || group.iter().any(|p| near(p.colour, colour)) { continue; }
        // At the end of a row a pale one may just as well be a button for more colours.
        let between = i > 0 && i + 1 < xs.len() && there(xs[i - 1], y) && there(xs[i + 1], y) || j > 0 && j + 1 < ys.len() && there(x, ys[j - 1]) && there(x, ys[j + 1]);
        let pale = colour.iter().all(|c| *c > 190) && colour.iter().max().unwrap() - colour.iter().min().unwrap() < 30;
        if between || !pale { out.push(Plain { x, y, colour, ..size }); }
    } }
    out
}

impl Session {
    /// The colours to choose from: controls that are called like one, or else the boxes in this
    /// picture of `place`. What was drawn itself is none of them.
    pub(super) fn paints(&self, img: &Rgb, place: [f64; 4], drawn: &dyn Fn(Point) -> bool) -> Vec<Swatch> {
        let [x, y, w, h] = place;
        let within = |p: &Point| p.0 > x && p.0 < x + w && p.1 > y && p.1 < y + h && !drawn(*p);
        let named: Vec<Swatch> = self.nodes.iter().filter(|n| n.click && n.enabled && !n.toolbar)
            .filter_map(|n| Some(Swatch { at: n.rect.filter(|r| r[2] < 130. && r[3] < 70.).map(|[x, y, w, h]| (x + w / 2., y + h / 2.))?, colour: named(&n.name)? }))
            .filter(|s| within(&s.at)).collect();
        if named.len() > 2 { return named; }
        if img.w == 0 || w < 1. { return vec![]; }
        let (kx, ky) = (img.w as f64 / w, img.h as f64 / h);
        swatches(img, kx).into_iter().map(|s| Swatch { at: (x + s.at.0 / kx, y + s.at.1 / ky), ..s }).filter(|s| within(&s.at)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: usize, h: usize) -> Rgb { Rgb { w, h, px: vec![192; w * h * 3] } }
    fn put(img: &mut Rgb, [x, y, w, h]: [usize; 4], c: Paint) { for j in y..y + h { for i in x..x + w { let k = (j * img.w + i) * 3; img.px[k..k + 3].copy_from_slice(&c); } } }
    /// The colours that paint programs have had since there are any.
    const OLD: [u32; 28] = [0x000000, 0x787878, 0x790300, 0x757a01, 0x007902, 0x007778, 0x0a0078, 0x7b0077, 0x767a38, 0x003637, 0x286ffe, 0x083178, 0x4c00fe, 0x783b00,
        0xffffff, 0xbbbbbb, 0xff0e00, 0xfaff08, 0x00ff0b, 0x00feff, 0x3400fe, 0xff00fe, 0xfbff7a, 0x00ff7b, 0x76feff, 0x8270fe, 0xff0677, 0xff7d36];
    fn rgb(v: u32) -> Paint { let [_, r, g, b] = v.to_be_bytes(); [r, g, b] }
    /// Two rows of boxes with an edge that is lit from below, as in those programs.
    fn old(step: usize) -> Rgb {
        let mut img = page(600 * step, 300 * step);
        put(&mut img, [60 * step, 20 * step, 500 * step, 200 * step], [255; 3]);
        for (i, c) in OLD.iter().enumerate() {
            let (x, y) = (40 + 16 * (i % 14), 250 + 16 * (i / 14));
            put(&mut img, [x * step, y * step, 15 * step, 15 * step], [128; 3]);
            put(&mut img, [(x + 1) * step, (y + 1) * step, 14 * step, 14 * step], [255; 3]);
            put(&mut img, [(x + 1) * step, (y + 1) * step, 13 * step, 13 * step], rgb(*c));
        }
        img
    }

    #[test]
    fn a_colour_is_found_where_no_name_tells_it() {
        for step in [1, 2] {
            let img = old(step);
            let all = swatches(&img, step as f64);
            assert_eq!(all.len(), 28, "{all:?}");
            let place = |want: &str| {
                let s = closest(&all, meant(want).unwrap()).unwrap();
                assert_eq!(eyes::pixel(&img, s.at.0 as usize, s.at.1 as usize), s.colour, "its middle is what is pressed");
                s.colour
            };
            for (want, get) in [("red", 0xff0e00), ("yellow", 0xfaff08), ("green", 0x007902), ("dark green", 0x007902), ("brown", 0x783b00), ("orange", 0xff7d36), ("purple", 0x7b0077),
                ("light blue", 0x76feff), ("sky blue", 0x76feff), ("blue", 0x286ffe), ("grey", 0x787878), ("light gray", 0xbbbbbb), ("black", 0), ("white", 0xffffff), ("pink", 0xff0677), ("dark red", 0x790300), ("#00ff00", 0x00ff0b)] {
                assert_eq!(place(want), rgb(get), "{want} at {step}");
            }
        }
    }
    /// Another set, with many pale ones: a green is still a green.
    #[test]
    fn a_strong_colour_is_not_answered_with_a_pale_one() {
        let all: Vec<Swatch> = [0x000000, 0xcce8b0, 0x70d898, 0x00b088, 0x00d028, 0x005030, 0x801010, 0xff0828, 0xff5058, 0xb04830, 0x583818, 0xffffff, 0xb0e8ff, 0x60c8ff, 0x18b0ff, 0x0088d0, 0x005080, 0xffb8f8, 0xe0e0e0, 0xb8b0b0, 0xe8c028, 0xf0e078]
            .iter().map(|c| Swatch { at: (0., 0.), colour: rgb(*c) }).collect();
        for (want, get) in [("black", 0), ("white", 0xffffff), ("green", 0x00d028), ("dark green", 0x005030), ("light green", 0x70d898), ("red", 0xff0828), ("brown", 0xb04830), ("dark brown", 0x583818), ("yellow", 0xe8c028), ("blue", 0x0088d0), ("light blue", 0xb0e8ff), ("pink", 0xffb8f8), ("grey", 0xb8b0b0), ("orange", 0xe8c028)] {
            assert_eq!(closest(&all, meant(want).unwrap()).unwrap().colour, rgb(get), "{want}");
        }
        // There is no navy, and no colour that is really like it: a blue it is all the same.
        for (want, get) in [("darkblue", 0x005080), ("navy", 0x005080), ("midnightblue", 0x005080)] { assert_eq!(closest(&all, meant(want).unwrap()).map(|s| s.colour), Some(rgb(get)), "{want}"); }
        // The sun in an orange sky: both would be the same yellow here.
        let (sky, sun, middle) = (rgb(0xffb347), rgb(0xf5a623), rgb(0xffd34f));
        assert_eq!(closest(&all, sky).map(|s| s.colour), closest(&all, sun).map(|s| s.colour));
        assert!(tell_apart(&all, middle, sky).is_some_and(|c| c != rgb(0xe8c028)), "{:?}", tell_apart(&all, middle, sky));
        assert!(tell_apart(&all, sky, [255, 180, 70]).is_none(), "the same is to stay the same");
    }
    #[test]
    fn round_ones_and_the_one_with_a_tick_count_too() {
        let mut img = page(500, 120);
        let few = [0x1e1e1e, 0xe03131, 0x2f9e44, 0x1971c2, 0xf08c00, 0x9c36b5];
        for (i, c) in few.iter().enumerate() {
            let (cx, cy) = (60. + 34. * i as f64, 60.);
            for y in 0..120 { for x in 0..500 { if (x as f64 - cx).hypot(y as f64 - cy) < 11. { put(&mut img, [x, y, 1, 1], rgb(*c)); } } }
        }
        // The chosen one: a white tick through its middle.
        for i in 0..14 { put(&mut img, [121 + i, 54 + i, 3, 3], [255; 3]); }
        let all = swatches(&img, 1.);
        assert_eq!(all.len(), 6, "{all:?}");
        assert_eq!(closest(&all, meant("green").unwrap()).unwrap().colour, rgb(0x2f9e44));
        // Nothing here can pass for yellow or white.
        assert!(closest(&all[..2], meant("yellow").unwrap()).is_none(), "{:?}", closest(&all[..2], meant("yellow").unwrap()));
    }
    #[test]
    fn a_page_without_colours_has_none() {
        let mut img = page(800, 600);
        // Icons on buttons, a logo of four squares, a calendar, a bar of tabs.
        for i in 0..12 { put(&mut img, [20 + 40 * i, 20, 30, 30], [255; 3]); put(&mut img, [30 + 40 * i, 24, 3, 20], [0; 3]); }
        for (i, c) in [0xf25022, 0x7fba00, 0x00a4ef, 0xffb900].iter().enumerate() { put(&mut img, [600 + 12 * (i % 2), 20 + 12 * (i / 2), 11, 11], rgb(*c)); }
        for i in 0..35 { put(&mut img, [20 + 34 * (i % 7), 100 + 34 * (i / 7), 32, 32], if i % 7 == 0 { [250, 235, 235] } else { [250; 3] }); }
        for i in 0..6 { put(&mut img, [20 + 120 * i, 400, 110, 30], rgb(OLD[i + 2])); }
        assert_eq!(swatches(&img, 1.), vec![]);
        assert_eq!(swatches(&Rgb::default(), 2.), vec![]);
    }
    #[test]
    fn words_for_colours_are_understood() {
        assert_eq!(meant("#f00"), Some([255, 0, 0]));
        assert!(meant("Dark Green").unwrap()[1] < 110 && meant("light yellow").unwrap()[2] > 100 && meant("dark orange").is_some() && meant("light-pink").is_some());
        for no in ["100", "bed", "face", "add", "", "50", "blurple", "M", "#zz", "fast", "light", "dark", "roof red", "black red", "yellow red", "light bulb"] { assert_eq!(meant(no), None, "{no}"); }
        // As models write them, in one word and with the names that web pages have.
        for (one, two) in [("lightblue", "light blue"), ("darkbrown", "dark brown"), ("lightyellow", "light yellow"), ("skyblue", "sky blue"), ("LightGreen", "light green"), ("saddlebrown", "saddle brown"), ("darkgray", "dark grey"), ("offwhite", "off white"), ("deeppink", "deep pink")] {
            assert!(meant(one).is_some() && meant(one) == meant(two), "{one}: {:?} {:?}", meant(one), meant(two));
        }
        for (name, is) in [("burlywood", [222, 184, 135]), ("saddlebrown", [139, 69, 19]), ("sienna", [160, 82, 45]), ("darkorange", [255, 140, 0]), ("medium sea green", [46, 139, 87]), ("hot pink", [255, 105, 180]), ("navy blue", [0, 0, 128]), ("olive green", [128, 128, 0]), ("orange red", [255, 69, 0])] { assert_eq!(meant(name), Some(is), "{name}"); }
        assert!(WEB.split_ascii_whitespace().count() % 2 == 0 && WEB.split_ascii_whitespace().step_by(2).all(|n| n.len() > 3 && meant(n).is_some()) && WEB.split_ascii_whitespace().skip(1).step_by(2).all(|c| c.len() == 6 && eyes::colour(c).is_some()));
        // In what people say, a tomato and snow are none.
        assert!(["tomato", "snow", "peru", "chocolate", "wheat"].iter().all(|w| known(w).is_none() && meant(w).is_some()));
        let house = "draw a house with a red roof and a light blue door";
        assert!(says(house, meant("red").unwrap()) && says(house, [220, 20, 40]) && says(house, meant("lightblue").unwrap()) && !says(house, meant("gray").unwrap()) && !says(house, meant("sienna").unwrap()) && !says("draw a house", [229, 26, 26]));
        for (name, yes) in [("Red", true), ("Color: #ff0000", true), ("rgb(255, 0, 0)", true), ("Blue pen", true), ("Select dark green", true), ("Orange juice", false), ("Undo", false), ("Pen", false), ("Red Cross donation", false)] {
            assert_eq!(named(name).is_some(), yes, "{name}");
        }
    }
}
