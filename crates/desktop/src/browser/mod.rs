//! One foreground session. stdin accepts one JSON command per line, e.g.
//! {"op":"list"}, {"op":"fill","id":"…","value":"…"} or {"op":"click","id":"…"}.
//! Select uses the option value, check uses a boolean. EOF closes the profile.
pub(crate) mod background;
pub(crate) mod bridge;
pub(crate) mod ext;
pub(crate) mod session;
pub(crate) mod web;
pub(crate) mod hybrid;
use self::session::{string, Browser, Cdp};
use crate::{
    engine::risk::{self, Risk},
    engine::session::{visible, Node, Op, Result},
};
use serde_json::{json, Value};

fn assess(row: &Value, value: &str) -> Result<()> {
    let hints = format!(
        "{} {} {}",
        string(&row["label"])?,
        string(&row["group"])?,
        string(&row["hints"])?
    );
    let node = Node::new("", string(&row["role"])?, &hints, "");
    let lower = hints.to_lowercase();
    if ["card", "cc-", "ccnum", "expir", "one-time-code", "password"]
        .iter()
        .any(|s| {
            lower
                .split_whitespace()
                .any(|word| word != "discard" && word.contains(s))
        })
    {
        return Err("Protected control".into());
    }
    if let Risk::Block(reason) =
        risk::assess(&Op::Fill(value.into()), Some(&node), &[], "Browser", false)
    {
        return Err(reason);
    }
    Ok(())
}

fn rows(mut data: Value) -> Result<Value> {
    for row in data.as_array_mut().ok_or("Invalid rows")? {
        let protected = assess(row, "").is_err();
        let fields = row.as_object_mut().ok_or("Invalid row")?;
        fields.remove("hints");
        if protected {
            fields.remove("options");
            row["preview"] = Value::Null;
            row["protected"] = json!(true);
        }
    }
    Ok(data)
}

pub(crate) fn decode(data: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let (mut bits, mut count) = (0u32, 0);
    for c in data.trim_end_matches('=').bytes() {
        let n = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("Invalid screenshot".into()),
        };
        bits = (bits << 6) | n as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8)
        }
    }
    if crate::capture::shot::base64(&bytes) != data || bytes.is_empty() {
        return Err("Invalid screenshot".into());
    }
    Ok(bytes)
}

pub struct Page(Browser, Cdp);

pub fn tool(session: &mut crate::engine::session::Session, name: &str, args: &Value, gate: &dyn crate::engine::session::Gate) -> Result<Value> {
    gate.check()?;
    if session.demo || session.mode != crate::engine::session::Mode::Run { return Err("Browser unavailable in practice or preview".into()); }
    let cmd = if name == "browser_observe" {
        if let Some(url) = args.get("url") {
            let url = string(url)?;
            let origin = crate::net::navigation::browser_origin(url).ok_or("Expected a safe HTTPS URL")?;
            gate.ask("Open isolated browser?", &visible(url))?;
            gate.check()?;
            session.begin_acting()?;
            session.browser = None;
            let (browser, mut cdp) = Browser::launch()?;
            cdp.open(url, origin)?;
            session.browser = Some(Page(browser, cdp));
        }
        json!({"op":"list"})
    } else {
        let op = string(&args["op"])?;
        let id = string(&args["id"])?;
        match op {
            "click" | "submit" => json!({"op":op,"id":id}),
            "fill" | "select" if args["value"].is_string() => json!({"op":op,"id":id,"value":args["value"]}),
            "check" if args["value"].is_boolean() => json!({"op":op,"id":id,"value":args["value"]}),
            _ => return Err("Invalid browser action or value".into()),
        }
    };
    let Page(browser, cdp) = session.browser.as_mut().ok_or("Use browser_observe with a URL first")?;
    let result = perform(gate, browser, cdp, cmd)?;
    if name == "browser_observe" {
        Ok(json!({"origin":cdp.origin, "untrusted_controls":result}))
    } else {
        Ok(result)
    }
}

pub(crate) fn perform(gate: &dyn crate::engine::session::Gate, browser: &Browser, cdp: &mut Cdp, cmd: Value) -> Result<Value> {
    let op = string(&cmd["op"])?;
    if op == "list" {
        return rows(cdp.evaluate(json!({"op":"list"}))?);
    }
    if !matches!(op, "fill" | "select" | "check" | "click" | "submit") {
        return Err("Unknown operation".into());
    }
    let id = string(&cmd["id"])?;
    let target = cdp.evaluate(json!({"op":"inspect","id":id}))?;
    let row = &target["row"];
    let value = cmd["value"].as_str().unwrap_or("");
    assess(row, value)?;
    let label = string(&row["label"])?;
    let node = Node::new(id, string(&row["role"])?, label, "");
    let action = if matches!(op, "fill" | "select") {
        Op::Fill(value.into())
    } else {
        Op::Click
    };
    let reason = match risk::assess(&action, Some(&node), &[], "Browser", false) {
        Risk::Block(reason) => return Err(reason),
        Risk::Ask(reason) => reason,
        Risk::Safe => "A web control can send data or change the page.".into(),
    };
    let capture = |cdp: &mut Cdp| {
        cdp.call(
            "Page.captureScreenshot",
            json!({"format":"png","clip":target["clip"],"captureBeyondViewport":true}),
        )
    };
    let image = capture(cdp)?;
    let path = browser.dir.join("review.png");
    std::fs::write(&path, decode(string(&image["data"])?)?)
        .map_err(|_| "Cannot save review image")?;
    let detail = format!(
        "{}\n{} {} {} {}\n{}\nPreview: {}",
        cdp.origin,
        op,
        visible(string(&row["group"])?),
        visible(label),
        visible(&cmd["value"].to_string()),
        visible(&reason),
        path.display()
    );
    let review = gate.ask("Allow browser action?", &detail);
    let _ = std::fs::remove_file(path);
    review?;
    if capture(cdp)?["data"] != image["data"] {
        return Err("Control appearance changed during approval".into());
    }
    gate.check()?;
    if cdp.evaluate(cmd)? != true {
        return Err("Could not verify control value".into());
    }
    Ok(json!({"ok":true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sensitive_rows() {
        for label in ["Password", "Card number", "PIN", "CVV", "cc-exp"] {
            let row =
                json!({"role":"field","label":label,"group":"","hints":"","preview":"private"});
            assert!(assess(&row, "x").is_err());
            assert!(rows(json!([row])).unwrap()[0]["preview"].is_null());
        }
    }
    #[test]
    fn screenshot() {
        assert_eq!(decode("TWE=").unwrap(), b"Ma");
        assert!(decode("!").is_err());
    }
    #[test]
    fn origins() {
        use crate::net::navigation::browser_origin;
        assert_eq!(
            browser_origin("https://example.org/form").as_deref(),
            Some("https://example.org")
        );
        for bad in [
            "http://example.org",
            "https://u@example.org",
            "https://example.org\\evil",
            "https://127.0.0.1",
        ] {
            assert!(browser_origin(bad).is_none())
        }
    }
}
