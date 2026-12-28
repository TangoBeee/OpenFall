use super::{Node, Result};
use crate::engine::session::{Approve, Gate, Op};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const STALE: &str = "The Android window or control changed. Observe again.";
const LOST: &str = "Android service disconnected.";
const BLOCK: &str = "Cannot verify that this Android window is safe to read or control.";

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
        Some("unknown") => "Android could not verify window protection. Access blocked.",
        Some("secure") => "Android protects this secure window. Access blocked.",
        Some("stale") => STALE,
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

fn shortcut(text: &str) -> Option<Value> {
    let text = text.trim();
    match text.to_ascii_lowercase().as_str() {
        "go home" => return Some(json!({"op":"home"})),
        "go back" => return Some(json!({"op":"back"})),
        "show recent apps" => return Some(json!({"op":"recents"})),
        "show notifications" => return Some(json!({"op":"notifications"})),
        "open settings" => return Some(json!({"op":"settings"})),
        "open alarms" => return Some(json!({"op":"alarms"})),
        _ => {}
    }
    if let Some(time) = text.to_ascii_lowercase().strip_prefix("set alarm for ") {
        let (h,m) = time.split_once(':')?;
        if h.len() == 2 && m.len() == 2 && time.bytes().all(|b| b.is_ascii_digit() || b == b':') {
            let (hour,minute) = (h.parse::<u8>().ok()?,m.parse::<u8>().ok()?);
            if hour < 24 && minute < 60 { return Some(json!({"op":"alarm","hour":hour,"minute":minute})); }
        }
        return None;
    }
    let (verb, arg) = text.split_once(' ')?;
    match verb.to_ascii_lowercase().as_str() {
        "dial" | "call" if (3..=15).contains(&arg.trim_start_matches('+').len())
            && arg.strip_prefix('+').unwrap_or(arg).bytes().all(|b| b.is_ascii_digit()) =>
            Some(json!({"op":"dial","number":arg})),
        "share" if text.chars().count() <= 300 && arg.starts_with('"') && arg.ends_with('"') && arg.len()>2
            && !arg[1..arg.len()-1].contains('"') => Some(json!({"op":"share","text":&arg[1..arg.len()-1]})),
        _ => None,
    }
}

#[test]
fn exact_intents_only() {
    assert_eq!(shortcut("call +1234567").unwrap()["op"], "dial");
    assert_eq!(shortcut("share \"hello\"").unwrap()["text"], "hello");
    assert_eq!(shortcut("set alarm for 06:45").unwrap()["minute"],45);
    for s in ["set alarm for 24:00", "set alarm for 10:70", "call **21#", "call 123 then delete", "go back twice", "share this with Sam", "share \"it\" and \"that\""] {
        assert!(shortcut(s).is_none());
    }
}

fn dispatch(request:Value, text:&str, approve:Approve, gate:&dyn Gate, send:impl FnOnce(Value)->Result<Value>) -> Result<&'static str> {
    let (message,ask) = match request["op"].as_str() {
        Some("alarm") => ("Requested the alarm.",false),
        Some("dial") => ("Requested the dialer. No call placed.",true),
        Some("share") => ("Requested the share sheet.",true),
        Some("open") => ("Requested the app.",false),
        Some("home" | "back" | "recents" | "notifications" | "settings" | "alarms") => ("Requested Android navigation.",false),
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
    loop {
        gate.check()?;
        let mut event = String::new();
        io.by_ref().take(1024 * 1024).read_line(&mut event).map_err(|_| LOST)?;
        if !event.ends_with('\n') { return Err("Check your connection and agent key.".into()); }
        if event.trim_end() == "data: [DONE]" { return Ok(()); }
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
    events(&b"data: first\r\ndata: [DONE]\n"[..],&Ready,&mut |s| { got += s; Ok(()) }).unwrap();
    assert_eq!(got,"data: first");
    assert!(events(&b"data: partial\n"[..],&Ready,&mut |_| Ok(())).is_err());
}
