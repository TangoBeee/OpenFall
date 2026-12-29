//! The AI of a hosted service, for people who bring no key of their own. Its licence is the key,
//! and the service picks the model. A build that names no service does not show it:
//! `OPENFALL_SERVICE=https://host/v1` while building.
use super::*;

pub(crate) const NAME: &str = "openfall";

pub(crate) fn address() -> Option<String> {
    // For tests, a service on this computer and only there.
    #[cfg(debug_assertions)]
    if let Some(own) = env::var("OPENFALL_SERVICE").ok().filter(|u| u.starts_with("http://127.0.0.1:")) { return Some(own); }
    option_env!("OPENFALL_SERVICE").filter(|u| u.starts_with("https://")).map(|u| u.trim_end_matches('/').to_owned())
}

pub(crate) fn owns(url: &str) -> bool {
    address().is_some_and(|a| url.strip_prefix(a.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

fn headers() -> Result<Vec<String>> {
    let key = stored_key(NAME).ok_or("No Openfall licence yet. Add it in the menu under Agent.")?;
    Ok(vec![format!("authorization: Bearer {key}")])
}

pub(super) fn connect(system: &str) -> Result<OpenAi> {
    let base = address().ok_or("This build has no hosted service.")?;
    Ok(OpenAi::build(NAME, &base, NAME, headers()?, system))
}

/// The way between the devices of one plan, reached from anywhere.
pub(crate) enum Way { Open(String), Taken, Off }

/// Opens it for the devices that know a secret, of which the service hears only the fingerprint.
/// Said again now and then: the devices do not show the licence when they connect.
pub(crate) fn link(id: &str, instead: bool) -> Result<Way> {
    let base = address().ok_or("This build has no hosted service.")?;
    let (at, headers) = (format!("{base}/link"), headers()?);
    const AWAY: &str = "Openfall's service cannot be reached right now.";
    if instead { asked(Some("DELETE"), &at, &headers, None, "10").map_err(|_| AWAY)?; }
    match short(&at, &headers, Some(&json!({"id":id})), "10") {
        Ok(_) => Ok(Way::Open(format!("{}/link/{id}", base.replacen("http", "ws", 1)))),
        Err(Some(409)) => Ok(Way::Taken),
        Err(Some(401 | 403)) => Ok(Way::Off),
        Err(_) => Err(AWAY.into()),
    }
}

/// The person's own page, signed in already. The service makes an address that is good for a minute,
/// so the licence itself never stands in one.
pub(crate) fn open() -> Result<()> {
    let base = address().ok_or("This build has no hosted service.")?;
    let got = short(&format!("{base}/signin"), &headers()?, Some(&json!({})), "10").map_err(|code| match code {
        Some(401 | 403) => "This Openfall licence is not active. Check your subscription.",
        _ => "Openfall's service cannot be reached right now.",
    })?;
    let v: Value = serde_json::from_slice(&got).map_err(|_| "Openfall's service gave no clear answer.")?;
    crate::platform::open_url_os(ours(&base, &v).ok_or("Openfall's service gave no clear answer.")?, None)
}
/// Only a page of the same service is opened.
fn ours<'a>(base: &str, v: &'a Value) -> Option<&'a str> {
    let host = base.strip_suffix("/v1").unwrap_or(base);
    v["url"].as_str().filter(|u| u.strip_prefix(host).is_some_and(|rest| rest.starts_with('/')) && !u.chars().any(|c| c.is_control() || c.is_whitespace()))
}
#[test]
fn only_a_page_of_the_service_itself_is_opened() {
    let base = "https://account.openfall.example/v1";
    let at = |u: &str| ours(base, &json!({"url":u})).is_some();
    assert!(at("https://account.openfall.example/enter?t=ab_-1"));
    for bad in ["https://account.openfall.example.evil.example/enter", "http://account.openfall.example/enter", "file:///etc/passwd", "", "https://account.openfall.example/a b"] { assert!(!at(bad), "{bad}"); }
}

/// How much of the plan is used, in a line.
pub(crate) fn status() -> Result<String> {
    let base = address().ok_or("This build has no hosted service.")?;
    let got = short(&format!("{base}/account"), &headers()?, None, "10").map_err(|code| match code {
        Some(401 | 403) => "This Openfall licence is not active. Check your subscription.",
        _ => "Openfall's service cannot be reached right now.",
    })?;
    words(&serde_json::from_slice(&got).map_err(|_| "Openfall's service gave no clear answer.")?).ok_or("Openfall's service gave no clear answer.".into())
}

fn words(v: &Value) -> Option<String> {
    let until = chrono::DateTime::parse_from_rfc3339(v["until"].as_str()?).ok()?.with_timezone(&chrono::Local).format("%-d %B");
    let used = v["used"].as_u64()?.min(100);
    Some(if v["trial"] == true { format!("Free trial until {until}, {used}% used") } else { format!("{used}% used, new allowance on {until}") })
}

#[test]
fn the_plan_is_told_in_a_line_and_only_its_own_address_counts() {
    let v = json!({"trial":true,"used":12,"until":"2027-01-12T12:00:00.000Z"});
    assert_eq!(words(&v).unwrap(), "Free trial until 12 January, 12% used");
    assert_eq!(words(&json!({"trial":false,"used":400,"until":"2027-02-11T12:00:00.000Z"})).unwrap(), "100% used, new allowance on 11 February");
    assert!(words(&json!({"used":1})).is_none());
    assert!(!owns("https://api.openai.com/v1/chat/completions"));
}
