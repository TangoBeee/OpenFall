use super::*;
use agent::early::{self, Certain};

#[derive(PartialEq)]
enum Match {
    Open(Vec<Certain>),
    Answer(String),
    Command(Vec<String>),
    Control(usize),
    Fact(platform::facts::Fact),
    Other(String),
}

fn evidence(s: &mut Session, gate: &dyn session::Gate, said: &str) -> Option<Match> {
    let normalized = agent::words::normalize(said);
    let said = normalized.as_deref().unwrap_or(said);
    if let Some(fact) = platform::facts::asked(said) { return Some(Match::Fact(fact)); }
    let lower = early::trim_fillers(said).to_lowercase();
    if crate::net::live::ask(agent::guard::question(said), &crate::net::live::Here::new()).is_some()
        || providers::limit::parse(said).is_some() || platform::setting::requested(said).is_some()
        || agent::later::mentions(said) || agent::cart::recognizes(said) || platform::layout_requested(&lower)
        || lower.split_whitespace().any(|w| matches!(w, "remember" | "forget" | "reminders" | "timer" | "scheduled"))
        || agent::shortcuts::volume_request(&lower) {
        return Some(Match::Other(lower));
    }
    let split = early::split(said, true, s);
    if !split.done.is_empty() {
        // An agreed site can open while lookup still requires agreement on the search text.
        let search = matches!(split.done.as_slice(), [Certain::Site { .. }]) && agent::lookup::lookup(&split.rest).is_some();
        return Some(if split.rest.is_empty() || search { Match::Open(split.done) } else { Match::Other(lower) });
    }
    if let Some(app) = early::alone(said, s) { return Some(Match::Open(vec![app])); }
    if let Some(answer) = agent::answer::known(agent::guard::question(said), &crate::net::live::Here::new()) {
        return Some(Match::Answer(answer));
    }

    if let Some(label) = lower.strip_prefix("click ") {
        s.look_first(gate).ok()?;
        return s.only(label, false).map(Match::Control);
    }
    if let Some(lines) = agent::local(said) { return Some(Match::Command(lines)); }
    if agent::lookup::lookup(said).is_some() { return Some(Match::Other(lower)); }
    if lower.split_whitespace().count() < 5 && !s.demo && s.look_first(gate).is_ok() {
        if let Some(id) = s.only_control(&lower) { return Some(Match::Control(id)); }
        if let Some(path) = s.command_called(&lower, gate) { return Some(Match::Other(path)); }
    }
    None
}

// Only promote a complete, harmless alternative. Leave the original words on the session for risk checks.
fn promote(s: &Session, first: &str, best: Option<(Match, String)>) -> Option<String> {
    match best {
        None => Some(first.into()),
        Some((_, said)) if said == first => Some(said),
        Some((Match::Answer(_) | Match::Fact(_), said)) => Some(said),
        Some((Match::Control(id), said)) if s.harmless_click(id) => Some(said),
        Some((Match::Open(steps), said)) if matches!(&steps[..], [Certain::App(_)]) => Some(said),
        Some((Match::Open(steps), said)) if matches!(&steps[..], [Certain::Keys(_)]) && agent::local(&said).is_some_and(|l| l.iter().all(|c| c.starts_with("scroll "))) => Some(said),
        Some((Match::Open(steps), said)) if matches!(&steps[..], [Certain::Keys(_)])
            && matches!(early::trim_fillers(&said).to_lowercase().as_str(), "new tab" | "next tab" | "previous tab" | "new window") => Some(said),
        Some((Match::Command(lines), said)) if lines.iter().all(|l| l.starts_with("scroll ")) => Some(said),
        _ => None,
    }
}

fn follow(s: &str) -> &'static str {
    match s {
        "is this the latest" | "is this the latest one" | "is it the latest" | "is this the newest" => "check",
        "not this one" | "not that one" | "the other one" => "other",
        "the one before" | "the previous one" => "before",
        "there is a newer one" | "there's a newer one" | "this is not the latest one" | "this isn't the latest one" => "newer",
        _ if s.ends_with(" this is not the latest one") && s.contains("one more") => "newer",
        _ => "",
    }
}

pub(super) enum Choice { Use(String), Conflict, Done(String) }

pub(super) fn choose(s: &mut Session, gate: &dyn session::Gate, first: &str, files_allowed: bool) -> session::Result<Choice> {
    use platform::files;
    let mut chosen = None;
    let mut scanned = Vec::new();
    let mut matched = None;
    let start = std::time::Instant::now();
    let expired = || start.elapsed().as_millis() >= 2900 || gate.check().is_err();
    for said in std::iter::once(first.to_string()).chain(s.hearings.clone()) {
        let clean = early::trim_fillers(&said).to_lowercase();
        let mut next = follow(&clean);
        if files_allowed && agent::words::follow(&clean) == Some(agent::words::Follow::Next)
            && s.last_change().is_some_and(|c| s.history.file_search.as_ref().is_some_and(|(_,_,key)| c.file(*key))) { next = "before"; }
        if let Some(subject) = clean.strip_prefix("is the latest ").or_else(|| clean.strip_prefix("is this the latest ")) {
            if s.history.file_search.as_ref().is_some_and(|(_, q, _)| files::want(q).is_some_and(|w| w.words.join(" ") == subject)) { next = "check"; }
        }
        let query = if let Some((when, query, _)) = &s.history.file_search {
            if !next.is_empty() && when.elapsed().is_ok_and(|d| d.as_secs() < 300) { format!("find {query}") }
            else { next = ""; clean.clone() }
        } else { clean.clone() };
        let Some((name, mut want)) = files_allowed.then(|| files::request(&query)).flatten() else {
            if !s.hearings.is_empty() {
                if agent::guard::gives_up(&said) { return Ok(Choice::Conflict); }
                if let Some(hit) = evidence(s, gate, &said) {
                    if !agent::hearing::agree(&mut matched, hit, said) { return Ok(Choice::Conflict); }
                }
            }
            continue;
        };
        if expired() { return Ok(Choice::Conflict); }
        if !next.is_empty() { want.oldest = false; want.biggest = false; }
        if scanned.contains(&(want.clone(), next)) { continue; }
        scanned.push((want.clone(), next));
        let hits = s.search_files(&want, &expired);
        gate.check()?;
        let Some(best) = hits.first() else { continue };
        if !agent::hearing::agree(&mut chosen, (best.path.clone(), next), (name, hits, said)) { return Ok(Choice::Conflict); }
    }
    gate.check()?;
    let Some(((_, next), (query, hits, said))) = chosen else {
        if files_allowed { s.history.file_search = None; }
        return Ok(promote(s, first, matched).map_or(Choice::Conflict, Choice::Use));
    };
    if expired() || matched.is_some() { return Ok(Choice::Conflict); }
    let proof = next.is_empty().then(|| beside::Proof::File {
        query: query.clone(), opened: hits[0].clone(), others: hits.iter().skip(1).take(5).cloned().collect(),
    });
    let Some(message) = s.picked_file(query, hits, next, gate)? else { return Ok(Choice::Conflict) };
    s.beside = proof.and_then(|proof| beside::Check::new(s, first, &said, proof));
    Ok(Choice::Done(message))
}
