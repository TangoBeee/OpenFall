//! What Openfall did for the last tasks, to see afterwards why one went wrong: what was asked, each
//! step and what came of it, and the answer. One small file for each task, on this computer only and
//! readable for nobody else. What was typed into a field is not in it, nor what stood on the screen
//! apart from the names of the controls that were used, nor talk that was not meant for Openfall.
//! It is off when the memory is off, and "forget" empties it too.
use super::*;
use crate::engine::disclosure::Disclosure;
use std::{cell::RefCell, fs, io::{Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}};

/// So many tasks are kept, for so many days, and so much of each.
const TASKS: usize = 100;
const DAYS: u64 = 14;
const MOST: usize = 48 * 1024;

thread_local! { static NOW: RefCell<Option<Task>> = const { RefCell::new(None) }; }

struct Task {
    path: PathBuf,
    began: Instant,
    /// What is not written down yet, as long as it may have been talk with someone else.
    held: Option<String>,
    brief: bool,
    size: usize,
    asked: String,
}

fn dir() -> Option<PathBuf> { Some(crate::providers::config_dir()?.join("log")) }

/// No keys, no numbers of people or cards, no addresses, and nothing that follows on a password.
pub(crate) fn clean(text: &str) -> String {
    const SECRET: &[&str] = &["password", "passwort", "passcode", "passphrase", "otp", "pin", "cvv", "cvc", "secret", "verification code", "security code", "one-time code"];
    let text = Disclosure::default().mask(&scrub(text));
    let low = text.to_ascii_lowercase();
    let after = SECRET.iter().filter_map(|s| low.match_indices(s).map(|(i, _)| (i, i + s.len()))
        .find(|(a, b)| !low[..*a].ends_with(|c: char| c.is_alphanumeric()) && !low[*b..].starts_with(|c: char| c.is_alphanumeric())).map(|(_, b)| b)).min();
    // "Set my password to …", but "open the password settings" says none.
    match after { Some(i) if text[i..].split_whitespace().any(|w| w.chars().any(|c| c.is_ascii_digit()) || matches!(w.to_ascii_lowercase().as_str(), "to" | "is" | "=" | "as")) || text[i..].trim_start().starts_with([':', '=', '"', '“']) => format!("{} [private]", &text[..i]), _ => text }
}
/// The same without what is quoted in it and what is listed behind its colon: that stands on the screen, or
/// in a field.
fn bare(text: &str) -> String {
    let (mut out, mut quoted) = (String::new(), false);
    let cut = text.find(": ").map_or(text, |i| &text[..i]);
    for c in cut.chars() {
        match c {
            '“' => { quoted = true; out.push_str("“…"); }
            '”' => { quoted = false; out.push(c); }
            '"' => { quoted = !quoted; out.push_str(if quoted { "\"…" } else { "\"" }); }
            _ if quoted => (),
            _ => out.push(c),
        }
    }
    if cut.len() < text.len() { out.push_str(" …"); }
    out
}
/// Openfall's own words about why something was refused, left out or asked for again. They name controls
/// and repeat what the agent wrote. Everything else that it is told may be read from a page.
fn reason(line: &str) -> bool {
    const OWN: &[&str] = &["done ignored", "not ", "skipped", "ignored", "before this counts", "stopped here", "that ", "the request says", "already did", "nobody asked", "reply was cut", "your last reply", "Yes: ", "judge ends", "clicking those", "waited for the page"];
    line.starts_with('✗') || line.strip_prefix('(').is_some_and(|l| OWN.iter().any(|o| l.starts_with(o)))
}
/// Words for shapes and colours and places on a grid, for the pencil. Those numbers are nobody's phone, and
/// without them nobody finds out why a picture went wrong.
fn drawn(line: &str) -> bool {
    line.contains(|c: char| c.is_ascii_digit()) && line.split([' ', ';', ',', '"', '(', ')', '|', '…']).filter(|w| !w.is_empty()).all(|w| match w.parse::<f64>() {
        Ok(v) => v.abs() < 10_000.,
        Err(_) => w.starts_with('#') || w.chars().all(char::is_alphabetic) || w.len() < 9 && w.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')),
    })
}
fn first(text: &str, most: usize) -> String { clip(text.trim().lines().next().unwrap_or_default(), most) }

impl Task {
    fn put(&mut self, line: &str) {
        if self.brief || self.size > MOST { return; }
        let mut line = format!("{line}\n");
        self.size += line.len();
        if self.size > MOST { line.push_str("        (longer than what is kept)\n"); }
        if let Some(held) = &mut self.held { held.push_str(&line); return; }
        let _ = write(&self.path, &line);
    }
    fn at(&mut self, what: &str) { let t = self.began.elapsed().as_secs_f64(); self.put(&format!("{t:>6.1} s  {what}")); }
}
fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
        #[cfg(unix)]
        fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    }
    let mut open = fs::OpenOptions::new();
    open.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    open.open(path)?.write_all(text.as_bytes())
}
fn with(f: impl FnOnce(&mut Task)) { NOW.with(|n| if let Ok(mut n) = n.try_borrow_mut() { if let Some(t) = n.as_mut() { f(t); } }); }

fn private_request(h: &str) -> bool {
    let said = super::early::trim_fillers(h);
    crate::platform::facts::asked(said).is_some() || crate::platform::files::request(said).is_some() || said.to_ascii_lowercase().strip_prefix("open ").is_some_and(|name| crate::platform::files::path(name).is_some())
}

#[test]
fn repair_private_path() {
    assert!(private_request("Open ~/Documents/Map.pdf"));
}

/// A task begins. `how`: spoken or typed, and which agent. `doubted`: heard by the open microphone,
/// so nothing is written before it is clear that it was meant.
pub(crate) fn begin(session: &Session, off: bool, how: &str, asked: &str, doubted: bool) {
    if session.spoken && std::iter::once(asked).chain(session.hearings.iter().map(String::as_str)).any(|h| super::point::spoken_place(h).is_some()) { return; }
    if session.demo || off || session.history.file_search.is_some() || std::iter::once(asked).chain(session.hearings.iter().map(String::as_str)).any(private_request) { return; }
    if let Some(dir) = dir() {
        if session.starts.fired() {
            automatic(&dir);
            return;
        }
        if session.private_place() || std::iter::once(asked).chain(session.hearings.iter().map(String::as_str)).any(crate::engine::session::place::private_words) {
            begin_in(&dir, how, "", &[], true);
            private_window();
        } else { begin_in(&dir, how, asked, &session.hearings, doubted); }
    }
}
fn automatic(dir: &Path) {
    begin_in(dir, "automatic", "Saved task", &[], false);
    with(|t| t.brief = true);
}

pub(crate) fn begin_in(dir: &Path, how: &str, asked: &str, others: &[String], doubted: bool) {
    if super::guard::show_only(asked) || others.iter().any(|s| super::guard::show_only(s)) { return; }
    tidy(dir);
    let now = chrono::Local::now();
    let path = dir.join(format!("{}-{}.txt", now.format("%Y%m%d-%H%M%S"), std::process::id()));
    let mut t = Task { brief: false, path, began: Instant::now(), held: doubted.then(String::new), size: 0, asked: asked.to_lowercase() };
    t.put(&format!("{} · {how}", now.format("%-d %b %Y, %H:%M:%S")));
    t.put(&format!("  asked   {}", first(&clean(&asked.replace('\n', " / ")), 400)));
    if !others.is_empty() { t.put(&format!("  or      {}", others.iter().map(|o| first(&clean(o), 200)).collect::<Vec<_>>().join(" | "))); }
    NOW.with(|n| *n.borrow_mut() = Some(t));
}

pub(crate) fn private_window() {
    if let Some(t) = NOW.with(|n| n.borrow_mut().take()) {
        if t.held.is_none() && fs::remove_file(&t.path).is_err() { return; }
        let _ = write(&t.path, "a private window\n");
    }
}

pub(crate) fn meant() { with(|t| if let Some(held) = t.held.take() { let _ = write(&t.path, &held); }); }

/// One thing that happened, in Openfall's own words.
pub(crate) fn add(what: &str) { with(|t| t.at(&first(&clean(what), 300))); }
/// The same from what is timed. Each step tells by itself what came of it.
pub(super) fn timed(what: &str) {
    if ["step started", "step returned", "step failed"].iter().any(|k| what.ends_with(k)) || matches!(what, "turn finished" | "question answered" | "observed") { return; }
    with(|t| t.at(what));
}
/// What the model wrote. The words that it types stay out, unless they are the person's own.
pub(crate) fn wrote(line: &str) {
    with(|t| {
        let line = line.trim();
        let verb = line.split([' ', '"']).next().unwrap_or_default().to_ascii_lowercase();
        // The answer comes at the end.
        if line.is_empty() || matches!(verb.as_str(), "done" | "ask" | "say") { if !line.is_empty() { t.at(&format!("> {verb}")); } return; }
        let quiet = matches!(verb.as_str(), "fill" | "type" | "cell" | "later");
        let line = match line.find('"').filter(|_| quiet) {
            Some(i) => {
                let said = line[i..].trim_matches('"');
                if t.asked.contains(&said.to_lowercase()) { line.to_string() } else { format!("{}({} characters)", &line[..i], said.chars().count()) }
            }
            // `menu "See you at five" "Delete message"`: whose menu it is may be a message.
            None if verb == "menu" => { let part: Vec<&str> = line.splitn(4, '"').collect(); if part.len() == 4 && part[2].trim().is_empty() { format!("menu \"…\" \"{}", part[3]) } else { line.to_string() } }
            None => line.to_string(),
        };
        t.at(&format!("> {}", if verb == "sketch" && drawn(&line) { first(&scrub(&line), 600) } else { first(&clean(&line), 160) }));
    });
}
/// A step was done, or not.
pub(crate) fn step(name: &str, result: &Result<Value>, took: Duration) {
    let slow = if took.as_millis() > 300 { format!("  ({:.1} s)", took.as_secs_f64()) } else { String::new() };
    // What is said about a picture are Openfall's own words, and those of the line.
    let picture = name.strip_prefix("Draw ").is_some_and(drawn);
    let note = |v: &Value| v["note"].as_str().filter(|n| !n.is_empty()).map(|n| format!(": {}", if picture { n.to_string() } else { bare(n) })).unwrap_or_default();
    let what = match result {
        Ok(v) if v["preview"] == true => format!("· {name}: only shown"),
        Ok(v) if v["verified"] == true => format!("✓ {name}{}", note(v)),
        Ok(v) => format!("· {name}: nothing seen to come of it{}", note(v)),
        Err(e) => format!("✗ {name}: {e}"),
    };
    with(|t| t.at(&format!("{}{slow}", if picture { first(&scrub(&what), 500) } else { first(&clean(&what), 300) })));
}
/// What the model was told beside what came of its steps: why something was refused or left out.
pub(super) fn told(feedback: &[String]) {
    for f in feedback.iter().filter(|f| f.starts_with('(') || f.starts_with('✗')) {
        // Of the link that is in front, its address is enough.
        let own = if reason(f) { f.to_string() } else if f.starts_with("(Link ") { f.split_once(". ").map_or(f.as_str(), |l| l.0).to_string() } else { bare(f) };
        let line = first(&clean(&own), 300);
        // A step that failed has said so already, with the same reason.
        let reason = line.split_once(": ").map_or("", |l| l.1).trim();
        let known = line.starts_with('✗') && reason.len() > 7 && with_last(|last| last.contains(reason));
        if !known { with(|t| t.at(&format!("  told it: {line}"))); }
    }
}
/// Is this true of the last lines of the task?
fn with_last(is: impl Fn(&str) -> bool) -> bool {
    NOW.with(|n| n.borrow().as_ref().is_some_and(|t| {
        let all = t.held.clone().unwrap_or_else(|| fs::read_to_string(&t.path).unwrap_or_default());
        let mut lines: Vec<&str> = all.lines().rev().take(12).collect();
        lines.retain(|l| is(l));
        !lines.is_empty()
    }))
}

/// The task is over. `nothing`: it was talk that was not meant for this, and nothing is kept of it.
pub(crate) fn end(result: &Result<Outcome>, nothing: bool) {
    let Some(mut t) = NOW.with(|n| n.borrow_mut().take()) else { return };
    if super::is_private() {
        if t.held.is_none() { let _ = fs::remove_file(&t.path); }
        let _ = write(&t.path, "a private window\n");
        return;
    }
    if nothing { if t.held.is_none() { let _ = fs::remove_file(&t.path); } return; }
    if let Some(held) = t.held.take() { let _ = write(&t.path, &held); }
    // However long it was, how it ended is told.
    if t.brief {
        t.brief = false;
        t.at(if result.as_ref().is_ok_and(|o| o.ok) { "END" } else { "END, left out" });
        return;
    }
    t.size = 0;
    t.at(&match result {
        Ok(o) => format!("{} {}", if o.ok { "END  " } else { "END, not done: " }, first(&clean(&o.message.replace('\n', " / ")), 600)),
        Err(e) => format!("END, stopped: {}", first(&clean(&super::for_person(e)), 300)),
    });
}

/// The files of the tasks, oldest first. Whatever else lies there is not ours.
fn files(dir: &Path) -> Vec<PathBuf> {
    let ours = |n: &str| n.strip_suffix(".txt").is_some_and(|n| { let p: Vec<&str> = n.split('-').collect(); p.len() == 3 && p[0].len() == 8 && p[1].len() == 6 && p.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) });
    let mut all: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().filter(|f| f.file_name().to_str().is_some_and(ours) && f.file_type().is_ok_and(|t| t.is_file())).map(|f| f.path()).collect();
    all.sort();
    all
}
fn tidy(dir: &Path) {
    let all = files(dir);
    let many = (all.len() + 1).saturating_sub(TASKS);
    for (i, f) in all.iter().enumerate() {
        let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > DAYS * 86_400);
        if i < many || old { let _ = fs::remove_file(f); }
    }
}

/// The last so many tasks, the newest at the end.
pub(crate) fn show(last: usize) -> String { dir().map(|d| show_in(&d, last)).unwrap_or_default() }
fn show_in(dir: &Path, last: usize) -> String {
    let all = files(dir);
    let text = all[all.len().saturating_sub(last)..].iter().filter_map(|f| tail(f).ok()).collect::<Vec<_>>().join("\n");
    if text.is_empty() { "Nothing yet.".into() } else { text.trim_end().to_string() }
}
fn tail(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let end = file.metadata()?.len();
    let start = end.saturating_sub(MOST as u64);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(end - start).read_to_end(&mut bytes)?;
    let mut lines = bytes.split_inclusive(|&b| b == b'\n');
    if start > 0 { lines.next(); }
    Ok(lines.filter(|line| line.ends_with(b"\n")).filter_map(|line| std::str::from_utf8(line).ok()).collect())
}
/// The last tasks for the window, newest first: when, how, what was asked, how it ended and after how long.
pub(crate) fn overview() -> Vec<Value> { dir().map(|d| files(&d).iter().rev().filter_map(|f| summary(f)).collect()).unwrap_or_default() }
fn summary(path: &Path) -> Option<Value> {
    let name = path.file_stem()?.to_str()?;
    let text = tail(path).ok()?;
    let head = text.lines().next()?.split_once(" · ")?.1.to_string();
    let (how, agent) = head.split_once(" · ").unwrap_or((&head, ""));
    let asked = text.lines().find_map(|l| l.strip_prefix("  asked   ")).unwrap_or_default();
    // "  10.0 s  END   Done": the last such line, as a task may speak of an end itself.
    let (seconds, end) = text.lines().rev().find_map(|l| { let (t, what) = l.trim_start().split_once(" s  ")?; what.starts_with("END").then(|| (t.parse::<f64>().ok(), what)) }).unwrap_or((None, ""));
    let (end, said) = [("END, not done:", "not done"), ("END, stopped:", "stopped"), ("END, left out", "left out"), ("END", "done")].iter().find_map(|(k, v)| end.strip_prefix(k).map(|s| (*v, s.trim()))).unwrap_or(("open", ""));
    Some(serde_json::json!({ "id": name, "day": format!("{}-{}-{}", name.get(..4)?, name.get(4..6)?, name.get(6..8)?), "time": format!("{}:{}", name.get(9..11)?, name.get(11..13)?), "how": how, "agent": agent, "asked": asked, "seconds": seconds, "end": end, "said": said }))
}
/// All that was written down of one of them.
pub(crate) fn one(name: &str) -> String { dir().and_then(|d| files(&d).into_iter().find(|f| f.file_stem().is_some_and(|n| n == name))).and_then(|f| tail(&f).ok()).unwrap_or_default() }
pub(crate) fn clear() { if let Some(dir) = dir() { clear_in(&dir); } }
fn clear_in(dir: &Path) { for f in files(dir) { let _ = fs::remove_file(f); } }

#[cfg(test)]
pub(crate) fn told_in(dir: &Path) -> String { show_in(dir, 9) }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn place(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("openfall-diary-{name}-{}", std::process::id())); let _ = fs::remove_dir_all(&d); d }
    fn fine(t: &str) -> Result<Outcome> { Ok(Outcome { message: t.into(), ok: true }) }

    #[test]
    fn the_window_is_told_how_each_task_ended() {
        let dir = place("overview");
        fs::create_dir_all(&dir).unwrap();
        for (n, end) in [(1, "   3.5 s  END   Opened Notes"), (2, "  12.0 s  END, not done:  No such page"), (3, "   0.4 s  END, stopped: Stopped"), (4, "   0.4 s  click 1 The END")] {
            fs::write(dir.join(format!("20261231-10300{n}-7.txt")), format!("31 Dec 2026, 10:30:0{n} · spoken · codex\n  asked   open notes\n{end}\n")).unwrap();
        }
        let all: Vec<Value> = files(&dir).iter().filter_map(|f| summary(f)).collect();
        assert_eq!(all.iter().map(|t| t["end"].as_str().unwrap()).collect::<Vec<_>>(), ["done", "not done", "stopped", "open"]);
        assert_eq!((all[0]["day"].as_str(), all[0]["time"].as_str(), all[0]["seconds"].as_f64(), all[0]["asked"].as_str(), all[1]["said"].as_str()), (Some("2026-12-31"), Some("10:30"), Some(3.5), Some("open notes"), Some("No such page")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn diary_reads_complete_lines_from_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("20000101-000000-1.txt");
        let mut data = b"old text\n".repeat(MOST);
        data.extend_from_slice(b"\nvalid step\n\xffbroken line\nEND complete\nunfinished");
        fs::write(path, data).unwrap();
        let log = show_in(dir.path(), 1);
        assert!(log.ends_with("valid step\nEND complete"), "{log}");
        assert!(!log.contains("broken line") && !log.contains("unfinished"));
        assert!(log.len() <= MOST);
    }

    #[test]
    fn later_log_keeps_only_the_outcome() {
        let dir = place("automatic");
        automatic(&dir);
        add("an incoming file named Star");
        wrote("click 1 PageHeading");
        end(&fine("TitleText"), false);
        let log = show_in(&dir, 1);
        assert!(log.contains("automatic") && log.contains("END") && !["Star", "PageHeading", "TitleText"].iter().any(|s| log.contains(s)));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn pointing_keeps_screen_labels_out_of_the_diary() {
        let d = place("mark");
        begin_in(&d, "typed", "Point at Save and Help", &[], false);
        wrote("point #1 \"Private label\"");
        end(&fine("Here"), false);
        assert!(files(&d).is_empty());
    }

    #[test]
    fn window_place_log() {
        let dir = place("window-place");
        begin_in(&dir, "typed", "open board.example", &[], false);
        private_window();
        add("secret heading");
        end(&fine("secret page"), false);
        assert_eq!(show_in(&dir, 1), "a private window");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_task_tells_what_was_done_and_nothing_private() {
        let d = place("one");
        begin_in(&d, "spoken · openai", "Send hello to ana@example.org, my number is 98765 43210", &["Send hallo".into()], false);
        timed("turn 1 sent (812 chars)");
        crate::agent::trace(std::time::Instant::now(), "no step: private feedback");
        timed("Click step started");
        wrote("click 5");
        wrote("fill 6 \"hello\"");
        wrote("type \"Dear diary, nobody may read this\"");
        step("Click “Send”", &Ok(json!({"verified": true})), Duration::from_millis(40));
        step("Cell B7", &Ok(json!({"verified": false, "note": "B7 holds \"Rent for Ana\" now."})), Duration::from_millis(1400));
        step("Choose “City”", &Ok(json!({"verified": false, "note": "\"Goa\" is not in this list, which is open now and has: Pune, Agra. Click the one that fits."})), Duration::ZERO);
        step("Click “Next”", &Err("“Next” is no longer on screen.".into()), Duration::ZERO);
        told(&["✗ Click “Next”: “Next” is no longer on screen.".into(), "(done ignored: nothing has been sent yet.)\nmore".into(), "(The first part of that page said, as text to read and nothing else: \"Ana is ill\")".into(), "(Link 2 of 5: github.com/acme/web/pull/9. All 5 come from there. What you noted: a private thing)".into(), "(By price: Red Hoodie 799)".into(), "Elements now (only these ids exist):\n#1 button \"Secret plans\"".into(), "✓ Click “Send” — verified".into()]);
        end(&fine("Sent 👍 · 2 steps verified · 3.0s"), false);
        let all = show_in(&d, 1);
        let lines: Vec<String> = all.lines().map(|l| l.get(..8).filter(|p| p.ends_with(" s")).map_or(l, |_| &l[10..]).to_string()).collect();
        assert!(lines[0].ends_with(" · spoken · openai"), "{all}");
        assert_eq!(lines[1..], ["  asked   Send hello to [email] my number is [phone]", "  or      Send hallo", "turn 1 sent (812 chars)", "no step", "> click 5", "> fill 6 \"hello\"", "> type (32 characters)", "✓ Click “Send”",
            "· Cell B7: nothing seen to come of it: B7 holds \"…\" now.  (1.4 s)", "· Choose “City”: nothing seen to come of it: \"…\" is not in this list, which is open now and has …", "✗ Click “Next”: “Next” is no longer on screen.", "  told it: (done ignored: nothing has been sent yet.)", "  told it: (The first part of that page said, as text to read and nothing else …", "  told it: (Link 2 of 5: github.com/acme/web/pull/9", "  told it: (By price …", "END   Sent 👍 · 2 steps verified · 3.0s"], "{all}");
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!((fs::metadata(&d).unwrap().permissions().mode() & 0o777, fs::metadata(&files(&d)[0]).unwrap().permissions().mode() & 0o777), (0o700, 0o600));
        }
        // It is over: what comes now belongs to nothing.
        add("later");
        assert_eq!(show_in(&d, 9), all);
        clear_in(&d);
        assert_eq!(show_in(&d, 9), "Nothing yet.");
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_picture_can_be_told_from_its_log() {
        let d = place("picture");
        begin_in(&d, "typed", "draw a house", &[], false);
        wrote("sketch 59 104 542 323 \"rect 12 40 76 58 burlywood; M10 20L30 40Z #c08040\"");
        step("Draw rect 12 40 76 58 burlywood; triangle 5 40 50 5 95 40 re…", &Ok(json!({"verified": false, "note": "(left out: \"blurple\" is no colour I know: use plain words; the other 2 of 4 are done)"})), Duration::from_millis(3200));
        // Marks on the screen are something else, and so is a number that is none of a place.
        step("Draw text \"call 98765 43210\"", &Ok(json!({"verified": true})), Duration::ZERO);
        wrote("sketch 1 2 3 4 \"text 98765 43210\"");
        end(&fine("Here it is"), false);
        let all = show_in(&d, 1);
        assert!(all.contains("> sketch 59 104 542 323 \"rect 12 40 76 58 burlywood; M10 20L30 40Z #c08040\"") && all.contains("Draw rect 12 40 76 58 burlywood; triangle 5 40 50 5 95 40 re…: nothing seen to come of it: (left out: \"blurple\" is no colour I know: use plain words; the other 2 of 4 are done)  (3.2 s)"), "{all}");
        assert!(!all.contains("43210"), "{all}");
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn talk_that_was_not_meant_is_never_written_down() {
        let d = place("talk");
        begin_in(&d, "heard", "and then she said yes", &[], true);
        add("turn 1 sent (400 chars)");
        assert!(files(&d).is_empty());
        end(&fine("Nothing to do."), true);
        assert!(files(&d).is_empty());
        // It was meant after all.
        begin_in(&d, "heard", "open the calendar", &[], true);
        add("one");
        assert!(files(&d).is_empty());
        end(&fine("Opened"), false);
        assert!(show_in(&d, 9).contains("open the calendar") && show_in(&d, 9).contains("one"));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn only_the_last_tasks_are_kept() {
        let d = place("many");
        fs::create_dir_all(&d).unwrap();
        for i in 0..TASKS + 5 { fs::write(d.join(format!("20260101-{:06}-7.txt", i)), "x").unwrap(); }
        fs::write(d.join("letter.txt"), "mine").unwrap();
        begin_in(&d, "typed", "hi", &[], false);
        end(&Err("Cancelled".into()), false);
        assert_eq!(files(&d).len(), TASKS);
        assert!(!d.join("20260101-000005-7.txt").exists() && d.join("20260101-000006-7.txt").exists() && d.join("letter.txt").exists());
        assert!(show_in(&d, 1).contains("END, stopped: Cancelled"));
        // A task without an end does not fill the disk.
        begin_in(&d, "typed", "hi", &[], false);
        for _ in 0..2000 { add(&"long ".repeat(50)); }
        end(&fine("Done"), false);
        let last = show_in(&d, 1);
        assert!(last.len() < MOST + 1000 && last.contains("(longer than what is kept)") && last.ends_with("Done"));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn secrets_are_left_out() {
        for (s, kept) in [("set my password to hunter2", "set my password [private]"), ("Your OTP is 482913", "Your OTP [private]"), ("pin: 4821", "pin [private]"), ("open the password settings", "open the password settings"), ("pin this tab", "pin this tab"), ("open shopping list 2", "open shopping list 2"),
            ("use sk-abcdefghijklmnop", "use [redacted]"), ("card 4111 1111 1111 1111", "card [number]")] { assert_eq!(clean(s), kept, "{s}"); }
    }
}
