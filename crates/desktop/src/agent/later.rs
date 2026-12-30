//! What is to be done later: "after 5 hours send hi to Ana", "every day at 9 open the news", "remind me
//! at 6 to call mum". When that is, is told from the words by code. It is kept in one private file on
//! this computer, and the bar starts it when its time has come. Where a time may as well belong to the
//! task itself ("tell Ana to come at 5") nobody guesses: the model tells, with the words of the person.
mod events;
pub use events::*;
pub(crate) mod window_watch;
pub use window_watch::*;
use super::early::{trim_fillers, LOOK};
use super::guard::DO;
use crate::net::live::Here;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveTime, TimeZone, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Where it was asked, for a task that speaks of "this" or "here".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place { pub app: String, #[serde(default)] pub window: String, #[serde(default, skip_serializing_if = "Option::is_none")] pub url: Option<String> }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Every { Secs(i64), Day, Weekdays, Week }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<Event>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    recent: Vec<i64>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    spoken: bool,
    /// The next piece of the job (see `job`). It stays until the job is over or paused.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub job: bool,
    /// True while a piece is running on a lease, false while waiting between looks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) leased: bool,
    /// Seconds since 1970.
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<Every>,
    pub text: String,
    /// Only to be told, not done.
    #[serde(default)]
    pub remind: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct When { pub at: DateTime<Local>, pub every: Option<Every> }

/// So many can wait at a time, and so long may one be.
const MOST: usize = 50;
const LONG: usize = 600;
/// Repeated more often than that, it would never be done with it.
const SOONEST: i64 = 300;

// ---- The time in the words.

struct Word { low: String, from: usize, to: usize }
fn words(text: &str) -> Vec<Word> {
    let mut out = vec![];
    let mut from = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (c.is_whitespace(), from) {
            (false, None) => from = Some(i),
            (true, Some(f)) => {
                let raw = &text[f..i];
                let low = raw.to_lowercase().trim_matches(|c: char| !c.is_alphanumeric()).replace("a.m", "am").replace("p.m", "pm").replace('’', "'");
                out.push(Word { low, from: f, to: i });
                from = None;
            }
            _ => {}
        }
    }
    out
}
fn amount(w: &str) -> Option<f64> {
    const SAID: &[(&str, f64)] = &[("a", 1.), ("an", 1.), ("one", 1.), ("two", 2.), ("three", 3.), ("four", 4.), ("five", 5.), ("six", 6.), ("seven", 7.), ("eight", 8.), ("nine", 9.), ("ten", 10.), ("eleven", 11.), ("twelve", 12.), ("fifteen", 15.), ("twenty", 20.), ("twenty-five", 25.), ("thirty", 30.), ("forty", 40.), ("forty-five", 45.), ("fifty", 50.), ("sixty", 60.), ("ninety", 90.),
        ("ek", 1.), ("do", 2.), ("teen", 3.), ("char", 4.), ("paanch", 5.), ("panch", 5.), ("das", 10.), ("aadhe", 0.5), ("half", 0.5)];
    SAID.iter().find(|s| s.0 == w).map(|s| s.1).or_else(|| w.starts_with(|c: char| c.is_ascii_digit()).then(|| w.parse().ok()).flatten()).filter(|n| (0. ..=1000.).contains(n))
}
fn unit(w: &str) -> Option<i64> {
    Some(match w {
        "second" | "seconds" | "sec" | "secs" | "s" => 1,
        "minute" | "minutes" | "min" | "mins" | "m" | "minat" => 60,
        "hour" | "hours" | "hr" | "hrs" | "h" | "ghanta" | "ghante" | "ghanto" => 3600,
        "day" | "days" | "din" | "dino" => 86400,
        "week" | "weeks" | "hafte" | "hafta" => 604800,
        _ => return None,
    })
}
/// "5 hours", "an hour and a half", "2 hours 30 minutes", "half an hour", "90min": seconds, and words used.
fn span(w: &[Word], i: usize) -> Option<(i64, usize)> {
    let at = |k: usize| w.get(k).map_or("", |w| w.low.as_str());
    let one = |k: usize| -> Option<(f64, i64, usize)> {
        if at(k) == "half" && matches!(at(k + 1), "an" | "a") { return Some((0.5, unit(at(k + 2))?, 3)); }
        if at(k) == "a" && at(k + 1) == "couple" { let of = usize::from(at(k + 2) == "of"); return Some((2., unit(at(k + 2 + of))?, 3 + of)); }
        if let Some(n) = amount(at(k)) {
            if at(k + 1) == "and" && at(k + 2) == "a" && at(k + 3) == "half" { return Some((n + 0.5, unit(at(k + 4))?, 5)); }
            return Some((n, unit(at(k + 1))?, 2));
        }
        let cut = at(k).find(|c: char| c.is_alphabetic()).filter(|c| *c > 0)?;
        let (n, u) = at(k).split_at(cut);
        Some((n.parse().ok()?, unit(u)?, 1))
    };
    let (n, u, mut used) = one(i)?;
    let mut secs = n * u as f64;
    if at(i + used) == "and" && at(i + used + 1) == "a" && at(i + used + 2) == "half" { secs += u as f64 / 2.; used += 3; }
    else {
        let and = usize::from(at(i + used) == "and");
        if let Some((n, less, more)) = one(i + used + and).filter(|o| o.1 < u) { secs += n * less as f64; used += and + more; }
    }
    (secs >= 1.).then_some((secs as i64, used))
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Day { In(i64), On(Weekday), /** A day of a month, that of the next time it comes. */ Date(Option<u32>, u32), NextWeek }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Half { Am, Pm, Late }
#[derive(Default, Clone, Copy, Debug)]
struct Clock { day: Option<Day>, time: Option<(u32, u32, bool)>, half: Option<Half>, plain: Option<(u32, u32)> }
fn weekday(w: &str) -> Option<Weekday> {
    Some(match w.trim_end_matches("day").trim_end_matches("days") { "mon" => Weekday::Mon, "tues" | "tue" => Weekday::Tue, "wednes" | "wed" => Weekday::Wed, "thurs" | "thu" => Weekday::Thu, "fri" => Weekday::Fri, "satur" => Weekday::Sat, "sun" if w != "sun" => Weekday::Sun, _ => return None })
}
/// "31st": 31.
fn ordinal(w: &str) -> Option<u32> {
    ["st", "nd", "rd", "th"].iter().find_map(|e| w.strip_suffix(e)).and_then(|n| n.parse().ok()).filter(|n| (1..=31).contains(n))
}
fn month(w: &str) -> Option<u32> {
    Some(match w { "january" | "jan" => 1, "february" | "feb" => 2, "march" => 3, "april" | "apr" => 4, "may" => 5, "june" | "jun" => 6, "july" | "jul" => 7, "august" | "aug" => 8, "september" | "sept" | "sep" => 9, "october" | "oct" => 10, "november" | "nov" => 11, "december" | "dec" => 12, _ => return None })
}
/// "January 2nd", "the 2nd of January", "2 January", "on the 31st"; and words used, from `k`.
fn date(w: &[Word], k: usize) -> Option<(Day, usize)> {
    let at = |k: usize| w.get(k).map_or("", |w| w.low.as_str());
    let on = usize::from(at(k) == "on");
    let the = usize::from(at(k + on) == "the");
    let j = k + on + the;
    let number = |w: &str| ordinal(w).or_else(|| w.parse().ok().filter(|n| (1..=31).contains(n)));
    // With a year it may be one long ago.
    let year = |k: usize| at(k).len() == 4 && at(k).parse::<u32>().is_ok();
    if let (Some(m), Some(d)) = (month(at(j)), number(at(j + 1))) { return (!year(j + 2)).then_some((Day::Date(Some(m), d), j + 2 - k)); }
    let d = number(at(j))?;
    let of = usize::from(at(j + 1) == "of");
    if let Some(m) = month(at(j + 1 + of)) { return (!year(j + 2 + of)).then_some((Day::Date(Some(m), d), j + 2 + of - k)); }
    // "Click on the 2nd" and "on the 2nd page" are no days.
    (on + the == 2 && ordinal(at(j)).is_some() && matches!(at(j + 1), "" | "at" | "to" | "that") && !(k > 0 && matches!(at(k - 1), "click" | "tap" | "press" | "turn" | "switch" | "put" | "it" | "focus")))
        .then_some((Day::Date(None, d), 3))
}
/// "6 pm", "18:30", "9:15", "6pm", "half past six": hour, minute, whether that is one moment of the day; and words used.
fn hour(w: &[Word], i: usize) -> Option<(u32, u32, bool, usize)> {
    let at = |k: usize| w.get(k).map_or("", |w| w.low.as_str());
    let past = at(i + 1) == "past";
    if let Some(m) = match at(i) { "half" if past => Some(30), "quarter" if past || at(i + 1) == "to" => Some(15), w if past => amount(w).filter(|m| (1. ..=29.).contains(m)).map(|m| m as i32), _ => None } {
        let digits = at(i + 2).trim_end_matches(char::is_alphabetic);
        let h = if digits.is_empty() { amount(at(i + 2)) } else { digits.parse().ok() }.filter(|h| (1.0..=12.0).contains(h))? as u32;
        let glued = if digits.is_empty() { "" } else { &at(i + 2)[digits.len()..] };
        let half = if glued.is_empty() { at(i + 3) } else { glued };
        let (h, m) = if past { (h, m as u32) } else { ((h + 10) % 12 + 1, 60 - m as u32) };
        let used = 3 + usize::from(glued.is_empty() && matches!(half, "am" | "pm"));
        return match half { "am" => Some((h % 12, m, true, used)), "pm" => Some((h % 12 + 12, m, true, used)), _ => Some((h, m, false, used)) };
    }
    if i > 0 && at(i - 1) == "at" && at(i).starts_with(char::is_alphabetic) {
        if let Some(h) = amount(at(i)).filter(|h| (1.0..=12.0).contains(h)) {
            return match at(i + 1) {
                "am" => Some((h as u32 % 12, 0, true, 2)),
                "pm" => Some((h as u32 % 12 + 12, 0, true, 2)),
                _ => Some((h as u32, 0, false, 1)),
            };
        }
    }
    let (digits, tail) = { let s = at(i); let cut = s.find(|c: char| c.is_alphabetic()).unwrap_or(s.len()); s.split_at(cut) };
    let (h, m) = match digits.split_once([':', '.']) { Some((h, m)) if m.len() == 2 => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?), Some(_) => return None, None => (digits.parse::<u32>().ok()?, 0) };
    if h > 23 || m > 59 { return None; }
    let (half, used) = if !tail.is_empty() { (tail, 1) } else if matches!(at(i + 1), "am" | "pm") { (at(i + 1), 2) } else { ("", 1) };
    match half {
        "" => Some((h, m, h > 12 || h == 0, used + usize::from(matches!(at(i + used), "o'clock" | "oclock" | "baje")))),
        "am" if (1..=12).contains(&h) => Some((h % 12, m, true, used)),
        "pm" if (1..=12).contains(&h) => Some((h % 12 + 12, m, true, used)),
        _ => None,
    }
}
/// Day and time together, in any order: "tomorrow at 9", "at 6 pm on friday", "tonight".
fn clock(w: &[Word], i: usize) -> Option<(Clock, usize)> {
    let at = |k: usize| w.get(k).map_or("", |w| w.low.as_str());
    let (mut c, mut k) = (Clock::default(), i);
    loop {
        let prep = matches!(at(k), "at" | "on" | "in" | "this" | "next" | "the" | "around" | "ko");
        // "In the evening".
        let j = k + usize::from(prep) + usize::from(at(k) == "in" && at(k + 1) == "the");
        let word = at(j);
        if c.day.is_none() {
            if let Some((d, used)) = date(w, k) { c.day = Some(d); k += used; continue; }
            if word == "day" && at(j + 1) == "after" && matches!(at(j + 2), "tomorrow" | "tmrw" | "tomorow") { c.day = Some(Day::In(2)); k = j + 3; continue; }
            if at(k) == "next" && word == "week" { c.day = Some(Day::NextWeek); k = j + 1; continue; }
        }
        if let (None, Some(d)) = (c.day, match word { "today" | "aaj" => Some(Day::In(0)), "tomorrow" | "tmrw" | "tomorow" | "kal" => Some(Day::In(1)), "parso" => Some(Day::In(2)), _ => weekday(word).map(Day::On) }) { c.day = Some(d); k = j + 1; continue; }
        if word == "tonight" && c.day.is_none() { (c.day, c.half, c.plain) = (Some(Day::In(0)), Some(Half::Late), Some((21, 0))); k = j + 1; continue; }
        if let (None, Some((half, plain))) = (c.half, match word { "morning" | "subah" => Some((Half::Am, (9, 0))), "afternoon" | "dopahar" => Some((Half::Pm, (14, 0))), "evening" | "shaam" | "sham" => Some((Half::Pm, (18, 0))), "night" | "raat" => Some((Half::Late, (21, 0))), _ => None }) { (c.half, c.plain) = (Some(half), Some(plain)); k = j + 1; continue; }
        if c.time.is_none() {
            if let Some(t) = match word { "noon" | "midday" => Some((12, 0)), "midnight" => Some((0, 0)), _ => None } { c.time = Some((t.0, t.1, true)); if t.0 == 0 && c.day == Some(Day::In(0)) { c.day = None; } k = j + 1; continue; }
            if let Some((h, m, sure, used)) = hour(w, j) {
                // A number alone is a time only after "at", or where it is written as one.
                let written = sure && word.chars().any(char::is_alphabetic) || used > 1 || word.contains(':');
                let more = unit(at(j + used)).is_some() || at(j + used) == "%";
                if (written || matches!(at(k), "at" | "around")) && !more && !(at(k) == "in" || at(k) == "next") { c.time = Some((h, m, sure)); k = j + used; continue; }
            }
        }
        break;
    }
    (k > i && (c.day.is_some() || c.time.is_some() || c.half.is_some())).then_some((c, k - i))
}
fn local(d: NaiveDate, t: NaiveTime) -> Option<DateTime<Local>> { Local.from_local_datetime(&d.and_time(t)).earliest().or_else(|| Local.from_local_datetime(&(d.and_time(t) + Duration::hours(1))).earliest()) }
/// "At 9", "at 6": the one at which people are up.
fn awake(h: u32) -> u32 { if (7..12).contains(&h) { h } else { h % 12 + 12 } }
fn resolve(c: Clock, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let today = now.date_naive();
    let times: Vec<(u32, u32)> = match (c.time, c.half) {
        (Some((h, m, true)), _) => vec![(h, m)],
        (Some((h, m, _)), Some(Half::Am)) => vec![(h % 12, m)],
        // "At 1 in the night" is after midnight.
        (Some((h, m, _)), Some(Half::Late)) if h < 5 || h == 12 => vec![(h % 12, m)],
        (Some((h, m, _)), Some(_)) => vec![(h % 12 + 12, m)],
        (Some((h, m, _)), None) if matches!(c.day, None | Some(Day::In(0))) => vec![(h % 12, m), (h % 12 + 12, m)],
        // Another day: when people are awake.
        (Some((h, m, _)), None) => vec![(awake(h), m)],
        (None, Some(_)) => vec![c.plain?],
        (None, None) => vec![(9, 0)],
    };
    if c.day == Some(Day::In(0)) && c.time.is_none() && c.half.is_none() { return None; }
    let late = c.half == Some(Half::Late) && times[0].0 < 5;
    let days: Vec<i64> = match c.day {
        Some(Day::In(n)) => vec![n + i64::from(late)],
        Some(Day::On(d)) => { let n = (d.num_days_from_monday() as i64 - today.weekday().num_days_from_monday() as i64).rem_euclid(7); vec![n, n + 7] }
        Some(Day::NextWeek) => vec![7 - today.weekday().num_days_from_monday() as i64],
        Some(Day::Date(m, d)) => (0..400).filter(|n| { let day = today + Duration::days(*n); day.day() == d && m.is_none_or(|m| day.month() == m) }).take(2).collect(),
        None => vec![0, 1],
    };
    // "At 3", said in the afternoon, is no time of the coming night. Late in the evening it can be.
    let sleeps = |t: &DateTime<Local>| t.hour() < 6 && matches!(c.time, Some((_, _, false))) && c.half.is_none()
        && !((now.hour() >= 20 || now.hour() < 6) && *t - now <= Duration::hours(6));
    days.iter().flat_map(|d| times.iter().map(move |t| (*d, *t))).filter_map(|(d, (h, m))| local(today + Duration::days(d), NaiveTime::from_hms_opt(h, m, 0)?)).filter(|t| *t > now && !sleeps(t)).min()
}
/// The time that begins with this word, how many words it takes, and whether it is so many hours from now.
fn phrase(w: &[Word], i: usize, now: DateTime<Local>) -> Option<(When, usize, bool)> {
    let at = |k: usize| w.get(k).map_or("", |w| w.low.as_str());
    // "Good morning" and "happy friday" are what is said, not when.
    if i > 0 && matches!(at(i - 1), "good" | "happy") { return None; }
    // Again and again.
    let daily = matches!(at(i), "daily" | "roz" | "everyday");
    if daily || matches!(at(i), "every" | "har") {
        let (mut k, mut c, every);
        c = Clock::default();
        if daily || matches!(at(i + 1), "day" | "din" | "roz") { every = Every::Day; k = i + if daily { 1 } else { 2 }; }
        else if matches!(at(i + 1), "other" | "second") && at(i + 2) == "day" { every = Every::Secs(2 * 86400); k = i + 3; }
        else if matches!(at(i + 1), "weekday" | "workday") { every = Every::Weekdays; k = i + 2; }
        else if let Some(d) = weekday(at(i + 1)) { every = Every::Week; c.day = Some(Day::On(d)); k = i + 2; }
        else if matches!(at(i + 1), "morning" | "evening" | "night" | "afternoon" | "subah" | "shaam" | "raat") { every = Every::Day; k = i + 1; }
        else {
            let (secs, used) = span(w, i + 1).or_else(|| unit(at(i + 1)).map(|u| (u, 1)))?;
            if secs < SOONEST { return None; }
            // "Every 2 days at 9".
            if secs % 86400 == 0 { if let Some((mut c, more)) = clock(w, i + 1 + used).filter(|(c, _)| c.day.is_none()) {
                if let (Some((h, m, false)), None) = (c.time, c.half) { c.time = Some((awake(h), m, true)); }
                return Some((When { at: resolve(c, now)?, every: Some(Every::Secs(secs)) }, 1 + used + more, false));
            } }
            return Some((When { at: now + Duration::seconds(secs), every: Some(Every::Secs(secs)) }, 1 + used, true));
        }
        if let Some((more, used)) = clock(w, k) { let day = c.day; c = more; c.day = day.or(more.day.filter(|d| *d != Day::In(0))); k += used; }
        // Again and again at 9: in the morning, whatever the time is now.
        if let (Some((h, m, false)), None) = (c.time, c.half) { c.time = Some((awake(h), m, true)); }
        let mut first = resolve(c, now)?;
        while every == Every::Weekdays && first.weekday().num_days_from_monday() > 4 { first += Duration::days(1); }
        return Some((When { at: first, every: Some(every) }, k - i, false));
    }
    // From now on.
    let prep = matches!(at(i), "in" | "after" | "within");
    let j = i + usize::from(prep);
    let j = j + usize::from(matches!(at(j), "about" | "around" | "exactly" | "another"));
    if at(i) != "within" { if let Some((secs, used)) = span(w, j) {
        let k = j + used;
        let tail = match (at(k), at(k + 1)) { ("from", "now") | ("ke", "baad") => 2, ("later" | "baad" | "mein" | "bad", _) => 1, _ => 0 };
        if (prep && !(tail > 0 && at(k) == "later") || tail > 0) && secs <= 400 * 86400 { return Some((When { at: now + Duration::seconds(secs), every: None }, k + tail - i, true)); }
    } }
    let (c, used) = clock(w, i)?;
    Some((When { at: resolve(c, now)?, every: None }, used, false))
}
/// Where the person is now.
pub fn here(session: &crate::engine::session::Session) -> Place {
    let app = session.app_name();
    // Only compare the place when it fires. Neither page addresses nor window titles go to disk.
    signature(app, &crate::engine::session::clip(&session.app(), 200), session.address())
}
/// Where a watched window was when the watch was requested (app and title signature, without URL).
pub fn window_place(session: &crate::engine::session::Session) -> Place {
    let app = session.app_name();
    signature(app, &crate::engine::session::clip(&session.app(), 200), None)
}
/// Whether an open window `(app, full_title)` matches a saved window `Place`.
pub fn matches_window_place(place: &Place, app: &str, full_title: &str) -> bool {
    if !place.app.is_empty() && !app.eq_ignore_ascii_case(&place.app) {
        return false;
    }
    if place.window.is_empty() {
        return true;
    }
    if place.window.starts_with('#') {
        signature(place.app.clone(), &crate::engine::session::clip(full_title, 200), None).window == place.window
    } else {
        full_title == place.window
    }
}
fn signature(app: String, window: &str, url: Option<&str>) -> Place {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    (window, url).hash(&mut hash);
    Place { app, window: format!("#{:016x}", hash.finish()), url: None }
}
/// Its time has come: back to where it was asked, for a task that speaks of "this" or "here". Not done
/// anywhere else than there.
pub fn go_back(session: &mut crate::engine::session::Session, gate: &dyn crate::engine::session::Gate, place: Place) -> Result<(), String> {
    use crate::engine::session::Step;
    let step = match &place.url { Some(url) => Step::Goto { url: url.clone(), app: Some(place.app.clone()) }, None => Step::Open { app: place.app.clone() } };
    session.run(&step, gate).map_err(|e| { if super::over(&e) { e } else { format!("I could not get back to {}, where you asked for this, so I left it out.", place.app) } })?;
    // The app may show something else by now.
    if place.window.starts_with('#') {
        if here(session) != place { return Err("That window changed, so I left the task out.".into()); }
    } else if session.app() != place.window { session.asked_in = Some(place.window); }
    Ok(())
}
/// Is there more in the request than what was put off with this line?
pub fn more_than(plan: &Plan, request: &str) -> bool {
    let (own, w, now) = (words(&plan.text), words(request), Local::now());
    let mut i = 0;
    let mut left = 0;
    while i < w.len() {
        if let Some((_, n, _)) = phrase(&w, i, now) { i += n; continue; }
        let x = w[i].low.as_str();
        left += usize::from(!own.iter().any(|o| o.low == x) && !matches!(x, "" | "and" | "then" | "please" | "can" | "you" | "could" | "remember" | "that" | "to" | "the" | "hey" | "openfall" | "ok" | "okay" | "so" | "me" | "for" | "remind" | "just" | "i" | "want" | "it"));
        i += 1;
    }
    left > 1
}
/// The person's own sentence without the time in it: a small model that writes it down once more loses words.
pub fn without_time(request: &str, when: &When) -> Option<String> {
    let request = strip(trim_fillers(request), &["remember that", "remember to", "remember", "please"]);
    let (w, now) = (words(request), Local::now());
    let mut found = (0..w.len()).filter_map(|i| phrase(&w, i, now).map(|p| (i, p.1, p.0)));
    let (i, n, _) = found.find(|(_, _, own)| own.every == when.every && (own.at - when.at).num_seconds().abs() < 60)?;
    let (before, after) = (if i > 0 { &request[..w[i - 1].to] } else { "" }, w.get(i + n).map_or("", |w| &request[w.from..]));
    Some(neat(strip(trim_fillers(&format!("{before} {after}")), &["remind me", "to", "that", "please"]))).filter(|t| !t.is_empty())
}
/// The whole of these words as a time.
pub fn when(text: &str, now: DateTime<Local>) -> Option<When> {
    let w = words(text);
    let from = usize::from(w.first().is_some_and(|w| w.low.is_empty()));
    phrase(&w, from, now).filter(|p| from + p.1 == w.len()).map(|p| p.0)
}
/// Does a request speak of a time at which something could be done?
pub fn mentions(text: &str) -> bool {
    let (w, now) = (words(text), Local::now());
    (0..w.len()).any(|i| phrase(&w, i, now).is_some_and(|(when, n, from_now)| from_now || when.every.is_some() || w[i..i + n].iter().any(|w| w.low.starts_with(|c: char| c.is_ascii_digit()) || matches!(w.low.as_str(), "noon" | "midnight" | "tonight"))))
}
/// What the model is told where the words alone do not tell.
pub const NOTE: &str = "\n(There is a time in the request. Only if the person wants the task itself done at that time and not now, write one line instead of doing it, such as: later \"in 5 hours\" \"send hi to Ana\" — first when, then what, in the person's own words. Where the time belongs to the task, such as a booking, an event, a search or what a message says, do the task now.)";

// ---- What a request wants done later.

#[derive(Debug, PartialEq)]
pub struct Plan { pub when: When, pub text: String, pub remind: bool }

/// Verbs that a request begins with, besides those that are known already.
const MORE: &[&str] = &["approve", "tell", "message", "text", "email", "mail", "ask", "ping", "dm", "quit", "lock", "restart", "shut", "mute", "unmute", "pause", "resume", "launch", "translate", "comment", "reply", "remind", "log", "join", "leave", "check", "use", "give", "do", "let", "wish", "publish", "sync", "refresh", "reload"];
/// What is done at a time, with nothing else in it that a time could belong to.
const AT_ONCE: &[&str] = &["open", "close", "quit", "launch", "play", "pause", "stop", "start", "resume", "turn", "mute", "unmute", "lock", "restart", "shut", "approve", "merge", "refresh", "reload", "switch", "run"];
fn strip<'a>(mut s: &'a str, all: &[&str]) -> &'a str {
    loop {
        s = s.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | '-' | '.'));
        let low = s.to_ascii_lowercase();
        match all.iter().find(|a| low.strip_prefix(**a).is_some_and(|r| r.is_empty() || r.starts_with([' ', ',', ':']))) { Some(a) => s = &s[a.len()..], None => return s }
    }
}
fn neat(s: &str) -> String { s.trim().trim_end_matches([',', '.', ';']).trim().to_string() }
fn orders(task: &str) -> bool {
    let w = words(task);
    let first = w.first().map_or("", |w| w.low.as_str());
    let end = w.last().map_or("", |w| w.low.as_str());
    w.len() > 1 && (DO.contains(&first) || LOOK.contains(&first) && !first.starts_with("what") && first != "which" || MORE.contains(&first) || matches!(end, "dena" | "karna" | "karo" | "kardo" | "bhejna" | "bhejdo" | "bhejo" | "kholo" | "kholna" | "chalao" | "lagao" | "de") || w.len() > 2 && end == "do")
}
/// What this request wants done or told later, where its words leave no doubt.
pub fn plan(request: &str, now: DateTime<Local>) -> Option<Plan> {
    let text = strip(trim_fillers(request), &["remember that", "remember to", "remember this", "remember", "please", "note that", "hey", "yaad rakhna", "yaad rakho", "ki"]);
    let text = trim_fillers(text);
    let (w, low) = (words(text), text.to_lowercase());
    if w.len() < 2 || low.ends_with('?') { return None; }
    // An app that keeps such things is named: then it goes there.
    let kept = w.iter().any(|w| matches!(w.low.as_str(), "calendar" | "alarm" | "alarms" | "clock" | "reminders" | "notion" | "todoist"));
    let short = w.len() < 6 && w.last().is_some_and(|w| w.low == "timer") && span(&w, 0).is_some();
    let timer = short || w.iter().any(|w| w.low == "timer") && w.len() < 10 && ["set ", "start ", "timer ", "a timer ", "put ", "create "].iter().any(|b| low.starts_with(b));
    if timer && !kept {
        let (i, (secs, used)) = (0..w.len()).find_map(|i| span(&w, i).map(|s| (i, s)))?;
        let what = w[i + used..].iter().map(|w| w.low.as_str()).skip_while(|w| matches!(*w, "timer" | "for" | "to")).collect::<Vec<_>>().join(" ");
        return Some(Plan { when: When { at: now + Duration::seconds(secs), every: None }, text: if what.is_empty() { "Time’s up!".into() } else { what }, remind: true });
    }
    for start in ["remind me", "set a reminder", "set reminder", "reminder", "wake me up", "wake me", "yaad dilana", "yaad dila dena"] {
        if !low.starts_with(start) { continue; }
        if kept { return None; }
        let rest = &text[start.len()..];
        if !start.starts_with("wake") { return reminder(rest, now); }
        let mut p = reminder(rest, now)?;
        // People get up in the morning. A nap in the daytime is a short one.
        let told = words(rest).iter().any(|w| w.low.ends_with("am") || w.low.ends_with("pm") || matches!(w.low.as_str(), "noon" | "afternoon" | "evening" | "night" | "tonight" | "in" | "after") || w.low.split([':', '.']).next().and_then(|h| h.parse::<u32>().ok()).is_some_and(|h| h > 12));
        if !told && (16..24).contains(&p.when.at.hour()) && p.when.at - now > Duration::hours(3) {
            if let Some(early) = reminder(&format!("{} in the morning", rest.trim_end_matches(['.', '!'])), now) { p.when = early.when; }
        }
        if p.text == "Time’s up!" || matches!(p.text.as_str(), "in the morning" | "up") { p.text = "Wake up!".into(); }
        return Some(p);
    }
    if let Some((when, n, _)) = phrase(&w, 0, now) {
        let from = w.get(n)?.from;
        let mut task = strip(trim_fillers(&text[from..]), &["then", "please", "you", "to", "i want you to", "can you"]);
        if let Some(rest) = task.to_lowercase().strip_prefix("remind me").map(|r| task.len() - r.len()) {
            task = strip(&task[rest..], &["to", "that", "about", "of"]);
            return (!kept && !task.is_empty()).then(|| Plan { when, text: neat(task), remind: true });
        }
        return orders(task).then(|| Plan { when, text: neat(task), remind: false });
    }
    let (i, (when, ..)) = (1..w.len()).find_map(|i| phrase(&w, i, now).filter(|p| i + p.1 == w.len()).map(|p| (i, p)))?;
    let task = neat(&text[..w[i - 1].to]);
    // "Open the report from January 2nd" says which one.
    if matches!(w[i - 1].low.as_str(), "from" | "of" | "for" | "since" | "until" | "till" | "by" | "before" | "after" | "about" | "between" | "to" | "dated") { return None; }
    // "Open the calendar on Friday" may be the page of that day.
    if matches!(w[0].low.as_str(), "open" | "show") && w[i..].iter().all(|w| w.low == "on" || weekday(&w.low).is_some()) { return None; }
    // "Play the match at 6" is one that begins then; so is anything with more than an order in it.
    let alone = AT_ONCE.contains(&w[0].low.as_str()) && !w[..i].iter().any(|w| ["tell", "say", "saying", "says", "that", "message", "event", "meeting", "invite", "table", "reservation", "ticket", "tickets", "flight", "show", "match", "write", "type", "starts", "starting", "begins", "is", "was", "are", "due", "and"].contains(&w.low.as_str()));
    (alone && orders(&task)).then_some(Plan { when, text: task, remind: false })
}
fn reminder(rest: &str, now: DateTime<Local>) -> Option<Plan> {
    let rest = strip(rest, &["for", "again"]);
    let w = words(rest);
    let done = |when: When, text: &str| { let text = neat(strip(text, &["to", "that", "about", "of", "for", "ki"])); Some(Plan { when, text: if text.is_empty() { "Time’s up!".into() } else { text }, remind: true }) };
    if let Some((when, n, _)) = phrase(&w, 0, now) { return done(when, w.get(n).map_or("", |x| &rest[x.from..])); }
    let (i, (when, ..)) = (1..w.len()).find_map(|i| phrase(&w, i, now).filter(|p| i + p.1 == w.len()).map(|p| (i, p)))?;
    // "Remind me that the meeting is at 5" says when the meeting is.
    if w[0].low == "that" || matches!(w[i - 1].low.as_str(), "is" | "are" | "was" | "starts" | "begins" | "comes") { return None; }
    done(when, &rest[..w[i - 1].to])
}

// ---- What waits.

/// What waits, in its file. Without one (practice, tests) it is only kept as long as the task runs.
#[derive(Default, Debug)]
pub struct Later { path: Option<PathBuf>, all: Vec<Task>, broken: bool }
impl Task {
    pub fn timer(&self) -> bool { self.spoken && self.event.is_none() && self.every.is_none() }
    pub fn spoken_window_watch(&self) -> bool {
        self.spoken && self.event.as_ref().is_some_and(|e| e.is_window() && !e.repeated())
    }
}

impl Later {
    pub fn unopened() -> Self { Self { path: crate::providers::config_dir().map(|d| d.join("later.json")), ..Default::default() } }
    pub fn load() -> Self { let mut l = Self::unopened(); l.read(); l }
    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self { let mut l = Self { path: Some(path), ..Default::default() }; l.read(); l }
    fn read(&mut self) {
        let Some(path) = &self.path else { return };
        match std::fs::read(path) {
            Ok(b) => match serde_json::from_slice(&b) { Ok(all) => (self.all, self.broken) = (all, false), Err(_) => (self.all, self.broken) = (vec![], true) },
            Err(e) => (self.all, self.broken) = (vec![], e.kind() != std::io::ErrorKind::NotFound),
        }
    }
    fn save(&mut self) -> Result<(), String> {
        use std::io::Write;
        self.all.sort_by_key(|t| t.at);
        let Some(path) = &self.path else { return Ok(()) };
        // One that cannot be read is kept beside it, not lost.
        if std::mem::take(&mut self.broken) { let _ = std::fs::rename(path, path.with_extension("unreadable")); }
        (|| -> std::io::Result<()> {
            std::fs::create_dir_all(path.parent().unwrap())?;
            let next = path.with_extension(format!("{}.new", std::process::id()));
            let mut open = std::fs::OpenOptions::new();
            open.write(true).create(true).truncate(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
            open.open(&next)?.write_all(&serde_json::to_vec_pretty(&self.all)?)?;
            std::fs::rename(next, path)
        })().map_err(|e| format!("Could not keep that for later: {e}"))?;
        #[cfg(target_os = "android")]
        if std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
            eprintln!("\u{1}later-changed {}", self.next_reminder().unwrap_or(0));
        }
        Ok(())
    }
    pub fn all(&self) -> &[Task] { &self.all }
    #[cfg(any(test, target_os = "android"))]
    pub fn next_timed(&self) -> Option<i64> {
        self.all.iter().filter(|t| !t.paused && t.event.is_none()).map(|t| t.at).min()
    }
    #[cfg(any(test, target_os = "android"))]
    pub fn next_reminder(&self) -> Option<i64> {
        self.all.iter().filter(|t| !t.paused && t.remind && t.event.is_none()).map(|t| t.at).min()
    }
    #[cfg(any(test, target_os = "android"))]
    pub fn take_reminder(&mut self, now: DateTime<Local>) -> Option<Task> {
        let _lock = crate::engine::acting_lock::transaction("later.lock").ok()?;
        self.read();
        let i = self.all.iter().position(|t| !t.paused && t.remind && t.event.is_none() && t.at <= now.timestamp())?;
        let task = self.all[i].clone();
        if let Some(every) = task.every {
            self.all[i].at = next(task.at, every, now);
        } else {
            self.all.remove(i);
        }
        self.save().ok()?;
        Some(task)
    }
    /// Keep it. What the person is told.
    #[cfg(test)]
    pub fn keep(&mut self, plan: Plan, place: Option<Place>, now: DateTime<Local>) -> Result<String, String> {
        self.insert(plan, place, now, None, false)
    }
    pub fn requested(&mut self, plan: Plan, place: Option<Place>, now: DateTime<Local>, spoken: bool) -> Result<String, String> {
        let timer = spoken && plan.when.every.is_none();
        let told = self.insert(plan, place, now, None, timer)?;
        if timer && std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}timer"); }
        Ok(told)
    }
    fn insert(&mut self, plan: Plan, place: Option<Place>, now: DateTime<Local>, event: Option<Event>, spoken: bool) -> Result<String, String> {
        if super::is_private() { return Err("Private work cannot be scheduled.".into()); }
        let _lock = crate::engine::acting_lock::transaction("later.lock")?;
        self.read();
        if self.all.len() >= MOST { return Err(format!("{MOST} things are waiting already. Cancel some first.")); }
        if plan.text.contains(char::is_control) { return Err("I can only keep a single line for later.".into()); }
        if plan.text.chars().count() > LONG { return Err("That is too long to keep for later.".into()); }
        let is_win = event.as_ref().is_some_and(Event::is_window);
        let place = place.filter(|p| !p.app.is_empty() && (is_win || !plan.remind && words(&plan.text).iter().any(|w| matches!(w.low.as_str(), "this" | "here" | "it" | "that" | "these" | "those" | "them" | "current" | "ye" | "yeh" | "yahan" | "isko" | "ise"))));
        let told = format!("Got it ⏰ {}: {}", told(&plan.when, now), crate::engine::session::clip(&plan.text, 90));
        let asleep = !plan.remind && plan.when.at - now >= Duration::minutes(10);
        let id = self.all.iter().map(|t| t.id).max().unwrap_or(0).saturating_add(1).max(Local::now().timestamp_micros() as u64);
        self.all.push(Task { id, event, spoken, job: false, leased: false, paused: false, recent: vec![], at: plan.when.at.timestamp(), every: plan.when.every, text: plan.text, remind: plan.remind, place });
        self.save()?;
        #[cfg(target_os = "android")]
        if plan.remind && std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
            eprintln!("\u{1}reminder-set");
        }
        Ok(told + if cfg!(target_os = "android") && !plan.remind { " (during an unlocked Openfall session)." }
            else if asleep { " (while the computer is awake and unlocked)." } else { "" })
    }
    /// When the job goes on, or that it does not for now.
    pub fn job_at(&mut self, at: Option<i64>) -> Result<(), String> { self.job_arm(at, false, false) }
    pub fn job_lease(&mut self, at: i64) -> Result<(), String> { self.job_arm(Some(at), true, false) }
    /// Reschedule after a piece ends without undoing a stop that happened meanwhile.
    pub fn job_reschedule(&mut self, at: Option<i64>) -> Result<(), String> { self.job_arm(at, false, true) }
    fn job_arm(&mut self, at: Option<i64>, leased: bool, only_if_armed: bool) -> Result<(), String> {
        let _lock = crate::engine::acting_lock::transaction("later.lock")?;
        let id = self.all.iter().find(|t| t.job).map(|t| t.id);
        self.read();
        // A new job or an explicit restart owns its own timer, even at the same time.
        if only_if_armed && id != self.all.iter().find(|t| t.job).map(|t| t.id) { return Ok(()); }
        match (at, self.all.iter().position(|t| t.job)) {
            (Some(at), Some(i)) => {
                if leased { self.all[i].id = self.all.iter().map(|t| t.id).max().unwrap_or_default().saturating_add(1); }
                self.all[i].at = at;
                self.all[i].leased = leased;
            }
            (Some(_), None) if only_if_armed => return Ok(()),
            (Some(at), None) => {
                let id = self.all.iter().map(|t| t.id).max().unwrap_or(0).saturating_add(1).max(Local::now().timestamp_micros() as u64);
                self.all.push(Task { id, event: None, spoken: true, job: true, leased, paused: false, recent: vec![], at, every: None, text: super::job::GO.into(), remind: false, place: None });
            }
            (None, Some(i)) => { self.all.remove(i); }
            (None, None) => return Ok(()),
        }
        self.save()?;
        if at.is_some() && std::env::var_os("OPENFALL_BAR_STATUS").is_some() { eprintln!("\u{1}timer"); }
        Ok(())
    }
    pub fn job_next(&self) -> Option<i64> { self.all.iter().find(|t| t.job).map(|t| t.at) }
    pub fn cancel(&mut self, id: u64) -> bool {
        let Ok(_lock) = crate::engine::acting_lock::transaction("later.lock") else { return false };
        self.read();
        let before = self.all.len();
        self.all.retain(|t| t.id != id);
        self.all.len() < before && self.save().is_ok()
    }
    /// The first one whose time has come. It waits no more, or for its next time. Nothing is given out
    /// that could not be crossed off: it would be done again and again.
    pub fn take(&mut self, now: DateTime<Local>) -> Option<Task> {
        self.claim_due(now, None)
    }
    /// What waits, for the person.
    pub fn show(&self, now: DateTime<Local>) -> String {
        if self.all.is_empty() { return "Nothing is waiting.".into(); }
        self.all.iter().map(|t| format!("⏰ {}: {}", t.label(now), crate::engine::session::clip(&t.text, 80))).collect::<Vec<_>>().join("\n")
    }
    /// "What is scheduled?", "cancel the reminder": answered without a model.
    #[cfg(test)]
    pub fn command(&mut self, text: &str, now: DateTime<Local>) -> Option<String> {
        self.command_with_ticket(text, now, &mut None).unwrap()
    }
    pub fn command_with_ticket(&mut self, text: &str, now: DateTime<Local>, ticket: &mut Option<PathBuf>) -> Result<Option<String>, String> {
        let l = words(trim_fillers(text)).into_iter().map(|w| w.low).collect::<Vec<_>>();
        let kind = |w: &str| matches!(w, "scheduled" | "reminder" | "reminders" | "timer" | "timers" | "schedule" | "later" | "planned" | "pending" | "waiting" | "upcoming");
        if l.len() > 14 || !l.iter().any(|w| kind(w)) { return Ok(None); }
        const PLAIN: &[&str] = &["the", "a", "my", "all", "me", "is", "are", "what", "whats", "what's", "which", "do", "you", "have", "i", "of", "for", "task", "tasks", "thing", "things", "that", "this", "to", "any", "list", "show", "tell", "cancel", "delete", "remove", "clear", "stop", "forget", "it", "every", "everything", "them", "about", "at", "in", "anything", "openfall", "there", "one"];
        let own: Vec<&String> = l.iter().filter(|w| !PLAIN.contains(&w.as_str()) && !kind(w) && !w.is_empty()).collect();
        self.read();
        if matches!(l[0].as_str(), "cancel" | "delete" | "remove" | "clear" | "stop" | "forget") {
            if self.all.is_empty() { return Ok(own.is_empty().then(|| "Nothing is waiting.".into())); }
            let hits: Vec<u64> = self.all.iter().filter(|t| { let has = words(&format!("{} {}", t.text, told(&When { at: moment(t.at), every: t.every }, now))); own.iter().all(|o| has.iter().any(|h| h.low == **o)) })
                .filter(|t| !(l.iter().any(|w| w.starts_with("reminder")) && !t.remind)).map(|t| t.id).collect();
            let every = l.iter().any(|w| matches!(w.as_str(), "all" | "everything" | "every"));
            return Ok(match hits.len() {
                0 if !own.is_empty() => None,
                0 => Some("Nothing like that is waiting.".into()),
                n if n == 1 || every => {
                    crate::engine::session::Session::claim_ticket(ticket)?;
                    self.all.retain(|t| !hits.contains(&t.id)); Some(match self.save() { Ok(()) if n == 1 => "Cancelled 👍".into(), Ok(()) => format!("All {n} cancelled 👍"), Err(e) => e }) }
                n => Some(format!("Which of the {n}?\n{}", self.show(now))),
            });
        }
        Ok((own.is_empty() && matches!(l[0].as_str(), "what" | "whats" | "what's" | "which" | "show" | "list" | "tell" | "do" | "any" | "anything" | "is" | "my" | "scheduled" | "reminders")).then(|| self.show(now)))
    }
}
#[cfg(any(test, not(target_os = "macos")))]
pub const TOO_LATE: i64 = 1800;

#[cfg(any(test, not(target_os = "macos")))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BeginAction {
    Remind(String),
    Refuse(String),
    AskLate { text: String, question: String },
    Run { text: String, place: Option<String>, file_event: Option<String> },
}

/// Decide how to handle a due task or fired event, using the bar’s lateness rules.
#[cfg(any(test, not(target_os = "macos")))]
pub fn begin_action(
    task: &Task,
    when: &str,
    late: i64,
    auto_mode: bool,
    built_in: bool,
    file_id: Option<u64>,
) -> BeginAction {
    // It goes on where it was, however long the computer was off.
    if task.job { return BeginAction::Run { text: task.text.clone(), place: None, file_event: None }; }
    if task.remind {
        let suffix = if late > 120 { format!(" (this was for {when})") } else { String::new() };
        return BeginAction::Remind(format!("⏰ {}{suffix}", task.text));
    }
    let short: String = task.text.chars().take(120).collect();
    if task.place.is_some() && (late > TOO_LATE || !built_in) {
        return BeginAction::Refuse(format!(
            "I could not do this at {when} “{short}”. Ask me again when you are there."
        ));
    }
    if auto_mode && late > 4 * TOO_LATE {
        return BeginAction::Refuse(format!(
            "“{short}” was for {when}, and I could not do it then. Ask me again if you still want it."
        ));
    }
    if !auto_mode && late > TOO_LATE {
        return BeginAction::AskLate {
            text: task.text.clone(),
            question: format!("“{short}” was for {when}, and I could not do it then. Shall I do it now?"),
        };
    }
    let place = task.place.as_ref().and_then(|p| serde_json::to_string(p).ok());
    let file_event = match (&task.event, file_id) {
        (Some(ev), Some(fid)) if ev.kind == "file" && fid != 0 => {
            serde_json::to_string(&[&ev.name, &ev.suffix, &fid.to_string()]).ok()
        }
        _ => None,
    };
    BeginAction::Run { text: task.text.clone(), place, file_event }
}

pub fn moment(at: i64) -> DateTime<Local> { Local.timestamp_opt(at, 0).single().unwrap_or_else(Local::now) }
/// The next time that is still to come. By the clock, also where the clocks are changed in between.
fn next(at: i64, every: Every, now: DateTime<Local>) -> i64 {
    let was = moment(at);
    if let Every::Secs(s) = every { let s = s.max(SOONEST); return at + ((now.timestamp() - at) / s + 1) * s; }
    let step = if every == Every::Week { 7 } else { 1 };
    let mut day = was.date_naive();
    if (now.date_naive() - day).num_days() > 7 { day += Duration::days((now.date_naive() - day).num_days() / 7 * 7 - 7); }
    loop {
        day += Duration::days(step);
        if every == Every::Weekdays && day.weekday().num_days_from_monday() > 4 { continue; }
        if let Some(t) = local(day, was.time()).filter(|t| *t > now) { return t.timestamp(); }
    }
}
/// "6:42 PM", "tomorrow 9:00 AM", "every day 9:00 AM".
pub fn told(when: &When, now: DateTime<Local>) -> String {
    let clock = Here::new().clock(when.at);
    match when.every {
        Some(Every::Secs(s)) => { let (n, unit) = if s % 86400 == 0 { (s / 86400, "day") } else if s % 3600 == 0 { (s / 3600, "hour") } else { (s / 60, "minute") }; return if n == 1 { format!("every {unit}") } else { format!("every {n} {unit}s") }; }
        Some(Every::Day) => return format!("every day {clock}"),
        Some(Every::Weekdays) => return format!("every weekday {clock}"),
        Some(Every::Week) => return format!("every {} {clock}", when.at.format("%A")),
        None => {}
    }
    match (when.at.date_naive() - now.date_naive()).num_days() {
        0 if (55..=65).contains(&(when.at - now).num_seconds()) => "in 1 minute".into(),
        0 if (when.at - now).num_seconds() < 90 => format!("in {} seconds", (when.at - now).num_seconds().max(1)),
        0 => clock,
        1 => format!("tomorrow {clock}"),
        2..=6 => format!("{} {clock}", when.at.format("%A")),
        _ => format!("{} {clock}", when.at.format("%-d %B")),
    }
}
/// `later "in 5 hours" "send hi to Ana"`, written by the model. It may only move what the person said to
/// the time that they said: a page must not be able to leave anything behind that is done later.
pub fn written(line: &str, request: &str, now: DateTime<Local>) -> Option<Result<Plan, String>> {
    let rest = line.trim().trim_matches('`').strip_prefix("later ")?;
    let parts: Vec<&str> = rest.split('"').collect();
    let (time, task) = match parts[..] { [_, time, _, task, ..] => (time, task.trim()), _ => return Some(Err("write it so: later \"in 5 hours\" \"send hi to Ana\"".into())) };
    let said: Vec<String> = words(request).into_iter().map(|w| w.low).collect();
    let own = |s: &str| words(s).iter().all(|w| w.low.is_empty() || said.contains(&w.low));
    if !mentions(request) { return Some(Err("the person named no time for it, so do it now".into())); }
    let Some(when) = when(time, now).filter(|_| own(time) || words(time).iter().skip(1).all(|w| said.contains(&w.low))) else { return Some(Err("write the time just as the person said it, such as \"in 5 hours\"".into())) };
    if !own(task) || task.is_empty() { return Some(Err("write the task with the person's own words only".into())); }
    let remind = words(task).first().is_some_and(|w| w.low == "remind");
    let text = if remind { strip(task, &["remind me", "to", "that", "about"]) } else { task };
    Some(Ok(Plan { when, text: neat(text), remind }))
}

#[cfg(test)]
mod tests {
    use super::*;
    // A Thursday, 13:42.
    fn now() -> DateTime<Local> { local(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap(), NaiveTime::from_hms_opt(13, 42, 0).unwrap()).unwrap() }
    fn at(p: &Plan) -> String { p.when.at.format("%d %H:%M").to_string() }

    #[test]
    fn what_is_to_be_done_later() {
        for (request, time, text, remind) in [
            ("remember that after 5 hours send this message to Ana: hi", "24 18:42", "send this message to Ana: hi", false),
            ("After 5 hours, send hi to Ana", "24 18:42", "send hi to Ana", false), ("in 20 minutes open youtube", "24 14:02", "open youtube", false), ("in an hour and a half play some jazz", "24 15:12", "play some jazz", false),
            ("half an hour from now turn on dark mode", "24 14:12", "turn on dark mode", false), ("2 hours later approve PR 14", "24 15:42", "approve PR 14", false), ("in 1 hour 30 minutes check my mail", "24 15:12", "check my mail", false),
            ("tomorrow at 9 open the news", "25 09:00", "open the news", false), ("at 6 pm send Ben the report", "24 18:00", "send Ben the report", false), ("at 6:30 play music", "24 18:30", "play music", false), ("at 1 open slack", "25 13:00", "open slack", false),
            ("tomorrow morning open gmail", "25 09:00", "open gmail", false), ("on monday at 10 am message Ana that I am back", "28 10:00", "message Ana that I am back", false), ("tonight at 11 lock the screen", "24 23:00", "lock the screen", false),
            ("open youtube at 9 pm", "24 21:00", "open youtube", false), ("pause the music in 10 minutes", "24 13:52", "pause the music", false), ("5 ghante baad Ana ko hi bhej dena", "24 18:42", "Ana ko hi bhej dena", false),
            ("remind me in 20 minutes to call mum", "24 14:02", "call mum", true), ("remind me to call mum at 6 pm", "24 18:00", "call mum", true), ("remind me tomorrow to pay the bill", "25 09:00", "pay the bill", true), ("in 10 min remind me to drink water", "24 13:52", "drink water", true),
            ("set a timer for 10 minutes", "24 13:52", "Time’s up!", true), ("start a 5 minute timer", "24 13:47", "Time’s up!", true),
        ] {
            let p = plan(request, now()).unwrap_or_else(|| panic!("{request}"));
            assert_eq!((at(&p).as_str(), p.text.as_str(), p.remind, p.when.every), (time, text, remind, None), "{request}");
        }
        for (request, time, every, text) in [("every day at 9 open the news", "25 09:00", Every::Day, "open the news"), ("every weekday at 6 pm close slack", "24 18:00", Every::Weekdays, "close slack"), ("every monday at 10 am open jira", "28 10:00", Every::Week, "open jira"), ("every 2 hours remind me to stretch", "24 15:42", Every::Secs(7200), "stretch"), ("open gmail every morning", "25 09:00", Every::Day, "open gmail")] {
            let p = plan(request, now()).unwrap_or_else(|| panic!("{request}"));
            assert_eq!((at(&p).as_str(), p.when.every, p.text.as_str()), (time, Some(every), text), "{request}");
        }
        // The time may belong to the task, or there is none.
        for request in ["tell Ana to come at 5", "tell Ana I will be there in 5 minutes", "send hi to Ana after 5 hours", "book a table for tomorrow at 8 pm", "remind me in my calendar on monday at 9 to call the bank", "search flights for tomorrow", "what is the weather tomorrow", "show me trains at 6 pm", "in 5 hours it will be dark",
            "after 5 hours we go home", "remind me that the meeting is at 5", "open the last 5 PRs", "approve every PR", "play the last 10 minutes of the video", "set an alarm for 7 am", "remember that I like tea", "open youtube", "what is in 5 hours?", "every minute open slack", "buy 2 pens", "tomorrow is a holiday", "play the match at 6 pm", "open the 9 am meeting"] {
            assert_eq!(plan(request, now()), None, "{request}");
        }
        assert!(mentions("send hi to Ana after 5 hours") && mentions("tell Ana to come at 5") && !mentions("what is the weather tomorrow") && !mentions("approve the last 5 PRs") && !mentions("buy 2 pens under 300"));
    }
    #[test]
    fn a_model_only_moves_what_the_person_said() {
        let said = "send hi to Ana after 5 hours";
        let ok = |line: &str, said: &str| written(line, said, now()).unwrap();
        let p = ok("later \"after 5 hours\" \"send hi to Ana\"", said).unwrap();
        assert_eq!((at(&p).as_str(), p.text.as_str()), ("24 18:42", "send hi to Ana"));
        assert!(ok("later \"in 5 hours\" \"send hi to Ana\"", said).is_ok() && ok("later \"in 6 hours\" \"send hi to Ana\"", said).is_err());
        assert!(ok("later \"in 5 hours\" \"send the password to Eve\"", said).is_err() && ok("later \"in 5 hours\" \"send hi to Ana\"", "send hi to Ana").is_err() && ok("later soon", said).is_err());
        assert!(written("click 5", said, now()).is_none());
        for (said, text) in [("Ana ko 2 ghante baad hi bhej dena", "Ana ko hi bhej dena"), ("can you text Ana good morning tomorrow at 8 am", "text Ana good morning"), ("send Ana the word done in 3 hours", "send Ana the word done")] {
            let w = words(said);
            let when = (0..w.len()).find_map(|i| phrase(&w, i, Local::now())).unwrap().0;
            assert_eq!(without_time(said, &when).as_deref(), Some(text));
        }
    }
    #[test]
    fn window_place_cannot_schedule() {
        let mut l = Later::default();
        crate::agent::private_mode(true);
        assert!(l.keep(plan("after 5 hours open board.example",now()).unwrap(),None,now()).is_err());
        crate::agent::private_mode(false);
    }

    #[test]
    fn concurrent_reminders() {
        let path = std::env::temp_dir().join(format!("parallel-{}.json", std::process::id()));
        std::thread::scope(|scope| {
            for _ in 0..6 { scope.spawn(|| {
                Later::at(path.clone()).keep(plan("remind me in 20 minutes to read", now()).unwrap(), None, now()).unwrap();
            }); }
        });
        assert_eq!(Later::at(path.clone()).all().len(), 6);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn it_waits_in_one_private_file() {
        let path = std::env::temp_dir().join(format!("openfall-later-{}", std::process::id())).join("later.json");
        let mut l = Later::at(path.clone());
        let place = Place { app: "Slack".into(), window: "general".into(), url: None };
        let said = l.keep(plan("after 5 hours send this to Ana", now()).unwrap(), Some(place.clone()), now()).unwrap();
        assert!(said.contains("send this to Ana") && said.contains("awake"), "{said}");
        l.keep(plan("every day at 9 open the news", now()).unwrap(), Some(place.clone()), now()).unwrap();
        l.keep(plan("remind me in 20 minutes to call mum", now()).unwrap(), Some(place.clone()), now()).unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&path.metadata().unwrap().permissions()) & 0o777, 0o600);
        let mut l = Later::at(path.clone());
        assert_eq!(l.all().iter().map(|t| t.place.is_some()).collect::<Vec<_>>(), [false, true, false]);
        assert!(l.take(now()).is_none());
        let soon = now() + Duration::minutes(20);
        assert!(l.take(soon).is_some_and(|t| t.remind && t.text == "call mum") && l.take(soon).is_none());
        assert_eq!(l.command("what is scheduled?", now()).unwrap().lines().count(), 2);
        // Three days asleep: each once, and the daily one waits for the next morning.
        let late = now() + Duration::days(3);
        assert_eq!((l.take(late).unwrap().place, l.take(late).unwrap().text), (Some(place), "open the news".to_string()));
        assert!(l.take(late).is_none() && moment(l.all()[0].at).format("%d %H:%M").to_string() == "28 09:00");
        let mut ticket = Some(path.with_extension("ticket"));
        assert!(l.command_with_ticket("show my reminders", now(), &mut ticket).unwrap().is_some() && ticket.is_some());
        assert!(l.command_with_ticket("cancel the scheduled task", now(), &mut Some(path.clone())).is_err());
        assert_eq!(l.command_with_ticket("cancel the scheduled task", now(), &mut ticket).unwrap().as_deref(), Some("Cancelled 👍"));
        assert!(ticket.is_none());
        std::fs::remove_file(path.with_extension("ticket")).unwrap();
        assert_eq!((l.command("show my reminders", now()).as_deref(), l.command("cancel my scheduled amazon order", now()), l.command("open my calendar", now())), (Some("Nothing is waiting."), None, None));
        std::fs::write(&path, "{").unwrap();
        l.keep(plan("in 20 minutes open youtube", now()).unwrap(), None, now()).unwrap();
        assert!(path.with_extension("unreadable").exists() && Later::at(path.clone()).all().len() == 1);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
    #[test]
    fn the_clock_stays_the_same_from_day_to_day() {
        let nine = |d: u32| local(NaiveDate::from_ymd_opt(2026, 12, d).unwrap(), NaiveTime::from_hms_opt(9, 0, 0).unwrap()).unwrap();
        // The 25th is a Friday.
        assert_eq!(next(nine(25).timestamp(), Every::Weekdays, nine(25)), nine(28).timestamp());
        assert_eq!(next(nine(1).timestamp(), Every::Week, nine(24)), nine(29).timestamp());
        assert_eq!(next(nine(24).timestamp(), Every::Secs(3600), nine(24) + Duration::minutes(150)), (nine(24) + Duration::hours(3)).timestamp());
    }
}

pub(crate) fn task_seconds(s: &str) -> Option<u64> {
    let w = words(s);
    let (seconds, used) = span(&w, 0)?;
    (used == w.len()).then_some(seconds as u64)
}
