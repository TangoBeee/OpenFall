// Only amounts returned by the provider count. Old usage rows can contain estimates.
use super::usage::Request;
use std::time::{Duration, Instant};
use crate::engine::session::Result;
use std::{fs, io::{self, BufRead, BufReader}, path::Path, sync::Mutex};

const FILE: &str = "daily-limit-usd";
const STOP: &str = "Daily API spending limit reached. New API calls stop until local midnight.";
const UNKNOWN: &str = "Provider reported no cost. The daily limit cannot include that call.";
const NEAR: &str = "At least 80% of the daily API spending limit has been used.";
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
    Some(match s.trim_end_matches('.') {
        "turn off the daily spending limit" => 0.,
        s => amount(s.strip_prefix("set ")?.trim_start_matches("my ").trim_start_matches("the ").strip_prefix("daily spending limit to ")?)?,
    })
}

pub fn command(words: &str, gate: &dyn crate::engine::session::Gate) -> Option<Result<String>> {
    let value = parse(words)?;
    Some((|| {
        gate.settle()?;
        let dir = super::config_dir().ok_or("No settings directory")?;
        fs::create_dir_all(&dir).and_then(|_| fs::write(dir.join(FILE), if value == 0. { "off".into() } else { value.to_string() }))
            .map_err(|_| "Could not save the spending limit.")?;
        Ok(if value == 0. { "Daily spending limit off.".into() } else { format!("Daily API limit set to ${value} per local day. Only reported costs count.") })
    })())
}

fn status(dir: &Path, day: u64) -> io::Result<Option<&'static str>> {
    let limit = match fs::read_to_string(dir.join(FILE)) {
        Ok(v) => amount(v.trim()).ok_or(io::ErrorKind::InvalidData)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if limit == 0. { return Ok(None); }
    let file = match fs::File::open(dir.join("usage.jsonl")) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Some("")),
        Err(e) => return Err(e),
    };
    let (mut total, mut carry) = (0.,0.);
    for line in BufReader::new(file).lines() {
        let (d,r): (u64, Request) = serde_json::from_str(&line?)?;
        if d == day {
            let cost = r.reported.unwrap_or_default() - carry;
            let next = total + cost;
            carry = (next - total) - cost;
            total = next;
        }
    }
    Ok(Some(if total >= limit { STOP } else if total >= limit * 0.8 { NEAR } else { "" }))
}

// Hold through usage::record. A streaming callback may itself need a model, so never wait.
static ACTIVE: Mutex<()> = Mutex::new(());
type Permit = Option<std::sync::MutexGuard<'static, ()>>;

fn reserve(dir: &Path) -> Result<Permit> {
    let fail = "Cannot verify the daily API spending limit.";
    match fs::read_to_string(dir.join(FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(v) if amount(v.trim()) == Some(0.) => return Ok(None),
        Err(_) => return Err(fail.into()),
        _ => {}
    }
    let permit = ACTIVE.try_lock().map_err(|_| "Waiting for the previous API call's cost. Try again shortly.")?;
    if status(dir, super::usage::day()).map_err(|_| fail)? == Some(STOP) { return Err(STOP.into()); }
    Ok(Some(permit))
}

pub fn begin() -> Result<Permit> {
    task_check()?;
    match super::config_dir() { Some(dir) => reserve(&dir), None => Ok(None) }
}

pub fn check() -> Result<()> { task_check()?; inspect(false) }
pub(super) fn inspect(missing: bool) -> Result<()> {
    let Some(dir) = super::config_dir() else { return Ok(()) };
    let Some(state) = status(&dir, super::usage::day()).map_err(|_| "Cannot verify the daily API spending limit.")? else { return Ok(()) };
    let message = if state == STOP { STOP } else if missing { UNKNOWN } else { state };
    if !message.is_empty() {
        if let Ok(mut notice) = NOTICE.lock() {
            if *notice != Some(message) { eprintln!("{message}"); }
            *notice = Some(message);
        }
    }
    if state == STOP { Err(STOP.into()) } else { Ok(()) }
}

#[test]
fn only_reported_dollars_stop_calls() {
    let dir = std::env::temp_dir().join(format!("limit-{}",std::process::id()));
    fs::create_dir(&dir).unwrap();
    let put = |d, cost| super::usage::append(&dir,d,Request::priced(cost)).unwrap();
    put(1,Some(10.));
    put(2,None);
    assert_eq!(status(&dir,1).unwrap(),None);
    fs::write(dir.join(FILE),"1").unwrap();
    assert_eq!(status(&dir,2).unwrap(),Some(""));
    put(2,Some(0.8));
    assert_eq!(status(&dir,2).unwrap(),Some(NEAR));
    put(2,Some(0.2));
    assert_eq!(status(&dir,2).unwrap(),Some(STOP));
    assert_eq!(status(&dir,3).unwrap(),Some(""));
    assert_eq!(parse("Set my daily spending limit to 5 dollars."),Some(5.));
    assert_eq!(parse("set the daily spending limit to $2.50"),Some(2.5));
    assert_eq!(parse("turn off the daily spending limit"),Some(0.));
    assert_eq!(parse("set daily spending limit to $4 and send it"),None);
    assert_eq!(amount("5 and pay"),None);
    let permit = reserve(&dir).unwrap().unwrap();
    std::thread::scope(|scope| assert!(scope.spawn(|| reserve(&dir).is_err()).join().unwrap()));
    put(super::usage::day(), Some(1.));
    drop(permit);
    assert_eq!(reserve(&dir).unwrap_err(), STOP);
    fs::remove_file(dir.join(FILE)).unwrap();
    fs::remove_file(dir.join("usage.jsonl")).unwrap();
    fs::remove_dir(dir).unwrap();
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
        assert!(begin().is_err());
    }
    assert!(task_check().is_ok());
}

#[derive(Default)]
pub(crate) struct Budget {
    until: Option<Instant>,
    remaining: Option<f64>,
    unknown: bool,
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
            unknown: false,
        }
    }
    pub(super) fn charge(&mut self, cost: Option<f64>) {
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
