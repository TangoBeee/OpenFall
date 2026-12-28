use crate::engine::session::Result;
#[cfg(any(not(target_os = "android"), test))]
use crate::engine::session::Gate;
use serde::{Deserialize, Serialize};
use std::path::Path;
#[cfg(not(target_os = "android"))]
use std::path::PathBuf;

const MAX_PAGE: usize = 24 * 1024;

#[derive(Debug, PartialEq)]
enum Wish<'a> { Make, Open(&'a str), Edit(&'a str), Delete(&'a str) }

fn wish(text: &str) -> Option<Wish<'_>> {
    let text = text.trim().trim_end_matches(['.', '!']);
    let text = text.strip_prefix("Please ").or_else(|| text.strip_prefix("please ")).unwrap_or(text);
    if !matches!(text.as_bytes().first().map(u8::to_ascii_lowercase), Some(b'a' | b'm' | b'b' | b'c' | b'o' | b'e' | b'u' | b'd' | b'r')) { return None; }
    let lower = text.to_ascii_lowercase();
    for (prefix, kind) in [("open my ", 0), ("change my ", 1), ("edit my ", 1), ("update my ", 1), ("delete my ", 2), ("remove my ", 2)] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let end = if kind == 1 { [" to ", " so ", " so that ", " by "].iter().filter_map(|s| rest.find(s)).min().unwrap_or(rest.len()) } else { rest.len() };
            let name = &text[prefix.len()..prefix.len() + end];
            return key(name).map(|_| match kind { 0 => Wish::Open(name), 1 => Wish::Edit(name), _ => Wish::Delete(name) });
        }
    }
    if let Some(name) = lower.strip_prefix("open mini app ") {
        return key(name).map(|_| Wish::Open(&text["open mini app ".len()..]));
    }
    if let Some((_, _)) = lower.strip_prefix("add ").and_then(|rest| rest.rsplit_once(" to my ")) {
        let start = lower.rfind(" to my ").unwrap() + " to my ".len();
        let name = &text[start..];
        return key(name).map(|_| Wish::Edit(name));
    }
    let make = ["make me ", "build me ", "create me ", "make ", "build ", "create "].iter().find_map(|s| lower.strip_prefix(s));
    let noun = make.or_else(|| lower.starts_with("a ").then_some(lower.as_str()))?;
    let noun = noun.strip_prefix("a ").or_else(|| noun.strip_prefix("an ")).unwrap_or(noun);
    let tool = noun.split(" for ").next().unwrap_or(noun).split(" called ").next().unwrap_or(noun);
    let tool = tool.strip_prefix("small ").or_else(|| tool.strip_prefix("simple ")).or_else(|| tool.strip_prefix("little ")).unwrap_or(tool);
    let is_tool = ["calculator", "timer", "counter", "tracker", "checklist", "packing list", "mini app", "mini-app", "widget", "tool"]
        .iter().any(|kind| tool == *kind || tool.strip_suffix(kind).is_some_and(|lead| lead.ends_with(' ')));
    let named_mini = ["mini app ", "mini-app "].iter().any(|prefix| noun.starts_with(prefix));
    if !(is_tool || named_mini && make.is_some()) || text.contains(['\n', ';', '?']) || [" and ", " then ", " in my ", " on my ", " using ", " inside "].iter().any(|part| lower.contains(part)) { return None; }
    if make.is_none() && !matches!(tool, "timer" | "packing list" | "checklist") { return None; }
    Some(Wish::Make)
}

fn key(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if name.is_empty() || name.len() > 80 || !name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '\'' | '’')) { return None; }
    Some(name.as_bytes().iter().map(|b| format!("{b:02x}")).collect())
}

pub(super) fn wait_for_words(text: &str) -> bool {
    match wish(text) {
        Some(Wish::Make | Wish::Edit(_) | Wish::Delete(_)) => true,
        Some(Wish::Open(name)) => crate::providers::config_dir().is_some_and(|dir|
            dir.join("mini-apps").join(key(name).unwrap()).join("page.json").is_file()),
        None => false,
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Page { name: String, html: String }

impl Page {
    fn parse(raw: &str) -> Option<Self> {
        if raw.len() > MAX_PAGE * 2 { return None; }
        // Some models put code marks or a word around the object.
        let raw = raw.get(raw.find('{')?..=raw.rfind('}')?)?;
        let page: Self = serde_json::from_str(raw).ok()?;
        (page.name.len() <= 80 && !page.name.chars().any(char::is_control)
            && key(&page.name).is_some() && !page.html.is_empty() && page.html.len() <= MAX_PAGE).then_some(page)
    }
}

fn read(dir: &Path, id: &str) -> Result<Option<Page>> {
    use std::io::Read;
    let file = match std::fs::File::open(dir.join(id).join("page.json")) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Could not read the saved mini app.".into()),
    };
    let mut text = String::new();
    file.take((MAX_PAGE * 2 + 1) as u64).read_to_string(&mut text).map_err(|_| "Could not read the saved mini app.")?;
    Page::parse(&text).filter(|page| key(&page.name).as_deref() == Some(id)).map(Some).ok_or_else(|| "The saved mini app is damaged.".into())
}

#[cfg(not(target_os = "android"))]
fn save(dir: &Path, id: &str, page: &Page) -> Result<()> {
    use std::io::Write;
    let dir = dir.join(id);
    let mut nonce = [0; 12];
    getrandom::fill(&mut nonce).map_err(|_| "Could not save the mini app.")?;
    let nonce: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(&dir) {
        Ok(()) => {},
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {},
        Err(_) => return Err("Could not save the mini app.".into()),
    }
    let temp = dir.join(format!(".{nonce}.new"));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temp).map_err(|_| "Could not save the mini app.")?;
    let result = (|| {
        file.write_all(&serde_json::to_vec(page)?)?;
        file.sync_all()?;
        std::fs::rename(&temp, dir.join("page.json"))?;
        Ok::<_, Box<dyn std::error::Error>>(())
    })();
    if result.is_err() { let _ = std::fs::remove_file(temp); }
    result.map_err(|_| "Could not save the mini app.".into())
}

#[cfg(not(target_os = "android"))]
pub(super) struct Request { dir: PathBuf, operation: Operation }

#[cfg(target_os = "android")]
pub(super) struct Request;

#[cfg(not(target_os = "android"))]
enum Operation { Make, Open(Page), Edit(Page), Delete(Page) }

pub(super) fn request(text: &str) -> Result<Option<Request>> {
    let Some(wish) = wish(text) else { return Ok(None); };
    // Named destinations retain the existing scheduling path for timed requests.
    if !matches!(wish, Wish::Make) && crate::agent::later::mentions(text) { return Ok(None); }
    let dir = crate::providers::config_dir().ok_or("No settings directory.")?.join("mini-apps");
    let page = match wish {
        Wish::Make => None,
        Wish::Open(name) | Wish::Edit(name) | Wish::Delete(name) => {
            let Some(page) = read(&dir, &key(name).unwrap())? else { return Ok(None); };
            Some(page)
        }
    };
    #[cfg(not(target_os = "android"))]
    let request = Request { dir, operation: match (wish, page) {
        (Wish::Open(_), Some(page)) => Operation::Open(page),
        (Wish::Edit(_), Some(page)) => Operation::Edit(page),
        (Wish::Delete(_), Some(page)) => Operation::Delete(page),
        (Wish::Make, None) => Operation::Make,
        _ => unreachable!(),
    } };
    #[cfg(target_os = "android")]
    let request = { drop(page); Request };
    Ok(Some(request))
}

#[cfg(not(target_os = "android"))]
const RULES: &str = r#"Write a small offline Openfall mini app. Return only JSON {"name":"short name","html":"one XML-compatible HTML page"}. For edits keep the name. Use only data explicitly given in this request or already in the page being edited. No links, assets, CSS, external data, imports or browser APIs.
HTML format: <html><body>...<script><![CDATA[function step(event, fields, notes) { return {text:{result:"..."}, notes:"...", after:1000}; }]]></script></body></html>. Exactly one script, last in body. Escape XML in markup. Allowed tags h1,h2,p,div,span,strong,em,ul,ol,li,label,input,button,output,section,small,br; allowed attributes id, label for, input type (text,number,checkbox), input value and placeholder. Close empty tags with />. Give inputs, buttons and outputs unique ASCII ids; the ids start, input and tick are taken, use for example go or begin. Use ids on output elements to update their plain text. The host calls step with event "start", "input", "tick", or a button's id, the current fields keyed by id (strings or booleans), and the last notes string (initially empty). Return a plain object with optional text (output id to string), fields (input id to string or boolean, to fill in, tick or reset inputs), notes (UTF-8 string up to 4096 bytes, omitted to leave them alone), after (milliseconds until a tick, omitted to stop ticking). Use notes as JSON if needed. The page starts empty each time it is opened: what was typed or ticked must be put in notes at every event, and at "start" be read from notes and returned in fields, or it is lost. For countdowns use Date.now() and return after while running. Controls and status must be usable in a small window."#;

#[cfg(any(not(target_os = "android"), test))]
fn make(
    old: Option<&Page>, text: &str, gate: &dyn Gate,
    mut generate: impl FnMut(&str) -> Result<String>,
    mut preview: impl FnMut(&Page) -> Result<bool>,
    mut repairing: impl FnMut(),
) -> Result<(Page, bool)> {
    let mut failed_page = None;
    for attempt in 0..2 {
        gate.check()?;
        let page = if let (0, Some(old), true) = (attempt, old, text.is_empty()) {
            Page { name: old.name.clone(), html: old.html.clone() }
        } else {
            let prompt = serde_json::json!({
                "request": text, "existing_page": old,
                "repair": attempt > 0, "failed_page": failed_page,
                "instruction": if attempt > 0 { "The first page did not load. Check it against the HTML format: only allowed tags and attributes, no style, class or min, no reserved ids, valid XML, one script that is last in body. Return the complete replacement." } else { "" }
            });
            let raw = generate(&prompt.to_string())?;
            let Some(page) = Page::parse(&raw).filter(|p| old.is_none_or(|o| o.name == p.name)) else {
                if attempt == 0 { repairing(); }
                continue;
            };
            page
        };
        if preview(&page)? {
            return Ok((page, attempt != 0 || old.is_none() || !text.is_empty()));
        }
        if attempt == 0 { failed_page = Some(page); repairing(); }
    }
    Err("The mini app failed to load after one repair.".into())
}

#[cfg(not(target_os = "android"))]
pub(super) fn run(
    request: Request, text: &str, provider: &str, model: &str, gate: &dyn Gate,
    replies: &std::sync::mpsc::Receiver<(usize, bool)>, approve_all: bool,
) -> Result<&'static str> {
    let Request { dir, operation } = request;
    let _lock = crate::engine::acting_lock::mini_apps()?;
    let (old, text) = match &operation {
        Operation::Make => (None, text),
        Operation::Open(page) => (Some(page), ""),
        Operation::Edit(page) => (Some(page), text),
        Operation::Delete(page) => {
            delete(&dir, page, gate, |id| eprintln!("\u{1}mini {}", serde_json::json!({"kind":"delete","id":id})))?;
            return Ok("Deleted the mini app.");
        }
    };
    if let Some(old) = old {
        if !read(&dir, &key(&old.name).unwrap())?.is_some_and(|p| p.html == old.html) { return Err("The saved mini app changed. Try again.".into()); }
    }
    if approve_all && !matches!(operation, Operation::Open(_)) { gate.ask("Save this mini app?", "Save the new mini app locally.")?; }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    if builder.create(&dir).is_err() {
        return Err("Could not create the mini-app folder.".into());
    }
    let mut connection = None;
    let mut sequence = 0;
    let (page, changed) = make(old, text, gate, |prompt| {
        if connection.is_none() {
            if provider == "local" { return Err("Select a model to make or repair a mini app.".into()); }
            if approve_all && matches!(operation, Operation::Open(_)) { gate.ask("Save a repair to this mini app?", "Update the saved mini app locally.")?; }
            connection = Some(crate::providers::connect(provider, model, RULES, gate).map_err(|_| "Could not connect to a model for the mini app.")?);
        }
        let mut size = 0;
        connection.as_mut().unwrap().turn(prompt, gate, &mut |s| {
            if s.is_empty() { size = 0; }
            size += s.len();
            size <= MAX_PAGE * 2
        }).map_err(|_| "The model could not write the mini app.".into())
    }, |page| {
        let id = key(&page.name).unwrap();
        if old.is_none() && read(&dir, &id)?.is_some() { return Err("A mini app already uses that name. Ask to change it or choose another name.".into()); }
        sequence += 1;
        exchange(replies, gate, sequence, serde_json::json!({"kind":"preview","id":id,"page":page}))
    }, || eprintln!("\u{1}status The mini app could not load. Trying one repair…"))?;
    gate.check()?;
    if gate.waiting() { return Err("The request changed.".into()); }
    let id = key(&page.name).unwrap();
    if changed { save(&dir, &id, &page)?; }
    eprintln!("\u{1}mini {}", serde_json::json!({"kind":"show","id":id,"seq":sequence}));
    Ok(if changed { "Saved and opened the mini app." } else { "Opened the mini app." })
}

#[cfg(not(target_os = "android"))]
fn delete(dir: &Path, page: &Page, gate: &dyn Gate, closed: impl FnOnce(&str)) -> Result<()> {
    let id = key(&page.name).unwrap();
    gate.ask("Delete this mini app and its saved notes?", &page.name)?;
    gate.check()?;
    if gate.waiting() { return Err("The request changed.".into()); }
    let current = read(dir, &id)?;
    if !current.is_some_and(|p| p.html == page.html) { return Err("The saved mini app changed. Try again.".into()); }
    let mut nonce = [0; 12];
    getrandom::fill(&mut nonce).map_err(|_| "Could not delete the mini app.")?;
    let nonce: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let retired = dir.join(format!(".deleted-{nonce}"));
    std::fs::rename(dir.join(&id), &retired).map_err(|_| "Could not delete the mini app.")?;
    closed(&id);
    std::fs::remove_dir_all(retired).map_err(|_| "The mini app was closed but its saved files could not be removed.")?;
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn exchange(
    replies: &std::sync::mpsc::Receiver<(usize, bool)>, gate: &dyn Gate,
    sequence: usize, mut wire: serde_json::Value,
) -> Result<bool> {
    use std::time::{Duration, Instant};
    wire["seq"] = sequence.into();
    gate.check()?;
    if gate.waiting() { return Err("The request changed.".into()); }
    eprintln!("\u{1}mini {wire}");
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        gate.check()?;
        if gate.waiting() { return Err("The request changed.".into()); }
        if Instant::now() >= until { return Ok(false); }
        match replies.recv_timeout(Duration::from_millis(40)) {
            Ok((seq, ok)) if seq == sequence => return Ok(ok),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err("The mini-app window disconnected.".into()),
            _ => {}
        }
    }
}

pub(super) fn reply(line: &str) -> Option<(usize, bool)> {
    let (seq, answer) = line.trim_end().strip_prefix("\u{1}mini-result ")?.split_once(' ')?;
    Some((seq.parse().ok()?, match answer { "ok" => true, "failed" => false, _ => return None }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    /// Pages by a real model, tried by the checker of scripts/check-mac-bar.sh: MINI_CHECK=<program> BENCH=<provider> BENCH_MODEL=<model>
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn mini_pages_by_a_real_model() {
        let var = |n| std::env::var(n).unwrap();
        let mut good = 0;
        let wishes = ["Make me a tip calculator", "a timer for three eggs", "a packing list", "Build me a water counter with a reset button"];
        for (n, text) in wishes.iter().enumerate() {
            let begun = std::time::Instant::now();
            let tries = Cell::new(0);
            let mut model = crate::providers::connect(&var("BENCH"), &var("BENCH_MODEL"), RULES, &TestGate).unwrap();
            let made = make(None, text, &TestGate, |p| model.turn(p, &TestGate, &mut |_| true), |page| {
                tries.set(tries.get() + 1);
                let file = std::env::temp_dir().join(format!("openfall-mini-page-{}-{n}", std::process::id()));
                std::fs::write(&file, &page.html).unwrap();
                let out = std::process::Command::new(var("MINI_CHECK")).arg("--page").arg(&file).output().unwrap();
                println!("{}", String::from_utf8_lossy(&out.stdout));
                if !out.status.success() { println!("{}", page.html); }
                let _ = std::fs::remove_file(file);
                Ok(out.status.success())
            }, || println!("repair"));
            println!("{text}: {} in {:.1} s, {} pages", made.as_ref().map_or_else(|e| e.clone(), |m| m.0.name.clone()), begun.elapsed().as_secs_f32(), tries.get());
            good += usize::from(made.is_ok());
        }
        assert_eq!(good, wishes.len());
    }
    struct TestGate;
    impl Gate for TestGate {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { panic!("unexpected question") }
    }

    #[test]
    fn mini_tool_intent_and_exact_names() {
        for text in ["Make me a tip calculator", "a timer for three eggs", "a packing list", "Build me a knitting counter"] {
            assert_eq!(wish(text), Some(Wish::Make), "{text}");
        }
        for text in ["Calculate a 20% tip", "Set a timer", "Create a packing list in my notes", "Make a timer and send it", "What is the tip?"] {
            assert_eq!(wish(text), None, "{text}");
        }
        assert_eq!(wish("Open my Trail kit"), Some(Wish::Open("Trail kit")));
        assert_eq!(wish("Change my Trail kit to use larger type"), Some(Wish::Edit("Trail kit")));
        assert_eq!(wish("Delete my Trail kit"), Some(Wish::Delete("Trail kit")));
        assert_eq!(key("TRAIL  kit"), key("Trail kit"));
        assert!(key("../../another").is_none());
        assert_eq!(Page::parse("```json\n{\"name\":\"Tip\",\"html\":\"<html/>\"}\n```").unwrap().name, "Tip");
    }

    #[test]
    fn mini_reopens_without_model_and_repairs_once() {
        let page = Page { name: "Trail kit".into(), html: "<html/>".into() };
        assert!(!make(Some(&page), "", &TestGate, |_| panic!("unneeded model"), |_| Ok(true), || panic!("unneeded repair")).unwrap().1);
        let calls = Cell::new(0);
        let repairs = Cell::new(0);
        let result = make(Some(&page), "", &TestGate, |prompt| {
            calls.set(calls.get() + 1);
            assert!(prompt.contains("\"repair\":true"));
            Ok(serde_json::to_string(&page).unwrap())
        }, |_| Ok(false), || repairs.set(repairs.get() + 1));
        assert!(result.is_err());
        assert_eq!((calls.get(), repairs.get()), (1, 1));
    }

    #[test]
    fn mini_page_payload_cannot_rename_or_exceed_limit() {
        let old = Page { name: "Trail kit".into(), html: "<html/>".into() };
        let bigger = serde_json::json!({"name":"Trail kit","html":"x".repeat(MAX_PAGE + 1)}).to_string();
        let renamed = serde_json::json!({"name":"Different","html":"<html/>"}).to_string();
        let replies = std::cell::RefCell::new([renamed, bigger].into_iter());
        assert!(make(Some(&old), "Change my Trail kit", &TestGate, |_| Ok(replies.borrow_mut().next().unwrap()),
            |_| panic!("unsafe page reached rendering"), || {}).is_err());
    }
    #[cfg(not(target_os = "android"))]
    #[test]
    fn mini_saved_edit_and_confirmed_delete() {
        struct Answer(bool);
        impl Gate for Answer {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> {
                if self.0 { Ok(()) } else { Err("Denied".into()) }
            }
        }
        struct Clean(PathBuf);
        impl Drop for Clean { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
        let dir = Clean(std::env::temp_dir().join(format!("openfall-mini-test-{}", std::process::id())));
        std::fs::create_dir(&dir.0).unwrap();
        let mut page = Page { name: "Trail kit".into(), html: "<html/>".into() };
        let id = key(&page.name).unwrap();
        save(&dir.0, &id, &page).unwrap();
        let notes = dir.0.join(&id).join("notes");
        std::fs::write(&notes, "cord").unwrap();
        page.html = "<html><body/></html>".into();
        save(&dir.0, &id, &page).unwrap();
        assert_eq!(read(&dir.0, &id).unwrap().unwrap().html, page.html);
        assert_eq!(std::fs::read_to_string(&notes).unwrap(), "cord");
        assert!(delete(&dir.0, &page, &Answer(false), |_| panic!("denial closed the window")).is_err());
        assert!(notes.is_file());
        let closed = Cell::new(false);
        delete(&dir.0, &page, &Answer(true), |retired| {
            assert_eq!(retired, id);
            assert!(read(&dir.0, retired).unwrap().is_none());
            closed.set(true);
        }).unwrap();
        assert!(closed.get());
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
    }

}
