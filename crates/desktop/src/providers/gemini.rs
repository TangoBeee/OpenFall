use crate::{
    providers::{self, Model},
    engine::session::{Gate, Result},
    capture::shot::{base64, Shot},
    providers::usage,
};
use serde_json::{json, Value};

pub const DEFAULT: &str = "gemini-3.1-flash-lite";

pub struct Gemini {
    careful: bool,
    ponder: bool,
    model: String,
    system: String,
    header: String,
    history: Vec<Value>,
    image: Option<String>,
    cut: bool,
}

impl Gemini {
    pub fn new(model: &str, system: &str) -> Result<Self> {
        let model = if model.is_empty() { DEFAULT } else { model };
        if !model.starts_with("gemini-") || !model.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)) {
            return Err("Invalid Gemini model".into());
        }
        // On Android the app adds the key, which never comes here.
        let key = if cfg!(target_os = "android") { String::new() } else { std::env::var("GEMINI_API_KEY").ok().filter(|k| !k.trim().is_empty())
            .or_else(|| providers::stored_key("gemini")).ok_or("No Gemini key. Run `openfall key gemini` or set GEMINI_API_KEY.")? };
        Ok(Self {
            model: model.into(),
            system: system.into(),
            header: format!("x-goog-api-key: {key}"),
            history: vec![],
            image: None,
            cut: false, careful: false, ponder: false,
        })
    }

    fn request(&mut self, user: &str) -> Value {
        super::shorten_old_pages(&mut self.history);
        for message in &mut self.history {
            if let Some(parts) = message["parts"].as_array_mut() {
                parts.retain(|part| part.get("inlineData").is_none());
            }
        }
        let mut parts = vec![];
        if let Some(data) = self.image.take() {
            parts.push(json!({"inlineData":{"mimeType":"image/jpeg","data":data}}));
        }
        parts.push(json!({"text":user}));
        self.history.push(json!({"role":"user","parts":parts}));
        json!({"systemInstruction":{"parts":[{"text":self.system}]},"contents":self.history})
    }
}

fn parse(line: &str, usage: &mut usage::Request, cut: &mut bool) -> Result<String> {
    let Some(data) = line.strip_prefix("data:") else {
        return Ok(String::new());
    };
    let event: Value = serde_json::from_str(data).map_err(|_| "Malformed Gemini stream")?;
    usage.observe(&event);
    let candidate = &event["candidates"][0];
    if !event["error"].is_null()
        || !event["promptFeedback"]["blockReason"].is_null()
        || candidate["finishReason"]
            .as_str()
            .is_some_and(|reason| reason != "STOP" && reason != "MAX_TOKENS")
    {
        return Err("Gemini rejected or interrupted the response.".into());
    }
    *cut |= candidate["finishReason"] == "MAX_TOKENS";
    Ok(candidate["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["thought"] != true)
        .filter_map(|part| part["text"].as_str())
        .collect())
}

impl Model for Gemini {
    fn careful(&mut self, on: bool) { self.careful = on; }
    fn ponder(&mut self, on: bool) { self.ponder = on; }
    fn label(&self) -> String {
        format!("Gemini {}", self.model)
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
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse",
            self.model
        );
        let mut body = self.request(user);
        if self.model.starts_with("gemini-3") {
            let level = if self.ponder { "medium" } else if self.careful || !self.model.contains("flash") { "low" } else { "minimal" };
            body["generationConfig"] = json!({"thinkingConfig":{"thinkingLevel":level}});
        }
        if super::BRIEF.get() {
            body["generationConfig"] = json!({"maxOutputTokens":128});
            if self.model.starts_with("gemini-3") {
                let level = if self.model.contains("flash") { "minimal" } else { "low" };
                body["generationConfig"]["thinkingConfig"] = json!({"thinkingLevel":level});
            }
        }
        let mut text = String::new();
        let mut usage = usage::Request::default();
        let mut cut = false;
        let result = providers::post_stream(&url, std::slice::from_ref(&self.header), &body, gate, &mut |line| {
            let chunk = parse(line, &mut usage, &mut cut)?;
            text.push_str(&chunk);
            if !chunk.is_empty() && !on_text(&chunk) {
                return Err(providers::EARLY.into());
            }
            Ok(())
        });
        usage::record(&self.model, usage, true);
        self.cut = cut;
        if let Err(e) = result {
            if e != providers::EARLY {
                self.history.pop();
                return Err(e);
            }
        }
        if text.is_empty() {
            self.history.pop();
            return Err("Gemini returned no text.".into());
        }
        self.history.push(json!({"role":"model","parts":[{"text":text}]}));
        Ok(text)
    }
}

#[test]
fn multimodal_request() {
    let mut g = Gemini {
        model: DEFAULT.into(),
        system: "rules".into(),
        header: "private".into(),
        history: vec![],
        image: Some("abc".into()),
        cut: false, careful: false, ponder: false,
    };
    let body = g.request("look");
    assert_eq!(body["systemInstruction"]["parts"][0]["text"], "rules");
    assert_eq!(
        body["contents"][0]["parts"][0]["inlineData"],
        json!({"mimeType":"image/jpeg","data":"abc"})
    );
    assert!(!body.to_string().contains("private"));
    assert_eq!(g.request("again")["contents"][0]["parts"], json!([{"text":"look"}]));
}

#[test]
fn stream() {
    let mut usage = usage::Request::default();
    assert_eq!(parse(r#"data: {"candidates":[{"content":{"parts":[{"thought":true,"text":"hidden"},{"text":"key "},{"text":"tab\n"}]}}]}"#,&mut usage, &mut false).unwrap(),"key tab\n");
    for line in [
        r#"data: {"error":{}}"#,
        r#"data: {"promptFeedback":{"blockReason":"SAFETY"}}"#,
        r#"data: {"candidates":[{"finishReason":"SAFETY"}]}"#,
        "data: {",
    ] {
        assert!(parse(line, &mut usage, &mut false).is_err());
    }
}

#[test]
fn missing_key_names_the_problem_and_the_way_out() {
    let err = Gemini::new("", "rules").err().unwrap_or_default();
    if !cfg!(target_os = "android") && std::env::var("GEMINI_API_KEY").ok().filter(|k| !k.trim().is_empty()).is_none() && providers::stored_key("gemini").is_none() {
        assert!(err.contains("No Gemini key") && err.contains("openfall key gemini") && err.contains("GEMINI_API_KEY"), "{err}");
    }
}
