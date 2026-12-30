//! What went wrong with the last provider request: enough to decide whether a
//! retry is worth it, and to end the message with something the person can do.
use serde_json::Value;
use std::{cell::RefCell, sync::OnceLock, process::{Command, Stdio}};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Failure {
    pub status: Option<u16>,
    pub retry_after: Option<u64>,
    /// No HTTP answer at all: connect, DNS or TLS trouble.
    pub network: bool,
    /// The account is out of credit; waiting will not help.
    pub quota: bool,
    /// It is the limit of a day that is used up.
    pub daily: bool,
}

impl Failure {
    pub fn transient(&self) -> bool {
        !self.quota && (self.network || matches!(self.status, Some(429 | 500..=599)))
    }
    /// Never retry before a rate limit resets.
    pub fn wait(&self) -> u64 {
        if self.busy() { self.retry_after.unwrap_or(5).max(1) } else { self.retry_after.unwrap_or(1).min(20) }
    }
    /// Too many words in one minute, which passes by itself.
    pub fn busy(&self) -> bool {
        !self.quota && self.status == Some(429)
    }
    pub fn hint(&self, url: &str) -> String {
        let key = match provider_of(url) {
            Some(p) => format!("check the API key (openfall key {p})"),
            None => "check the API key".into(),
        };
        let plan = super::plan::owns(url);
        match self.status {
            // The service says itself what is wrong with the licence or the allowance.
            Some(401..=403) if plan => "to go on now, pick another agent in the Openfall menu".into(),
            Some(429) if plan => "try again shortly".into(),
            // Only a server on this computer is asked without TLS.
            _ if self.network && url.starts_with("http://") => "start the model server on this computer".into(),
            _ if self.network => "check the connection".into(),
            _ if self.daily => "today's limit of this key is used up: it starts again tomorrow, or pick another agent in the Openfall menu".into(),
            // Waiting does not help here, and nobody but the account's owner can change it.
            _ if self.quota => "the key's credit or spending limit is used up: raise it on the provider's site, or pick another agent in the Openfall menu".into(),
            Some(401 | 403) => key,
            Some(404) => "pick another model".into(),
            Some(429) if provider_of(url) == Some("gemini") => "too many requests for one minute: try again shortly".into(),
            Some(429) => "out of credit or rate limited".into(),
            _ => String::new(),
        }
    }
}

#[cfg(any(test,target_os = "android"))]
const PHONE: &[&str] = &[
    "Can’t read your key, unlock the phone and save it again.",
    "The provider took too much time, try again.",
    "The answer was interrupted, check your connection and try again.",
    "The model refused the reasoning effort.",
    "Check your internet connection and try again.",
    "Your AI account has no credit left or reached its limit. Add credit with your provider or change your key in settings.",
    "The provider refused your key, change it in settings.",
    "This model isn’t available, check your provider access.",
    "The provider’s rate limit was reached, try again shortly.",
    "The provider is busy, try again shortly.",
    "The provider refused this request, try a shorter one.",
    "The provider refused the service tier.",
    "The provider refused the temperature.",
];

#[cfg(any(test,target_os = "android"))]
pub(crate) fn phone_error(error: &str) -> (&'static str,&'static str) {
    for &words in PHONE {
        if error.contains(words) {
            let action = if words.contains("key") { "key" }
                else if words.contains("try again") { "retry" } else { "none" };
            return (action,words);
        }
    }
    // The live voice connection, which says it in the computer's words.
    if error.contains("rejected the API key") { ("key",PHONE[6]) }
    else if error.contains("is not available to this key") { ("none",PHONE[7]) }
    else if error.contains("refused the connection (429") { ("retry",PHONE[8]) }
    else if error.contains("refused the connection (5") { ("retry",PHONE[9]) }
    else if error.contains("Cannot reach") { ("retry",PHONE[4]) }
    else if error.contains("needs an AI") { ("key","This needs AI, add a key in settings.") }
    else if ["declined this request","rejected or interrupted"].iter().any(|w| error.contains(w)) { ("none","The AI declined this, say it in other words.") }
    else if error.contains("time limit") || error.contains("timed out") { ("retry","Time ran out, try a smaller task.") }
    else if error.contains("safe to read") { ("none","Leave the protected screen and try again.") }
    else if error.contains("window or control changed") { ("retry","The screen changed, try again.") }
    else { ("none","I couldn’t finish that, check the screen before trying again.") }
}

#[cfg(any(test,target_os = "android"))]
pub(crate) fn phone(f: Failure, kind: &str) -> String {
    let words = match (kind,f.status) {
        ("vault",_) => PHONE[0],
        ("timeout",_) => PHONE[1],
        ("cut",_) => PHONE[2],
        ("effort",_) => PHONE[3],
        ("tier",_) => PHONE[11],
        ("temperature",_) => PHONE[12],
        ("key",_) => PHONE[6],
        _ if f.network => PHONE[4],
        _ if f.quota => PHONE[5],
        (_,Some(401 | 403)) => PHONE[6],
        (_,Some(404)) => PHONE[7],
        (_,Some(429)) => PHONE[8],
        (_,Some(500..=599)) => PHONE[9],
        _ => PHONE[10],
    };
    record(Some(f));
    words.into()
}

pub fn provider_of(url: &str) -> Option<&'static str> {
    [("api.openai.com", "openai"), ("api.anthropic.com", "anthropic"), ("googleapis.com", "gemini"), ("openrouter.ai", "openrouter")]
        .into_iter().find(|(h, _)| url.contains(h)).map(|(_, p)| p)
}

/// What an answer with an error status means. `body` is all of it: Google names the limit of a day
/// only in the details.
pub fn of(url: &str, code: u16, msg: &str, body: &str, retry_after: Option<u64>) -> Failure {
    let google = provider_of(url) == Some("gemini");
    let daily = google && code == 429 && ["PerDay", "quota_exceeded"].iter().any(|w| body.contains(w));
    // Used-up credit is a 402. Google calls every limit a quota, also the one that passes in a minute.
    let quota = daily || code == 402 && retry_after.is_none() || code == 429 && !google && quota_text(msg);
    let wait = retry_after.or_else(|| soon(&msg.to_lowercase())).or((google && code == 429).then_some(10));
    Failure { status: Some(code), retry_after: wait, network: false, quota, daily }
}

/// An error told inside a reply that began well: what its status would have been.
pub fn midway(error: &Value) -> Failure {
    let status = error["code"].as_u64().and_then(|c| u16::try_from(c).ok()).unwrap_or(match error["type"].as_str().or(error["code"].as_str()).unwrap_or_default() {
        "rate_limit_error" | "rate_limit_exceeded" => 429,
        "overloaded_error" | "api_error" | "timeout_error" | "server_error" => 503,
        _ => 400,
    });
    if status == 429 { return of("", status, error["message"].as_str().unwrap_or_default(), "", None); }
    Failure { status: Some(status), quota: status == 402, ..Default::default() }
}

/// The words for such an error, which decide too whether it is tried again.
pub(super) fn inside(error: &Value, words: String) -> String {
    #[cfg(target_os = "android")]
    { let _ = words; phone(midway(error), "") }
    #[cfg(not(target_os = "android"))]
    { record(Some(midway(error))); crate::providers::redact::scrub(words) }
}

// The thread that talks to the model is also the one that decides about trying again.
thread_local! { static LAST: RefCell<Option<Failure>> = const { RefCell::new(None) }; }

pub fn record(f: Option<Failure>) {
    LAST.with(|last| *last.borrow_mut() = f);
}
/// The failure of the most recent request, if it failed.
pub fn take() -> Option<Failure> {
    LAST.with(|last| last.borrow_mut().take())
}

/// Whether the curl in use can speak HTTP/2 (probed once).
pub fn http2() -> bool {
    static H2: OnceLock<bool> = OnceLock::new();
    *H2.get_or_init(|| {
        Command::new("curl").arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("HTTP2"))
    })
}

/// A rate limit told in words: "Rate limit reached … Please try again in 4.372s."
#[cfg_attr(not(feature = "realtime"), allow(dead_code))]
pub fn limited(msg: &str) -> Option<Failure> {
    let m = msg.to_lowercase();
    if !m.contains("limit") { return None; }
    let delay = soon(&m);
    if !m.contains("rate limit") && delay.is_none() { return None; }
    Some(Failure { status: Some(429), retry_after: Some(delay.unwrap_or(5)), quota: quota_text(msg) && !m.contains("tokens per min"), ..Default::default() })
}
/// "try again in 4.372s", "retry in 36s", "in 320ms": the seconds.
fn soon(m: &str) -> Option<u64> {
    let Some(mut r) = ["try again in ", "retry in "].iter().find_map(|w| m.split_once(w).map(|(_, r)| r)) else {
        let (_, clock) = ["until ", "resets at ", "resets ", "try again at "].iter().find_map(|w| m.split_once(w))?;
        return reset(clock, chrono::Local::now());
    };
    let mut seconds = 0.;
    loop {
        let end = r.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(r.len());
        let n: f64 = r[..end].parse().ok()?;
        let unit = r[end..].trim_start();
        let len = unit.bytes().take_while(u8::is_ascii_alphabetic).count();
        let scale = match &unit[..len] {
            "ms" | "millisecond" | "milliseconds" => 0.001,
            "s" | "sec" | "secs" | "second" | "seconds" => 1.,
            "m" | "min" | "mins" | "minute" | "minutes" => 60.,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600.,
            "d" | "day" | "days" => 86400.,
            _ => return Some((seconds + n).ceil() as u64),
        };
        seconds += n * scale;
        r = unit[len..].trim_start();
        if !r.starts_with(|c: char| c.is_ascii_digit()) { return Some(seconds.ceil() as u64); }
    }
}

fn reset(clock: &str, now: chrono::DateTime<chrono::Local>) -> Option<u64> {
    use chrono::{Local, NaiveTime, TimeZone};
    let end = clock.find(|c: char| !c.is_ascii_digit() && c != ':').unwrap_or(clock.len());
    let suffix = clock[end..].trim_start();
    let time = if suffix.starts_with("am") || suffix.starts_with("pm") {
        let minute = if clock[..end].contains(':') { "" } else { ":00" };
        NaiveTime::parse_from_str(&format!("{}{minute}{}", &clock[..end], &suffix[..2]), "%I:%M%P").ok()?
    } else { NaiveTime::parse_from_str(&clock[..end], "%H:%M").ok()? };
    let today = now.date_naive();
    let day = if time > now.time() { today } else { today.succ_opt()? };
    let at = Local.from_local_datetime(&day.and_time(time)).latest()?;
    Some((at - now).to_std().ok()?.as_secs_f64().ceil() as u64)
}

#[test]
fn a_limit_told_in_words() {
    let f = limited("Rate limit reached for x on tokens per min (TPM): Limit 200000. Please try again in 4.372s. Visit https://x/account/rate-limits").unwrap();
    assert!(f.busy() && f.transient() && f.wait() == 5);
    assert_eq!(limited("Rate limit reached. Please try again in 320ms.").unwrap().wait(), 1);
    assert!(limited("The model does not exist").is_none());
}

/// Whether an error message from a model turn is worth showing a retry for.
pub fn quota_text(msg: &str) -> bool {
    let m = msg.to_lowercase();
    ["insufficient_quota", "quota", "billing", "credit", "spend limit", "spending limit", "budget"].iter().any(|w| m.contains(w))
}

/// A key can have a limit of its own, below the ones of its project and organisation. People
/// raise those two and wonder why nothing changes, so name the right one and where it is.
pub fn key_limit(msg: &str, url: &str) -> Option<String> {
    let m = msg.to_lowercase();
    if !m.contains("api key") || !(m.contains("spend limit") || m.contains("spending limit")) { return None; }
    let place = match provider_of(url) {
        Some("openai") => "at platform.openai.com, under API keys, open this key and change its monthly spend limit",
        _ => "change it where the key was made",
    };
    Some(format!("This API key has reached its own spending limit. That is a separate limit from your project's and organisation's: {place}. Or pick another agent in the Openfall menu."))
}

#[test]
fn a_key_of_its_own_limit_is_named() {
    let m = key_limit("Your API key has reached its configured spend limit. Update your limit at https://x", "https://api.openai.com/v1/x").unwrap();
    assert!(m.contains("platform.openai.com") && m.contains("separate limit"));
    assert_eq!(crate::providers::redact::scrub(&m), m, "nothing in it is hidden");
    assert!(key_limit("Your project has reached its spend limit", "x").is_none());
    assert!(key_limit("Incorrect API key provided", "x").is_none());
}

#[test]
fn classify() {
    let f = |status, network, quota| Failure { status, network, quota, ..Default::default() };
    assert!(f(Some(503), false, false).transient());
    assert!(f(Some(429), false, false).transient());
    assert!(f(None, true, false).transient());
    assert!(!f(Some(429), false, true).transient());
    assert!(!f(Some(401), false, false).transient());
    // Waiting does not raise a spending limit.
    let spent = f(Some(429), false, quota_text("Your API key has reached its configured spend limit. Update your limit at x"));
    assert!(!spent.transient() && !spent.busy() && spent.hint("x").contains("raise it"));
    assert!(!quota_text("Rate limit reached for x on tokens per min (TPM): Limit 200000."));
    assert!(!f(Some(400), false, false).transient());
    assert_eq!(Failure { retry_after: Some(30), ..Default::default() }.wait(), 20);
    assert_eq!(Failure::default().wait(), 1);
    assert_eq!(f(Some(401), false, false).hint("https://api.openai.com/v1/x"), "check the API key (openfall key openai)");
    assert_eq!(f(Some(404), false, false).hint("x"), "pick another model");
    assert_eq!(f(None, true, false).hint("x"), "check the connection");
}

#[test]
fn a_limit_of_a_minute_is_not_used_up_credit() {
    let google = "https://generativelanguage.googleapis.com/v1beta/models/x";
    let msg = "You exceeded your current quota, please check your plan and billing details.\n* Quota exceeded for metric: generate_content_free_tier_requests, limit: 15\nPlease retry in 36.4s.";
    let minute = of(google, 429, msg, r#"{"quotaId":"GenerateRequestsPerMinutePerProjectPerModel-FreeTier"}"#, None);
    assert!(minute.busy() && minute.transient() && minute.wait() == 37 && minute.retry_after == Some(37));
    assert!(!minute.hint(google).contains("credit"), "{}", minute.hint(google));
    for body in [r#"{"quotaId":"GenerateRequestsPerDayPerProjectPerModel-FreeTier"}"#, r#"{"code":"quota_exceeded"}"#] {
        let day = of(google, 429, msg, body, None);
        assert!(!day.transient() && day.hint(google).contains("tomorrow"));
    }
    // Elsewhere a quota is money.
    let openai = "https://api.openai.com/v1/x";
    assert!(!of(openai, 429, "You exceeded your current quota, please check your plan and billing details.", "", None).transient());
    assert!(of(openai, 429, "Rate limit reached for x on tokens per min. Please try again in 6m0s.", "", None).busy());
}

#[test]
fn credit_that_is_used_up_says_so() {
    let router = "https://openrouter.ai/api/v1/chat/completions";
    let f = of(router, 402, "This request requires more credits, or fewer max_tokens.", "", None);
    assert!(!f.transient() && f.hint(router).contains("raise it"));
    // A budget for requests that are still running frees itself.
    assert!(!of(router, 402, "In-flight budget", "", Some(3)).quota);
}

#[test]
fn a_server_here_that_is_not_running() {
    let f = Failure { network: true, ..Default::default() };
    assert!(f.hint("http://127.0.0.1:1234/v1/chat/completions").contains("start the model server"));
}

#[test]
fn waits_for_the_reset() {
    use chrono::TimeZone;
    let now = chrono::Local.with_ymd_and_hms(2026, 1, 12, 16, 17, 0).single().unwrap();
    assert_eq!(reset("5:17 pm", now), Some(3600));
    assert_eq!(reset("5:17", now), Some(13 * 3600));
    assert_eq!(of("x", 429, "", "", Some(7200)).wait(), 7200);
    assert_eq!(limited("Rate limit reached, retry in 2m15s").unwrap().wait(), 135);
    assert_eq!(limited("Limit until 5:17").unwrap().status, Some(429));
    assert!(!limited("Rate limit: configured spend limit until 5:17").unwrap().transient());
}

#[test]
fn long_task_mixed_wait() {
    assert_eq!(soon("retry in 1 hour 30 minutes 5 seconds"), Some(5405));
    assert_eq!(soon("retry in 2 seconds 300 milliseconds"), Some(3));
    assert_eq!(soon("retry in 1 millisecond"), Some(1));
}

#[test]
fn phone_quota_error_tells_what_to_do() {
    let msg = phone(Failure { status: Some(429), quota: true, ..Default::default() }, "");
    assert!(msg.contains("credit") && msg.contains("settings"), "{msg}");
    assert_eq!(phone_error(&msg), ("key", msg.as_str()));
}
