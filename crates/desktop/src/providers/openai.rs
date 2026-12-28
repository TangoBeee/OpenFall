use super::*;

// ---------------------------------------------------------------- OpenAI-compatible

pub struct OpenAi {
    url: String,
    model: String,
    headers: Vec<String>,
    history: Vec<Value>,
    label: String,
    vision: bool,
    image: Option<String>,
    cut: bool,
    careful: bool,
    ponder: bool,
    must_think: bool,
    /// Fields this server said no to.
    refused: Vec<&'static str>,
    /// Bytes of messages that fit, where the server tells.
    room: Option<usize>,
    #[cfg(feature = "realtime")]
    socket: Option<super::socket::Socket>,
}
impl OpenAi {
    pub(super) fn new(provider: &str, model: &str, system: &str) -> Result<Self> {
        #[cfg(target_os = "android")]
        if provider == "openai" {
            let model = if model.is_empty() { "gpt-4.1-mini" } else { model };
            return Ok(Self::build(provider, "https://api.openai.com/v1", model, vec![], system));
        }
        let (base, key, default_model) = match provider {
            "openrouter" => (
                "https://openrouter.ai/api/v1".into(),
                env::var("OPENROUTER_API_KEY").ok().or_else(|| stored_key("openrouter")),
                "anthropic/claude-haiku-5.5",
            ),
            _ => (
                env::var("OPENAI_BASE_URL").unwrap_or_else(|_| "https://api.openai.com/v1".into()),
                env::var("OPENAI_API_KEY").ok().or_else(|| stored_key("openai")),
                "gpt-6-luna",
            ),
        };
        if base.starts_with("https://") && key.is_none() {
            return Err(format!("No {provider} key. Run `openfall key {provider}` or set the environment variable."));
        }
        let base = crate::providers::models::base_url(&base)?;
        let model = if model.is_empty() { default_model } else { model };
        let mut headers = vec![];
        if let Some(k) = key {
            crate::providers::redact::register(&k);
            headers.push(format!("authorization: Bearer {k}"));
        }
        #[allow(unused_mut)]
        let mut model = Self::build(provider, &base, model, headers, system);
        #[cfg(feature = "realtime")]
        if !BRIEF.get() && model.hosted() && env::var("OPENFALL_SOCKET").map_or(true, |v| v != "off") {
            if let Some(k) = model.headers.first().and_then(|h| h.strip_prefix("authorization: Bearer ")) {
                let mut socket = super::socket::Socket::new(&base, k);
                socket.warm(&model.ask_body(), &model.history);
                model.socket = Some(socket);
            }
        }
        Ok(model)
    }

    /// LM Studio, which tells what its models can do on an address of its own.
    pub(super) fn lmstudio(root: &str, model: &str, system: &str) -> Result<Self> {
        let model = if model.is_empty() { local::lmstudio_models(root, "5").into_iter().next().ok_or("Start the LM Studio server and download a model first.")? } else { model.into() };
        let mut m = Self::build("lmstudio", &format!("{root}/v1"), &model, vec![], system);
        let (sees, context) = local::lmstudio_about(root, &model);
        m.vision = sees.unwrap_or(m.vision);
        m.room = context.map(|c| local::room(c, 1500, system, m.vision));
        Ok(m)
    }

    pub(super) fn build(provider: &str, base: &str, model: &str, headers: Vec<String>, system: &str) -> Self {
        Self {
            url: format!("{}/chat/completions", base.trim_end_matches('/')),
            model: model.into(),
            headers,
            history: vec![json!({"role":"system","content":system})],
            label: format!("{provider} {model}"),
            // Other servers run many text-only models: images only when asked for.
            vision: matches!(provider, "openai" | "openrouter") || asked_for_pictures(),
            image: None,
            cut: false, careful: false, ponder: false, must_think: false, refused: vec![], room: None,
            #[cfg(feature = "realtime")]
            socket: None,
        }
    }
    fn hosted(&self) -> bool { self.url.starts_with("https://api.openai.com/") }
    fn router(&self) -> bool { self.url.starts_with("https://openrouter.ai/") }
    /// Short replies only. Most screens make the next steps plain, and thinking about them
    /// doubles the time of a turn. The loop asks for care when something went wrong.
    /// OPENFALL_EFFORT overrides.
    fn effort(&self) -> Option<String> { self.effort_from(super::requested_effort()) }
    fn effort_from(&self, set: Option<String>) -> Option<String> {
        #[cfg(target_os = "android")]
        if self.model == "gpt-4.1-mini" { return None; }
        // Not every server knows the field: elsewhere it is sent only when the person asks for it.
        if set.is_none() && !self.hosted() && !self.router() { return None; }
        let effort = set.unwrap_or_else(|| if self.careful || self.ponder { "low" } else { "none" }.into());
        if effort == "none" && self.must_think { return Some("low".into()); }
        (!effort.is_empty() && effort != "default").then_some(effort)
    }
    fn body(&self, effort: Option<String>) -> Value {
        let mut body = json!({"model":self.model,"stream":true,"messages":self.history});
        if self.hosted() || self.router() { body["stream_options"] = json!({"include_usage":true}); }
        // The hosted OpenAI models reject or ignore `temperature`; other servers keep it.
        if !self.hosted() { body["temperature"] = json!(0); }
        if self.router() {
            // It checks the balance against the longest reply allowed, and thoughts count as reply.
            body["max_tokens"] = json!(if matches!(effort.as_deref(), Some("none" | "minimal" | "low")) { 4000 } else { 16000 });
            if let Some(e) = effort { body["reasoning"] = json!({"effort":e}); }
        } else {
            if self.hosted() { body["max_completion_tokens"] = json!(if self.ponder { 4000 } else { 1500 }); }
            if let Some(e) = effort { body["reasoning_effort"] = json!(e); }
        }
        if BRIEF.get() { body[if self.hosted() { "max_completion_tokens" } else { "max_tokens" }] = json!(128); }
        for field in &self.refused { body.as_object_mut().map(|b| b.remove(*field)); }
        body
    }
    /// What to change after an error, if the server only dislikes one of the fields. It says so
    /// before it streams anything.
    fn adapt(&mut self, body: &Value, error: &str) -> bool {
        let error = error.to_lowercase();
        let effort = ["reasoning", "effort", "thinking"].iter().any(|w| error.contains(w));
        if error.contains("temperature") && body.get("temperature").is_some() {
            self.refused.push("temperature");
        } else if effort && !self.must_think && (body["reasoning_effort"] == "none" || body["reasoning"]["effort"] == "none") {
            // Not every model can answer without thinking.
            self.must_think = true;
        } else if effort && !self.hosted() && body.get("reasoning_effort").is_some() {
            self.refused.push("reasoning_effort");
        } else {
            return false;
        }
        true
    }
    #[cfg(feature = "realtime")]
    fn ask_body(&self) -> Value {
        let mut body = json!({"model":self.model,"store":false,"max_output_tokens":if self.ponder { 4000 } else { 1500 }});
        if let Some(e) = self.effort() { body["reasoning"] = json!({"effort":e}); }
        if let Ok(t) = env::var("OPENFALL_TIER") { body["service_tier"] = json!(t); }
        body
    }
    /// Ask over the connection that is kept open. None: use the plain request.
    #[cfg(feature = "realtime")]
    fn over_socket(&mut self, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Option<Result<String>> {
        let body = self.ask_body();
        let mut socket = self.socket.take().filter(|s| s.usable())?;
        let (mut text, mut cut) = (String::new(), false);
        let mut usage = crate::providers::usage::Request::default();
        let got = socket.ask(&body, &self.history, gate, &mut |ev| {
            match ev["delta"].as_str() {
                Some(t) => {
                    text.push_str(t);
                    if !t.is_empty() && !on_text(t) { return Err(EARLY.into()); }
                }
                None => {
                    usage.observe(ev);
                    cut = ev["response"]["incomplete_details"]["reason"] == "max_output_tokens";
                }
            }
            Ok(())
        });
        self.socket = Some(socket);
        self.cut = cut;
        crate::providers::usage::record(&self.model, usage);
        match got {
            Ok(false) => None,
            Err(e) if e != EARLY => { self.history.pop(); Some(Err(e)) }
            _ => {
                self.history.push(json!({"role":"assistant","content":text}));
                Some(Ok(text))
            }
        }
    }
}
impl Model for OpenAi {
    fn label(&self) -> String {
        self.label.clone()
    }
    fn sees(&self) -> bool {
        self.vision
    }
    fn truncated(&self) -> bool {
        self.cut
    }
    fn careful(&mut self, on: bool) { self.careful = on; }
    fn ponder(&mut self, on: bool) { self.ponder = on; }
    fn holds(&self) -> usize { self.room.map_or(usize::MAX, |room| local::left(room, &self.history)) }
    fn fresh(&mut self) -> Result<bool> {
        self.history.truncate(1);
        #[cfg(feature = "realtime")]
        if let Some(s) = self.socket.as_mut() { s.forget(); }
        Ok(true)
    }
    fn see(&mut self, shot: &Shot) -> bool {
        if self.vision {
            self.image = Some(shot.data_url());
        }
        self.vision
    }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        let _permit = if self.headers.is_empty() { None } else { super::limit::begin()? };
        let old = |h: &mut [Value]| strip_images(h, "image_url", json!({"type":"text","text":"(earlier screenshot removed)"}));
        #[cfg(feature = "realtime")]
        let kept = self.socket.as_mut().is_some_and(|s| s.keeps_pictures());
        #[cfg(not(feature = "realtime"))]
        let kept = false;
        if !kept { old(&mut self.history); }
        match self.image.take() {
            Some(url) => self.history.push(json!({"role":"user","content":[
                {"type":"image_url","image_url":{"url":url,"detail":"high"}},
                {"type":"text","text":user}
            ]})),
            None => self.history.push(json!({"role":"user","content":user})),
        }
        self.cut = false;
        #[cfg(feature = "realtime")]
        if let Some(reply) = self.over_socket(gate, on_text) { return reply; }
        if let Some((_, before)) = self.history.split_last_mut() { old(before); }
        let mut deltas = crate::engine::stream_guard::Deltas::default();
        let mut generation = None;
        let mut usage = crate::providers::usage::Request::default();
        let mut cut = false;
        let result = loop {
            let body = self.body(self.effort());
            let result = post_stream(&self.url, &self.headers, &body, gate, &mut |line| {
                let Some(data) = line.strip_prefix("data:") else { return Ok(()) };
                let data = data.trim();
                if data == "[DONE]" {
                    return Ok(());
                }
                if let Ok(ev) = serde_json::from_str::<Value>(data) {
                    usage.observe(&ev);
                    if let Some(e) = ev["error"]["message"].as_str() {
                        failure::record(Some(failure::midway(&ev["error"])));
                        return Err(crate::providers::redact::scrub(format!("Provider error: {e}")));
                    }
                    cut |= ev["choices"][0]["finish_reason"] == "length";
                    let delta = &ev["choices"][0]["delta"];
                    let changed = ev["id"].as_str().is_some_and(|id| {
                        generation.replace(id.to_owned()).is_some_and(|old| old != id)
                    });
                    let start = delta["role"] == "assistant" && delta["content"].as_str().unwrap_or_default().is_empty();
                    if changed || (start && !deltas.text.is_empty()) {
                        if !on_text("") { return Err(EARLY.into()); }
                        deltas = Default::default();
                    }
                    if let Some(t) = delta["content"].as_str() {
                        let t = deltas.append(delta["offset"].as_u64().or_else(|| ev["offset"].as_u64()), t)?;
                        if !t.is_empty() && !on_text(t) {
                            return Err(EARLY.into());
                        }
                    }
                }
                Ok(())
            });
            match &result {
                Err(e) if !BRIEF.get() && deltas.text.is_empty() && self.adapt(&body, e) => {}
                _ => break result,
            }
        };
        self.cut = cut;
        crate::providers::usage::record(&self.model, usage);
        result.or_else(|e| if e == EARLY { Ok(()) } else { Err(e) })
        .inspect_err(|_| {
            self.history.pop();
        })?;
        let text = deltas.finish().inspect_err(|_| { self.history.pop(); })?;
        self.history.push(json!({"role":"assistant","content":text}));
        Ok(text)
    }
}

#[test]
fn each_service_gets_the_fields_it_knows() {
    let at = |provider: &str, base: &str| OpenAi::build(provider, base, "m", vec![], "rules");
    let ask = |m: &OpenAi, set: Option<&str>| m.body(m.effort_from(set.map(str::to_owned)));
    let mut router = at("openrouter", "https://openrouter.ai/api/v1");
    let body = ask(&router, None);
    assert_eq!((&body["reasoning"]["effort"], &body["max_tokens"]), (&json!("none"), &json!(4000)));
    assert_eq!(ask(&router, Some("medium"))["reasoning"]["effort"], "medium");
    // A model that cannot leave thinking out is asked for a little, once and for all.
    assert!(router.adapt(&body, "Provider error 400: Reasoning is mandatory for this model"));
    assert_eq!(ask(&router, None)["reasoning"]["effort"], "low");
    assert!(!router.adapt(&ask(&router, None), "Provider error 400: Reasoning is mandatory for this model"));
    let openai = ask(&at("openai", "https://api.openai.com/v1"), None);
    assert_eq!((&openai["reasoning_effort"], &openai["max_completion_tokens"]), (&json!("none"), &json!(1500)));
    assert!(openai.get("temperature").is_none() && openai.get("max_tokens").is_none());
    // A server of one's own may not know effort at all: only when asked for, and not again after a no.
    let mut own = at("lab", "http://127.0.0.1:8000/v1");
    assert!(ask(&own, None).get("reasoning_effort").is_none());
    let body = ask(&own, Some("low"));
    assert_eq!(body["reasoning_effort"], "low");
    assert!(own.adapt(&body, "Unrecognized request argument: reasoning_effort"));
    assert!(ask(&own, Some("low")).get("reasoning_effort").is_none());
}
