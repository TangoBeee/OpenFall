//! Pure app-name matching shared by every platform: ranking installed names
//! against what a person or model typed, well-known home folders, browsers.
use std::path::PathBuf;

#[derive(Debug, PartialEq)]
pub enum Pick {
    One(String),
    /// Several apps match equally well; the caller must not guess.
    Ties(Vec<String>),
    None,
}

const MAKERS: [&str; 4] = ["google ", "microsoft ", "apple ", "mozilla "];

fn strip_maker(n: &str) -> &str {
    MAKERS.iter().find_map(|m| n.strip_prefix(m)).unwrap_or(n)
}
fn is_version(w: &str) -> bool {
    let w = w.strip_prefix('v').unwrap_or(w);
    w.chars().any(|c| c.is_ascii_digit()) && w.chars().all(|c| c.is_ascii_digit() || c == '.')
}
fn strip_version(n: &str) -> String {
    n.split_whitespace().filter(|w| !is_version(w)).collect::<Vec<_>>().join(" ")
}
fn aliases(q: &str) -> &'static [&'static str] {
    match q.trim_end_matches(" browser") {
        "chrome" => &["google chrome"],
        "edge" | "ms edge" => &["microsoft edge"],
        "firefox" | "ff" => &["firefox"],
        "safari" => &["safari"],
        "brave" => &["brave browser", "brave"],
        "vs code" | "vscode" | "code" => &["visual studio code"],
        "word" => &["microsoft word"],
        "excel" => &["microsoft excel"],
        "powerpoint" | "ppt" => &["microsoft powerpoint"],
        "outlook" => &["microsoft outlook"],
        "teams" => &["microsoft teams"],
        "settings" | "preferences" | "system preferences" => &["system settings", "settings", "system preferences"],
        "calc" => &["calculator"],
        "term" => &["terminal"],
        "zoom" => &["zoom.us"],
        _ => &[],
    }
}

fn matches(tier: usize, q: &str, qw: &[&str], n: &str) -> bool {
    // "Google Calendar" is never another maker's Calendar.
    if q.starts_with("google ") && !n.starts_with("google ") {
        return false;
    }
    let nw: Vec<&str> = n.split_whitespace().collect();
    match tier {
        0 => n == q,
        1 => strip_maker(n) == strip_maker(q),
        2 => {
            let (a, b) = (strip_version(strip_maker(n)), strip_version(strip_maker(q)));
            !a.is_empty() && a == b
        }
        3 => aliases(q).contains(&n),
        4 => nw.len() >= qw.len() && nw.iter().zip(qw).all(|(a, b)| a == b),
        _ => qw.iter().all(|w| nw.contains(w)),
    }
}

/// Rank `names` against `query`: exact, without maker prefix, without version
/// digits, known alias, word prefix, then all words present. The best tier
/// with exactly one app wins; more than one is a tie.
pub fn rank(query: &str, names: &[String]) -> Pick {
    best(query, names, 6)
}

/// Like `rank`, but only for an app's whole name or what everybody calls it. "Studio code" is
/// neither, so opening it without asking a model would be a guess.
pub fn exactly(query: &str, names: &[String]) -> Pick {
    best(query, names, 4)
}

fn best(query: &str, names: &[String], tiers: usize) -> Pick {
    let q = query.trim().to_lowercase();
    let q = q.strip_prefix("the ").unwrap_or(&q).trim_end_matches(" app").to_owned();
    let qw: Vec<&str> = q.split_whitespace().collect();
    if qw.is_empty() {
        return Pick::None;
    }
    for tier in 0..tiers {
        let mut hits: Vec<&String> = vec![];
        for n in names {
            let l = n.to_lowercase();
            if matches(tier, &q, &qw, &l) && !hits.iter().any(|h| h.to_lowercase() == l) {
                hits.push(n);
            }
        }
        match hits.len() {
            0 => continue,
            1 => return Pick::One(hits[0].clone()),
            _ => {
                hits.sort_by_key(|n| (n.len(), n.to_lowercase()));
                return Pick::Ties(hits.into_iter().cloned().collect());
            }
        }
    }
    Pick::None
}

const NO_APP: &str = "No app called";
/// Does this error say that there is no such app, and not that there are several?
pub fn no_app(error: &str) -> bool { error.starts_with(NO_APP) }
/// The error a model gets for a pick that is not a single app. `have` is what is installed: the
/// thing that was meant may go by another name there, or be started by one of them.
pub fn pick_error(query: &str, pick: Pick, have: &[String]) -> String {
    match pick {
        Pick::One(_) => String::new(),
        Pick::Ties(c) => {
            let list = c.iter().take(6).map(|n| format!("{n:?}")).collect::<Vec<_>>().join(", ");
            format!("{query:?} matches several apps: {list}. Open one of them by its full name.")
        }
        Pick::None => {
            let miss = format!("{NO_APP} {query:?} is installed or open. If this is a website, use goto.");
            let have = offered(have);
            if have.is_empty() { return miss; }
            format!("{miss} Or open the one of these that it is, or that starts it (a game is started by its launcher): {}.", have.join(", "))
        }
    }
}

/// Installed names worth offering: each once, in order, without what only comes along with an app.
fn offered(have: &[String]) -> Vec<&str> {
    const EXTRAS: [&str; 9] = ["uninstall", "uninstaller", "readme", "help", "documentation", "manual", "website", "license", "openfall"];
    let mut out: Vec<&str> = have.iter().map(|n| n.trim())
        .filter(|n| !n.is_empty() && !n.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| EXTRAS.contains(&w))).collect();
    out.sort_by_key(|n| n.to_lowercase());
    out.dedup_by_key(|n| n.to_lowercase());
    out.truncate(100);
    out
}

/// Is this the title of the window of `name` itself? "Minecraft 1.21.4 - Singleplayer" is that of
/// Minecraft; "Minecraft Launcher" and "minecraft.txt" are not.
#[cfg_attr(windows, allow(dead_code))]
pub fn titled(title: &str, name: &str) -> bool {
    let (title, name) = (title.trim().to_lowercase(), name.trim().to_lowercase());
    let name = name.strip_prefix("the ").unwrap_or(&name).trim_end_matches(" game").trim_end_matches(" app");
    let Some(rest) = title.strip_prefix(name).filter(|_| !name.is_empty()) else { return false };
    let rest = rest.trim_start_matches(['*', '®', '™']);
    let next = rest.split_whitespace().next().unwrap_or_default();
    rest.is_empty() || rest.starts_with([':', '|'])
        || rest.starts_with(char::is_whitespace) && (is_version(next.trim_matches(['(', ')', '[', ']', ',', ':'])) || !next.starts_with(char::is_alphanumeric))
}

const BROWSERS: [&str; 13] = [
    "safari", "chrome", "chromium", "edge", "firefox", "brave", "arc", "opera", "vivaldi", "zen",
    "orion", "waterfox", "librewolf",
];
pub fn is_browser(name: &str) -> bool {
    let l = name.to_lowercase();
    !l.contains("remote")
        && l.split(|c: char| !c.is_alphanumeric()).any(|w| BROWSERS.contains(&w))
}

/// "The browser", "my web browser": the one they use, whatever it is called.
pub fn the_browser(name: &str) -> bool {
    let l = name.trim().to_lowercase();
    let l = ["the ", "my ", "a ", "an ", "our "].iter().find_map(|w| l.strip_prefix(w)).unwrap_or(&l);
    matches!(l, "browser" | "web browser" | "internet browser" | "default browser" | "usual browser" | "internet")
}

/// Does the person name a browser? "The edge of the board" and "be brave" do not.
pub fn names_browser(text: &str) -> bool {
    let l = text.to_lowercase();
    let w: Vec<&str> = l.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    w.iter().enumerate().any(|(i, x)| BROWSERS.contains(x) && (!["edge", "brave", "arc", "opera", "zen", "orion"].contains(x)
        || i > 0 && ["in", "on", "open", "use", "using", "with", "launch", "microsoft", "to", "start"].contains(&w[i - 1])
        || w.get(i + 1) == Some(&"browser")))
}

#[test]
fn a_browser_is_named_or_not() {
    for yes in ["open chrome and find pens", "use Edge", "do it in Brave", "arc browser please"] { assert!(names_browser(yes), "{yes}"); }
    for no in ["move it to the edge", "play the chess", "be brave and win", "watch an opera"] { assert!(!names_browser(no), "{no}"); }
    for yes in ["the browser", "Browser", "my web browser", "an internet browser", "the internet"] { assert!(the_browser(yes), "{yes}"); }
    for no in ["chrome browser", "browser history", "file browser", "the web", ""] { assert!(!the_browser(no), "{no}"); }
}

/// Well-known folders people ask to open, by canonical name.
pub fn home_folder(name: &str) -> Option<&'static str> {
    let n = name.trim().trim_start_matches("~/").trim_end_matches('/').to_lowercase();
    let n = n.trim_start_matches("my ").trim_end_matches(" folder").trim_start_matches("the ");
    Some(match n {
        "downloads" => "Downloads",
        "documents" => "Documents",
        "desktop" => "Desktop",
        "pictures" => "Pictures",
        "music" => "Music",
        "movies" | "videos" => "Movies",
        "home" => "Home",
        _ => return None,
    })
}

/// Where a canonical folder lives for this user on this OS.
pub fn folder_path(folder: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)?;
    Some(match folder {
        "Home" => home,
        "Movies" if !cfg!(target_os = "macos") => home.join("Videos"),
        f => home.join(f),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }
    fn one(q: &str, l: &[&str]) -> Option<String> {
        match rank(q, &names(l)) {
            Pick::One(n) => Some(n),
            _ => None,
        }
    }
    #[test]
    fn ranking() {
        let apps = ["Google Chrome", "Chrome Remote Desktop Host", "Firefox", "Visual Studio Code", "Xcode 15.2", "Microsoft Word", "Safari"];
        assert_eq!(one("chrome", &apps).as_deref(), Some("Google Chrome"));
        assert_eq!(one("Google Chrome", &apps).as_deref(), Some("Google Chrome"));
        assert_eq!(one("vs code", &apps).as_deref(), Some("Visual Studio Code"));
        assert_eq!(one("studio code", &apps).as_deref(), Some("Visual Studio Code"));
        assert_eq!(one("visual studio", &apps).as_deref(), Some("Visual Studio Code"));
        assert_eq!(one("xcode", &apps).as_deref(), Some("Xcode 15.2"));
        assert_eq!(one("word", &apps).as_deref(), Some("Microsoft Word"));
        assert_eq!(one("safari", &apps).as_deref(), Some("Safari"));
        assert_eq!(rank("chro", &names(&apps)), Pick::None);
        assert_eq!(rank("", &names(&apps)), Pick::None);
    }
    #[test]
    fn a_whole_name_or_a_known_short_one() {
        let apps = names(&["Google Chrome", "Calendar", "System Settings", "Microsoft Word", "Visual Studio Code", "Xcode 15.2", "Notes Pro"]);
        for (said, app) in [("chrome", "Google Chrome"), ("the chrome browser", "Google Chrome"), ("calendar app", "Calendar"), ("Settings", "System Settings"),
            ("word", "Microsoft Word"), ("vs code", "Visual Studio Code"), ("xcode", "Xcode 15.2")] {
            assert_eq!(exactly(said, &apps), Pick::One(app.into()), "{said}");
        }
        for said in ["google calendar", "google", "studio code", "notes", "code word", "the", ""] { assert_eq!(exactly(said, &apps), Pick::None, "{said}"); }
        assert_eq!(rank("google calendar", &apps), Pick::None);
    }
    #[test]
    fn ties_are_not_guessed() {
        let apps = ["Notes Pro", "Notes Lite", "Calendar"];
        let Pick::Ties(c) = rank("notes", &names(&apps)) else { panic!() };
        assert_eq!(c, ["Notes Pro", "Notes Lite"]);
        let msg = pick_error("notes", Pick::Ties(c), &[]);
        assert!(msg.contains("Notes Lite") && msg.contains("Notes Pro"));
        assert!(pick_error("nope", Pick::None, &[]).contains("use goto"));
        let many: Vec<String> = (0..9).map(|i| format!("App {i}")).collect();
        let Pick::Ties(c) = rank("app", &many) else { panic!() };
        assert_eq!(pick_error("app", Pick::Ties(c), &[]).matches("App ").count(), 6);
    }
    #[test]
    fn a_miss_says_what_there_is() {
        let have = names(&["Steam", "steam", "Notepad++", "Uninstall Steam", "Blockhead Launcher", "Openfall"]);
        let msg = pick_error("Blockhead", Pick::None, &have);
        assert!(msg.contains("Blockhead Launcher, Notepad++, Steam.") && !msg.contains("Uninstall") && !msg.contains("Openfall"), "{msg}");
        let many: Vec<String> = (0..300).map(|i| format!("Tool {i:03}")).collect();
        assert_eq!(pick_error("nope", Pick::None, &many).matches("Tool ").count(), 100);
    }
    #[test]
    fn a_title_of_the_program_itself() {
        for (title, name) in [("Minecraft 1.21.4 - Singleplayer", "minecraft"), ("Minecraft* 26.3", "Minecraft"), ("Minecraft", "the minecraft game"),
            ("Terraria: Dig Peon, Dig!", "terraria"), ("My Snake (paused)", "my snake"), ("Factorio 2.0.1", "Factorio")] { assert!(titled(title, name), "{title}"); }
        for (title, name) in [("Minecraft Launcher", "minecraft"), ("minecraft.txt", "minecraft"), ("How to play Minecraft", "minecraft"), ("Minecrafting", "minecraft"),
            ("", "minecraft"), ("Notes", ""), ("Snakes", "snake")] { assert!(!titled(title, name), "{title}"); }
    }
    #[test]
    fn exact_beats_prefix() {
        assert_eq!(one("Notes", &["Notes", "Notes Pro"]).as_deref(), Some("Notes"));
    }
    #[test]
    fn browsers_and_folders() {
        for b in ["Safari", "Google Chrome", "Microsoft Edge", "Brave Browser", "Arc", "Zen Browser", "Firefox"] {
            assert!(is_browser(b), "{b}");
        }
        for n in ["Notes", "Search", "Chrome Remote Desktop", "Terminal"] {
            assert!(!is_browser(n), "{n}");
        }
        assert_eq!(home_folder("downloads"), Some("Downloads"));
        assert_eq!(home_folder("~/Documents"), Some("Documents"));
        assert_eq!(home_folder("my pictures folder"), Some("Pictures"));
        assert_eq!(home_folder("Home"), Some("Home"));
        assert_eq!(home_folder("Safari"), None);
        assert_eq!(home_folder("../etc"), None);
    }
}
