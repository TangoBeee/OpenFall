//! Waiting until something new comes: a message in a chat, a mail in a list. Only code looks for it, so it
//! costs nothing while nothing comes, and what comes is told to the model as it stands there.
//!
//! In a chat what is new stands after all that was there before, above the field one writes in. A list that
//! was scrolled, a time that changes, "Ana is typing…", "Seen", or words that the person or this task wrote
//! themselves are nothing new. Another conversation in the same place is not this one.
use super::*;
use super::verify::unpictured;

/// What came of the waiting.
#[derive(Debug, PartialEq)]
pub enum News {
    /// Rows for the model, oldest first.
    Came(Vec<String>),
    /// The person said something meanwhile. What had come by then is told with it.
    Said(Vec<String>),
    /// Nothing came in all that time.
    Nothing,
}

/// Only the letters and digits of a text: a chat shows signs, faces and gaps in its own way.
pub(super) fn letters(s: &str) -> String { unpictured(s).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

/// Does the field hold all of this text, at least at its end?
pub(super) fn still_in(value: &str, text: &str) -> bool { let t = letters(text); !t.is_empty() && letters(value).ends_with(&t) }

/// Does a row only tell when, how far something got, or that somebody writes? "7:31 PM", "2 min ago", "Seen by Ana".
fn label(name: &str) -> bool {
    let low = name.trim().to_lowercase();
    if types(&low) || ["seen by ", "read by ", "last seen ", "delivered to ", "sent to ", "sent from ", "sent with ", "jump to ", "active "].iter().any(|b| low.starts_with(b)) { return true; }
    let mut words = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).peekable();
    // A lone dot or dash says nothing; a face does.
    if words.peek().is_none() { return !name.chars().any(|c| c.len_utf8() > 3 || ('\u{2600}'..='\u{27bf}').contains(&c)); }
    words.all(|w| w.trim_end_matches(char::is_alphabetic).chars().all(|c| c.is_ascii_digit()) && w.starts_with(|c: char| c.is_ascii_digit()) && matches!(w.trim_start_matches(|c: char| c.is_ascii_digit()), "" | "am" | "pm" | "h" | "m" | "s" | "d" | "w" | "min" | "mins" | "hr" | "hrs" | "st" | "nd" | "rd" | "th" | "sec")
        || matches!(w, "am" | "pm" | "at" | "ago" | "now" | "just" | "min" | "mins" | "minute" | "minutes" | "h" | "hr" | "hrs" | "hour" | "hours" | "sec" | "secs" | "second" | "seconds" | "day" | "days" | "week" | "weeks" | "today" | "yesterday" | "a" | "an" | "in"
            | "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday" | "mon" | "tue" | "wed" | "thu" | "fri" | "sat" | "sun" | "january" | "february" | "march" | "april" | "may" | "june" | "july" | "august" | "september" | "october" | "november" | "december"
            | "jan" | "feb" | "mar" | "apr" | "jun" | "jul" | "aug" | "sep" | "sept" | "oct" | "nov" | "dec" | "edited" | "sent" | "sending" | "delivered" | "read" | "seen" | "new" | "unread" | "message" | "messages" | "online" | "offline" | "loading" | "connecting" | "status"))
}
/// "Ana is typing…"
fn types(low: &str) -> bool { low.contains("typing") && low.split_whitespace().count() <= 8 && (low.contains("is typing") || low.contains("are typing") || low.trim_end_matches(['.', '…']).trim() == "typing") }

/// A field that writes to people, and the rows of the conversation it belongs to, from the top down.
struct Talk<'a> { field: &'a Node, rows: Vec<&'a Node> }
fn talks<'a>(nodes: &'a [Node], app: &str) -> Vec<Talk<'a>> {
    // A name or a deed on a button is no message. In some apps a whole message is one.
    let small = |n: &Node| matches!(n.role.as_str(), "button" | "tab" | "checkbox" | "radio" | "switch" | "slider" | "menubutton" | "popup" | "combobox" | "menuitem" | "scrollbar" | "disclosure") && n.name.split_whitespace().count() < 6 && n.name.chars().count() < 40;
    let row = |n: &&Node| !n.toolbar && !n.edit && n.layer.is_none() && !n.name.trim().is_empty() && !small(n);
    nodes.iter().filter(|f| f.edit && !f.toolbar && f.layer.is_none() && risk::writes_to_people(Some(f), app)).filter_map(|field| {
        let f = field.rect?;
        let column = |r: [f64; 4]| { let middle = r[0] + r[2] / 2.; middle > f[0] - 60. && middle < f[0] + f[2] + 60. };
        let part = |above: bool| {
            let mut all: Vec<&Node> = nodes.iter().filter(row).filter(|n| n.rect.is_some_and(|r| column(r) && if above { r[1] + r[3] <= f[1] + 6. } else { r[1] >= f[1] + f[3] - 2. })).collect();
            let at = |n: &Node| n.rect.map_or((0., 0.), |r| (r[1], r[0]));
            all.sort_by(|a, b| { let (a, b) = (at(a), at(b)); if (a.0 - b.0).abs() < 4. { a.1.total_cmp(&b.1) } else { a.0.total_cmp(&b.0) } });
            all
        };
        let above = part(true);
        // Comments stand under the field that adds one.
        let rows = if above.iter().any(|n| !label(&n.name)) { above } else { part(false) };
        Some(Talk { field, rows })
    }).collect()
}

/// The rows after all that was there before. None when this is not the same conversation, or cannot be told to
/// be: what the two have in common has to stand there without much else in between.
fn since<'a>(was: &[&Node], now: &[&'a Node]) -> Option<Vec<&'a Node>> {
    let key = |n: &Node| if label(&n.name) { String::from("·") } else { let l = letters(&n.name); format!("{} {}", n.role, if l.is_empty() { n.name.trim() } else { &l }) };
    let (a, b): (Vec<String>, Vec<String>) = (was.iter().map(|n| key(n)).collect(), now.iter().map(|n| key(n)).collect());
    let worth = |k: &str| if k == "·" { 1u32 } else { 4 };
    // The best way to lay the old rows over the new ones: `best[i][j]` for the first i and j of them.
    let mut best = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in 1..=a.len() { for j in 1..=b.len() { best[i][j] = if a[i - 1] == b[j - 1] { best[i - 1][j - 1] + worth(&a[i - 1]) } else { best[i - 1][j].max(best[i][j - 1]) }; } }
    let end = (0..=b.len()).find(|&j| best[a.len()][j] == best[a.len()][b.len()]).unwrap_or(0);
    let (mut i, mut j, mut pairs) = (a.len(), end, vec![]);
    while i > 0 && j > 0 {
        if a[i - 1] == b[j - 1] && best[i][j] == best[i - 1][j - 1] + worth(&a[i - 1]) { pairs.push((i - 1, j - 1)); (i, j) = (i - 1, j - 1); } else if best[i - 1][j] >= best[i][j - 1] { i -= 1; } else { j -= 1; }
    }
    let real: Vec<(usize, usize)> = pairs.into_iter().rev().filter(|p| a[p.0] != "·").collect();
    let there = a.iter().filter(|k| *k != "·").count();
    if real.len() < there.min(2) { return None; }
    if let (Some(first), Some(last)) = (real.first(), real.last()) {
        let between = b[first.1..=last.1].iter().filter(|k| *k != "·").count();
        if real.len() * 5 < between * 3 { return None; }
    }
    // A row that was only changed, as with "(edited)" behind it, is the old one.
    let after = real.last().map_or(0, |p| p.0 + 1);
    let lost: Vec<String> = was[after.min(was.len())..].iter().map(|n| letters(&n.name)).filter(|l| l.chars().count() > 2).collect();
    Some(now[end..].iter().copied().filter(|n| { let l = letters(&n.name); !lost.iter().any(|o| l.starts_with(o.as_str()) || l.chars().count() > 2 && o.starts_with(l.as_str())) }).collect())
}

/// Behind which of these rows does this text end, if it stands there: in one row, or in several that make it up?
fn ends(rows: &[String], text: &str) -> Option<usize> {
    let long = text.chars().count();
    if long == 0 { return None; }
    // With a name and a time in the same row. A short word stands in many another one.
    let one = rows.iter().position(|r| r == text).or_else(|| rows.iter().position(|r| long > 2 && r.contains(text) && r.chars().count() < long + (6 + long * 3).min(60)));
    if let Some(i) = one { return Some(i + 1); }
    (0..rows.len()).find_map(|i| {
        let mut rest = text;
        for (k, r) in rows[i..].iter().enumerate() {
            if r.is_empty() { continue; }
            match rest.strip_prefix(r.as_str()) { Some(more) => rest = more, None => break }
            if rest.chars().count() * 6 <= long { return Some(i + k + 1); }
        }
        None
    })
}
/// Words that a step took out of the field they stood in. What tells that they went out: they stand in the
/// window once more than before, or a line that was not there says "Message sent".
pub(super) struct Off { words: String, stood: usize, told: usize }
impl Off {
    /// From the window before a step and after it. None when nothing was written, or it still stands in a field.
    pub(super) fn of(before: &[Node], after: &[Node]) -> Option<Off> {
        let field = before.iter().filter(|f| f.edit && !f.toolbar && !risk::secret(f) && !hint(&f.name, &f.value)).max_by_key(|f| f.value.chars().count())?;
        let words = letters(&field.value);
        if after.iter().any(|a| a.edit && letters(&a.value).contains(&words)) { return None; }
        Some(Off { stood: times(before, &words), told: tellings(before), words })
    }
    pub(super) fn stands(&self, now: &[Node]) -> bool { times(now, &self.words) > self.stood || tellings(now) > self.told }
}
/// How often a text stands in the window outside of its fields, in one row or in several that make it up.
pub(super) fn times(nodes: &[Node], words: &str) -> usize {
    let rows: Vec<String> = nodes.iter().filter(|n| !n.edit && !n.toolbar).map(|n| letters(&n.name)).filter(|l| !l.is_empty()).collect();
    let (mut from, mut found) = (0, 0);
    while let Some(end) = ends(&rows[from..], words) { (from, found) = (from + end, found + 1); }
    found
}
/// How many lines say that something was sent: "Message sent", "Your reply has been posted." A folder or a
/// button of that name is none, nor is "It could not be sent".
fn tellings(nodes: &[Node]) -> usize {
    const SENT: &[&str] = &["sent", "posted", "published", "submitted", "gesendet", "envoyé", "enviado", "enviada", "inviato", "verzonden", "skickat", "sendt", "lähetetty", "wysłano", "отправлено", "送信しました", "已发送", "已傳送", "전송됨"];
    const NOT: &[&str] = &["not", "could", "couldn", "cannot", "can", "fail", "failed", "unable", "nicht", "never", "be", "was", "ago", "you", "by"];
    nodes.iter().filter(|n| !n.edit && !n.toolbar && !n.click).filter(|n| {
        let low = n.name.to_lowercase();
        let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        (2..=7).contains(&words.len()) && words.iter().any(|w| SENT.contains(w)) && !words.iter().any(|w| NOT.contains(w)) && !words.iter().any(|w| w.chars().all(|c| c.is_ascii_digit()))
    }).count()
}

/// Those of the new rows that somebody else wrote. `ours`: what this task wrote and is still to show up;
/// `theirs`: what the person themselves was seen to write.
fn from_others<'a>(new: &[&'a Node], talk: &[&Node], ours: &[String], theirs: &[String]) -> Vec<&'a Node> {
    let rows: Vec<String> = new.iter().map(|n| letters(&n.name)).collect();
    let last = |texts: &[String]| { let mut at = 0; for t in texts { if let Some(end) = ends(&rows[at.min(rows.len())..], &letters(t)).map(|e| at + e).or_else(|| ends(&rows, &letters(t))) { at = at.max(end); } } at };
    let (own, person) = (last(ours), last(theirs));
    let from = own.max(person);
    // A short answer such as "now" or "5:30" reads like a time. It is as tall as the other messages.
    let tall = |n: &&&Node| n.role == "text";
    let usual = |all: Vec<f64>| { let mut all = all; all.sort_by(f64::total_cmp); all.get(all.len() / 2).copied() };
    let height = |n: &Node| n.rect.map_or(0., |r| r[3]);
    let text = usual(talk.iter().filter(tall).filter(|n| !label(&n.name) && n.name.split_whitespace().count() > 2).map(|n| height(n)).collect());
    let small = usual(talk.iter().filter(|n| label(&n.name) && !types(&n.name.to_lowercase())).map(|n| height(n)).collect());
    let answers = |n: &Node| n.role == "text" && !types(&n.name.to_lowercase()) && text.zip(small).is_some_and(|(t, s)| t - s > 1.5 && height(n) > t - 1.5);
    let says = |n: &Node| !label(&n.name) || answers(n);
    if new[from..].iter().any(|n| says(n)) { return new[from..].to_vec(); }
    // Something came while this task was still writing. The name over one's own words is no such thing.
    // A name stands there more than once, or has a time beside it.
    let titled = |n: &Node| { let l = letters(&n.name); talk.iter().filter(|o| letters(&o.name) == l).count() > 1 || n.name.split_whitespace().count() < 5 && n.rect.is_some_and(|r| talk.iter().any(|t| label(&t.name) && t.rect.is_some_and(|s| s[0] > r[0] && (s[1] + s[3] / 2. - r[1] - r[3] / 2.).abs() < 10.))) };
    let early = |n: &Node| !label(&n.name) && (n.name.split_whitespace().count() > 4 || n.name.trim_end().ends_with(['?', '!', '.']) || n.role == "text" && !titled(n));
    if own > person && own > 0 {
        let mine: Vec<String> = ours.iter().map(|t| letters(t)).collect();
        let between = &new[person..own];
        if between.iter().any(|n| early(n) && !mine.iter().any(|m| { let l = letters(&n.name); m.contains(&l) || l.contains(m.as_str()) })) { return between.to_vec(); }
    }
    vec![]
}

/// What came into a list without such a field, as a mailbox: at its top, or at its end while the rest held still.
fn listed<'a>(was: &[Node], now: &'a [Node]) -> Vec<&'a Node> {
    let of = |n: &&Node| !n.toolbar && !n.edit && n.layer.is_none() && n.rect.is_some() && n.name.trim().chars().count() > 3 && !label(&n.name);
    let key = |n: &Node| format!("{} {}", n.role, n.name.to_lowercase().replace(|c: char| c.is_ascii_digit(), "0"));
    let mut old: HashMap<String, Vec<&Node>> = HashMap::new();
    for n in was.iter().filter(of).rev() { old.entry(key(n)).or_default().push(n); }
    let there: usize = old.values().map(Vec::len).sum();
    let (mut new, mut moved) = (vec![], vec![]);
    for n in now.iter().filter(of) {
        match old.get_mut(&key(n)).and_then(Vec::pop) { Some(o) => moved.push((n.rect.unwrap()[1], n.rect.unwrap()[1] - o.rect.unwrap()[1])), None => new.push(n) }
    }
    // Another page, or another part of it.
    if there == 0 || moved.len() * 2 < there { return vec![]; }
    let bottom = moved.iter().map(|m| m.0).fold(f64::MIN, f64::max);
    let mut by: Vec<f64> = moved.iter().map(|m| m.1).collect();
    by.sort_by(f64::total_cmp);
    let scrolled = by[by.len() / 2] < -2.;
    let beside = |n: &Node| was.iter().filter(of).filter(|o| o.role == n.role && (o.rect.unwrap()[0] - n.rect.unwrap()[0]).abs() <= 3.).count() > 1;
    new.into_iter().filter(|n| beside(n) && !(scrolled && n.rect.unwrap()[1] > bottom - 2.)).collect()
}

/// Is what a field of this name seems to hold only its hint, such as "Message Ana" in "Message to Ana"?
pub fn hint(name: &str, value: &str) -> bool {
    let (l, n) = (letters(value), letters(name));
    l.is_empty() || !n.is_empty() && (n.contains(&l) || l.contains(&n))
        || value.split_whitespace().count() < 7 && ["message", "write", "type", "reply", "send a", "say something", "start a", "add a", "jot"].iter().any(|b| value.trim().to_lowercase().starts_with(b))
}
/// Is this text in a field the person's own, begun after `was`? A hint such as "Message Ana" is none.
fn draft(field: &Node, was: &str, ours: &[String]) -> Option<String> {
    let now = field.value.trim();
    let l = letters(now);
    (!hint(&field.name, now) && l != letters(was) && !ours.iter().any(|t| letters(t) == l)).then(|| now.to_string())
}

/// How often is looked, by how long nothing came.
fn pace(waited: Duration) -> Duration { Duration::from_millis(match waited.as_secs() { 0..60 => 400, 60..300 => 800, _ => 1500 }) }
/// People send two or three in a row: it is quiet when nothing more came for so long.
const QUIET: Duration = Duration::from_millis(1100);
/// Somebody who types that long writes a letter: what is there is answered.
const TYPES: Duration = Duration::from_secs(20);
/// So long a conversation may look wholly different before that is taken for much that was said.
const STRANGE: Duration = Duration::from_secs(3);
/// Words that somebody began and left standing for so long are pointed out to them.
const LEFT: Duration = Duration::from_secs(60);

/// The conversation that something is written into, as it stood then. The person may open another one while an
/// answer is thought of or typed, and that one must not get it.
pub(super) struct Convo { nodes: Vec<Node>, watch: bool }

/// Does a field of this name tell whose conversation it is? "Type a message" is the same for everybody.
fn tells_whose(name: &str) -> bool {
    const ANYBODY: &[&str] = &["type", "write", "send", "a", "an", "the", "your", "message", "messages", "msg", "text", "to", "here", "something", "say", "new", "reply", "chat", "comment", "add", "start", "enter", "compose", "input", "box", "field", "editor", "area", "and", "or", "please", "imessage", "sms", "rich", "body", "post", "in", "this", "conversation", "thread"];
    name.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && !ANYBODY.contains(&w))
}

impl Session {
    /// The conversation in front: the name of the field one writes in there.
    pub fn talks_in(&self) -> Option<String> {
        let app = self.desk.app();
        self.nodes.iter().find(|f| f.edit && !f.toolbar && f.layer.is_none() && risk::writes_to_people(Some(f), &app)).map(|f| f.name.trim().to_string())
    }
    /// What stands last in the conversation in front, and whether the other side wrote it, where the list tells
    /// that: in a chat with one person their name and a time stand over what they wrote, and in the same
    /// column another name over what the person here did.
    pub fn newest(&self) -> Option<(Vec<String>, Option<bool>)> {
        let app = self.desk.app();
        let talk = talks(&self.nodes, &app).into_iter().next()?;
        let last = talk.rows.iter().rev().find(|n| !label(&n.name))?;
        let (at, field, with) = (last.rect?, talk.field.rect?, letters(&talk.field.name));
        let timed = |n: &Node| { let r = n.rect.unwrap(); self.nodes.iter().any(|t| label(&t.name) && t.name.contains(|c: char| c.is_ascii_digit()) && t.rect.is_some_and(|s| s[0] > r[0] && s[0] < r[0] + r[2] + 200. && (s[1] + s[3] / 2. - r[1] - r[3] / 2.).abs() < 10.)) };
        let theirs = |n: &Node| { let l = letters(&n.name); l.chars().count() > 2 && with.contains(&l) };
        let over: Vec<&Node> = self.nodes.iter().filter(|n| !n.toolbar && !n.edit && n.layer.is_none() && !label(&n.name) && n.rect.is_some_and(|r| r[0] > field[0] - 60. && r[0] < field[0] + field[2] && r[1] <= at[1] + 2.)).filter(|n| timed(n)).collect();
        let like = over.iter().filter(|n| theirs(n)).max_by(|a, b| a.rect.unwrap()[1].total_cmp(&b.rect.unwrap()[1]));
        let who = like.and_then(|l| { let r = l.rect.unwrap(); over.iter().filter(|n| { let s = n.rect.unwrap(); n.role == l.role && (s[0] - r[0]).abs() < 3. && (s[3] - r[3]).abs() < 3. }).max_by(|a, b| a.rect.unwrap()[1].total_cmp(&b.rect.unwrap()[1])) });
        let from = who.map_or(at[1] - 30., |w| w.rect.unwrap()[1] - 2.);
        let rows = (0..self.nodes.len()).filter(|&i| { let n = &self.nodes[i]; (who.is_some_and(|w| w.key == n.key) || talk.rows.iter().any(|t| t.key == n.key)) && n.rect.is_some_and(|r| r[1] >= from) }).map(|i| self.row(i)).collect::<Vec<_>>();
        Some((rows[rows.len().saturating_sub(8)..].to_vec(), who.map(|w| theirs(w))))
    }
    /// Is the conversation of this window still the one of that, or can it not be told?
    fn same_talk(&self, was: &[Node], field: Option<&Node>) -> bool {
        let app = self.desk.app();
        let (old, now) = (talks(was, &app), talks(&self.nodes, &app));
        let Some(here) = (match field { Some(f) => now.iter().find(|t| t.field.key == f.key), None => now.first() }) else { return field.is_some() };
        old.iter().find(|t| t.field.name == here.field.name).or_else(|| old.iter().find(|t| t.field.key == here.field.key)).map_or(old.is_empty(), |t| since(&t.rows, &here.rows).is_some())
    }
    /// Before something is written into a conversation, or sent there: is it still the same one? `led`: a step
    /// of ours led somewhere since, so another one is no surprise.
    pub(super) fn keeps_to(&mut self, field: &Node) -> Result<()> {
        if let Some(h) = self.convo.as_ref().filter(|_| !self.led) {
            if !self.same_talk(&h.nodes, Some(field)) {
                if h.watch { return Err("Not written: another conversation is in front now, and the person opened it. Write only wait new: it goes on when the other one is back.".into()); }
                self.convo = None;
                return Err("Not sent: the conversation in front has changed since you wrote, and none of your steps did that. See whose it is now, and open the right one before you write or send anything.".into());
            }
        }
        (self.convo, self.led) = (Some(Convo { nodes: self.nodes.clone(), watch: self.convo.as_ref().is_some_and(|h| h.watch) }), false);
        Ok(())
    }
    pub(super) fn watches(&self) -> bool { self.convo.as_ref().is_some_and(|h| h.watch) }
    /// They asked for something else: another conversation may be meant now.
    pub fn hold_loosely(&mut self) { if let Some(h) = &mut self.convo { h.watch = false; } }
    /// Is the one that is watched out of sight, by no step of ours?
    pub(super) fn strayed(&self) -> bool { !self.led && self.convo.as_ref().is_some_and(|h| h.watch && !self.same_talk(&h.nodes, None)) }
    /// What this task wrote last and is still in its field, although it was meant to go out.
    pub fn unsent(&self) -> bool {
        let app = self.desk.app();
        self.penned.last().is_some_and(|t| self.nodes.iter().any(|f| f.edit && !f.toolbar && still_in(&f.value, t) && risk::writes_to_people(Some(f), &app)))
    }
    /// Did the last step take what was written out of its field?
    pub fn sends_off(&self) -> bool { self.off.is_some() }
    /// Did what the last step took out of its field go out? Many a page shows it a moment later.
    pub fn arrived(&mut self, within: Duration, gate: &dyn Gate) -> Result<bool> {
        let Some(off) = self.off.take() else { return Ok(false) };
        let begun = Instant::now();
        while !off.stands(&self.nodes) {
            if begun.elapsed() >= within || gate.waiting() { return Ok(false); }
            gate.sleep(Duration::from_millis(60))?;
            let Ok(now) = self.sync_instance().and_then(|_| self.read(gate)) else { gate.check()?; return Ok(false) };
            self.adopt(now);
        }
        Ok(true)
    }
    /// Wait until somebody else sends something here, for at most so long.
    pub fn news(&mut self, most: Duration, gate: &dyn Gate) -> Result<News> {
        self.show.status("Waiting for a new message");
        self.show.state("idle");
        // Compared is with what the model has seen, so that nothing is lost that came while it was at work.
        let mut was = std::mem::take(&mut self.shown);
        if was.is_empty() { was = self.nodes.clone(); }
        // What was seen to stand there already is not waited for any more.
        let mut ours = std::mem::take(&mut self.penned);
        ours.retain(|t| times(&was, &letters(t)) <= self.stood.get(t).copied().unwrap_or(0));
        (self.convo, self.led) = (Some(Convo { nodes: was.clone(), watch: true }), false);
        let (mut theirs, begun, mut failing): (Vec<String>, _, _) = (vec![], Instant::now(), None::<Instant>);
        // What came, for how long it is the same, and since when there is anything.
        let mut came: Option<(Vec<String>, Instant, Instant)> = None;
        // How long this conversation was out of sight, and whether it is back with nothing known in it.
        let (mut gone, mut strange) = (false, None::<(Instant, bool)>);
        // Words of the person that stand in the field, and since when they are the same.
        let mut left: Option<(String, Instant, bool)> = None;
        let (now, keys, much) = loop {
            let said = gate.waiting() || gate.murmur();
            if begun.elapsed() >= most { return Ok(News::Nothing); }
            let now = match self.sync_instance().and_then(|_| self.peek(gate)) {
                Ok(now) => { failing = None; now }
                Err(e) => {
                    gate.check()?;
                    if said { self.penned = ours; self.shown = was; return Ok(News::Said(vec![])); }
                    let since = *failing.get_or_insert_with(Instant::now);
                    if since.elapsed() > Duration::from_secs(120) { return Err(e); }
                    gate.sleep(pace(begun.elapsed()))?;
                    continue;
                }
            };
            let app = self.desk.app();
            let (before, here) = (talks(&was, &app), talks(&now, &app));
            // The page was still coming when the model saw it.
            if before.is_empty() && !here.is_empty() { was = now; continue; }
            let busy = now.iter().any(|n| types(&n.name.to_lowercase()));
            let (mut new, mut writes, mut much): (Vec<&Node>, bool, bool) = (vec![], false, false);
            if before.is_empty() { new = listed(&was, &now); }
            else if here.is_empty() { gone = true; }
            for talk in &here {
                let Some(old) = before.iter().find(|t| t.field.name == talk.field.name) else { gone = true; continue };
                if let Some(text) = draft(talk.field, &old.field.value, &ours) {
                    writes = true;
                    if left.as_ref().is_none_or(|l| l.0 != text) { left = Some((text.clone(), Instant::now(), false)); }
                    if theirs.last() != Some(&text) { theirs.push(text); if theirs.len() > 8 { theirs.remove(0); } }
                }
                match since(&old.rows, &talk.rows) {
                    Some(rows) => { (strange, gone) = (None, false); new.extend(from_others(&rows, &talk.rows, &ours, &theirs)); }
                    // Out of sight, or nobody touched anything, and much was said there meanwhile: the end of it is
                    // what counts. Somebody who scrolls or opens another chat makes it look like that too.
                    None if !talk.rows.is_empty() && { let (at, still) = *strange.get_or_insert_with(|| (Instant::now(), self.desk.user_idle().is_some_and(|i| i > Duration::from_millis(2500)))); at.elapsed() > STRANGE && (still || gone && tells_whose(&talk.field.name)) } => { much = true; let rows = &talk.rows[talk.rows.len().saturating_sub(8)..]; new.extend(rows.iter().copied()); }
                    None => {}
                }
            }
            if said {
                let keys: Vec<String> = new.iter().map(|n| n.key.clone()).collect();
                self.penned = ours;
                if keys.is_empty() { self.shown = was; return Ok(News::Said(vec![])); }
                self.adopt(now);
                return Ok(News::Said(self.told_new(&keys, much)));
            }
            if new.is_empty() { came = None; } else {
                let keys: Vec<String> = new.iter().map(|n| format!("{}{}", n.key, n.name)).collect();
                match &mut came { Some((old, since, _)) if *old != keys => (*old, *since) = (keys, Instant::now()), Some(_) => {} None => came = Some((keys, Instant::now(), Instant::now())) }
            }
            if let Some((_, since, first)) = &came {
                // Never over what the person is writing there themselves.
                if !writes && since.elapsed() >= QUIET && (!busy || first.elapsed() >= TYPES) { let keys: Vec<String> = new.iter().map(|n| n.key.clone()).collect(); 
                    self.adopt(now);
                    // The person answered it themselves, from their phone.
                    let answered = !much && self.newest().is_some_and(|n| n.1 == Some(false)) && { let app = self.desk.app(); talks(&self.nodes, &app).iter().any(|t| t.rows.iter().rev().find(|n| !label(&n.name)).is_some_and(|n| keys.contains(&n.key) && !ours.iter().any(|t| ends(&[letters(&n.name)], &letters(t)).is_some()))) };
                    if answered { was = self.nodes.clone(); came = None; continue; }
                    break (self.nodes.clone(), keys, much);
                }
                if let Some((_, at, told)) = left.as_mut().filter(|l| writes && !l.2 && l.1.elapsed() > LEFT) { (*at, *told) = (Instant::now(), true); self.show.status("Something new came. Send or clear what you began to write, then I answer"); }
                gate.sleep(Duration::from_millis(200))?;
            } else { gate.sleep(pace(begun.elapsed()))?; }
        };
        self.convo = Some(Convo { nodes: now, watch: true });
        // They may have worked in that window all the while: that was no reason to stop. What they do from now on is
        // waited for.
        self.last_act = Some(Instant::now());
        Ok(News::Came(self.told_new(&keys, much)))
    }
    fn told_new(&self, keys: &[String], much: bool) -> Vec<String> {
        let rows = keys.iter().filter_map(|k| self.nodes.iter().position(|n| n.key == *k)).map(|i| self.row(i));
        much.then(|| "(So much was said that it cannot be told which of these are new. The last ones:)".to_string()).into_iter().chain(rows).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A chat as a browser lists it: who, when and what, one under the other.
    fn chat(said: &[(&str, &str)]) -> Vec<Node> {
        let mut all = vec![node("nav", "link", "# general", [20., 100., 120., 20.]), node("side", "link", "Ben, 1 unread message", [20., 130., 120., 20.])];
        let mut y = 100.;
        for (i, (who, text)) in said.iter().enumerate() {
            if !who.is_empty() { all.push(node(&format!("n{i}"), "button", who, [240., y, 60., 16.])); all.push(node(&format!("t{i}"), "link", "7:3 PM", [310., y, 40., 14.])); y += 18.; }
            all.push(node(&format!("m{i}{text}"), "text", text, [240., y, 300., 20.]));
            y += 26.;
        }
        all.push(Node { edit: true, value: "Message Ana Moreau".into(), ..node("field", "textarea", "Message to Ana Moreau", [230., 700., 500., 40.]) });
        all
    }
    fn node(key: &str, role: &str, name: &str, rect: [f64; 4]) -> Node { Node { rect: Some(rect), click: role != "text", ..Node::new(key, role, name, "") } }
    const APP: &str = "Firefox — Ana Moreau - Chat";
    fn new(was: &[Node], now: &[Node], ours: &[&str], theirs: &[&str]) -> Vec<String> {
        let own = |t: &[&str]| t.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let (was, now) = (talks(was, APP), talks(now, APP));
        since(&was[0].rows, &now[0].rows).map(|rows| from_others(&rows, &now[0].rows, &own(ours), &own(theirs)).iter().map(|n| n.name.clone()).filter(|n| n != "7:3 PM").collect()).unwrap_or(vec!["another".into()])
    }
    const OLD: &[(&str, &str)] = &[("Ana Moreau", "Are you coming today?"), ("Me", "Sure, see you at five."), ("Ana Moreau", "ok"), ("Me", "Great 🙂")];
    fn and(more: &[(&'static str, &'static str)]) -> Vec<Node> { chat(&[OLD, more].concat()) }
    #[test]
    fn what_somebody_else_sends_is_new() {
        let was = chat(OLD);
        assert!(new(&was, &was, &[], &[]).is_empty());
        assert_eq!(new(&was, &and(&[("Ana Moreau", "Bring the cake please")]), &[], &[]), ["Bring the cake please"]);
        // The same words as before are new all the same, and so are two in a row.
        assert_eq!(new(&was, &and(&[("Ana Moreau", "ok"), ("", "and hurry")]), &[], &[]), ["ok", "and hurry"]);
        // What the task has just sent is not, whether it was seen with it or not.
        assert!(new(&was, &and(&[("Me", "On my way 👍")]), &["On my way :thumbsup:"], &[]).is_empty());
        assert_eq!(new(&was, &and(&[("Me", "On my way"), ("Ana Moreau", "ok")]), &["On my way"], &[]), ["ok"]);
        assert_eq!(new(&was, &and(&[("Me", "On my way"), ("Ana Moreau", "On my way")]), &["On my way"], &[]), ["On my way"]);
        // It came while the answer was being written.
        assert_eq!(new(&was, &and(&[("Ana Moreau", "And who brings the drinks?"), ("Me", "On my way")]), &["On my way"], &[]), ["And who brings the drinks?", "On my way"]);
        // The person answered that themselves.
        assert!(new(&was, &and(&[("Ana Moreau", "And who brings the drinks?"), ("Me", "Ben does")]), &[], &["Ben does"]).is_empty());
        // Part of a message in its own row, as with a link or a name in it.
        assert!(new(&was, &and(&[("Me", "Look at"), ("", "example.com/cake"), ("", "please")]), &["Look at example.com/cake please"], &[]).is_empty());
    }
    #[test]
    fn what_was_written_went_out() {
        let write = |mut v: Vec<Node>, text: &str| { v.last_mut().unwrap().value = text.into(); v };
        let off = |was: &[Node], now: &[Node]| Off::of(was, now).is_some_and(|o| o.stands(now));
        for (text, shown) in [("On my way 👍", "On my way "), ("On my way 👍", "On my way :thumbsup:"), ("ok", "ok"), ("Sure, see you at five.", "Sure, see you at five.")] {
            assert!(off(&write(chat(OLD), text), &and(&[("Me", shown)])), "{text}");
        }
        // In several rows, as with a link in it.
        assert!(off(&write(chat(OLD), "Look at example.com/cake please"), &and(&[("Me", "Look at"), ("", "example.com/cake"), ("", "please")])));
        // It still stands in the field, or it is gone and nowhere to be seen, or the same words stood there before.
        for (was, now) in [(write(chat(OLD), "ok"), write(and(&[("Me", "ok")]), "ok")), (write(chat(OLD), "On my way"), chat(OLD)), (write(chat(OLD), "ok"), chat(OLD))] { assert!(!off(&was, &now)); }
        // Nothing was written: "Message Ana Moreau" is the field's own hint.
        assert!(Off::of(&chat(OLD), &and(&[("Ana Moreau", "Hi")])).is_none());
        // The box for a mail closes, and a line says so. A folder of that name does not.
        let mail = write(chat(OLD), "The cake is on the table in the kitchen");
        let without = |more: Node| { let mut v = chat(OLD); v.pop(); v.push(more); v };
        assert!(off(&mail, &without(node("toast", "text", "Message sent", [20., 700., 100., 20.]))) && off(&mail, &without(node("toast", "text", "Nachricht gesendet", [20., 700., 100., 20.]))));
        for (role, name) in [("link", "Sent mail"), ("text", "Sent"), ("text", "Message could not be sent"), ("text", "Sent 5 min ago"), ("text", "Not sent yet")] { assert!(!off(&mail, &without(node("toast", role, name, [20., 700., 100., 20.]))), "{name}"); }
    }
    #[test]
    fn a_short_answer_that_reads_like_a_time_is_one() {
        let was = chat(OLD);
        for t in ["now", "5 min", "today", "17:30", "👍", "At 5"] { assert_eq!(new(&was, &and(&[("", t)]), &[], &[]).len(), 1, "{t}"); }
        // Where it stands small and beside a name it is a time.
        let mut later = chat(OLD);
        for n in &mut later { if n.name == "7:3 PM" { n.name = "7:3 PM, 2 min ago".into(); } }
        later.insert(8, node("seen", "text", "Seen by Ana", [240., 320., 60., 14.]));
        later.insert(8, node("types", "text", "Ana Moreau is typing…", [240., 340., 90., 20.]));
        assert!(new(&was, &later, &[], &[]).is_empty());
    }
    #[test]
    fn scrolled_or_in_another_chat_nothing_is_new() {
        let long: Vec<(&str, &str)> = vec![("Ana Moreau", "one apple"), ("Me", "two pears"), ("Ana Moreau", "three plums"), ("Me", "four figs"), ("Ana Moreau", "ok"), ("Me", "six dates"), ("Ana Moreau", "seven limes")];
        assert!(new(&chat(&long[2..]), &chat(&long[..5]), &[], &[]).is_empty());
        assert_eq!(new(&chat(&long[..5]), &chat(&long[2..]), &[], &[]), ["six dates", "seven limes"]);
        // One "ok" does not make it the same conversation.
        let other = [("Ben", "Did you send the invoice?"), ("Me", "ok"), ("Ben", "Thanks"), ("Ben", "And the photos?")];
        assert_eq!(new(&chat(&long[2..]), &chat(&other), &[], &[]), ["another"]);
        // "(edited)" behind the last one makes no new one of it.
        assert!(new(&chat(OLD), &chat(&[&OLD[..3], &[("Me", "Great 🙂 (edited)")]].concat()), &[], &[]).is_empty());
    }
    #[test]
    fn what_a_row_only_labels() {
        for t in ["7:31 PM", "2 min ago", "Today", "Yesterday at 10:15", "Seen", "Seen by Ana", "Delivered", "Ana is typing…", "Several people are typing", "typing...", "New", "3 new messages", "December 25th", "·", "Fri 14:02", "5m", "Last seen today at 7:12", "(edited)", "just now"] { assert!(label(t), "{t}"); }
        for t in ["ok", "On my way", "See you at 5", "👍", "I am typing the letter now, give me ten minutes please", "No", "I read it", "who is new here?", "Ana", "5 apples"] { assert!(!label(t), "{t}"); }
    }
    #[test]
    fn a_mail_that_comes_is_new_and_a_scrolled_list_is_not() {
        let mails = |names: &[&str], y: f64| names.iter().enumerate().map(|(i, n)| node(&format!("{n}{i}"), "row", n, [200., y + 40. * i as f64, 600., 38.])).collect::<Vec<_>>();
        let names = |v: Vec<&Node>| v.iter().map(|n| n.name.clone()).collect::<Vec<_>>();
        let was = mails(&["Bank, your statement, 9:15", "Ana Moreau, photos, 8:02", "Shop, 20 percent off, Friday", "Ben, invoice, Friday"], 100.);
        assert_eq!(names(listed(&was, &mails(&["Ana Moreau, dinner tonight?, 9:40", "Bank, your statement, 9:15", "Ana Moreau, photos, 8:02", "Shop, 20 percent off, Friday"], 100.))), ["Ana Moreau, dinner tonight?, 9:40"]);
        assert!(listed(&was, &was).is_empty());
        assert!(listed(&was, &mails(&["Shop, 20 percent off, Friday", "Ben, invoice, Friday", "Club, the new season, Monday", "Ana Moreau, hello, Monday"], 100.)).is_empty());
        assert!(listed(&was, &mails(&["Settings", "Account", "Themes", "Labels"], 100.)).is_empty());
    }
    #[test]
    fn a_draft_of_the_person_is_known() {
        let field = |value: &str| Node { edit: true, value: value.into(), ..node("f", "textarea", "Message to Ana Moreau", [0., 0., 10., 10.]) };
        for v in ["", "Message Ana Moreau", "Message to Ana Moreau", "On my way"] { assert_eq!(draft(&field(v), "Message Ana Moreau", &["On my way 🙂".into()]), None, "{v}"); }
        assert_eq!(draft(&field("I will be"), "", &["On my way".into()]).as_deref(), Some("I will be"));
    }
}
