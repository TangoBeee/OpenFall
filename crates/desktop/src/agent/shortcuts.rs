//! Requests with one meaning, done without a model. `local` reads what the words ask for, and
//! `sure` then finds what they name on the screen: exactly one control, by its whole name.
//! Whatever has to be judged ("the second result", "a reply saying thanks") is left to the
//! model. That costs a second; a wrong click costs more.
use super::commands;
use crate::{
    engine::{lines::{Line, Target}, session::{Gate, Result, Session, Step}},
    platform::{is_browser, keys},
};

/// The same without small words that change nothing: "refresh this page", "close the current tab".
fn light(said: &str) -> String {
    said.split_whitespace().filter(|w| !matches!(*w, "the" | "this" | "that" | "my" | "current" | "it" | "here" | "just" | "a" | "an")).collect::<Vec<_>>().join(" ")
}

/// Phrases that stand for keys. True: meant that way only in a browser (the keys for "reload"
/// write a reply in some mail apps). False: only outside one, where a page has its own button.
fn fixed(said: &str) -> Option<(String, Option<bool>)> {
    let mac = cfg!(target_os = "macos");
    let key = |on_mac: &str, elsewhere: &str| if mac { format!("key cmd+{on_mac}") } else { format!("key {elsewhere}") };
    let same = |k: &str| key(k, &format!("ctrl+{k}"));
    if let Some(way) = scrolled(said) {
        return Some((match way { Way::Top => key("up", "ctrl+home"), Way::Bottom => key("down", "ctrl+end"), Way::Down(n) => format!("scroll down {n}"), Way::Up(n) => format!("scroll up {n}") }, None));
    }
    // "Go to the next tab", "switch back to the previous tab".
    let light = light(said);
    let to = ["go back to ", "go to ", "switch back to ", "switch to ", "move to ", "jump to "].iter().find_map(|w| light.strip_prefix(w)).filter(|r| matches!(*r, "next tab" | "previous tab"));
    Some(match to.unwrap_or(&light) {
        "new tab" | "open new tab" | "open another tab" | "another tab" => (same("t"), Some(true)),
        "new window" | "open new window" | "open another window" => (same("n"), Some(true)),
        "close tab" => (same("w"), Some(true)),
        "next tab" => (key("alt+right", "ctrl+pagedown"), Some(true)),
        "previous tab" => (key("alt+left", "ctrl+pageup"), Some(true)),
        "reopen tab" | "reopen closed tab" | "reopen last tab" | "reopen last closed tab" | "restore tab" | "restore closed tab" | "restore last tab" | "restore last closed tab" | "open last closed tab" | "reopen tab i closed" | "open tab i closed" | "bring back tab i closed" | "bring back last tab"
            | "bring back closed tab" => (same("shift+t"), Some(true)),
        "back" | "go back" | "go back one page" | "go one page back" | "one page back" | "go back to previous page" | "go back to last page" | "take me back" => (key("[", "alt+left"), Some(true)),
        // "Forward this" is about a mail.
        "forward" | "go forward" | "go forward one page" | "go one page forward" if !said.split_whitespace().any(|w| matches!(w, "this" | "that" | "it")) => (if mac { "key \"cmd+]\"".into() } else { "key alt+right".into() }, Some(true)),
        "reload" | "refresh" | "reload page" | "refresh page" | "reload site" | "refresh site" | "reload website" | "refresh website" | "reload tab" | "refresh tab" => (same("r"), Some(true)),
        "save" | "save file" | "save document" | "save changes" | "save work" => (same("s"), Some(false)),
        "select all" | "select everything" | "select all of" | "select all text" | "select whole text" => (same("a"), None),
        "copy" | "copy selection" | "copy selected text" | "copy to clipboard" => (same("c"), None),
        "cut" | "cut selection" | "cut selected text" => (same("x"), None),
        "paste" | "paste from clipboard" | "paste clipboard" => (same("v"), None),
        "undo" | "undo last change" | "undo last step" | "undo last edit" | "undo last action" | "undo last thing" => (same("z"), None),
        // "Redo it" may ask for the whole task once more.
        "redo" if said.trim() == "redo" => (same("shift+z"), None),
        _ => return None,
    })
}

/// Which way, and how many pages. 0 is half a one.
#[derive(Debug, PartialEq)]
enum Way { Up(u8), Down(u8), Top, Bottom }
fn number(word: &str) -> Option<u8> {
    const WORDS: [&str; 11] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    word.parse().ok().or_else(|| WORDS.iter().position(|w| *w == word).map(|n| n as u8))
}
/// "Scroll down a little bit", "go to the top of the page". Not "scroll down to the comments".
fn scrolled(said: &str) -> Option<Way> {
    let words: Vec<&str> = said.split_whitespace().collect();
    let has = |all: &[&str]| words.iter().any(|w| all.contains(w));
    let rest = match words.as_slice() { ["scroll" | "page", rest @ ..] => rest, _ => &[] };
    // To one end of it.
    let (top, bottom) = (has(&["top"]), has(&["bottom"]));
    const TO: &[&str] = &["scroll", "go", "jump", "move", "take", "me", "back", "up", "down", "all", "the", "way", "to", "very", "of", "this", "page", "website", "site", "window", "document", "right"];
    let page = has(&["page", "document", "website", "site"]) || words.first() == Some(&"scroll");
    let (start, end) = (page && has(&["start", "beginning"]), page && has(&["end"]));
    if words.len() > 1 && has(&["to"]) && (top || start) != (bottom || end) && !(top || start) == (bottom || end) && words.iter().all(|w| TO.contains(w) || matches!(*w, "top" | "bottom" | "start" | "beginning" | "end")) {
        return Some(if top || start { Way::Top } else { Way::Bottom });
    }
    if words.is_empty() || rest.is_empty() && words != ["scroll"] { return None; }
    let (up, down) = (has(&["up"]), has(&["down"]));
    if up && down || words[0] == "page" && !up && !down { return None; }
    if (up || down) && rest.windows(2).any(|w| w == ["the", "way"] || w == ["all", "way"]) && rest.iter().all(|w| matches!(*w, "all" | "the" | "way" | "up" | "down")) { return Some(if up { Way::Top } else { Way::Bottom }); }
    let (mut pages, mut told) = (1, false);
    for (i, w) in rest.iter().enumerate() {
        let next = rest.get(i + 1).copied().unwrap_or_default();
        let n = match *w {
            "up" | "down" | "the" | "this" | "page" | "pages" | "screen" | "screens" | "times" | "time" | "it" | "a" | "just" | "tiny" | "of" | "website" | "site" | "here" | "please" | "some" | "by" => continue,
            "half" => 0,
            "bit" | "little" | "slightly" => 0,
            "once" | "again" => 1,
            // "A little more" is a little.
            "more" | "further" => if told { continue } else { 2 },
            "twice" => 2,
            "lot" | "much" => 4,
            w => match number(w) { Some(n) if n > 0 && (next.is_empty() || matches!(next, "times" | "time" | "page" | "pages" | "screens" | "screen" | "more")) => n.min(10), _ => return None },
        };
        if told && n != pages && *w != "bit" { return None; }
        (pages, told) = (n, true);
    }
    Some(if up { Way::Up(pages) } else { Way::Down(pages) })
}

/// Commands of the menus that people call something else, with the names they have there. The first
/// that the app has is taken.
fn goes_by(light: &str) -> &'static [&'static str] {
    const BY: &[(&[&str], &[&str])] = &[
        (&["minimize", "minimise", "minimize window", "minimise window", "minimize app", "minimise app", "hide window"], &["Minimize", "Minimise"]),
        (&["hide app"], &["Hide {app}"]),
        (&["full screen", "fullscreen", "go full screen", "go fullscreen", "enter full screen", "enter fullscreen", "make full screen", "make fullscreen", "make window full screen", "make window fullscreen", "full screen mode", "switch to full screen"], &["Enter Full Screen", "Full Screen"]),
        (&["exit full screen", "exit fullscreen", "leave full screen", "leave fullscreen", "end full screen", "get out of full screen", "close full screen"], &["Exit Full Screen", "Leave Full Screen"]),
        (&["maximize", "maximise", "maximize window", "maximise window", "make window as big as possible"], &["Fill", "Zoom"]),
        (&["close window"], &["Close Window", "Close"]),
        (&["zoom in", "zoom in bit", "zoom in little", "zoom in little bit", "zoom in more", "zoom in page", "zoom in on page"], &["Zoom In", "Make Text Bigger", "Bigger"]),
        (&["zoom out", "zoom out bit", "zoom out little", "zoom out little bit", "zoom out more", "zoom out page"], &["Zoom Out", "Make Text Smaller", "Smaller"]),
        (&["reset zoom", "zoom back to normal", "actual size", "normal size", "normal zoom", "zoom to 100", "zoom to 100%", "zoom to 100 percent"], &["Actual Size", "Reset Zoom", "Default Font Size"]),
        (&["private window", "new private window", "open private window", "open new private window", "incognito window", "new incognito window", "open incognito window", "open new incognito window", "private tab", "open private tab", "incognito tab", "open incognito tab", "new incognito tab"], &["New Private Window", "New Incognito Window", "New InPrivate Window"]),
        (&["print", "print page", "print document", "print file"], &["Print"]),
        (&["new window", "open new window"], &["New Window"]),
    ];
    BY.iter().find(|(said, _)| said.contains(&light)).map_or(&[], |(_, names)| names)
}

/// The buttons of a player that people ask for in words of their own, with what those are called.
fn plays(light: &str) -> &'static [&'static str] {
    const BY: &[(&[&str], &[&str])] = &[
        (&["pause", "pause video", "pause music", "pause song", "pause track", "pause movie", "pause playback", "pause podcast", "stop video", "stop music", "stop song", "stop playing", "stop playback"], &["pause"]),
        (&["play", "play video", "play movie", "play again", "resume", "resume video", "resume music", "resume song", "resume playback", "resume playing", "continue playing", "keep playing", "unpause", "unpause video"], &["play", "resume"]),
        (&["next song", "next track", "next video", "next episode", "play next song", "play next track", "play next video", "play next one", "play next episode", "skip song", "skip track", "skip video", "skip to next song", "skip to next track", "skip to next video", "go to next song", "go to next track", "go to next video"],
            &["next", "next song", "next track", "next video", "next episode", "skip"]),
        (&["previous song", "previous track", "previous video", "play previous song", "play previous track", "play previous video", "go back to previous song", "go to previous song", "go to previous track", "go to previous video"], &["previous", "previous song", "previous track", "previous video"]),
        (&["mute video", "mute song", "mute music", "mute player"], &["mute"]),
        (&["unmute", "unmute video", "unmute song", "unmute music", "unmute player"], &["unmute"]),
    ];
    BY.iter().find(|(said, _)| said.contains(&light)).map_or(&[], |(_, names)| names)
}

/// "Quit Notes", "close the Slack app": which app is to end, by the name that was said. An empty one is the
/// app in front.
fn ends(said: &str) -> Option<&str> {
    let rest = ["quit ", "close ", "exit "].iter().find_map(|w| said.strip_prefix(w))?.trim();
    let bare = ["the ", "my "].iter().find_map(|w| rest.strip_prefix(w)).unwrap_or(rest).trim();
    if matches!(bare, "this app" | "this application" | "this program" | "app" | "application" | "program") { return Some(""); }
    let name = [" app", " application", " program"].iter().find_map(|w| bare.strip_suffix(w)).unwrap_or(bare).trim();
    ((1..=5).contains(&name.split_whitespace().count()) && !name.contains(['"', '“', ',', '?', '/']) && !name.starts_with("all ")).then_some(name)
}

/// What is to happen to the sound of this computer: so loud, louder or less by so much, off, on.
#[derive(Debug, PartialEq)]
enum Sound { To(u8), By(i16), Off, On }
fn sound(light: &str) -> Option<Sound> {
    const WHAT: &[&str] = &["volume", "sound", "audio", "speaker", "speakers"];
    let mut words: Vec<&str> = light.split_whitespace().map(|w| w.trim_end_matches('%')).collect();
    // "Mute the sound on my Mac" says where, "volume on 50" how loud.
    for i in (1..words.len().saturating_sub(1)).rev() {
        if words[i] != "on" || words[i - 1] == "turn" { continue; }
        if matches!(words[i + 1], "mac" | "computer" | "system" | "speaker" | "speakers" | "everything") { words.remove(i); }
        else if words[i + 1].parse::<u16>().is_ok() || matches!(words[i + 1], "max" | "maximum" | "full" | "half" | "zero" | "minimum" | "mute") { words[i] = "to"; }
    }
    // Two numbers are a time as well, and "turn off mute" is the contrary of both.
    if words.iter().filter(|w| w.parse::<u16>().is_ok()).count() > 1 || words.contains(&"off") && (words.contains(&"mute") || words.contains(&"unmute")) { return None; }
    let has = |all: &[&str]| words.iter().any(|w| all.contains(w));
    let about = has(WHAT);
    // Nothing else is spoken of: "turn the volume of the music down" is not for all of it.
    let small = |w: &&str| WHAT.contains(w) || w.parse::<u16>().is_ok() || matches!(*w, "turn" | "make" | "set" | "put" | "up" | "down" | "to" | "at" | "by" | "bit" | "little" | "slightly" | "lot" | "much" | "more" | "way" | "all" | "percent" | "louder" | "quieter" | "increase" | "raise" | "decrease"
        | "reduce" | "lower" | "higher" | "full" | "max" | "maximum" | "half" | "minimum" | "zero" | "mute" | "unmute" | "silence" | "off" | "on" | "back" | "mac" | "computer" | "system" | "everything" | "of" | "less");
    if words.is_empty() || words.len() > 9 || !words.iter().all(|w| small(w)) { return None; }
    let whole = about || has(&["mac", "computer", "system", "everything"]);
    if has(&["unmute"]) || about && has(&["on"]) { return whole.then_some(Sound::On); }
    if has(&["mute", "silence"]) || about && has(&["off"]) { return whole.then_some(Sound::Off); }
    let much = if has(&["bit", "little", "slightly"]) { 6 } else if has(&["lot", "much"]) { 25 } else { 12 };
    let number = words.iter().find_map(|w| w.parse::<u16>().ok()).filter(|n| *n <= 100);
    let louder = has(&["louder", "increase", "raise", "higher", "up"]) || about && has(&["more"]) && !has(&["down", "lower", "less"]);
    let quieter = has(&["quieter", "decrease", "reduce", "lower", "down", "less"]);
    // "Turn it up" is said of the sound, "turn it down to 20" may be the heating.
    if !about && !has(&["louder", "quieter"]) && !matches!(light, "turn up" | "turn down" | "turn up bit" | "turn down bit" | "turn up little" | "turn down little" | "turn up little bit" | "turn down little bit" | "turn up more" | "turn down more") { return None; }
    if about && has(&["full", "max", "maximum"]) || louder && words.windows(2).any(|w| w == ["all", "way"]) { return Some(Sound::To(100)); }
    if about && has(&["minimum", "zero"]) || quieter && words.windows(2).any(|w| w == ["all", "way"]) { return Some(Sound::To(0)); }
    if about && has(&["half"]) { return Some(Sound::To(50)); }
    match (number, louder, quieter) {
        (Some(n), true, false) if has(&["by"]) => Some(Sound::By(n as i16)),
        (Some(n), false, true) if has(&["by"]) => Some(Sound::By(-(n as i16))),
        // "Lower the volume at 10" may be a time.
        (Some(_), up, down) if (up || down) && has(&["at"]) => None,
        // "Turn the volume up 10" is by so much, "up 80" is how loud.
        (Some(n), up, down) if up != down && !has(&["to"]) && n <= 30 => Some(Sound::By(if up { n as i16 } else { -(n as i16) })),
        (Some(n), ..) if about && !(louder && quieter) => Some(Sound::To(n as u8)),
        (None, true, false) => Some(Sound::By(much)),
        (None, false, true) => Some(Sound::By(-much)),
        _ => None,
    }
}
/// The line for that. How loud it is now has to be asked first, where that counts.
fn volume(session: &mut Session, gate: &dyn Gate, sound: Sound) -> Result<Line> {
    let script = match sound {
        Sound::Off => "set volume with output muted".into(),
        Sound::On => "set volume without output muted".into(),
        Sound::To(n) => format!("set volume output volume {n}"),
        Sound::By(by) => {
            let v = session.run(&Step::Run { line: "osascript -e 'get volume settings'".into() }, gate)?;
            let told = v["output"].as_str().unwrap_or_default();
            // A screen or an amplifier that has a knob of its own says "missing value".
            let now = told.split("output volume:").nth(1).and_then(|v| v.split(',').next()).and_then(|v| v.trim().parse::<i16>().ok()).ok_or("The volume of this output is not set by the computer.")?;
            // To set it ends muting. That goes with "louder", and not with "quieter".
            let muted = if by < 0 && told.contains("output muted:true") { " with output muted" } else { "" };
            format!("set volume output volume {}{muted}", (now + by).clamp(0, 100))
        }
    };
    Ok(commands(&[format!("run {}", serde_json::to_string(&format!("osascript -e '{script}'")).unwrap())])?.remove(0))
}

/// The request without its politeness.
fn plain(request: &str) -> &str {
    let r = request.trim().trim_end_matches(['.', '!']).trim();
    if r.to_ascii_lowercase().starts_with("please ") { r[7..].trim_start() } else { r }
}

/// Text in quotes, and what is said after it.
fn quoted(s: &str) -> Option<(&str, &str)> {
    let close = match s.chars().next()? { c @ ('"' | '\'') => c, '“' => '”', _ => return None };
    let text = &s[s.chars().next()?.len_utf8()..];
    let end = text.find(close)?;
    Some((&text[..end], text[end + close.len_utf8()..].trim()))
}

/// A name, with or without quotes around it.
fn name(s: &str) -> &str {
    quoted(s.trim()).filter(|(_, more)| more.is_empty()).map_or(s.trim(), |(name, _)| name)
}

/// The text itself, when the person gave it instead of describing it: in quotes, or a few plain
/// words. "A reply saying thanks" and "my address" have to be worked out first.
fn literal(s: &str) -> Option<&str> {
    const DESCRIBES: [&str; 60] = ["a", "an", "the", "my", "your", "our", "his", "her", "their", "its", "it", "this", "that", "these", "those", "some", "any", "something",
        "anything", "me", "him", "them", "us", "in", "into", "on", "to", "at", "for", "of", "from", "with", "about", "as", "saying", "asking", "telling", "called", "named",
        "reply", "answer", "response", "message", "letter", "email", "note", "text", "summary", "list", "name", "address", "date", "time", "number", "password", "code",
        "details", "title", "subject", "comment"];
    if let Some((text, more)) = quoted(s) { return (!text.is_empty() && more.is_empty()).then_some(text); }
    let l = s.to_lowercase();
    let words: Vec<&str> = l.split_whitespace().collect();
    ((1..=3).contains(&words.len()) && !s.contains(['"', '“', '”', '\'', '’']) && !words.iter().any(|w| DESCRIBES.contains(w))).then_some(s)
}

/// The lines for a request that needs no model, as far as its words tell; see `sure`. Opening
/// apps and websites is in `early`.
pub fn local(request: &str) -> Option<Vec<String>> {
    if super::guard::show_only(request) || super::guard::wants_preview(request) { return None; }
    let r = plain(request);
    let l = r.to_lowercase();
    if let Some((verb,args)) = r.split_once(' ') {
        let op = match verb.to_ascii_lowercase().as_str() {
            "move" | "rename" | "copy" => Some(verb.to_ascii_lowercase()),
            "mkdir" => Some("folder".into()),
            _ => None,
        };
        if let Some(op) = op {
            let path = |s: &str| s.starts_with("~/") && !s.contains(char::is_whitespace);
            let value = if op == "folder" && path(args) { Some(serde_json::json!(args)) }
                else if op != "folder" { args.split_once(" to ").filter(|(a,b)| path(a) && path(b)).map(|(a,b)| serde_json::json!([a,b])) }
                else { None };
            if let Some(value) = value { return Some(vec![format!("run files {}", serde_json::json!({(op): value}))]); }
        }
    }
    if matches!(l.as_str(), "number" | "numbers" | "show numbers") { return Some(vec!["numbers".into()]); }
    if let Ok(n) = l.strip_prefix("click ").unwrap_or(&l).parse::<usize>() {
        return Some(vec![format!("select_number {n}")]);
    }
    if let Some((line, _)) = fixed(&l) { return Some(vec![line]); }
    // More than one thing to do goes to the model. Text in quotes may say anything.
    let more = [" and ", " then ", ", ", "; ", " after ", " before ", " if "];
    let one = l.replace(" and expect ", " expect ");
    if !l.contains(['"', '“']) && more.iter().any(|m| one.contains(m)) { return None; }

    let after = |starts: &[&str]| starts.iter().find(|p| l.starts_with(*p)).and_then(|p| r.get(p.len()..)).map(str::trim);
    let json = |s: &str| serde_json::to_string(s).unwrap();
    if let Some(rest) = after(&["type "]) {
        // That word is for us, and not a part of the text.
        let rest = rest.strip_suffix(" please").unwrap_or(rest);
        // type "x" into Search
        let (text, field) = match quoted(rest) {
            Some((text, "")) => (text, None),
            Some((text, more)) => (text, Some(more.strip_prefix("into ").or_else(|| more.strip_prefix("in "))?)),
            None => match rest.split_once(" into ").or_else(|| rest.split_once(" in ")) {
                Some((text, field)) => (literal(text)?, Some(field)),
                None => (literal(rest)?, None),
            },
        };
        return Some(vec![match field { Some(f) => format!("fill {} {}", json(name(f)), json(text)), None => format!("type {}", json(text)) }]);
    }
    if let Some(rest) = after(&["fill in ", "fill "]) {
        let (field, text) = rest.split_once(" with ")?;
        return Some(vec![format!("fill {} {}", json(name(field)), json(literal(text)?))]);
    }
    // "search for X" usually means the app's or site's own search, so it goes to the model.
    // Only an explicit find-in-page is certain.
    let page = after(&["find in page ", "find in this page ", "find in the page ", "find on this page ", "find on the page ", "search this page for ", "search the page for ", "search on this page for ", "search in this page for "])
        .or_else(|| { let rest = after(&["find "])?; [" on this page", " in this page", " on the page", " in the page"].iter().find(|w| l.ends_with(*w)).and_then(|w| rest.get(..rest.len().checked_sub(w.len())?)).map(|r| r.strip_prefix("the word ").unwrap_or(r)) });
    if let Some(rest) = page {
        return Some(vec![if cfg!(target_os = "macos") { "key cmd+f" } else { "key ctrl+f" }.into(), format!("type {}", json(literal(rest)?))]);
    }
    for (verb, starts) in [
        ("right_click", ["right click ", "right-click "]),
        ("double_click", ["double click ", "double-click "]),
    ] {
        if let Some(rest) = after(&starts) {
            let rest = if rest.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("on ")) { rest[3..].trim() } else { rest };
            let label = name(rest);
            if label.is_empty() || label.split_whitespace().count() > 6 || label.contains(['"', '“', '”', '\n'])
                || label.chars().all(|c| c.is_ascii_digit()) { return None; }
            return Some(vec![format!("{verb} {}", json(label))]);
        }
    }
    let presses = after(&["press ", "hit ", "key ", "push "]);
    if let Some((key, times)) = presses.and_then(|k| pressed(&k.to_lowercase())) { return Some(vec![format!("key {key}"); times.into()]); }
    let rest = presses.filter(|k| !k.contains('+')).or_else(|| after(&["click on ", "click ", "tap on ", "tap "]))?;
    let (label, expect) = rest.split_once(" and expect ").map_or((rest, None), |(label, e)| (label, Some(e)));
    if label.split_whitespace().count() > 6 { return None; }
    Some(vec![format!("click {}{}", json(name(label)), expect.map(|e| format!(" expect {}", json(name(e)))).unwrap_or_default())])
}

/// "Enter", "the escape key", "tab twice": which key, and how often.
fn pressed(said: &str) -> Option<(String, u8)> {
    let (said, times) = match said.rsplit_once(' ') {
        Some((s, "twice")) => (s, 2),
        Some((s, "once" | "again")) => (s, 1),
        Some((s, "times")) => { let (s, n) = s.rsplit_once(' ')?; (s, number(n).filter(|n| (1..=10).contains(n))?) }
        _ => (said, 1),
    };
    let bare = said.strip_prefix("the ").unwrap_or(said);
    // "The X button" is something to click.
    let key = bare.strip_suffix(" key").or_else(|| bare.strip_suffix(" button").filter(|k| k.chars().count() > 1)).unwrap_or(said);
    keys::parse(key).is_ok().then(|| (key.to_string(), times))
}

/// The steps for a request code can do by itself, with every control it names found on the
/// screen as it is now. The error says what was in doubt. Nothing has been sent then, so the
/// model can take over.
pub fn sure(session: &mut Session, gate: &dyn Gate, request: &str) -> Result<Vec<Line>> {
    if super::guard::show_only(request) || super::guard::wants_preview(request) {
        return Err(String::new());
    }
    let (mut doubt, mut read) = (None, false);
    // "Hey, click save now": first as it was said, for a button may be called "Save now".
    for said in super::opening::less_and_less(request) {
        match exactly(session, gate, said, &mut read) {
            Err(e) if super::over(&e) => return Err(e),
            Err(e) => { gate.check()?; doubt.get_or_insert(e); }
            done => return done,
        }
    }
    Err(doubt.unwrap_or_default())
}
/// The app that is open and goes by this name, or the one in front. None when it may be something else
/// that is meant: "close messages" can be a part of the page in front.
fn is_to_end(session: &mut Session, name: &str, look: &mut dyn FnMut(&mut Session) -> Result<()>) -> Result<Option<String>> {
    if name.is_empty() {
        look(session)?;
        return Ok(session.open_app(&session.app_name()));
    }
    let browser = crate::platform::the_browser(name);
    let app = if browser && is_browser(&session.app_name()) { session.open_app(&session.app_name()) } else { session.open_exactly(name) };
    let Some(app) = app else { return Ok(None) };
    // "Close Slack" with the page of Slack in front, while its app is open somewhere behind.
    if session.app_name() != app && is_browser(&session.app_name()) {
        look(session)?;
        if session.is_at_site(name) { return Ok(None); }
    }
    if super::early::PLAIN.contains(&name) {
        look(session)?;
        if session.app_name() != app && session.names_a_part(name) { return Ok(None); }
    }
    Ok(Some(app))
}

/// The same for just these words. `read`: the window has been read for them.
fn exactly(session: &mut Session, gate: &dyn Gate, request: &str, read: &mut bool) -> Result<Vec<Line>> {
    let said = plain(request).to_lowercase();
    let mut look = |s: &mut Session| if std::mem::replace(read, true) { Ok(()) } else { s.look_first(gate) };
    let press = |id: usize| vec![Line::Act { verb: "click".into(), target: Some(Target::Id(id)), text: None, expect: None, extra: vec![] }];
    // The same keys do something else in a browser than in other apps.
    let elsewhere = fixed(&said).and_then(|(_, only)| only).is_some_and(|browser| browser != is_browser(&session.app_name()));
    let Some(lines) = local(request).filter(|_| !elsewhere) else {
        if let Some(file) = session.file_called(&said) { return commands(&[format!("open {}", serde_json::to_string(&file).unwrap())]); }
        // "Zoom in", "New private window": the app has a command of just that name.
        let menu = |name: String| commands(&[format!("menu {}", serde_json::to_string(&name).unwrap())]);
        if let Some(name) = session.command_called(&said, gate) { return menu(name); }
        let light = light(&said);
        if let Some(name) = ends(&said).filter(|_| !session.demo) { if let Some(app) = is_to_end(session, name, &mut look)? { return commands(&[format!("quit {}", serde_json::to_string(&app).unwrap())]); } }
        let few = said.split_whitespace().count() < 5 && !said.contains(['"', '“', ',', '?']);
        if cfg!(target_os = "macos") { if let Some(sound) = sound(&light) { return volume(session, gate, sound).map(|line| vec![line]); } }
        if let Some((name, state)) = said.strip_prefix("turn on ").map(|n| (n, "on"))
            .or_else(|| said.strip_prefix("turn off ").map(|n| (n, "off"))) {
            let name = name.trim();
            if session.mode == crate::engine::session::Mode::Run && name.split_whitespace().count() <= 6
                && !name.split_whitespace().any(|w| matches!(w, "and" | "or" | "then" | "if" | "unless" | "except" | "all" | "not" | "it")) {
                look(session)?;
                if let Some(id) = session.named_switch(name) {
                    return Ok(vec![Line::Act { verb: "fill".into(), target: Some(Target::Id(id)), text: Some(state.into()), expect: None, extra: vec![] }]);
                }
            }
        }
        if !session.demo && session.user_request.trim().eq_ignore_ascii_case(request.trim()) {
            if let Some(what) = crate::platform::setting::requested(request) {
                return commands(&[format!("run setting {what}")]);
            }
        }
        // "Compose", "skip ad", "sign in": a button or a link of just that name. "Yes" and "OK" answer a question
        // that is open.
        if few && !session.demo {
            look(session)?;
            if let Some(id) = session.only_control(&said) { return Ok(press(id)); }
            // "Pause the video", with the button "Pause (k)" in view.
            let player = plays(&light);
            if !player.is_empty() { if let Some(id) = session.player(player) { return Ok(press(id)); } }
            // "Save it", on a page that has a button for that.
            if elsewhere && light.starts_with("save") { if let Some(id) = session.only_control(&light).or_else(|| session.only_control("save")) { return Ok(press(id)); } }
        }
        // A command that has another name in the menus.
        for name in goes_by(&light) {
            let name = name.replace("{app}", &session.app_name());
            if let Some(name) = session.command_called(&name, gate) { return menu(name); }
        }
        return Err(if elsewhere { format!("“{said}” can mean something else in {}.", session.app_name()) } else { String::new() });
    };
    let mut lines = commands(&lines)?;
    if fixed(&said).is_some() { return Ok(lines); }
    let Some(Line::Act { verb, target, text, .. }) = lines.first_mut() else { return Ok(lines) };
    let combination = text.as_ref().is_some_and(|t| t.contains('+'));
    match verb.as_str() {
        "numbers" | "scroll" => return Ok(lines),
        "select_number" => return if session.numbers_shown() { Ok(lines) } else { Err("Show numbers first.".into()) },
        "key" if combination => return Ok(lines),
        _ => look(session)?,
    };
    match (verb.as_str(), target) {
        // "Press home" may mean the key or the link.
        ("key", _) => if session.only(text.as_deref().unwrap_or_default(), false).is_some() { return Err(format!("“{said}” can mean a key or a button.")) },
        ("type", _) => if !session.writing() { return Err("No text field is selected to type in.".into()) },
        (_, Some(at @ Target::Label(_))) => {
            let Target::Label(label) = &*at else { unreachable!() };
            let field = verb == "fill";
            let id = session.only(label, field).or_else(|| {
                if verb != "click" || request.contains(['"', '“', '\'']) { return None; }
                session.numbered_name(label)
            }).ok_or_else(|| format!("There is not exactly one {} called “{label}” here.", if field { "field" } else { "control" }))?;
            // Typing into a field adds to it; filling it in replaces what the person has there.
            if said.starts_with("type ") && session.holds_text(id) { return Err(format!("“{label}” already has text in it.")); }
            *at = Target::Id(id);
        }
        _ => {}
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_intents() {
        let cmd = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };
        assert_eq!(local("New tab").unwrap(), vec![format!("key {cmd}+t")]);
        assert_eq!(local("scroll down 3").unwrap(), vec!["scroll down 3"]);
        assert_eq!(local("press cmd+shift+t").unwrap(), vec!["key cmd+shift+t"]);
        assert_eq!(local("type \"hello\" into Search").unwrap(), vec!["fill \"Search\" \"hello\""]);
        assert_eq!(local("Fill Note with Friday").unwrap(), vec!["fill \"Note\" \"Friday\""]);
        assert_eq!(local("click Save and expect Saved").unwrap(), vec!["click \"Save\" expect \"Saved\""]);
        assert_eq!(local("Please click the Compose button.").unwrap(), vec!["click \"the Compose button\""]);
        assert!(local("open mail and reply to bob").is_none());
        assert!(local("book a flight to Paris next friday").is_none());
        assert!(local("press nonsense+key").is_none());
        assert_eq!((local("press the Enter key").unwrap(), local("hit tab twice").unwrap()), (vec!["key enter".to_string()], vec!["key tab".to_string(); 2]));
        assert_eq!((local("press the X button").unwrap(), local("type hello world please").unwrap()), (vec!["click \"the X button\"".to_string()], vec!["type \"hello world\"".to_string()]));
    }

    #[test]
    fn how_far_it_scrolls() {
        use Way::*;
        for (said, way) in [("scroll", Down(1)), ("scroll down", Down(1)), ("scroll down a bit", Down(0)), ("scroll a little bit down", Down(0)), ("scroll down just a little more", Down(0)), ("scroll up slightly", Up(0)), ("scroll down half a page", Down(0)), ("scroll down some more", Down(2)), ("scroll down a lot", Down(4)),
            ("scroll down twice", Down(2)), ("scroll down two pages", Down(2)), ("scroll up 3 times", Up(3)), ("scroll down 3", Down(3)), ("scroll it down again", Down(1)), ("page up", Up(1)), ("scroll down one page", Down(1)), ("scroll down 50 pages", Down(10)),
            ("scroll to the top", Top), ("go to the top of the page", Top), ("back to top", Top), ("go back up to the top", Top), ("scroll all the way up", Top), ("scroll all the way down", Bottom), ("scroll to the end", Bottom), ("take me to the bottom of the page", Bottom), ("jump to the start of the document", Top)] {
            assert_eq!(scrolled(said), Some(way), "{said}");
        }
        for said in ["", "go up", "go to the start", "go to the end of the video", "scroll down to the comments", "scroll until you see the price", "scroll back up", "page", "page two", "top", "go to the top story", "scroll left", "scroll up and down", "go to the bottom drawer", "scroll down 0", "scroll the list down"] { assert_eq!(scrolled(said), None, "{said}"); }
    }

    #[test]
    fn how_loud_it_is_to_be() {
        use Sound::*;
        for (said, want) in [("volume up", By(12)), ("turn the volume up", By(12)), ("turn up the volume a bit", By(6)), ("turn it up", By(12)), ("make it louder", By(12)), ("louder", By(12)), ("turn it down a little", By(-6)), ("lower the volume", By(-12)), ("reduce the sound a lot", By(-25)), ("quieter", By(-12)),
            ("increase the volume by 20", By(20)), ("decrease the volume by 5%", By(-5)), ("set the volume to 50", To(50)), ("volume 30%", To(30)), ("turn the volume down to 20 percent", To(20)), ("turn the volume all the way up", To(100)), ("full volume", To(100)), ("set the volume to half", To(50)), ("volume to zero", To(0)),
            ("mute the sound", Off), ("mute my mac", Off), ("turn off the sound", Off), ("unmute the computer", On), ("turn the sound back on", On)] { assert_eq!(sound(&light(said)), Some(want), "{said}"); }
        for said in ["mute", "unmute", "turn it down to 20", "turn up the heat", "turn on dark mode", "turn it off", "turn down the brightness", "volume of the music down", "set the timer to 50", "raise the price by 10", "make it bigger", "up", "volume", "set the volume to 500", "turn the sound of the video up", "lower"] { assert_eq!(sound(&light(said)), None, "{said}"); }
    }

    #[test]
    fn text_is_typed_only_when_it_was_given() {
        for text in ["hello", "Good morning", "\"my name\"", "“it’s 5, ok?”"] { assert!(literal(text).is_some(), "{text}"); }
        for described in ["my name", "a reply saying thanks", "today's date", "one two three four", "\"hello\" and press enter", ""] { assert!(literal(described).is_none(), "{described}"); }
    }
}
