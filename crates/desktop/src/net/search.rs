//! Looking for words on the web without a browser: on a plain page of a search engine that lets
//! programs read it, and in the encyclopedia when that has nothing to say.
use super::read::{attribute, page, pieces, plain, Piece};

/// Something that was found: what a search engine shows of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub says: String,
}

/// Where these words are looked for.
pub fn address(words: &str) -> String { within(words, super::navigation::speaks()) }
fn within(words: &str, region: Option<&str>) -> String { super::results::address("https://html.duckduckgo.com/html/?q={}", words) + &region.map(|r| format!("&kl={r}")).unwrap_or_default() }
/// And where after that.
pub fn articles_address(words: &str) -> String {
    super::results::address("https://en.wikipedia.org/w/api.php?action=query&format=json&generator=search&gsrlimit=4&prop=extracts%7Cinfo&inprop=url&exintro=1&explaintext=1&exchars=700&exlimit=4&gsrsearch={}", words)
}

/// The address that a link of the search engine leads to: "//find.site.com/l/?uddg=https%3A%2F%2F…".
fn leads_to(link: &str) -> Option<String> {
    let own = link.split_once("uddg=").map(|(_, u)| u.split('&').next().unwrap_or_default().to_string());
    let url = match own { Some(coded) => super::results::uncoded(&coded)?, None => link.to_string() };
    // Paid ones lead to the search engine again.
    super::navigation::normalize_url(&url).ok().filter(|u| u.host != "duckduckgo.com" && !u.host.ends_with(".duckduckgo.com")).map(|u| u.url)
}

/// What stands on the page of results, in its order.
pub fn hits(html: &str) -> Vec<Hit> {
    let mut out: Vec<Hit> = vec![];
    // What is being read, the tag that ends it, and what it said so far.
    let mut now: Option<(&str, String, String)> = None;
    for piece in pieces(html) {
        match piece {
            Piece::Text(t) => if let Some((_, _, said)) = &mut now { said.push_str(t) },
            Piece::Close(n) if now.as_ref().is_some_and(|(_, tag, _)| *tag == n) => {
                let (what, _, said) = now.take().unwrap_or_default();
                let said = plain(&said).split_whitespace().collect::<Vec<_>>().join(" ");
                if let Some(hit) = out.last_mut() { if what == "title" { hit.title = said } else if hit.says.is_empty() { hit.says = said } }
            }
            Piece::Open(n, tag) if now.is_none() => {
                let class = attribute(tag, "class").unwrap_or_default();
                let is = |c: &str| class.split_whitespace().any(|x| x == c);
                if is("result__a") {
                    out.push(Hit { url: attribute(tag, "href").and_then(|l| leads_to(&l)).unwrap_or_default(), ..Default::default() });
                    now = Some(("title", n, String::new()));
                } else if is("result__snippet") && !out.is_empty() { now = Some(("says", n, String::new())); }
                // Some things it knows itself, with where it has them from.
                else if is("zci__heading") { out.push(Hit::default()); now = Some(("title", n, String::new())); }
                else if is("zci__result") && !out.is_empty() { now = Some(("says", n, String::new())); }
            }
            Piece::Open(_, tag) => if let (Some(hit), Some(url)) = (out.last_mut().filter(|h| h.url.is_empty()), attribute(tag, "href").and_then(|l| leads_to(&l))) { hit.url = url; },
            _ => (),
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|h| !h.url.is_empty() && !h.title.is_empty() && seen.insert(h.url.clone()));
    out
}

/// What the encyclopedia has, the best first.
pub fn articles(json: &str) -> Vec<Hit> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let mut all: Vec<&serde_json::Value> = v["query"]["pages"].as_object().map(|p| p.values().collect()).unwrap_or_default();
    all.sort_by_key(|p| p["index"].as_u64().unwrap_or(u64::MAX));
    all.iter().filter_map(|p| {
        let url = super::navigation::normalize_url(p["canonicalurl"].as_str().or(p["fullurl"].as_str())?).ok()?.url;
        let says = p["extract"].as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(Hit { title: format!("{} (encyclopedia)", p["title"].as_str()?), url, says })
    }).filter(|h| !h.says.is_empty()).collect()
}

/// Is there something to read for a program? Not where all of it is film, or only for those who are
/// signed in; and Google stops whoever lets a program read its pages.
pub fn readable(url: &str) -> bool {
    let parts: Vec<&str> = site(url).split('.').collect();
    let owner = parts.iter().rposition(|p| p.len() > 3 || *p == "x").map_or("", |i| parts[i]);
    !["google", "youtube", "facebook", "instagram", "tiktok", "pinterest", "linkedin", "twitter", "x"].contains(&owner)
}

/// The name of the site: "news.site.com".
pub fn site(url: &str) -> &str { url.split("://").last().and_then(|u| u.split(['/', '?', '#']).next()).unwrap_or_default().trim_start_matches("www.") }

fn short(s: &str, most: usize) -> String { if s.chars().count() <= most { s.to_string() } else { s.chars().take(most - 1).chain(['…']).collect() } }

/// All that for a model, with a number for each.
pub fn told(hits: &[Hit]) -> String {
    hits.iter().take(MOST).enumerate().map(|(i, h)| format!("{}. {} ({}): {}", i + 1, short(&h.title, 90), site(&h.url), short(&h.says, if i < 4 { 320 } else { 200 }))).collect::<Vec<_>>().join("\n")
}
pub const MOST: usize = 8;

/// What a page says of these words, for a model: so many letters at most.
pub fn page_told(html: &str, words: &str, most: usize) -> Option<String> {
    let p = page(html);
    let text = super::read::fitting(&p.lines, words, most);
    (text.chars().filter(|c| c.is_alphanumeric()).count() > 60).then(|| {
        let count = super::read::entries(html).filter(|_| words.to_lowercase().contains("how many")).map(|n| format!("(counted by code: this page holds {n} entries of one kind)\n")).unwrap_or_default();
        format!("{}\n{count}{text}", short(&p.title, 120)).trim().to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: &str = r#"<div class="zci"><h1 class="zci__heading"><a href="https://en.wiki.site.org/wiki/River">River</a></h1><div class="zci__result"><a href="https://en.wiki.site.org/wiki/River"><img></a>A river is water that flows.</div></div>
      <div class="result results_links result--ad"><h2><a class="result__a" href="https://duckduckgo.com/y.js?ad_domain=shop.site.com&u3=x">Buy a river</a></h2><a class="result__snippet" href="x">Cheap!</a></div>
      <div class="result"><h2 class="result__title"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.news.site.com%2Fr%3Fid%3D5%26x%3D1&amp;rut=abc">Longest &amp; <b>river</b></a></h2>
        <a class="result__url" href="//duckduckgo.com/l/?uddg=x">news.site.com</a><a class="result__snippet" href="y">The <b>river</b> is 6,650 km
        long.</a></div>
      <div class="result"><h2><a class="result__a" href="//duckduckgo.com/l/?uddg=http%3A%2F%2Fold.site.com%2F">Old</a></h2></div>"#;

    #[test]
    fn what_was_found_is_told_with_numbers() {
        let all = hits(PAGE);
        assert_eq!(all, [Hit { title: "River".into(), url: "https://en.wiki.site.org/wiki/River".into(), says: "A river is water that flows.".into() },
            Hit { title: "Longest & river".into(), url: "https://www.news.site.com/r?id=5&x=1".into(), says: "The river is 6,650 km long.".into() }]);
        assert_eq!(told(&all), "1. River (en.wiki.site.org): A river is water that flows.\n2. Longest & river (news.site.com): The river is 6,650 km long.");
        for page in ["", "<p>Please show that you are a person</p>", "<a class=\"result__a\" href=\"javascript:x\">y</a>"] { assert!(hits(page).is_empty(), "{page}"); }
        assert_eq!(within("who won? 5 & 6", None), "https://html.duckduckgo.com/html/?q=who+won%3F+5+%26+6");
        assert_eq!(within("rain", Some("in-en")), "https://html.duckduckgo.com/html/?q=rain&kl=in-en");
        for (url, yes) in [("https://www.bbc.com/news", true), ("https://news.google.com/home", false), ("https://www.google.co.in/search?q=a", false), ("https://m.youtube.com/watch?v=1", false), ("https://googleblog.site.com/a", true), ("https://x.com/a", false), ("https://netflix.com/a", true)] { assert_eq!(readable(url), yes, "{url}"); }
    }
    #[test]
    fn the_encyclopedia_comes_after_it() {
        let json = r#"{"query":{"pages":{"7":{"index":2,"title":"B","fullurl":"https://en.wikipedia.org/wiki/B","extract":"Second."},"3":{"index":1,"title":"A","canonicalurl":"https://en.wikipedia.org/wiki/A","extract":"First\none."},"9":{"index":3,"title":"C","fullurl":"https://en.wikipedia.org/wiki/C","extract":""}}}}"#;
        assert_eq!(articles(json).iter().map(|h| format!("{} {}", h.title, h.says)).collect::<Vec<_>>(), ["A (encyclopedia) First one.", "B (encyclopedia) Second."]);
        assert!(articles("no").is_empty() && articles("{}").is_empty());
        assert!(super::super::navigation::normalize_url(&articles_address("prime minister")).is_ok());
    }
}
