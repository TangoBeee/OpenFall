use super::*;

// ---------------------------------------------------------------- OpenAI-compatible

#[derive(Default)]
struct Calls { parts: Vec<(String, String)>, invalid: bool }
impl Calls {
    fn push(&mut self, delta: &Value) {
        for (i, call) in delta["tool_calls"].as_array().into_iter().flatten().enumerate() {
            let index = call["index"].as_u64().unwrap_or(i as u64);
            if index == self.parts.len() as u64 { self.parts.push(Default::default()); }
            let Some((name, args)) = self.parts.get_mut(index as usize) else { self.invalid = true; return };
            let f = &call["function"];
            name.push_str(f["name"].as_str().unwrap_or_default());
            args.push_str(f["arguments"].as_str().unwrap_or_default());
        }
    }

    /// Is there nothing in it that could be carried out?
    fn lost(&self) -> bool {
        let text = Self { parts: self.parts.clone(), invalid: self.invalid }.written();
        self.invalid || crate::engine::lines::unreadable(&text)
    }
    fn written(self) -> String {
        let calls: Vec<_> = self.parts.into_iter().map(|(name, arguments)| json!({"name":name, "arguments":arguments})).collect();
        json!({"tool_calls":calls}).to_string()
    }
}

/// There are no tools to call here: every command is a line of text.
const PLAINLY: &str = "(That was the call of a tool, and it arrived empty. There are no tools. Write the command itself as a plain line of text, such as: click 3)";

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
    const DEFAULT: &'static str = "gpt-6-luna";
    pub(super) fn new(provider: &str, model: &str, system: &str) -> Result<Self> {
        #[cfg(target_os = "android")]
        if matches!(provider, "openai" | "openrouter") {
            // The app adds the key, which never comes here.
            let own = env::var("OPENAI_BASE_URL").unwrap_or_else(|_| "https://api.openai.com/v1".into());
            let (base, usual) = if provider == "openai" { (own.as_str(), Self::DEFAULT) } else { ("https://openrouter.ai/api/v1", super::models::ROUTER_DEFAULT) };
            return Ok(Self::build(provider, base, if model.is_empty() { usual } else { model }, vec![], system));
        }
        let (base, key, default_model) = match provider {
            "openrouter" => (
                "https://openrouter.ai/api/v1".into(),
                env::var("OPENROUTER_API_KEY").ok().or_else(|| stored_key("openrouter")),
                super::models::ROUTER_DEFAULT,
            ),
            _ => (
                env::var("OPENAI_BASE_URL").unwrap_or_else(|_| "https://api.openai.com/v1".into()),
                env::var("OPENAI_API_KEY").ok().or_else(|| stored_key("openai")),
                Self::DEFAULT,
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
            vision: matches!(provider, "openai" | "openrouter" | super::plan::NAME) || asked_for_pictures(),
            image: None,
            cut: false, careful: false, ponder: false, must_think: false, refused: vec![], room: None,
            #[cfg(feature = "realtime")]
            socket: None,
        }
    }
    fn hosted(&self) -> bool { self.url.starts_with("https://api.openai.com/") }
    /// The service whose licence is paid by the month, not by the word.
    fn plan(&self) -> bool { super::plan::owns(&self.url) }
    fn router(&self) -> bool {
        self.url.strip_prefix("https://").and_then(|s| s.split_once('/'))
            .is_some_and(|(authority, _)| authority.split(':').next().is_some_and(|host| host.eq_ignore_ascii_case("openrouter.ai")))
    }
    /// Short replies only. Most screens make the next steps plain, and thinking about them
    /// doubles the time of a turn. The loop asks for care when something went wrong.
    /// OPENFALL_EFFORT overrides.
    fn effort(&self) -> Option<String> { self.effort_from(super::requested_effort()) }
    fn effort_from(&self, set: Option<String>) -> Option<String> {
        // Not every server knows the field: elsewhere it is sent only when the person asks for it.
        if set.is_none() && !self.hosted() && !self.router() && !self.plan() { return None; }
        let effort = set.unwrap_or_else(|| if self.ponder { "medium" } else if self.careful { "low" } else { "none" }.into());
        if effort == "none" && self.must_think { return Some("low".into()); }
        (!effort.is_empty() && effort != "default").then_some(effort)
    }
    fn body(&self, effort: Option<String>) -> Value {
        let mut body = json!({"model":self.model,"stream":true,"messages":self.history});
        if self.hosted() || self.router() { body["stream_options"] = json!({"include_usage":true}); }
        // The hosted OpenAI models reject or ignore `temperature`; other servers keep it.
        // Always the likeliest word is right for steps. In the many numbers of a picture small models then
        // go round in circles.
        if !self.hosted() { body["temperature"] = if self.history.last().is_some_and(|m| m["content"].to_string().contains(&crate::agent::craft::DRAWING[..40])) { json!(0.5) } else { json!(0) }; }
        if self.router() {
            let id = self.model.to_ascii_lowercase();
            if id.starts_with("anthropic/claude-") {
                let messages = body["messages"].as_array_mut().unwrap();
                for i in [0, messages.len() - 1] {
                    let content = &mut messages[i]["content"];
                    if content.is_string() { *content = json!([{"type":"text","text":content}]); }
                    if let Some(block) = content.as_array_mut().and_then(|a| a.last_mut()) {
                        block["cache_control"] = json!({"type":"ephemeral"});
                    }
                }
            } else if !id.starts_with("google/gemini-") && !(id.starts_with("openai/gpt-") && !id.starts_with("openai/gpt-oss")) {
                // Unknown weights get the private route too. Never retry without it.
                body["provider"] = json!({"zdr":true,"data_collection":"deny"});
                if id.split(':').next() == Some(super::models::ROUTER_DEFAULT) {
                    body["provider"]["only"] = json!(["fireworks","baseten","inference-net","modal","morph","together"]);
                    body["service_tier"] = json!("ultrafast");
                }
            }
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
        if body.get("service_tier").is_some() && ["service_tier", "service tier", "ultrafast", "unsupported field", "unrecognized request argument"].iter().any(|w| error.contains(w)) {
            self.refused.push("service_tier");
        } else if error.contains("temperature") && body.get("temperature").is_some() {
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
        crate::providers::usage::record(&self.model, usage, !self.headers.is_empty());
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
/// So many seconds it may think before it is asked to answer without.
const THOUGHT: u64 = 20;
const ENOUGH: &str = "\u{0}enough";
fn only_thinks(delta: &Value) -> bool {
    delta["content"].as_str().unwrap_or_default().is_empty() && ["reasoning", "reasoning_content"].iter().any(|k| delta[*k].as_str().is_some_and(|t| !t.is_empty()))
}
#[test]
fn thoughts_are_told_from_an_answer() {
    assert!(only_thinks(&json!({"content":"","reasoning":"Hmm"})) && only_thinks(&json!({"content":null,"reasoning_content":"Hmm"})));
    assert!(!only_thinks(&json!({"content":"done","reasoning":"Hmm"})) && !only_thinks(&json!({"role":"assistant","content":""})));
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
        let paid = !self.headers.is_empty() && !self.plan();
        if paid { super::limit::begin(gate)?; }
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
        let mut unnamed = false;
        let mut calls = Calls::default();
        let mut complete = false;
        let mut plainly = false;
        // Thoughts without an end help nobody: after a while it is asked to answer right away.
        let mut enough = !self.router() || super::requested_effort().is_some();
        let result = loop {
            let effort = self.effort();
            let hurried = enough && self.router() && super::requested_effort().is_none();
            let mut body = self.body(if hurried { Some(if self.must_think { "low" } else { "none" }.into()) } else { effort });
            if plainly { if let Some(all) = body["messages"].as_array_mut() { all.push(json!({"role":"user","content":PLAINLY})); } }
            let asked = std::time::Instant::now();
            let result = post_stream(&self.url, &self.headers, &body, gate, &mut |line| {
                let Some(data) = line.strip_prefix("data:") else { return Ok(()) };
                let data = data.trim();
                if data == "[DONE]" {
                    return Ok(());
                }
                if let Ok(ev) = serde_json::from_str::<Value>(data) {
                    usage.observe(&ev);
                    if let Some(e) = ev["error"]["message"].as_str() {
                        return Err(failure::inside(&ev["error"], format!("Provider error: {e}")));
                    }
                    cut |= ev["choices"][0]["finish_reason"] == "length";
                    let delta = &ev["choices"][0]["delta"];
                    let changed = ev["id"].as_str().is_some_and(|id| {
                        generation.replace(id.to_owned()).is_some_and(|old| old != id)
                    });
                    // Some services name the role in every piece, the empty last one too: that starts nothing over.
                    let named = delta["role"] == "assistant";
                    let start = named && unnamed && delta["content"].as_str().unwrap_or_default().is_empty();
                    unnamed |= !named && delta["content"].is_string();
                    if changed || (start && !deltas.text.is_empty()) {
                        if !on_text("") { return Err(EARLY.into()); }
                        deltas = Default::default();
                        calls = Calls::default();
                        complete = false;
                    }
                    calls.push(delta);
                    if !enough && deltas.text.is_empty() && calls.parts.is_empty() && only_thinks(delta) && asked.elapsed().as_secs() >= THOUGHT { return Err(ENOUGH.into()); }
                    if let Some(reason) = ev["choices"][0]["finish_reason"].as_str() { complete = matches!(reason, "tool_calls" | "stop"); }
                    if let Some(t) = delta["content"].as_str() {
                        let t = deltas.append(delta["offset"].as_u64().or_else(|| ev["offset"].as_u64()), t)?;
                        if !t.is_empty() && !on_text(t) {
                            return Err(EARLY.into());
                        }
                    }
                }
                Ok(())
            });
            // It wrote its command as the call of a tool, and what arrived of that cannot be used. Nothing was
            // done yet: the same question once more, in plain lines.
            if result.is_ok() && !plainly && !cut && deltas.text.trim().is_empty() && !calls.parts.is_empty() && calls.lost() {
                (plainly, complete) = (true, false);
                calls = Calls::default();
                super::extra();
                continue;
            }
            match &result {
                Err(e) if e == ENOUGH => { enough = true; cut = false; super::extra(); }
                Err(e) if !BRIEF.get() && deltas.text.is_empty() && self.adapt(&body, e) => {}
                _ => break result,
            }
        };
        self.cut = cut;
        crate::providers::usage::record(&self.model, usage, paid);
        result.or_else(|e| if e == EARLY { Ok(()) } else { Err(e) })
        .inspect_err(|_| {
            self.history.pop();
        })?;
        let mut text = deltas.finish().inspect_err(|_| { self.history.pop(); })?;
        // Feed a complete batch to the same reader as written calls. Never run two versions.
        if complete && !cut && text.trim().is_empty() && !calls.invalid && !calls.parts.is_empty() {
            text = calls.written();
            on_text(&text);
        }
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

#[test]
fn router_keeps_privacy_and_caches_claude() {
    let at = |model| OpenAi::build("openrouter", "https://openrouter.ai/api/v1", model, vec![], "rules");
    let mut quick = at(super::models::ROUTER_DEFAULT);
    let first = quick.body(None);
    assert_eq!(first["service_tier"], "ultrafast");
    assert_eq!(first["provider"]["only"].as_array().unwrap().len(), 6);
    assert!(quick.adapt(&first, "unsupported service_tier"));
    let again = quick.body(None);
    assert!(again.get("service_tier").is_none());
    assert_eq!(again["provider"], first["provider"]);
    assert_eq!(again["model"], first["model"]);
    let base = super::models::base_url("https://OpenRouter.ai:443/api/v1").unwrap();
    let custom = OpenAi::build("openai", &base, "unknown/model", vec![], "rules");
    assert_eq!(custom.body(None)["provider"], json!({"zdr":true,"data_collection":"deny"}));
    let chosen = at("qwen/example").body(None);
    assert_eq!(chosen["provider"], json!({"zdr":true,"data_collection":"deny"}));
    assert_eq!(chosen["model"], "qwen/example");
    assert!(chosen.get("service_tier").is_none());
    let mut claude = at("anthropic/claude-haiku-5.5");
    claude.history.push(json!({"role":"user","content":"task"}));
    claude.history.push(json!({"role":"assistant","content":"click 1"}));
    claude.history.push(json!({"role":"user","content":[{"type":"image_url"},{"type":"text","text":"next"}]}));
    let body = claude.body(None);
    assert!(body.get("provider").is_none() && body.get("service_tier").is_none());
    for (i,j) in [(0,0),(3,1)] { assert_eq!(body["messages"][i]["content"][j]["cache_control"]["type"], "ephemeral"); }
    assert_eq!(body["messages"][1]["content"], "task");
    assert_eq!(claude.history[0]["content"], "rules");
}

#[test]
fn batch_replay_tool_calls() {
    let mut c = Calls::default();
    c.push(&json!({"tool_calls":[{"index":0,"function":{"name":"click","arguments":"{\"id\":"}}]}));
    c.push(&json!({"tool_calls":[{"index":0,"function":{"arguments":"5}"}},{"index":1,"function":{"name":"done","arguments":"{\"text\":\"Ready\"}"}}]}));
    let mut stream = crate::engine::stream_guard::Guard::default();
    assert!(stream.push(&c.written()).is_empty());
    assert_eq!(stream.tail().unwrap(), "click 5\ndone \"Ready\"");
}
