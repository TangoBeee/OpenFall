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
        Some("service") => "Enable Openfall in Accessibility settings.",
        _ => "Android could not do that.",
    }.into()); }
    Ok(reply["data"].take())
}

fn yes() -> bool { true }

#[derive(Deserialize)]
struct Tree { window: i32, package: String, public: bool, #[serde(default = "yes")] clean: bool, nodes: Vec<Element> }

#[derive(Deserialize)]
struct Element {
    #[serde(default)] label: String,
    #[serde(default)] scroll: bool,
    id: String, role: String, name: String, value: String, bounds: [i32;4],
    enabled: bool, focused: bool, selected: bool, click: bool, edit: bool, sensitive: bool,
}

fn convert(tree: Tree, package: &str, window: i32) -> Result<(Vec<Node>, Vec<bool>, bool)> {
    if !tree.public || tree.package != package || tree.window != window || tree.nodes.len() > 2048 {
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
        "go home" => return Some(json!({"op":"home"})),
        "go back" => return Some(json!({"op":"back"})),
        "show recent apps" => return Some(json!({"op":"recents"})),
        "show notifications" => return Some(json!({"op":"notifications"})),
        "show quick settings" | "open quick settings" => return Some(json!({"op":"quicksettings"})),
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
        last |= event.starts_with("data:") && ["\"message_stop\"","\"finishReason\"","\"finish_reason\":\""].iter().any(|w| event.contains(w));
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
