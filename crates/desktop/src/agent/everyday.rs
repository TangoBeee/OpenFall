//! Ordinary sentences, and what code makes of each by itself, before any model is asked.
use super::*;
use crate::agent::{answer, early, job, later, opening, words};
use crate::net::live;

struct Names;
impl opening::Names for Names {
    fn app(&self, n: &str) -> bool {
        let n = n.to_lowercase();
        let n = n.strip_prefix("the ").unwrap_or(&n).trim_end_matches(" app");
        ["notes", "calendar", "chrome", "firefox", "whatsapp", "music", "messages", "photos", "terminal", "slack", "mail", "calculator", "safari", "spotify", "chess", "maps", "clock", "zoom", "stocks", "reminders", "vs code"].contains(&n)
    }
    fn browser(&self, n: &str) -> bool { matches!(n.to_lowercase().as_str(), "chrome" | "firefox" | "safari") }
}

/// The first thing in code that would take this sentence, in the order in which a request goes through them.
fn taken(said: &str) -> String {
    let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap().and_hms_opt(15, 20, 0).unwrap().and_local_timezone(chrono::Local).unwrap();
    if let Some(w) = job::wish(said, now) { return format!("job {w:?}").chars().take(60).collect(); }
    if later::disabled_watch_for(said, true) { return "event".into(); }
    if let Some(f) = crate::platform::facts::asked(said) { return format!("fact {f:?}"); }
    if crate::agent::guard::listening_cue(said) { return "listening".into(); }
    if crate::agent::guard::bare_continue(said) { return "continue".into(); }
    let here = live::Here::new();
    let q = crate::agent::guard::question(said);
    if let Some(a) = answer::known(q, &here) { return format!("answer {a}"); }
    if let Some(a) = live::ask(q, &here) { return format!("live {a:?}").chars().take(70).collect(); }
    if crate::providers::limit::parse(said).is_some() { return "limit".into(); }
    let en = words::normalize(said);
    if let Some(p) = later::plan(en.as_deref().filter(|q| q.starts_with("set a timer for ")).unwrap_or(said), now) {
        return format!("later {}{} {}{:?}", p.when.at.format("%d %b %H:%M"), if p.when.every.is_some() { " every" } else { "" }, if p.remind { "remind " } else { "" }, p.text);
    }
    let split = early::split(said, true, &Names);
    let split = if split.done.is_empty() { en.as_deref().map(|e| early::split(e, true, &Names)).filter(|s| !s.done.is_empty() && s.rest.is_empty()).unwrap_or(split) } else { split };
    if !split.done.is_empty() { return format!("{} | {}", split.done.iter().map(|c| c.describe()).collect::<Vec<_>>().join(" + "), split.rest); }
    if let Some(c) = early::alone(said, &Names) { return format!("alone {}", c.describe()); }
    for r in [Some(said), en.as_deref()].into_iter().flatten() {
        for r in crate::agent::opening::less_and_less(r) {
            let low = plain(r).to_lowercase();
            if adjustment(low.trim_end_matches('।')).is_some() { return "adjust".into(); }
            if let Some(l) = local(r) { return format!("keys {l:?}"); }
            if let Some(s) = crate::platform::setting::requested(r) { return format!("setting {s}"); }
            if let Some(s) = sound(&light(&low)) { return format!("sound {s:?}"); }
            if let Some(n) = ends(&low) { return format!("quit {n:?}"); }
        }
    }
    if crate::platform::layout_requested(&plain(said).to_lowercase()) { return "window".into(); }
    "model".into()
}

/// Each line of the list, and the way it goes. An answer is written without what changes with the day.
#[test]
#[cfg(target_os = "macos")]
fn ordinary_sentences_go_the_right_way() {
    let mut wrong = vec![];
    let mut seen = 0;
    for (said, way) in include_str!("everyday.txt").lines().filter_map(|l| l.split_once("  =>  ")) {
        seen += 1;
        let got = taken(said);
        let got = if got.starts_with("answer ") { "answer" } else { got.trim_end() };
        if got != way { wrong.push(format!("{said}  =>  {got}, not {way}")); }
    }
    assert!(seen > 300, "only {seen} sentences");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore]
fn show_all() {
    for l in std::fs::read_to_string(std::env::var("EVERYDAY").unwrap()).unwrap().lines().filter(|l| !l.trim().is_empty()) { println!("{l}  =>  {}", taken(l)); }
}
