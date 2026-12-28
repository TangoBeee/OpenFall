// Only translate complete calls. In particular, a newline in a broken parameter
// must never turn the rest of its value into commands.
use serde_json::{Map, Value};

fn command(name: &str, mut args: Map<String, Value>) -> Option<Vec<String>> {
    let mut line = name.to_owned();
    let mut take = |keys: &[&str]| keys.iter().find_map(|k| args.remove(*k));
    if name == "act" {
        let commands = take(&["commands"])?;
        let values = commands.as_array().map_or(std::slice::from_ref(&commands), Vec::as_slice);
        let mut lines = vec![];
        for v in values { lines.extend(v.as_str()?.lines().map(String::from)); }
        return (args.is_empty() && !lines.is_empty() && lines.iter().all(|l| matches!(super::parse(l), Some(Ok(_))))).then_some(lines);
    }
    if matches!(name, "click" | "double_click" | "right_click" | "focus" | "hover" | "fill") {
        let target = if let Some(id) = take(&["id"]) {
            let id = id.as_u64().or_else(|| id.as_str()?.parse().ok())?;
            id.to_string()
        } else { serde_json::to_string(take(&["label", "target"])?.as_str()?).ok()? };
        line.push_str(&format!(" {target}"));
    }
    match name {
        "fill" | "type" | "say" | "done" | "ask" | "key" | "goto" | "open" | "find" | "wait" => {
            let keys: &[&str] = match name {
                "goto" => &["url"], "open" => &["app", "name"], "key" => &["key", "keys"],
                "done" => &["text", "result", "message"], "ask" => &["question", "text"], _ => &["text", "value"],
            };
            line.push_str(&format!(" {}", serde_json::to_string(take(keys)?.as_str()?).ok()?));
        }
        "click" | "double_click" | "right_click" | "focus" | "hover" | "look" => {}
        _ => return None,
    }
    if let Some(expect) = args.remove("expect") { line.push_str(&format!(" expect {}", serde_json::to_string(expect.as_str()?).ok()?)); }
    (args.is_empty() && matches!(super::parse(&line), Some(Ok(_)))).then_some(vec![line])
}

fn json(v: Value) -> Option<Vec<String>> {
    if let Value::Array(a) = v {
        let mut out = vec![];
        for call in a { out.extend(json(call)?); }
        return (!out.is_empty()).then_some(out);
    }
    let mut call = v.as_object()?.clone();
    for key in ["tool_calls", "tool_call", "function"] {
        if let Some(inner) = call.remove(key) {
            return if call.keys().all(|k| matches!(k.as_str(), "id" | "type" | "index")) { json(inner) } else { None };
        }
    }
    if call.contains_key("commands") { return command("act", call); }
    let name = call.remove("name")?;
    let args = call.remove("arguments").or_else(|| call.remove("parameters")).or_else(|| call.remove("input"))?;
    if !call.keys().all(|k| matches!(k.as_str(), "id" | "type" | "index")) { return None; }
    let args = if let Some(s) = args.as_str() { serde_json::from_str(s).ok()? } else { args };
    command(name.as_str()?, args.as_object()?.clone())
}

fn xml(t: &str) -> Option<Vec<String>> {
    use xml::reader::{EventReader, XmlEvent::*};
    if t.contains("<!") { return None; }
    let mut out = vec![];
    let (mut name, mut key, mut text, mut args) = (None, None, String::new(), Map::new());
    for event in EventReader::from_str(t) {
        match event.ok()? {
            StartElement { name: tag, attributes, .. } => {
                let attr = || attributes.iter().find(|a| a.name.local_name == "name").map(|a| a.value.clone());
                match tag.local_name.as_str() {
                    "calls" | "tool_calls" | "function_calls" if name.is_none() => {}
                    "tool_call" | "invoke" | "function" if name.is_none() => name = Some(attr().unwrap_or_default()),
                    "parameter" | "arg" if name.is_some() && key.is_none() => key = Some(attr()?),
                    _ => return None,
                }
            }
            Characters(s) | Whitespace(s) if key.is_some() || name.as_deref() == Some("") => text.push_str(&s),
            Characters(_) => return None,
            EndElement { name: tag } => match tag.local_name.as_str() {
                "parameter" | "arg" => if args.insert(key.take()?, Value::String(std::mem::take(&mut text))).is_some() { return None; },
                "tool_call" | "invoke" | "function" => {
                    let n = name.take()?;
                    if n.is_empty() && args.is_empty() { out.extend(json(serde_json::from_str(&text).ok()?)?); text.clear(); }
                    else { out.extend(command(&n, std::mem::take(&mut args))?); }
                }
                _ => {}
            },
            _ => {}
        }
    }
    (!out.is_empty()).then_some(out)
}

// A damaged wrapper can still tell us how to ask for a clean line.
// Never pass a suggested correction to the executor.
fn hint(t: &str) -> String {
    let clean = t.replace("<｜DSML｜ ", "<").replace("</｜DSML｜ ", "</");
    if let Some((_, after)) = clean.split_once("<invoke ") {
        if let Some((body, _)) = after.split_once("</invoke>") {
            if let Some(lines) = xml(&format!("<invoke {body}</invoke>")) {
                if lines.len() == 1 { return format!("invalid_call {}", lines[0]); }
            }
        }
        if let Some(id) = after.strip_prefix("name=\"click ").and_then(|s| s.split('<').next()?.trim().parse::<u64>().ok()) {
            return format!("invalid_call click {id}");
        }
    }
    "invalid_call".into()
}

pub fn read(s: &str, end: bool) -> Option<Option<Vec<String>>> {
    let t = s.trim();
    if t.starts_with("invoke name=") { return Some(Some(vec![hint(&format!("<{t}"))])); }
    let calls = if t.starts_with(['{', '[']) {
        match serde_json::from_str(t) {
            Ok(v) => json(v),
            Err(e) if e.is_eof() && !end => return Some(None),
            Err(_) => None,
        }
    } else if ["<｜DSML｜", "<invoke", "<tool_call", "<function"].iter().any(|p| t.starts_with(p)) {
        let clean = t.replace("<｜DSML｜ ", "<").replace("</｜DSML｜ ", "</");
        let tag = clean[1..].split([' ', '>']).next()?;
        if !end && !clean.contains(&format!("</{tag}>")) { return Some(None); }
        xml(&clean)
    } else { return None };
    Some(Some(calls.unwrap_or_else(|| vec![hint(t)])))
}

#[test]
fn streamed_calls() {
    let mut p = super::Splitter::default();
    assert!(p.push("<｜DSML｜ calls> <｜DSML｜ invoke name=\"fill\">\n<｜DSML｜ parameter name=\"id\" string=\"false\">6</｜DSML｜ parameter> ").is_empty());
    assert_eq!(p.push("<｜DSML｜ parameter name=\"value\" string=\"true\">sandwich</｜DSML｜ parameter> </｜DSML｜ invoke> </｜DSML｜ calls>\n"), ["fill 6 \"sandwich\""]);
    assert_eq!(p.push("<tool_call>{\"name\":\"click\",\"arguments\":{\"id\":5}}</tool_call>\n"), ["click 5"]);
    assert_eq!(p.push("{\"function\":{\"name\":\"click\",\"arguments\":\"{\\\"id\\\":5}\"}}\n"), ["click 5"]);
    assert!(p.push("<｜DSML｜ invoke name=\"click 5</｜DSML｜ parameter>\nkey enter\n").is_empty());
    assert_eq!(p.finish().unwrap(), "invalid_call click 5");
    assert!(p.push("<tool_calls><invoke name=\"fill\"><parameter name=\"id\">8</parameter><parameter name=\"value\">pear</parameter></invoke>\n").is_empty());
    assert_eq!(p.finish().unwrap(), "invalid_call fill 8 \"pear\"");
}
