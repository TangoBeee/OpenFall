//! Voice and text command parsing for learning by watching, plus one-time review/correction.
use super::{Routine, store::Store};
use crate::engine::session::Result;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    StartWatching,
    StopWatching,
    List,
    Rename { old: String, new: String },
    Delete { name: String },
    Run { name: String, values: BTreeMap<String, String>, raw_tail: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewReply {
    Save(Option<String>),
    Discard,
    RemoveStep(usize),
    RenameStep { index: usize, summary: String },
    RenameRoutine(String),
}

/// Fast check: could this utterance be a watch/routine command?
/// Keeps ordinary requests at zero disk/alloc cost.
pub fn might_be_watch(text: &str) -> bool {
    let low = text.trim().to_ascii_lowercase();
    let s = low.strip_prefix("please ").unwrap_or(&low);
    s.starts_with("watch me")
        || s.starts_with("start watching")
        || s.starts_with("learn by watching")
        || s.starts_with("stop recording")
        || s.starts_with("learn this")
        || s.starts_with("watch how i")
        || s.starts_with("record a routine")
        || s.starts_with("stop watching")
        || s.starts_with("finish recording")
        || s.contains("routine")
        || s.starts_with("do my ")
        || s.starts_with("run my ")
}

/// Parse explicit start/stop/list/rename/delete commands (no disk access).
pub fn parse_control(text: &str) -> Option<Command> {
    let trimmed = text.trim().trim_end_matches(['.', '!', '?']);
    let low = trimmed.to_ascii_lowercase();
    let s = low.strip_prefix("please ").unwrap_or(&low).trim();

    if matches!(
        s,
        "watch me" | "learn this" | "watch how i do this" | "record a routine" | "start watching" | "learn by watching"
    ) {
        return Some(Command::StartWatching);
    }
    if matches!(s, "stop watching" | "finish recording" | "stop recording") {
        return Some(Command::StopWatching);
    }
    if matches!(
        s,
        "list routines" | "list my routines" | "show routines" | "show my routines" | "what routines do you know" | "my routines"
    ) {
        return Some(Command::List);
    }
    if let Some(rest) = strip_ci_prefix(trimmed, &["rename routine ", "rename my routine "]) {
        if let Some((old, new)) = split_ci(rest, " to ") {
            let (old, new) = (old.trim().trim_matches('"'), new.trim().trim_matches('"'));
            if !old.is_empty() && !new.is_empty() {
                return Some(Command::Rename { old: old.into(), new: new.into() });
            }
        }
    }
    if let Some(rest) = strip_ci_prefix(trimmed, &["delete routine ", "delete my routine ", "forget routine ", "forget my routine ", "remove routine ", "remove my routine "]) {
        let name = rest.trim().trim_matches('"');
        if !name.is_empty() {
            return Some(Command::Delete { name: name.into() });
        }
    }
    None
}

/// Match a spoken/typed request against saved routines, e.g.
/// "do my weekly report", "run my weekly report for 2026-06-01", "run routine weekly report with date 2026-06-01",
/// or saying the exact routine name ("weekly report").
pub fn match_run(text: &str, store: &Store) -> Result<Option<(Routine, BTreeMap<String, String>)>> {
    let trimmed = text.trim().trim_end_matches(['.', '!', '?']);
    let prefixed = strip_ci_prefix(
        trimmed,
        &["do my ", "run my ", "run routine ", "do routine ", "run the routine ", "do the routine "],
    );
    let rest = prefixed.unwrap_or(trimmed);
    if rest.is_empty() {
        return Ok(None);
    }
    let names = store.list()?;
    if names.is_empty() {
        return Ok(None);
    }
    let rest_low = rest.to_ascii_lowercase();
    // Pick the longest matching saved routine name at the start of `rest`.
    let mut best: Option<&String> = None;
    for name in &names {
        let nl = name.to_ascii_lowercase();
        let matched = if prefixed.is_some() {
            rest_low == nl || rest_low.starts_with(&format!("{nl} "))
        } else {
            rest_low == nl
        };
        if matched && best.is_none_or(|b| name.len() > b.len()) {
            best = Some(name);
        }
    }
    let Some(matched_name) = best else { return Ok(None) };
    let routine = store.load(matched_name)?;
    let tail = rest[matched_name.len()..].trim();
    let values = extract_values(tail, &routine);
    Ok(Some((routine, values)))
}

/// Extract parameter overrides from the tail of a run request, e.g.
/// "with date 2026-06-01", "for 2026-06-01", "date=2026-06-01 file=q2.pdf".
pub fn extract_values(tail: &str, routine: &Routine) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let tail = tail.trim();
    if tail.is_empty() {
        return values;
    }
    // 1. Explicit key=value pairs.
    let mut found_kv = false;
    for tok in tail.split_whitespace() {
        if let Some((k, v)) = tok.split_once('=') {
            if !k.is_empty() && !v.is_empty() {
                values.insert(k.to_ascii_lowercase(), v.trim_matches('"').to_string());
                found_kv = true;
            }
        }
    }
    if found_kv {
        return values;
    }
    // 2. Spoken "with <param> <value>" or "for <value>".
    let cleaned = strip_ci_prefix(tail, &["with ", "for ", "using "]).unwrap_or(tail).trim();
    for p in &routine.params {
        let key_prefix = format!("{} ", p.key);
        let label_prefix = format!("{} ", p.label);
        if let Some(val) = strip_ci_prefix(cleaned, &[&key_prefix, &label_prefix]) {
            let val = val.trim().trim_matches('"');
            if !val.is_empty() {
                values.insert(p.key.clone(), val.to_string());
                return values;
            }
        }
    }
    // 3. Single bare value ("do my weekly report for 2026-06-01"): bind to the first parameter.
    if let Some(first) = routine.params.first() {
        let val = cleaned.trim_matches('"');
        if !val.is_empty() {
            values.insert(first.key.clone(), val.to_string());
        }
    }
    values
}

/// Parse a voice/text reply to the one-time routine review prompt.
pub fn parse_review_reply(text: &str) -> Option<ReviewReply> {
    let trimmed = text.trim().trim_end_matches(['.', '!', '?']);
    let low = trimmed.to_ascii_lowercase();
    if matches!(low.as_str(), "yes" | "yeah" | "yep" | "save" | "save it" | "looks good" | "ok" | "okay") {
        return Some(ReviewReply::Save(None));
    }
    if matches!(low.as_str(), "no" | "nope" | "cancel" | "discard" | "never mind" | "forget it") {
        return Some(ReviewReply::Discard);
    }
    if let Some(rest) = strip_ci_prefix(trimmed, &["remove step ", "delete step ", "drop step "]) {
        if let Ok(n) = rest.trim().parse::<usize>() {
            if n >= 1 {
                return Some(ReviewReply::RemoveStep(n - 1));
            }
        }
    }
    if let Some(rest) = strip_ci_prefix(trimmed, &["change step ", "rename step "]) {
        if let Some((num, desc)) = split_ci(rest, " to ") {
            if let Ok(n) = num.trim().parse::<usize>() {
                let desc = desc.trim().trim_matches('"');
                if n >= 1 && !desc.is_empty() {
                    return Some(ReviewReply::RenameStep { index: n - 1, summary: desc.to_string() });
                }
            }
        }
    }
    if let Some(rest) = strip_ci_prefix(trimmed, &["call it ", "name it ", "save as ", "save it as "]) {
        let name = rest.trim().trim_matches('"');
        if !name.is_empty() {
            return Some(ReviewReply::Save(Some(name.to_string())));
        }
    }
    if let Some(rest) = strip_ci_prefix(trimmed, &["rename to ", "rename it to "]) {
        let name = rest.trim().trim_matches('"');
        if !name.is_empty() {
            return Some(ReviewReply::RenameRoutine(name.to_string()));
        }
    }
    None
}

/// Apply a review correction to a draft routine. Returns `Ok(Some(saved_msg))` when confirmed,
/// `Ok(None)` when discarded, or `Err(updated_summary)` when modified and needing re-confirmation.
pub fn apply_review(draft: &mut Routine, reply: ReviewReply, store: &Store) -> std::result::Result<Option<String>, String> {
    match reply {
        ReviewReply::Discard => Ok(None),
        ReviewReply::Save(maybe_name) => {
            if let Some(n) = maybe_name {
                draft.name = n;
            }
            if draft.name.trim().is_empty() {
                return Err("What should I call this routine?".into());
            }
            store.save(draft)?;
            Ok(Some(format!("Saved routine “{}”.", draft.name)))
        }
        ReviewReply::RemoveStep(idx) => {
            if idx < draft.steps.len() {
                draft.steps.remove(idx);
                Err(draft.plain_summary())
            } else {
                Err(format!("There is no step {}. {}", idx + 1, draft.plain_summary()))
            }
        }
        ReviewReply::RenameStep { index, summary } => {
            if let Some(step) = draft.steps.get_mut(index) {
                step.summary = summary;
                Err(draft.plain_summary())
            } else {
                Err(format!("There is no step {}. {}", index + 1, draft.plain_summary()))
            }
        }
        ReviewReply::RenameRoutine(name) => {
            draft.name = name;
            Err(draft.plain_summary())
        }
    }
}

fn strip_ci_prefix<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    let low = text.to_ascii_lowercase();
    for p in prefixes {
        if low.starts_with(&p.to_ascii_lowercase()) {
            return Some(&text[p.len()..]);
        }
    }
    None
}

fn split_ci<'a>(text: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let low = text.to_ascii_lowercase();
    let idx = low.find(&sep.to_ascii_lowercase())?;
    Some((&text[..idx], &text[idx + sep.len()..]))
}
