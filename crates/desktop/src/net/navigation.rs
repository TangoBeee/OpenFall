//! Navigation is available only to directly submitted commands. No MCP input,
//! model output, window text or webpage can grant a navigation request.
#[derive(Debug, PartialEq)]
pub struct Site {
    pub host: String,
    /// The person said a name, not an address: "amazon".
    pub inferred: bool,
    pub remainder: bool,
}

/// Names that mean one website everywhere, each at its name with ".com". No other word stands
/// for a website: "open cart" is a cart on the page, never cart.com.
const NAMES: &[&str] = &["youtube", "google", "facebook", "instagram", "linkedin", "reddit", "pinterest", "tiktok", "quora", "discord",
    "netflix", "primevideo", "hotstar", "disneyplus", "hulu", "soundcloud", "vimeo", "imdb", "amazon", "ebay", "flipkart", "myntra", "meesho", "ajio",
    "nykaa", "etsy", "walmart", "bestbuy", "costco", "ikea", "aliexpress", "shein", "temu", "zalando", "asos", "swiggy", "zomato", "blinkit", "bigbasket",
    "instacart", "uber", "ubereats", "doordash", "grubhub", "airbnb", "expedia", "agoda", "tripadvisor", "makemytrip", "goibibo", "skyscanner", "zoom",
    "github", "gitlab", "stackoverflow", "chatgpt", "figma", "notion", "canva", "trello", "dropbox", "paypal", "udemy", "duolingo", "nytimes",
    "theguardian", "cnn", "bbc"];
/// Those that live at another address.
const PLACES: &[(&str, &str)] = &[("gmail", "mail.google.com"), ("googlemail", "mail.google.com"), ("googlemaps", "maps.google.com"),
    ("googlecalendar", "calendar.google.com"), ("googledrive", "drive.google.com"), ("googledocs", "docs.google.com"), ("googlesheets", "sheets.google.com"),
    ("googleslides", "slides.google.com"), ("googlephotos", "photos.google.com"), ("googlemeet", "meet.google.com"), ("googletranslate", "translate.google.com"),
    ("googlenews", "news.google.com"), ("whatsapp", "web.whatsapp.com"), ("whatsappweb", "web.whatsapp.com"), ("telegram", "web.telegram.org"), ("slack", "app.slack.com"),
    ("twitter", "x.com"), ("spotify", "open.spotify.com"), ("microsoftteams", "teams.microsoft.com"), ("outlook", "outlook.com"), ("wikipedia", "wikipedia.org"),
    ("twitch", "twitch.tv"), ("coursera", "coursera.org"), ("khanacademy", "khanacademy.org"), ("irctc", "irctc.co.in"), ("redbus", "redbus.in"),
    ("hackernews", "news.ycombinator.com")];
/// More that go by one name. Some of these are words or names as well ("tell Claude …"), so they count only
/// where that name is all that is to be opened.
const OPENED: &[(&str, &str)] = &[("gmailinbox", "mail.google.com"), ("googleclassroom", "classroom.google.com"), ("googleforms", "forms.google.com"), ("googlekeep", "keep.google.com"),
    ("googlechat", "chat.google.com"), ("googlescholar", "scholar.google.com"), ("googleearth", "earth.google.com"), ("googleanalytics", "analytics.google.com"), ("googleplay", "play.google.com"),
    ("googleplaystore", "play.google.com"), ("googlecolab", "colab.research.google.com"), ("gemini", "gemini.google.com"), ("youtubemusic", "music.youtube.com"), ("youtubestudio", "studio.youtube.com"),
    ("claude", "claude.ai"), ("perplexity", "perplexity.ai"), ("deepseek", "chat.deepseek.com"), ("grok", "grok.com"), ("huggingface", "huggingface.co"), ("kaggle", "kaggle.com"),
    ("yahoo", "yahoo.com"), ("bing", "bing.com"), ("duckduckgo", "duckduckgo.com"), ("icloud", "icloud.com"), ("messenger", "messenger.com"), ("facebookmessenger", "messenger.com"), ("bluesky", "bsky.app"),
    ("bbcnews", "bbc.com"), ("newyorktimes", "nytimes.com"), ("guardian", "theguardian.com"), ("verge", "theverge.com"), ("techcrunch", "techcrunch.com"), ("bloomberg", "bloomberg.com"), ("reuters", "reuters.com"), ("forbes", "forbes.com"),
    ("amazonindia", "amazon.in"), ("amazonprimevideo", "primevideo.com"), ("jiohotstar", "hotstar.com"), ("disneyhotstar", "hotstar.com"), ("sonyliv", "sonyliv.com"), ("zee5", "zee5.com"), ("crunchyroll", "crunchyroll.com"),
    ("rottentomatoes", "rottentomatoes.com"), ("bookmyshow", "bookmyshow.com"), ("paytm", "paytm.com"), ("phonepe", "phonepe.com"), ("zerodha", "zerodha.com"), ("zerodhakite", "kite.zerodha.com"), ("groww", "groww.in"), ("moneycontrol", "moneycontrol.com"),
    ("cricbuzz", "cricbuzz.com"), ("cricinfo", "espncricinfo.com"), ("espncricinfo", "espncricinfo.com"), ("espn", "espn.com"), ("lichess", "lichess.org"), ("monkeytype", "monkeytype.com"), ("roblox", "roblox.com"),
    ("leetcode", "leetcode.com"), ("hackerrank", "hackerrank.com"), ("codeforces", "codeforces.com"), ("codechef", "codechef.com"), ("geeksforgeeks", "geeksforgeeks.org"), ("w3schools", "w3schools.com"), ("codepen", "codepen.io"), ("replit", "replit.com"),
    ("arxiv", "arxiv.org"), ("producthunt", "producthunt.com"), ("substack", "substack.com"), ("wordpress", "wordpress.com"), ("wikihow", "wikihow.com"), ("yelp", "yelp.com"), ("zillow", "zillow.com"), ("craigslist", "craigslist.org"),
    ("behance", "behance.net"), ("dribbble", "dribbble.com"), ("unsplash", "unsplash.com"), ("pexels", "pexels.com"), ("freepik", "freepik.com"), ("deviantart", "deviantart.com"), ("glassdoor", "glassdoor.com"), ("naukri", "naukri.com"),
    ("fiverr", "fiverr.com"), ("upwork", "upwork.com"), ("asana", "app.asana.com"), ("clickup", "app.clickup.com"), ("hubspot", "app.hubspot.com"), ("miro", "miro.com"), ("airtable", "airtable.com"), ("calendly", "calendly.com"), ("vercel", "vercel.com")];

/// Where the website that everybody calls by this name is: "you tube", "the bbc".
pub fn known(name: &str) -> Option<String> {
    let find = |name: &str| { let key = key(name); listed(PLACES, &key).or_else(|| NAMES.contains(&key.as_str()).then(|| format!("{key}.com"))) };
    find(name).or_else(|| find(name.strip_prefix("the ")?))
}
fn key(name: &str) -> String { name.chars().filter(|c| !matches!(c, ' ' | '-' | '\'')).collect() }
fn listed(book: &[(&str, &str)], key: &str) -> Option<String> { book.iter().find(|(n, _)| *n == key).map(|(_, host)| host.to_string()) }

/// A plain host name, as it is written in an address. A bare word stands for its ".com".
fn address(host: &str) -> Option<String> {
    let label = |s: &str| !s.is_empty() && s.len() <= 63 && !s.starts_with('-') && !s.ends_with('-') && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
    if host.len() > 253 || !host.split('.').all(label) {
        return None;
    }
    if !host.contains('.') {
        return (host.len() >= 3 && host != "localhost" && host.bytes().any(|b| b.is_ascii_alphabetic())).then(|| format!("{host}.com"));
    }
    let end = host.rsplit('.').next()?;
    let no_site = matches!(end, "local" | "internal" | "localhost" | "exe" | "pdf" | "txt" | "md" | "docx" | "zip");
    (end.len() >= 2 && end.bytes().all(|b| b.is_ascii_alphabetic()) && !no_site).then(|| host.to_owned())
}

/// Is this the name of a file rather than an address: "budget.xlsx", "main.py"?
fn file_name(host: &str) -> bool {
    host.split_once('.').is_some_and(|(_, end)| ["doc", "xls", "xlsx", "ppt", "pptx", "csv", "rtf", "key", "pages", "numbers", "jpg", "jpeg", "png", "gif", "svg", "webp",
        "heic", "mp3", "mp4", "wav", "mov", "avi", "mkv", "json", "xml", "html", "htm", "css", "js", "ts", "py", "rs", "sh", "yml", "yaml", "toml", "log", "app",
        "dmg", "pkg", "iso", "rar", "tar", "gz", "bat"].contains(&end))
}

/// A website the person asks for, by a name everybody knows or by its address.
pub fn parse(input: &str) -> Option<Site> {
    let line = input
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .to_ascii_lowercase()
        .replace(" dot ", ".");
    let line = line.strip_prefix("please ").unwrap_or(&line);
    let rest = ["open ", "visit ", "go to ", "navigate to ", "launch ", "start ", "/open "]
        .iter()
        .find_map(|p| line.strip_prefix(p))?
        .trim();
    let (name, remainder) = match rest.split_once(" and ") {
        Some((first, _)) => (first.trim_end_matches(','), true),
        None => (rest, false),
    };
    place(name).map(|site| Site { remainder, ..site })
}

/// The site with this name or address, when that is all that is to be opened: "the BBC website", "my Gmail",
/// "chess dot com".
pub fn place(said: &str) -> Option<Site> {
    let said = said.trim().trim_end_matches(['.', '!', '?']).to_ascii_lowercase().replace(" dot ", ".");
    let name = ["the website ", "the site ", "website "].iter().find_map(|w| said.strip_prefix(w)).unwrap_or(&said);
    let name = [" in my browser", " in the browser", " in a browser", " in browser", " on the web", " online", " website", " web site", " webpage", " web page", " homepage", " home page", " page", " site"]
        .iter().filter(|end| **end != " page" || !name.starts_with("my ")).fold(name, |name, end| name.strip_suffix(end).unwrap_or(name));
    let own = name.strip_prefix("my ").unwrap_or(name);
    if let Some(host) = known(own).or_else(|| listed(OPENED, &key(own.strip_prefix("the ").unwrap_or(own)))) {
        return Some(Site { host, inferred: true, remainder: false });
    }
    let linked = name.strip_prefix("https://");
    let host = linked.unwrap_or(name.strip_prefix("the ").unwrap_or(name)).trim_end_matches('/');
    if !host.contains('.') || linked.is_none() && file_name(host) {
        return None;
    }
    Some(Site { host: address(host)?, inferred: false, remainder: false })
}

/// A validated https link a model may ask to open.
#[derive(Debug, PartialEq)]
pub struct Url {
    pub url: String,
    pub host: String,
}

/// Normalize a model-supplied link: https only, a bare word becomes `.com`,
/// no credentials, ports, control characters or look-alike (punycode/IDN) hosts.
pub fn normalize_url(input: &str) -> Result<Url, String> {
    let s = input.trim();
    if s.is_empty() || s.len() > 2048 {
        return Err("Give a short website address".into());
    }
    if s.chars().any(|c| c.is_control() || c.is_whitespace() || "\\\"'`<>".contains(c)) {
        return Err("That address has characters Openfall will not open".into());
    }
    let lower = s.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &s[8..]
    } else if lower.starts_with("http://") {
        return Err("Only https links are allowed".into());
    } else {
        s
    };
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(cut);
    if host.contains([':', '@', '%']) {
        return Err("Only plain https website addresses are allowed (no scheme, port or credentials)".into());
    }
    let host = host.to_ascii_lowercase();
    // A model writes "gmail" or "swiggy" for the site as well.
    let host = known(&host).or_else(|| address(&host)).ok_or("That is not a valid website address")?;
    if host.split('.').any(|l| l.starts_with("xn--")) {
        return Err("Look-alike (punycode) domains are not allowed".into());
    }
    let path = if path.is_empty() || path.starts_with('/') { path.to_owned() } else { format!("/{path}") };
    let path = if path.is_empty() { "/".to_owned() } else { path };
    Ok(Url { url: format!("https://{host}{path}"), host })
}

/// Where `goto` leads: to a web address, or to what a search of the web finds for these words, as
/// in any browser's own bar.
pub fn target(input: &str) -> Result<Url, String> {
    let (words, site) = (input.trim(), normalize_url(input));
    if site.is_ok() || !words.contains(' ') || words.contains("://") || words.chars().count() > 300 || words.chars().any(char::is_control) { return site; }
    normalize_url(&super::results::address("https://www.google.com/search?q={}", words))
}

/// Shops that run a separate site per country, where ".com" is only the American one. Most sites
/// find the visitor's country themselves and need no entry.
const SHOPS: &[(&str, &[(&str, &str)])] = &[
    ("amazon", &[("in", "in"), ("gb", "co.uk"), ("de", "de"), ("fr", "fr"), ("it", "it"), ("es", "es"), ("nl", "nl"), ("pl", "pl"), ("se", "se"),
        ("be", "com.be"), ("tr", "com.tr"), ("ae", "ae"), ("sa", "sa"), ("eg", "eg"), ("jp", "co.jp"), ("au", "com.au"), ("sg", "sg"),
        ("ca", "ca"), ("mx", "com.mx"), ("br", "com.br"), ("za", "co.za"), ("ie", "ie")]),
    ("ebay", &[("gb", "co.uk"), ("de", "de"), ("fr", "fr"), ("it", "it"), ("es", "es"), ("ca", "ca"), ("au", "com.au"), ("at", "at"), ("ch", "ch"),
        ("ie", "ie"), ("pl", "pl"), ("nl", "nl")]),
];

/// The site of the same shop in `country`, for its bare ".com" address.
fn shop_in(host: &str, country: &str) -> Option<String> {
    let name = host.strip_prefix("www.").unwrap_or(host).strip_suffix(".com")?;
    let (_, places) = SHOPS.iter().find(|(shop, _)| *shop == name)?;
    places.iter().find(|(c, _)| *c == country).map(|(_, end)| format!("{name}.{end}"))
}

/// Where the person shops: the site in their own country, when there is a separate one.
pub fn nearest(host: &str) -> String {
    country().and_then(|c| shop_in(host, c)).unwrap_or_else(|| host.to_string())
}

/// Did the person ask for exactly this address ("amazon.com"), or for the American site?
pub fn spelled_out(request: &str, host: &str) -> bool {
    let req = request.to_ascii_lowercase().replace(" dot ", ".");
    req.contains(host.strip_prefix("www.").unwrap_or(host))
        || req.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| matches!(w, "usa" | "america" | "american"))
}

/// How this computer writes the person's language and place: "en_IN".
fn locale() -> &'static str {
    static HERE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HERE.get_or_init(|| {
        #[cfg(target_os = "macos")]
        return std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLocale"]).stderr(std::process::Stdio::null())
            .output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
        #[cfg(windows)]
        {
            use windows::Win32::Globalization::{GetUserDefaultGeoName, GetUserDefaultLocaleName};
            let words = |buf: &[u16], n: i32| String::from_utf16_lossy(&buf[..(n.max(1) as usize - 1).min(buf.len())]);
            let (mut name, mut place) = ([0u16; 85], [0u16; 16]);
            // The region is a setting of its own there: English as in America, and a home in India.
            let (n, p) = unsafe { (GetUserDefaultLocaleName(&mut name), GetUserDefaultGeoName(&mut place)) };
            let (name, place) = (words(&name, n), words(&place, p));
            return if place.len() == 2 { format!("{name}@rg={place}zzzz") } else { name };
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        return std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default();
    })
}

/// Is this computer set to English?
pub fn english() -> bool { matches!(locale().split(['_', '-', '.', '@']).next(), Some("en" | "C" | "POSIX" | "")) }

/// The person's country, two lowercase letters: the region they chose, or where the clock is
/// set when that is the factory setting. Read from this computer; nothing is looked up online.
pub fn country() -> Option<&'static str> {
    static HERE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    HERE.get_or_init(|| {
        let zone = std::fs::read_link("/etc/localtime").ok().and_then(|p| p.to_str().map(str::to_owned));
        let table = std::fs::read_to_string("/usr/share/zoneinfo/zone.tab").unwrap_or_default();
        country_from(locale(), zone.as_deref(), &table)
    }).as_deref()
}

/// The languages a page may be in, as a browser says it: "en-IN,en;q=0.8,*;q=0.5".
pub fn languages() -> String { languages_of(locale(), country()) }
fn languages_of(locale: &str, country: Option<&str>) -> String {
    let own = locale.split(['_', '-', '.', '@']).next().filter(|l| (2..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_alphabetic())).unwrap_or("en").to_lowercase();
    let here = country.map(|c| format!("{own}-{},", c.to_uppercase())).unwrap_or_default();
    format!("{here}{own};q=0.8,{}*;q=0.5", if own == "en" { "" } else { "en;q=0.6," })
}

/// Where the person is and what they speak, as the search engine names the two: "in-en". None where
/// people there mostly speak something else than they do.
pub fn speaks() -> Option<&'static str> { speaks_of(locale(), country()) }
fn speaks_of(locale: &str, country: Option<&str>) -> Option<&'static str> {
    const ALL: &str = "ar-es au-en at-de be-fr be-nl br-pt bg-bg ca-en ca-fr cl-es cn-zh co-es hr-hr cz-cs dk-da ee-et fi-fi fr-fr de-de gr-el hu-hu in-en id-id id-en ie-en il-he it-it jp-ja kr-ko lv-lv lt-lt my-ms my-en mx-es nl-nl nz-en no-nb no-no pe-es ph-en pl-pl pt-pt ro-ro ru-ru sg-en sk-sk si-sl za-en es-es se-sv ch-de ch-fr ch-it th-th tr-tr ua-uk gb-en us-en ve-es vn-vi";
    let own = format!("{}-{}", country?.to_lowercase(), locale.split(['_', '-', '.', '@']).next()?.to_lowercase());
    // It has names of its own for some.
    ALL.split(' ').find(|r| *r == own).map(|r| match r { "gb-en" => "uk-en", "jp-ja" => "jp-jp", "kr-ko" => "kr-kr", "no-nb" => "no-no", "si-sl" => "sl-sl", r => r })
}
#[test]
fn the_region_is_said_only_where_it_fits() {
    assert_eq!([speaks_of("en_IN.UTF-8", Some("in")), speaks_of("en-GB", Some("gb")), speaks_of("ja_JP", Some("JP")), speaks_of("en_US", Some("de")), speaks_of("en", None), speaks_of("", Some("in"))], [Some("in-en"), Some("uk-en"), Some("jp-jp"), None, None, None]);
}

/// Do people here write the month before the day?
pub fn month_first() -> bool { country() == Some("us") }

fn country_from(locale: &str, zone: Option<&str>, table: &str) -> Option<String> {
    let region = region(locale);
    if region.as_deref().is_some_and(|r| r != "us") { return region; }
    let name = zone.and_then(|z| z.split_once("zoneinfo/")).map(|(_, n)| n);
    let place = name.and_then(|n| table.lines().find(|l| l.split('\t').nth(2) == Some(n)))
        .and_then(|l| l.get(..2)).map(str::to_ascii_lowercase);
    place.or(region)
}

/// "en_IN", "en_US@rg=inzzzz" or "hi_Deva_IN.UTF-8" to "in".
fn region(locale: &str) -> Option<String> {
    let l = locale.trim().to_ascii_lowercase();
    if let Some((_, r)) = l.split_once("rg=") { return r.get(..2).map(str::to_owned); }
    l.split(['.', '@']).next()?.split(['_', '-']).skip(1).find(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_alphabetic())).map(str::to_owned)
}

/// Does the person's own request name this host? Then opening it needs no approval.
pub fn mentioned(request: &str, host: &str) -> bool {
    let req = request.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(host);
    if req.contains(host) {
        return true;
    }
    let words: Vec<&str> = req.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let label = host.strip_suffix(".com").filter(|l| l.len() >= 3 && !l.contains('.'));
    // "Google Maps" names maps.google.com, and "You Tube" youtube.com.
    label.is_some_and(|l| words.contains(&l)) || named(request).iter().any(|h| h == host || nearest(h) == host)
}

/// The sites a text names, each at its address: "take it out of my Swiggy cart".
pub fn named(text: &str) -> Vec<String> {
    let text = text.to_ascii_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    (1..=3).flat_map(|n| words.windows(n).filter_map(|w| known(&w.concat())).collect::<Vec<_>>()).collect()
}

/// The site something is to be looked up on: "find it on Wikipedia", and not "the news on Tesla".
pub fn looked_up_on(request: &str) -> Option<String> {
    let text = request.to_ascii_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    (1..words.len()).filter(|i| matches!(words[i - 1], "on" | "from"))
        .filter(|i| *i < 2 || !matches!(words[i - 2], "news" | "info" | "information" | "update" | "updates" | "latest" | "opinion" | "opinions" | "review" | "reviews" | "report" | "facts" | "data" | "article" | "articles" | "video" | "videos"))
        .find_map(|i| (1..=3).rev().filter_map(|n| words.get(i..i + n)).find_map(|w| known(&w.concat())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_to_look_on() {
        for r in ["look up the population of Malta on Wikipedia and write it down", "get it from wikipedia"] { assert_eq!(looked_up_on(r).as_deref(), Some("wikipedia.org"), "{r}"); }
        for r in ["what is the news on Netflix", "how much is Netflix", "write it on the page", "wikipedia"] { assert_eq!(looked_up_on(r), None, "{r}"); }
    }
    #[test]
    fn urls() {
        let u = normalize_url("https://Rust-Lang.org/learn?x=1#a").unwrap();
        assert_eq!((u.url.as_str(), u.host.as_str()), ("https://rust-lang.org/learn?x=1#a", "rust-lang.org"));
        assert_eq!(normalize_url("swiggy").unwrap().url, "https://swiggy.com/");
        // Words are looked for, as in the bar of any browser. A broken address is still one.
        assert_eq!(target("weather in Delhi & Agra").unwrap().url, "https://www.google.com/search?q=weather+in+Delhi+%26+Agra");
        assert!(target("swiggy").unwrap().url == "https://swiggy.com/" && target("https://a b.com/x").is_err() && target("http://bank.example/ now").is_err() && target("two\nlines here").is_err() && target("a\"b").is_err());
        assert_eq!(normalize_url("github.com/rust-lang/rust").unwrap().url, "https://github.com/rust-lang/rust");
        assert_eq!(normalize_url("example.org?q=1").unwrap().url, "https://example.org/?q=1");
        for bad in [
            "", "http://site.com", "ftp://site.com", "javascript:alert(1)", "https://user:pw@site.com",
            "https://site.com@evil.com", "https://site.com:8080", "https://xn--pple-43d.com", "https://аpple.com",
            "https://123.45.67.8", "localhost", "https://foo.local", "https://a b.com", "https://site.com/\u{7}x",
            "file:///tmp", "https://site.com/\\x", "data:text/html,x", "https://site.com.",
        ] {
            assert!(normalize_url(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn shops_open_in_the_persons_country() {
        assert_eq!(shop_in("amazon.com", "in").as_deref(), Some("amazon.in"));
        assert_eq!(shop_in("www.amazon.com", "gb").as_deref(), Some("amazon.co.uk"));
        for (host, c) in [("amazon.com", "us"), ("amazon.de", "in"), ("swiggy.com", "in"), ("notamazon.com", "in"), ("smile.amazon.com", "in")] {
            assert_eq!(shop_in(host, c), None, "{host}");
        }
        let table = "#x\nIN\t+2232+08822\tAsia/Kolkata\nUS\t+40\tAmerica/New_York\tEastern";
        let c = |l: &str, z: &str| country_from(l, Some(z), table);
        assert_eq!(c("en_IN", "/x/zoneinfo/America/New_York").as_deref(), Some("in"));
        assert_eq!(c("en_US", "/var/db/timezone/zoneinfo/Asia/Kolkata").as_deref(), Some("in"));
        assert_eq!(c("en_US@rg=gbzzzz", "/x/zoneinfo/Asia/Kolkata").as_deref(), Some("gb"));
        assert_eq!(c("en_US.UTF-8", "/x/zoneinfo/America/New_York").as_deref(), Some("us"));
        assert_eq!(country_from("", None, ""), None);
        assert_eq!([languages_of("en_IN", Some("in")), languages_of("de_AT.UTF-8", Some("at")), languages_of("", None), languages_of("C", None)], ["en-IN,en;q=0.8,*;q=0.5", "de-AT,de;q=0.8,en;q=0.6,*;q=0.5", "en;q=0.8,*;q=0.5", "en;q=0.8,*;q=0.5"]);
        assert!(spelled_out("open amazon dot com", "amazon.com") && spelled_out("the american amazon", "amazon.com") && !spelled_out("open amazon", "amazon.com"));
    }
    #[test]
    fn mentions() {
        assert!(mentioned("open swiggy and order", "swiggy.com"));
        assert!(mentioned("go to https://www.rust-lang.org/", "www.rust-lang.org"));
        assert!(mentioned("check rust-lang.org", "rust-lang.org"));
        assert!(!mentioned("open my email", "evil.com"));
        assert!(!mentioned("open a swiggy-like thing", "swig.com"));
        assert!(mentioned("open google maps and find a cafe", "maps.google.com") && mentioned("message mum on whatsapp", "web.whatsapp.com"));
        assert!(!mentioned("open google", "mail.google.com"));
    }
    #[test]
    fn a_known_name_or_a_written_address() {
        for (said, host) in [("open You Tube", "youtube.com"), ("open the BBC website", "bbc.com"), ("visit the guardian", "theguardian.com"), ("start make my trip", "makemytrip.com"),
            ("open chess dot com", "chess.com"), ("go to my-shop.vercel.app", "my-shop.vercel.app"), ("open https://main.rs/", "main.rs"), ("open https://whats.app", "whats.app"),
            ("open swiggy in my browser", "swiggy.com"), ("open mail.example.co.uk", "mail.example.co.uk")] {
            assert_eq!(parse(said).map(|s| s.host).as_deref(), Some(host), "{said}");
        }
        for said in ["open cart", "go to settings", "open budget.xlsx", "open main.py", "open Notes.app", "open the site", "open version 3.5", "swiggy"] { assert_eq!(parse(said), None, "{said}"); }
        // A model may shorten any address it means.
        for (written, host) in [("gmail", "mail.google.com"), ("goodreads", "goodreads.com"), ("docs.rs", "docs.rs")] { assert_eq!(normalize_url(written).unwrap().host, host); }
    }
    #[test]
    fn web_only() {
        for bad in [
            "open file:///tmp",
            "open javascript:1",
            "open a.test@b.com",
            "open https://123.45.67.8",
            "open http://site.com",
            "open /tmp",
            "open evil.com/purchase",
            "open -arg",
            "open my notes",
            "open foo.local",
            "open a.org?pay=1",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
        let s = parse("Open Swiggy and order something").unwrap();
        assert!(s.remainder && s.inferred);
        assert_eq!(s.host, "swiggy.com");
        let s = parse("Visit https://Rust-Lang.org/").unwrap();
        assert_eq!(s.host, "rust-lang.org");
        assert!(!s.remainder && !s.inferred);
    }
}

#[cfg(feature = "realtime")]
pub fn browser_origin(url: &str) -> Option<String> {
    if url.contains(['\\', '?', '#']) || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let host = url.strip_prefix("https://")?.split('/').next()?.to_ascii_lowercase();
    address(&host).filter(|h| *h == host).map(|host| format!("https://{host}"))
}
