// Only amounts returned by the provider count. Old usage rows can contain estimates.
use super::usage::Request;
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
    let s = s.strip_suffix(" dollars").unwrap_or(s).trim_start_matches('$');
    if !s.chars().all(|c| c.is_ascii_digit() || c == '.') { return None; }
    s.parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.)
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
    match super::config_dir() { Some(dir) => reserve(&dir), None => Ok(None) }
}

pub fn check() -> Result<()> { inspect(false) }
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
