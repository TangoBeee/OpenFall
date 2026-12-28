//! Background web research and errand rules enforced in code:
//! local/private address blocking, secret/key blocking, excluded sites,
//! signed-in cross-site data guard, bot-check detection, no hidden Google requests,
//! source URL tracking, and old-page conversation shortening.
use crate::engine::session::Node;
use std::collections::HashSet;
use std::net::IpAddr;

/// Phrases that ask Openfall to work in the background without taking the front window.
pub(crate) fn is_background_request(text: &str) -> bool {
    crate::ui::tasks::is_background_text(text)
}

/// Distinct result for URL checks so forbidden, unsupported, and missing are never conflated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UrlCheck {
    Allowed,
    Forbidden(String),
    Unsupported(String),
}

impl UrlCheck {
    pub(crate) fn into_result(self) -> Result<(), String> {
        match self {
            Self::Allowed => Ok(()),
            Self::Forbidden(why) | Self::Unsupported(why) => Err(why),
        }
    }
}

/// Extract normalized scheme and host from a URL string.
pub(crate) fn scheme_and_host(url: &str) -> Option<(String, String)> {
    let trimmed = url.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    let host = if let Some(h) = host_port.strip_prefix('[') {
        h.split(']').next().unwrap_or_default()
    } else {
        host_port.split(':').next().unwrap_or_default()
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    (!host.is_empty()).then_some((scheme, host))
}

/// Extract origin (`scheme://host[:port]`) for cross-site comparison.
pub(crate) fn origin_of(url: &str) -> Option<String> {
    let (scheme, host) = scheme_and_host(url)?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    Some(format!("{scheme}://{host}"))
}

/// True when `host` refers to this computer or a local/private network.
pub(crate) fn is_local_or_private_host(host: &str) -> bool {
    let h = host.trim().trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty()
        || h == "localhost"
        || h.ends_with(".localhost")
        || h.ends_with(".local")
        || h.ends_with(".internal")
        || h.ends_with(".lan")
        || h.ends_with(".home")
        || h.ends_with(".localdomain")
        || h.contains(['%', '\\'])
    {
        return true;
    }
    if let Ok(ip) = h.parse::<IpAddr>() {
        return !crate::net::fetch::public(ip);
    }
    // Single-label hostnames without a dot are local/intranet names.
    if !h.contains('.') {
        return true;
    }
    // Decimal/octal/hex encoded IPv4 forms like 2130706433 or 0x7f000001.
    if h.bytes().all(|b| b.is_ascii_digit()) || h.starts_with("0x") {
        return true;
    }
    false
}

/// True when `host` is a Google domain.
pub(crate) fn is_google_host(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = h.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let owner = if labels.len() >= 3 && labels[labels.len() - 1].len() == 2 && labels[labels.len() - 2].len() <= 3 {
        labels[labels.len() - 3]
    } else {
        labels[labels.len() - 2]
    };
    owner == "google" || h == "g.co" || h == "goo.gl"
}

/// Enforce all URL rules for background web tasks in code.
pub(crate) fn check_background_url(url: &str, request: &str, keep_out: &crate::keep_out::Rules) -> UrlCheck {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return UrlCheck::Unsupported("Empty address.".into());
    }
    if trimmed.eq_ignore_ascii_case("about:blank") {
        return UrlCheck::Allowed;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("file:")
        || low.starts_with("chrome:")
        || low.starts_with("chrome-extension:")
        || low.starts_with("edge:")
        || low.starts_with("devtools:")
        || low.starts_with("javascript:")
        || low.starts_with("data:")
        || low.starts_with("view-source:")
        || low.starts_with("about:")
    {
        return UrlCheck::Forbidden("Local and internal browser addresses are not allowed in background tasks.".into());
    }
    let Some((scheme, host)) = scheme_and_host(trimmed) else {
        return UrlCheck::Unsupported("Invalid web address.".into());
    };
    if scheme != "https" && scheme != "http" {
        return UrlCheck::Unsupported(format!("Unsupported address scheme: {scheme}."));
    }
    if is_local_or_private_host(&host) {
        return UrlCheck::Forbidden("Addresses of this computer or the local network are not allowed in background tasks.".into());
    }
    if let Err(why) = keep_out.url(trimmed) {
        return UrlCheck::Forbidden(why);
    }
    // No hidden requests to Google unless the person explicitly asked for Google.
    let asked_google = request.to_ascii_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == "google");
    if is_google_host(&host) && !asked_google {
        return UrlCheck::Forbidden("Hidden background requests to Google are not allowed.".into());
    }
    UrlCheck::Allowed
}

/// True when text looks like an API key, private key, or secret token that must never be typed.
pub(crate) fn contains_secret_key(text: &str) -> bool {
    if text.contains("-----BEGIN ") && text.contains("PRIVATE KEY-----") {
        return true;
    }
    // High-confidence token prefixes.
    for token in text.split(|c: char| c.is_whitespace() || "\"'`,;()[]{}".contains(c)) {
        let t = token.trim();
        if t.len() >= 20
            && (t.starts_with("sk-")
                || t.starts_with("sk_live_")
                || t.starts_with("sk_test_")
                || t.starts_with("ghp_")
                || t.starts_with("gho_")
                || t.starts_with("github_pat_")
                || t.starts_with("AIza")
                || t.starts_with("AKIA")
                || t.starts_with("xoxb-")
                || t.starts_with("xoxp-")
                || t.starts_with("Bearer "))
        {
            return true;
        }
    }
    // Openfall's own keys, whatever they look like.
    crate::providers::redact::known(text)
}

/// Detect bot checks / CAPTCHA challenges on a page. Never solve them: say so and stop.
pub(crate) fn detect_bot_check(title: &str, url: &str, nodes: &[Node]) -> Option<&'static str> {
    let mut hay = format!("{title} {url}");
    // A check stands in place of the page, so there is little else on it. A real page may well
    // carry a "protected by reCAPTCHA" line or an article about these checks.
    if nodes.len() <= 25 {
        for n in nodes {
            hay.push(' ');
            hay.push_str(&n.name);
        }
    }
    let low = hay.to_ascii_lowercase();
    const MARKERS: &[&str] = &[
        "verify you are human",
        "verify that you are human",
        "are you human",
        "i'm not a robot",
        "i am not a robot",
        "checking your browser before accessing",
        "just a moment...",
        "attention required! | cloudflare",
        "challenges.cloudflare.com",
        "press & hold to confirm you are a human",
        "unusual traffic from your computer network",
    ];
    if MARKERS.iter().any(|m| low.contains(m)) {
        return Some("Stopped: this site showed a bot check. Click the preview card to handle it yourself.");
    }
    None
}

/// Heuristic for whether a page snapshot looks signed-in (or CDP reported auth cookies).
pub(crate) fn looks_signed_in(nodes: &[Node], has_auth_cookies: bool) -> bool {
    if has_auth_cookies {
        return true;
    }
    nodes.iter().any(|n| {
        let low = n.name.to_ascii_lowercase();
        let padded = format!(" {} ", low.replace(|c: char| !c.is_alphanumeric(), " "));
        padded.contains(" sign out ")
            || padded.contains(" log out ")
            || padded.contains(" logout ")
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CrossSiteDecision {
    Allow,
    AskUser { from_origin: String, to_origin: String },
}

/// Tracks text read from signed-in pages so it is never sent to a different site without a yes.
#[derive(Default, Clone, Debug)]
pub(crate) struct CrossSiteGuard {
    /// (origin, normalized significant snippets >= 12 chars)
    signed_in_pages: Vec<(String, Vec<String>)>,
    /// Origins the person already approved receiving data from a given signed-in origin.
    approved_pairs: HashSet<(String, String)>,
}

impl CrossSiteGuard {
    pub(crate) fn note_page(&mut self, url: &str, signed_in: bool, nodes: &[Node]) {
        if !signed_in {
            return;
        }
        let Some(origin) = origin_of(url) else { return };
        let mut snippets = Vec::new();
        for n in nodes.iter().take(120) {
            for s in [&n.name, &n.value] {
                let norm = normalize_snippet(s);
                if norm.len() >= 12 && !is_generic_ui(&norm) {
                    snippets.push(norm);
                }
            }
        }
        if snippets.is_empty() {
            return;
        }
        if let Some((_, existing)) = self.signed_in_pages.iter_mut().find(|(o, _)| o == &origin) {
            for s in snippets {
                if existing.len() < 200 && !existing.contains(&s) {
                    existing.push(s);
                }
            }
        } else {
            snippets.truncate(200);
            self.signed_in_pages.push((origin, snippets));
        }
    }

    pub(crate) fn approve(&mut self, from_origin: &str, to_origin: &str) {
        self.approved_pairs.insert((from_origin.to_owned(), to_origin.to_owned()));
    }

    /// Check whether `outbound_text` being sent/typed to `target_url` carries data read on a
    /// different signed-in origin.
    pub(crate) fn check_outbound(&self, target_url: &str, outbound_text: &str) -> CrossSiteDecision {
        let Some(to_origin) = origin_of(target_url) else {
            return CrossSiteDecision::Allow;
        };
        let norm_out = normalize_snippet(outbound_text);
        if norm_out.len() < 8 {
            return CrossSiteDecision::Allow;
        }
        for (from_origin, snippets) in &self.signed_in_pages {
            if from_origin == &to_origin {
                continue;
            }
            if self.approved_pairs.contains(&(from_origin.clone(), to_origin.clone())) {
                continue;
            }
            let overlaps = snippets.iter().any(|snip| {
                norm_out.contains(snip.as_str())
                    || (norm_out.len() >= 24 && snip.contains(norm_out.as_str()))
            });
            if overlaps {
                return CrossSiteDecision::AskUser {
                    from_origin: from_origin.clone(),
                    to_origin,
                };
            }
        }
        CrossSiteDecision::Allow
    }
}

fn normalize_snippet(s: &str) -> String {
    s.to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_generic_ui(norm: &str) -> bool {
    matches!(
        norm,
        "sign out" | "log out" | "my account" | "account settings" | "privacy policy" | "terms of service" | "cookie settings"
    )
}

/// Tracks visited public source URLs for a background task's final answer.
#[derive(Default, Clone, Debug)]
pub(crate) struct SourceTracker {
    urls: Vec<String>,
}

impl SourceTracker {
    pub(crate) fn record(&mut self, url: &str) {
        let trimmed = url.trim();
        let Some((scheme, host)) = scheme_and_host(trimmed) else { return };
        if (scheme != "https" && scheme != "http") || is_local_or_private_host(&host) {
            return;
        }
        if !self.urls.iter().any(|u| u == trimmed) && self.urls.len() < 24 {
            self.urls.push(trimmed.to_owned());
        }
    }

    pub(crate) fn list(&self) -> &[String] {
        &self.urls
    }
}

/// Shorten an earlier page turn in the model conversation so long web research stays compact.
pub(crate) fn shorten_page_text(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    const NOTE: &str = "\n[earlier page shortened]";
    let mut end = max_bytes.saturating_sub(NOTE.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    // Whole lines only: half a price is worse than none.
    let end = text[..end].rfind('\n').unwrap_or(end);
    format!("{}{NOTE}", &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keep_out::Rules;

    #[test]
    fn detects_background_requests() {
        assert!(is_background_request("Compare these three laptops in the background"));
        assert!(is_background_request("In the background, check prices for these phones."));
        assert!(is_background_request("Do background research on solar panels"));
        assert!(!is_background_request("Compare these three laptops"));
        assert!(!is_background_request("Change the desktop background to blue"));
    }

    #[test]
    fn blocks_local_private_excluded_and_hidden_google_urls() {
        let rules = Rules::parse("bank.example.com\n");
        // Local & private addresses are Forbidden (distinct from Unsupported).
        for bad in [
            "http://127.0.0.1:8080/admin",
            "https://localhost/api",
            "http://192.168.1.1/",
            "http://10.0.0.5/secret",
            "http://172.16.0.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]:3000/",
            "http://printer.local/",
            "http://intranet.internal/",
            "file:///etc/passwd",
            "chrome://settings",
            "javascript:alert(1)",
        ] {
            assert!(
                matches!(check_background_url(bad, "compare laptops", &rules), UrlCheck::Forbidden(_)),
                "expected Forbidden for {bad}"
            );
        }
        // Excluded site is Forbidden.
        assert!(matches!(
            check_background_url("https://bank.example.com/account", "compare laptops", &rules),
            UrlCheck::Forbidden(_)
        ));
        // Hidden Google request is Forbidden unless user asked for Google.
        assert!(matches!(
            check_background_url("https://www.google.com/search?q=laptops", "compare three laptops", &rules),
            UrlCheck::Forbidden(_)
        ));
        assert_eq!(
            check_background_url("https://www.google.com/search?q=laptops", "search google for laptops", &rules),
            UrlCheck::Allowed
        );
        // Unsupported scheme is distinct from Forbidden.
        assert!(matches!(
            check_background_url("ftp://files.example.org/spec.txt", "compare laptops", &rules),
            UrlCheck::Unsupported(_)
        ));
        // Normal public HTTPS site is Allowed.
        assert_eq!(
            check_background_url("https://reviews.example.org/laptops", "compare laptops", &rules),
            UrlCheck::Allowed
        );
    }

    #[test]
    fn blocks_typing_secret_keys() {
        assert!(contains_secret_key(&["sk", "-1234567890abcdefghijklmnop"].concat()));
        assert!(contains_secret_key(&["ghp", "_1234567890abcdefghijklmnop"].concat()));
        assert!(contains_secret_key(&["-----BEGIN ", "RSA PRIVATE KEY-----\nabc"].concat()));
        assert!(!contains_secret_key("Compare ThinkPad X1 vs MacBook Air"));
        assert!(!contains_secret_key("the bearer of this authorization: task-list"));
    }

    #[test]
    fn detects_bot_checks_without_solving() {
        let nodes = vec![
            Node::new("1", "text", "Checking your browser before accessing example.com", ""),
            Node::new("2", "checkbox", "Verify you are human", ""),
        ];
        assert!(detect_bot_check("Just a moment...", "https://shop.example.com", &nodes).is_some());

        let normal = vec![Node::new("1", "text", "Laptop comparison table", "")];
        assert!(detect_bot_check("Laptop Reviews", "https://reviews.example.org", &normal).is_none());
        // An ordinary form with the usual small print goes on.
        let form = vec![Node::new("1", "text", "This site is protected by reCAPTCHA", ""), Node::new("2", "button", "Search", "")];
        assert!(detect_bot_check("Trains", "https://trains.example.org", &form).is_none());
    }

    #[test]
    fn cross_site_guard_asks_before_moving_signed_in_data() {
        let mut guard = CrossSiteGuard::default();
        let inbox = vec![
            Node::new("1", "button", "Sign out", ""),
            Node::new("2", "text", "Order confirmation #984421 for Elena", ""),
        ];
        assert!(looks_signed_in(&inbox, false));
        guard.note_page("https://mail.example.com/inbox", true, &inbox);

        // Same origin is allowed.
        assert_eq!(
            guard.check_outbound("https://mail.example.com/compose", "Order confirmation #984421 for Elena"),
            CrossSiteDecision::Allow
        );
        // Different origin carrying signed-in text must ask the person.
        assert_eq!(
            guard.check_outbound("https://other.example.org/search", "Order confirmation #984421 for Elena"),
            CrossSiteDecision::AskUser {
                from_origin: "https://mail.example.com".into(),
                to_origin: "https://other.example.org".into(),
            }
        );
        // Once approved, allowed for that origin pair.
        guard.approve("https://mail.example.com", "https://other.example.org");
        assert_eq!(
            guard.check_outbound("https://other.example.org/search", "Order confirmation #984421 for Elena"),
            CrossSiteDecision::Allow
        );
    }

    #[test]
    fn shortens_older_pages_and_tracks_sources() {
        let long_page = format!("App: Chrome — Spec Sheet\n{}", "row text\n".repeat(200));
        let short = shorten_page_text(&long_page, 180);
        assert!(short.len() <= 180);
        assert!(short.contains("Spec Sheet"));
        assert!(short.contains("earlier page shortened"));

        let mut sources = SourceTracker::default();
        sources.record("https://one.example.org/a");
        sources.record("https://one.example.org/a");
        sources.record("http://127.0.0.1/local");
        sources.record("https://two.example.org/b");
        assert_eq!(sources.list(), &["https://one.example.org/a", "https://two.example.org/b"]);
    }
}
