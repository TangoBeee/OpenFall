use super::*;

pub(super) fn review_target(node: &Node) -> Result<String> {
    // Node::new shortens long accessible names before they reach the session.
    if node.name.chars().count() > NAME {
        return Err("Blocked: target name too long to show completely".into());
    }
    let mut target = if node.name.trim().is_empty() { format!("a {} without a label", visible(&node.role)) } else { visible(&node.name) };
    if node.role == "link" && !node.value.is_empty() {
        target.push_str(&format!(" → {}", visible(&node.value)));
    }
    Ok(target)
}

pub const REVIEW_LIMIT: usize = 2000;

/// What a step does, as the engine says it, and the question that says it all to a person.
const QUESTIONS: &[(&str, &str)] = &[
    ("places an order", "Place this order?"), ("makes a purchase", "Buy this?"), ("buys", "Buy this?"), ("makes a payment", "Pay now?"), ("pays", "Pay now?"),
    ("makes a booking", "Book this?"), ("starts a subscription", "Subscribe to this?"), ("cancels an order", "Cancel this order?"),
    ("cancels a booking", "Cancel this booking?"), ("ends a subscription", "End this subscription?"),
    ("sends a message", "Send this?"), ("sends what is written", "Send this?"), ("sends", "Send this?"), ("publishes", "Post this?"), ("starts a call", "Start this call?"),
    ("deletes", "Delete this?"), ("deletes permanently", "Delete this for good?"), ("erases", "Erase this?"), ("removes", "Remove this?"),
    ("discards work", "Discard this?"), ("overwrites", "Overwrite this?"), ("removes an account", "Remove this account?"), ("closes an account", "Close this account?"),
    ("installs software", "Install this?"), ("removes software", "Uninstall this?"), ("runs a program", "Run this?"), ("submits a form", "Submit this?"), ("signs out", "Sign out?"),
];
fn known(why: &str) -> Option<&'static str> {
    let why = why.strip_prefix("It ")?;
    QUESTIONS.iter().find(|q| q.0 == why).map(|q| q.1)
}
/// The question a person reads first: what is about to happen, in a few plain words.
pub(super) fn question(why: &str) -> &'static str { known(why).unwrap_or("Allow this step?") }
/// Below it: the step, the app, and why it asks where the question does not say so already.
pub(super) fn review_text(action: &str, app: &str, why: &str) -> Result<String> {
    let why = if known(why).is_some() { String::new() } else { format!("\n\n{why}{}", if why.ends_with(['.', '?', '”']) { "" } else { "." }) };
    review_detail(format!("{action}\nin {}{why}", visible(app)))
}
/// A control and, when others share its name, what it stands beside: "Remove" alone does not
/// say what goes.
pub(super) fn review_whole(node: &Node, owner: Option<String>) -> Result<String> {
    let beside = owner.map(|o| match o.strip_prefix("beside \"").and_then(|o| o.strip_suffix('"')) {
        Some(name) => format!(" beside {}", visible(name)),
        None => format!(" ({})", visible(&o)),
    });
    Ok(review_target(node)? + &beside.unwrap_or_default())
}

pub fn review_detail(detail: String) -> Result<String> {
    if detail.chars().nth(REVIEW_LIMIT).is_some() {
        return Err("Blocked: approval text too long to show completely".into());
    }
    Ok(detail)
}

/// Quote untrusted fields and reserve marker characters for actual controls.
pub fn visible(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\t' => out.push('⇥'),
            '\n' => out.push('⏎'),
            '"' | '\\' | '<' | '⇥' | '⏎' => {
                out.push('\\');
                out.push(c);
            }
            '\'' => out.push(c),
            '\u{115f}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{ffa0}' => write!(out, "<U+{:04X}>", c as u32).unwrap(),
            _ if c.escape_debug().count() > 1 => write!(out, "<U+{:04X}>", c as u32).unwrap(),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod review_tests {
    use super::*;

    #[test]
    fn controls_are_distinct_from_literal_markers() {
        assert_eq!(visible("\t\n\r\u{200b}\u{202e}\u{2066}\u{feff}"),
            "\"⇥⏎<U+000D><U+200B><U+202E><U+2066><U+FEFF>\"");
        assert_ne!(visible("⇥⏎<U+200B>"), visible("\t\n\u{200b}"));
    }

    #[test]
    fn link_reviews_include_the_destination() {
        let url = format!("https://example.org/{}?end", "a".repeat(800));
        let node = Node::new("", "link", "Read more", &url);
        assert!(review_target(&node).unwrap().contains(&url));
        assert!(review_target(&Node::new("", "link", &url, "")).is_err());
    }

    #[test]
    fn review_contains_the_entire_payload_or_refuses() {
        struct Deny;
        impl Gate for Deny {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, detail: &str) -> Result<()> { Err(detail.into()) }
        }
        let mut s = Session::new(Box::<crate::platform::Notes>::default(), false);
        s.observe(None, &Deny).unwrap();
        assert!(s.acting.is_none());
        s.demo = true;
        s.approve = Approve::All;
        let text = format!("https://example.org/{}?end", "a".repeat(800));
        let err = s.run(&Step::Type { id: None, text: text.clone() }, &Deny).unwrap_err();
        assert!(err.contains(&text));
        let err = s.run(&Step::Key { keys: "cmd+shift+t".into() }, &Deny).unwrap_err();
        assert!(err.contains("cmd+shift+t"));
        let err = s.run(&Step::Fill { id: 1, text: "x".repeat(2001) }, &Deny).unwrap_err();
        assert!(err.contains("too long"));
        assert!(review_detail(visible(&"\u{200b}".repeat(300))).is_err());
    }
}

impl Session {
    pub(super) fn preview(&mut self, before: &[Node], risk: &Risk, gate: &dyn Gate) -> Result<Value> {
        if let Risk::Block(why) = risk { return Err(format!("Blocked: {why}")); }
        if self.mode == Mode::DryRun {
            if matches!(risk, Risk::Ask(_)) { self.show.status("Preview only · would require approval"); }
            self.show.pause();
            return Ok(json!({"preview":true,"verified":false,"approval_required":matches!(risk,Risk::Ask(_)),
                "note":"Preview only. No input sent."}));
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            gate.sleep(Duration::from_millis(200))?;
            let after = self.read(gate)?;
            if !same(before, &after) {
                let changes = self.changes(before, &after);
                self.adopt(after);
                return Ok(json!({"verified":true,"changes":changes,"note":"Screen changed during guidance. Check the result."}));
            }
        }
        Err("No visible change during guidance".into())
    }
}
impl Session {
    pub fn guide_site(&mut self, gate: &dyn Gate, host: &str) -> Result<crate::agent::Outcome> {
        self.show.status(&format!("Open {host}"));
        if self.mode == Mode::Guide { self.observe(None, gate)?; }
        let result = self.preview(&self.nodes.clone(), &Risk::Ask("Navigation".into()), gate)?;
        let message = result["note"].as_str().unwrap_or_default().to_owned();
        self.show.end(&message);
        Ok(crate::agent::Outcome { ok: true, message })
    }
}
