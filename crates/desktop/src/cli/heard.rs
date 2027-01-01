use super::*;
use agent::early::{self, Certain};

#[derive(PartialEq)]
enum Match {
    Open(Vec<Certain>),
    Answer(String),
    Command(Vec<String>),
    Fact(platform::facts::Fact),
    Other(String),
}

fn evidence(s: &mut Session, said: &str) -> Match {
    let normalized = agent::words::normalize(said);
    let said = normalized.as_deref().unwrap_or(said);
    if let Some(fact) = platform::facts::asked(said) { return Match::Fact(fact); }
    let lower = early::trim_fillers(said).to_lowercase();
    if crate::net::live::ask(agent::guard::question(said), &crate::net::live::Here::new()).is_some()
        || providers::limit::parse(said).is_some() || platform::setting::requested(said).is_some()
        || agent::later::mentions(said) || agent::cart::recognizes(said) || platform::layout_requested(&lower)
        || s.memory.match_shortcut(said).is_some()
        || lower.starts_with("when i say ") || lower.starts_with("whenever i say ") || agent::abroad::shortcut(said).is_some()
        || lower.split_whitespace().any(|w| matches!(w, "remember" | "forget" | "shortcuts" | "reminders" | "timer" | "scheduled"))
        || agent::shortcuts::volume_request(&lower) {
        return Match::Other(lower);
    }
    let split = early::split(said, true, s);
    if !split.done.is_empty() {
        // An agreed site can open while lookup still requires agreement on the search text.
        let search = matches!(split.done.as_slice(), [Certain::Site { .. }]) && agent::lookup::lookup(&split.rest).is_some();
        return if split.rest.is_empty() || search { Match::Open(split.done) } else { Match::Other(lower) };
    }
    if let Some(app) = early::alone(said, s) { return Match::Open(vec![app]); }
    if let Some(answer) = agent::answer::known(agent::guard::question(said), &crate::net::live::Here::new()) {
        return Match::Answer(answer);
    }

    if let Some(lines) = agent::local(said) { return Match::Command(lines); }
    // Resolve controls and menus once in the ordinary shortcut path, only for agreed words.
    Match::Other(lower)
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
    if !s.hearings.is_empty() && std::iter::once(first).chain(s.hearings.iter().map(String::as_str)).any(|h| {
        agent::guard::gives_up(h) || h.split_whitespace().any(|w| matches!(w.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase().as_str(), "not" | "never" | "don't" | "don’t" | "dont"))
    }) { return Ok(Choice::Conflict); }
    let mut chosen = None;
    let mut scanned = Vec::new();
    let mut matched = None;
    let start = std::time::Instant::now();
    let expired = || start.elapsed().as_millis() >= 2900 || gate.check().is_err();
    for said in std::iter::once(first.to_string()).chain(s.hearings.clone().into_iter().filter(|h| !h.eq_ignore_ascii_case(first))) {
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
            if chosen.is_some() || !s.hearings.is_empty() && !agent::hearing::agree(&mut matched, evidence(s, &said), ()) {
                return Ok(Choice::Conflict);
            }
            continue;
        };
        if matched.is_some() || expired() { return Ok(Choice::Conflict); }
        if !next.is_empty() { want.latest = true; want.oldest = false; want.biggest = false; }
        if scanned.contains(&(want.clone(), next)) { continue; }
        scanned.push((want.clone(), next));
        let hits = s.search_files(&want, &expired);
        gate.check()?;
        let Some(best) = hits.first() else {
            if !s.hearings.is_empty() { return Ok(Choice::Conflict); }
            continue;
        };
        if !agent::hearing::agree(&mut chosen, (best.path.clone(), next), (name, hits, said)) { return Ok(Choice::Conflict); }
    }
    gate.check()?;
    let Some(((_, next), (query, hits, said))) = chosen else {
        if files_allowed { s.history.file_search = None; }
        return Ok(Choice::Use(first.into()));
    };
    if expired() { return Ok(Choice::Conflict); }
    let proof = next.is_empty().then(|| beside::Proof::File {
        query: query.clone(), opened: hits[0].clone(), others: hits.iter().skip(1).take(5).cloned().collect(),
    });
    s.claim()?;
    let Some(message) = s.picked_file(query, hits, next, gate)? else { return Ok(Choice::Conflict) };
    s.beside = proof.and_then(|proof| beside::Check::new(s, first, &said, proof));
    Ok(Choice::Done(message))
}

#[test]
fn repair_observations() {
    use std::rc::Rc;
    use std::cell::Cell;
    struct Count(Rc<Cell<usize>>);
    impl session::Desktop for Count {
        fn attach(&mut self, _: Option<&str>) -> session::Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> session::Result<()> { unreachable!() }
        fn app(&self) -> String { "Desk".into() }
        fn read(&mut self) -> session::Result<Vec<session::Node>> { self.0.set(self.0.get()+1); Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &session::Op) -> session::Result<()> { unreachable!() }
    }
    let reads = Rc::new(Cell::new(0));
    let mut s = Session::new(Box::new(Count(reads.clone())), false);
    s.hearings.push("explain these".into());
    let _ = choose(&mut s, &mcp::Control::default(), "explain this", false);
    assert_eq!(reads.get(),0);
}
