use super::{Node, Result};
use crate::engine::session::{Approve, Gate, Op};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const STALE: &str = "The Android window or control changed. Observe again.";
const LOST: &str = "Android service disconnected.";
const BLOCK: &str = "Android blocked this window or action. Handle protected screens and permission prompts yourself.";

fn exchange(io: &mut std::io::BufReader<impl std::io::Read + Write>, request: Value) -> Result<Value> {
    use std::io::Read;
    let mut line = request.to_string();
    if line.len() > 65535 { return Err("Android request too large".into()); }
    line.push('\n');
    io.get_mut().write_all(line.as_bytes()).map_err(|_| LOST)?;
    let mut data = vec![];
    io.take(1024 * 1024).read_until(b'\n', &mut data).map_err(|_| LOST)?;
    if data.last() != Some(&b'\n') { return Err(LOST.into()); }
    let mut reply: Value = serde_json::from_slice(&data).map_err(|_| LOST)?;
    if reply["ok"] != true { return Err(match reply["error"].as_str() {
        Some("protected") => BLOCK,
        Some("locked") => "Unlock your phone to continue.",
        Some("unknown") => "Android could not verify window protection. Access blocked.",
        Some("secure") => "Android protects this secure window. Access blocked.",
        Some("stale") => STALE,
        Some("unavailable") => "No app can open that Android action. Try opening the app yourself.",
        Some("split") => "Android did not start split screen. Open Recent apps and use the app’s menu.",
        Some("clipboard") => "Select text in a readable field and copy it first.",
        Some("taken") => "You took over, so I let go of the controls",
        Some("service") => "Enable Openfall in Accessibility settings.",
        _ => "Android could not do that.",
    }.into()); }
    Ok(reply["data"].take())
}

fn yes() -> bool { true }

#[derive(Deserialize)]
struct Tree { window: i32, package: String, public: bool, #[serde(default = "yes")] clean: bool, nodes: Vec<Element>,
    #[serde(default)] above: usize, #[serde(default)] below: usize, #[serde(default = "yes")] complete: bool }

#[derive(Deserialize)]
struct Element {
    #[serde(default)] label: String,
    #[serde(default)] scroll: bool,
    id: String, role: String, name: String, value: String, bounds: [i32;4],
    enabled: bool, focused: bool, selected: bool, click: bool, edit: bool, sensitive: bool,
}

fn convert(tree: Tree, package: &str, window: i32) -> Result<(Vec<Node>, Vec<bool>, bool)> {
    if !tree.public || tree.package != package || tree.window != window || tree.nodes.len() > 9000 {
        return Err(BLOCK.into());
    }
    let mut keys = std::collections::HashSet::new();
    let (mut nodes, mut scroll, mut clean) = (vec![], vec![], tree.clean);
    for e in tree.nodes {
        let [x, y, r, b] = e.bounds.map(f64::from);
        if e.id.is_empty() || !keys.insert(e.id.clone()) || r <= x || b <= y {
            return Err(BLOCK.into());
        }
        let node = Node { key: format!("{window}/{}", e.id), role: e.role, name: e.name, value: e.value,
            rect: Some([x, y, r - x, b - y]), enabled: e.enabled, selected: e.selected, focused: e.focused,
            click: e.click, edit: e.edit, ..Node::default() };
        let hidden = e.sensitive || (node.edit && (node.name.trim().is_empty()
            || crate::engine::risk::secret(&node)
            || crate::engine::risk::secret(&Node::new("", "textfield", &split_words(&e.label), ""))));
        if hidden {
            clean = false;
            continue;
        }
        scroll.push(e.scroll);
        nodes.push(node);
    }
    if !clean && nodes.is_empty() {
        return Err(BLOCK.into());
    }
    Ok((nodes, scroll, clean))
}

fn split_words(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut prev = false;
    for c in s.chars() {
        if c.is_uppercase() && prev { out.push(' '); }
        out.push(c);
        prev = c.is_lowercase() || c.is_ascii_digit();
    }
    out
}

mod screen;
#[cfg(any(test, target_os = "android"))]
mod hands;
#[cfg(target_os = "android")]
pub(crate) fn pastes(key: &str) -> bool { screen::clipboard_key(key) == Some('v') }

pub(crate) fn from_app_env(ppid: u32, parent: Option<&str>, socket: Option<&str>, word: Option<&str>) -> bool {
    ppid > 1
        && parent.and_then(|p| p.parse::<u32>().ok()) == Some(ppid)
        && socket.is_some_and(|s| !s.is_empty() && s.len() <= 100)
        && word.is_some_and(|w| w.len() >= 32)
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn parse_fetch(v: &Value) -> Result<crate::net::fetch::Got> {
    let url = v["url"].as_str().ok_or("nobody answered")?;
    let body = v["body"].as_str().ok_or("nobody answered")?;
    let url = crate::net::navigation::normalize_url(url)?.url;
    Ok(crate::net::fetch::Got { url, body: body.to_owned() })
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn parse_idle(v: &Value) -> Option<std::time::Duration> {
    Some(std::time::Duration::from_millis(v.as_u64()?))
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn utf16_to_byte(text: &str, u16_off: usize) -> Option<usize> {
    let mut units = 0usize;
    for (idx, ch) in text.char_indices() {
        if units == u16_off { return Some(idx); }
        units += ch.len_utf16();
        if units > u16_off { return None; }
    }
    (units == u16_off).then_some(text.len())
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn byte_to_utf16(text: &str, byte_off: usize) -> Option<usize> {
    text.get(..byte_off).map(|s| s.encode_utf16().count())
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn parse_focused_text(v: &Value) -> Option<crate::engine::session::FocusedText> {
    if v.is_null() { return None; }
    if v["secure"].as_bool() == Some(true) {
        return Some(crate::engine::session::FocusedText {
            field: 0, text: String::new(), range: 0..0, secure: true, plain_edit: false,
        });
    }
    if v["editable"].as_bool() == Some(false) { return None; }
    let field = usize::try_from(v["field"].as_u64()?).ok().filter(|&f| f != 0)?;
    let text = v["text"].as_str()?.to_owned();
    let start_u16 = usize::try_from(v["start"].as_u64()?).ok()?;
    let end_u16 = usize::try_from(v["end"].as_u64()?).ok()?;
    if start_u16 > end_u16 { return None; }
    let start = utf16_to_byte(&text, start_u16)?;
    let end = utf16_to_byte(&text, end_u16)?;
    Some(crate::engine::session::FocusedText { field, text, range: start..end, secure: false, plain_edit: true })
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn focused_select_request(
    package: &str, window: i32, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>,
) -> Result<Value> {
    if before.secure { return Err("Never edit password fields.".into()); }
    if range.start > range.end || range.end > before.text.len() { return Err("Text range is out of bounds.".into()); }
    let start = byte_to_utf16(&before.text, range.start).ok_or("Text range is out of bounds.")?;
    let end = byte_to_utf16(&before.text, range.end).ok_or("Text range is out of bounds.")?;
    Ok(json!({
        "op": "focused_select", "package": package, "window": window,
        "field": before.field, "expected": before.text, "start": start, "end": end
    }))
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn focused_replace_request(
    package: &str, window: i32, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: &str,
) -> Result<Value> {
    if before.secure { return Err("Never edit password fields.".into()); }
    if range.start > range.end || range.end > before.text.len() { return Err("Text range is out of bounds.".into()); }
    let start = byte_to_utf16(&before.text, range.start).ok_or("Text range is out of bounds.")?;
    let end = byte_to_utf16(&before.text, range.end).ok_or("Text range is out of bounds.")?;
    Ok(json!({
        "op": "focused_replace", "package": package, "window": window,
        "field": before.field, "expected": before.text, "start": start, "end": end, "with": with
    }))
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn format_fact(fact: crate::platform::facts::Fact, data: &Value) -> Option<String> {
    use crate::platform::facts::Fact;
    match fact {
        Fact::Battery => {
            let pct = data["percent"].as_i64()?;
            (0..=100).contains(&pct).then(|| format!("Battery at {pct}%."))
        }
        Fact::Disk => {
            let kb = data["free_kb"].as_u64()?;
            Some(format!("{:.1} GiB free.", kb as f64 / 1048576.))
        }
        Fact::Memory => {
            let avail = data["avail_mb"].as_u64()?;
            let total = data["total_mb"].as_u64()?;
            (total > 0).then(|| format!("Memory: {avail} MiB free of {total} MiB."))
        }
        Fact::Clipboard => {
            if data["blocked"].as_bool() == Some(true) {
                return Some("Android only lets the app in front read the clipboard.".into());
            }
            let raw = data["text"].as_str()?;
            if raw.trim().is_empty() {
                return Some("No clipboard text.".into());
            }
            let scrubbed = crate::providers::redact::scrub(raw);
            let clean: String = scrubbed.split_whitespace().take(400).collect::<Vec<_>>().join(" ")
                .chars().filter(|c| !c.is_control()).take(400).collect();
            Some(format!("Clipboard text: {clean}"))
        }
    }
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn setting_reply(what: &str) -> String {
    match what.split_once(' ') {
        Some(("volume", "mute")) => "Muted the volume.".into(),
        Some(("volume", "unmute")) => "Unmuted the volume.".into(),
        Some(("volume", v)) if v.starts_with("up") => "Turned the volume up.".into(),
        Some(("volume", v)) if v.starts_with("down") => "Turned the volume down.".into(),
        Some(("volume", n)) => format!("Volume set to {n}%."),
        Some(("brightness", "up")) => "Brighter now ☀️".into(),
        Some(("brightness", "down")) => "Dimmed it 👍".into(),
        Some(("brightness", n)) => format!("Brightness set to {n}%."),
        Some(("torch", s)) => format!("Flashlight is {s}."),
        Some(("quiet", s)) => format!("Do Not Disturb is {s}."),
        Some(("dark", s)) => format!("Dark mode is {s}."),
        Some(("wifi", s)) => format!("Wi-Fi is {s}."),
        Some(("bluetooth", s)) => format!("Bluetooth is {s}."),
        Some(("rotate", s)) => format!("Auto-rotate is {s}."),
        Some(("ringer", "normal")) => "Ringing is on again 🔔".into(),
        Some(("ringer", s)) => format!("Your phone is on {s} 🤫"),
        Some(("screenshot", _)) => "Took a screenshot 📸".into(),
        Some(("lock", _)) => "Locked 🔒".into(),
        Some(("power", _)) => "Here is the power menu, tap what you want 👇".into(),
        Some(("media", "pause")) => "Paused ⏸️".into(),
        Some(("media", "play")) => "Playing again ▶️".into(),
        Some(("media", "next")) => "Next one ⏭️".into(),
        Some(("media", _)) => "Previous one ⏮️".into(),
        _ => "Updated the setting.".into(),
    }
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn run_setting(what: &str, gate: &dyn Gate, mut call: impl FnMut(Value) -> Result<Value>) -> Result<String> {
    let (key, value) = what.split_once(' ').ok_or("Could not change that setting.")?;
    gate.check()?;
    let mut res = call(json!({"op": "setting", "key": key, "value": value}))?;
    if let Some(right) = res["need_right"].as_str() {
        let prompt = match right {
            "write_settings" => "Allow Openfall to modify system settings so it can change this for you?",
            "dnd_access" => "Allow Openfall Do Not Disturb access so it can switch that for you?",
            _ => return Err("That setting needs a permission in Android Settings.".into()),
        };
        gate.confirm(prompt, "", prompt)?;
        gate.check()?;
        call(json!({"op": "setting_right", "right": right}))?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let mut granted = false;
        while std::time::Instant::now() < deadline {
            gate.check()?;
            if call(json!({"op": "setting_right_check", "right": right}))?.as_bool() == Some(true) {
                granted = true;
                break;
            }
            gate.sleep(std::time::Duration::from_millis(400))?;
        }
        if !granted {
            return Err("Permission was not enabled yet.".into());
        }
        let _ = call(json!({"op": "back"}));
        res = call(json!({"op": "setting", "key": key, "value": value}))?;
    }
    if res["silent"].as_bool() == Some(true) {
        return Ok(if value == "play" { "I found nothing to resume.".into() } else { "Nothing is playing right now.".into() });
    }
    if res["confirmed"].as_bool() == Some(false) {
        return Err("Could not confirm that setting.".into());
    }
    Ok(setting_reply(what))
}

#[cfg(any(test, target_os = "android"))]
pub(crate) fn selection_edit_wish(text: &str) -> bool {
    let low = text.trim().trim_end_matches(['.', '!', '?']).to_ascii_lowercase();
    let s = ["please ", "can you ", "could you ", "just "]
        .iter().fold(low.as_str(), |acc, p| acc.strip_prefix(p).unwrap_or(acc)).trim();
    if s.is_empty() || s.split_whitespace().count() > 12 { return false; }
    if [" and then ", " then ", " send ", " delete ", " email ", " message "].iter().any(|w| s.contains(w)) {
        return false;
    }
    matches!(s,
        "fix the spelling" | "fix spelling" | "fix the grammar" | "fix grammar"
        | "fix the typos" | "fix typos" | "proofread" | "proofread this" | "proofread it"
        | "rewrite this" | "rewrite it" | "rephrase this" | "rephrase it" | "reword this" | "reword it"
        | "shorten this" | "shorten it" | "polish this" | "polish it" | "clean this up" | "tighten this"
        | "summarize this" | "summarize it" | "summarise this" | "summarise it"
    ) || s.starts_with("make this ") || s.starts_with("make it ")
        || s.starts_with("rewrite this ") || s.starts_with("rewrite it ")
        || s.starts_with("translate this ") || s.starts_with("translate it ")
        || s.starts_with("fix the spelling ") || s.starts_with("fix the grammar ")
}

#[cfg(any(test, target_os = "android"))]
#[derive(Debug, PartialEq)]
pub(super) enum SelectedText {
    Editable(crate::engine::session::FocusedText),
    ReadOnly(String),
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn parse_selection(v: &Value) -> Option<SelectedText> {
    if v.is_null() || v["secure"].as_bool() == Some(true) { return None; }
    if v["editable"].as_bool() == Some(true) {
        let ft = parse_focused_text(v)?;
        return (!ft.range.is_empty()).then_some(SelectedText::Editable(ft));
    }
    let text = v["text"].as_str()?;
    let start_u16 = usize::try_from(v["start"].as_u64()?).ok()?;
    let end_u16 = usize::try_from(v["end"].as_u64()?).ok()?;
    if start_u16 >= end_u16 { return None; }
    let start = utf16_to_byte(text, start_u16)?;
    let end = utf16_to_byte(text, end_u16)?;
    let slice = text.get(start..end)?;
    (!slice.trim().is_empty()).then(|| SelectedText::ReadOnly(slice.to_owned()))
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn rewrite_prompt(request: &str, selected: &str) -> String {
    format!(
        "Edit the selected text according to the user's request. Reply with ONLY the replacement text, with no quotes, explanation, or markdown fences.\nRequest: {request}\nSelected text:\n{selected}"
    )
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn clean_rewrite(raw: &str, original: &str) -> Option<String> {
    let mut s = raw.trim();
    if let Some(inner) = s.strip_prefix("```").and_then(|t| t.strip_suffix("```")) {
        let inner = inner.split_once('\n').map_or(inner, |(_, rest)| rest);
        s = inner.trim();
    }
    for (open, close) in [('"', '"'), ('“', '”')] {
        if s.starts_with(open) && s.ends_with(close) && s.len() > open.len_utf8() + close.len_utf8()
            && !(original.starts_with(open) && original.ends_with(close)) {
            s = &s[open.len_utf8()..s.len() - close.len_utf8()];
        }
    }
    if s.is_empty() || s.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) { return None; }
    Some(s.to_owned())
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn apply_selection_edit(
    session: &mut crate::engine::session::Session,
    selected: SelectedText,
    request: &str,
    gate: &dyn Gate,
    model: &mut dyn crate::providers::Model,
) -> Result<crate::agent::Outcome> {
    match selected {
        SelectedText::Editable(ft) => {
            let slice = ft.text.get(ft.range.clone()).ok_or("Selection out of bounds.")?.to_owned();
            let raw = model.turn(&rewrite_prompt(request, &slice), gate, &mut |_| true)?;
            let rewritten = clean_rewrite(&raw, &slice).ok_or("Could not edit that selection.")?;
            let range = ft.range.clone();
            let proof = session.apply_text_range(ft, range, &rewritten, gate)?;
            if proof["verified"] != true {
                return Err("Could not verify the edited text.".into());
            }
            session.finish("Updated the selected text.");
            Ok(crate::agent::Outcome { message: "Updated the selected text.".into(), ok: true })
        }
        SelectedText::ReadOnly(slice) => {
            let raw = model.turn(&rewrite_prompt(request, &slice), gate, &mut |_| true)?;
            let rewritten = clean_rewrite(&raw, &slice).ok_or("Could not edit that selection.")?;
            if cfg!(target_os = "android") {
                eprintln!("\u{1}copy");
            }
            session.finish(&rewritten);
            Ok(crate::agent::Outcome { message: rewritten, ok: true })
        }
    }
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn ensure_resume_with(gate: &dyn Gate, mut call: impl FnMut(Value) -> Result<Value>) -> Result<()> {
    gate.check()?;
    let res = call(json!({"op": "resume_get"}))?;
    if res["need_pick"].as_bool() != Some(true) {
        return Ok(());
    }
    // The chooser is the question: it is closed with Back.
    let picked = call(json!({"op": "resume_pick"}))?;
    if picked["cancelled"].as_bool() == Some(true) || picked["path"].as_str().is_none() {
        return Err("No resume was chosen.".into());
    }
    Ok(())
}

#[cfg(any(test, target_os = "android"))]
pub(super) fn parse_resume_entry(v: &Value, stop: &dyn Fn() -> bool) -> Option<(std::path::PathBuf, String)> {
    let path = std::path::PathBuf::from(v["path"].as_str()?);
    if !path.is_file() { return None; }
    let text = crate::platform::resume::extract_text(&path, stop);
    Some((path, text))
}

#[cfg(target_os = "android")]
pub(crate) fn from_app() -> bool {
    let ppid = unsafe { libc::getppid() };
    let Ok(ppid) = u32::try_from(ppid) else { return false };
    let parent = std::env::var("OPENFALL_PARENT").ok();
    let socket = std::env::var("OPENFALL_SOCKET").ok();
    let word = std::env::var("OPENFALL_WORD").ok();
    from_app_env(ppid, parent.as_deref(), socket.as_deref(), word.as_deref())
}

#[cfg(target_os = "android")]
mod native;
#[cfg(target_os = "android")]
pub use native::*;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn window_and_state() {
        let item = json!({"id":"0.1","role":"textfield","name":"Topic","value":"Clouds",
            "bounds":[8,20,60,44],"enabled":true,"focused":true,"selected":false,
            "click":true,"edit":true,"sensitive":false});
        let mut tree = json!({"public":true,"window":7,"package":"ink","nodes":[item]});
        let read = |v: &Value| convert(serde_json::from_value(v.clone()).unwrap(), "ink", 7).map(|t| t.0);
        let n = read(&tree).unwrap().remove(0);
        assert_eq!(n.rect,Some([8.,20.,52.,24.]));
        assert!(n.focused && n.edit && n.enabled && n.click && !n.selected);
        assert_eq!((n.name,n.value,n.role),("Topic".into(),"Clouds".into(),"textfield".into()));
        for (field, bad) in [("public",json!(false)),("window",json!(8)),("package",json!("other"))] {
            let mut changed = tree.clone();
            changed[field] = bad;
            assert!(read(&changed).is_err());
        }
        tree["nodes"][0]["sensitive"] = json!(true);
        assert!(read(&tree).is_err());
    }

    #[test]
    fn parse_fetch_validates_https_url_and_body() {
        let got = parse_fetch(&json!({"url": "https://example.org/info", "body": "hello"})).unwrap();
        assert_eq!(got.url, "https://example.org/info");
        assert_eq!(got.body, "hello");
        assert!(parse_fetch(&json!({"url": "file:///etc/passwd", "body": "x"})).is_err());
        assert!(parse_fetch(&json!({"url": "https://example.org/"})).is_err());
    }

    #[test]
    fn format_fact_handles_all_phone_facts() {
        use crate::platform::facts::Fact;
        assert_eq!(format_fact(Fact::Battery, &json!({"percent": 82})).as_deref(), Some("Battery at 82%."));
        assert_eq!(format_fact(Fact::Battery, &json!({"percent": -1})), None);
        assert_eq!(format_fact(Fact::Disk, &json!({"free_kb": 2097152})).as_deref(), Some("2.0 GiB free."));
        assert_eq!(format_fact(Fact::Memory, &json!({"avail_mb": 1500, "total_mb": 6144})).as_deref(), Some("Memory: 1500 MiB free of 6144 MiB."));
        assert_eq!(format_fact(Fact::Clipboard, &json!({"blocked": true})).as_deref(),
            Some("Android only lets the app in front read the clipboard."));
        assert_eq!(format_fact(Fact::Clipboard, &json!({"text": ""})).as_deref(), Some("No clipboard text."));
        assert_eq!(format_fact(Fact::Clipboard, &json!({"text": "hello\tworld"})).as_deref(), Some("Clipboard text: hello world"));
    }

    #[test]
    fn parse_idle_reads_millis() {
        assert_eq!(parse_idle(&json!(250)), Some(std::time::Duration::from_millis(250)));
        assert_eq!(parse_idle(&json!(0)), Some(std::time::Duration::from_millis(0)));
        assert_eq!(parse_idle(&json!(-1)), None);
        assert_eq!(parse_idle(&json!("250")), None);
    }

    #[test]
    fn focused_text_utf16_and_dictation_flow() {
        // Emoji takes 2 UTF-16 code units and 4 UTF-8 bytes.
        let ft = parse_focused_text(&json!({"field": 7, "text": "Hi 😀 ok", "start": 3, "end": 5})).unwrap();
        assert_eq!(&ft.text[ft.range.clone()], "😀");
        assert!(ft.plain_edit && !ft.secure);
        let req = focused_replace_request("org.notes", 2, &ft, ft.range.clone(), "sun").unwrap();
        assert_eq!((req["start"].as_u64(), req["end"].as_u64(), req["with"].as_str()), (Some(3), Some(5), Some("sun")));
        let sel = focused_select_request("org.notes", 2, &ft, 0..3).unwrap();
        assert_eq!((sel["op"].as_str(), sel["start"].as_u64(), sel["end"].as_u64()), (Some("focused_select"), Some(0), Some(3)));
        let sec = parse_focused_text(&json!({"secure": true})).unwrap();
        assert!(sec.secure);
        assert!(focused_replace_request("org.notes", 2, &sec, 0..0, "x").is_err());
        assert!(parse_focused_text(&json!({"editable": false, "text": "hi", "start": 0, "end": 2})).is_none());

        // End-to-end Session::dictate with formatting, scratch that, and stop typing.
        struct FieldDesk { ft: crate::engine::session::FocusedText }
        impl crate::engine::session::Desktop for FieldDesk {
            fn app(&self) -> String { "Notes".into() }
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn read(&mut self) -> Result<Vec<Node>> { unreachable!() }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn focused_text(&mut self) -> Option<crate::engine::session::FocusedText> { Some(self.ft.clone()) }
            fn set_text_range(&mut self, _: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> {
                self.ft.range = range; Ok(())
            }
            fn replace_selection(&mut self, f: &crate::engine::session::FocusedText, with: &str, m: crate::engine::session::Replacement) -> Result<bool> {
                if m != crate::engine::session::Replacement::Selected { return Ok(false); }
                self.ft.text.replace_range(f.range.clone(), with);
                let end = f.range.start + with.len();
                self.ft.range = end..end;
                Ok(true)
            }
        }
        struct QueueGate(std::cell::RefCell<std::collections::VecDeque<String>>);
        impl Gate for QueueGate {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { panic!() }
            fn waiting(&self) -> bool { !self.0.borrow().is_empty() }
            fn added(&self) -> Vec<String> { self.0.borrow_mut().pop_front().into_iter().collect() }
        }
        let desk = FieldDesk { ft: crate::engine::session::FocusedText { field: 9, text: String::new(), range: 0..0, secure: false, plain_edit: true } };
        let mut s = crate::engine::session::Session::new(Box::new(desk), true);
        let g = QueueGate(std::cell::RefCell::new(["um, hello world", "second sentence", "scratch that", "stop typing"].into_iter().map(String::from).collect()));
        assert_eq!(s.dictate(&g).unwrap(), "Stopped typing.");
        assert_eq!(s.focused_text().unwrap().text, "Hello world");
    }

    #[test]
    fn android_setting_asks_once_and_resumes() {
        struct AllowGate { asks: std::cell::Cell<usize> }
        impl Gate for AllowGate {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { self.asks.set(self.asks.get() + 1); Ok(()) }
        }
        let gate = AllowGate { asks: std::cell::Cell::new(0) };
        let mut granted = false;
        let mut ops = vec![];
        let msg = run_setting("brightness 70", &gate, |q| {
            let op = q["op"].as_str().unwrap().to_owned();
            ops.push(op.clone());
            match op.as_str() {
                "setting" if !granted => Ok(json!({"need_right": "write_settings"})),
                "setting" => Ok(json!({"confirmed": true})),
                "setting_right" => { granted = true; Ok(json!(true)) }
                "setting_right_check" => Ok(json!(granted)),
                "back" => Ok(json!(true)),
                _ => panic!("unexpected op {op}"),
            }
        }).unwrap();
        assert_eq!(msg, "Brightness set to 70%.");
        assert_eq!(gate.asks.get(), 1);
        assert_eq!(ops, vec!["setting", "setting_right", "setting_right_check", "back", "setting"]);
    }

    #[test]
    fn selection_edit_replaces_only_selected_and_undoes() {
        assert!(selection_edit_wish("make this shorter"));
        assert!(selection_edit_wish("Fix the spelling."));
        assert!(selection_edit_wish("Please rewrite this more politely"));
        assert!(!selection_edit_wish("make this shorter and then send it"));
        assert!(!selection_edit_wish("open settings"));
        assert_eq!(clean_rewrite("\"Hello world\"", "Hello wrld").as_deref(), Some("Hello world"));
        assert_eq!(clean_rewrite("```\nShort.\n```", "Very long text.").as_deref(), Some("Short."));

        struct MockModel(&'static str);
        impl crate::providers::Model for MockModel {
            fn label(&self) -> String { "mock".into() }
            fn turn(&mut self, _: &str, _: &dyn Gate, _: &mut dyn FnMut(&str) -> bool) -> Result<String> {
                Ok(self.0.into())
            }
        }
        struct EditDesk { ft: crate::engine::session::FocusedText }
        impl crate::engine::session::Desktop for EditDesk {
            fn app(&self) -> String { "Notes".into() }
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn instance(&self) -> Result<Option<crate::platform::Identity>> {
                Ok(Some(crate::platform::Identity::new(0, 0, "org.notes".into(), "7".into())))
            }
            fn read(&mut self) -> Result<Vec<Node>> {
                Ok(vec![Node {
                    key: "7/0.1".into(), role: "textfield".into(), name: "Topic".into(),
                    value: self.ft.text.clone(), rect: Some([0., 0., 200., 40.]),
                    enabled: true, focused: true, click: true, edit: true, ..Node::default()
                }])
            }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn focused_text(&mut self) -> Option<crate::engine::session::FocusedText> { Some(self.ft.clone()) }
            fn replace_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: &str) -> Result<()> {
                assert_eq!(before.text, self.ft.text);
                self.ft.text.replace_range(range.clone(), with);
                let end = range.start + with.len();
                self.ft.range = end..end;
                Ok(())
            }
        }
        struct ReadyGate;
        impl Gate for ReadyGate {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
        }
        let desk = EditDesk {
            ft: crate::engine::session::FocusedText {
                field: 5, text: "Dear Sam, hello wrld. Best,".into(), range: 10..20, secure: false, plain_edit: true,
            },
        };
        let mut s = crate::engine::session::Session::new(Box::new(desk), true);
        s.observe(None, &ReadyGate).unwrap();
        let sel = parse_selection(&json!({"editable": true, "field": 5, "text": "Dear Sam, hello wrld. Best,", "start": 10, "end": 20})).unwrap();
        let mut m = MockModel("hello world");
        let out = apply_selection_edit(&mut s, sel, "fix the spelling", &ReadyGate, &mut m).unwrap();
        assert!(out.ok);
        let after = s.focused_text().unwrap();
        assert_eq!(after.text, "Dear Sam, hello world. Best,");
        assert!(s.verified_edit(&after).is_some());

        // Read-only selection returns the rewritten text directly.
        let ro = parse_selection(&json!({"editable": false, "text": "This is very long indeed.", "start": 0, "end": 25})).unwrap();
        let mut m2 = MockModel("Too long.");
        let out2 = apply_selection_edit(&mut s, ro, "make this shorter", &ReadyGate, &mut m2).unwrap();
        assert_eq!(out2.message, "Too long.");
    }

    #[test]
    fn from_app_requires_parent_and_bridge_secret() {
        let word = "0123456789abcdef0123456789abcdef";
        assert!(from_app_env(4242, Some("4242"), Some("openfall.sock"), Some(word)));
        assert!(!from_app_env(1, Some("1"), Some("openfall.sock"), Some(word)));
        assert!(!from_app_env(4242, Some("9999"), Some("openfall.sock"), Some(word)));
        assert!(!from_app_env(4242, None, Some("openfall.sock"), Some(word)));
        assert!(!from_app_env(4242, Some("4242"), Some(""), Some(word)));
        assert!(!from_app_env(4242, Some("4242"), Some("openfall.sock"), Some("short")));
    }

    #[test]
    fn framed_replies() {
        struct Pipe { replies: &'static [u8], sent: Vec<u8> }
        impl std::io::Read for Pipe {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> { self.replies.read(buf) }
        }
        impl Write for Pipe {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> { self.sent.write(buf) }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let mut io = std::io::BufReader::new(Pipe {
            replies: b"{\"error\":\"secure\"}\n{\"error\":\"unknown\"}\n{\"error\":\"stale\"}\n{\"ok\":true,\"data\":4}\n{\"ok\":false,\"error\":\"private\"}\n{\"ok\":true}",
            sent: vec![],
        });
        for reason in ["secure","verify","changed"] {
            assert!(exchange(&mut io,json!({})).unwrap_err().contains(reason));
        }
        io.get_mut().sent.clear();
        assert_eq!(exchange(&mut io,json!({"text":"a\nb"})).unwrap(),4);
        assert_eq!(exchange(&mut io,json!({})).unwrap_err(),"Android could not do that.");
        assert_eq!(exchange(&mut io,json!({})).unwrap_err(),LOST);
        assert_eq!(io.get_ref().sent,b"{\"text\":\"a\\nb\"}\n{}\n{}\n");
    }
}

/// "7:30", "07:30", "7 am", "7.30 p.m.". A bare "7" may be morning or evening, a model decides that.
fn clock(time: &str) -> Option<(u8,u8)> {
    let time = time.replace("a.m","am").replace("p.m","pm");
    let time = time.trim().trim_end_matches('.');
    let (digits,half) = match (time.strip_suffix("am"),time.strip_suffix("pm")) {
        (Some(t),_) => (t.trim(),Some(0)),
        (_,Some(t)) => (t.trim(),Some(12)),
        _ => (time,None),
    };
    let (h,m) = match digits.split_once([':','.']) {
        Some((h,m)) if m.len() == 2 => (h,m),
        None if half.is_some() => (digits,"00"),
        _ => return None,
    };
    if h.is_empty() || h.len() > 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) { return None; }
    let (hour,minute) = (h.parse::<u8>().ok()?,m.parse::<u8>().ok()?);
    let hour = match half { Some(add) if (1..=12).contains(&hour) => hour%12+add, Some(_) => return None, None => hour };
    (hour < 24 && minute < 60).then_some((hour,minute))
}

pub(crate) fn system_key(key: &str) -> Option<&str> {
    match key {
        "home" | "back" | "recents" | "notifications" | "quicksettings" | "splitscreen"
        | "settings" | "internet" | "volume" | "alarms" | "calendar" | "event"
        | "dialer" | "messages" | "camera" | "photos" | "files" | "recordscreen"
        | "bluetooth" | "display" | "battery" | "wifi" | "sound" | "appsettings" | "location" | "storage" => Some(key),
        _ => None,
    }
}

pub(crate) fn touch_key(key: &str) -> bool {
    matches!(key, "swipeleft" | "swiperight" | "swipeup" | "swipedown" | "pinchin" | "pinchout")
}

fn timer(text: &str) -> Option<u32> {
    let mut words = text.split_whitespace();
    let amount = words.next()?.parse::<u32>().ok()?;
    let unit = match words.next()? {
        "second" | "seconds" => 1,
        "minute" | "minutes" => 60,
        "hour" | "hours" => 3600,
        _ => return None,
    };
    if words.next().is_some() { return None; }
    amount.checked_mul(unit).filter(|n| (1..=86400).contains(n))
}

fn phone_number(text: &str) -> bool {
    let digits = text.strip_prefix('+').unwrap_or(text);
    (3..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
}

fn shortcut(text: &str) -> Option<Value> {
    let raw = text.trim();
    let draft = raw.to_ascii_lowercase();
    if let Some((number, _)) = draft.strip_prefix("draft a text to ").and_then(|s| s.split_once(" saying ")) {
        let body = &raw["draft a text to ".len() + number.len() + " saying ".len()..];
        if phone_number(number) && !body.trim().is_empty() && body.len() <= 2000 && !body.chars().any(char::is_control) {
            return Some(json!({"op":"drafttext","number":number,"text":body}));
        }
        return None;
    }
    // Speech ends a sentence with a point.
    let text = raw.trim_end_matches(['.','!']);
    let low = draft.trim_end_matches(['.','!']);
    match low {
        "go home" | "home screen" | "go to the home screen" | "go to home screen" | "show the home screen" | "take me to the home screen" => return Some(json!({"op":"home"})),
        "back" | "go back" => return Some(json!({"op":"back"})),
        "show recent apps" | "recent apps" | "open recent apps" | "show my recent apps" | "show the recent apps" | "show open apps" => return Some(json!({"op":"recents"})),
        "show notifications" | "notifications" | "show my notifications" | "open notifications" | "open my notifications" | "open the notifications" | "show the notifications" => return Some(json!({"op":"notifications"})),
        "show quick settings" | "open quick settings" | "quick settings" => return Some(json!({"op":"quicksettings"})),
        "open internet settings" => return Some(json!({"op":"internet"})),
        "open wifi settings" | "open wi-fi settings" | "open wifi" | "open wi-fi" => return Some(json!({"op":"wifi"})),
        "open bluetooth settings" | "open bluetooth" => return Some(json!({"op":"bluetooth"})),
        "open display settings" | "open display" => return Some(json!({"op":"display"})),
        "open battery settings" | "open battery" => return Some(json!({"op":"battery"})),
        "open sound settings" => return Some(json!({"op":"sound"})),
        "open app settings" | "open apps settings" => return Some(json!({"op":"appsettings"})),
        "open location settings" => return Some(json!({"op":"location"})),
        "open storage settings" => return Some(json!({"op":"storage"})),
        "open volume controls" => return Some(json!({"op":"volume"})),
        "open settings" => return Some(json!({"op":"settings"})),
        "open alarms" => return Some(json!({"op":"alarms"})),
        "open calendar" => return Some(json!({"op":"calendar"})),
        "open camera" => return Some(json!({"op":"camera"})),
        "open photos" => return Some(json!({"op":"photos"})),
        "browse files" => return Some(json!({"op":"files"})),
        _ => {}
    }
    if let Some(length) = ["set a timer for ", "set timer for "].iter().find_map(|p| low.strip_prefix(p))
        .or_else(|| low.strip_prefix("set a ")?.strip_suffix(" timer")) {
        return Some(json!({"op":"timer", "seconds":timer(length)?}));
    }
    if let Some(time) = ["set alarm for ","set an alarm for ","wake me up at ","wake me at "].iter().find_map(|p| low.strip_prefix(p)) {
        let (hour,minute) = clock(time)?;
        return Some(json!({"op":"alarm","hour":hour,"minute":minute}));
    }
    // Any map takes this. From where and by what is for the map, or for the model where it was said.
    if let Some(place) = ["directions to ", "get directions to ", "show directions to ", "show me directions to ", "show me the way to "].iter().find_map(|p| low.strip_prefix(p)) {
        let words: Vec<&str> = place.split_whitespace().collect();
        if words.is_empty() || words.len() > 8 || place.len() > 80 || matches!(place, "it" | "there" | "home" | "work" | "here" | "my home" | "my work" | "my office")
            || words.iter().any(|w| matches!(*w, "and" | "then" | "from" | "by" | "via" | "nearest" | "closest" | "that" | "his" | "her" | "their" | "'s")) || place.contains(['?', '"', ',']) { return None; }
        return Some(json!({"op":"map","place":&text[text.len() - place.len()..]}));
    }
    let (verb, arg) = text.split_once(' ')?;
    match verb.to_ascii_lowercase().as_str() {
        "dial" if phone_number(arg) => Some(json!({"op":"dial","number":arg})),
        "share" if text.chars().count() <= 300 && arg.starts_with('"') && arg.ends_with('"') && arg.len()>2
            && !arg[1..arg.len()-1].contains('"') => Some(json!({"op":"share","text":&arg[1..arg.len()-1]})),
        _ => None,
    }
}

#[test]
fn exact_intents_only() {
    assert_eq!(shortcut("dial +1234567").unwrap()["op"], "dial");
    assert!(shortcut("call +1234567").is_none());
    assert_eq!(shortcut("share \"hello\"").unwrap()["text"], "hello");
    assert_eq!(shortcut("set alarm for 06:45").unwrap()["minute"],45);
    for (words,hour,minute) in [("Set an alarm for 7:30.",7,30),("wake me up at 7 am",7,0),("set alarm for 12:05 am",0,5),
        ("set an alarm for 7.30 p.m.",19,30),("set alarm for 12 pm",12,0)] {
        let alarm = shortcut(words).unwrap();
        assert_eq!((alarm["hour"].clone(),alarm["minute"].clone()),(json!(hour),json!(minute)),"{words}");
    }
    assert_eq!(shortcut("Open Settings.").unwrap()["op"],"settings");
    assert_eq!(shortcut("back").unwrap()["op"],"back");
    assert_eq!(shortcut("go back").unwrap()["op"],"back");
    assert_eq!(shortcut("Open Bluetooth settings").unwrap()["op"],"bluetooth");
    assert_eq!(shortcut("Open Wi-Fi settings").unwrap()["op"],"wifi");
    assert_eq!(shortcut("Open display settings").unwrap()["op"],"display");
    assert_eq!(shortcut("Open battery settings").unwrap()["op"],"battery");
    assert_eq!(shortcut("Open sound settings").unwrap()["op"],"sound");
    assert_eq!(shortcut("Open storage settings").unwrap()["op"],"storage");
    assert_eq!(shortcut("Set a timer for 9 minutes.").unwrap()["seconds"], 540);
    assert_eq!(shortcut("Set a 9 minute timer").unwrap()["seconds"], 540);
    assert_eq!(shortcut("Draft a text to +1234567 saying See you soon!").unwrap(),
        json!({"op":"drafttext","number":"+1234567","text":"See you soon!"}));
    assert!(shortcut("Send a text to +1234567 saying See you soon").is_none());
    assert_eq!(shortcut("Show quick settings!").unwrap()["op"], "quicksettings");
    for (words, op) in [("recent apps","recents"),("show my notifications","notifications"),("Go to the home screen.","home"),("quick settings","quicksettings")] {
        assert_eq!(shortcut(words).unwrap()["op"], op, "{words}");
    }
    assert_eq!(shortcut("Directions to the Central Museum.").unwrap(), json!({"op":"map","place":"the Central Museum"}));
    for s in ["directions to work", "directions to ana from here", "directions to the nearest pharmacy", "directions to the museum and call ana", "directions to", "home", "show notifications from ana"] {
        assert!(shortcut(s).is_none(), "{s}");
    }
    for s in ["set a timer for 0 seconds", "set a timer for 25 hours", "set a timer for 3 minutes then call", "set a timer for 4294967295 hours"] {
        assert!(shortcut(s).is_none());
    }
    for s in ["set an alarm for 7","set alarm for 13 pm","set alarm for 7:3","set an alarm for tomorrow at 7:30","set alarm for 24:00", "set alarm for 10:70", "call **21#", "call 123 then delete", "go back twice", "share this with Sam", "share \"it\" and \"that\""] {
        assert!(shortcut(s).is_none());
    }
}

fn dispatch(request:Value, text:&str, approve:Approve, gate:&dyn Gate, send:impl FnOnce(Value)->Result<Value>) -> Result<&'static str> {
    let (message,ask) = match request["op"].as_str() {
        Some("alarm") => ("Opened the alarm screen.",false),
        Some("timer") => ("Opened the timer screen.",false),
        Some("drafttext") => ("Opened the text draft.",false),
        Some("dial") => ("The number is ready, tap call when you want 📞",true),
        Some("share") => ("Choose where to share it 👇",true),
        Some("open") => ("Opening it 👍",false),
        Some("map") => ("Here is the way 🗺️",false),
        Some("recordscreen") => ("Recording the screen.",false),
        Some(key) if system_key(key).is_some() => ("Opened.",false),
        _ => return Err(BLOCK.into()),
    };
    if ask || approve == Approve::All { gate.ask("Allow this Android action?",text)?; }
    gate.check()?;
    send(request)?;
    Ok(message)
}

#[test]
fn approval_precedes_dispatch() {
    struct Deny;
    impl Gate for Deny {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self,_:&str,_:&str) -> Result<()> { Err("denied".into()) }
    }
    for (words,mode) in [("dial 123",Approve::Risky),("share \"clouds\"",Approve::Risky),("go home",Approve::All)] {
        assert_eq!(dispatch(shortcut(words).unwrap(),words,mode,&Deny,|_| panic!("acted")).unwrap_err(),"denied");
    }
    assert!(dispatch(json!({"op":"call"}),"call",Approve::Risky,&Deny,|_| panic!("acted")).is_err());
    dispatch(shortcut("go home").unwrap(),"go home",Approve::Risky,&Deny,|q| {
        assert_eq!(q["op"],"home");
        Ok(Value::Null)
    }).unwrap();
}

fn events(mut io: impl BufRead, gate: &dyn Gate, line: &mut dyn FnMut(&str) -> Result<()>) -> Result<()> {
    use std::io::Read;
    use crate::providers::failure::{self, Failure};
    let lost = || Failure { network:true, ..Default::default() };
    let mut header = String::new();
    if io.by_ref().take(80).read_line(&mut header).is_err() || !header.ends_with('\n') {
        return Err(failure::phone(lost(),"cut"));
    }
    let mut fields = header.split_whitespace();
    let code = fields.next().and_then(|v| v.parse::<u16>().ok()).unwrap_or(0);
    let kind = fields.next().unwrap_or("");
    let delay = fields.next().and_then(|v| v.parse().ok()).filter(|v| *v > 0);
    if code != 200 {
        let mut f = match (code,kind) {
            (0,"vault") => Failure::default(),
            (0,_) => lost(),
            _ => failure::of("",code,if kind == "quota" { "quota" } else { "" },"",delay),
        };
        f.quota |= kind == "quota";
        return Err(failure::phone(f,kind));
    }
    // Not every service ends with [DONE]: the others say in the last piece that it was the last.
    let mut last = false;
    loop {
        gate.check()?;
        let mut event = String::new();
        let read = io.by_ref().take(1024 * 1024).read_line(&mut event);
        if last && matches!(read,Ok(0)) { return Ok(()); }
        if read.is_err() || !event.ends_with('\n') {
            return Err(failure::phone(lost(),"cut"));
        }
        if event.trim_end() == "data: [DONE]" { return Ok(()); }
        last |= event.starts_with("data:") && ["\"message_stop\"","\"response.completed\"","\"response.incomplete\"","\"response.failed\"","\"finishReason\"","\"finish_reason\":\""].iter().any(|w| event.contains(w));
        line(event.trim_end())?;
    }
}

#[test]
fn model_stream_requires_a_complete_reply() {
    struct Ready;
    impl Gate for Ready {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { panic!("unexpected question") }
    }
    let mut got = String::new();
    events(&b"200 ok 0\ndata: first\r\ndata: [DONE]\n"[..],&Ready,&mut |s| { got += s; Ok(()) }).unwrap();
    assert_eq!(got,"data: first");
    for (header, hint, retry) in [
        ("401 refused 0","key",false), ("403 refused 0","key",false),
        ("404 model 0","model",false), ("429 quota 0","credit",false),
        ("429 busy 12","limit",true), ("500 busy 0","busy",true),
        ("402 refused 0","credit",false), ("400 quota 0","credit",false), ("400 key 0","key",false),
        ("400 effort 0","reasoning",false), ("400 tier 0","service tier",false), ("400 temperature 0","temperature",false),
        ("0 network 0","internet",true), ("0 timeout 0","time",true), ("0 vault 0","read",false)
    ] {
        let data = format!("{header}\ndata: private\n");
        let err = events(data.as_bytes(),&Ready,&mut |_| panic!("body leaked")).unwrap_err();
        assert!(err.contains(hint) && !err.contains("private"),"{err}");
        assert_eq!(crate::providers::failure::phone_error(&err).1,err);
        let f = crate::providers::failure::take().unwrap();
        assert_eq!(f.transient(),retry);
        if header.ends_with("12") { assert_eq!(f.wait(),12); }
    }
    let end = |data: &str| events(format!("200 ok 0\n{data}").as_bytes(),&Ready,&mut |_| Ok(()));
    assert!(end("data: partial\n").is_err());
    assert!(end("data: {\"text\":\"say \\\"finishReason\\\"\"}\n").is_err());
    for whole in ["event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n","data: {\"candidates\":[{\"finishReason\":\"STOP\"}]}\r\n\r\n"] { end(whole).unwrap(); }
    assert!(end("data: {\"choices\":[{\"finish_reason\":null}]}\n").is_err());
}

#[test]
fn android_resume_is_chosen_once_and_then_reused() {
    use std::cell::RefCell;
    struct AskGate { asks: RefCell<Vec<String>>, allow: bool }
    impl Gate for AskGate {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, q: &str, _: &str) -> Result<()> {
            self.asks.borrow_mut().push(q.to_owned());
            if self.allow { Ok(()) } else { Err("User said no".into()) }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Maya_Resume.txt");
    std::fs::write(&file, "Maya Lin\nmaya@example.com").unwrap();
    let path_str = file.to_string_lossy().to_string();

    // First time: opens the chooser.
    let g1 = AskGate { asks: RefCell::new(vec![]), allow: true };
    let mut ops = vec![];
    ensure_resume_with(&g1, |q| {
        let op = q["op"].as_str().unwrap().to_owned();
        ops.push(op.clone());
        match op.as_str() {
            "resume_get" => Ok(json!({"need_pick": true})),
            "resume_pick" => Ok(json!({"path": path_str, "name": "Maya_Resume.txt"})),
            _ => unreachable!(),
        }
    }).unwrap();
    assert_eq!(ops, ["resume_get", "resume_pick"]);
    assert!(g1.asks.borrow().is_empty());

    // Next time: already stored -> zero questions, no picker.
    let g2 = AskGate { asks: RefCell::new(vec![]), allow: false };
    let mut ops2 = vec![];
    ensure_resume_with(&g2, |q| {
        ops2.push(q["op"].as_str().unwrap().to_owned());
        Ok(json!({"path": path_str, "name": "Maya_Resume.txt"}))
    }).unwrap();
    assert_eq!(ops2, ["resume_get"]);
    assert!(g2.asks.borrow().is_empty());

    // Text extraction works on stored file.
    let (p, text) = parse_resume_entry(&json!({"path": path_str}), &|| false).unwrap();
    assert_eq!(p, file);
    assert!(text.contains("Maya Lin"));
}
