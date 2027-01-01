//! The compact line protocol the built-in agent streams. One command per line,
//! so each step can run as soon as its line arrives:
//!
//! ```text
//! click 12            click "Save" expect "Saved"
//! fill 4 "Paris"      type "hello\n"        type 4 "more text"
//! key cmd+l           scroll down 2         scroll 9 up
//! focus 4             open "Safari"         wait "Loaded" 5
//! say "Opening the compose window"          done "Sent the draft"      ask "Which account?"
//! look                click_at 412 230 "Play button"
//! goto "https://site.com/page" in "Google Chrome"      find "Total"      wait 2
//! cell D8 "=D7/4"     cell A1 "Item\tPrice\nPen\t3"
//! menu "Export as PDF"      menu "View > Sort By > Name"      menu 31 "Delete message"
//! run "du -sh ~/Downloads/* | sort -h | tail"
//! ```
use crate::{engine::risk::Gesture, engine::session::Step};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Target {
    Id(usize),
    Label(String),
}
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Line {
    Act { verb: String, target: Option<Target>, text: Option<String>, expect: Option<String>, extra: Vec<String> },
    Say(String),
    Done(String),
    Ask(String),
}

#[derive(Debug, PartialEq)]
enum Tok {
    Word(String),
    Quoted(String),
}

/// "C:\Users\sam\notes.txt" as Windows writes it: its strokes are no signs for tabs or other characters.
fn drive_path(line: &str) -> Option<(&str, &str)> {
    let b = line.as_bytes();
    if b.len() < 5 || b[0] != b'"' || !b[1].is_ascii_alphabetic() || &b[2..4] != b":\\" || b[4] == b'\\' { return None; }
    line[1..].split_once('"')
}
#[test]
fn a_path_of_windows_is_taken_as_it_stands() {
    let quoted = |l: &str| match tokens(l).unwrap().pop() { Some(Tok::Quoted(s)) => s, t => panic!("{t:?}") };
    assert_eq!(quoted(r#"fill 23 "C:\Users\tester\notes.txt""#), r"C:\Users\tester\notes.txt");
    assert_eq!(quoted(r#"fill 23 "C:\\Users\\tester\\notes.txt""#), r"C:\Users\tester\notes.txt");
    assert_eq!(quoted(r#"type "one\ntwo""#), "one\ntwo");
}

fn tokens(line: &str) -> Result<Vec<Tok>, String> {
    let mut out = vec![];
    let mut rest = line.trim();
    while !rest.is_empty() {
        if let Some((path, after)) = drive_path(rest) {
            out.push(Tok::Quoted(path.into()));
            rest = after.trim_start();
        } else if rest.starts_with('"') {
            let mut de = serde_json::Deserializer::from_str(rest).into_iter::<String>();
            let s = de.next().ok_or("Unclosed quote")?.map_err(|_| "Bad quoted text")?;
            rest = rest[de.byte_offset()..].trim_start();
            out.push(Tok::Quoted(s));
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            out.push(Tok::Word(rest[..end].to_owned()));
            rest = rest[end..].trim_start();
        }
    }
    Ok(out)
}

/// "wait new", in the words it is written with: "for a new message", "new reply".
fn fresh(what: &str) -> bool {
    let low = what.to_lowercase();
    let w: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !matches!(*w, "" | "for" | "a" | "the" | "any" | "until" | "something")).collect();
    matches!(w[..], ["new"] | ["news"] | ["new", "message" | "messages" | "reply" | "replies" | "mail" | "mails" | "email" | "comment" | "one"] | ["next", "message" | "reply"])
}
/// `2`, `1.5s` or `1500ms` as seconds.
fn seconds(w: &str) -> Option<f64> {
    let (n, scale) = match w.strip_suffix("ms") {
        Some(n) => (n, 0.001),
        None => (w.strip_suffix('s').unwrap_or(w), 1.),
    };
    n.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.).map(|v| v * scale)
}

fn target(t: &Tok) -> Option<Target> {
    match t {
        Tok::Word(w) => w.trim_start_matches('#').parse().ok().map(Target::Id),
        Tok::Quoted(q) => Some(Target::Label(q.clone())),
    }
}

/// What one streamed line turned out to be.
#[derive(Debug, PartialEq)]
pub enum Parsed {
    /// Blank line, comment or code fence.
    Skip,
    /// Prose the model wrote between commands: the first word is not a verb.
    Prose(String),
    Line(Result<Line, String>),
}

const VERBS: [&str; 51] = [
    "draw", "play", "sketch", "copytype", "cell", "menu", "run", "web", "tool", "tool_info",
    "say", "done", "ask", "numbers", "select_number", "point", "zoom", "zoom_at", "hold", "release", "drag",
    "click", "focus", "double_click", "right_click", "hover", "fill", "type", "key", "press", "scroll", "open",
    "launch", "switch", "wait", "look", "screenshot", "click_at", "clickat", "tap", "double_click_at",
    "right_click_at", "hover_at", "drag_at", "goto", "open_url", "find", "mode", "sleep", "go_to", "quit",
];

/// `fill 4 "She said "hi" to me"`: quotes within a text that got no backslash. Read as they stand, the text
/// would end at the first of them. Gives the line with the backslashes. Several texts, as in
/// `cell A1 "a" "b"` or `click "Save" expect "Saved"`, are several, and stay as they are.
fn nested(line: &str) -> Option<String> {
    let (mut at, mut escaped) = (vec![], false);
    for (i, c) in line.char_indices() {
        if c == '"' && !escaped { at.push(i); }
        escaped = c == '\\' && !escaped;
    }
    let (&first, &last) = (at.first()?, at.last()?);
    if at.len() < 3 || line.contains("\" expect \"") { return None; }
    let opens = |i: usize| (i == first + 1 || line[..i].ends_with(|c: char| c.is_whitespace() || "([—–-/".contains(c))) && line[i + 1..].starts_with(|c: char| !c.is_whitespace());
    let (mut depth, mut early) = (0, false);
    for &i in &at {
        depth += if i == first || opens(i) { 1 } else { -1 };
        // One that ends what nothing began: it stands for inches, or the words around it have no spaces.
        if depth < 0 { break; }
        early |= depth == 0 && i != last;
    }
    let whole = line.trim_end().len() == last + 1;
    // The text's own last quote is missing.
    let open = depth > 0 && whole;
    if !(open || depth == 0 && !early || depth < 0 && whole) { return None; }
    let mut out = String::with_capacity(line.len() + at.len());
    for (i, c) in line.char_indices() {
        if c == '"' && i != first && (i != last || open) && at.contains(&i) { out.push('\\'); }
        out.push(c);
    }
    if open { out.push('"'); }
    Some(out)
}

/// Tolerates optional-argument brackets copied from the grammar, `click 2 [expect "x"]`. What stands
/// in quotes stays as it is: "see [1] below".
fn unbracketed(line: &str) -> String {
    let (mut out, mut quoted, mut escaped) = (String::with_capacity(line.len()), false, false);
    let mut rest = line.chars().peekable();
    while let Some(c) = rest.next() {
        if !quoted && (c == '[' && out.ends_with(char::is_whitespace) || c == ']' && rest.peek().is_none_or(|n| n.is_whitespace())) { continue; }
        if c == '"' && !escaped { quoted = !quoted; }
        escaped = quoted && c == '\\' && !escaped;
        out.push(c);
    }
    out
}

/// "Open the form and write it there.": a sentence about what comes next, though its first word is
/// also a command. "open Google Chrome for Testing" is the command.
fn sentence(line: &str) -> bool {
    let all: Vec<&str> = line.split_whitespace().collect();
    let first = all.first().map(|w| w.to_lowercase()).unwrap_or_default();
    matches!(first.as_str(), "open" | "quit" | "launch" | "switch" | "find" | "press" | "key" | "look" | "goto" | "go_to" | "menu" | "web") && all.len() > 4
        && !line.contains(['"', '#']) && !line.contains(char::is_numeric)
        && (line.ends_with(['.', '!', ':']) || all[1..].iter().any(|w| matches!(w.to_lowercase().trim_matches(','), "the" | "a" | "an" | "and" | "it" | "its" | "to" | "then")))
}

/// The line for the shell in `run "ls ~ | wc -l"`. It has signs and quotes of its own, so none of the
/// rules for the other commands may touch it. "Run the search again" is a sentence.
fn shell(line: &str) -> Option<String> {
    let rest = line.get(..3).filter(|v| v.eq_ignore_ascii_case("run")).and(line.get(3..))?;
    let rest = rest.strip_prefix(char::is_whitespace)?.trim();
    let first = rest.split_whitespace().next()?.to_lowercase();
    if ["the", "a", "an", "this", "that", "it", "them", "these", "my", "your", "another", "command"].contains(&first.as_str()) { return None; }
    let Some(inner) = rest.strip_prefix('"') else { return Some(rest.to_owned()) };
    let mut all = serde_json::Deserializer::from_str(rest).into_iter::<String>();
    match all.next() {
        Some(Ok(s)) if rest[all.byte_offset()..].trim_start().chars().next().is_none_or(|c| matches!(c, '#' | '(')) => Some(s),
        // "$HOME/My Files/x" | wc -l: the quotes are its own.
        Some(Ok(_)) if !rest.ends_with('"') => Some(rest.to_owned()),
        // Its own quotes were left as they are: run "wc -w "My Essay.txt"".
        _ => Some(inner.strip_suffix('"')?.replace("\\\"", "\"")),
    }
}

/// External MCP tool line: `tool server/name {"arg":"val"}` or `tool_info server/name`.
fn mcp_tool_line(line: &str) -> Option<Result<Line, String>> {
    let mut parts = line.splitn(3, char::is_whitespace);
    let verb = parts.next()?.to_lowercase();
    if verb != "tool" && verb != "tool_info" {
        return None;
    }
    let target = parts.next().map(str::trim).unwrap_or("").trim_matches('"');
    if target.is_empty() || !target.contains('/') {
        return Some(Err(format!("Use: {verb} <server>/<tool>{}", if verb == "tool" { " {\"arg\":\"value\"}" } else { "" })));
    }
    if verb == "tool_info" {
        return Some(Ok(Line::Act {
            verb,
            target: Some(Target::Label(target.to_string())),
            text: None,
            expect: None,
            extra: vec![],
        }));
    }
    let rest = parts.next().map(str::trim).unwrap_or("{}");
    let raw = if rest.is_empty() { "{}" } else { rest };
    if serde_json::from_str::<serde_json::Value>(raw).is_err() {
        return Some(Err("tool arguments must be valid JSON, e.g. tool server/name {\"key\":\"val\"}".into()));
    }
    Some(Ok(Line::Act {
        verb,
        target: Some(Target::Label(target.to_string())),
        text: Some(raw.to_string()),
        expect: None,
        extra: vec![],
    }))
}

/// Parse one line, telling prose apart from commands. Known verbs with bad
/// arguments stay hard errors.
mod calls;
pub fn parse_line(line: &str) -> Parsed {
    if line == "invalid_call" { return Parsed::Line(Err("Incomplete or ambiguous call. Use one plain command per line.".into())); }
    if let Some(hint) = line.strip_prefix("invalid_call ") {
        return Parsed::Line(Err(format!("Broken call. If intended, reply with this plain line: {hint}")));
    }
    let line = line.trim().trim_start_matches(['-', '*', '>']).trim();
    // The end of a call in the model's own signs is no part of the command, not of one for the shell either.
    let line = line.find("</｜").map_or(line, |i| line[..i].trim_end());
    let line = ["</parameter>", "</invoke>", "</tool_call>"].iter().fold(line, |l, tag| l.strip_suffix(tag).map_or(l, str::trim_end));
    if let Some(res) = mcp_tool_line(line) { return Parsed::Line(res); }
    if let Some(text) = shell(line) { return Parsed::Line(Ok(Line::Act { verb: "run".into(), target: None, text: Some(text), expect: None, extra: vec![] })); }
    let line = unbracketed(nested(line).as_deref().unwrap_or(line));
    let line = line.trim();
    if line.is_empty() || line.starts_with("```") || line.starts_with("//") || line.starts_with('#') && !line[1..].starts_with(char::is_numeric) {
        return Parsed::Skip;
    }
    let first = line.split_whitespace().next().unwrap_or_default();
    if !first.starts_with('"') && !VERBS.contains(&first.to_lowercase().as_str()) || sentence(line) {
        return Parsed::Prose(line.to_owned());
    }
    Parsed::Line(parse_tokens(line))
}

/// Parse one line. Blank lines, comments and code fences yield None. Prose is an
/// "Unknown command" error here; the agent loop recognizes and skips it (see
/// `parse_line` for the distinct result).
pub fn parse(line: &str) -> Option<Result<Line, String>> {
    match parse_line(line) {
        Parsed::Skip => None,
        Parsed::Line(r) => Some(r),
        Parsed::Prose(p) => Some(parse_tokens(&p).and_then(|_| Err(format!("Unknown command: {p}")))),
    }
}

/// `done`, `ask` and `say` with their text. What follows its last quote is no part of it, as in
/// `done "ok" (verified)`, unless only its first words are in quotes: `done "Good night" in French is …`.
fn told(line: &str) -> Option<Line> {
    let (verb, rest) = line.split_once(char::is_whitespace)?;
    let make = match verb.to_lowercase().as_str() { "say" => Line::Say, "done" => Line::Done, "ask" => Line::Ask, _ => return None };
    let kind = |text: String| make(unmarked(&text));
    let rest = rest.trim();
    let Some(inner) = rest.strip_prefix('"') else { return Some(kind(rest.to_owned())) };
    let plain = |text: &str| {
        let (mut out, mut chars) = (String::new(), text.chars());
        while let Some(c) = chars.next() {
            out.push(if c != '\\' { c } else { match chars.next() { Some('n') => '\n', Some('t') => '\t', Some(c) => c, None => '\\' } });
        }
        out
    };
    let mut all = serde_json::Deserializer::from_str(rest).into_iter::<String>();
    let Some(Ok(first)) = all.next() else { return Some(kind(plain(inner.strip_suffix('"').unwrap_or(inner)))) };
    let after = rest[all.byte_offset()..].trim();
    Some(kind(if after.is_empty() { first }
        // An emoji that slipped out.
        else if after.chars().all(|c| !c.is_ascii() && !c.is_alphanumeric()) { format!("{first} {after}") }
        else if goes_with(&first, after) { plain(rest) }
        else { first }))
}
/// The words without the signs some models put around them for a page: `**bold**`, `*so*`, `` `so` ``,
/// `[name](address)`, "# " and "- " before a line. "5 * 3", "*.txt" and "4*" are none of these.
fn unmarked(text: &str) -> String {
    let mut out: String = text.split('\n').map(|line| {
        let l = line.trim_start();
        let l = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).map(|t| format!("• {t}")).unwrap_or_else(|| l.to_string());
        if l.starts_with('#') { l.trim_start_matches('#').strip_prefix(' ').map(str::to_string).unwrap_or(l) } else { l }
    }).collect::<Vec<_>>().join("\n");
    for mark in ["**", "*", "`"] {
        let mut from = 0;
        while let Some(at) = out[from..].find(mark).map(|i| from + i) {
            let start = at + mark.len();
            let begins = out[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '*') && out[start..].starts_with(|c: char| c.is_alphanumeric() || "\"“‘'(₹$€£¿¡".contains(c));
            let end = out[start..].match_indices(mark).map(|(i, _)| start + i).find(|&i| i > start && out[..i].ends_with(|c: char| !c.is_whitespace() && !"([{/\\".contains(c))
                && out[i + mark.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric())).filter(|&i| begins && !out[start..i].contains('\n'));
            from = match end { Some(end) => { out.replace_range(end..end + mark.len(), ""); out.replace_range(at..start, ""); end - mark.len() } None => start };
        }
    }
    let mut from = 0;
    while let Some(mid) = out[from..].find("](http").map(|i| from + i) {
        match (out[..mid].rfind('['), out[mid..].find(')')) {
            (Some(open), Some(close)) => { out.replace_range(mid..mid + close + 1, ""); out.remove(open); from = mid - 1; }
            _ => from = mid + 1,
        }
    }
    out
}
/// Does the sentence that began with some words in quotes go on after them?
fn goes_with(first: &str, after: &str) -> bool {
    let lower = after.to_lowercase();
    match after.chars().next() {
        Some('(') => !["verif", "step", "confirm", "check", "done", "seen"].iter().any(|w| lower.contains(w)),
        Some(c) if c.is_uppercase() || c.is_numeric() => first.ends_with(char::is_alphanumeric),
        Some(c) if c.is_alphabetic() => !lower.starts_with("expect "),
        Some(c) => after.contains(char::is_alphabetic) && ",:=→–—-&+'’“".contains(c),
        None => false,
    }
}

fn parse_tokens(line: &str) -> Result<Line, String> {
    if let Some(verb) = line.strip_suffix(" !malformed") {
        return Err(format!("{verb} step is missing a required field (see the tool schema)"));
    }
    if let Some(said) = told(line) { return Ok(said); }
    let toks = tokens(line)?;
    let (Tok::Word(verb), args) = toks.split_first().ok_or("Empty line")? else {
        return Err(format!("Unknown command: {line}"));
    };
    let verb = verb.to_lowercase();
    let quoted = |t: Option<&Tok>| match t {
        Some(Tok::Quoted(s)) => Some(s.clone()),
        _ => None,
    };
    let rest_text = || -> String {
        args.iter()
            .map(|t| match t {
                Tok::Word(w) | Tok::Quoted(w) => w.as_str(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    match verb.as_str() {
        "say" => Ok(Line::Say(String::new())),
        "done" => Ok(Line::Done(String::new())),
        "ask" => Ok(Line::Ask(String::new())),
        "draw" => {
            let mut it = args.iter();
            let Some(Tok::Word(shape)) = it.next() else { return Err("Use: draw arrow #12 to #30 \"label\" color red".into()) };
            let (mut anchors, mut label, mut color, mut want_color) = (vec![], None, None, false);
            for t in it {
                match t {
                    Tok::Quoted(q) => label = Some(q.clone()),
                    Tok::Word(w) => {
                        let lw = w.to_lowercase();
                        if want_color || crate::engine::session::draw_color(&lw) {
                            color = Some(lw);
                            want_color = false;
                        } else if matches!(lw.as_str(), "color" | "colour" | "in") {
                            want_color = true;
                        } else if !matches!(lw.as_str(), "to" | "from" | "at" | "on" | "around" | "near") {
                            anchors.push(w.clone());
                        }
                    }
                }
            }
            if anchors.len() > 2 { return Err("draw takes at most two places: draw arrow #12 to #30".into()); }
            let mut extra = vec![shape.to_lowercase()];
            extra.extend([anchors.first().cloned().unwrap_or_default(), anchors.get(1).cloned().unwrap_or_default(), color.unwrap_or_default()]);
            Ok(Line::Act { verb, target: None, text: label, expect: None, extra })
        }
        "numbers" if args.is_empty() => Ok(Line::Act { verb, target: None, text: None, expect: None, extra: vec![] }),
        "select_number" | "point" | "zoom" => {
            let t = args.first().and_then(target).ok_or("Missing target")?;
            Ok(Line::Act { verb, target: Some(t), text: quoted(args.get(1)), expect: None, extra: vec![] })
        }
        "zoom_at" => {
            let extra = rest_text().split_whitespace().map(str::to_owned).collect::<Vec<_>>();
            if extra.len() != 4 { return Err("Use zoom_at x y w h".into()); }
            Ok(Line::Act { verb, target: None, text: None, expect: None, extra })
        }
        "hold" | "release" => {
            let (t, text) = match args {
                [Tok::Word(k), Tok::Word(key)] if k == "key" => (None, Some(key.clone())),
                [Tok::Word(k), a] if k == "mouse" => (Some(target(a).ok_or("Missing mouse target")?), None),
                [Tok::Word(k)] if k == "mouse" && verb == "release" => (None, None),
                _ => return Err("Use hold/release key shift or mouse #id".into()),
            };
            Ok(Line::Act { verb, target: t, text, expect: None, extra: vec![] })
        }
        // By position, as it is written for a click: "drag 100 200 to 200 200".
        "drag" if args.iter().filter(|t| matches!(t, Tok::Word(w) if !w.starts_with('#') && w.trim_matches([',', '(', ')']).split(',').all(|n| n.parse::<f64>().is_ok()))).count() >= 2
            && args.iter().filter(|t| matches!(t, Tok::Word(w) if w != "to")).flat_map(|t| if let Tok::Word(w) = t { w.trim_matches([',', '(', ')']).split(',').collect::<Vec<_>>() } else { vec![] }).count() == 4 =>
            parse_tokens(&line.trim_start().replacen(char::is_whitespace, "_at ", 1)),
        "drag" => {
            let [a, Tok::Word(w), b] = args else { return Err("Use: drag #12 to #30".into()) };
            let (Some(start @ Target::Id(_)), "to", Some(Target::Id(end))) = (target(a), w.as_str(), target(b))
                else { return Err("Use: drag #12 to #30".into()) };
            Ok(Line::Act { verb, target: Some(start), text: None, expect: None, extra: vec![end.to_string()] })
        }
        "click" | "focus" | "double_click" | "right_click" | "hover" => {
            let t = args.first().and_then(target).ok_or(format!("{verb} needs an element id or \"label\""))?;
            let expect = match args.get(1..) {
                Some([Tok::Word(w), e, ..]) if w == "expect" => quoted(Some(e)),
                _ => None,
            };
            Ok(Line::Act { verb, target: Some(t), text: None, expect, extra: vec![] })
        }
        "fill" => match args {
            [Tok::Word(at), Tok::Quoted(_)] if crate::engine::session::is_cell(at) => parse_tokens(&format!("cell {}", line.trim_start()[4..].trim_start())),
            [t, Tok::Quoted(s), ..] => Ok(Line::Act { verb, target: Some(target(t).ok_or("fill needs a target")?), text: Some(s.clone()), expect: None, extra: vec![] }),
            _ => Err("Use: fill <id> \"text\"".into()),
        },
        "type" => match args {
            [Tok::Quoted(s)] => Ok(Line::Act { verb, target: None, text: Some(s.clone()), expect: None, extra: vec![] }),
            [t, Tok::Quoted(s)] => Ok(Line::Act { verb, target: target(t), text: Some(s.clone()), expect: None, extra: vec![] }),
            _ => Err("Use: type \"text\"".into()),
        },
        "key" | "press" => {
            let keys = args.iter().map(|t| match t {
                Tok::Word(w) | Tok::Quoted(w) => w.clone(),
            }).collect::<Vec<_>>().join("");
            if keys.is_empty() {
                return Err("Use: key cmd+t".into());
            }
            Ok(Line::Act { verb: "key".into(), target: None, text: Some(keys), expect: None, extra: vec![] })
        }
        "scroll" => {
            let mut t = None;
            let mut extra = vec![];
            for a in args {
                match a {
                    Tok::Word(w) if w == "up" || w == "down" => extra.push(w.clone()),
                    Tok::Word(w) if w.parse::<u8>().is_ok() && t.is_some() => extra.push(w.clone()),
                    Tok::Word(w) if w.parse::<u8>().is_ok() && !extra.is_empty() => extra.push(w.clone()),
                    other => t = target(other),
                }
            }
            Ok(Line::Act { verb, target: t, text: None, expect: None, extra })
        }
        "open" | "launch" | "switch" => {
            let name = quoted(args.first()).unwrap_or_else(|| rest_text().trim_start_matches("to ").to_owned());
            Ok(Line::Act { verb: "open".into(), target: None, text: Some(name), expect: None, extra: vec![] })
        }
        "quit" => {
            let name = quoted(args.first()).unwrap_or_else(rest_text);
            if name.trim().is_empty() { return Err("Use: quit \"App\"".into()); }
            Ok(Line::Act { verb, target: None, text: Some(name), expect: None, extra: vec![] })
        }
        "goto" | "open_url" | "go_to" => {
            let url = match args.first() {
                Some(Tok::Word(w) | Tok::Quoted(w)) => w.clone(),
                None => return Err("Use: goto \"https://site.com\" [in \"Browser\"]".into()),
            };
            let app = match &args[1..] {
                [] => None,
                [Tok::Word(w), rest @ ..] if w.eq_ignore_ascii_case("in") && !rest.is_empty() => Some(
                    rest.iter().map(|t| match t { Tok::Word(w) | Tok::Quoted(w) => w.as_str() }).collect::<Vec<_>>().join(" "),
                ),
                _ => return Err("Use: goto \"https://site.com\" [in \"Browser\"]".into()),
            };
            Ok(Line::Act { verb: "goto".into(), target: None, text: Some(url), expect: None, extra: app.into_iter().collect() })
        }
        "find" => {
            let text = quoted(args.first()).unwrap_or_else(rest_text);
            if text.trim().is_empty() { return Err("Use: find \"text\"".into()); }
            Ok(Line::Act { verb, target: None, text: Some(text), expect: None, extra: vec![] })
        }
        // Until something new comes, however long that takes: the loop does that, see `Session::news`.
        "wait" if fresh(&args.iter().map(|t| match t { Tok::Word(w) | Tok::Quoted(w) => w.as_str() }).collect::<Vec<_>>().join(" ")) => Ok(Line::Act { verb: "news".into(), target: None, text: None, expect: None, extra: vec![] }),
        "wait" | "sleep" if matches!(args.first(), Some(Tok::Word(w)) if seconds(w).is_some()) => {
            let Some(Tok::Word(w)) = args.first() else { unreachable!() };
            Ok(Line::Act { verb: "sleep".into(), target: None, text: None, expect: None, extra: vec![seconds(w).unwrap_or(0.).to_string()] })
        }
        "wait" => {
            let text = quoted(args.first()).ok_or("Use: wait \"text\" or wait 2")?;
            let extra = args[1..].iter().filter_map(|t| match t {
                Tok::Word(w) => Some(w.clone()),
                _ => None,
            }).collect();
            Ok(Line::Act { verb, target: None, text: Some(text), expect: None, extra })
        }
        "sketch" => {
            let shapes = args.iter().filter_map(|t| if let Tok::Quoted(q) = t { Some(q.as_str()) } else { None }).collect::<Vec<_>>().join("; ");
            // Only its four numbers count: a colour that slipped out of the text does not cost the picture.
            let mut extra: Vec<String> = args.iter().filter_map(|t| if let Tok::Word(w) = t { Some(w) } else { None }).flat_map(|w| w.split(',')).map(|w| w.trim_matches(['(', ')']))
                .filter_map(|w| w.parse::<f64>().ok()).map(|n| if (0. ..10000.).contains(&n) { Some((n.round() as u32).to_string()) } else { None }).collect::<Option<_>>().ok_or("Use: sketch x y w h \"shapes\", with the box in pixels of the last screenshot")?;
            extra.truncate(4);
            // "sketch 64 40 672 376 "done"" is the end of a picture, and no shape.
            if matches!(shapes.trim().trim_end_matches('.').to_lowercase().as_str(), "done" | "nothing" | "finished") { return Ok(Line::Done(String::new())); }
            if extra.len() != 4 || shapes.trim().is_empty() { return Err("Use: sketch x y w h \"shapes\", with the box in pixels of the last screenshot".into()); }
            Ok(Line::Act { verb, target: None, text: Some(shapes), expect: None, extra })
        }
        "copytype" => Ok(Line::Act { verb, target: None, text: None, expect: None, extra: vec![] }),
        // Some words, or the numbers of what was found: web 2, web 1 3.
        "web" => {
            let what = args.iter().map(|t| match t { Tok::Word(w) | Tok::Quoted(w) => w.as_str() }).collect::<Vec<_>>().join(" ");
            if what.trim().is_empty() { return Err("Use: web \"a few words\"".into()); }
            Ok(Line::Act { verb, target: None, text: Some(what), expect: None, extra: vec![] })
        }
        // Its name, or the way to it: menu "File" > "Export as PDF" is one too.
        "menu" => {
            // Or that of one thing on the screen: menu 31 "Delete message", menu "budget.xlsx" "Rename".
            let args = &args[..args.iter().position(|t| matches!(t, Tok::Word(w) if w == "expect")).unwrap_or(args.len())];
            let (of, args) = match args {
                [at @ Tok::Word(_), rest @ ..] if !rest.is_empty() && target(at).is_some() => (target(at), rest),
                [at @ Tok::Quoted(_), Tok::Quoted(_)] => (target(at), &args[1..]),
                _ => (None, args),
            };
            let name = args.iter().map(|t| match t { Tok::Word(w) | Tok::Quoted(w) => w.as_str() }).collect::<Vec<_>>().join(" ");
            let name = name.trim_start_matches(['>', ' ']).to_string();
            if name.trim().is_empty() || name.chars().count() > 200 { return Err("Use: menu \"Export as PDF\", or menu <id> \"Delete message\"".into()); }
            Ok(Line::Act { verb, target: of, text: Some(name), expect: None, extra: vec![] })
        }
        // A row at a time may stand in one text, or as texts one after the other.
        "cell" => match args {
            [Tok::Word(at) | Tok::Quoted(at), more @ ..] if !more.is_empty() && crate::engine::session::is_cell(at) => {
                let texts: Vec<&str> = more.iter().map(|t| match t { Tok::Word(w) | Tok::Quoted(w) => w.as_str() }).collect();
                let one = more.iter().all(|t| matches!(t, Tok::Quoted(_)));
                Ok(Line::Act { verb, target: None, text: Some(texts.join(if one { "\t" } else { " " })), expect: None, extra: vec![at.clone()] })
            }
            _ => Err("Use: cell D8 \"text\"".into()),
        },
        // `play "music"` is no command: that is a button of the page.
        "play" if args.is_empty() => Ok(Line::Act { verb, target: None, text: None, expect: None, extra: vec![] }),
        "play" => Err("Use play alone, when a game is in front. To play a song or a video, click it.".into()),
        "look" | "screenshot" => Ok(Line::Act { verb: "look".into(), target: None, text: None, expect: None, extra: vec![] }),
        "click_at" | "clickat" | "tap" | "double_click_at" | "right_click_at" | "hover_at" | "drag_at" => {
            let verb = Gesture::parse(&verb).map(|k| k.op(true)).unwrap_or("click_at");
            let nums: Vec<String> = args
                .iter()
                .filter_map(|t| match t {
                    Tok::Word(w) if verb == "drag_at" && w == "to" => None,
                    Tok::Word(w) => Some(w.trim_matches([',', '(', ')']).to_owned()),
                    _ => None,
                })
                .flat_map(|w| w.split(',').map(str::to_owned).collect::<Vec<_>>())
                .filter(|w| !w.is_empty())
                .collect();
            if nums.len() != if verb == "drag_at" { 4 } else { 2 } {
                return Err(format!("Wrong number of coordinates for {verb}"));
            }
            let ok = |n: &str| n.parse::<f64>().ok().filter(|f| *f >= 0. && *f < 10000.).map(|f| (f.round() as u32).to_string());
            let extra = nums.iter().map(|n| ok(n)).collect::<Option<Vec<_>>>().ok_or("Invalid pixel coordinates")?;
            Ok(Line::Act { verb: verb.into(), target: None, text: quoted(args.iter().find(|t| matches!(t, Tok::Quoted(_)))), expect: None, extra })
        }
        _ => Err(format!("Unknown command {verb:?}. Use click, double_click, right_click, hover, drag, fill, type, key, scroll, focus, open, wait, look, click_at, say, done or ask.")),
    }
}

impl Line {
    /// The command word of a step, "" for the rest.
    pub fn verb(&self) -> &str { if let Line::Act { verb, .. } = self { verb } else { "" } }
    /// Turn into an engine step, resolving labels with `find`.
    pub fn step(&self, find: &dyn Fn(&str, bool) -> Result<usize, String>) -> Result<Step, String> {
        let Line::Act { verb, target, text, expect, extra } = self else {
            return Err("Not an action".into());
        };
        let id = |edit: bool| -> Result<usize, String> {
            match target {
                Some(Target::Id(n)) => Ok(*n),
                Some(Target::Label(l)) => find(l, edit),
                None => Err(format!("{verb} needs a target")),
            }
        };
        let opt_id = |edit: bool| target.as_ref().map(|_| id(edit)).transpose();
        let text = text.clone().unwrap_or_default();
        Ok(match verb.as_str() {
            "numbers" => Step::Numbers,
            "draw" => {
                let at = |i: usize| -> Result<Option<crate::engine::session::Anchor>, String> {
                    match extra.get(i).map(String::as_str).unwrap_or_default() {
                        "" => Ok(None),
                        s => crate::engine::session::Anchor::parse(s).map(Some).ok_or(format!("{s:?} is not an element id or a percent point like 30,40")),
                    }
                };
                Step::Draw {
                    shape: crate::engine::session::draw::shape_name(extra.first().map(String::as_str).unwrap_or("box"))?,
                    a: at(1)?, b: at(2)?, text,
                    color: extra.get(3).filter(|c| !c.is_empty()).cloned(),
                }
            }
            "select_number" => Step::Select(id(false)?),
            "point" => Step::Point { id: id(false)?, text },
            "zoom" => Step::Zoom(id(false)?),
            "zoom_at" => {
                let n = |i: usize| extra.get(i).and_then(|s| s.parse().ok()).ok_or("Invalid zoom coordinate");
                Step::ZoomAt([n(0)?, n(1)?, n(2)?, n(3)?])
            }
            "hold" | "release" => Step::Hold { down: verb == "hold", key: (!text.is_empty()).then_some(text), id: opt_id(false)? },
            "double_click" | "right_click" | "hover" | "drag" => Step::Gesture {
                kind: Gesture::parse(verb).unwrap(), id: id(false)?,
                to: if verb == "drag" { Some(extra.first().and_then(|n| n.parse().ok()).ok_or("Missing drop id")?) } else { None },
            },
            "double_click_at" | "right_click_at" | "hover_at" | "drag_at" => {
                let n = |i: usize| extra.get(i).and_then(|n| n.parse().ok()).ok_or("Missing coordinate");
                Step::GestureAt {
                    kind: Gesture::parse(verb).unwrap(), at: (n(0)?, n(1)?), label: text,
                    to: if verb == "drag_at" { Some((n(2)?, n(3)?)) } else { None },
                }
            }
            "click" => Step::Click { id: id(false)?, expect: expect.clone() },
            "focus" => Step::Focus { id: id(true)? },
            "fill" => Step::Fill { id: id(true)?, text },
            "type" => Step::Type { id: opt_id(true)?, text },
            "key" => Step::Key { keys: text },
            "scroll" => Step::Scroll {
                id: opt_id(false)?,
                down: !extra.iter().any(|w| w == "up"),
                pages: extra.iter().find_map(|w| w.parse().ok()).unwrap_or(1u8).min(10),
            },
            "open" => Step::Open { app: text },
            "quit" => Step::Quit { app: text },
            "goto" => {
                let app = extra.first().cloned();
                if app.as_ref().is_some_and(|a| a.len() > 80 || a.chars().any(|c| c.is_control() || "/\\\"'`$;&|<>".contains(c))) {
                    return Err("Give a plain browser name".into());
                }
                Step::Goto { url: crate::net::navigation::target(&text)?.url, app }
            }
            "find" => Step::Find { text },
            "sleep" => Step::Pause { secs: extra.first().and_then(|w| w.parse().ok()).unwrap_or(1.0f64).clamp(0., 10.) },
            // The loop of a task does that itself: it asks no model as long as nothing comes.
            "news" => return Err("wait new works only within a task that Openfall runs itself. Here, look again with look, or wait \"text\" for what you expect".into()),
            "wait" => Step::Wait {
                absent: extra.iter().any(|w| w == "gone" || w == "absent"),
                // Steps already wait for the screen to settle; a wait is a short extra check.
                secs: extra.iter().find_map(|w| w.trim_end_matches('s').parse().ok()).unwrap_or(3.0f64).clamp(0., 15.),
                text,
            },
            "look" => Step::Look,
            "copytype" => Step::CopyType,
            "menu" => {
                // These stand in the bar of every app, and `menu "File" "Save"` is the way to a command there.
                const BAR: &[&str] = &["file", "edit", "view", "insert", "format", "window", "help", "tools", "history", "bookmarks", "arrange", "image", "layer", "go"];
                match target {
                    Some(Target::Label(l)) if !BAR.contains(&l.trim().to_lowercase().as_str()) => match find(l, false) {
                        Err(e) if !e.starts_with("No control named") => return Err(e),
                        found => Step::Menu { name: if found.is_ok() { text } else { format!("{l} > {text}") }, id: found.ok() },
                    },
                    Some(Target::Label(l)) => Step::Menu { id: None, name: format!("{l} > {text}") },
                    _ => Step::Menu { id: opt_id(false)?, name: text },
                }
            }
            "run" => Step::Run { line: text },
            "web" => Step::Web { what: text },
            "tool_info" => {
                let Some(Target::Label(t)) = target else { return Err("Use: tool_info <server>/<tool>".into()); };
                Step::ToolInfo { target: t.clone() }
            }
            "tool" => {
                let Some(Target::Label(t)) = target else { return Err("Use: tool <server>/<tool> {\"arg\":\"value\"}".into()); };
                let args: serde_json::Value = if text.trim().is_empty() {
                    serde_json::json!({})
                } else {
                    serde_json::from_str(&text).map_err(|_| "tool arguments must be valid JSON".to_string())?
                };
                if !args.is_object() {
                    return Err("tool arguments must be a JSON object".into());
                }
                Step::ToolCall { target: t.clone(), args }
            }
            "cell" => Step::Cell { at: extra.first().cloned().ok_or("Which cell?")?, text },
            "edit_range" | "select_range" => Step::TextRange { edit: verb == "edit_range" },
            "sketch" => {
                let n = |i: usize| extra.get(i).and_then(|s| s.parse().ok()).ok_or("sketch needs x y w h");
                Step::Sketch { area: [n(0)?, n(1)?, n(2)?, n(3)?], shapes: text }
            }
            "click_at" => Step::ClickAt {
                x: extra.first().and_then(|w| w.parse().ok()).ok_or("click_at needs x")?,
                y: extra.get(1).and_then(|w| w.parse().ok()).ok_or("click_at needs y")?,
                label: text,
            },
            _ => return Err(format!("Unknown command {verb}")),
        })
    }
}

/// Split a growing stream into complete lines, keeping the unfinished tail. A text that goes over
/// several lines, as in a poem or an answer in points, is one line with its breaks written as `\n`.
#[derive(Default)]
pub struct Splitter {
    buf: String,
}
/// The call of a tool, in words, that says nothing which could be done.
pub fn unreadable(text: &str) -> bool { matches!(calls::read(text, true), Some(Some(all)) if all.iter().any(|l| l.starts_with("invalid_call"))) }
/// Does the text of this `done "…`, `ask "…`, `say "…`, `fill 4 "…` or `type "…` go on in the next line?
fn goes_on(line: &str) -> bool {
    let line = line.trim_start_matches(['-', '*', '>', ' ']);
    let Some((verb, rest)) = line.split_once(' ') else { return false };
    let text = match verb.to_lowercase().as_str() {
        "done" | "ask" | "say" | "run" | "web" => rest.trim_start(),
        "cell" => rest.trim_start().split_once(' ').map_or("", |(_, t)| t.trim_start()),
        "fill" | "type" => rest.trim_start().trim_start_matches(|c: char| c == '#' || c.is_ascii_digit()).trim_start(),
        _ => return false,
    };
    let mut escaped = false;
    let quotes = text.chars().filter(|&c| { let quote = c == '"' && !escaped; escaped = c == '\\' && !escaped; quote }).count();
    // An even number of quotes closes what was opened, and so does one at the end of the line.
    text.starts_with('"') && quotes % 2 == 1 && !(quotes > 1 && text.trim_end().ends_with('"'))
}
/// Some models write their commands as the call of a tool, in words: act(commands=["click 3", "play"]), or as a piece of
/// JSON, or between tags. The commands that are in such a line; None for a line that is none of that.
pub fn unwrapped(line: &str) -> Option<Vec<String>> {
    let plain = line.replace("｜DSML｜ ", "").replace("｜DSML｜", "");
    let t = plain.trim();
    let low = t.to_lowercase();
    let bare = low.trim_matches(|c: char| "()[]{},:=\"' ".contains(c));
    if t.is_empty() || matches!(parse_line(t), Parsed::Line(Ok(_))) { return None; }
    if bare.is_empty() || matches!(bare, "act" | "commands" | "act(commands" | "parameters" | "arguments") { return Some(vec![]); }
    // Tags around it.
    if t.starts_with('<') {
        let Some(end) = t.find('>') else { return None };
        let name = low[1..end].trim_start_matches('/');
        if !["param", "function", "invoke", "tool", "calls", "antml", "commands", "act", "json"].iter().any(|k| name.starts_with(k)) { return None; }
        let rest = t[end + 1..].trim();
        let rest = rest.rfind("</").map_or(rest, |i| rest[..i].trim());
        return Some(if rest.is_empty() { vec![] } else { unwrapped(rest).unwrap_or_else(|| vec![rest.into()]) });
    }
    if let Some(i) = low.find("</").filter(|_| low.ends_with('>')) { return Some(vec![t[..i].trim().to_string()]); }
    let texts = |v: &serde_json::Value| -> Vec<String> { match v {
        serde_json::Value::String(s) => s.lines().map(str::to_string).collect(),
        serde_json::Value::Array(a) => a.iter().filter_map(|v| v.as_str()).flat_map(str::lines).map(str::to_string).collect(),
        _ => vec![],
    } };
    let first = |s: &str| serde_json::Deserializer::from_str(s).into_iter::<serde_json::Value>().next().and_then(|v| v.ok());
    // Everything in one line, or the first line of a list.
    if let Some(i) = low.find("commands").filter(|i| low[..*i].chars().all(|c| "act({\"' _.:\u{60}".contains(c))) {
        let after = t[i + 8..].trim_start_matches(['"', '\'', '`']).trim_start();
        if let Some(v) = after.strip_prefix([':', '=']).and_then(|r| first(r.trim_start())) { return Some(texts(&v)); }
        return None;
    }
    // One of them on a line of its own.
    if t.starts_with('"') {
        let v = first(t)?;
        let all = texts(&v);
        let rest = t.trim_end_matches(|c: char| "],})".contains(c) || c.is_whitespace());
        return (rest.ends_with('"') && !all.is_empty() && all.iter().all(|l| matches!(parse_line(l), Parsed::Line(Ok(_))))).then_some(all);
    }
    None
}
impl Splitter {
    pub fn push(&mut self, chunk: &str) -> Vec<String> {
        self.buf.push_str(chunk);
        let mut out = vec![];
        let mut from = 0;
        while let Some(i) = self.buf[from..].find('\n').map(|i| from + i) {
            if let Some(calls) = calls::read(&self.buf[..i], false) {
                let Some(lines) = calls else { from = i + 1; continue };
                out.extend(lines);
                self.buf.drain(..=i);
                from = 0;
                continue;
            }
            if goes_on(&self.buf[..i]) {
                self.buf.replace_range(i..=i, "\\n");
                from = i + 2;
                continue;
            }
            match unwrapped(&self.buf[..i]) { Some(all) => out.extend(all), None => out.push(self.buf[..i].to_owned()) }
            self.buf.drain(..=i);
            from = 0;
        }
        out
    }
    pub fn finish(&mut self) -> Option<String> {
        let mut rest = std::mem::take(&mut self.buf);
        if let Some(Some(lines)) = calls::read(&rest, true) { return Some(lines.join("\n")); }
        // The reply ended in the middle of its last text: that is all of it.
        if goes_on(&rest) && ["done", "ask", "say"].iter().any(|v| rest.trim_start_matches(['-', '*', '>', ' ']).to_lowercase().starts_with(v)) { rest.push('"'); }
        if let Some(all) = unwrapped(&rest) { rest = all.join("\n"); }
        (!rest.trim().is_empty()).then_some(rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn step(s: &str) -> Step {
        let line = parse(s).unwrap().unwrap();
        line.step(&|l, _| if l == "Save" { Ok(2) } else { Err("no".into()) }).unwrap()
    }
    #[test]
    fn commands_written_as_the_call_of_a_tool_are_found() {
        let of = |s: &str| { let mut p = Splitter::default(); let mut all = p.push(s); all.extend(p.finish().iter().flat_map(|l| l.lines()).map(str::to_string)); all };
        let want = ["fill 2 \"Guesty\"", "click 4", "play"];
        for wrapped in ["act(commands=[\"fill 2 \\\"Guesty\\\"\", \"click 4\", \"play\"])", "act\ncommands:\nfill 2 \"Guesty\"\nclick 4\nplay", "<parametersjson\n{\"commands\": [\"fill 2 \\\"Guesty\\\"\", \"click 4\", \"play\"]}\n</parametersjson>",
            "{\n  \"commands\": [\n    \"fill 2 \\\"Guesty\\\"\",\n    \"click 4\",\n    \"play\"\n  ]\n}", "{\"commands\": \"fill 2 \\\"Guesty\\\"\\nclick 4\\nplay\"}", "act(commands=\"fill 2 \\\"Guesty\\\"\\nclick 4\\nplay\")",
            "<invoke name=\"act\">\n<parameter name=\"commands\">fill 2 \"Guesty\"\nclick 4\nplay</parameter>\n</invoke>", "fill 2 \"Guesty\"\nclick 4\nplay"] {
            let got: Vec<String> = of(wrapped).into_iter().filter(|l| !l.starts_with("<parametersjson")).collect();
            assert_eq!(got, want, "{wrapped}");
        }
        for plain in ["done \"The act (commands) is over\"", "say \"act\"", "The commands of this app are gone.", "type \"{\\\"commands\\\": 1}\"", "\"Yes\" is what it says", "run \"echo [a]\"", "x < 3 and y > 4"] { assert_eq!(of(plain), [plain]); }
    }
    #[test]
    fn lines_for_the_shell_stay_as_they_are() {
        let line = |s: &str| if let Step::Run { line } = step(s) { line } else { panic!("{s}") };
        for (said, meant) in [("run \"df -h /\"", "df -h /"), ("run df -h /", "df -h /"), ("Run du -sh ~/Downloads/* | sort -h | tail -5", "du -sh ~/Downloads/* | sort -h | tail -5"),
            ("run \"wc -w \\\"$HOME/My Essay.txt\\\"\"", "wc -w \"$HOME/My Essay.txt\""), ("run \"wc -w \"$HOME/My Essay.txt\"\"", "wc -w \"$HOME/My Essay.txt\""),
            ("run if [ -d ~/x ]; then ls ~/x; fi", "if [ -d ~/x ]; then ls ~/x; fi"), ("run \"ls ~\" # what is there", "ls ~"), ("run \"cd ~/Desktop\\nls\"", "cd ~/Desktop\nls"),
            ("run mdfind \"kind:pdf\" | head -3", "mdfind \"kind:pdf\" | head -3"), ("- run ls 'a [1].txt'", "ls 'a [1].txt'")] { assert_eq!(line(said), meant, "{said}"); }
        for l in ["run \"df -h / /System\"</｜DSML｜ parameter>", "run df -h / /System</｜DSML｜ parameter>", "run \"df -h / /System\"</parameter>"] { assert!(matches!(parse_line(l), Parsed::Line(Ok(Line::Act { text: Some(t), .. })) if t == "df -h / /System"), "{l}"); }
        for prose in ["Run the search again and pick the first one.", "run it", "Running late", "run"] { assert!(!matches!(parse_line(prose), Parsed::Line(Ok(_))), "{prose}"); }
        let mut s = Splitter::default();
        assert_eq!(s.push("run \"for f in ~/Desktop/*; do\necho x\ndone\"\ndone \"ok\"\n"), ["run \"for f in ~/Desktop/*; do\\necho x\\ndone\"", "done \"ok\""]);
    }
    #[test]
    fn gestures() {
        for (verb, kind) in [("double_click", Gesture::DoubleClick), ("right_click", Gesture::RightClick), ("hover", Gesture::Hover)] {
            assert_eq!(step(&format!("{verb} #12")), Step::Gesture { kind, id: 12, to: None });
            assert_eq!(step(&format!("{verb}_at 3 4")), Step::GestureAt { kind, at: (3, 4), to: None, label: String::new() });
        }
        assert_eq!(step("drag #12 to #30"), Step::from_json(&serde_json::json!({"op":"drag","id":12,"to":30})).unwrap());
        assert_eq!(step("drag_at 3 4 to 5 6"), Step::GestureAt { kind: Gesture::Drag, at: (3, 4), to: Some((5, 6)), label: String::new() });
        for bad in ["drag #12", "drag #12 #30", "drag_at 1 2", "drag_at 1 2 to -3 4"] {
            assert!(parse(bad).unwrap().is_err());
        }
    }
    #[test]
    fn grammar() {
        assert_eq!(step("click 12"), Step::Click { id: 12, expect: None });
        assert_eq!(step("click #12 expect \"Sent\""), Step::Click { id: 12, expect: Some("Sent".into()) });
        assert_eq!(step("click \"Save\""), Step::Click { id: 2, expect: None });
        assert_eq!(step("fill 4 \"Paris \\\"centre\\\"\""), Step::Fill { id: 4, text: "Paris \"centre\"".into() });
        assert!(matches!(step("fill B7 \"=SUM(B2:B5)\""), Step::Cell { at, text } if at == "B7" && text == "=SUM(B2:B5)"));
        assert_eq!(step("type \"hi\\n\""), Step::Type { id: None, text: "hi\n".into() });
        assert_eq!(step("key cmd+shift+t"), Step::Key { keys: "cmd+shift+t".into() });
        assert_eq!(step("scroll down 3"), Step::Scroll { id: None, down: true, pages: 3 });
        assert_eq!(step("scroll 9 up"), Step::Scroll { id: Some(9), down: false, pages: 1 });
        assert_eq!(step("open \"Google Chrome\""), Step::Open { app: "Google Chrome".into() });
        assert_eq!(step("open Safari"), Step::Open { app: "Safari".into() });
        assert_eq!(step("quit \"Google Chrome\""), Step::Quit { app: "Google Chrome".into() });
        assert_eq!(step("quit Notes"), Step::Quit { app: "Notes".into() });
        assert_eq!(step("wait \"Done\" gone 3s"), Step::Wait { text: "Done".into(), absent: true, secs: 3. });
        for (said, text) in [("done \"ok\"", "ok"), ("done ok then", "ok then"), ("done \"ok\" (verified)", "ok"), ("done \"The 27\" screen costs ₹900\"", "The 27\" screen costs ₹900"), ("done \"a \\\"b\\\"\\nc\"", "a \"b\"\nc"),
            ("done \"Best is \"Pen A\" at ₹9\"", "Best is \"Pen A\" at ₹9"), ("done \"cut", "cut"), ("done", ""), ("Done \"\"", ""),
            // Only the first words are in quotes, and all of it is the answer.
            ("done \"Good morning\" in Spanish is “Buenos días.” ☀️", "\"Good morning\" in Spanish is “Buenos días.” ☀️"),
            ("done \"Good night\" in French is \"bonne nuit\"", "\"Good night\" in French is \"bonne nuit\""),
            ("done \"How are you?\" in Hindi is \"Aap kaise hain?\" 🙂", "\"How are you?\" in Hindi is \"Aap kaise hain?\" 🙂"),
            ("done \"Good morning\" को हिंदी में सुप्रभात", "\"Good morning\" को हिंदी में सुप्रभात"),
            ("done \"Carpe diem\" — seize the day", "\"Carpe diem\" — seize the day"), ("done \"おはよう\" (ohayō)", "\"おはよう\" (ohayō)"),
            ("done \"The 27\" and 24\" ones are in\"", "The 27\" and 24\" ones are in"), ("done \"He said \"hi\"", "He said \"hi\""), ("done \"\"Pen A\" is best\"", "\"Pen A\" is best"),
            ("done \"日本語で\"こんにちは\"です\"", "日本語で\"こんにちは\"です"), ("done \"Best is \"Pen A\" [1]\" (verified)", "Best is \"Pen A\" [1]"),
            // What the model adds for itself is no part of it.
            ("done \"Notes is open.\" The task is complete.", "Notes is open."), ("done \"Notes is open\" 👍", "Notes is open 👍"), ("done \"ok\".", "ok"), ("done \"ok\" expect \"Notes\"", "ok"), ("done \"ok\" # all there", "ok")] {
            assert_eq!(parse(said).unwrap().unwrap(), Line::Done(text.into()), "{said}");
        }
        // Signs that are for a page, and those that belong to what is said.
        for (said, text) in [("In French, “thank you” is **merci**. 😊", "In French, “thank you” is merci. 😊"), ("is **आप कैसे हैं?** (*aap kaise hain?*) 🙂", "is आप कैसे हैं? (aap kaise hain?) 🙂"), ("**धन्यवाद्** it is", "धन्यवाद् it is"), ("Run `ls -a` there", "Run ls -a there"),
            ("5 * 3 * 2 = 30", "5 * 3 * 2 = 30"), ("2*3*4", "2*3*4"), ("2**3 is 8 and 3**2 is 9", "2**3 is 8 and 3**2 is 9"), ("moved all *.txt and *.md files", "moved all *.txt and *.md files"), ("a 4* hotel and a 5* one", "a 4* hotel and a 5* one"), ("my_file_name is there", "my_file_name is there"),
            ("## Steps\n- one\n* two\n#3 stays", "Steps\n• one\n• two\n#3 stays"), ("From [Apple](https://apple.com/in) and [BBC](https://bbc.com).", "From Apple and BBC."), ("see [1] below", "see [1] below")] {
            assert_eq!(unmarked(said), text);
            assert_eq!(parse(&format!("done {}", serde_json::json!(said))).unwrap().unwrap(), Line::Done(text.into()));
        }
        // The same in what is typed, where a text cut short would go unnoticed.
        for (said, text) in [("fill 4 \"She said \"hi\" to me\"", "She said \"hi\" to me"), ("fill 4 \"27\" monitor\"", "27\" monitor"), ("fill 4 \"\"Quoted\" at the start\"", "\"Quoted\" at the start"),
            ("fill 4 \"a \\\"b\\\" c\"", "a \"b\" c"), ("fill 4 \"Paris\" expect \"Paris\"", "Paris"), ("fill 4 \"\"", "")] { assert_eq!(step(said), Step::Fill { id: 4, text: text.into() }, "{said}"); }
        assert_eq!(step("type \"the \"best\" one\\n\""), Step::Type { id: None, text: "the \"best\" one\n".into() });
        assert_eq!(step("click \"Save\" expect \"Saved\""), Step::Click { id: 2, expect: Some("Saved".into()) });
        for (said, texts) in [("cell A1 \"a\" \"b\" \"c\"", "a\tb\tc"), ("cell A1 \"\" \"b\"", "\tb"), ("cell A1 \"5\" pipe\"", "5\" pipe")] { assert!(matches!(step(said), Step::Cell { text, .. } if text == texts), "{said}"); }
        assert!(parse("```").is_none());
        assert!(parse("rm -rf /").unwrap().is_err());
        assert!(parse("click").unwrap().is_err());
        assert!(parse("fill 4").unwrap().is_err());
        assert_eq!(step("click 2 [expect \"Saved\"]"), Step::Click { id: 2, expect: Some("Saved".into()) });
        assert_eq!(step("look"), Step::Look);
        use crate::engine::session::Anchor;
        assert_eq!(step("draw arrow #12 to #30 \"here\" color red"), Step::Draw { shape: "arrow".into(), a: Some(Anchor::Id(12)), b: Some(Anchor::Id(30)), text: "here".into(), color: Some("red".into()) });
        assert_eq!(step("draw circle 50,40 green"), Step::Draw { shape: "ellipse".into(), a: Some(Anchor::Pct(50., 40.)), b: None, text: String::new(), color: Some("green".into()) });
        assert_eq!(step("draw clear"), Step::Draw { shape: "clear".into(), a: None, b: None, text: String::new(), color: None });
        assert!(parse("draw star #1").unwrap().unwrap().step(&|_, _| Ok(1)).is_err());
        assert_eq!(step("click_at 412 230 \"Play\""), Step::ClickAt { x: 412, y: 230, label: "Play".into() });
        assert_eq!(step("click_at (12, 30.6)"), Step::ClickAt { x: 12, y: 31, label: String::new() });
        assert!(parse("click_at 12").unwrap().is_err());
        assert!(parse("click_at -4 9").unwrap().is_err());
    }
    #[test]
    fn web_find_wait_and_prose() {
        assert_eq!(step("goto \"https://Rust-Lang.org/learn\""), Step::Goto { url: "https://rust-lang.org/learn".into(), app: None });
        assert_eq!(step("goto swiggy in \"Google Chrome\""), Step::Goto { url: "https://swiggy.com/".into(), app: Some("Google Chrome".into()) });
        assert_eq!(step("open_url github.com in Brave Browser"), Step::Goto { url: "https://github.com/".into(), app: Some("Brave Browser".into()) });
        for bad in ["goto", "goto \"https://a.com\" with Chrome", "goto \"http://a.com\"", "goto \"javascript:1\"", "goto \"https://u@a.com\"", "goto a.com in \"x;y\""] {
            let line = parse(bad).unwrap();
            assert!(line.and_then(|l| l.step(&|_, _| Err("no".into()))).is_err(), "{bad}");
        }
        assert_eq!(step("find \"Total due\""), Step::Find { text: "Total due".into() });
        assert_eq!(step("find Total"), Step::Find { text: "Total".into() });
        assert!(parse("find").unwrap().is_err());
        assert_eq!(step("wait 2"), Step::Pause { secs: 2. });
        assert_eq!(step("wait 1500ms"), Step::Pause { secs: 1.5 });
        assert_eq!(step("wait 1.5s"), Step::Pause { secs: 1.5 });
        assert_eq!(step("wait 60"), Step::Pause { secs: 10. });
        assert_eq!(step("wait \"Done\" 3"), Step::Wait { text: "Done".into(), absent: false, secs: 3. });
        assert!(parse("wait").unwrap().is_err());
        assert!(matches!(parse_line("Now I will click the button"), Parsed::Prose(_)));
        assert!(matches!(parse_line("Sure! Here is the plan:"), Parsed::Prose(_)));
        assert!(parse("Now I will click").unwrap().is_err());
        assert!(matches!(parse_line(""), Parsed::Skip));
        assert!(matches!(parse_line("click"), Parsed::Line(Err(_))));
        for said in ["Open the form and write it there.", "Find the cheapest one, then add it to the cart", "Press the Add button and look at the cart", "Look at the results and pick one."] {
            assert!(matches!(parse_line(said), Parsed::Prose(_)) && crate::agent::guard::is_prose(said, &parse(said).unwrap().unwrap_err()), "{said}");
        }
        assert_eq!(step("open Google Chrome for Testing"), Step::Open { app: "Google Chrome for Testing".into() });
        assert_eq!(step("open \"The Unarchiver and Friends of it\""), Step::Open { app: "The Unarchiver and Friends of it".into() });
        assert_eq!(step("fill 4 \"see [1] below]\""), Step::Fill { id: 4, text: "see [1] below]".into() });
        assert_eq!(step("click [12]"), Step::Click { id: 12, expect: None });
        assert!(matches!(parse_line("GOTO a.com"), Parsed::Line(Ok(_))));
    }
    #[test]
    fn what_small_models_write_is_understood() {
        let at = |x, y, tx, ty| parse(&format!("drag_at {x} {y} to {tx} {ty}")).unwrap().unwrap();
        for line in ["drag 100 200 to 200 220", "drag (100, 200) to (200, 220)", "drag 100,200 to 200,220"] { assert_eq!(parse(line).unwrap().unwrap(), at(100, 200, 200, 220), "{line}"); }
        assert!(matches!(parse("drag #12 to #30").unwrap().unwrap(), Line::Act { verb, .. } if verb == "drag") && matches!(parse("drag 12 to 30").unwrap().unwrap(), Line::Act { verb, .. } if verb == "drag"));
        // Pieces of the marks around a call, after commands that are whole.
        let mut s = Splitter::default();
        assert_eq!(s.push("click 3\nfind \"invented\"</｜DSML｜ parameter>\n</｜DSML｜ invoke>\n</｜DSML｜ calls>\n"), ["click 3", "find \"invented\"</｜DSML｜ parameter>"]);
        assert!(matches!(parse("find \"invented\"</｜DSML｜ parameter>").unwrap().unwrap(), Line::Act { text: Some(t), .. } if t == "invented"));
        assert!(unreadable(r#"{"tool_calls":[{"arguments":"{}","name":"click"}]}"#) && !unreadable(r#"{"tool_calls":[{"arguments":"{\"id\":5}","name":"click"}]}"#));
    }
    #[test]
    fn splitter() {
        let mut s = Splitter::default();
        assert!(s.push("click 1").is_empty());
        assert_eq!(s.push("2\nfill 3 \"a\"\nty"), vec!["click 12", "fill 3 \"a\""]);
        assert_eq!(s.finish().as_deref(), Some("ty"));
        // A text over several lines is one line, however it arrives.
        assert_eq!(s.push("fill 4 \"Dear Ana,\n"), Vec::<String>::new());
        let all = s.push("see [1] below.\nSam\"\nclick 5\ndone \"Three things:\n- one\n- two\"\nclick 6\n");
        assert_eq!(all.iter().map(|l| parse(l).unwrap().unwrap()).collect::<Vec<_>>()[..3], [
            Line::Act { verb: "fill".into(), target: Some(Target::Id(4)), text: Some("Dear Ana,\nsee [1] below.\nSam".into()), expect: None, extra: vec![] },
            parse("click 5").unwrap().unwrap(), Line::Done("Three things:\n• one\n• two".into())]);
        assert_eq!(all.len(), 4);
        // Cut off in the middle, and quotes inside a text that has no quotes of its own.
        s.push("done \"One\nand tw");
        assert_eq!(parse(&s.finish().unwrap()).unwrap().unwrap(), Line::Done("One\nand tw".into()));
        assert_eq!(s.push("done A 27\" screen\nclick 6\n").len(), 2);
        assert_eq!(s.push("done \"A 27\" screen\"\nclick 6\n").len(), 2);
        assert_eq!(s.push("click 4\nfill 3 \"a \\\"b\\\" c\"\n").len(), 2);
    }
}
