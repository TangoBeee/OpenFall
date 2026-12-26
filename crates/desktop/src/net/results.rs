//! How a site writes the address of its search results. After a search that worked for "blue pen"
//! the browser shows "shop.example/s?k=blue+pen&ref=9", so every other search there can start at
//! "shop.example/s?k=…" instead of at the front page. Learned from any site, built in for none.

/// The address with `{}` where the words go. None when they do not stand in it as they were
/// typed: then the site keeps its searches some other way.
pub fn learn(address: &str, text: &str) -> Option<String> {
    let address = address.trim();
    let plain = address.strip_prefix("https://").unwrap_or(address);
    let wanted = folded(text);
    if wanted.is_empty() || plain.contains("://") || plain.contains(|c: char| c.is_whitespace() || "{}\"'<>\\`".contains(c)) { return None; }
    let plain = plain.split('#').next()?;
    let (page, query) = plain.split_once('?').unwrap_or((plain, ""));
    let page = &if page.contains('/') { page.to_owned() } else { format!("{page}/") };
    if !host(page).contains('.') || host(page).contains([':', '@', '%']) { return None; }
    // The other parts say who searched, when and from where.
    if let Some((name, _)) = query.split('&').filter_map(|p| p.split_once('=')).find(|(_, v)| said(&v.replace('+', " ")).is_some_and(|v| v == wanted)) {
        return Some(format!("https://{page}?{name}={{}}"));
    }
    // "/search/blue%20pen". A page that has the words for its name ("/wiki/Space") is no search.
    let (before, last) = page.trim_end_matches('/').rsplit_once('/')?;
    let under = before.rsplit('/').next()?.to_lowercase();
    (before.contains('/') && (under.contains("search") || matches!(under.as_str(), "s" | "q" | "find")) && said(last)? == wanted).then(|| format!("https://{before}/{{}}"))
}

/// The address of the results for these words.
pub fn address(pattern: &str, text: &str) -> String {
    let space = if pattern.contains('?') { "+" } else { "%20" };
    let mut words = String::new();
    for b in text.split_whitespace().collect::<Vec<_>>().join(" ").bytes() {
        match b {
            b' ' => words.push_str(space),
            b if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) => words.push(b as char),
            b => words.push_str(&format!("%{b:02X}")),
        }
    }
    pattern.replace("{}", &words)
}

/// What an address says is looked for there: "blue pen" in "shop.example/s?k=blue+pen&ref=9".
pub fn sought(url: &str) -> Option<String> {
    const NAMES: &[&str] = &["q", "query", "k", "s", "p", "search", "search_query", "keyword", "keywords", "text", "term", "wd", "_nkw", "searchterm"];
    let query = url.split('#').next()?.split_once('?')?.1;
    query.split('&').filter_map(|part| part.split_once('=')).filter(|(name, _)| NAMES.contains(&name.to_lowercase().as_str()))
        .filter_map(|(_, words)| said(&words.replace('+', " "))).find(|words| words.chars().filter(|c| c.is_alphabetic()).count() > 1)
}

/// Is this the pattern of that site? Its own subdomains for a language or a small screen count
/// ("en.wikipedia.org"), its other services do not ("maps.google.com").
pub fn of(pattern: &str, site: &str) -> bool {
    let own = |h: &str| h.strip_prefix("www.").unwrap_or(h).to_lowercase();
    let (at, site) = (own(host(pattern.strip_prefix("https://").unwrap_or(pattern))), own(site));
    at == site || at.strip_suffix(&site).and_then(|sub| sub.strip_suffix('.')).is_some_and(|sub| sub.len() <= 3 && !sub.contains('.'))
}

fn host(page: &str) -> &str { page.split('/').next().unwrap_or_default() }
fn folded(text: &str) -> String { text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ") }

/// What a part of an address says, without its %-signs.
fn said(part: &str) -> Option<String> { uncoded(part).map(|s| folded(&s)) }
pub fn uncoded(part: &str) -> Option<String> {
    let (mut out, mut rest) = (vec![], part.as_bytes());
    while let [b, tail @ ..] = rest {
        rest = tail;
        out.push(if *b != b'%' { *b } else {
            let hex = rest.get(..2).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())?;
            rest = &rest[2..];
            hex
        });
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_address_looks_for() {
        for (url, text) in [("https://www.google.com/search?q=weather+in+delhi", "weather in delhi"), ("https://shop.example/s?ref=9&k=blue%20pen#top", "blue pen"), ("https://www.youtube.com/results?search_query=lofi", "lofi"), ("https://x.example/?p=2&s=pens", "pens")] {
            assert_eq!(sought(url).as_deref(), Some(text), "{url}");
        }
        for url in ["https://news.example/", "https://news.example/story?p=12", "https://x.example/?ref=blue", "https://x.example/watch?v=abcdef"] { assert_eq!(sought(url), None, "{url}"); }
    }
    #[test]
    fn the_words_are_found_in_the_address() {
        for (seen, text, pattern) in [
            ("https://www.shop.example/s?k=blue+pen&crid=2K9&sprefix=blue%2Caps%2C200&ref=nb_sb_noss", "Blue pen", "https://www.shop.example/s?k={}"),
            ("tube.example/results?search_query=guitar%20lessons", "guitar  lessons", "https://tube.example/results?search_query={}"),
            ("https://en.wiki.example/w/index.php?search=height+of+k2&title=Special%3ASearch&ns0=1", "height of k2", "https://en.wiki.example/w/index.php?search={}"),
            ("https://open.music.example/search/tum%20hi%20ho", "tum hi ho", "https://open.music.example/search/{}"),
            ("food.example/search?query=caf%C3%A9+cr%C3%A8me#top", "café crème", "https://food.example/search?query={}"),
            ("https://shop.example/?page=1&q=C%2B%2B+book", "C++ book", "https://shop.example/?q={}"), ("shop.example?q=pen", "pen", "https://shop.example/?q={}"),
        ] {
            assert_eq!(learn(seen, text).as_deref(), Some(pattern), "{seen}");
        }
        for (seen, text) in [
            // The article itself, another word, a page that keeps it to itself, a part of the words.
            ("https://en.wiki.example/wiki/Space", "space"), ("shop.example/s?k=red+pen", "blue pen"), ("shop.example/results", "blue pen"), ("shop.example/s?k=blue", "blue pen"),
            ("mail.example/u/0/#search/invoice", "invoice"), ("http://shop.example/s?k=pen", "pen"), ("blue pen", "blue pen"), ("shop.example:8080/s?k=pen", "pen"), ("me@shop.example/s?k=pen", "pen"), ("shop.example/s?k=%ff", "pen"), ("", ""),
        ] {
            assert_eq!(learn(seen, text), None, "{seen}");
        }
    }

    #[test]
    fn other_words_go_in_the_same_place() {
        assert_eq!(address("https://shop.example/s?k={}", "usb-c cable & hub, 2 m"), "https://shop.example/s?k=usb-c+cable+%26+hub%2C+2+m");
        assert_eq!(address("https://music.example/search/{}", "tum hi ho"), "https://music.example/search/tum%20hi%20ho");
        // Words cannot lead anywhere else, and what is written is what the site reads.
        for text in ["../../account?x=1#y", "c++ book", "caf\u{e9} 50%", "नीला पेन"] {
            let to = address("https://shop.example/s?k={}", text);
            assert!(crate::net::navigation::normalize_url(&to).is_ok_and(|u| u.host == "shop.example" && u.url == to), "{to}");
            assert_eq!(learn(&to, text).as_deref(), Some("https://shop.example/s?k={}"), "{to}");
        }
    }

    #[test]
    fn a_pattern_belongs_to_its_site() {
        assert!(of("https://www.shop.example/s?k={}", "shop.example") && of("https://en.wikipedia.org/w/index.php?search={}", "wikipedia.org") && of("https://m.shop.example/s?k={}", "www.shop.example"));
        assert!(!of("https://maps.google.com/?q={}", "google.com") && !of("https://notshop.example/s?k={}", "shop.example") && !of("https://shop.example.evil.example/s?k={}", "shop.example"));
    }
}
