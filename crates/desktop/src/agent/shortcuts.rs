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

fn way_cmd_for(way: Way, os: &str) -> Option<String> {
    let key = |on_mac: &str, elsewhere: &str| match os {
        "macos" => Some(format!("key cmd+{on_mac}")),
        "android" => None,
        _ => Some(format!("key {elsewhere}")),
    };
    match way {
        Way::Top => key("up", "ctrl+home"),
        Way::Bottom => key("down", "ctrl+end"),
        Way::Down(n) => Some(format!("scroll down {n}")),
        Way::Up(n) => Some(format!("scroll up {n}")),
    }
}

fn way_cmd(way: Way) -> Option<String> { way_cmd_for(way, std::env::consts::OS) }

use super::words::{follow, Follow};
use crate::engine::session::repeat::{Change, Kind};

fn adjustment(said: &str) -> Option<Follow<'_>> {
    match said {
        "go on scrolling" | "keep scrolling" | "continue scrolling" => Some(Follow::More),
        "scroll back" => Some(Follow::Back),
        _ => follow(said.strip_prefix("scroll ").unwrap_or(said)),
    }
}

fn amount(c: Change, how: Follow) -> Option<f64> {
    use Follow::*;
    let n = c.delta;
    let delta = match how {
        Same(_) => n, Undo => c.states.map(|(a,b)| a-b)?,
        Next if matches!(c.kind, Kind::Tab | Kind::List) => 1.,
        Next => return None,
        _ => n * how.factor()?,
    };
    (delta.is_finite() && delta != 0.).then_some(delta)
}

fn repeat(s: &mut Session, gate: &dyn Gate, said: &str, how: Follow) -> Result<Vec<Line>> {
    let c = s.last_change().ok_or_else(String::new)?;
    if s.mode != crate::engine::session::Mode::Run || s.doubted || s.show_only() || s.coaching() { return Err(String::new()); }
    if (said.starts_with("scroll ") || said.ends_with(" scrolling")) && c.kind != Kind::Scroll { return Err(String::new()); }
    let d = if said == "go on scrolling" { c.delta.signum() } else { amount(c, how).ok_or_else(String::new)? };
    let whole = d.signum() * d.abs().round().max(1.);
    if c.kind == Kind::Volume && cfg!(target_os = "macos") && !matches!(how, Follow::Same(_)) {
        let now = c.states.ok_or_else(String::new)?.1 as i16;
        let to = (now + whole.clamp(-100.,100.) as i16).clamp(0,100);
        if now == to { return Err(String::new()); }
        let (actual, muted) = volume_now(s, gate)?;
        if actual != now || muted { return Err(String::new()); }
        s.history.volume = Some((now,to));
        return Ok(vec![volume(s, gate, Sound::To(to as u8))?]);
    }
    on_screen(s, gate, c, how, d, whole).ok_or_else(String::new)
}

fn on_screen(s: &mut Session, gate: &dyn Gate, c: Change, how: Follow, d: f64, whole: f64) -> Option<Vec<Line>> {
    use Kind::*;
    let name = if let Follow::Same(x) = how { Some(x) } else { None };
    let line = |verb: &str, id: usize, text| vec![Line::Act { verb: verb.into(), target: Some(Target::Id(id)), text, expect: None, extra: vec![] }];
    match c.kind {
        Scroll if how != Follow::Next => {
            let id = s.scroll_target(c, name)?.map(|id| format!("{id} ")).unwrap_or_default();
            let pages = if d.abs() < 0.75 { 0 } else { whole.abs().min(10.) as u8 };
            let way = if d > 0. { "down" } else { "up" };
            commands(&[format!("scroll {id}{way} {pages}")]).ok()
        }
        Tab | List => Some(line("click", s.place_target(c, c.states?.1 + whole, name)?, None)),
        Slider | Brightness | Seek | Text | Zoom if c.states.is_some() => {
            let (id, now) = s.number_target(c, name)?;
            let (before,after) = c.states?;
            if name.is_none() && now != after || name.is_some() && s.number_target(c,None)?.1 != after { return None; }
            let by = if before.fract() == 0. && after.fract() == 0. { whole } else { d };
            let to = if how == Follow::Undo { before } else if name.is_some() { after } else { now + by };
            if to == now || !to.is_finite() || to.abs() > 1e6 || now.fract() != 0. && now < 1. && to > 1. { return None; }
            Some(line("fill", id, Some(to.to_string())))
        }
        Brightness | Seek | Text | Zoom if name.is_none() => {
            let path = s.same_menu(c, d, gate)?;
            commands(&vec![format!("menu {}", serde_json::to_string(&path).ok()?); whole.abs().min(4.) as usize]).ok()
        }
        _ => None,
    }
}

fn is_media_toggle(light: &str) -> bool {
    matches!(light, "play pause" | "play/pause" | "pause/play" | "pause play" | "play or pause" | "pause or play"
        | "toggle play" | "toggle pause" | "toggle playback" | "toggle media" | "toggle video" | "toggle music")
}

/// Phrases that stand for keys. True: meant that way only in a browser (the keys for "reload"
/// write a reply in some mail apps). False: only outside one, where a page has its own button.
fn fixed_for(said: &str, os: &str) -> Option<(String, Option<bool>)> {
    if let Some(way) = scrolled(said) {
        return way_cmd_for(way, os).map(|c| (c, None));
    }
    let light = light(said);
    if os == "android" {
        return Some(match light.as_str() {
            "back" | "go back" | "take me back" => ("key back".into(), None),
            "select all" | "select everything" | "select all of" | "select all text" | "select whole text" => ("key ctrl+a".into(), None),
            "copy" | "copy selection" | "copy selected text" | "copy to clipboard" => ("key ctrl+c".into(), None),
            "paste" | "paste from clipboard" | "paste clipboard" => ("key ctrl+v".into(), None),
            _ => return None,
        });
    }
    let mac = os == "macos";
    let key = |on_mac: &str, elsewhere: &str| if mac { format!("key cmd+{on_mac}") } else { format!("key {elsewhere}") };
    let same = |k: &str| key(k, &format!("ctrl+{k}"));
    // "Go to the next tab", "switch back to the previous tab".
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
        "redo" if said.trim() == "redo" => (if os == "windows" { "key ctrl+y".into() } else { same("shift+z") }, None),
        _ => return None,
    })
}

fn fixed(said: &str) -> Option<(String, Option<bool>)> { fixed_for(said, std::env::consts::OS) }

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
        (&["full screen", "fullscreen", "go full screen", "go fullscreen", "enter full screen", "enter fullscreen", "make full screen", "make fullscreen", "make window full screen", "make window fullscreen", "full screen mode", "switch to full screen"], &["Enter Full Screen", "Full Screen", "Full Screen Mode", "Toggle Full Screen"]),
        (&["exit full screen", "exit fullscreen", "leave full screen", "leave fullscreen", "end full screen", "get out of full screen", "close full screen"], &["Exit Full Screen", "Leave Full Screen"]),
        (&["maximize", "maximise", "maximize window", "maximise window", "make window as big as possible"], &["Fill", "Zoom"]),
        (&["close window"], &["Close Window", "Close"]),
        (&["zoom in", "zoom in bit", "zoom in little", "zoom in little bit", "zoom in more", "zoom in page", "zoom in on page"], &["Zoom In", "Make Text Bigger", "Bigger", "Increase Font Size"]),
        (&["zoom out", "zoom out bit", "zoom out little", "zoom out little bit", "zoom out more", "zoom out page"], &["Zoom Out", "Make Text Smaller", "Smaller", "Decrease Font Size"]),
        (&["reset zoom", "zoom back to normal", "actual size", "normal size", "normal zoom", "zoom to 100", "zoom to 100%", "zoom to 100 percent"], &["Actual Size", "Reset Zoom", "Default Font Size", "Normal Size"]),
        (&["private window", "new private window", "open private window", "open new private window", "incognito window", "new incognito window", "open incognito window", "open new incognito window", "private tab", "open private tab", "incognito tab", "open incognito tab", "new incognito tab"], &["New Private Window", "New Incognito Window", "New InPrivate Window"]),
        (&["print", "print page", "print document", "print file"], &["Print"]),
        (&["new window", "open new window"], &["New Window"]),
    ];
    BY.iter().find(|(said, _)| said.contains(&light)).map_or(&[], |(_, names)| names)
}

/// Private-window shortcut on Windows and Linux, only when the browser in front is known.
fn private_window_key(app: &str, gecko: bool, os: &str) -> Option<&'static str> {
    if !matches!(os, "windows" | "linux") || !is_browser(app) { return None; }
    let low = app.to_lowercase();
    let has = |names: &[&str]| low.split(|c: char| !c.is_alphanumeric()).any(|w| names.contains(&w));
    if gecko || has(&["firefox", "waterfox", "librewolf", "zen"]) { return Some("key ctrl+shift+p"); }
    if has(&["chrome", "chromium", "edge", "brave", "opera", "vivaldi", "arc"]) { return Some("key ctrl+shift+n"); }
    None
}

/// Standard Windows and Linux key fallbacks when the app has no matching menu command.
/// Never sends keys that conflict with a terminal or act without the app's own prompt.
fn fallback_key_for(light: &str, app: &str, gecko: bool, os: &str) -> Option<&'static str> {
    if !matches!(os, "windows" | "linux") { return None; }
    let terminal = crate::engine::risk::is_terminal(&app.to_lowercase());
    match light {
        "zoom in" | "zoom in bit" | "zoom in little" | "zoom in little bit" | "zoom in more" | "zoom in page" | "zoom in on page" => Some("key ctrl+="),
        "zoom out" | "zoom out bit" | "zoom out little" | "zoom out little bit" | "zoom out more" | "zoom out page" => Some("key ctrl+-"),
        "reset zoom" | "zoom back to normal" | "actual size" | "normal size" | "normal zoom" | "zoom to 100" | "zoom to 100%" | "zoom to 100 percent" => Some("key ctrl+0"),
        "full screen" | "fullscreen" | "go full screen" | "go fullscreen" | "enter full screen" | "enter fullscreen" | "make full screen" | "make fullscreen" | "make window full screen" | "make window fullscreen" | "full screen mode" | "switch to full screen" => Some("key f11"),
        // F11 goes both ways: said where nothing is full, it would do the opposite of leaving.
        "private window" | "new private window" | "open private window" | "open new private window" | "incognito window" | "new incognito window" | "open incognito window" | "open new incognito window" | "private tab" | "open private tab" | "incognito tab" | "open incognito tab" | "new incognito tab" => private_window_key(app, gecko, os),
        "print" | "print page" | "print document" | "print file" if !terminal => Some("key ctrl+p"),
        "find" | "find in page" | "find on page" | "find in document" | "find in file" | "open find" if !terminal => Some("key ctrl+f"),
        "new window" | "open new window" | "open another window" if !terminal => Some("key ctrl+n"),
        "close window" => Some("key alt+f4"),
        _ => None,
    }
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
fn volume_now(session: &mut Session, gate: &dyn Gate) -> Result<(i16,bool)> {
    let v = session.run(&Step::Run { line: "osascript -e 'get volume settings'".into() }, gate)?;
    let told = v["output"].as_str().unwrap_or_default();
    // A screen or an amplifier that has a knob of its own says "missing value".
    let now = told.split("output volume:").nth(1).and_then(|v| v.split(',').next()).and_then(|v| v.trim().parse::<i16>().ok()).ok_or("The volume of this output is not set by the computer.")?;
    if !(0..=100).contains(&now) { return Err("Unknown volume.".into()); }
    Ok((now, told.contains("output muted:true")))
}

fn volume(session: &mut Session, gate: &dyn Gate, sound: Sound) -> Result<Line> {
    let script = match sound {
        Sound::Off => "set volume with output muted".into(),
        Sound::On => "set volume without output muted".into(),
        Sound::To(n) => format!("set volume output volume {n}"),
        Sound::By(by) => {
            let (now, was_muted) = volume_now(session, gate)?;
            if !was_muted { session.history.volume = Some((now, (now + by).clamp(0,100))); }
            // To set it ends muting. That goes with "louder", and not with "quieter".
            let muted = if by < 0 && was_muted { " with output muted" } else { "" };
            format!("set volume output volume {}{muted}", (now + by).clamp(0, 100))
        }
    };
    Ok(commands(&[format!("run {}", serde_json::to_string(&format!("osascript -e '{script}'")).unwrap())])?.remove(0))
}

/// The request without its politeness.
fn plain(request: &str) -> &str {
    let r = request.trim().trim_end_matches(['.', '!']).trim();
    if r.get(..7).is_some_and(|h| h.eq_ignore_ascii_case("please ")) { r[7..].trim_start() } else { r }
}

/// Ordinal word or number ("first", "2nd", "3") as 1-based index.
fn ordinal(word: &str) -> Option<usize> {
    const ORDS: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
    if let Some(i) = ORDS.iter().position(|w| *w == word) { return Some(i + 1); }
    let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let n = digits.parse::<usize>().ok().filter(|n| (1..=100).contains(n))?;
    let suffix = match (n % 100, n % 10) { (11..=13, _) => "th", (_,1) => "st", (_,2) => "nd", (_,3) => "rd", _ => "th" };
    (word == digits || word.strip_prefix(digits) == Some(suffix)).then_some(n)
}

fn strip_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.get(..prefix.len()).is_some_and(|h| h.eq_ignore_ascii_case(prefix)).then(|| &s[prefix.len()..])
}

fn has_clause_sep(s: &str) -> bool {
    let l = s.to_lowercase();
    l.contains([',', ';', '?', '\n']) || l.split_whitespace().any(|w| matches!(w, "and" | "then" | "if" | "unless" | "except" | "but" | "or" | "instead" | "without" | "not"))
}

fn split_ci_once<'a>(s: &'a str, seps: &[&str]) -> Option<(&'a str, &'a str, usize)> {
    let mut found = None;
    for (i, _) in s.char_indices() {
        for (si, sep) in seps.iter().enumerate() {
            if s[i..].get(..sep.len()).is_some_and(|h| h.eq_ignore_ascii_case(sep)) {
                if found.is_some() { return None; }
                found = Some((&s[..i], &s[i + sep.len()..], si));
            }
        }
    }
    found
}

fn unquote_arg(s: &str) -> Option<&str> {
    let s = s.trim();
    if let Some((inner, more)) = quoted(s) {
        return (!inner.is_empty() && more.is_empty()).then_some(inner);
    }
    (!s.is_empty() && !s.contains(['"', '“', '”']) && !has_clause_sep(s)).then_some(s)
}

#[derive(Debug, PartialEq)]
enum TextCmd<'a> {
    Paragraph(Option<usize>),
    Select(&'a str, bool),
    Replace { find: &'a str, with: &'a str, word: bool, count: Occurrences },
    Insert { text: &'a str, anchor: &'a str, before: bool, word: bool },
    Case(LetterCase),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Occurrences { One, First, All }

#[derive(Debug, PartialEq)]
enum LetterCase { Upper, Lower, Title }

fn parse_text_cmd(raw: &str) -> Option<TextCmd<'_>> {
    let first = raw.split_whitespace().next()?;
    if !["make","uppercase","upper","lowercase","lower","title","to","select","highlight","replace","change","delete","insert"].iter().any(|w| first.eq_ignore_ascii_case(w)) { return None; }
    let low = raw.to_lowercase();
    if matches!(low.as_str(), "make this upper case" | "make this uppercase" | "make it upper case" | "make it uppercase"
        | "make the selection upper case" | "make the selection uppercase" | "make selection upper case" | "make selection uppercase"
        | "uppercase this" | "upper case this" | "to upper case" | "to uppercase") {
        return Some(TextCmd::Case(LetterCase::Upper));
    }
    if matches!(low.as_str(), "make this lower case" | "make this lowercase" | "make it lower case" | "make it lowercase"
        | "make the selection lower case" | "make the selection lowercase" | "make selection lower case" | "make selection lowercase"
        | "lowercase this" | "lower case this" | "to lower case" | "to lowercase") {
        return Some(TextCmd::Case(LetterCase::Lower));
    }
    if matches!(low.as_str(), "make this title case" | "make it title case" | "make the selection title case"
        | "make selection title case" | "title case this" | "to title case") {
        return Some(TextCmd::Case(LetterCase::Title));
    }
    if let Some(rest) = strip_ci(raw, "select ").or_else(|| strip_ci(raw, "highlight ")) {
        let rest = rest.trim();
        let bare = strip_ci(rest, "the ").unwrap_or(rest).trim();
        let bare_low = bare.to_lowercase();
        if bare_low == "last paragraph" { return Some(TextCmd::Paragraph(None)); }
        if let Some(ord) = bare_low.strip_suffix(" paragraph").and_then(|o| ordinal(o.trim())) {
            return Some(TextCmd::Paragraph(Some(ord)));
        }
        if let Some(ord) = bare_low.strip_prefix("paragraph ").and_then(|o| ordinal(o.trim())) {
            return Some(TextCmd::Paragraph(Some(ord)));
        }
        if let Some(w) = strip_ci(bare, "word ") { return unquote_arg(w).map(|w| TextCmd::Select(w, true)); }
        for prefix in ["phrase ", "sentence ", "paragraph "] {
            if let Some(phrase) = strip_ci(bare, prefix) {
                return unquote_arg(phrase).map(|p| TextCmd::Select(p, false));
            }
        }
        if quoted(rest).is_some() { return unquote_arg(rest).map(|p| TextCmd::Select(p, false)); }
    }
    let edit = ["replace ", "change ", "delete "].into_iter().find_map(|verb| strip_ci(raw, verb).map(|r| (verb, r)));
    if let Some((verb, rest)) = edit {
        if ["first name", "last name"].iter().any(|name| strip_ci(rest, name).is_some_and(|r| r.starts_with(' '))) {
            return None;
        }
        let (rest, count) = if let Some(r) = strip_ci(rest, "all occurrences of ").or_else(|| strip_ci(rest, "all ")) {
            (r, Occurrences::All)
        } else if let Some(r) = strip_ci(rest, "only the first ").or_else(|| strip_ci(rest, "the first ")).or_else(|| strip_ci(rest, "first ")) {
            (strip_ci(r, "occurrence of ").unwrap_or(r), Occurrences::First)
        } else { (rest, Occurrences::One) };
        let word = strip_ci(rest, "the word ").or_else(|| strip_ci(rest, "word "));
        let phrase = strip_ci(rest, "the phrase ").or_else(|| strip_ci(rest, "phrase "));
        let rest = word.or(phrase).unwrap_or(rest).trim();
        let word = word.is_some();
        if verb == "delete " {
            if !word && phrase.is_none() { return None; }
            return unquote_arg(rest).map(|find| TextCmd::Replace { find, with: "", word, count });
        }
        let seps: &[&str] = if verb == "change " { &[" to "] } else { &[" by ", " with "] };
        let (find, with_raw) = if let Some((f, after)) = quoted(rest) {
            (f, seps.iter().find_map(|sep| strip_ci(after, sep.trim_start()))?)
        } else {
            let (f, w, _) = split_ci_once(rest, seps)?;
            if f.split_whitespace().count() != 1 { return None; }
            (unquote_arg(f)?, w)
        };
        let with = unquote_arg(with_raw)?;
        if quoted(with_raw.trim()).is_none() && with.split_whitespace().count() != 1 { return None; }
        return (!find.is_empty()).then_some(TextCmd::Replace { find, with, word, count });
    }
    if let Some(rest) = strip_ci(raw, "insert ") {
        let rest = rest.trim();
        let (text, anchor_raw, before) = if let Some((t, after)) = quoted(rest) {
            if let Some(a) = strip_ci(after, "before ") { (t, a, true) }
            else if let Some(a) = strip_ci(after, "after ") { (t, a, false) }
            else { return None; }
        } else {
            let (t, a, si) = split_ci_once(rest, &[" before ", " after "])?;
            (unquote_arg(t)?, a, si == 0)
        };
        let (anchor_raw, word) = match strip_ci(anchor_raw.trim(), "the word ").or_else(|| strip_ci(anchor_raw.trim(), "word ")) {
            Some(r) => (r, true),
            None => (anchor_raw, false),
        };
        let anchor = unquote_arg(anchor_raw)?;
        if quoted(rest).is_none() && text.split_whitespace().count() != 1 || quoted(anchor_raw.trim()).is_none() && anchor.split_whitespace().count() != 1 { return None; }
        return (!text.is_empty()).then_some(TextCmd::Insert { text, anchor, before, word });
    }
    None
}

/// Include overlapping matches so an ambiguous phrase cannot look unique.
fn text_matches<'a>(haystack: &'a str, needle: &'a str, word_only: bool) -> impl Iterator<Item=std::ops::Range<usize>> + 'a {
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '\u{300}'..='\u{36f}' | '\u{200c}'..='\u{200d}' | '\u{900}'..='\u{903}' | '\u{93a}'..='\u{94f}' | '\u{fe00}'..='\u{fe0f}');
    let left = word_only || needle.chars().next().is_some_and(is_word);
    let right = word_only || needle.chars().next_back().is_some_and(is_word);
    let mut offset = 0;
    std::iter::from_fn(move || {
        let start = offset + haystack.get(offset..)?.find(needle)?;
        let end = start + needle.len();
        offset = start + haystack[start..].chars().next()?.len_utf8();
        Some(start..end)
    }).filter(move |r| !needle.is_empty()
        && (!left || !haystack[..r.start].chars().next_back().is_some_and(is_word))
        && (!right || !haystack[r.end..].chars().next().is_some_and(is_word)))
}

fn selected_match(text: &str, needle: &str, word: bool, selection: &std::ops::Range<usize>) -> Option<std::ops::Range<usize>> {
    let mut hits = text_matches(text, needle, word);
    let first = hits.next()?;
    if &first == selection { return Some(first); }
    match hits.next() {
        None => Some(first),
        Some(second) => std::iter::once(second).chain(hits).find(|r| r == selection),
    }
}

/// Byte ranges of non-empty paragraphs: blank-line separated when blank lines exist, else one per non-empty line.
fn paragraphs(text: &str) -> Option<Vec<std::ops::Range<usize>>> {
    let mut lines = vec![];
    let mut at = 0usize;
    for raw_line in text.split('\n') {
        let end = at + raw_line.len();
        let trimmed_end = if raw_line.ends_with('\r') { end - 1 } else { end };
        let blank = text[at..trimmed_end].trim().is_empty();
        lines.push((at, trimmed_end, blank));
        at = end + 1;
    }
    let first_nb = lines.iter().position(|l| !l.2)?;
    let last_nb = lines.iter().rposition(|l| !l.2)?;
    let has_blank_sep = lines[first_nb..=last_nb].iter().any(|l| l.2);
    let mut paras = vec![];
    if has_blank_sep {
        let mut cur: Option<(usize, usize)> = None;
        for &(s, e, blank) in &lines[first_nb..=last_nb] {
            if blank {
                if let Some((ps, pe)) = cur.take() { paras.push(ps..pe); }
            } else {
                cur = Some(match cur { Some((ps, _)) => (ps, e), None => (s, e) });
            }
        }
        if let Some((ps, pe)) = cur { paras.push(ps..pe); }
    } else {
        for &(s, e, blank) in &lines[first_nb..=last_nb] {
            if !blank { paras.push(s..e); }
        }
    }
    Some(paras)
}

fn paragraph_range(text: &str, ord: Option<usize>) -> Option<std::ops::Range<usize>> {
    let paras = paragraphs(text)?;
    match ord {
        Some(n) => n.checked_sub(1).and_then(|i| paras.get(i).cloned()),
        None => paras.last().cloned(),
    }
}

enum EditFollow<'a> { Undo, Correct(&'a str), Next, Title }

fn edit_follow(request: &str) -> Option<EditFollow<'_>> {
    let r = plain(request);
    if text_undo(r) { return Some(EditFollow::Undo); }
    if r.eq_ignore_ascii_case("do the same in the next paragraph") { return Some(EditFollow::Next); }
    if r.eq_ignore_ascii_case("also in the title") { return Some(EditFollow::Title); }
    let word = strip_ci(r, "no, ").or_else(|| strip_ci(r, "i meant "))?.trim();
    (!word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '\''))).then_some(EditFollow::Correct(word))
}

pub(crate) fn follows_edit(request: &str) -> bool { edit_follow(request).is_some() }

fn follow_range(session: &Session, ft: &crate::engine::session::FocusedText, how: EditFollow<'_>) -> Option<(std::ops::Range<usize>,String,bool)> {
    let e = session.verified_edit(ft)?;
    if matches!(how, EditFollow::Undo) { return Some((e.range.clone(),e.original.clone(),true)); }
    if let EditFollow::Correct(word) = how {
        if e.inserted.is_empty() || e.inserted.contains(char::is_whitespace) { return None; }
        return Some((e.range.clone(),word.into(),false));
    }
    if e.find.is_empty() || e.find.contains('\n') || e.inserted.contains('\n') { return None; }
    let scope = if matches!(how, EditFollow::Next) {
        let paras = paragraphs(&ft.text)?;
        let i = paras.iter().position(|p| p.start <= e.range.start && e.range.end <= p.end)?;
        paras.get(i+1)?.clone()
    } else {
        let title = ft.text.lines().next()?;
        if !title.starts_with("# ") || ft.text.lines().skip(1).any(|l| l.starts_with("# ")) || e.range.start <= title.len() { return None; }
        2..title.len()
    };
    let hit = selected_match(ft.text.get(scope.clone())?, &e.find, false, &(0..0))?;
    Some((scope.start+hit.start..scope.start+hit.end,e.inserted.clone(),false))
}

fn text_range_line(session: &mut Session, request: &str, look: &mut dyn FnMut(&mut Session) -> Result<()>) -> Result<Option<Line>> {
    if let Some(how) = edit_follow(request) {
        if session.last_text_edit.is_none() { return Ok(None); }
        look(session)?;
        let Some(ft) = session.focused_text() else { return Ok(None); };
        let Some((range,with,undo)) = follow_range(session,&ft,how) else { return Ok(None); };
        session.pending_range = Some((ft,range,Some(with),undo));
        return Ok(Some(text_range_act(true)));
    }
    let Some(cmd) = parse_text_cmd(plain(request)) else { return Ok(None); };
    look(session)?;
    let Some(ft) = session.focused_text() else { return Ok(None); };
    let plan = || -> Option<_> {
        let near = |needle, word| selected_match(&ft.text, needle, word, &ft.range);
        Some(match cmd {
            TextCmd::Paragraph(ord) => (paragraph_range(&ft.text, ord)?, None),
            TextCmd::Select(phrase, word) => (near(phrase, word)?, None),
            TextCmd::Replace { find, with, word, count: Occurrences::All } => {
                let mut hits = text_matches(&ft.text, find, word);
                let first = hits.next()?;
                let mut end = first.end;
                let mut replacement = with.to_owned();
                for hit in hits {
                    replacement.push_str(ft.text.get(end..hit.start)?);
                    replacement.push_str(with);
                    end = hit.end;
                }
                (first.start..end, Some(replacement))
            }
            TextCmd::Replace { find, with, word, count } => {
                let r = if count == Occurrences::First { text_matches(&ft.text, find, word).next()? } else { near(find, word)? };
                (r, Some(with.to_owned()))
            }
            TextCmd::Insert { text, anchor, before, word } => {
                let r = near(anchor, word)?;
                let pos = if before { r.start } else { r.end };
                (pos..pos, Some(text.to_owned()))
            }
            TextCmd::Case(case) => {
                let sel = &ft.text[ft.range.clone()];
                if sel.is_empty() { return None; }
                let out = match case {
                    LetterCase::Upper => sel.to_uppercase(),
                    LetterCase::Lower => sel.to_lowercase(),
                    LetterCase::Title => {
                        // For scripts or punctuation whose title casing is unclear, defer.
                        if !sel.chars().all(|c| c.is_ascii_alphanumeric() || c.is_whitespace()) { return None; }
                        let mut start = true;
                        sel.chars().map(|c| {
                            let out = if start { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() };
                            start = c.is_whitespace();
                            out
                        }).collect()
                    }
                };
                (ft.range.clone(), Some(out))
            }
        })
    };
    let Some((range, replace)) = plan() else { return Ok(None); };
    let edit = replace.is_some();
    session.pending_range = Some((ft, range, replace, false));
    Ok(Some(text_range_act(edit)))
}

fn text_range_act(edit: bool) -> Line {
    let verb = if edit { "edit_range" } else { "select_range" };
    Line::Act { verb: verb.into(), target: None, text: None, expect: None, extra: vec![] }
}

pub(super) fn text_undo(request: &str) -> bool {
    ["undo that", "undo the edit", "undo my last edit", "scratch that"].iter().any(|q| plain(request).eq_ignore_ascii_case(q))
}

#[derive(Debug, PartialEq)]
enum TabCmd<'a> {
    Nth(usize),
    Last,
    Before,
    With(&'a str),
}

fn parse_tab_cmd(raw: &str) -> Option<TabCmd<'_>> {
    if !raw.as_bytes().windows(3).any(|s| s.eq_ignore_ascii_case(b"tab")) { return None; }
    let low = raw.to_lowercase();
    if low.split_whitespace().any(|w| matches!(w, "close" | "shut" | "remove" | "delete" | "kill" | "reopen" | "restore" | "new" | "another" | "duplicate" | "pin" | "mute")) {
        return None;
    }
    let rest = ["go back to ", "switch back to ", "back to ", "go to ", "switch to ", "move to ", "jump to "]
        .iter()
        .find_map(|p| strip_ci(raw, p))
        .unwrap_or(raw)
        .trim();
    let bare = strip_ci(rest, "the ").unwrap_or(rest).trim();
    let bare_low = bare.to_lowercase();
    if matches!(bare_low.as_str(), "tab before" | "previous tab i was on" | "tab i was on before" | "tab i was on" | "last tab i was on") {
        return Some(TabCmd::Before);
    }
    if bare_low == "last tab" {
        return Some(TabCmd::Last);
    }
    if let Some(ord) = bare_low.strip_suffix(" tab").and_then(|o| ordinal(o.trim())) {
        return Some(TabCmd::Nth(ord));
    }
    if let Some(num) = bare_low.strip_prefix("tab ") {
        let num = num.trim();
        if let Some(n) = number(num).filter(|n| *n > 0).map(usize::from).or_else(|| ordinal(num)) {
            return Some(TabCmd::Nth(n));
        }
    }
    for prefix in ["tab with ", "tab called ", "tab named ", "tab for "] {
        if let Some(x) = strip_ci(bare, prefix) {
            return unquote_arg(x).map(TabCmd::With);
        }
    }
    if rest == raw { return None; }
    if let Some(x) = bare.get(..bare.len().checked_sub(4)?).filter(|_| bare[bare.len() - 4..].eq_ignore_ascii_case(" tab")) {
        let x = unquote_arg(x)?;
        let xl = x.to_lowercase();
        if !matches!(xl.as_str(), "next" | "previous" | "current" | "this" | "that" | "active" | "open" | "closed" | "private" | "incognito")
            && (1..=4).contains(&x.split_whitespace().count()) {
            return Some(TabCmd::With(x));
        }
    }
    None
}

fn tab_line(session: &mut Session, request: &str, look: &mut dyn FnMut(&mut Session) -> Result<()>) -> Result<Option<usize>> {
    let Some(cmd) = parse_tab_cmd(plain(request)) else { return Ok(None); };
    look(session)?;
    Ok(match cmd {
        TabCmd::Nth(n) => session.tab_nth(Some(n)),
        TabCmd::Last => session.tab_nth(None),
        TabCmd::Before => session.tab_before(),
        TabCmd::With(x) => session.tab_with(x),
    })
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
pub fn local(request: &str) -> Option<Vec<String>> { local_for(request, std::env::consts::OS) }

fn local_for(request: &str, os: &str) -> Option<Vec<String>> {
    if super::guard::show_only(request) || super::guard::wants_preview(request) { return None; }
    let r = plain(request);
    let l = r.to_lowercase();
    if l.starts_with("scroll ") && adjustment(&l).is_some() || l == "undo that" { return None; }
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
    if let Some((line, _)) = fixed_for(&l, os) { return Some(vec![line]); }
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
        let find = match os { "macos" => "key cmd+f", "windows" | "linux" => "key ctrl+f", _ => return None };
        return Some(vec![find.into(), format!("type {}", json(literal(rest)?))]);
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

// A second label or instruction makes the whole sentence uncertain.
fn field_value(session: &Session, value: &str) -> Option<String> {
    if !value.chars().all(|c| c.is_alphanumeric() || " @._+-".contains(c)) { return None; }
    let words: Vec<_> = value.split_whitespace().collect();
    if words.is_empty() || words.len() > 6 { return None; }
    for (i, w) in words.iter().enumerate() {
        if !w.chars().any(char::is_alphanumeric) || matches!(w.to_lowercase().as_str(),
            "then" | "and" | "or" | "but" | "submit" | "send" | "save" | "click" | "press" | "delete" | "instead" | "not" | "please" | "also" | "next" | "leave" | "blank" | "skip"
            | "is" | "are" | "be" | "equals") { return None; }
        if words.len() > 1 && (i+1..=words.len()).any(|j| session.field_label(&words[i..j].join(" "))) { return None; }
    }
    let lower = value.to_lowercase();
    let date = lower.strip_prefix("the ").unwrap_or(&lower).split_once(" of ").is_some_and(|(day, month)| {
        const DAYS: &str = "first second third fourth fifth sixth seventh eighth ninth tenth eleventh twelfth thirteenth fourteenth fifteenth sixteenth seventeenth eighteenth nineteenth twentieth thirtieth";
        DAYS.split_whitespace().any(|d| d == day) && crate::engine::dates::month_of(month).is_some()
    });
    if !date { for w in words { literal(w)?; } }
    Some(value.into())
}

fn fields(session: &Session, rest: &str) -> Option<Vec<Line>> {
    let mut lines = Vec::new();
    let mut ids = std::collections::HashSet::new();
    let mut parts = rest.split(" and ");
    let first = parts.next()?;
    let last = parts.next();
    if parts.next().is_some() || last.is_some_and(|s| s.contains(',')) { return None; }
    for part in first.trim_end_matches(',').split(',').chain(last) {
        let part = part.trim();
        let (label, value, replace) = match part.split_once(" with ").filter(|(label, _)| !label.contains([':', '=']) && session.field_label(label)) {
            Some((label, value)) => (label, value, true),
            None => {
                let mut labels = part.match_indices(' ').filter_map(|(i, _)| {
                    let label = part[..i].trim_end_matches([':', '=']);
                    session.field_label(label).then_some((label, part[i+1..].trim(), false))
                });
                let one = labels.next()?;
                if labels.next().is_some() { return None; }
                one
            }
        };
        let label = label.trim_end_matches([':', '=']);
        if label.split_whitespace().any(|w| w.eq_ignore_ascii_case("and")) { return None; }
        let value = field_value(session, value)?;
        let id = session.plain_field(label, replace)?;
        if !ids.insert(id) { return None; }
        let extra = if replace { vec![] } else { vec![label.into()] };
        lines.push(Line::Act { verb: "fill".into(), target: Some(Target::Id(id)), text: Some(value), expect: None, extra });
    }
    (lines.len() > 1).then_some(lines)
}

/// The steps for a request code can do by itself, with every control it names found on the
/// screen as it is now. The error says what was in doubt. Nothing has been sent then, so the
/// model can take over.
pub fn sure(session: &mut Session, gate: &dyn Gate, request: &str) -> Result<Vec<Line>> {
    session.pending_range = None;
    if super::guard::show_only(request) || super::guard::wants_preview(request) {
        return Err(String::new());
    }
    if let Some(line) = request.trim().strip_prefix("run ").filter(|s| session.simple_read(s)) {
        return commands(&[format!("run {}",serde_json::to_string(line).unwrap())]);
    }
    let r = plain(request);
    if let Some(rest) = strip_ci(r, "fill in ").or_else(|| strip_ci(r, "fill ")) {
        if !rest.contains(['"', '“']) && (rest.contains(',') || rest.contains(" and ")) {
            session.look_first(gate)?;
            return fields(session, rest).ok_or_else(String::new);
        }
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
    let target = if browser && is_browser(&session.app_name()) {
        session.open_app(&session.app_name()).map(|app| (app.clone(), app))
    } else { session.open_exactly(name) };
    let Some((app, target)) = target else { return Ok(None) };
    // "Close Slack" with the page of Slack in front, while its app is open somewhere behind.
    if session.app_name() != app && is_browser(&session.app_name()) {
        look(session)?;
        if session.is_at_site(name) { return Ok(None); }
    }
    if super::early::PLAIN.contains(&name) {
        look(session)?;
        if session.app_name() != app && session.names_a_part(name) { return Ok(None); }
    }
    Ok(Some(target))
}

/// The same for just these words. `read`: the window has been read for them.
fn exactly(session: &mut Session, gate: &dyn Gate, request: &str, read: &mut bool) -> Result<Vec<Line>> {
    let said = plain(request).to_lowercase();
    if follows_edit(request) && session.last_text_edit.is_some() {
        let mut look = |s: &mut Session| if std::mem::replace(read, true) { Ok(()) } else { s.look_first(gate) };
        return text_range_line(session, request, &mut look)?.map(|line| vec![line]).ok_or_else(String::new);
    }
    if let Some(how) = adjustment(said.trim_end_matches('।')) {
        if session.history.change.is_none() && session.history.current.is_none() { return Err(String::new()); }
        if !*read { session.look_first(gate)?; *read = true; }
        return repeat(session, gate, &said, how);
    }
    let mut look = |s: &mut Session| if std::mem::replace(read, true) { Ok(()) } else { s.look_first(gate) };
    let press = |id: usize| vec![Line::Act { verb: "click".into(), target: Some(Target::Id(id)), text: None, expect: None, extra: vec![] }];
    // The same keys do something else in a browser or terminal than in other apps.
    let app = session.app_name();
    let elsewhere = fixed(&said).is_some_and(|(line, only)| {
        only.is_some_and(|browser| browser != is_browser(&app))
            || !cfg!(target_os = "macos") && line == "key ctrl+s" && crate::engine::risk::is_terminal(&app.to_lowercase())
    });
    let Some(lines) = local(request).filter(|_| !elsewhere) else {
        let edge = match said.as_str() {
            "to the end" | "all the way to the end" => Some(Some(true)),
            "to the top" | "to the start" | "to the beginning" => Some(Some(false)),
            "all the way" => Some(None),
            _ => None,
        };
        if let Some(edge) = edge {
            if let Some(c) = session.last_change().filter(|c| c.kind == Kind::Scroll) {
                if let Some(cmd) = way_cmd(if edge.unwrap_or(c.delta > 0.) { Way::Bottom } else { Way::Top }) {
                    return commands(&[cmd]);
                }
            }
        }
        if let Some(line) = text_range_line(session, request, &mut look)? { return Ok(vec![line]); }
        if let Some(id) = tab_line(session, request, &mut look)? { return Ok(press(id)); }
        if let Some(file) = session.file_called(&said) { return commands(&[format!("open {}", serde_json::to_string(&file).unwrap())]); }
        if !session.demo && session.user_request.trim().eq_ignore_ascii_case(request.trim()) {
            if let Some(what) = crate::platform::setting::requested(request) {
                return commands(&[format!("run setting {what}")]);
            }
        }
        let light = light(&said);
        if cfg!(target_os = "macos") { if let Some(sound) = sound(&light) { return volume(session, gate, sound).map(|line| vec![line]); } }
        // "Zoom in", "New private window": the app has a command of just that name.
        let menu = |name: String| commands(&[format!("menu {}", serde_json::to_string(&name).unwrap())]);
        if let Some(name) = session.command_called(&said, gate) { return menu(name); }
        if let Some(name) = ends(&said).filter(|_| !session.demo) { if let Some(app) = is_to_end(session, name, &mut look)? { return commands(&[format!("quit {}", serde_json::to_string(&app).unwrap())]); } }
        let few = said.split_whitespace().count() < 5 && !said.contains(['"', '“', ',', '?']);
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
        // "Compose", "skip ad", "sign in": a button or a link of just that name. "Yes" and "OK" answer a question
        // that is open.
        if few && !session.demo {
            look(session)?;
            if let Some(id) = session.only_control(&said) { return Ok(press(id)); }
            // "Pause the video", with the button "Pause (k)" in view.
            let player = plays(&light);
            if !player.is_empty() { if let Some(id) = session.player(player) { return Ok(press(id)); } }
            // "Play/pause", only when something is unambiguously known to be playing or paused.
            if is_media_toggle(&light) { if let Some(id) = session.media_toggle() { return Ok(press(id)); } }
            // "Save it", on a page that has a button for that.
            if elsewhere && light.starts_with("save") { if let Some(id) = session.only_control(&light).or_else(|| session.only_control("save")) { return Ok(press(id)); } }
        }
        // A command that has another name in the menus.
        for name in goes_by(&light) {
            let name = name.replace("{app}", &app);
            if let Some(name) = session.command_called(&name, gate) { return menu(name); }
        }
        if let Some(key) = fallback_key_for(&light, &app, session.gecko(), std::env::consts::OS) {
            return commands(&[key.into()]);
        }
        return Err(if elsewhere { format!("“{said}” can mean something else in {app}.") } else { String::new() });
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
fn shortcut_for(request: &str, app: &str, gecko: bool, os: &str) -> Option<Vec<String>> {
    let said = plain(request).to_lowercase();
    let elsewhere = fixed_for(&said, os).is_some_and(|(line, only)| {
        only.is_some_and(|browser| browser != is_browser(app))
            || os != "macos" && line == "key ctrl+s" && crate::engine::risk::is_terminal(&app.to_lowercase())
    });
    if let Some(lines) = local_for(request, os).filter(|_| !elsewhere) {
        return Some(lines);
    }
    let light = light(&said);
    fallback_key_for(&light, app, gecko, os).map(|k| vec![k.into()])
}

#[cfg(test)]
#[path = "everyday.rs"]
mod everyday;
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
        for (said, down) in [("scroll to the bottom", Some(true)), ("Go to the top of the page.", Some(false)), ("scroll all the way down", Some(true)), ("scroll down", None), ("scroll to the comments", None)] {
            assert_eq!(super::to_an_end(said), down, "{said}");
        }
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

    #[test]
    fn everyday_shortcuts_across_systems() {
        // (sentence, front app, gecko, macos, windows, linux, android)
        let cases: &[(&str, &str, bool, Option<&[&str]>, Option<&[&str]>, Option<&[&str]>, Option<&[&str]>)] = &[
            ("zoom in", "Google Chrome", false, None, Some(&["key ctrl+="]), Some(&["key ctrl+="]), None),
            ("zoom in a bit", "Google Chrome", false, None, Some(&["key ctrl+="]), Some(&["key ctrl+="]), None),
            ("zoom out", "Google Chrome", false, None, Some(&["key ctrl+-"]), Some(&["key ctrl+-"]), None),
            ("zoom out a little", "Firefox", true, None, Some(&["key ctrl+-"]), Some(&["key ctrl+-"]), None),
            ("actual size", "Google Chrome", false, None, Some(&["key ctrl+0"]), Some(&["key ctrl+0"]), None),
            ("reset zoom", "Firefox", true, None, Some(&["key ctrl+0"]), Some(&["key ctrl+0"]), None),
            ("zoom to 100%", "Notepad", false, None, Some(&["key ctrl+0"]), Some(&["key ctrl+0"]), None),
            ("full screen", "Google Chrome", false, None, Some(&["key f11"]), Some(&["key f11"]), None),
            ("make it full screen", "Firefox", true, None, Some(&["key f11"]), Some(&["key f11"]), None),
            ("exit full screen", "Google Chrome", false, None, None, None, None),
            ("leave full screen", "Notepad", false, None, None, None, None),
            ("new window", "Google Chrome", false, Some(&["key cmd+n"]), Some(&["key ctrl+n"]), Some(&["key ctrl+n"]), None),
            ("new window", "Notepad", false, None, Some(&["key ctrl+n"]), Some(&["key ctrl+n"]), None),
            ("new window", "Terminal", false, None, None, None, None),
            ("new private window", "Google Chrome", false, None, Some(&["key ctrl+shift+n"]), Some(&["key ctrl+shift+n"]), None),
            ("new incognito window", "Microsoft Edge", false, None, Some(&["key ctrl+shift+n"]), Some(&["key ctrl+shift+n"]), None),
            ("new private window", "Firefox", true, None, Some(&["key ctrl+shift+p"]), Some(&["key ctrl+shift+p"]), None),
            ("new incognito window", "LibreWolf", false, None, Some(&["key ctrl+shift+p"]), Some(&["key ctrl+shift+p"]), None),
            ("new private window", "Notepad", false, None, None, None, None),
            ("print", "Google Chrome", false, None, Some(&["key ctrl+p"]), Some(&["key ctrl+p"]), None),
            ("print this document", "Notepad", false, None, Some(&["key ctrl+p"]), Some(&["key ctrl+p"]), None),
            ("print", "PowerShell", false, None, None, None, None),
            ("find", "Google Chrome", false, None, Some(&["key ctrl+f"]), Some(&["key ctrl+f"]), None),
            ("find in page", "Notepad", false, None, Some(&["key ctrl+f"]), Some(&["key ctrl+f"]), None),
            ("find", "Terminal", false, None, None, None, None),
            ("find ana in this page", "Google Chrome", false, Some(&["key cmd+f", "type \"ana\""]), Some(&["key ctrl+f", "type \"ana\""]), Some(&["key ctrl+f", "type \"ana\""]), None),
            ("save", "Notepad", false, Some(&["key cmd+s"]), Some(&["key ctrl+s"]), Some(&["key ctrl+s"]), None),
            ("save", "Google Chrome", false, None, None, None, None),
            ("save", "Terminal", false, Some(&["key cmd+s"]), None, None, None),
            ("undo", "Notepad", false, Some(&["key cmd+z"]), Some(&["key ctrl+z"]), Some(&["key ctrl+z"]), None),
            ("undo the last change", "Google Chrome", false, Some(&["key cmd+z"]), Some(&["key ctrl+z"]), Some(&["key ctrl+z"]), None),
            ("redo", "Notepad", false, Some(&["key cmd+shift+z"]), Some(&["key ctrl+y"]), Some(&["key ctrl+shift+z"]), None),
            ("redo it", "Notepad", false, None, None, None, None),
            ("copy", "Notepad", false, Some(&["key cmd+c"]), Some(&["key ctrl+c"]), Some(&["key ctrl+c"]), Some(&["key ctrl+c"])),
            ("cut", "Notepad", false, Some(&["key cmd+x"]), Some(&["key ctrl+x"]), Some(&["key ctrl+x"]), None),
            ("paste", "Notepad", false, Some(&["key cmd+v"]), Some(&["key ctrl+v"]), Some(&["key ctrl+v"]), Some(&["key ctrl+v"])),
            ("select all", "Notepad", false, Some(&["key cmd+a"]), Some(&["key ctrl+a"]), Some(&["key ctrl+a"]), Some(&["key ctrl+a"])),
            ("close the window", "Google Chrome", false, None, Some(&["key alt+f4"]), Some(&["key alt+f4"]), None),
            ("new tab", "Google Chrome", false, Some(&["key cmd+t"]), Some(&["key ctrl+t"]), Some(&["key ctrl+t"]), None),
            ("close this tab", "Google Chrome", false, Some(&["key cmd+w"]), Some(&["key ctrl+w"]), Some(&["key ctrl+w"]), None),
            ("next tab", "Google Chrome", false, Some(&["key cmd+alt+right"]), Some(&["key ctrl+pagedown"]), Some(&["key ctrl+pagedown"]), None),
            ("previous tab", "Google Chrome", false, Some(&["key cmd+alt+left"]), Some(&["key ctrl+pageup"]), Some(&["key ctrl+pageup"]), None),
            ("open the last closed tab", "Google Chrome", false, Some(&["key cmd+shift+t"]), Some(&["key ctrl+shift+t"]), Some(&["key ctrl+shift+t"]), None),
            ("reload", "Google Chrome", false, Some(&["key cmd+r"]), Some(&["key ctrl+r"]), Some(&["key ctrl+r"]), None),
            ("refresh the page", "Firefox", true, Some(&["key cmd+r"]), Some(&["key ctrl+r"]), Some(&["key ctrl+r"]), None),
            ("back", "Google Chrome", false, Some(&["key cmd+["]), Some(&["key alt+left"]), Some(&["key alt+left"]), Some(&["key back"])),
            ("go back", "Notepad", false, None, None, None, Some(&["key back"])),
            ("go forward", "Google Chrome", false, Some(&["key \"cmd+]\""]), Some(&["key alt+right"]), Some(&["key alt+right"]), None),
            ("forward this", "Google Chrome", false, None, None, None, None),
            ("scroll down", "Google Chrome", false, Some(&["scroll down 1"]), Some(&["scroll down 1"]), Some(&["scroll down 1"]), Some(&["scroll down 1"])),
            ("scroll up a bit", "Notepad", false, Some(&["scroll up 0"]), Some(&["scroll up 0"]), Some(&["scroll up 0"]), Some(&["scroll up 0"])),
            ("scroll to the top", "Google Chrome", false, Some(&["key cmd+up"]), Some(&["key ctrl+home"]), Some(&["key ctrl+home"]), None),
            ("scroll to the bottom", "Google Chrome", false, Some(&["key cmd+down"]), Some(&["key ctrl+end"]), Some(&["key ctrl+end"]), None),
            ("lock the screen", "Notepad", false, None, None, None, None),
            ("show desktop", "Notepad", false, None, None, None, None),
            ("delete", "Notepad", false, None, None, None, None),
            ("zoom", "Google Chrome", false, None, None, None, None),
        ];
        assert!(cases.len() >= 40);
        for k in ["ctrl+=", "ctrl+-", "ctrl+0", "f11", "ctrl+shift+p", "alt+f4", "ctrl+y"] { assert!(crate::platform::keys::parse(k).is_ok(), "{k}"); }
        for &(said, app, gecko, mac, win, lin, and) in cases {
            for (os, want) in [("macos", mac), ("windows", win), ("linux", lin), ("android", and)] {
                let want = want.map(|w| w.iter().map(|s| s.to_string()).collect::<Vec<_>>());
                assert_eq!(shortcut_for(said, app, gecko, os), want, "{said:?} in {app} on {os}");
            }
        }
    }

    #[test]
    fn menu_stays_first_before_fallback_keys() {
        struct MenuDesk;
        impl crate::engine::session::Desktop for MenuDesk {
            fn app(&self) -> String { "Viewer".into() }
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
            fn read(&mut self) -> Result<Vec<crate::engine::session::Node>> { Ok(vec![]) }
            fn perform(&mut self, _: Option<usize>, _: &crate::engine::session::Op) -> Result<()> { Ok(()) }
            fn commands(&mut self, _: bool) -> Option<Vec<crate::engine::session::Command>> {
                Some(vec![crate::engine::session::Command {
                    path: vec!["View".into(), "Zoom In".into()],
                    keys: "ctrl+=".into(),
                    enabled: true,
                    ..Default::default()
                }])
            }
        }
        struct Ready;
        impl Gate for Ready {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
        }
        let mut s = Session::new(Box::new(MenuDesk), false);
        let lines = sure(&mut s, &Ready, "zoom in").unwrap();
        assert_eq!(lines[0].verb(), "menu");
    }
}

#[test]
fn ambiguous_local_commands() {
    assert!(ordinal("2st").is_none());
    assert!(parse_tab_cmd("show me the weather tab").is_none());
    assert!(parse_text_cmd("replace draft with final unless locked").is_none());
    assert!(text_matches("e\u{301}", "e", true).next().is_none());
}
/// The same words as an instruction for Windows and Linux, where no script reads the volume first.
pub(crate) fn volume_setting(said: &str) -> Option<String> {
    Some(match sound(&light(said))? {
        Sound::To(n) => format!("volume {n}"),
        Sound::By(n) if n < 0 => format!("volume down {}", -n),
        Sound::By(n) => format!("volume up {n}"),
        Sound::Off => "volume mute".into(),
        Sound::On => "volume unmute".into(),
    })
}
pub(crate) fn volume_request(said: &str) -> bool { cfg!(target_os = "macos") && sound(&light(said)).is_some() }
/// "Scroll to the bottom": true for the bottom, false for the top.
#[cfg(any(test, target_os = "android"))]
pub(crate) fn to_an_end(said: &str) -> Option<bool> {
    match scrolled(&plain(said).to_lowercase())? { Way::Top => Some(false), Way::Bottom => Some(true), _ => None }
}
