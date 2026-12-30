//! Explaining with a picture. For "what is 2+2" words are enough; how something works, why, how it came
//! about, what differs or how much of each is seen faster than read. The model writes one short line for a
//! picture, and here it is laid out as plain shapes, once for all systems: a bar only has to paint them.
use serde_json::{json, Value};

/// The width every picture is laid out for. A bar scales it to the room that it has.
pub const WIDE: f64 = 380.;
/// More than this is a lecture.
pub const MOST: usize = 3;

const INK: &str = "#fffdf2ff";
const DIM: &str = "#fffdf2a6";
const FAINT: &str = "#fffdf230";
const CARD: &str = "#fffdf214";
const WARM: &str = "#ffb53dff";
const NONE: &str = "";

fn said(text: &str) -> Vec<String> { super::guard::said(super::guard::question(text)) }
const NAMED: &[&str] = &["chart", "charts", "graph", "graphs", "diagram", "diagrams", "timeline", "timelines", "infographic", "flowchart", "visually", "visual"];

/// May a picture help with this question? Only then is the model told that it can make one, so that a plain
/// question stays as short and as fast as it was.
pub fn helps(text: &str) -> bool {
    let w = said(text);
    let at = |i: usize| w.get(i).map_or("", String::as_str);
    let has = |k: &[&str]| w.iter().any(|w| k.contains(&w.as_str()));
    let pair = |a: &str, b: &[&str]| w.windows(2).any(|p| p[0] == a && b.contains(&p[1].as_str()));
    // "How tall", "how many", "how do you say": one fact, or a word.
    let fact = |next: &str| ["old", "tall", "far", "many", "much", "long", "big", "high", "deep", "fast", "often", "heavy", "hot", "cold", "large", "wide", "small", "late", "early", "soon", "come", "are", "about"].contains(&next);
    has(NAMED) || has(&["explain", "why", "difference", "differences", "differ", "compare", "compared", "comparison", "vs", "versus", "history", "evolution", "evolve", "evolved", "stages", "phases", "steps", "process", "cycle", "structure", "trend", "causes", "caused", "works"])
        || w.iter().enumerate().any(|(i, x)| x == "how" && !at(i + 1).is_empty() && !fact(at(i + 1)) && !(at(i + 1) == "do" && at(i + 3) == "say") || x == "how" && i > 0 && at(i + 1).is_empty())
        || pair("over", &["time"]) || w.windows(3).any(|p| p[0] == "over" && p[1] == "the" && p[2] == "years") || pair("pros", &["and"]) || pair("parts", &["of"])
}
/// Did they ask for the picture itself?
fn named(text: &str) -> bool { said(text).iter().any(|w| NAMED.contains(&w.as_str())) }

/// "Show me a chart of the five biggest countries": a picture of what anybody can know. Not one of what is in
/// front, nor one to be made in an app.
pub fn wanted(text: &str) -> bool {
    let w = said(text);
    let Some(at) = w.iter().position(|w| NAMED.contains(&w.as_str())) else { return false };
    let lead = &w[..at];
    let here = ["this", "that", "these", "those", "my", "our", "his", "her", "their", "here", "it", "screen", "page", "sheet", "table", "spreadsheet", "excel", "numbers", "sheets", "slide", "slides", "document", "doc", "file", "folder", "app", "column", "row", "rows", "selected", "canvas", "whiteboard", "paint", "button", "open", "close", "delete", "save", "export", "send", "email", "print"];
    w.len() <= 24 && !w.iter().any(|w| here.contains(&w.as_str()))
        && lead.iter().all(|w| ["show", "me", "draw", "make", "give", "create", "plot", "us", "a", "an", "the", "simple", "small", "little", "quick", "nice", "bar", "line", "pie", "i", "want", "need", "see", "to", "with"].contains(&w.as_str()))
        && w.get(at + 1).is_some_and(|w| ["of", "for", "about", "comparing", "showing", "that", "with", "how", "on"].contains(&w.as_str())) && w.len() > at + 2
}
/// After an answer: "simpler", "explain it with a picture", "can you draw it".
pub fn again(text: &str) -> bool {
    let w = said(text);
    let small = ["it", "that", "this", "me", "a", "an", "the", "with", "in", "as", "to", "please", "again", "more", "bit", "little", "simple", "simply", "way", "words", "once", "for", "child", "kid", "i'm", "five", "5", "can", "you", "like"];
    let key = ["simpler", "explain", "picture", "draw", "show", "easier", "visually", "diagram", "chart", "graph", "timeline"];
    (1..=10).contains(&w.len()) && w.iter().any(|w| key.contains(&w.as_str())) && w.iter().all(|w| key.contains(&w.as_str()) || small.contains(&w.as_str()))
        && (w.iter().any(|w| ["simpler", "easier", "visually", "picture", "diagram", "chart", "graph", "timeline"].contains(&w.as_str())) || w[0] == "explain" || w[0] == "draw" && w.len() < 4)
}

/// What the model is told about it, for a question that a picture may help with.
pub fn offer(text: &str) -> String {
    let need = if named(text) { "They want to see it, so make one." } else { "This is a question to be explained, and seeing explains more than reading: how it works, why, how it came about, what differs. Only for a feeling, an opinion or one plain fact that first line is: picture none." };
    format!("The first line is the picture that explains it, and the last line is done:\npicture KIND \"title\" \"content\"   ({need} One is enough. A second line only when they ask two things, like who found it and how it works. Few words in every part. Then done says the answer itself in one to three short sentences, without telling the picture again.) The kinds, the first that fits:\n   timeline \"The telephone\" \"1876: Bell calls his helper; 1973: first call from a mobile\"   (who and when, 3 to 6)\n   compare \"Two pets\" \"| Cats | Dogs; Walks | none | daily\"   (what differs: first the names, then a row for each point)\n   cycle \"title\" \"… -> … -> …\"   (how it works, when it goes round and round: 3 to 6)\n   steps \"How clouds form\" \"Sun warms the sea -> Water rises -> Clouds form\"   (how it works or why it happens: each leads to the next, 3 to 6)\n   bars \"Sold today\" \"Tea 40 cups; Coffee 25 cups\"   trend \"Rain\" \"Mon 3.1; Tue 4.6; Wed 4.2\"   (only numbers that you found on the web or that stand in the question)\n   sketch \"The pull\" \"circle 25 30 14 blue Earth; circle 78 30 6 grey Moon; arrow 70 30 42 30 pull\"   (only where the place or the direction of two to four things is the answer, on a field 100 wide and 60 high: circle x y radius colour words; box x y width height colour words; arrow x1 y1 x2 y2 words; line x1 y1 x2 y2; text x y words. Nothing over another)")
}

/// One picture as the model wrote it.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture { kind: String, title: String, content: String }

/// Is this line one? Some(None): it was to be one, but nothing can be read in it.
pub fn read(line: &str) -> Option<Option<Picture>> {
    let line = line.trim().trim_start_matches(['-', '*', '`', ' ']);
    // Often it begins with the kind itself.
    let bare = |k: &&&str| line.strip_prefix(**k).is_some_and(|r| r.trim_start().starts_with('"'));
    let rest = line.strip_prefix("picture ").or_else(|| ["timeline ", "steps ", "cycle ", "compare ", "bars ", "trend ", "sketch "].iter().find(bare).map(|_| line))?;
    let (kind, rest) = rest.trim_start().split_once(' ').unwrap_or((rest, ""));
    let quoted: Vec<String> = {
        let mut all = serde_json::Deserializer::from_str(rest).into_iter::<String>();
        let mut got = vec![];
        while let Some(Ok(s)) = all.next() { got.push(s); }
        // Quotes in the words that were not marked as such.
        if got.len() == 2 { got } else {
            let rest = rest.trim().trim_end_matches('`').trim_matches('"');
            // Often the title is left out: the words under the picture say enough.
            rest.split_once("\" \"").map(|(a, b)| vec![a.to_string(), b.to_string()]).unwrap_or_else(|| vec![String::new(), rest.to_string()])
        }
    };
    let clean = |s: &str| s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string();
    let kind = kind.trim_matches('"').to_lowercase();
    let [title, content] = &quoted[..] else { return Some(None) };
    let p = Picture { kind, title: clean(title).chars().take(80).collect(), content: clean(content).chars().take(1200).collect() };
    Some(p.page().is_some().then_some(p))
}

impl Picture {
    /// A curve without the points that do not hold, as long as most of it stays. Of things side by side none may be missing.
    pub fn only(&self, holds: impl Fn(&Self) -> bool) -> Option<Self> {
        if !matches!(self.kind.as_str(), "trend" | "line") { return holds(self).then(|| self.clone()); }
        let all: Vec<&str> = self.content.split(';').filter(|p| !p.trim().is_empty()).collect();
        let left: Vec<&str> = all.iter().copied().filter(|p| holds(&Self { content: p.to_string(), ..self.clone() })).collect();
        (left.len() > 2 && left.len() * 3 >= all.len() * 2).then(|| Self { content: left.join(";"), ..self.clone() })
    }
    /// Two that show the same way are one too many: what goes round and what leads on are alike.
    pub fn like(&self, other: &Self) -> bool {
        let sort = |p: &Self| match p.kind.as_str() { "flow" | "cycle" => "steps", "table" => "compare", "bar" => "bars", "line" => "trend", k => k }.to_string();
        sort(self) == sort(other)
    }
    /// Does it show amounts? Those are looked up, never remembered.
    pub fn counts(&self) -> bool { matches!(self.kind.as_str(), "bars" | "trend") }
    pub fn content(&self) -> &str { &self.content }

    /// Its shapes. None where there is nothing to show.
    fn page(&self) -> Option<Value> {
        let mut p = Page::default();
        let mut y = 0.;
        if !self.title.is_empty() {
            let h = tall(&self.title, 13., WIDE, 2);
            p.text([0., 0., WIDE, h], 13., 0, true, INK, &self.title);
            y = h + 10.;
        }
        let end = match self.kind.as_str() {
            "timeline" => timeline(&mut p, y, &self.content),
            "steps" | "flow" => steps(&mut p, y, &self.content),
            "cycle" => cycle(&mut p, y, &self.content),
            "compare" | "table" => compare(&mut p, y, &self.content),
            "bars" | "bar" => bars(&mut p, y, &self.content),
            "trend" | "line" => trend(&mut p, y, &self.content),
            "sketch" => sketch(&mut p, y, &self.content),
            _ => None,
        }?;
        Some(json!({"h": end.ceil(), "items": p.0, "alt": format!("{}. {}", self.title, self.content).trim_start_matches(". ")}))
    }
}

/// All of them, as the bars get it.
pub fn scene(all: &[Picture]) -> Option<Value> {
    let pages: Vec<Value> = all.iter().take(MOST).filter_map(Picture::page).collect();
    (!pages.is_empty()).then(|| json!({"w": WIDE, "pages": pages}))
}

/// r = [r x y w h radius fill line], l and a = [l x1 y1 x2 y2 width colour] (a line, an arrow),
/// c = [c x y radius fill line], t = [t x y w h size side bold colour words]: side 0 left, 1 middle, 2 right,
/// 3 left and at the top; the words stand in the middle of the height, wrap at the width and get smaller before they are cut.
#[derive(Default)]
struct Page(Vec<Value>);
impl Page {
    fn rect(&mut self, [x, y, w, h]: [f64; 4], r: f64, fill: &str, line: &str) { self.0.push(json!(["r", n(x), n(y), n(w), n(h), r, fill, line])); }
    fn line(&mut self, a: [f64; 2], b: [f64; 2], width: f64, color: &str) { self.0.push(json!(["l", n(a[0]), n(a[1]), n(b[0]), n(b[1]), width, color])); }
    fn arrow(&mut self, a: [f64; 2], b: [f64; 2], width: f64, color: &str) { self.0.push(json!(["a", n(a[0]), n(a[1]), n(b[0]), n(b[1]), width, color])); }
    fn circle(&mut self, [x, y]: [f64; 2], r: f64, fill: &str, line: &str) { self.0.push(json!(["c", n(x), n(y), n(r), fill, line])); }
    fn text(&mut self, [x, y, w, h]: [f64; 4], size: f64, side: u8, bold: bool, color: &str, words: &str) {
        if !words.is_empty() { self.0.push(json!(["t", n(x), n(y), n(w), n(h), size, side, bold, color, words])); }
    }
}
fn n(v: f64) -> f64 { (v * 10.).round() / 10. }

/// How many lines these words need at that size, roughly: whole words go to the next line.
fn lines(text: &str, size: f64, wide: f64) -> usize {
    let room = (wide / (size * 0.51)).max(1.);
    let (mut all, mut used) = (1, 0.);
    for w in text.split_whitespace() {
        // Letters of East Asia are twice as wide.
        let len: f64 = w.chars().map(|c| if c > '\u{2e80}' { 1.8 } else { 1. }).sum();
        if used > 0. && used + 1. + len > room { all += 1; used = 0.; }
        if len > room { all += (len / room) as usize; used = len % room; } else { used += len + if used > 0. { 1. } else { 0. }; }
    }
    all
}
fn tall(text: &str, size: f64, wide: f64, most: usize) -> f64 { lines(text, size, wide).min(most) as f64 * size * 1.3 }
fn split(content: &str, by: &str, most: usize) -> Vec<String> { content.split(by).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).take(most).collect() }

fn timeline(p: &mut Page, top: f64, content: &str) -> Option<f64> {
    let all: Vec<(String, String)> = split(content, ";", 6).into_iter().filter_map(|e| e.split_once(':').map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))).filter(|(a, b)| !a.is_empty() && !b.is_empty()).collect();
    if all.len() < 2 { return None; }
    let when = all.iter().map(|(a, _)| a.chars().count() as f64 * 7.6 + 6.).fold(40., f64::max).min(96.);
    let (dot, x) = (when + 14., when + 30.);
    let (mut y, mut before) = (top, None::<f64>);
    for (date, what) in &all {
        let h = tall(what, 13., WIDE - x, 3).max(tall(date, 12.5, when, 2));
        let mid = y + 8.5;
        if let Some(b) = before { p.line([dot, b + 7.], [dot, mid - 7.], 1.5, FAINT); }
        p.circle([dot, mid], 4., WARM, NONE);
        p.text([0., y, when, tall(date, 12.5, when, 2).max(17.)], 12.5, 2, true, WARM, date);
        p.text([x, y, WIDE - x, h], 13., 3, false, INK, what);
        before = Some(mid);
        y += h + 11.;
    }
    Some(y - 11.)
}

fn chain(content: &str) -> Vec<String> { split(&content.replace('→', "->").replace("=>", "->"), "->", 6) }

fn steps(p: &mut Page, top: f64, content: &str) -> Option<f64> {
    let all = chain(content);
    if all.len() < 2 { return None; }
    // Side by side while the words fit into that.
    let gap = 24.;
    let w = (WIDE - gap * (all.len() - 1) as f64) / all.len() as f64;
    let longest = all.iter().flat_map(|s| s.split_whitespace()).map(|w| w.chars().count()).max().unwrap_or(0) as f64;
    if all.len() < 4 && longest * 7. < w - 14. && all.iter().all(|s| lines(s, 12.5, w - 14.) <= 3) {
        let h = all.iter().map(|s| tall(s, 12.5, w - 14., 3)).fold(0., f64::max) + 22.;
        for (i, s) in all.iter().enumerate() {
            let x = i as f64 * (w + gap);
            p.rect([x, top, w, h], 10., CARD, FAINT);
            p.text([x + 7., top + 6., w - 14., h - 12.], 12.5, 1, false, INK, s);
            if i > 0 { p.arrow([x - gap + 4., top + h / 2.], [x - 4., top + h / 2.], 2., WARM); }
        }
        return Some(top + h);
    }
    let mut y = top;
    for (i, s) in all.iter().enumerate() {
        let h = tall(s, 13., WIDE - 58., 2) + 14.;
        if i > 0 { p.arrow([20., y - 13.], [20., y - 1.5], 2., WARM); }
        p.rect([0., y, WIDE, h], 10., CARD, NONE);
        p.text([8., y, 24., h], 13., 1, true, WARM, &(i + 1).to_string());
        p.text([42., y + 4., WIDE - 54., h - 8.], 13., 0, false, INK, s);
        y += h + 15.;
    }
    Some(y - 15.)
}

fn cycle(p: &mut Page, top: f64, content: &str) -> Option<f64> {
    let mut all = chain(content);
    // Said again at the end, the first is still only one.
    if all.len() > 3 && all[0].to_lowercase() == all[all.len() - 1].to_lowercase() { all.pop(); }
    if all.len() < 3 { return steps(p, top, content); }
    let (w, h) = (112., 42.);
    let (rx, ry) = ((WIDE - w) / 2., if all.len() < 5 { 72. } else { 92. });
    let c = [WIDE / 2., top + ry + h / 2.];
    let on = |t: f64| [c[0] + rx * t.cos(), c[1] + ry * t.sin()];
    let turn = |i: f64| std::f64::consts::TAU * i / all.len() as f64 - std::f64::consts::FRAC_PI_2;
    let mut low = top;
    for (i, s) in all.iter().enumerate() {
        let (a, b) = (on(turn(i as f64)), on(turn(i as f64 + 1.)));
        // From the edge of one box to the edge of the next.
        let (from, to) = (edge(a, [w, h], b, 5.), edge(b, [w, h], a, 5.));
        if (to[0] - from[0]).hypot(to[1] - from[1]) > 8. && (to[0] - from[0]) * (b[0] - a[0]) + (to[1] - from[1]) * (b[1] - a[1]) > 0. { p.arrow(from, to, 2., WARM); }
        p.rect([a[0] - w / 2., a[1] - h / 2., w, h], 10., CARD, FAINT);
        p.text([a[0] - w / 2. + 6., a[1] - h / 2. + 3., w - 12., h - 6.], 12., 1, false, INK, s);
        low = f64::max(low, a[1] + h / 2.);
    }
    Some(low)
}
/// Where a line from the middle of a box towards `to` leaves it.
fn edge(at: [f64; 2], size: [f64; 2], to: [f64; 2], off: f64) -> [f64; 2] {
    let (dx, dy) = (to[0] - at[0], to[1] - at[1]);
    let t = ((size[0] / 2. + off) / dx.abs().max(1e-9)).min((size[1] / 2. + off) / dy.abs().max(1e-9));
    [at[0] + dx * t, at[1] + dy * t]
}

fn compare(p: &mut Page, top: f64, content: &str) -> Option<f64> {
    let cells = |r: &str| r.split('|').map(|c| c.trim().to_string()).collect::<Vec<_>>();
    let mut rows: Vec<Vec<String>> = split(content, ";", 8).iter().map(|r| cells(r)).collect();
    // The first corner is empty, and some leave it out.
    let wide = rows.iter().skip(1).map(Vec::len).max()?;
    if rows[0].len() + 1 == wide { rows[0].insert(0, String::new()); }
    if !(2..=4).contains(&wide) || rows.len() < 2 || rows.iter().any(|r| r.len() != wide) { return None; }
    let name = if wide == 2 { 130. } else { 88. };
    let w = (WIDE - name) / (wide - 1) as f64;
    let mut y = top;
    for (i, r) in rows.iter().enumerate() {
        let size = if i == 0 { 13. } else { 12.5 };
        let h = r.iter().enumerate().map(|(c, s)| tall(s, size, if c == 0 { name } else { w } - 12., 3)).fold(0., f64::max) + 12.;
        if i % 2 == 1 { p.rect([0., y, WIDE, h], 7., CARD, NONE); }
        for (c, s) in r.iter().enumerate() {
            let x = if c == 0 { 0. } else { name + (c - 1) as f64 * w };
            p.text([x + 6., y + 3., if c == 0 { name } else { w } - 12., h - 6.], size, if c == 0 { 0 } else { 1 }, i == 0, if i == 0 { WARM } else if c == 0 { DIM } else { INK }, s);
        }
        y += h;
    }
    Some(y)
}

/// "India 1,450 million" is a name, a number, and how that is written.
fn amount(entry: &str) -> Option<(String, f64, String)> {
    let entry = entry.trim();
    let digit = |s: &str| s.trim_start_matches(|c: char| "$€£₹¥-+~≈".contains(c)).starts_with(|c: char| c.is_ascii_digit());
    // The last word that begins with a digit: "Formula 1 20 races", "2020 3.1".
    let words: Vec<(usize, &str)> = entry.split_whitespace().map(|w| (w.as_ptr() as usize - entry.as_ptr() as usize, w)).collect();
    let &(at, word) = words.iter().rev().find(|(at, w)| *at > 0 && digit(w))?;
    let name = entry[..at].trim().trim_end_matches([':', '=', ',']).trim().to_string();
    let bare: String = word.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect();
    let mut value: f64 = bare.trim_end_matches('.').parse().ok().filter(|v: &f64| v.is_finite())?;
    // One in millions beside one in billions.
    let unit = format!("{} {}", word.trim_start_matches(|c: char| !c.is_alphabetic()), &entry[at + word.len()..]).to_lowercase();
    value *= match unit.split_whitespace().next().unwrap_or_default() { "k" | "thousand" => 1e3, "m" | "mn" | "million" => 1e6, "bn" | "b" | "billion" => 1e9, "tn" | "trillion" => 1e12, "lakh" | "lakhs" => 1e5, "crore" | "crores" | "cr" => 1e7, _ => 1. };
    (!name.is_empty()).then(|| (name, value, entry[at..].trim().to_string()))
}
fn amounts(content: &str, most: usize) -> Option<Vec<(String, f64, String)>> {
    // "1,450" has a comma, so only a semicolon parts them. One that cannot be read would be missing in the picture.
    let all: Vec<_> = split(content, ";", most + 1).iter().map(|e| amount(e)).collect::<Option<_>>()?;
    (2..=most).contains(&all.len()).then_some(all)
}

fn bars(p: &mut Page, top: f64, content: &str) -> Option<f64> {
    let all = amounts(content, 8)?;
    if all.iter().any(|a| a.1 < 0.) { return None; }
    let most = all.iter().map(|a| a.1).fold(0., f64::max);
    if most <= 0. { return None; }
    let name = all.iter().map(|a| a.0.chars().count() as f64 * 7. + 6.).fold(40., f64::max).min(120.);
    let value = all.iter().map(|a| a.2.chars().count() as f64 * 7. + 8.).fold(30., f64::max).min(100.);
    let room = WIDE - name - value - 14.;
    let mut y = top;
    for (what, v, written) in &all {
        let h = tall(what, 12.5, name, 2).max(22.);
        let long = (room * v / most).max(2.);
        p.text([0., y, name, h], 12.5, 0, false, INK, what);
        p.rect([name + 8., y + h / 2. - 8., long, 16.], 4., if *v == most { WARM } else { "#ffb53d99" }, NONE);
        p.text([name + 8. + long + 6., y, value, h], 12., 0, false, DIM, written);
        y += h + 6.;
    }
    Some(y - 6.)
}

fn trend(p: &mut Page, top: f64, content: &str) -> Option<f64> {
    let all = amounts(content, 30)?;
    if all.len() < 3 { return bars(p, top, content); }
    let (low, high) = all.iter().fold((f64::MAX, f64::MIN), |(l, h), a| (l.min(a.1), h.max(a.1)));
    // From zero where that leaves the curve enough room: a small change must not look like a big one.
    let base = if low >= 0. && low < high * 0.7 { 0. } else { low - (high - low) * 0.25 };
    let span = (high - base).max(1e-9);
    let (left, right, tall, y0) = (6., WIDE - 6., 112., top + 20.);
    let at = |i: usize| [left + (right - left) * i as f64 / (all.len() - 1) as f64, y0 + tall * (1. - (all[i].1 - base) / span)];
    p.line([0., y0 + tall], [WIDE, y0 + tall], 1., FAINT);
    for i in 1..all.len() { p.line(at(i - 1), at(i), 2.5, WARM); }
    // The first, the last, the highest and the lowest are told, and of a few all that have room; the rest is seen.
    let find = |v: f64| all.iter().position(|a| a.1 == v).unwrap_or(0);
    let mut told: Vec<usize> = vec![];
    for i in [0, all.len() - 1, find(high), find(low)].into_iter().chain(if all.len() < 9 { 0..all.len() } else { 0..0 }) {
        let wide = |i: usize| all[i].2.chars().count().max(all[i].0.chars().count()) as f64 * 7.2 + 6.;
        if told.iter().any(|t| (at(*t)[0] - at(i)[0]).abs() < (wide(*t) + wide(i)) / 2.) { continue; }
        told.push(i);
        let c = at(i);
        p.circle(c, 4., WARM, NONE);
        let side = if c[0] < 40. { 0 } else if c[0] > WIDE - 40. { 2 } else { 1 };
        let x = (c[0] - 42.).clamp(0., WIDE - 84.);
        // In a valley the curve stands above the point, so its number goes below.
        let deep = i > 0 && i + 1 < all.len() && all[i].1 < all[i - 1].1.min(all[i + 1].1) && c[1] + 21. < y0 + tall;
        p.text([x, if deep { c[1] + 6. } else { (c[1] - 21.).max(top) }, 84., 16.], 12., side, true, INK, &all[i].2);
        p.text([x, y0 + tall + 4., 84., 16.], 11.5, side, false, DIM, &all[i].0);
    }
    Some(y0 + tall + 21.)
}

/// The colours a sketch may name: what is filled, softly, and its line.
fn color(name: &str) -> Option<(String, String)> {
    let c = match name {
        "blue" => "4da3ff", "green" => "5fd08a", "red" => "ff6b6b", "orange" => "ffb53d", "yellow" => "ffe066", "purple" => "b79bff", "pink" => "ff9ecb",
        "grey" | "gray" | "silver" => "b8b6ac", "white" => "fffdf2", "brown" => "c89a6b", "black" => "6a6963", "cyan" | "teal" => "5ad1d1", _ => return None };
    Some((format!("#{c}40"), format!("#{c}ff")))
}

fn sketch(p: &mut Page, start: f64, content: &str) -> Option<f64> {
    let (k, top) = (WIDE / 100., 0.);
    let (mut under, mut over, mut shapes) = (Page::default(), Page::default(), 0);
    let (mut boxes, mut spots) = (Vec::<([f64; 4], String)>::new(), Vec::<[f64; 2]>::new());
    let mut low = 0f64;
    for part in split(content, ";", 16) {
        let words: Vec<&str> = part.split_whitespace().collect();
        let (kind, rest) = words.split_first()?;
        let mut num = vec![];
        for w in rest { match w.trim_end_matches(',').parse::<f64>() { Ok(v) if v.is_finite() && num.len() < 4 => num.push(v), _ => break } }
        let mut tail = &rest[num.len()..];
        let paint = tail.first().and_then(|w| color(&w.to_lowercase()));
        if paint.is_some() { tail = &tail[1..]; }
        let (fill, line) = paint.unwrap_or((CARD.into(), DIM.into()));
        let label = tail.join(" ").trim_matches(|c: char| c == '"' || c == '\'').chars().take(60).collect::<String>();
        let on = |x: f64, y: f64| (0. ..=100.).contains(&x) && (0. ..=60.).contains(&y);
        let pt = |x: f64, y: f64| [x * k, top + y * k];
        match (*kind, &num[..]) {
            ("circle", &[x, y, r]) | ("circle", &[x, y, r, _]) if on(x, y) && (0.5..=30.).contains(&r) => {
                // All of it stays on the field.
                let (x, y) = (x.clamp(r.min(50.), 100. - r.min(50.)), y.clamp(r, 60. - r));
                under.circle(pt(x, y), r * k, &fill, &line);
                let c = pt(x, y);
                spots.push(c);
                // In it where the words fit, or else below it.
                let inside = r * k * 1.7;
                if label.split_whitespace().all(|w| w.chars().count() as f64 * 6.9 < inside) && lines(&label, 12., inside) as f64 * 15.6 < inside {
                    over.text([c[0] - inside / 2., c[1] - inside / 2., inside, inside], 12., 1, true, INK, &label);
                    low = low.max(y + r);
                } else {
                    let w = 100.;
                    let h = tall(&label, 12., w, 2);
                    over.text([(c[0] - w / 2.).clamp(0., WIDE - w), c[1] + r * k + 3., w, h], 12., 1, false, INK, &label);
                    low = low.max(y + r + if label.is_empty() { 0. } else { (h + 3.) / k });
                }
                shapes += 1;
            }
            ("box", &[x, y, w, h]) if on(x, y) && w >= 1. && h >= 1. => {
                let (w, h) = (w.min(100. - x), h.min(60. - y));
                let q = pt(x, y);
                under.rect([q[0], q[1], w * k, h * k], 6., &fill, &line);
                spots.push([q[0] + w * k / 2., q[1] + h * k / 2.]);
                boxes.push(([q[0] + 3., q[1] + 3., w * k - 6., h * k - 6.], label));
                low = low.max(y + h);
                shapes += 1;
            }
            ("arrow" | "line", &[a, b, c, d]) if on(a, b) && on(c, d) && (a - c).hypot(b - d) > 1. => {
                let line = if paint_named(tail, rest) { line } else { WARM.into() };
                if *kind == "arrow" { over.arrow(pt(a, b), pt(c, d), 2.5, &line) } else { over.line(pt(a, b), pt(c, d), 2., &line) }
                let m = pt((a + c) / 2., (b + d) / 2.);
                spots.push(m);
                // Beside a steep one, above a flat one.
                if (a - c).abs() < (b - d).abs() { over.text([(m[0] + 8.).min(WIDE - 96.), m[1] - 16., 96., 32.], 12., 0, false, INK, &label); }
                else { over.text([(m[0] - 60.).clamp(0., WIDE - 120.), m[1] - 22., 120., 16.], 12., 1, false, INK, &label); }
                low = low.max(b).max(d);
                shapes += 1;
            }
            ("text", &[x, y]) if on(x, y) => {
                let q = pt(x, y);
                spots.push(q);
                let h = tall(&label, 12., 130., 2);
                over.text([(q[0] - 65.).clamp(0., WIDE - 130.), q[1] - h / 2., 130., h], 12., 1, false, INK, &label);
                low = low.max(y + h / 2. / k);
            }
            // One that cannot be read may be what the others are about.
            _ => return None,
        }
    }
    for ([x, y, w, h], label) in boxes {
        // Its own middle is one of them. Something else in it: its name goes to the top.
        let full = spots.iter().filter(|s| (x..=x + w).contains(&s[0]) && (y..=y + h).contains(&s[1])).count() > 1;
        over.text([x, y, w, if full { tall(&label, 12., w, 2).min(h) } else { h }], 12., 1, full, INK, &label);
    }
    let v = |i: &Value, at: usize| i[at].as_f64().unwrap_or(0.);
    // Where each thing is seen, words by about how wide they are.
    let seen = |i: &Value| match i[0].as_str() {
        Some("c") => [v(i, 1) - v(i, 3), v(i, 2) - v(i, 3), v(i, 1) + v(i, 3), v(i, 2) + v(i, 3)],
        Some("l" | "a") => [v(i, 1).min(v(i, 3)), v(i, 2).min(v(i, 4)), v(i, 1).max(v(i, 3)), v(i, 2).max(v(i, 4))],
        Some("t") => {
            let words = i[9].as_str().unwrap_or_default();
            let (w, h) = ((words.chars().count() as f64 * 6.3).min(v(i, 3)), tall(words, v(i, 5), v(i, 3), 9).min(v(i, 4)));
            let (x, y) = (v(i, 1) + if i[6] == 1 { (v(i, 3) - w) / 2. } else { 0. }, v(i, 2) + (v(i, 4) - h) / 2.);
            [x, y, x + w, y + h]
        }
        _ => [v(i, 1), v(i, 2), v(i, 1) + v(i, 3), v(i, 2) + v(i, 4)],
    };
    // Words on words, or an arrow through them: no picture is better than that one.
    let hit = |a: [f64; 4], b: [f64; 4]| a[2].min(b[2]) - a[0].max(b[0]) > 4. && a[3].min(b[3]) - a[1].max(b[1]) > 4.;
    let words: Vec<_> = over.0.iter().filter(|i| i[0] == "t").map(seen).collect();
    if words.iter().enumerate().any(|(n, a)| words[..n].iter().any(|b| hit(*a, *b))) { return None; }
    let through = |a: &Value, w: [f64; 4]| (1..20).any(|s| { let t = s as f64 / 20.; let (x, y) = (v(a, 1) + (v(a, 3) - v(a, 1)) * t, v(a, 2) + (v(a, 4) - v(a, 2)) * t); x > w[0] + 3. && x < w[2] - 3. && y > w[1] + 3. && y < w[3] - 3. });
    if over.0.iter().filter(|i| i[0] == "a" || i[0] == "l").any(|a| words.iter().any(|w| through(a, *w))) { return None; }
    under.0.append(&mut over.0);
    // It stands in the middle, and what stays free above it is left out.
    let all = under.0.iter().map(seen).fold([f64::MAX, f64::MAX, 0., 0.], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
    let (to, by) = ((WIDE - all[2] - all[0]) / 2., start + 2. - all[1]);
    for mut i in under.0 {
        i[1] = json!(n(v(&i, 1) + to));
        i[2] = json!(n(v(&i, 2) + by));
        if matches!(i[0].as_str(), Some("l" | "a")) { i[3] = json!(n(v(&i, 3) + to)); i[4] = json!(n(v(&i, 4) + by)); }
        p.0.push(i);
    }
    (shapes > 1).then_some(low * k + by + 3.)
}
fn paint_named(tail: &[&str], rest: &[&str]) -> bool { rest.iter().rev().nth(tail.len()).is_some_and(|w| color(&w.to_lowercase()).is_some()) }

/// Is something in front of them to be explained: "explain this page", "how do I export here"? Then the parts
/// are marked on the screen while they are told.
pub fn on_screen(request: &str) -> bool {
    let w = said(request);
    let has = |k: &[&str]| w.iter().any(|w| k.contains(&w.as_str()));
    let starts = |k: &[&str]| w.iter().map(String::as_str).take(k.len()).eq(k.iter().copied());
    let here = has(&["this", "these", "here", "that", "it", "screen", "page", "window", "app", "tab"]);
    // To be written somewhere, or put into words for someone else.
    if has(&["write", "type", "reply", "send", "email", "mail", "translate", "summarize", "summarise", "summary", "and"]) && !has(&["annotate"]) && !starts(&["what", "and"]) { return false; }
    here && (w.first().is_some_and(|w| w == "explain" || w == "teach" || w == "annotate") || starts(&["walk", "me", "through"]) || starts(&["show", "me", "how"]) || starts(&["show", "me", "around"])
        || starts(&["how", "does", "this"]) || starts(&["how", "do", "i"]) || starts(&["how", "can", "i"]) || starts(&["how", "to"])
        || w.windows(2).any(|p| p[0] == "am" && p[1] == "i") && has(&["looking"]))
}
/// What the model is told then.
pub const SHOWING: &str = "\n\n(They want to understand it, so show it on the screen while you tell it. For each part that matters, two to five, in the order in which one looks at them, write one line: draw box #id \"three to six words that say what it is for\", or draw arrow #id \"…\" for one button to press. Then done, with the answer in one to three short sentences. Press, type and open nothing: they asked how, they did not ask you to do it. Marks need elements of the list; if none fits what they mean, only answer.)";

#[cfg(test)]
mod tests {
    use super::*;
    fn made(kind: &str, content: &str) -> Option<Value> { read(&format!("picture {kind} \"A title\" {}", json!(content)))?.and_then(|p| p.page()) }

    #[test]
    fn a_picture_is_offered_only_where_it_helps() {
        for q in ["explain why and who invented gravity and how", "why is the sky blue?", "how does a fridge work", "difference between http and https", "history of the internet", "how do vaccines work?", "cats vs dogs", "how did the war start", "show me a chart of the five biggest countries", "what is the water cycle", "who invented the telephone and how"] { assert!(helps(q), "{q}"); }
        for q in ["what is 2+2", "how tall is mount everest", "how many countries are there in africa", "who won the last race?", "how old is he", "capital of mongolia", "what's the weather in Pune", "how much is a dollar", "how do you say thanks in french", "how are you", "when is diwali"] { assert!(!helps(q), "{q}"); }
        for q in ["show me a bar chart of the population of the five biggest countries", "draw a timeline of world war 2", "make a graph of gold prices since 2015", "a diagram of the water cycle"] { assert!(wanted(q), "{q}"); }
        for q in ["make a chart of this table", "show me the chart", "draw a cat", "make a chart in excel of the population", "delete the chart of sales", "open the graph of sales", "insert a chart of sales in my sheet"] { assert!(!wanted(q), "{q}"); }
        for q in ["simpler", "explain it simpler", "can you draw it", "show me that as a picture", "explain that again please"] { assert!(again(q), "{q}"); }
        for q in ["show me", "draw a cat", "show it again", "explain this page", "show the chart in my sheet", "draw"] { assert!(!again(q) || q == "draw", "{q}"); }
    }

    #[test]
    fn what_is_in_front_is_marked_while_it_is_told() {
        for q in ["explain this page", "how do I export this?", "explain this chart to me", "walk me through this app", "show me how this works", "what am I looking at on this screen"] { assert!(on_screen(q), "{q}"); }
        for q in ["explain gravity", "explain this and send it to ana", "how do i boil an egg", "write an explanation of this", "open this", "summarize this page", "how does a fridge work"] { assert!(!on_screen(q), "{q}"); }
    }

    #[test]
    fn every_kind_is_laid_out_inside_its_width() {
        let long = "Newton writes down one law for the falling apple and for the moon, and shows that both are the same thing";
        for (kind, content) in [
            ("timeline", format!("1589: Galileo drops balls; 1687: {long}; about 350 BC: Aristotle; 1915: Einstein bends space")),
            ("steps", "Sun warms the sea -> Water rises -> Clouds".into()), ("steps", format!("{long} -> b -> {long} → d -> e")),
            ("cycle", "Evaporation -> Condensation -> Rain -> Rivers".into()), ("cycle", "a -> b -> c".into()), ("cycle", "a -> b -> c -> d -> e -> f".into()),
            ("compare", "| Cats | Dogs; Walks | none | daily; Noise | quiet | loud when the bell rings and somebody comes".into()), ("compare", "Cats | Dogs; Walks | none | daily".into()),
            ("bars", "India 1,450 million; China 1.41 billion; United States of America 345 million".into()),
            ("trend", "2019 3.1%; 2020 -5.8%; 2021 9.7%; 2022 7.0%; 2023 8.2%".into()),
            ("sketch", "circle 25 30 14 blue Earth; circle 78 30 6 grey Moon; arrow 70 30 42 30 pull; text 50 55 The nearer, the stronger; box 90 2 30 10 red Too wide; line 0 60 100 60".into()),
        ] {
            let page = made(kind, &content).unwrap_or_else(|| panic!("{kind} {content}"));
            let h = page["h"].as_f64().unwrap();
            assert!((40. ..=420.).contains(&h), "{kind} {h}");
            for i in page["items"].as_array().unwrap() {
                let v = |k: usize| i[k].as_f64().unwrap();
                let (x, y, r, b) = match i[0].as_str().unwrap() { "r" | "t" => (v(1), v(2), v(1) + v(3), v(2) + v(4)), "c" => (v(1) - v(3), v(2) - v(3), v(1) + v(3), v(2) + v(3)), _ => (v(1).min(v(3)), v(2).min(v(4)), v(1).max(v(3)), v(2).max(v(4))) };
                assert!(x >= -0.2 && y >= -0.2 && b <= h + 0.6 && r <= WIDE + if kind == "bars" { 1. } else { 0.2 }, "{kind} {h} {i}");
            }
        }
    }

    /// Writes what these lines draw, for the bars to be looked at: PICTURES=<file of lines> SCENES=<where to>.
    /// An empty line begins the next answer.
    #[test]
    #[ignore = "writes files to look at"]
    fn scenes_to_look_at() {
        let all = std::fs::read_to_string(std::env::var("PICTURES").unwrap()).unwrap();
        let out: Vec<String> = all.split("\n\n").filter(|b| !b.trim().is_empty()).map(|b| {
            let p: Vec<Picture> = b.lines().filter(|l| !l.trim().is_empty()).map(|l| read(l).flatten().unwrap_or_else(|| panic!("{l}"))).collect();
            scene(&p).unwrap().to_string()
        }).collect();
        std::fs::write(std::env::var("SCENES").unwrap(), out.join("\n")).unwrap();
    }

    #[test]
    fn what_cannot_be_read_is_no_picture() {
        for (kind, content) in [("timeline", "1589 Galileo"), ("bars", "India many; China 5"), ("bars", "India 5"), ("bars", "a -3; b 4"), ("compare", "| a | b; x | 1"), ("sketch", "circle 500 3 1; box 1 1 5 5"), ("sketch", "star 1 2 3; box 1 1 5 5"), ("sketch", "circle NaN 3 1; box 1 1 5 5"), ("steps", "one"), ("poem", "a; b"), ("trend", "")] { assert!(made(kind, content).is_none(), "{kind} {content}"); }
        assert_eq!(read("done \"x\""), None);
        assert_eq!(read("picture"), None);
        assert_eq!(read("picture bars"), Some(None));
        let curve = read(r#"picture trend "a" "1950 5; 1960 6; 1970 7; 1980 99""#).unwrap().unwrap();
        assert_eq!(curve.only(|p| !p.content().contains("99")).unwrap().content(), "1950 5; 1960 6; 1970 7");
        assert!(curve.only(|p| p.content().contains('5')).is_none() && read(r#"picture bars "a" "x 5; y 99""#).unwrap().unwrap().only(|p| !p.content().contains("99")).is_none());
        // Without a title it is one all the same.
        assert!(read(r#"picture steps "a -> b -> c""#).unwrap().unwrap().page().unwrap()["alt"] == "a -> b -> c");
        assert_eq!(read("picture none"), Some(None));
        assert!(read(r#"bars "People" "India 5; China 4""#).unwrap().unwrap().counts());
        assert_eq!((read("steps of the house"), read("compare them")), (None, None));
        // Quotes inside that were not marked.
        assert!(read(r#"picture steps "Say "hi"" "a -> b""#).unwrap().is_some());
        assert_eq!(amount("Formula 1 season 24 races"), Some(("Formula 1 season".into(), 24., "24 races".into())));
        assert_eq!(amount("China: 1.41 billion").unwrap().1, 1.41e9);
        assert_eq!(amount("Gold ₹1,20,000").unwrap(), ("Gold".into(), 120000., "₹1,20,000".into()));
    }
}
