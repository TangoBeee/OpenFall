//! "Open Notes", however it is said: "hey, can you pull up the calculator again, please?", "YouTube
//! in Chrome". What has one meaning is opened by code, without waiting for a model. A name that is
//! an everyday word as well ("show me my messages") may be a part of the window in front, or one of
//! several services they use: that stays with the agent.
use super::early::{Certain, PLAIN};
use crate::{net::navigation, platform};

/// What things are called on this computer.
pub trait Names {
    /// Is there an app of this very name?
    fn app(&self, name: &str) -> bool;
    fn browser(&self, name: &str) -> bool { platform::is_browser(name) || platform::the_browser(name) }
    /// The website that an agent found for this name before.
    fn site(&self, _name: &str) -> Option<String> { None }
}
/// That, and the browser which an earlier part of the request opened.
pub struct Here<'a> { pub names: &'a dyn Names, pub browser: Option<&'a str> }

/// Politeness and small words before a request. They change nothing about what is to be opened.
const FRONT: &[&str] = &["hey", "hi", "hello", "openfall", "ok", "okay", "yeah", "yep", "yes", "yup", "sure", "alright", "all right", "right", "great", "cool", "nice", "perfect", "good", "well", "um", "uh", "umm", "uhh", "hmm", "oh", "so",
    "please", "kindly", "just", "quickly", "simply", "can you", "could you", "would you", "will you", "would you mind", "do you mind", "you can", "i want to", "i want you to", "i wanna", "i need to", "i need you to",
    "i'd like to", "i'd like you to", "i would like to", "i would like you to", "let's", "lets", "let us", "go ahead and", "go and", "and", "now", "then", "also", "first", "next", "again", "actually", "maybe", "bro", "dude", "buddy", "yaar", "bhai", "zara", "abhi"];
/// And after one.
const BACK: &[&str] = &["please", "for me", "now", "right now", "right away", "immediately", "asap", "again", "once more", "quickly", "quick", "real quick", "fast", "then", "too", "also", "as well", "thanks", "thank you", "will you", "would you", "can you", "could you",
    "ok", "okay", "first", "instead", "openfall", "only", "nothing else", "and nothing else", "that's it", "that's all", "if you can", "if possible", "bro", "dude", "buddy", "yaar", "bhai", "na", "zara", "abhi", "jaldi"];

/// Verbs that open whatever comes after them.
const OPEN: &[&str] = &["open", "open up", "opening", "reopen", "re-open", "launch", "launching", "start", "start up", "starting", "fire up", "boot up", "load up", "switch to", "switch over to", "switch back to"];
/// Those that may as well lead to a part of the window in front, or ask for an answer.
const GO: &[&str] = &["go to", "go back to", "go over to", "go on to", "go on", "head to", "head over to", "head back to", "take me to", "take me back to", "take me over to", "bring me to", "bring me back to", "get me to", "get me on", "get me back to",
    "jump to", "jump over to", "jump back to", "hop on", "hop onto", "hop on to", "hop over to", "navigate to", "browse to", "visit", "load", "run", "bring up", "pull up", "show me", "show"];
/// The same in other languages, before the name and after it: "abre YouTube", "YouTube kholo".
const ABROAD: &[&str] = &["abre", "abrir", "abra", "ouvre", "ouvrir", "ouvrez", "lance", "lancer", "lancez", "öffne", "starte", "apri", "avvia", "otwórz", "uruchom", "открой", "откройте", "запусти", "запустите", "відкрий", "buka", "bukakan", "mở", "öppna", "starta", "åpne", "åbn"];
const CLOSING: &[&str] = &["kholo", "khol do", "khol de", "khol dena", "kholna", "open karo", "open kar do", "open kar", "start karo", "start kar do", "launch karo", "chalu karo", "chalu kar do", "chalao", "chala do",
    "खोलो", "खोल दो", "खोलिए", "खोल दीजिए", "ओपन करो", "ओपन कर दो", "चालू करो", "चालू कर दो", "चलाओ", "öffnen", "starten", "aç"];
/// Where words are not kept apart.
const JOINED: (&[&str], &[&str]) = (&["打开", "打開", "開啟", "启动", "啟動"], &["を開いてください", "を開いて", "を起動して", "열어줘", "열어 줘", "켜줘"]);
const ARTICLES: &[&str] = &["el", "la", "le", "les", "o", "a", "das", "den", "die", "der", "il", "lo"];
/// Everyday words that mean only the app when they come after a verb of `GO`.
const CLEAR: &[&str] = &["calculator", "calc", "chess", "stickies", "voice memos", "dictionary"];

/// What comes after `word` at the start of a text, when it is a word of its own there. Letters are
/// compared one by one: in some languages a small one takes more room than its capital.
fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let mut rest = text.chars();
    for want in word.chars() { if !same(rest.next()?, want) { return None; } }
    let rest = rest.as_str();
    (rest.is_empty() || rest.starts_with([' ', ','])).then(|| rest.trim_start_matches([' ', ',']))
}
/// What comes before `word` at the end of one.
fn before<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let mut rest = text.chars();
    for want in word.chars().rev() { if !same(rest.next_back()?, want) { return None; } }
    let rest = rest.as_str();
    (rest.is_empty() || rest.ends_with([' ', ','])).then(|| rest.trim_end_matches([' ', ',']))
}
fn same(a: char, b: char) -> bool { a == b || a == '’' && b == '\'' || a.to_lowercase().eq(b.to_lowercase()) }
/// What the longest of these words leaves.
fn first<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> { words.iter().filter_map(|w| after(text, w)).min_by_key(|rest| rest.len()) }
fn last<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> { words.iter().filter_map(|w| before(text, w)).min_by_key(|rest| rest.len()) }

/// Without the marks around it.
pub(super) fn bare(s: &str) -> &str { s.trim_matches(|c: char| c.is_whitespace() || c == ',').trim_end_matches(['.', '!', '?', ',', ' ', '…']) }
/// One word of politeness less, at one end or the other.
fn lighter(s: &str) -> Option<&str> { first(s, FRONT).or_else(|| last(s, BACK)).map(bare) }

/// The same with one word of politeness less each time, all of it first. "Right click" and "next tab" keep
/// theirs: there it is no politeness.
pub fn less_and_less(said: &str) -> Vec<&str> {
    let mut all = vec![bare(said)];
    while let Some((s, less)) = all.last().and_then(|s| Some((*s, lighter(s)?))).filter(|(_, less)| !less.is_empty()) {
        let at = less.as_ptr() as usize - s.as_ptr() as usize;
        let cut = if at > 0 { &s[..at] } else { &s[less.len()..] };
        if ["right", "next", "first"].iter().any(|w| after(cut.trim(), w).is_some_and(str::is_empty)) && !cut.contains(',') { break; }
        all.push(less);
    }
    all
}

/// Without what comes before the request itself.
pub fn front(s: &str) -> &str {
    let mut s = s.trim_start_matches([' ', ',']);
    while let Some(less) = first(s, FRONT).filter(|less| !less.is_empty()) { s = less; }
    s
}
/// Is there nothing but politeness in it?
pub fn courtesy(s: &str) -> bool {
    let mut s = bare(s);
    while !s.is_empty() { match lighter(s) { Some(less) => s = less, None => return false } }
    true
}

/// What is to be opened, and whether the verb says so plainly.
pub fn verb(s: &str) -> Option<(&str, bool)> {
    let some = |s: &&str| !s.is_empty();
    if let Some(name) = first(s, OPEN).filter(some) { return Some((name, true)); }
    if let Some(name) = first(s, GO).filter(some) { return Some((name, false)); }
    // "Pull YouTube up."
    if let Some(name) = before(s, "up").and_then(|s| first(s, &["pull", "bring", "fire", "boot"])).filter(some) { return Some((name, false)); }
    let front = first(s, ABROAD).or_else(|| JOINED.0.iter().find_map(|w| s.strip_prefix(w))).map(|name| first(name, ARTICLES).unwrap_or(name));
    let back = || last(s, CLOSING).or_else(|| JOINED.1.iter().find_map(|w| s.strip_suffix(w))).map(|name| before(name, "ko").unwrap_or(name));
    front.or_else(back).map(str::trim).filter(some).map(|name| (name, true))
}

/// The app, the website or the folder with this name. `sure`: the words around it leave no doubt that
/// it is to be opened.
fn thing(said: &str, sure: bool, here: &Here) -> Option<Certain> {
    let said = said.trim_matches(['"', '“', '”', ' ']);
    if said.is_empty() || said.chars().count() > 80 { return None; }
    if platform::the_browser(said) { return here.names.app("browser").then(|| Certain::App("browser".into())); }
    let site = |name: &str, browser: Option<&str>| navigation::place(name).map(|site| Certain::Site {
        // A name, not an address: the shop's site in the person's own country.
        host: if site.inferred { navigation::nearest(&site.host) } else { site.host }, browser: browser.map(str::to_string) });
    let low = said.to_ascii_lowercase();
    let browser = [" in ", " on ", " using ", " with ", " via "].iter().find_map(|way| {
        let at = low.rfind(way)?;
        let name = first(&said[at + way.len()..], &["the", "my"]).unwrap_or(&said[at + way.len()..]);
        let name = before(name, "browser").filter(|n| !n.is_empty()).unwrap_or(name);
        (name.split(' ').count() < 4 && !platform::the_browser(name) && here.names.browser(name) && here.names.app(name)).then_some((&said[..at], name))
    });
    if let Some((what, browser)) = browser { return site(what, Some(browser)); }
    let mine = first(said, &["my", "our"]);
    let name = mine.or_else(|| after(said, "the")).unwrap_or(said);
    // "The Notes app" is the app, whatever else the word may mean.
    let app = ["app", "application", "program"].iter().find_map(|w| before(name, w).or_else(|| after(name, w))).filter(|n| !n.is_empty());
    let word = app.unwrap_or(name).to_lowercase();
    if app.is_none() && (mine.is_some() || !sure) && PLAIN.contains(&word.as_str()) && !CLEAR.contains(&word.as_str()) { return None; }
    // "Downloads" alone may be the list of the browser in front.
    if let Some(folder) = platform::home_folder(said).filter(|f| before(said, "folder").is_some() || sure && mine.is_some() && matches!(*f, "Downloads" | "Documents")) {
        return Some(Certain::App(format!("{} folder", folder.to_lowercase())));
    }
    let fits = |n: &str| !n.contains(['.', '/', ':', '"']) && (1..=5).contains(&n.split_whitespace().count()) && !n.to_ascii_lowercase().contains(" and ");
    let mut names = vec![said, name, app.unwrap_or(name)];
    names.dedup();
    if let Some(name) = names.into_iter().find(|n| fits(n) && here.names.app(n)) { return Some(Certain::App(name.to_string())); }
    site(app.unwrap_or(said), here.browser)
}

/// What a clause opens, when that has one meaning, and whether its verb says so plainly.
pub fn opens(clause: &str, here: &Here) -> Option<(Certain, bool)> {
    if let Some(name) = crate::ui::tasks::behind_target(clause) {
        if name.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) {
            if let Ok(url) = navigation::normalize_url(name) { return Some((Certain::Site { host: url.url, browser: here.browser.map(str::to_owned) }, true)); }
        }
        return match thing(name, true, here) {
            Some(step @ Certain::Site { .. }) => Some((step, true)),
            _ => None,
        };
    }
    let mut s = bare(clause);
    // "Start the music", "music chalao": it is to be heard, and not only to be open.
    let low = s.to_lowercase();
    if low.split_whitespace().any(|w| matches!(w, "music" | "song" | "songs" | "gaana" | "gaane" | "gana")) && !low.contains("app") && low.split_whitespace().any(|w| matches!(w, "start" | "starting" | "chalao" | "chala" | "chalu")) { return None; }
    loop {
        if let Some((name, sure)) = verb(s) { if let Some(step) = thing(name, sure, here) { return Some((step, sure)); } }
        let Some(less) = lighter(s) else { break };
        s = less;
    }
    // One that had to be found the first time.
    let host = here.names.site(&wished(clause)?.name())?;
    Some((Certain::Site { host, browser: here.browser.map(str::to_string) }, true))
}

/// One thing that they want open and nothing else, by the words of its name: "paint", which is to
/// be a website, in "can you open the paint website".
#[derive(Debug, PartialEq)]
pub struct Wish { pub words: Vec<String>, pub web: bool }
impl Wish {
    /// How it is remembered.
    pub fn name(&self) -> String { format!("{}{}", self.words.join(" "), if self.web { " website" } else { "" }) }
    /// Does this name mean the same one wherever it is said? "The company website" depends on what they were
    /// just reading, and "the dashboard" may be a part of any window.
    pub fn lasts(&self) -> bool {
        const DEPENDS: &[&str] = &["company", "companies", "firm", "project", "product", "brand", "client", "customer", "author", "seller", "vendor", "hotel", "restaurant", "event", "conference", "random", "correct", "right", "wrong", "real", "actual", "main", "similar", "different", "better"];
        const PARTS: &[&str] = &["dashboard", "inbox", "profile", "account", "admin", "cart", "basket", "orders", "history", "docs", "documents", "document", "wiki", "blog", "forum", "support", "help", "search", "menu", "sidebar", "feed", "issues", "pull", "requests", "list", "chat", "chats", "channel",
            "folder", "report", "reports", "downloads", "bookmarks", "extensions", "shop", "tasks", "board", "activity", "notifications", "library", "gallery", "table", "sheet", "slides", "form", "map", "video", "videos", "playlist", "game", "editor", "schedule", "team", "email", "emails",
            "status", "pricing", "settings", "contact", "about", "login", "start", "front", "landing", "results"];
        !self.words.iter().any(|w| DEPENDS.contains(&w.as_str())) && self.words.iter().any(|w| !PARTS.contains(&w.as_str()) && (self.web || !PLAIN.contains(&w.as_str())))
    }
}
/// What a request opens first, and whether that is all of it: "open the paint website and draw a cat" is more.
pub fn wish(request: &str) -> Option<(Wish, bool)> {
    let (mut rest, later) = request.trim().split_once('\n').unwrap_or((request.trim(), ""));
    loop {
        let (clause, next, last) = super::early::next_clause(rest);
        if !courtesy(clause) { return Some((wished(clause)?, later.trim().is_empty() && courtesy(&rest[next..]))); }
        if last { return None; }
        rest = &rest[next..];
    }
}
/// The site that an agent went to with this line, for the name to be remembered with it: the front page of one,
/// and by its own knowledge. A page could have planted an address that stood in the window before.
pub fn led(line: &str, request: &str, window: &str) -> Option<String> {
    let url = line.trim_start().strip_prefix("goto ")?.split('"').nth(1)?.trim().to_lowercase();
    let host = url.strip_prefix("https://").unwrap_or(&url);
    let host = host.strip_suffix('/').unwrap_or(host);
    let plain = host.strip_prefix("www.").unwrap_or(host);
    let labels: Vec<&str> = plain.split('.').collect();
    let fits = labels.len() > 1 && host.len() < 80 && labels.iter().all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) && labels.last().is_some_and(|l| l.len() > 1 && l.chars().all(|c| c.is_ascii_alphabetic()));
    let (window, said) = (window.to_lowercase(), request.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>());
    let planted = window.contains(plain) || labels.iter().rev().skip(1).any(|l| l.len() > 3 && window.contains(l) && !said.contains(&l.replace('-', "")));
    (fits && !planted).then(|| host.to_string())
}
/// "No, not that one": what was opened last is not what they meant.
pub fn refuses(said: &str) -> bool {
    const NOT: &[&str] = &["no", "nope", "nah", "wrong", "not that", "not this", "not the", "that's not", "that is not", "that's the wrong", "that's wrong", "that isn't", "that was not", "that wasn't", "this is not", "this isn't", "this is the wrong", "this is wrong", "it's not", "it's the wrong", "it's wrong", "nahi", "nahin", "galat", "नहीं", "गलत", "nein", "non"];
    first(front(said.split(['.', '!', ',', ';']).find(|s| !courtesy(s)).unwrap_or_default()), NOT).is_some_and(|rest| first(rest, &["problem", "worries", "need", "thanks", "thank you"]).is_none())
}

pub fn wished(clause: &str) -> Option<Wish> {
    // "Show me the weather" wants an answer, not a page.
    const ANSWERS: &[&str] = &["show me", "show", "run", "bring up", "pull up"];
    const WEB: &[&str] = &["website", "web site", "webpage", "web page", "homepage", "home page", "site", "page", "online"];
    const LINK: &[&str] = &["the", "a", "an", "my", "our", "of", "for", "app", "application", "program", "official", "me"];
    // More than a name: which one it is has to be looked for.
    const WHICH: &[&str] = &["this", "that", "these", "those", "it", "them", "here", "there", "last", "latest", "first", "second", "third", "next", "previous", "other", "another", "new", "newest", "old", "all", "some", "any", "every", "same", "and", "or",
        "in", "on", "to", "from", "with", "using", "about", "by", "at", "not", "no", "if", "when", "where", "which", "who", "what", "tab", "window", "file", "link", "result", "one", "private", "incognito", "your", "their", "his", "her", "its"];
    let mut s = bare(clause);
    let (name, loose) = loop {
        if let Some((name, sure)) = verb(s) { break (name, !sure && first(s, ANSWERS).is_some()); }
        s = lighter(s)?;
    };
    let mut name = bare(name.trim_matches(['"', '“', '”', ' ']));
    while let Some(less) = last(name, BACK).filter(|n| !n.is_empty()) { name = less; }
    let (shorter, ahead) = (last(name, WEB).map(bare), first(name, &["the website", "the site", "website"]));
    let web = shorter.is_some_and(|n| !n.is_empty()) || ahead.is_some();
    let name = ahead.or(shorter.filter(|n| !n.is_empty())).unwrap_or(name).to_lowercase();
    let words: Vec<String> = name.split(|c: char| !c.is_alphanumeric() && !('\u{900}'..='\u{97f}').contains(&c)).filter(|w| !w.is_empty() && !LINK.contains(w)).map(str::to_string).collect();
    ((1..=4).contains(&words.len()) && (web || !loose) && !words.iter().any(|w| WHICH.contains(&w.as_str()))).then_some(Wish { words, web })
}

/// A name and nothing else: the next one in "open Notes and Calculator", or all that was said.
pub fn named(said: &str, sure: bool, here: &Here) -> Option<Certain> {
    let mut s = bare(said);
    loop {
        if let Some(step) = thing(s, sure, here) { return Some(step); }
        s = lighter(s)?;
    }
}

/// A name without what may be said around it: "the Notes app" and "notes" are the same.
pub fn called(name: &str) -> String {
    let name = first(name.trim(), &["the", "my"]).unwrap_or(name.trim());
    last(name, &["app", "application", "program"]).filter(|n| !n.is_empty()).unwrap_or(name).to_lowercase()
}
/// Is this what the clause is about in the end: "can you open up Chess" and `Chess`?
pub fn ends_with(clause: &str, name: &str) -> bool {
    let mut s = bare(clause);
    while let Some(less) = lighter(s) { s = less; }
    let (s, name) = (called(s), called(name));
    s == name || s.strip_suffix(name.as_str()).is_some_and(|s| s.ends_with(' '))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Mine;
    impl Names for Mine {
        fn app(&self, name: &str) -> bool { has(name) }
        fn browser(&self, name: &str) -> bool { platform::the_browser(name) || matches!(name.to_lowercase().as_str(), "chrome" | "firefox") }
        fn site(&self, name: &str) -> Option<String> { match name { "paint website" => Some("jspaint.app".into()), "acme wiki" => Some("wiki.acme.example".into()), _ => None } }
    }
    const APPS: &[&str] = &["chrome", "firefox", "notes", "calculator", "calendar", "messages", "app store", "chess", "browser", "vs code", "slack", "zoom", "music", "terminal", "photos"];
    fn has(name: &str) -> bool { let l = name.to_lowercase(); let l = l.strip_prefix("the ").unwrap_or(&l); APPS.contains(&l.strip_suffix(" app").unwrap_or(l)) || l == "app store" }
    const HERE: Here = Here { names: &Mine, browser: None };
    fn opened(said: &str) -> String {
        opens(said, &HERE).map_or(String::new(), |(step, _)| match step {
            Certain::App(name) => called(&name),
            Certain::Site { host, browser } => format!("{host}{}", browser.map(|b| format!(" in {b}")).unwrap_or_default()),
            Certain::Keys(_) => unreachable!(),
        })
    }

    #[test]
    fn an_explicit_background_address_is_opened_by_code() {
        assert_eq!(opened("Please open https://board.example/Case in the background"), "https://board.example/Case");
        assert_eq!(opened("Open board.example in a background tab"), "board.example");
        assert_eq!(opened("Open Notes in the background"), "");
    }

    #[test]
    fn a_thing_is_opened_however_it_is_said() {
        for (said, what) in [
            ("open notes", "notes"), ("Open up Notes.", "notes"), ("open notes now", "notes"), ("open notes for me please", "notes"), ("can you please open up the notes app for me", "notes"), ("Hey, can you open Notes?", "notes"),
            ("yeah open notes", "notes"), ("and now open notes again", "notes"), ("would you mind opening notes", "notes"), ("I'd like to open notes", "notes"), ("I’d like you to open notes", "notes"), ("open notes application", "notes"), ("please open the app notes", "notes"),
            ("open my notes app", "notes"), ("show me the notes app", "notes"), ("switch back to notes", "notes"), ("open notes and nothing else", "notes"), ("open \"Notes\"", "notes"), ("open the messages", "messages"),
            ("bring up the calculator", "calculator"), ("pull up calculator", "calculator"), ("pull the calculator up", "calculator"), ("show me the calculator", "calculator"), ("go to chess", "chess"), ("go back to slack", "slack"), ("run chrome", "chrome"), ("open the app store", "app store"),
            ("open the browser", "browser"), ("open my browser please", "browser"), ("open a web browser", "browser"), ("launch my chrome", "chrome"), ("switch to messages", "messages"),
            ("open my downloads", "downloads folder"), ("open the downloads folder", "downloads folder"), ("take me to my documents folder", "documents folder"), ("show me the music folder", "music folder"),
            ("open youtube now", "youtube.com"), ("can you please open up youtube for me", "youtube.com"), ("open youtube in chrome", "youtube.com in chrome"), ("open the youtube website in my Firefox browser", "youtube.com in Firefox"), ("Open YouTube on Chrome, please.", "youtube.com in Chrome"),
            ("take me to youtube", "youtube.com"), ("head over to youtube", "youtube.com"), ("pull up youtube", "youtube.com"), ("pull youtube up", "youtube.com"), ("show me youtube", "youtube.com"), ("go on youtube", "youtube.com"), ("open the youtube app", "youtube.com"), ("open youtube in the browser", "youtube.com"),
            ("open my gmail", "mail.google.com"), ("open gmail inbox", "mail.google.com"), ("open the bbc news site", "bbc.com"), ("open the new york times", "nytimes.com"), ("open the wikipedia page", "wikipedia.org"), ("open amazon india", "amazon.in"),
            ("open the chess dot com website", "chess.com"), ("open chess dot com again", "chess.com"), ("open www.example.org right now", "www.example.org"), ("open slack website", "app.slack.com"),
            ("abre YouTube", "youtube.com"), ("abre el Chrome, por favor", ""), ("ouvre YouTube", "youtube.com"), ("Öffne YouTube", "youtube.com"), ("YouTube öffnen", "youtube.com"), ("открой YouTube", "youtube.com"), ("youtube kholo", "youtube.com"), ("bhai YouTube ko khol do", "youtube.com"), ("YouTube खोलो", "youtube.com"),
            // Found by an agent before.
            ("open the paint website", "jspaint.app"), ("Can you go to the website of paint now please", "jspaint.app"), ("take me to the paint site again", "jspaint.app"), ("show me the paint website", "jspaint.app"), ("open acme wiki", "wiki.acme.example"), ("open paint", ""),
            ("chrome open karo", "chrome"), ("打开YouTube", "youtube.com"), ("YouTubeを開いて", "youtube.com"), ("YouTube 열어줘", "youtube.com"),
        ] { assert_eq!(opened(said), what, "{said}"); }
    }

    #[test]
    fn what_may_mean_something_else_stays_with_the_agent() {
        for said in [
            // One of several services they use, or a part of the window in front.
            "open my notes", "open my calendar", "open downloads", "open documents", "go to messages", "show me my messages", "show me photos", "go to music", "pull up my calendar", "take me to notes", "go to terminal", "go to settings", "go to downloads",
            // More than a name.
            "open notes and write hello", "open the last note", "open youtube videos of cats", "show me photos of cats", "open the file", "open cart", "open it", "open that", "open", "open up", "go on", "go on playing", "open notes in chrome", "open a calculator website",
            "open whatsapp and tell him to come", "open youtube on my phone", "open youtube in a new tab", "open youtube in incognito", "open youtube on Safari", "run the tests", "start the timer", "show me the way to the app",
            // Not asked for.
            "don't open notes", "how do I open notes", "why did you open notes", "did you open youtube", "when I open youtube it crashes", "close notes", "I will open notes", "we were on youtube", "notes", "youtube",
            "right click notes", "next tab", "first one", "tell them to open notes",
        ] { assert_eq!(opened(said), "", "{said}"); }
    }

    #[test]
    fn what_is_wished_for_is_one_thing_with_a_name() {
        let wish = |said: &str| wished(said).map(|w| w.name()).unwrap_or_default();
        for (said, name) in [("open the paint website", "paint website"), ("Hey, can you open paint website now?", "paint website"), ("open the website of the indian railways", "indian railways website"), ("open my calendar", "calendar"), ("go to the Acme wiki, please", "acme wiki"),
            ("open jenkins", "jenkins"), ("take me to hacker rank", "hacker rank"), ("show me the jenkins page", "jenkins website"), ("open website paint", "paint website"), ("open spotify app", "spotify")] { assert_eq!(wish(said), name, "{said}"); }
        for said in ["show me the weather", "open the site", "open their website", "open the last invoice", "open this", "open it", "open the first link", "open paint and draw a cat", "open paint in chrome", "open a new document", "paint website", "find the paint website", "open", "how do I open paint", "open the page where I left off yesterday evening"] { assert_eq!(wish(said), "", "{said}"); }
    }

    #[test]
    fn what_a_request_opens_first_and_whether_that_is_all() {
        let of = |said: &str| wish(said).map(|(w, all)| (w.name(), all));
        for (said, all) in [("open the paint website", true), ("Okay, open the paint website, please", true), ("open the paint website, thanks", true), ("open paint website and draw a cat", false), ("open the paint website, then a new tab", false), ("open the paint website\nand draw a cat", false)] { assert_eq!(of(said), Some(("paint website".into(), all)), "{said}"); }
        for said in ["", "please", "draw a cat and open the paint website", "open it and draw a cat"] { assert_eq!(of(said), None, "{said}"); }
        // A name that means another one wherever it is said is not kept.
        for (said, lasts) in [("open the paint website", true), ("open the weather website", true), ("open acme wiki", true), ("open jenkins", true), ("open the company website", false), ("open the dashboard", false), ("open the messages", false), ("open my orders", false), ("open the pull requests", false)] { assert_eq!(wish(said).unwrap().0.lasts(), lasts, "{said}"); }
        for said in ["No, not that one", "nope", "not that one", "wrong site", "That's not it.", "No. The other one", "ok no", "nahi, woh nahi"] { assert!(refuses(said), "{said}"); }
        for said in ["now open mail", "no problem", "no thanks", "note this down", "not bad", "open the other one", "nice"] { assert!(!refuses(said), "{said}"); }
    }

    #[test]
    fn only_a_front_page_that_the_agent_knew_by_itself_is_kept() {
        let window = "App: Firefox — Inbox\n1 tab \"Inbox\"\n2 link \"Try our new paint site at drawpaint.example\"\n3 link \"HackerRank test\"\n4 link \"wiki.acme.example/start\"";
        for (line, said, host) in [("goto \"jspaint.app\"", "open the paint website", "jspaint.app"), ("goto \"https://www.jspaint.app/\" in \"Firefox\"", "open the paint website", "www.jspaint.app"), ("goto \"hackerrank.com\"", "open hacker rank", "hackerrank.com"),
            // It stood there, or a part of it that nobody said did.
            ("goto \"drawpaint.example\"", "open the paint website", ""), ("goto \"new.drawpaint.example\"", "open the paint website", ""), ("goto \"wiki.acme.example\"", "open acme wiki", ""), ("goto \"hackerrank.com\"", "open the coding test website", ""),
            // Not a front page, or no public address.
            ("goto \"example.org/paint\"", "open the paint website", ""), ("goto \"example.org?q=paint\"", "open the paint website", ""), ("goto \"http://example.org\"", "open the paint website", ""), ("goto \"localhost\"", "open the paint website", ""), ("goto \"example.org:8080\"", "open the paint website", ""),
            ("goto \"192.168.0.1\"", "open the router website", ""), ("goto \"me@example.org\"", "open the paint website", ""), ("open \"Paint\"", "open paint", ""), ("goto paint", "open paint", "")] {
            assert_eq!(led(line, said, window).unwrap_or_default(), host, "{line}");
        }
    }

    #[test]
    fn politeness_goes_one_word_at_a_time() {
        for (said, all) in [("Hey, can you click save now, please?", vec!["Hey, can you click save now, please", "can you click save now, please", "click save now, please", "click save now", "click save"]), ("right click on the picture", vec!["right click on the picture"]), ("next tab please", vec!["next tab please"]),
            ("ok go back", vec!["ok go back", "go back"]), ("save", vec!["save"]), ("please", vec!["please"])] { assert_eq!(less_and_less(said), all, "{said}"); }
    }

    #[test]
    fn a_name_alone_and_nothing_but_politeness() {
        let alone = |said: &str| named(said, false, &HERE).map(|s| s.describe()).unwrap_or_default();
        for (said, what) in [("YouTube.", "opened youtube.com"), ("youtube.com", "opened youtube.com"), ("calculator please", "opened calculator"), ("the notes app", "opened the notes app"), ("chrome", "opened chrome"), ("youtube in chrome", "opened youtube.com"),
            ("notes", ""), ("messages", ""), ("hello", ""), ("what", ""), ("", ""), ("thank you", ""), ("youtube is down", ""), ("the calculator is wrong", "")] { assert_eq!(alone(said), what, "{said}"); }
        for said in ["hey", "Hey, Openfall!", "thank you.", "ok, thanks", "please", "and nothing else", "right now", "", " , "] { assert!(courtesy(said), "{said}"); }
        for said in ["hey there is more", "now write", "no", "thanks but wait", "notes"] { assert!(!courtesy(said), "{said}"); }
        assert_eq!((front("Hey, so can you take it"), front("okay"), front("now, tell Sam")), ("take it", "okay", "tell Sam"));
        assert!(ends_with("can you open up the Chess app now", "chess") && ends_with("open the notes application", "the notes app") && !ends_with("open chess club", "chess") && !ends_with("open mychess", "chess"));
    }
}
