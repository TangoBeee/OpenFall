// Counts what API keys cost today: the provider's own figure, or its token counts at the list price.
use std::time::{Duration, Instant};
use crate::engine::session::{Gate, Result};
use std::{fs, path::Path, sync::Mutex};
#[cfg(test)]
use std::io::Write;

const FILE: &str = "daily-limit-usd";
const STOP: &str = "Today's API spending limit is reached. To go on, say “set my daily spending limit to 10 dollars”.";
const QUESTION: &str = "Today's API spending limit is reached. Go on using your API key today?";
const NEAR: &str = "80% of today's API spending limit is used.";
/// Longer than any question waits for its answer.
const STALE: Duration = Duration::from_secs(240);
static NOTICE: Mutex<Option<&'static str>> = Mutex::new(None);

pub fn notice() -> Option<&'static str> { NOTICE.lock().ok()?.take() }

fn amount(s: &str) -> Option<f64> {
    if s == "off" { return Some(0.); }
    dollars(s).filter(|v| *v > 0.)
}

fn dollars(s: &str) -> Option<f64> {
    let s = s.strip_suffix(" dollars").unwrap_or(s).trim_start_matches('$');
    if !s.chars().all(|c| c.is_ascii_digit() || c == '.') { return None; }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub(crate) fn parse(words: &str) -> Option<f64> {
    let s = words.trim().to_lowercase();
    let s = s.trim_end_matches(['.', '!', '।']);
    if let Some(said) = crate::agent::abroad::spending(s) { return amount(&said); }
    Some(match s {
        "turn off the daily spending limit" => 0.,
        s => amount(s.strip_prefix("set ")?.trim_start_matches("my ").trim_start_matches("the ").strip_prefix("daily spending limit to ")?)?,
    })
}

pub fn command(words: &str, gate: &dyn crate::engine::session::Gate) -> Option<Result<String>> {
    let value = parse(words)?;
    Some((|| {
        gate.settle()?;
        let dir = super::config_dir().ok_or("No settings directory")?;
        set(&dir, value)
    })())
}

fn set(dir: &Path, value: f64) -> Result<String> {
    let next = dir.join(format!(".{FILE}-{}", std::process::id()));
    fs::create_dir_all(dir)
        .and_then(|_| fs::write(&next, if value == 0. { "off".into() } else { value.to_string() }))
        .and_then(|_| fs::rename(next, dir.join(FILE)))
        .map_err(|_| "Could not save the spending limit.")?;
    Ok(if value == 0. { "Daily spending limit off.".into() } else { format!("Daily API spending limit: ${value}.") })
}

// A file that cannot be read never stops the person's work: the usual limit holds.
fn maximum(dir: &Path) -> f64 {
    fs::read_to_string(dir.join(FILE)).ok().and_then(|v| amount(v.trim())).unwrap_or(5.)
}

fn decision(dir: &Path, day: u64) -> std::path::PathBuf {
    dir.join(format!("daily-api-approval-{day}"))
}

fn approved(dir: &Path, day: u64) -> bool {
    fs::read_to_string(decision(dir, day)).is_ok_and(|s| s == "yes")
}

fn status(dir: &Path, day: u64) -> &'static str {
    let limit = maximum(dir);
    if limit == 0. { return ""; }
    let (total, _) = super::usage::spent_on(dir, day);
    // Decimal sums can end a fraction of a cent short.
    if total + 1e-9 >= limit {
        if approved(dir, day) { "" } else { STOP }
    } else if total >= limit * 0.8 { NEAR } else { "" }
}

/// Asked once a day. Without an answer, the next task may ask again.
fn confirm(dir: &Path, day: u64, ask: impl FnOnce() -> Result<()>) -> Result<()> {
    if approved(dir, day) { return Ok(()); }
    let file = decision(dir, day);
    let claim = file.with_extension("asking");
    // A question that ended with its process holds nothing up.
    if fs::metadata(&claim).is_ok_and(|m| m.len() == 0 && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|e| e > STALE))) {
        let _ = fs::remove_file(&claim);
    }
    // Claimed before it is asked, so that two tasks never ask at once.
    fs::OpenOptions::new().create_new(true).write(true).open(&claim).map_err(|_| STOP)?;
    // Read again after claiming. A torn answer is neither permission nor a refusal.
    let answer = match fs::read(&file).as_deref() {
        Ok(b"yes") => Ok(()),
        Ok(b"no") => Err(STOP.into()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(STOP.into()),
        _ => match ask() {
            Ok(()) => { let _ = fs::write(&file, "yes"); Ok(()) }
            Err(e) if e == crate::mcp::NO => { let _ = fs::write(&file, "no"); Err(STOP.into()) }
            Err(e) => Err(e),
        },
    };
    let _ = fs::remove_file(claim);
    answer
}

/// The tests never read or write the person's own numbers.
pub(super) fn home() -> Option<std::path::PathBuf> {
    if cfg!(test) { std::env::var_os("OPENFALL_HOME").map(Into::into) } else { super::config_dir() }
}

/// Nothing may be spent now without asking.
pub fn reached() -> bool { home().is_some_and(|dir| status(&dir, super::usage::day()) == STOP) }

/// Before each request with an API key. Calls side by side are fine: a limit may be passed by the ones under way.
pub fn begin(gate: &dyn Gate) -> Result<()> {
    task_check()?;
    let Some(dir) = home() else { return Ok(()) };
    let day = super::usage::day();
    if status(&dir, day) != STOP { return Ok(()); }
    if super::BRIEF.get() { return Err(STOP.into()); }
    gate.settle()?;
    if gate.waiting() { return Err("The person said something new".into()); }
    confirm(&dir, day, || gate.confirm(QUESTION, "API spending", QUESTION).map(|_| ()))
}

pub(super) fn inspect() {
    let near = home().is_some_and(|dir| status(&dir, super::usage::day()) == NEAR);
    if let Ok(mut notice) = NOTICE.lock() { if near { *notice = Some(NEAR); } }
}

pub fn summary_in(dir: &Path) -> String {
    let day = super::usage::day();
    let (total, unknown) = super::usage::spent_on(dir, day);
    let limit = maximum(dir);
    let cap = if limit == 0. { ", no limit".into() } else { format!(" of ${limit:.2}") };
    format!("${total:.2}{cap}{}", if unknown { ", some prices unknown" } else { "" })
}

pub fn summary() -> String {
    home().map(|d| summary_in(&d)).unwrap_or_else(|| "$0.00 of $5.00".into())
}

pub fn set_text_in(dir: &Path, value: &str) -> Result<String> {
    let v = value.trim().to_lowercase();
    set(dir, amount(&v).ok_or("Enter a positive dollar amount or off.")?)
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub fn set_text(value: &str) -> Result<String> {
    let dir = home().ok_or("No settings directory")?;
    set_text_in(&dir, value)
}

pub(crate) fn cli(args: &[String]) -> Result<()> {
    let dir = super::config_dir().ok_or("No settings directory")?;
    match args {
        [] => println!("{}", summary_in(&dir)),
        [value] => println!("{}", set_text_in(&dir, value)?),
        _ => return Err("openfall spending [dollars|off]".into()),
    }
    Ok(())
}

#[test]
fn a_daily_limit_asks_once_and_never_blocks_by_mistake() {
    let dir = std::env::temp_dir().join(format!("limit-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let put = |d, cost| super::usage::append(&dir, d, &super::usage::Request::priced(cost)).unwrap();
    let day = super::usage::day();
    put(day - 1, Some(10.));
    put(day, None);
    assert_eq!(super::usage::spent_on(&dir, day), (0., true));
    assert_eq!(status(&dir, day), "");
    put(day, Some(4.));
    assert_eq!(status(&dir, day), NEAR);
    // Half a line of another task is passed over.
    fs::OpenOptions::new().append(true).open(dir.join("usage.jsonl")).unwrap().write_all(b"[1,{\"inp\n").unwrap();
    put(day, Some(1.));
    assert_eq!(status(&dir, day), STOP);
    // No answer: the next task may ask. A no holds for the day, and so does a yes.
    assert!(confirm(&dir, day, || Err(crate::mcp::SILENT.into())).is_err());
    assert_eq!(confirm(&dir, day, || { assert_eq!(confirm(&dir, day, || panic!("asked twice at once")).unwrap_err(), STOP); Err(crate::mcp::NO.into()) }).unwrap_err(), STOP);
    assert_eq!(confirm(&dir, day, || panic!("already said no")).unwrap_err(), STOP);
    assert_eq!(status(&dir, day), STOP);
    fs::remove_file(decision(&dir, day)).unwrap();
    assert!(confirm(&dir, day, || Ok(())).is_ok());
    assert_eq!(status(&dir, day), "");
    assert_eq!(status(&dir, day + 1), "");
    fs::remove_file(decision(&dir, day)).unwrap();
    fs::write(decision(&dir, day), "ye").unwrap();
    assert!(confirm(&dir, day, || Ok(())).is_ok());
    // More money, and a broken setting falls back to the usual limit.
    assert_eq!(set_text_in(&dir, "20").unwrap(), "Daily API spending limit: $20.");
    assert!(summary_in(&dir).contains("of $20.00"));
    assert_eq!(set_text_in(&dir, "off").unwrap(), "Daily spending limit off.");
    assert!(summary_in(&dir).contains("no limit"));
    assert!(set_text_in(&dir, "nope").is_err());
    set(&dir, 20.).unwrap();
    assert_eq!(status(&dir, day), "");
    fs::write(dir.join(FILE), "?").unwrap();
    assert_eq!(maximum(&dir), 5.);
    assert_eq!(parse("Set my daily spending limit to 5 dollars."),Some(5.));
    assert_eq!(parse("set the daily spending limit to $2.50"),Some(2.5));
    assert_eq!(parse("turn off the daily spending limit"),Some(0.));
    assert_eq!(parse("set daily spending limit to $4 and send it"),None);
    for (said, value) in [("Pon mi límite diario de gasto en 5 dólares.", 5.), ("mets ma limite de dépenses quotidienne à 2,50 dollars", 2.5), ("Setze mein tägliches Ausgabenlimit auf 10 Dollar", 10.), ("defina meu limite diário de gastos para $8", 8.), ("मेरी रोज़ की खर्च सीमा ५ डॉलर करो", 5.), ("meri daily kharch limit 7 dollar karo", 7.), ("quita el límite diario de gasto", 0.), ("schalte das tageslimit aus", 0.)] { assert_eq!(parse(said), Some(value), "{said}"); }
    for said in ["pon mi límite diario de gasto en 5 dólares y mándalo", "was ist mein tageslimit", "quita el límite", "mets ma limite de dépenses quotidienne à zéro"] { assert_eq!(parse(said), None, "{said}"); }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn long_task_budget() {
    let now = std::time::Instant::now();
    let mut b = Budget::new("Work through the list for at most two hours.", now);
    assert!(b.check(now + std::time::Duration::from_secs(7199)).is_ok());
    assert!(b.check(now + std::time::Duration::from_secs(7200)).is_err());
    b = Budget::new("Find a book for at most $8", now);
    assert!(b.remaining.is_none());
    b = Budget::new("Fill the table, API budget $0.50", now);
    b.charge(Some(0.25));
    assert!(b.check(now).is_ok());
    b.charge(Some(0.25));
    assert!(b.check(now).is_err());
    let mut missing = Budget::new("Edit, spend at most 2 dollars on API calls", now);
    missing.charge(None);
    assert!(missing.check(now).is_err());
    {
        let _task = task("Write notes, API budget $1");
        crate::agent::private_flag().budget.lock().unwrap().charge(Some(1.));
        assert!(task_check().is_err());
    }
    assert!(task_check().is_ok());
}

#[derive(Default)]
pub(crate) struct Budget {
    until: Option<Instant>,
    remaining: Option<f64>,
    unknown: bool,
    pool: String,
}

impl Budget {
    fn new(request: &str, now: Instant) -> Self {
        let low = request.trim().trim_end_matches(['.', '!']).to_lowercase();
        let seconds = ["at most ", "no more than ", "time limit "].iter()
            .find_map(|p| crate::agent::later::task_seconds(low.rsplit_once(p)?.1));
        // A price for something on the screen is never an API budget.
        let price = low.rsplit_once("api budget ").map(|(_, s)| s)
            .or_else(|| low.strip_suffix(" on api calls")?.rsplit_once("spend at most ").map(|(_, s)| s));
        Self {
            until: seconds.and_then(|s| now.checked_add(Duration::from_secs(s))),
            remaining: price.and_then(dollars),
            unknown: false, pool:String::new(),
        }
    }
    pub(super) fn charge(&mut self, cost: Option<f64>) {
        if !self.pool.is_empty() {
            let n = cost.filter(|n| n.is_finite() && *n >= 0.).unwrap_or(f64::NAN);
            if balance(&self.pool,None,n).is_err() { self.unknown = true; }
        }
        if let Some(left) = &mut self.remaining {
            if let Some(n) = cost.filter(|n| n.is_finite() && *n >= 0.) {
                *left -= n;
                // Decimal charges can leave a fraction of a cent from rounding alone.
                if *left <= n * 1e-10 { *left = 0.; }
            }
            else { self.unknown = true; }
        }
    }
    fn check(&self, now: Instant) -> Result<()> {
        if !self.pool.is_empty() { balance(&self.pool,None,0.)?; }
        if self.until.is_some_and(|t| now >= t) { return Err("Task time limit reached.".into()); }
        if self.unknown { return Err("Stopped because the provider did not report a cost for this task.".into()); }
        if self.remaining.is_some_and(|n| n <= 0.) { return Err("Task API spending limit reached.".into()); }
        Ok(())
    }
}

pub(crate) struct Task(std::sync::Arc<crate::agent::TaskState>);
impl Drop for Task {
    fn drop(&mut self) { *self.0.budget.lock().unwrap() = Budget::default(); }
}

pub(crate) fn task(request: &str) -> Task {
    let state = crate::agent::private_flag();
    *state.budget.lock().unwrap() = Budget::new(request, Instant::now());
    Task(state)
}

pub(crate) fn task_check() -> Result<()> {
    crate::agent::private_flag().budget.lock().unwrap().check(Instant::now())
}

#[test]
fn long_task_decimal_budget() {
    let now = Instant::now();
    let mut b = Budget::new("Sort rows, API budget $1", now);
    for _ in 0..10 { b.charge(Some(0.10)); }
    assert!(b.check(now).is_err());
}

#[test]
fn long_task_zero_budget() {
    let now = Instant::now();
    for request in ["Sort rows, API budget $0.00", "Sort rows, spend at most 0 dollars on API calls"] {
        assert!(Budget::new(request, now).check(now).is_err());
    }
}

pub(crate) fn limited(text: &str) -> bool { Budget::new(text,Instant::now()).remaining.is_some() }

// A fixed-size balance. Reopen under the lock on every check and every charge.
fn balance(id: &str, initial: Option<f64>, cost: f64) -> Result<f64> {
    use std::io::{Read, Write, Seek};
    let fail = "Could not check the shared API budget.";
    if id.is_empty() || id.len()>50 || !id.bytes().all(|b| b.is_ascii_digit()) { return Err(fail.into()); }
    let mut file = crate::engine::acting_lock::balance_file(&format!("parts-{id}.lock"),initial.is_some()).map_err(|_|fail)?;
    let mut bytes = [0;8];
    let left = match initial {
        Some(n) if file.metadata().map_err(|_| fail)?.len()==0 => n,
        Some(_) => return Err(fail.into()),
        None => { file.read_exact(&mut bytes).map_err(|_| fail)?; f64::from_le_bytes(bytes) }
    };
    let next = left-cost;
    if initial.is_some() || cost != 0. {
        file.rewind().and_then(|_| file.write_all(&next.to_le_bytes())).map_err(|_| fail)?;
    }
    if !next.is_finite() || next <= cost*1e-10 { return Err("Task API spending limit reached.".into()); }
    Ok(next)
}

pub(crate) fn pool() -> Result<String> {
    let state = crate::agent::private_flag();
    let budget = state.budget.lock().unwrap();
    budget.check(Instant::now())?;
    let Some(n) = budget.remaining else { return Ok(String::new()) };
    let id = format!("{}{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
    balance(&id,Some(n),0.)?;
    Ok(id)
}

pub(crate) fn join_pool(id: String) -> Result<()> {
    if !id.is_empty() {
        balance(&id,None,0.)?;
        crate::agent::private_flag().budget.lock().unwrap().pool = id;
    }
    Ok(())
}

#[test]
fn workers_same_budget() {
    use crate::providers::limit::*;
    let _task = task("Find fares and check weather, API budget $1");
    let pool = pool().unwrap();
    let charge = |amount| {
        let state = std::sync::Arc::new(crate::agent::TaskState::default());
        let _scope = crate::agent::Privacy::enter(&state,false);
        let _child = task("check weather");
        join_pool(pool.clone()).unwrap();
        state.budget.lock().unwrap().charge(Some(amount));
    };
    charge(0.4);
    charge(0.6);
    assert!(join_pool(pool).is_err());
}
