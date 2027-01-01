use super::*;

// ---------------------------------------------------------------- Anthropic

/// Small and quick, which is what steps on a screen need. The larger ones are in the menu.
const DEFAULT: &str = "claude-haiku-5-5";

pub struct Anthropic {
    careful: bool,
    ponder: bool,
    pub(super) url: String,
    model: String,
    system: String,
    auth: String,
    history: Vec<Value>,
    image: Option<String>,
    cut: bool,
}
impl Anthropic {
    pub(super) fn new(model: &str, system: &str) -> Result<Self> {
        let auth = if cfg!(target_os = "android") {
            // The app adds the key, which never comes here.
            String::new()
        } else if let Some(k) = env::var("ANTHROPIC_API_KEY").ok().filter(|k| !k.is_empty()).or_else(|| stored_key("anthropic")) {
            format!("x-api-key: {k}")
        } else {
            // Fall back to an `ant auth login` profile, if present.
            let out = Command::new("ant").args(["auth", "print-credentials", "--access-token"]).stderr(Stdio::null()).output();
            match out {
                Ok(o) if o.status.success() && !o.stdout.is_empty() => format!("authorization: Bearer {}", String::from_utf8_lossy(&o.stdout).trim()),
                _ => return Err("No Anthropic credentials. Run `ant auth login`, or `openfall key anthropic`, or set ANTHROPIC_API_KEY.".into()),
            }
        };
        if let Some((_, value)) = auth.split_once(": ") {
            crate::providers::redact::register(value.strip_prefix("Bearer ").unwrap_or(value));
        }
        Ok(Self::with(model, system, auth))
    }
    pub(super) fn with(model: &str, system: &str, auth: String) -> Self {
        Self {
            url: "https://api.anthropic.com/v1/messages".into(),
            model: if model.is_empty() { DEFAULT.into() } else { model.into() },
            system: format!("{system}{}", super::claude::AT_ONCE),
            auth,
            history: vec![],
            image: None,
            cut: false, careful: false, ponder: false,
        }
    }
}
impl Model for Anthropic {
    fn careful(&mut self, on: bool) { self.careful = on; }
    fn ponder(&mut self, on: bool) { self.ponder = on; }
    fn label(&self) -> String {
        format!("Anthropic {}", self.model)
    }
    fn fresh(&mut self) -> Result<bool> {
        self.history.clear();
        Ok(true)
    }
    fn sees(&self) -> bool {
        true
    }
    fn truncated(&self) -> bool {
        self.cut
    }
    fn see(&mut self, shot: &Shot) -> bool {
        self.image = Some(base64(&shot.jpeg));
        true
    }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        super::limit::begin(gate)?;
        // Only the newest screenshot stays in the history: older ones are stale and costly.
        strip_images(&mut self.history, "image", json!({"type":"text","text":"(earlier screenshot removed)"}));
        let before = self.history.len();
        let long;
        let user = if self.careful && !self.ponder {
            long = format!("{user}\n(Think briefly through all parts before acting.)");
            long.as_str()
        } else { user };
        match self.image.take() {
            Some(data) => self.history.push(json!({"role":"user","content":[
                {"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":data}},
                {"type":"text","text":user}
            ]})),
            None => self.history.push(json!({"role":"user","content":user})),
        }
        let effort = match effort().as_str() {
            "none" | "minimal" => "low".to_string(),
            e => e.to_string(),
        };
        let markers = ["haiku-5-5", "sonnet-5-5", "sonnet-5-6", "opus-5-5", "opus-5-6", "fable-5-1", "fable-5-2"].iter().any(|m| self.model.contains(m));
        if markers && super::requested_effort().is_none() {
            mark(&mut self.history, if self.ponder { "medium" } else { "low" });
        }
        let mut body = json!({
            "model": self.model,
            "max_tokens": if super::BRIEF.get() { 128 } else { 16000 },
            "stream": true,
            "system": [{"type":"text","text":self.system,"cache_control":{"type":"ephemeral"}}],
            "cache_control": {"type":"ephemeral"},
            "output_config": {"effort": effort},
            "messages": self.history,
        });
        let mut headers = vec![self.auth.clone(), "anthropic-version: 2026-10-21".into()];
        if markers { headers.push("anthropic-beta: mid-conversation-output-config-2026-07-01".into()); }
        // Server-side refusal fallback on the models that support it.
        if !super::BRIEF.get() && ["claude-opus-5-6", "claude-opus-5-5", "claude-sonnet-5-6", "claude-sonnet-5-5", "claude-fable-5-2", "claude-fable-5-1"].contains(&self.model.as_str()) {
            headers.push("anthropic-beta: server-side-fallback-2026-07-01".into());
            body["fallbacks"] = json!("default");
        }
        // Rebuild content blocks so thinking blocks go back unchanged next turn.
        let mut blocks: Vec<Value> = vec![];
        let mut text = String::new();
        let mut stop = String::new();
        let mut usage = crate::providers::usage::Request::default();
        let result = post_stream(&self.url, &headers, &body, gate, &mut |line| {
            let Some(data) = line.strip_prefix("data:") else { return Ok(()) };
            let Ok(ev) = serde_json::from_str::<Value>(data.trim()) else { return Ok(()) };
            usage.observe(&ev);
            match ev["type"].as_str() {
                Some("message_start") => {
                    if !text.is_empty() && !on_text("") { return Err(EARLY.into()); }
                    text.clear();
                    blocks.clear();
                    stop.clear();
                }
                Some("content_block_start") => {
                    // After a fallback block another model goes on where the first one stopped.
                    blocks.push(ev["content_block"].clone());
                }
                Some("content_block_delta") => {
                    let i = ev["index"].as_u64().unwrap_or(0) as usize;
                    let d = &ev["delta"];
                    if let Some(b) = blocks.get_mut(i) {
                        match d["type"].as_str() {
                            Some("text_delta") => {
                                let t = d["text"].as_str().unwrap_or_default();
                                let cur = b["text"].as_str().unwrap_or_default().to_owned();
                                b["text"] = json!(cur + t);
                                text.push_str(t);
                                if !t.is_empty() && !on_text(t) {
                                    return Err(EARLY.into());
                                }
                            }
                            Some("thinking_delta") => {
                                let cur = b["thinking"].as_str().unwrap_or_default().to_owned();
                                b["thinking"] = json!(cur + d["thinking"].as_str().unwrap_or_default());
                            }
                            Some("signature_delta") => {
                                let cur = b["signature"].as_str().unwrap_or_default().to_owned();
                                b["signature"] = json!(cur + d["signature"].as_str().unwrap_or_default());
                            }
                            _ => {}
                        }
                    }
                }
                Some("message_delta") => {
                    stop = ev["delta"]["stop_reason"].as_str().unwrap_or_default().to_owned();
                }
                Some("error") => {
                    return Err(failure::inside(&ev["error"], format!("Anthropic error: {}", ev["error"]["message"].as_str().unwrap_or("unknown"))));
                }
                _ => {}
            }
            Ok(())
        });
        crate::providers::usage::record(&self.model, usage, true);
        result.or_else(|e| if e == EARLY { Ok(()) } else { Err(e) })
        .inspect_err(|_| {
            self.history.truncate(before);
        })?;
        self.cut = stop == "max_tokens";
        if stop == "refusal" {
            self.history.truncate(before);
            return Err("The model declined this request.".into());
        }
        // The thoughts of a model that declined are not sent back, the rest is.
        if let Some(last) = blocks.iter().rposition(|b| b["type"] == "fallback") {
            let mut i = 0;
            blocks.retain(|b| { i += 1; i > last || !matches!(b["type"].as_str(), Some("thinking" | "redacted_thinking")) });
        }
        blocks.retain(|b| b["type"] != "text" || !b["text"].as_str().unwrap_or_default().is_empty());
        if blocks.is_empty() {
            blocks.push(json!({"type":"text","text":"(no reply)"}));
        }
        self.history.push(json!({"role":"assistant","content":blocks}));
        Ok(text)
    }
}

// Keep the cached prefix and the top-level effort unchanged.
fn mark(history: &mut Vec<Value>, desired: &str) {
    let current = history.iter().rev().find_map(|m| m["output_config"]["effort"].as_str()).unwrap_or("low");
    if current != desired {
        history.insert(history.len() - 1, json!({"role":"system","output_config":{"effort":desired}}));
    }
}

#[test]
fn effort_changes_only_at_the_tail() {
    let mut h = vec![json!({"role":"user","content":"first"})];
    mark(&mut h, "low");
    assert_eq!(h.len(), 1);
    h.push(json!({"role":"assistant","content":"click 1"}));
    let prefix = h.clone();
    h.push(json!({"role":"user","content":"failed"}));
    mark(&mut h, "medium");
    assert_eq!(&h[..2], prefix.as_slice());
    assert_eq!(h[2]["output_config"]["effort"], "medium");
    h.push(json!({"role":"user","content":"ok"}));
    mark(&mut h, "low");
    assert_eq!(h[4]["output_config"]["effort"], "low");
}
