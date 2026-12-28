//! Ollama over its own chat address. The OpenAI-compatible one cannot say how much a model may
//! read, and the usual 4096 tokens are too few for the instructions and a screen.
use super::*;

/// Tokens to ask for: enough for a task, small enough for a computer with little memory.
const CONTEXT: u64 = 16_384;
/// With less there is no place for a screen beside the instructions and a reply.
const LEAST: u64 = 8000;

pub struct Ollama {
    careful: bool,
    ponder: bool,
    root: String,
    model: String,
    history: Vec<Value>,
    sees: bool,
    context: u64,
    /// What to say about thinking; None where the model cannot do it.
    think: Option<Value>,
    levels: Value,
    /// Tokens for one reply.
    reply: u64,
    room: usize,
    image: Option<String>,
    cut: bool,
}

/// Tokens this model gets: never more than it can take. A model somebody made with a size of
/// its own keeps it.
fn context(show: &Value) -> u64 {
    let arch = show["model_info"]["general.architecture"].as_str().unwrap_or_default();
    let most = show["model_info"][format!("{arch}.context_length")].as_u64().unwrap_or(CONTEXT);
    let own = show["parameters"].as_str().unwrap_or_default().lines()
        .find_map(|l| l.trim().strip_prefix("num_ctx")?.trim().parse::<u64>().ok()).filter(|n| *n >= 8192);
    own.unwrap_or(CONTEXT).min(most)
}

/// Thinking is off, because it is slow on a small computer, unless the person asked for effort.
fn think(show: &Value, effort: Option<&str>) -> Option<Value> {
    let levels = show["thinking"]["values"].as_array();
    match effort.unwrap_or("none") {
        "default" => None,
        _ if !thinks(show) => None,
        "" | "none" | "minimal" => Some(json!(false)),
        e if levels.is_some_and(|l| l.iter().any(|v| v == e)) => Some(json!(e)),
        _ => Some(json!(true)),
    }
}
fn thinks(show: &Value) -> bool {
    show["thinking"]["values"].as_array().map_or(able(show, "thinking"), |l| l.iter().any(|v| v != false))
}
fn able(show: &Value, what: &str) -> bool { show["capabilities"].as_array().is_some_and(|c| c.iter().any(|v| v == what)) }

impl Ollama {
    pub(super) fn new(root: &str, model: &str, system: &str) -> Result<Self> {
        let model = if model.is_empty() { local::ollama_models(root, "5").into_iter().next().ok_or("Start Ollama and download a model first.")? } else { model.into() };
        let show = match short(&format!("{root}/api/show"), &[], Some(&json!({"model":model})), "15") {
            Ok(data) => serde_json::from_slice(&data).unwrap_or_default(),
            Err(None) => return Err("Ollama does not answer. Start Ollama, then try again.".into()),
            Err(Some(404)) => return Err(format!("Ollama does not have this model. Get it with: ollama pull {model}")),
            Err(Some(_)) => Value::Null,
        };
        let context = context(&show);
        if context < LEAST { return Err(format!("{model} can read too little at once ({context} tokens). Pick another model.")); }
        let think = think(&show, super::requested_effort().as_deref());
        let sees = if show["capabilities"].is_array() { able(&show, "vision") } else { asked_for_pictures() };
        // Thoughts count as reply, and some models have them whatever they are told.
        let reply = if BRIEF.get() { 128 } else if thinks(&show) { 4000 } else { 1500 }.min(context / 4);
        let room = local::room(context, reply, system, sees);
        Ok(Self { careful: false, ponder: false, levels: show["thinking"].clone(), root: root.into(), model, history: vec![json!({"role":"system","content":system})], sees, context, think, reply, room, image: None, cut: false })
    }
    fn body(&self) -> Value {
        let mut body = json!({"model":self.model,"messages":self.history,"stream":true,
            "options":{"num_ctx":self.context,"num_predict":self.reply,"temperature":0}});
        if let Some(t) = &self.think {
            let level = if self.ponder { "medium" } else { "low" };
            body["think"] = if !(self.careful || self.ponder) || super::requested_effort().is_some() { t.clone() }
                else if self.levels["values"].as_array().is_some_and(|a| a.iter().any(|v| v == level)) { json!(level) } else { json!(true) };
        }
        body
    }
    fn ask(&mut self, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        let (mut text, mut trouble, mut usage) = (String::new(), None, usage::Request::default());
        let result = post_stream(&format!("{}/api/chat", self.root), &[], &self.body(), gate, &mut |line| {
            let Ok(ev) = serde_json::from_str::<Value>(line) else { return Ok(()) };
            if let Some(e) = ev["error"].as_str() { trouble = Some(e.to_owned()); }
            if ev["done"] == true {
                self.cut = ev["done_reason"] == "length";
                // It costs nothing here, unless Ollama passes it on to its cloud.
                let cost = (self.root.starts_with("http://") && !self.model.ends_with("cloud")).then_some(0);
                usage.observe(&json!({"usage":{"input_tokens":ev["prompt_eval_count"],"output_tokens":ev["eval_count"],"cost":cost}}));
            }
            let t = ev["message"]["content"].as_str().unwrap_or_default();
            text.push_str(t);
            if !t.is_empty() && !on_text(t) { return Err(EARLY.into()); }
            Ok(())
        });
        usage::record(&self.model, usage, false);
        match (result, trouble) {
            (Err(e), _) if e != EARLY => Err(e),
            // The status was already sent when this happened.
            (Ok(()), Some(e)) => {
                failure::record(Some(failure::Failure { status: Some(500), ..Default::default() }));
                Err(redact::scrub(format!("Ollama stopped: {e}")))
            }
            _ => Ok(text),
        }
    }
}

impl Model for Ollama {
    fn careful(&mut self, on: bool) { self.careful = on; }
    fn ponder(&mut self, on: bool) { self.ponder = on; }
    fn label(&self) -> String { format!("ollama {}", self.model) }
    fn sees(&self) -> bool { self.sees }
    fn truncated(&self) -> bool { self.cut }
    fn holds(&self) -> usize { local::left(self.room, &self.history) }
    fn fresh(&mut self) -> Result<bool> { self.history.truncate(1); Ok(true) }
    fn see(&mut self, shot: &Shot) -> bool {
        if self.sees { self.image = Some(base64(&shot.jpeg)); }
        self.sees
    }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        // Only the newest screenshot stays: older ones are stale and take room.
        super::shorten_old_pages(&mut self.history);
        for m in self.history.iter_mut().filter_map(Value::as_object_mut) { m.remove("images"); }
        let mut message = json!({"role":"user","content":user});
        if let Some(data) = self.image.take() { message["images"] = json!([data]); }
        self.history.push(message);
        self.cut = false;
        let mut quiet = true;
        let mut reply = self.ask(gate, &mut |t| { quiet = false; on_text(t) });
        // An older Ollama may not know this value for this model.
        if !BRIEF.get() && quiet && self.think.is_some() && reply.as_ref().is_err_and(|e| e.contains("think")) {
            self.think = None;
            reply = self.ask(gate, on_text);
        }
        match &reply {
            Ok(text) => self.history.push(json!({"role":"assistant","content":text})),
            Err(_) => { self.history.pop(); }
        }
        reply
    }
}

#[test]
fn context_is_sized_by_need() {
    let with = |most: u64, parameters: &str| json!({"model_info":{"general.architecture":"a","a.context_length":most},"parameters":parameters});
    assert_eq!(context(&with(262_144, "")), CONTEXT);
    assert_eq!(context(&with(8192, "")), 8192, "never above what the model supports");
    assert_eq!(context(&with(131_072, "temperature 0.7\nnum_ctx 32768")), 32768, "set by the person");
    assert_eq!(context(&with(131_072, "num_ctx 2048")), CONTEXT, "too small to work with");
    assert_eq!(context(&Value::Null), CONTEXT);
}

#[test]
fn thinking_is_off_unless_asked_for() {
    let old = json!({"capabilities":["completion","thinking"]});
    let levels = json!({"thinking":{"values":["low","medium","high"],"default":"medium"}});
    let never = json!({"capabilities":["completion"],"thinking":{"values":[false],"default":false}});
    for (show, effort, want) in [
        (&old, None, Some(json!(false))), (&old, Some("none"), Some(json!(false))), (&old, Some("low"), Some(json!(true))),
        (&levels, None, Some(json!(false))), (&levels, Some("low"), Some(json!("low"))), (&old, Some("default"), None),
        (&never, None, None), (&never, Some("high"), None), (&Value::Null, Some("high"), None),
    ] {
        assert_eq!(think(show, effort), want, "{show} {effort:?}");
    }
}
