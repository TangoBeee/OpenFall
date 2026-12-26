//! Typing what is shown: typing tests, and "type what you see". Code reads the words and types them,
//! those too that come later; no model is asked for any of them.
use super::{paint::differ, *};
use crate::{capture::shot::Rgb, engine::live::copier::Copier, platform::Mouse};

type Text = (String, [f64; 4]);
/// From key to key. About 240 words a minute: quicker than nearly anybody, and no page loses a key by it.
const KEY: u64 = 50;

/// Texts side by side make a line: words, or single letters that stand close together.
fn lines(texts: &[Text]) -> Vec<Text> {
    // "fi" is often drawn as one sign: then the i has no width, and belongs there all the same.
    let mut all: Vec<&Text> = texts.iter().filter(|t| !t.0.trim().is_empty() && (t.1[2] > 0. || t.0.trim().chars().count() == 1) && t.1[3] > 0.).collect();
    all.sort_by(|a, b| (a.1[1] + a.1[3] / 2.).total_cmp(&(b.1[1] + b.1[3] / 2.)));
    let mut rows: Vec<Vec<&Text>> = vec![];
    for t in all {
        let mid = t.1[1] + t.1[3] / 2.;
        match rows.last_mut().filter(|r| { let f = r[0].1; (f[1] + f[3] / 2. - mid).abs() < f[3].min(t.1[3]) * 0.4 }) { Some(r) => r.push(t), None => rows.push(vec![t]) }
    }
    let mut out: Vec<Text> = vec![];
    for mut row in rows {
        row.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        let mut open = false;
        for (text, r) in row {
            if let Some((line, at)) = out.last_mut().filter(|_| open) {
                let gap = r[0] - at[0] - at[2];
                if gap < r[3].max(at[3]) * 2.5 && r[3].max(at[3]) < r[3].min(at[3]) * 1.4 {
                    if gap > (r[3] * 0.12).max(2.5) { line.push(' '); }
                    line.push_str(text.trim());
                    let (right, low) = ((at[0] + at[2]).max(r[0] + r[2]), (at[1] + at[3]).max(r[1] + r[3]));
                    at[1] = at[1].min(r[1]);
                    (at[2], at[3]) = (right - at[0], low - at[1]);
                    continue;
                }
            }
            out.push((text.trim().to_string(), *r));
            open = true;
        }
    }
    out
}

/// The text that is to be typed: the largest block of lines of one size, or the one that is where
/// it was before.
fn block(texts: &[Text], before: Option<[f64; 4]>) -> Option<Vec<Text>> {
    let mut all: Vec<Vec<Text>> = vec![];
    for mut line in lines(texts) {
        line.0 = line.0.split_whitespace().collect::<Vec<_>>().join(" ");
        let fits = |b: &Vec<Text>| b.last().is_some_and(|(_, l)| {
            let r = line.1;
            r[3].max(l[3]) < r[3].min(l[3]) * 1.35 && r[1] - l[1] < l[3] * 2.7 && r[0] < l[0] + l[2] && l[0] < r[0] + r[2]
        });
        match all.iter_mut().rev().find(|b| fits(b)) { Some(b) => b.push(line), None => all.push(vec![line]) }
    }
    // A paragraph is as tall as all its lines together: the size of its letters follows from the room each has.
    let high = |b: &[Text]| b.iter().map(|(t, r)| { let one = (r[2] * r[3] / t.chars().count().max(1) as f64 * 1.4).sqrt(); if r[3] > one * 1.6 { one } else { r[3] } }).fold(f64::MAX, f64::min);
    // A typing test marks each letter or word by itself: its text is made of many pieces. What explains it is not.
    let pieces = |b: &[Text]| { let r = around(b); texts.iter().filter(|(_, t)| { let (x, y) = (t[0] + t[2] / 2., t[1] + t[3] / 2.); x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3] }).count() };
    if let Some(old) = before {
        let shared = |b: &[Text]| { let r = around(b); ((r[0] + r[2]).min(old[0] + old[2]) - r[0].max(old[0])).max(0.) * ((r[1] + r[3]).min(old[1] + old[3]) - r[1].max(old[1])).max(0.) };
        return all.into_iter().filter(|b| shared(b) > old[2] * old[3] * 0.15).max_by(|a, b| shared(a).total_cmp(&shared(b)));
    }
    let weight = |b: &[Text]| b.iter().map(|l| l.0.chars().count()).sum::<usize>() as f64 * high(b).min(60.).powf(1.2) * if pieces(b) * 2 > b.iter().map(|l| l.0.split_whitespace().count()).sum::<usize>() { 5. } else { 1. };
    all.into_iter().filter(|b| b.iter().map(|l| l.0.split_whitespace().count()).sum::<usize>() > 3).max_by(|a, b| weight(a).total_cmp(&weight(b)))
}
fn around(b: &[Text]) -> [f64; 4] {
    let edge = |k: usize, far: bool| b.iter().map(move |l| l.1[k] + if far { l.1[k + 2] } else { 0. });
    let (x, y) = (edge(0, false).fold(f64::MAX, f64::min), edge(1, false).fold(f64::MAX, f64::min));
    [x, y, edge(0, true).fold(f64::MIN, f64::max) - x, edge(1, true).fold(f64::MIN, f64::max) - y]
}

/// What the page says about how it went: speed and accuracy, each beside its number.
fn outcome(texts: &[Text]) -> Option<String> {
    const SPEED: &[&str] = &["wpm", "speed", "words per minute"];
    const EXACT: &[&str] = &["acc", "accuracy"];
    let number = |w: &str| w.trim_matches(|c: char| !c.is_ascii_digit()).parse::<f64>().ok();
    let find = |names: &[&str]| -> Option<f64> {
        for (text, at) in texts {
            let l = text.to_lowercase().replace("words per minute", "wpm");
            if l.len() > 160 { continue; }
            let words: Vec<&str> = l.split(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | '=' | '|')).filter(|w| !w.is_empty()).collect();
            let Some(i) = words.iter().position(|w| names.iter().any(|n| w.trim_matches(|c: char| !c.is_alphabetic()) == *n)) else { continue };
            if let Some(n) = number(words[i]).or_else(|| i.checked_sub(1).and_then(|k| number(words[k]))).or_else(|| words.get(i + 1).and_then(|w| number(w))) { return Some(n); }
            // The number stands beside its name, or over or under it.
            let mid = |r: &[f64; 4]| (r[0] + r[2] / 2., r[1] + r[3] / 2.);
            let far = |r: &[f64; 4]| (mid(r).0 - mid(at).0).hypot(mid(r).1 - mid(at).1);
            if let Some((t, _)) = texts.iter().filter(|(t, r)| far(r) < 170. && !t.contains('/') && number(t).is_some() && t.trim().chars().count() < 8).min_by(|a, b| far(&a.1).total_cmp(&far(&b.1))) { return number(t); }
        }
        None
    };
    let speed = find(SPEED)?;
    Some(match find(EXACT) { Some(a) => format!("{speed:.0} words per minute, {a:.0}% accuracy"), None => format!("{speed:.0} words per minute") })
}

/// What a letter read from a picture may be instead.
fn alike(c: char) -> &'static [char] {
    match c {
        'l' | 'I' | '1' | 'i' | '|' => &['l', 'I', '1', 'i', 't'],
        'o' | 'O' | '0' => &['o', 'O', '0'],
        '\'' | '’' | '‘' | '`' | '"' | '“' | '”' => &['\'', '’', '"', '“', '”', '‘'],
        '-' | '–' | '—' => &['-', '–', '—', ' '],
        ',' | '.' | ';' | ':' => &[',', '.', ';', ':', ' '],
        _ => &[',', '.', '\'', '-', ' ', ';', '’'],
    }
}

/// The same line, read twice?
fn alike_lines(a: &str, b: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
    a.iter().filter(|w| b.contains(w)).count() * 2 >= a.len().max(b.len())
}

/// The same lines in the same place, whatever has got lost in reading them again: a letter that is just being
/// marked, or a comma. Then the first reading holds, and only the place in it goes on.
fn same_lines(a: &[Text], b: &[Text]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a.1[1] - b.1[1]).abs() < a.1[3] / 2. && alike_lines(&a.0, &b.0))
}

/// How many pixels there are of something, on a plain ground.
fn ink(img: &Rgb, [x, y, w, h]: [usize; 4]) -> usize {
    let blank = Rgb { w: img.w, h: img.h, px: { let k = (y.min(img.h.saturating_sub(1)) * img.w + x.min(img.w.saturating_sub(1))) * 3; img.px[k..k + 3].repeat(img.w * img.h) } };
    differ(&blank, img, [x, y, w, h]).0
}

/// Where in this line something changed last, as the right edge of it.
fn reached(a: &Rgb, b: &Rgb, [x, y, w, h]: [f64; 4]) -> Option<f64> {
    if a.w != b.w || a.h != b.h { return None; }
    let (left, right) = (x.max(0.) as usize, ((x + w).max(0.) as usize).min(a.w));
    let (top, low) = (y.max(0.) as usize, ((y + h).max(0.) as usize).min(a.h));
    (left..right).rev().find(|i| (top..low).filter(|j| { let k = (j * a.w + i) * 3; (0..3).map(|c| a.px[k + c].abs_diff(b.px[k + c]) as u32).sum::<u32>() > 60 }).count() > 1).map(|i| i as f64 + 1.)
}

impl Session {
    /// Never where the words would go to people, or into a password. A field for messages often has
    /// no name, and its button only an arrow: then the page around it tells.
    pub(super) fn may_copy(&self) -> Result<()> {
        let app = self.desk.app();
        let page = || self.nodes.iter().filter(|n| !n.toolbar);
        let fields: Vec<&Node> = page().filter(|n| n.edit && !risk::lookup_field(n)).collect();
        let plain = |n: &Node| n.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
        let sends = page().any(|n| n.click && (matches!(plain(n).first().map(String::as_str), Some("send" | "reply" | "post" | "comment" | "tweet" | "publish"))
            || matches!(n.name.trim(), "➤" | "➢" | "➣" | "►" | "▶" | "↑" | "⬆" | "✈" | "⮞" | "→")));
        // When each of them was written.
        let times = page().filter(|n| n.name.len() < 14 && n.name.split(' ').next().is_some_and(|t| t.split_once(':').is_some_and(|(h, m)| (1..3).contains(&h.len()) && m.len() == 2 && (h.to_string() + m).chars().all(|c| c.is_ascii_digit())))).count();
        let signs = ["messages", "direct messages", "new message", "inbox", "threads", "drafts", "drafts sent", "channels", "chats", "conversations"].iter()
            .filter(|s| page().any(|n| plain(n).join(" ") == **s)).count();
        if risk::works_by_keys(&app) || risk::writes_to_people(None, &app) || fields.iter().any(|n| risk::writes_to_people(Some(n), &app))
            || !fields.is_empty() && (sends || times > 2 || signs > 2) || times > 2 && signs > 1 {
            return Err("Not typed: here text goes to other people. copytype is only for typing tests and exercises.".into());
        }
        if fields.iter().any(|n| risk::secret(n) && (n.focused || fields.len() == 1)) { return Err("Not typed: that field is for something secret.".into()); }
        Ok(())
    }

    /// All texts of the page: its elements, or what can be read in a picture of it.
    fn texts(&mut self, pixels: bool, part: [f64; 4], gate: &dyn Gate) -> Result<Vec<Text>> {
        let within = |r: &[f64; 4]| r[0] + r[2] / 2. >= part[0] && r[0] + r[2] / 2. <= part[0] + part[2] && r[1] + r[3] / 2. >= part[1] && r[1] + r[3] / 2. <= part[1] + part[3];
        let nodes = self.read(gate)?;
        self.adopt(nodes);
        // A field for messages may have come up meanwhile.
        self.may_copy()?;
        if pixels {
            let shot = self.desk.capture(true)?;
            return Ok(self.desk.words(&shot).into_iter().filter(|t| within(&t.1)).collect());
        }
        Ok(self.shown_texts().into_iter().filter(|t| within(&t.1)).collect())
    }
    fn shown_texts(&self) -> Vec<Text> {
        self.nodes.iter().filter(|n| !n.click && !n.edit && !n.toolbar && matches!(n.role.as_str(), "text" | "statictext" | "paragraph" | "label" | "heading"))
            .filter_map(|n| n.rect.map(|r| (n.name.clone(), r))).collect()
    }

    /// The request is for a typing test, or for typing what is shown.
    pub fn copies(&self, request: &str) -> bool {
        use crate::agent::craft;
        craft::copies(request, craft::typing(&self.desk.app()) || craft::tested(request) && self.loose_words())
    }

    /// Many words that stand alone, one beside the other in lines: elsewhere a sentence is one text.
    fn loose_words(&self) -> bool {
        let texts: Vec<(&str, [f64; 4])> = self.nodes.iter().filter(|n| n.role == "text" && !n.toolbar && !n.click && !n.edit).filter_map(|n| Some((n.name.trim(), n.rect?))).collect();
        let beside = texts.windows(2).filter(|t| {
            let ((a, [x, y, w, h]), (b, [next, line, ..])) = (t[0], t[1]);
            !a.contains(' ') && !b.contains(' ') && (y - line).abs() < h / 2. && (-2. ..h * 1.2).contains(&(next - x - w))
        }).count();
        beside > 20 && beside * 2 > texts.len()
    }

    pub(super) fn copytype(&mut self, gate: &dyn Gate) -> Result<Value> {
        let nodes = self.read(gate)?;
        self.adopt(nodes.clone());
        if self.mode != Mode::Run { return self.preview(&nodes, &Risk::Safe, gate); }
        // Opened a moment ago: the words come soon.
        let from = Instant::now();
        while (!self.copies(&self.user_request) || self.may_copy().is_ok() && block(&self.shown_texts(), None).is_none()) && from.elapsed() < Duration::from_millis(2500) && self.last_act.is_some_and(|t| t.elapsed() < Duration::from_secs(4)) {
            gate.sleep(Duration::from_millis(200))?;
            let nodes = self.read(gate)?;
            self.adopt(nodes);
        }
        if !self.copies(&self.user_request) { return Err("copytype is only for a request to do a typing test, or to type what is shown. Use fill or type for other text.".into()); }
        self.may_copy()?;
        let theirs = |e: String| if e.starts_with("You took over") { format!("Paused: {e}. Say “continue” to go on.") } else { e };
        let mut hands = self.hands_for(true, false, gate)?;
        let part = hands.place();
        let mut pixels = false;
        let mut texts = self.texts(false, part, gate)?;
        let mut shown = block(&texts, None);
        if shown.is_none() {
            pixels = true;
            texts = self.texts(true, part, gate)?;
            shown = block(&texts, None);
        }
        let mut shown = shown.ok_or("There are no words to type on this screen. Open the typing test first, or click its start button.")?;
        let first = outcome(&texts);
        let place = around(&shown);
        // The keys have to go to the test: into its field if it shows one, else to the page with the words.
        let field = { let mut f = self.nodes.iter().filter(|n| n.edit && !n.toolbar && !risk::lookup_field(n)); f.next().filter(|_| f.next().is_none()).filter(|n| !n.focused).and_then(|n| n.rect) };
        let astray = self.nodes.iter().any(|n| n.focused && (n.toolbar || n.edit && risk::lookup_field(n)));
        let press = |hands: &mut Box<dyn Hands>, r: [f64; 4]| -> Result<()> {
            let at = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
            for what in [Mouse::Move, Mouse::Down, Mouse::Up] { hands.mouse(what, false, at)?; thread::sleep(Duration::from_millis(30)); }
            Ok(())
        };
        if let Some(r) = field { press(&mut hands, r)?; } else if astray { press(&mut hands, place)?; }
        self.show.status("Typing the words that are shown");
        self.show.aim(place, "Typing");
        let (mut copier, mut typed, mut fresh, mut gone, mut clicked) = (Copier::new(), 0usize, Instant::now(), 0, field.is_some() || astray);
        let (mut stuck, mut cost, mut aside, mut spaced) = (None::<String>, Duration::from_millis(80), false, false);
        let mut plan: Option<(Vec<Text>, String, usize)> = None;
        let begun = Instant::now();
        let mut result = None;
        while begun.elapsed() < Duration::from_secs(660) {
            let mut flat = shown.iter().map(|l| l.0.as_str()).collect::<Vec<_>>().join(" ");
            let mut next = copier.next(&format!("{flat} "));
            if let Some((_, text, done)) = plan.as_ref().filter(|(lines, ..)| same_lines(lines, &shown)) {
                (flat, next) = (text.clone(), text.chars().skip(*done).collect());
            } else {
                let done = flat.chars().count().saturating_sub(next.trim_end().chars().count());
                plan = (!pixels).then(|| (shown.clone(), flat.clone(), done));
            }
            let other = typed > 0 && next.trim() == flat.trim();
            if other {
                result = outcome(&texts).filter(|r| Some(r) != first.as_ref());
                if result.is_some() { break; }
            }
            if !next.is_empty() && (!other || gone > 0) {
                (fresh, gone, spaced) = (Instant::now(), 0, false);
                let next: Vec<char> = next.chars().collect();
                let from = flat.chars().count().saturating_sub(next.len());
                // So many keys that looking again takes little of the time. It stops between words.
                let most = (cost.as_millis() as u64 * 12).max(1100) / KEY;
                let mut end = next.len();
                // A picture is read once and typed to its end: half of a word that has its colour already is hard to read.
                if !pixels && end > most as usize + 12 { end = (most as usize..next.len()).find(|i| next[*i] == ' ').unwrap_or(end); }
                let (mut i, mut since) = (0, 0);
                let mut was = if pixels || typed == 0 { hands.frame(4096)? } else { Rgb::default() };
                while i < end {
                    hands.free().map_err(theirs)?;
                    gate.check()?;
                    if gate.waiting() { stuck = Some("the person said something new".into()); break; }
                    self.press(&mut hands, next[i], typed)?;
                    typed += 1;
                    i += 1;
                    let word = i == end || next[i] == ' ';
                    // Do the keys arrive, and does the page go along?
                    if !(pixels || typed == i && !clicked) || !word || i - since < 6 { continue; }
                    thread::sleep(Duration::from_millis(50));
                    let now = hands.frame(4096)?;
                    if now.w == 0 { continue; }
                    let to = |r: [f64; 4]| { let k = (now.w as f64 / part[2], now.h as f64 / part[3]); [(r[0] - part[0] - 3.) * k.0, (r[1] - part[1] - 2.) * k.1, (r[2] + 6.) * k.0, (r[3] + 4.) * k.1] };
                    if typed == i && !clicked {
                        clicked = true;
                        if differ(&was, &now, [0, 0, now.w, now.h]).0 == 0 {
                            // Nothing at all came of it: the page wanted a click first. From the start again.
                            press(&mut hands, place)?;
                            (i, typed, since) = (0, 0, 0);
                            was = hands.frame(4096)?;
                            continue;
                        }
                        // It shows what is typed in a place of its own: the words themselves tell nothing.
                        aside = shown.iter().all(|l| reached(&was, &now, to(l.1)).is_none());
                    }
                    if !pixels || aside { (was, since) = (now, i); continue; }
                    // The words are gone, or others came: look again.
                    let whole = to(around(&shown)).map(|v| v.max(0.) as usize);
                    if differ(&was, &now, whole).0 * 2 > ink(&was, whole) { break; }
                    // In which line that was, and at which letter of it.
                    let (mut row, mut col) = (0, from + i);
                    while row + 1 < shown.len() && col > shown[row].0.chars().count() { col -= shown[row].0.chars().count() + 1; row += 1; }
                    let line = to(shown[row].1);
                    let one = line[2] / shown[row].0.chars().count().max(1) as f64;
                    let at = reached(&was, &now, line).map(|x| (x - line[0]) / one);
                    if at.is_some_and(|x| x > col as f64 - 2.6) || at.is_none() && col < 3 { (was, since) = (now, i); continue; }
                    // The lines may have moved up meanwhile.
                    thread::sleep(Duration::from_millis(280));
                    let texts = self.texts(true, part, gate)?;
                    if !block(&texts, Some(place)).is_some_and(|b| b.get(row).is_some_and(|l| alike_lines(&l.0, &shown[row].0))) { break; }
                    // It stopped at a letter that was read wrongly: a strict page waits for the right one.
                    let still = hands.frame(4096)?;
                    let near = at.map_or(from as i64 + since as i64, |x| (from + i) as i64 - col as i64 + x.round() as i64);
                    let mut found = None;
                    'tries: for step in [0i64, -1, 1, -2, 2, -3] {
                        let q = near + step - from as i64;
                        if q < 0 || q as usize >= next.len() { continue; }
                        let own = next[q as usize];
                        for c in std::iter::once(own).chain(alike(own).iter().copied().filter(|c| *c != own)) {
                            hands.free().map_err(theirs)?;
                            gate.check()?;
                            self.press(&mut hands, c, typed)?;
                            thread::sleep(Duration::from_millis(300));
                            let then = hands.frame(4096)?;
                            if reached(&still, &then, line).is_some() { found = Some((q as usize + 1, then)); break 'tries; }
                        }
                    }
                    let Some((k, then)) = found else { stuck = Some(format!("the page takes no more keys near {:?}", next[(near - from as i64).clamp(0, next.len() as i64 - 1) as usize..].iter().take(12).collect::<String>())); break };
                    (i, since, was) = (k, k, then);
                }
                copier.typed(&next[..i].iter().collect::<String>());
                if let Some((_, _, done)) = &mut plan { *done += i; }
                if stuck.is_some() { break; }
            } else {
                if fresh.elapsed() > Duration::from_millis(if pixels { 1500 } else { 2500 }) { break; }
                gone += usize::from(other);
                // Many pages take a word only with the space after it, and show the next line then.
                if !other && !spaced && fresh.elapsed() > Duration::from_millis(400) {
                    hands.free().map_err(theirs)?;
                    self.press(&mut hands, ' ', typed)?;
                    copier.typed(" ");
                    spaced = true;
                }
                gate.sleep(Duration::from_millis(150))?;
            }
            let look = Instant::now();
            texts = self.texts(pixels, part, gate)?;
            cost = look.elapsed();
            match block(&texts, Some(place)) {
                Some(b) => shown = b,
                // The words are gone: it is over.
                None => { result = outcome(&texts).filter(|r| Some(r) != first.as_ref()); break; }
            }
        }
        // Results take a moment to come up.
        let late = Instant::now();
        while result.is_none() && stuck.is_none() && late.elapsed() < Duration::from_millis(1800) {
            gate.sleep(Duration::from_millis(200))?;
            texts = self.texts(pixels, part, gate)?;
            result = outcome(&texts).filter(|r| Some(r) != first.as_ref());
        }
        self.last_act = Some(Instant::now());
        drop(hands);
        if typed == 0 { return Err("Nothing could be typed here.".into()); }
        let words = copier.count();
        let note = match (&result, &stuck) {
            (Some(r), _) => format!("(typed {words} words; the page says: {r})"),
            (_, Some(why)) => format!("(typed {words} words, then stopped: {why})"),
            _ => format!("(typed {words} words in {:.0} s, all that was shown; no result can be read yet)", begun.elapsed().as_secs_f64()),
        };
        Ok(json!({"verified": true, "note": note, "result": result}))
    }

    /// One key, for as long as a finger stays on it, and the time to the next.
    fn press(&mut self, hands: &mut Box<dyn Hands>, c: char, n: usize) -> Result<()> {
        // No two take the same time. That depends on nothing but how many came before.
        let uneven = (n as u64 * 7919 % 31) as i64 - 15;
        let whole = Duration::from_millis((KEY as i64 + uneven) as u64);
        let begun = Instant::now();
        let name = match c { ' ' => "space".to_string(), c => c.to_string() };
        let plain = c == ' ' || c.is_ascii_lowercase() || c.is_ascii_digit();
        if plain && hands.key(&name, true).is_ok() {
            thread::sleep(Duration::from_millis(28));
            hands.key(&name, false)?;
        } else { self.desk.perform(None, &Op::Type(c.to_string()))?; }
        thread::sleep(whole.saturating_sub(begun.elapsed()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn letters(text: &str, x: f64, y: f64) -> Vec<Text> { text.chars().enumerate().filter(|(_, c)| *c != ' ').map(|(i, c)| (c.to_string(), [x + 14. * i as f64, y, 14., 30.])).collect() }
    #[test]
    fn words_are_found_however_a_page_builds_them() {
        let mut page: Vec<Text> = vec![("keys".into(), [20., 10., 80., 34.]), ("15".into(), [400., 20., 20., 18.]), ("30".into(), [440., 20., 20., 18.])];
        for (i, l) in ["one two three four", "five six seven", "eight nine ten"].iter().enumerate() { page.extend(letters(l, 100., 200. + 44. * i as f64)); }
        page.push(("Press Tab and then Enter to start again, or choose another length above".into(), [200., 640., 500., 14.]));
        let b = block(&page, None).unwrap();
        assert_eq!(b.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["one two three four", "five six seven", "eight nine ten"]);
        // Words as a whole, and the same place later on.
        let later: Vec<Text> = [("five", 100., 200.), ("six", 190., 200.), ("eight", 100., 244.), ("nine", 200., 244.)].iter().map(|(w, x, y)| (w.to_string(), [*x, *y, 60., 30.])).collect();
        assert_eq!(block(&later, Some(around(&b))).unwrap()[0].0, "five six");
        assert!(block(&[("Results".into(), [100., 500., 90., 30.])], Some(around(&b))).is_none());
    }
    /// What explains the test below it is no part of it, however tall its paragraph is.
    #[test]
    fn the_explanation_is_not_typed() {
        let mut page: Vec<Text> = vec![];
        for (i, l) in ["It was a smart little landau which", "rattled up to the door of the lodge"].iter().enumerate() { page.extend(letters(l, 290., 318. + 29. * i as f64).into_iter().map(|(t, r)| (t, [r[0], r[1], 9., 21.]))); }
        for t in &mut page { t.1[0] = 290. + (t.1[0] - 290.) / 14. * 9.; }
        let much = "The standard measure of WPM is (number of characters / 5) / (time taken). By that measurement, \"quick brown fox\" is 15 characters, including spaces.";
        page.push((much.into(), [790., 776., 415., 122.]));
        assert!(block(&page, None).unwrap()[0].0.starts_with("It was a smart"));
        // The same where each line of it is one text.
        let whole: Vec<Text> = vec![("It was a smart little landau which rattled up to the door of the lodge. As it pulled up, one of the".into(), [289., 318., 922., 22.]), ("men at the corner dashed forward to open the door in the hope of earning a copper, but was elbowed".into(), [289., 347., 922., 22.]), (much.into(), [790., 776., 415., 122.])];
        assert!(block(&whole, None).unwrap()[0].0.starts_with("It was a smart"));
    }
    #[test]
    fn letters_drawn_as_one_are_both_typed() {
        let page: Vec<Text> = [("a", 100., 10.), ("f", 115., 9.), ("i", 124., 0.), ("r", 124., 6.), ("e", 130., 10.), ("i", 145., 4.), ("n", 149., 10.), ("m", 164., 15.), ("y", 179., 9.)].iter().map(|(c, x, w)| (c.to_string(), [*x, 300., *w, 21.])).collect();
        assert_eq!(lines(&page)[0].0, "a fire in my");
    }
    /// Letters get lost while they are being marked, and the words are still the same ones.
    #[test]
    fn what_is_read_again_with_a_letter_missing_is_the_same() {
        let page = |lines: [&str; 3], y: f64| lines.iter().enumerate().map(|(i, l)| (l.to_string(), [40., y + 30. * i as f64, 800., 22.])).collect::<Vec<Text>>();
        let first = page(["It was a smart little landau", "which rattled up to the door.", "As it pulled up, one of the men"], 100.);
        assert!(same_lines(&first, &page(["It was a smar little landau", "which rattled up to the door", "As it pulled up one of the men"], 100.)));
        // The lines moved up by one, or other words came.
        assert!(!same_lines(&first, &page(["which rattled up to the door.", "As it pulled up, one of the men", "at the corner dashed forward"], 100.)));
        assert!(!same_lines(&first, &first[1..]));
    }
    #[test]
    fn the_result_is_read_from_the_page() {
        let t = |s: &str, x: f64, y: f64| (s.to_string(), [x, y, 60., 20.]);
        assert_eq!(outcome(&[t("Finished: 122 wpm, 98% accuracy", 0., 0.)]).unwrap(), "122 words per minute, 98% accuracy");
        assert_eq!(outcome(&[t("wpm", 100., 100.), t("148", 100., 130.), t("acc", 300., 100.), t("97%", 300., 130.), t("time", 500., 100.), t("30s", 500., 130.)]).unwrap(), "148 words per minute, 97% accuracy");
        assert_eq!(outcome(&[t("Speed: 88 WPM", 0., 0.), t("Accuracy: 96.4%", 0., 40.)]).unwrap(), "88 words per minute, 96% accuracy");
        assert!(outcome(&[t("Type the words", 0., 0.), t("15", 0., 40.)]).is_none());
    }
}
