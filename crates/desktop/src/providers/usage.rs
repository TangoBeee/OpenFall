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
    pub(super) reported: Option<f64>,
}

impl Request {
    #[cfg(test)]
    pub(super) fn priced(reported: Option<f64>) -> Self { Self { usd: Some(55.), reported, ..Default::default() } }

    /// Merge cumulative snapshots, including the separate message start and delta.
    pub fn observe(&mut self, event: &Value) {
        let g = &event["usageMetadata"];
        if g.is_object() {
            self.input = g["promptTokenCount"].as_u64().unwrap_or(self.input);
            self.cached = g["cachedContentTokenCount"].as_u64().unwrap_or(self.cached);
            self.output = g["candidatesTokenCount"]
                .as_u64()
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
pub fn record(model: &str, mut request: Request) {
    request.reported = request.usd;
    crate::agent::private_flag().budget.lock().unwrap().charge(request.reported);
    let missing = request.reported.is_none();
    if request == Request::default() {
        let _ = super::limit::inspect(true);
        return;
    }
    let Some(dir) = crate::providers::config_dir() else { return };
    request.usd = request.usd.or_else(|| request.cost(model));
    let day = day();
    if append(&dir, day, request).is_err() {
        eprintln!("Could not save model usage.");
    }
    let _ = super::limit::inspect(missing);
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

pub(super) fn append(dir: &Path, day: u64, request: Request) -> io::Result<()> {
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
                Request {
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
