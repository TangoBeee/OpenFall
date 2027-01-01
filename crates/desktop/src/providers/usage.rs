//! One numeric record per request. Never persist prompts, server names or headers.
use crate::engine::session::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::Path,
};

#[derive(Default, Serialize, Deserialize, Debug, PartialEq)]
pub struct Request {
    input: u64,
    output: u64,
    cached: u64,
    writes: u64,
    usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reported: Option<f64>,
    #[serde(default)]
    api: bool,
}

impl Request {
    #[cfg(test)]
    pub(super) fn priced(reported: Option<f64>) -> Self { Self { usd: reported, reported, api: true, ..Default::default() } }

    /// Merge cumulative snapshots, including the separate message start and delta.
    pub fn observe(&mut self, event: &Value) {
        let g = &event["usageMetadata"];
        if g.is_object() {
            self.input = g["promptTokenCount"].as_u64().unwrap_or(self.input);
            self.cached = g["cachedContentTokenCount"].as_u64().unwrap_or(self.cached);
            self.output = g["candidatesTokenCount"]
                .as_u64()
                .or_else(|| g["responseTokenCount"].as_u64())
                .unwrap_or(0)
                .saturating_add(g["thoughtsTokenCount"].as_u64().unwrap_or(0));
            return;
        }
        let u = [
            &event["message"]["usage"],
            &event["response"]["usage"],
            &event["usage"],
            event,
        ]
        .into_iter()
        .find(|v| v.is_object())
        .unwrap_or(event);
        self.input = u["input_tokens"]
            .as_u64()
            .or_else(|| u["prompt_tokens"].as_u64())
            .unwrap_or(self.input);
        self.output = u["output_tokens"]
            .as_u64()
            .or_else(|| u["completion_tokens"].as_u64())
            .unwrap_or(self.output);
        self.cached = u["input_tokens_details"]["cached_tokens"]
            .as_u64()
            .or_else(|| u["input_token_details"]["cached_tokens"].as_u64())
            .or_else(|| u["prompt_tokens_details"]["cached_tokens"].as_u64())
            .unwrap_or(self.cached);
        self.writes = u["input_tokens_details"]["cache_write_tokens"].as_u64()
            .or_else(|| u["prompt_tokens_details"]["cache_write_tokens"].as_u64())
            .unwrap_or(self.writes);
        if u.get("cache_read_input_tokens").is_some() || u.get("cache_creation_input_tokens").is_some() {
            self.cached = u["cache_read_input_tokens"].as_u64().unwrap_or(0);
            self.writes = u["cache_creation_input_tokens"].as_u64().unwrap_or(0);
            self.input = u["input_tokens"]
                .as_u64()
                .unwrap_or(0)
                .saturating_add(self.cached)
                .saturating_add(self.writes);
        }
        if let Some(cost) = u["cost"].as_f64().filter(|v| *v >= 0.) {
            self.usd = Some(cost);
        }
    }

    fn cost(&self, model: &str) -> Option<f64> {
        // Standard USD per million input, output, cache read and five-minute write tokens.
        let (input, output, read, write) = match model {
            "gpt-4o-mini" => (0.15, 0.60, 0.075, 0.),
            "gpt-4o" => (2.50, 10., 1.25, 0.),
            // OpenAI charges more for all of a request above 272,000 tokens, Haiku above 100,000.
            "gpt-6-luna" if self.input <= 272_000 => (0.10, 0.50, 0.01, 0.125),
            "gpt-6-luna" => (0.20, 0.75, 0.02, 0.25),
            "gpt-6-sol" if self.input <= 272_000 => (2., 10., 0.20, 2.50),
            "gpt-6-sol" => (4., 15., 0.40, 5.),
            "gpt-6-astra" if self.input <= 272_000 => (10., 50., 1., 12.50),
            "gpt-6-astra" => (20., 75., 2., 25.),
            "claude-opus-5-6" | "claude-opus-5-5" => (4., 20., 0.20, 5.),
            "claude-sonnet-5-6" | "claude-sonnet-5-5" => (2., 10., 0.10, 2.50),
            "claude-haiku-5-5" if self.input <= 100_000 => (0.10, 0.50, 0.01, 0.125),
            "claude-haiku-5-5" => (0.50, 2.50, 0.05, 0.625),
            "gemini-2.5-flash" => (0.30, 2.50, 0.03, 0.),
            "gemini-3.1-flash-lite" => (0.25, 1.50, 0.025, 0.),
            _ => return None,
        };
        let fresh = self.input.checked_sub(self.cached)?.checked_sub(self.writes)?;
        Some(
            (fresh as f64 * input
                + self.output as f64 * output
                + self.cached as f64 * read
                + self.writes as f64 * write)
                / 1e6,
        )
    }
}

/// Call once per completed response, including Realtime response.done.
pub fn record(model: &str, mut request: Request, api: bool) {
    request.api = api;
    if api {
        request.reported = request.usd;
        crate::agent::private_flag().budget.lock().unwrap().charge(request.reported);
    } else if request == Request::default() { return; }
    let Some(dir) = super::limit::home() else { return };
    // A reply cut off early may bring no counts at all: its price is unknown, not zero.
    if request.input + request.output > 0 { request.usd = request.usd.or_else(|| request.cost(model)); }
    if append(&dir, day(), &request).is_err() {
        eprintln!("Could not save model usage.");
    }
    if api { super::limit::inspect(); }
}

/// What API keys cost on that day, and whether a price is missing. Read from the end: the file keeps every day.
pub(super) fn spent_on(dir: &Path, day: u64) -> (f64, bool) {
    use std::io::{Read, Seek, SeekFrom};
    let (mut total, mut unknown) = (0., false);
    let Ok(mut file) = File::open(dir.join("usage.jsonl")) else { return (total, unknown) };
    let (mut at, mut rest) = (file.metadata().map_or(0, |m| m.len()), Vec::new());
    while at > 0 {
        let size = at.min(64 * 1024);
        at -= size;
        let mut part = vec![0; size as usize];
        if file.seek(SeekFrom::Start(at)).and_then(|_| file.read_exact(&mut part)).is_err() { break; }
        part.append(&mut rest);
        // The first line may have begun in the part before.
        let from = if at == 0 { 0 } else { match part.iter().position(|b| *b == b'\n') { Some(n) => n + 1, None => { rest = part; continue; } } };
        let mut older = false;
        for line in part[from..].split(|b| *b == b'\n') {
            let Ok((d, r)) = serde_json::from_slice::<(u64, Request)>(line) else { continue };
            older |= d < day;
            if d != day { continue; }
            match if r.api { r.usd } else { r.reported } {
                Some(cost) => total += cost,
                None => unknown |= r.api,
            }
        }
        if older { break; }
        part.truncate(from);
        rest = part;
    }
    (total, unknown)
}

#[test]
fn a_long_history_is_read_from_its_end() {
    let dir = std::env::temp_dir().join(format!("spent-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut all = String::new();
    for (day, n) in [(1, 3000), (2, 3000)] {
        for _ in 0..n { all += &format!("{}\n", serde_json::to_string(&(day, Request { input: 10, usd: Some(0.001), api: true, ..Default::default() })).unwrap()); }
    }
    fs::write(dir.join("usage.jsonl"), all).unwrap();
    let (total, unknown) = spent_on(&dir, 2);
    assert!((total - 3.).abs() < 1e-6 && !unknown, "{total}");
    assert!((spent_on(&dir, 1).0 - 0.).abs() < 3.1);
    // Tokens at the list price count for a key, and never for a sign-in.
    append(&dir, 3, &Request { usd: Some(2.), ..Default::default() }).unwrap();
    append(&dir, 3, &Request { usd: Some(0.5), api: true, ..Default::default() }).unwrap();
    assert_eq!(spent_on(&dir, 3), (0.5, false));
    let days = by_day_in(&dir, 14, 4);
    assert_eq!((days.len(), days[2]["requests"].as_u64(), days[3]["usd"].as_f64(), days[4]["requests"].as_u64()), (5, Some(3000), Some(0.5), Some(0)));
    fs::remove_dir_all(dir).unwrap();
}

fn local_day(now: chrono::NaiveDate) -> u64 {
    (now - chrono::NaiveDate::default()).num_days().max(0) as u64
}
pub(super) fn day() -> u64 { local_day(chrono::Local::now().date_naive()) }

#[test]
fn midnight_follows_local_date() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-01-02T00:01:00+05:30").unwrap();
    assert_eq!(local_day(now.date_naive()), local_day(now.naive_utc().date()) + 1);
    assert_eq!(date(local_day(now.date_naive())), "2026-01-02");
}

pub(super) fn append(dir: &Path, day: u64, request: &Request) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut line = serde_json::to_vec(&(day, request))?;
    line.push(b'\n');
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("usage.jsonl"))?
        .write_all(&line)
}

#[derive(Default)]
struct Total {
    requests: u64,
    input: u128,
    output: u128,
    cached: u128,
    usd: f64,
    unknown: u64,
}

fn totals(reader: impl BufRead) -> io::Result<BTreeMap<u64, Total>> {
    let mut days = BTreeMap::<u64, Total>::new();
    for line in reader.lines() {
        let (day, r): (u64, Request) = serde_json::from_str(&line?)?;
        let t = days.entry(day).or_default();
        t.requests += 1;
        t.input += r.input as u128;
        t.output += r.output as u128;
        t.cached += r.cached as u128;
        if let Some(cost) = r.usd {
            t.usd += cost
        } else {
            t.unknown += 1
        }
    }
    Ok(days)
}

fn date(mut day: u64) -> String {
    let mut year = 1970 + day / 146097 * 400;
    day %= 146097;
    loop {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let months = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        for (i, len) in months.into_iter().enumerate() {
            if day < len {
                return format!("{year}-{:02}-{:02}", i + 1, day + 1);
            }
            day -= len;
        }
        year += 1;
    }
}

/// What the last days cost, the oldest first, with a day of nothing too: for the window.
pub(crate) fn by_day(days: u64) -> Vec<Value> { crate::providers::config_dir().map(|d| by_day_in(&d, days, day())).unwrap_or_default() }
fn by_day_in(dir: &Path, days: u64, today: u64) -> Vec<Value> {
    let from = (today + 1).saturating_sub(days);
    let mut all = vec![(0u64, 0f64, 0u64, false); (today + 1 - from) as usize];
    for line in fs::read_to_string(dir.join("usage.jsonl")).unwrap_or_default().lines() {
        let Ok((d, r)) = serde_json::from_str::<(u64, Request)>(line) else { continue };
        let Some(t) = d.checked_sub(from).and_then(|i| all.get_mut(i as usize)) else { continue };
        t.0 += 1;
        t.2 += r.input + r.output;
        match if r.api { r.usd } else { r.reported } { Some(cost) => t.1 += cost, None => t.3 |= r.api }
    }
    all.iter().enumerate().map(|(i, t)| serde_json::json!({ "day": date(from + i as u64), "requests": t.0, "usd": t.1, "tokens": t.2, "unknown": t.3 })).collect()
}

pub fn print() -> Result<()> {
    let path = crate::providers::config_dir().ok_or("No config folder")?.join("usage.jsonl");
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            println!("No recorded usage.");
            return Ok(());
        }
        Err(e) => return Err(e.to_string()),
    };
    let days = totals(BufReader::new(file)).map_err(|_| "Cannot read usage records")?;
    println!("Local day     requests  input  output  cached (included)  estimated USD  unpriced requests");
    for (day, t) in days {
        println!(
            "{}  {}  {}  {}  {}  {:.8}  {}",
            date(day),
            t.requests,
            t.input,
            t.output,
            t.cached,
            t.usd,
            t.unknown
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn snapshots() {
        let mut r = Request::default();
        r.observe(&json!({"message":{"usage":{"input_tokens":4,"cache_creation_input_tokens":2,"cache_read_input_tokens":6,"output_tokens":1}}}));
        r.observe(&json!({"usage":{"output_tokens":3}}));
        assert_eq!((r.input, r.output, r.cached, r.writes), (12, 3, 6, 2));
        assert_eq!(r.cost("claude-sonnet-5-5"), Some(43.6 / 1e6));
        assert_eq!(r.cost("unknown"), None);
        for event in [
            json!({"usage":{"prompt_tokens":12,"completion_tokens":3,"prompt_tokens_details":{"cached_tokens":6}}}),
            json!({"response":{"usage":{"input_tokens":12,"output_tokens":3,"input_tokens_details":{"cached_tokens":6}}}}),
            json!({"usageMetadata":{"promptTokenCount":12,"candidatesTokenCount":2,"thoughtsTokenCount":1,"cachedContentTokenCount":6}}),
        ] {
            let mut r = Request::default();
            r.observe(&event);
            r.observe(&event);
            assert_eq!((r.input, r.output, r.cached), (12, 3, 6));
        }
    }

    #[test]
    fn long_requests_and_cache_writes_have_their_price() {
        let cost = |model: &str, input: u64, writes: u64| (Request { input, writes, output: 1000, ..Default::default() }.cost(model).unwrap() * 1e6).round();
        assert_eq!(cost("gpt-6-luna", 200_000, 0), 20_500.);
        assert_eq!(cost("gpt-6-luna", 200_000, 100_000), 23_000.);
        assert_eq!(cost("gpt-6-luna", 300_000, 0), 60_750.);
        assert_eq!(cost("claude-haiku-5-5", 100_000, 0), 10_500.);
        assert_eq!(cost("claude-haiku-5-5", 200_000, 0), 102_500.);
        for model in ["gpt-6-sol", "gpt-6-astra", "claude-opus-5-6", "claude-sonnet-5-6"] { assert!(cost(model, 1000, 0) > 0.); }
        let mut r = Request::default();
        r.observe(&json!({"response":{"usage":{"input_tokens":12000,"output_tokens":1,"input_tokens_details":{"cached_tokens":4000,"cache_write_tokens":7000}}}}));
        assert_eq!((r.input, r.cached, r.writes), (12000, 4000, 7000));
    }

    #[test]
    fn realtime_and_reported_cost() {
        let mut r = Request::default();
        r.observe(&json!({"response":{"usage":{"input_tokens":50,"output_tokens":10,"input_token_details":{"cached_tokens":20}}}}));
        assert_eq!((r.input, r.output, r.cached), (50, 10, 20));
        r.observe(&json!({"usage":{"cost":0.003}}));
        assert_eq!(r.usd, Some(0.003));
    }

    #[test]
    fn daily() {
        let dir = std::env::temp_dir().join(format!("openfall-usage-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for day in [0, 0, 11016] {
            append(
                &dir,
                day,
                &Request {
                    input: 5,
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let path = dir.join("usage.jsonl");
        let days = totals(BufReader::new(File::open(&path).unwrap())).unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
        assert_eq!(days.len(), 2);
        assert_eq!((days[&0].input, days[&0].unknown), (10, 2));
        assert_eq!(date(11016), "2000-02-29");
    }
}
