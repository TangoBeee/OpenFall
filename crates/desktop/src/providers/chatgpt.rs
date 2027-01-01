//! ChatGPT as the AI, paid with the person's own plan, the way OpenAI documents it for open programs that run on
//! somebody's own computer: "Sign in with ChatGPT". This program gets its own permission, which the person can
//! take back at any time; the sign-ins of other programs are never touched.
#![cfg_attr(target_os = "android", allow(dead_code))]
use super::{signin::{self, Door}, socket::{item, Socket}, *};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const NAME: &str = "chatgpt";
const SCOPE: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const PLAN: &str = "chatgpt.tokens.use.direct";
const BACK: &str = "/auth/callback";
/// Not a name of this program, only where a new one is given.
const NEW: &str = "dynamic_agent_client";
const AWAY: &str = "I can’t reach ChatGPT. Check your internet, then try again.";

/// Where the service is. A test has its own.
#[derive(Clone)]
struct Place { auth: String, api: String, file: PathBuf }
impl Place {
    fn real() -> Result<Self> {
        let file = config_dir().ok_or("No config folder")?.join("chatgpt.json");
        // For tests, a service on this computer and only there.
        #[cfg(debug_assertions)]
        if let Some(own) = env::var("OPENFALL_CHATGPT").ok().filter(|u| u.starts_with("http://127.0.0.1:")) { return Ok(Self { auth: own.clone(), api: format!("{own}/v1"), file }); }
        Ok(Self { auth: "https://auth.openai.com".into(), api: "https://api.openai.com/v1".into(), file })
    }
    fn resource(&self) -> &str { "https://api.openai.com/v1" }
    fn read(&self) -> Record { fs::read(&self.file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
    fn write(&self, r: &Record) -> Result<()> { signin::keep(&self.file, &serde_json::to_vec(r).map_err(|e| e.to_string())?) }
    /// Every request is a program of its own, and a used permission is good only once: one renews it at a time.
    fn alone(&self) -> Result<fs::File> {
        let wrong = |_| "The ChatGPT sign-in could not be read.".to_string();
        if let Some(dir) = self.file.parent() { fs::create_dir_all(dir).map_err(wrong)?; }
        let f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(self.file.with_extension("lock")).map_err(wrong)?;
        f.lock().map_err(wrong)?;
        Ok(f)
    }
}

/// What is kept on this computer. After signing out only the first two stay: they say nothing about a person.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Record { host: String, client: String, issuer: String, subject: String, id_token: String, access: String, refresh: String, expires: u64, renew_from: u64, models: Value }

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

// ---------------------------------------------------------------- who signed in

fn unbase(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut held, mut bits) = (vec![], 0u32, 0);
    for c in s.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'-' => 62, b'_' => 63, _ => return None };
        held = (held << 6 | v as u32) & 0xff_ffff;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((held >> bits) as u8); }
    }
    Some(out)
}
/// Whose it is, only if OpenAI signed it, for this program and for this very question.
fn person(token: &str, keys: &Value, client: &str, nonce: Option<&str>, now: u64) -> Option<String> {
    let (signed, signature) = token.rsplit_once('.')?;
    let (head, claims) = signed.split_once('.')?;
    let part = |s: &str| serde_json::from_slice::<Value>(&unbase(s)?).ok();
    let (head, claims) = (part(head)?, part(claims)?);
    if head["alg"] != "RS256" { return None; }
    let key = keys["keys"].as_array()?.iter().find(|k| k["kid"] == head["kid"] && k["kty"] == "RSA")?;
    let (n, e) = (unbase(key["n"].as_str()?)?, unbase(key["e"].as_str()?)?);
    ring::signature::RsaPublicKeyComponents { n: &n, e: &e }.verify(&ring::signature::RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &unbase(signature)?).ok()?;
    let meant = claims["aud"] == client || claims["aud"].as_array().is_some_and(|a| a.iter().any(|a| a == client));
    let right = meant && claims["iss"] == "https://auth.openai.com" && claims["exp"].as_u64()? + 60 > now && nonce.is_none_or(|n| claims["nonce"] == n);
    claims["sub"].as_str().filter(|s| right && !s.is_empty()).map(str::to_owned)
}

// ---------------------------------------------------------------- in and out

fn page(at: &Place, r: &Record, back: &str, state: &str, nonce: &str, verifier: &str) -> String {
    let proof = signin::challenge(verifier);
    let mut asks = vec![("client_id", if r.client.is_empty() { NEW } else { &r.client }), ("ext_agent_host_id", r.host.as_str()), ("response_type", "code"), ("redirect_uri", back),
        ("scope", SCOPE), ("resource", at.resource()), ("state", state), ("nonce", nonce), ("code_challenge_method", "S256"), ("code_challenge", &proof)];
    if r.client.is_empty() { asks.push(("agent_name_hint", "Openfall")); }
    format!("{}/api/accounts/authorize?{}", at.auth, signin::query(&asks))
}
fn enter(at: &Place, client: &str, code: &str, verifier: &str, nonce: &str, back: &str, r: &mut Record) -> Result<()> {
    const NO: &str = "ChatGPT did not accept this sign-in. Try again.";
    if !r.client.is_empty() && r.client != client || client.is_empty() || client == NEW { return Err(NO.into()); }
    let got = signin::form(&format!("{}/api/accounts/oauth/token", at.auth), &[("grant_type", "authorization_code"), ("client_id", client), ("code", code), ("code_verifier", verifier), ("redirect_uri", back), ("resource", at.resource())]);
    let v = match got { Some((200, v)) => v, Some((500.., _)) => return Err("ChatGPT has trouble just now. Try again in a minute.".into()), Some(_) => return Err(NO.into()), None => return Err(AWAY.into()) };
    let keys: Value = short(&format!("{}/.well-known/jwks.json", at.auth), &[], None, "10").ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or(AWAY)?;
    let id = v["id_token"].as_str().unwrap_or_default();
    let subject = person(id, &keys, client, Some(nonce), now()).ok_or(NO)?;
    if !v["scope"].as_str().unwrap_or_default().split(' ').any(|s| s == PLAN) { return Err("You signed in, but did not allow Openfall to use your ChatGPT plan. Sign in again and allow it, or add an API key.".into()); }
    (r.client, r.issuer, r.subject) = (client.into(), "https://auth.openai.com".into(), subject);
    take(r, &v).ok_or(NO.into())
}
/// The new permission in place of the old one.
fn take(r: &mut Record, v: &Value) -> Option<()> {
    let text = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    r.access = text("access_token")?;
    // It is written into a header.
    if r.access.chars().any(|c| c.is_whitespace() || c.is_control()) { return None; }
    if let Some(new) = text("refresh_token") { r.refresh = new; }
    if let Some(new) = text("id_token") { r.id_token = new; }
    r.expires = now() + v["expires_in"].as_u64().unwrap_or(3600);
    r.renew_from = v["earliest_refresh_at"].as_u64().unwrap_or(0);
    for secret in [&r.access, &r.refresh, &r.id_token] { redact::register(secret); }
    (!r.refresh.is_empty()).then_some(())
}
/// The models of this account, as the list came, with only what is needed of it.
fn offered(at: &Place, access: &str) -> Option<Value> {
    let all: Value = serde_json::from_slice(&short(&format!("{}/models", at.api), &[format!("authorization: Bearer {access}")], None, "10").ok()?).ok()?;
    let rows: Vec<_> = all["models"].as_array()?.iter().map(|m| json!({"slug":m["slug"],"visibility":m["visibility"],"description":m["description"],"supported_reasoning_levels":m["supported_reasoning_levels"]})).collect();
    (!rows.is_empty()).then(|| json!({"models":rows}))
}

pub(super) fn sign_in() -> Result<String> {
    let at = Place::real()?;
    let mut r = at.read();
    if r.host.is_empty() {
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).map_err(|_| "This computer gave no random numbers.")?;
        (b[6], b[8]) = (b[6] & 0x0f | 0x40, b[8] & 0x3f | 0x80);
        let hex: String = b.iter().map(|b| format!("{b:02x}")).collect();
        r.host = format!("urn:uuid:{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]);
        at.write(&r)?;
    }
    let (verifier, state, nonce) = (signin::random(48)?, signin::random(24)?, signin::random(24)?);
    let door = Door::open(1455, BACK)?;
    let back = format!("http://127.0.0.1:{}{BACK}", door.port);
    signin::browse(&page(&at, &r, &back, &state, &nonce, &verifier))?;
    let came = door.wait(&state, Duration::from_secs(5 * 60))?;
    let client = came.get("client_id").unwrap_or(&r.client).to_owned();
    let before = r.refresh.clone();
    enter(&at, &client, came.get("code").unwrap_or_default(), &verifier, &nonce, &back, &mut r)?;
    if let Some(models) = offered(&at, &r.access) { r.models = models; }
    let _alone = at.alone()?;
    at.write(&r)?;
    if !before.is_empty() && before != r.refresh { revoke(&at, &r.client, &before); }
    Ok("You’re using your ChatGPT plan now. What it does here counts towards the limits of that plan.".into())
}
fn revoke(at: &Place, client: &str, token: &str) -> bool {
    signin::form(&format!("{}/api/accounts/oauth/revoke", at.auth), &[("token", token), ("token_type_hint", "refresh_token"), ("client_id", client)]).is_some_and(|(code, _)| code == 200)
}
pub(crate) fn sign_out(what: &str) -> Result<String> {
    if what != NAME { return Err("Choose chatgpt. Other keys are removed where they are kept.".into()); }
    out(&Place::real()?)
}
fn out(at: &Place) -> Result<String> {
    let _alone = at.alone()?;
    let r = at.read();
    if r.refresh.is_empty() { return Ok("You are not signed in to ChatGPT here.".into()); }
    let told = revoke(at, &r.client, &r.refresh);
    at.write(&Record { host: r.host, client: r.client, ..Default::default() })?;
    Ok(if told { "Signed out of ChatGPT." } else { "Signed out on this computer. ChatGPT could not be told: remove Openfall in your ChatGPT settings too." }.into())
}
pub(crate) fn signed_in() -> bool { Place::real().is_ok_and(|p| !p.read().refresh.is_empty()) }
/// The list for the menu, the usual one first.
pub(crate) fn models() -> (Vec<String>, Option<String>) { Place::real().map(|p| super::models::choice(p.read().models.to_string().as_bytes())).unwrap_or_default() }

/// A permission that is good for the next minutes. `not` is one that was just refused.
fn access(at: &Place, not: Option<&str>) -> Result<Record> {
    // On the phone the app signs in, keeps the permission and adds it to every request. It never comes here.
    if cfg!(target_os = "android") {
        let models = env::var("OPENFALL_CHATGPT_MODELS").ok().and_then(|m| serde_json::from_str(&m).ok()).unwrap_or_default();
        return Ok(Record { access: "in the app".into(), models, ..Default::default() });
    }
    let good = |r: &Record| !r.access.is_empty() && r.expires > now() + 120 && not != Some(r.access.as_str());
    let known = |r: Record| { for s in [&r.access, &r.refresh, &r.id_token] { redact::register(s); } r };
    let r = at.read();
    if r.refresh.is_empty() { return Err(failure::CHATGPT_AGAIN.into()); }
    if good(&r) { return Ok(known(r)); }
    let _alone = at.alone()?;
    // Another request may have renewed it meanwhile.
    let mut r = known(at.read());
    if r.refresh.is_empty() { return Err(failure::CHATGPT_AGAIN.into()); }
    let still = not != Some(r.access.as_str()) && r.expires > now() + 5;
    if good(&r) || still && now() < r.renew_from { return Ok(r); }
    match signin::form(&format!("{}/api/accounts/oauth/token", at.auth), &[("grant_type", "refresh_token"), ("client_id", &r.client), ("refresh_token", &r.refresh), ("resource", at.resource())]) {
        Some((200, v)) => {
            take(&mut r, &v).ok_or(AWAY)?;
            at.write(&r)?;
            if let Some(models) = offered(at, &r.access) { r.models = models; at.write(&r)?; }
            Ok(r)
        }
        Some((_, v)) if ["invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused"].iter().any(|e| v["error"] == *e || v["error"]["code"] == *e) => {
            at.write(&Record { host: r.host, client: r.client, ..Default::default() })?;
            Err(failure::CHATGPT_AGAIN.into())
        }
        _ if still => Ok(r),
        got => {
            failure::record(Some(failure::Failure { network: got.is_none(), status: got.map(|(code, _)| code), ..Default::default() }));
            Err(AWAY.into())
        }
    }
}

// ---------------------------------------------------------------- the model

pub(super) struct ChatGpt { at: Place, token: String, model: String, levels: Option<Vec<String>>, history: Vec<Value>, image: Option<String>, cut: bool, careful: bool, ponder: bool, socket: Option<Socket> }

impl ChatGpt {
    pub(super) fn new(model: &str, system: &str) -> Result<Self> {
        let mut m = Self::at(Place::real()?, model, system)?;
        if !cfg!(target_os = "android") && !BRIEF.get() && env::var("OPENFALL_SOCKET").map_or(true, |v| v != "off") {
            let mut socket = Socket::new(&m.at.api, &m.token);
            socket.warm(&m.body(), &m.history);
            m.socket = Some(socket);
        }
        Ok(m)
    }
    fn at(at: Place, model: &str, system: &str) -> Result<Self> {
        let r = access(&at, None)?;
        let list = r.models.to_string();
        let model = if model.is_empty() { super::models::choice(list.as_bytes()).1.ok_or("ChatGPT offers no model for this account. Pick another AI.")? } else { model.into() };
        // Not "system": that kind is refused here.
        Ok(Self { at, token: r.access, levels: super::models::levels(list.as_bytes(), &model), model, history: vec![json!({"role":"developer","content":system})], image: None, cut: false, careful: false, ponder: false, socket: None })
    }
    /// As little thinking as this model offers, more where it is needed.
    fn effort(&self) -> String {
        if let Some(set) = requested_effort().filter(|e| e != "none") { return set; }
        let least = match &self.levels { Some(l) => ["none", "minimal", "low"].into_iter().find(|w| l.iter().any(|l| l == w)).unwrap_or("low"), None => "low" };
        if self.ponder { "medium" } else if self.careful { "low" } else { least }.into()
    }
    /// The length of an answer cannot be limited on this way.
    fn body(&self) -> Value { json!({"model":self.model,"store":false,"reasoning":{"effort":self.effort()}}) }

    /// One request that brings the whole conversation.
    fn plain(&mut self, gate: &dyn Gate, on: &mut dyn FnMut(&Value) -> Result<()>) -> Result<()> {
        let mut again = false;
        loop {
            let mut body = self.body();
            body["stream"] = json!(true);
            body["input"] = self.history.iter().map(item).collect();
            let (mut aside, mut remarks, mut any, mut ended) = (Value::Null, String::new(), false, false);
            let mut raw = String::new();
            let got = post_stream(&format!("{}/responses", self.at.api), &[format!("authorization: Bearer {}", self.token)], &body, gate, &mut |line| {
                let Some(ev) = line.strip_prefix("data:").and_then(|d| serde_json::from_str::<Value>(d.trim()).ok()) else {
                    if raw.len() < 8192 && !line.starts_with("event:") { raw.push_str(line); }
                    return Ok(());
                };
                match ev["type"].as_str().unwrap_or_default() {
                    "error" | "response.failed" => {
                        let e = if ev["response"]["error"].is_object() { &ev["response"]["error"] } else if ev["error"].is_object() { &ev["error"] } else { &ev };
                        if let Some(words) = told(e["code"].as_str().unwrap_or_default()) { return Err(words); }
                        failure::record(Some(failure::Failure { network: any, retry_after: any.then_some(0), ..failure::midway(e) }));
                        Err(if any { "The AI provider stopped in the middle of its answer. Try again.".into() } else { redact::scrub(format!("Provider error: {}", e["message"].as_str().unwrap_or("no reason given"))) })
                    }
                    "response.output_item.added" if ev["item"]["type"] == "message" => {
                        if ev["item"]["phase"] == "commentary" { aside = ev["output_index"].clone(); }
                        // Two answers are two lines.
                        else if any { return on(&json!({"delta":"\n"})); }
                        Ok(())
                    }
                    "response.output_text.delta" if !aside.is_null() && ev["output_index"] == aside => { remarks.push_str(ev["delta"].as_str().unwrap_or_default()); Ok(()) }
                    "response.output_text.delta" => { any = true; on(&ev) }
                    "response.completed" | "response.incomplete" => {
                        ended = true;
                        if !any && !remarks.is_empty() { on(&json!({"delta":remarks}))?; }
                        on(&ev)
                    }
                    _ => Ok(()),
                }
            });
            let Err(e) = got else {
                if ended { return Ok(()); }
                failure::record(Some(failure::Failure { network: true, retry_after: Some(0), ..Default::default() }));
                return Err("The AI provider stopped in the middle of its answer. Try again.".into());
            };
            if e == EARLY || any { return Err(e); }
            let said: Value = serde_json::from_str(raw.split("__OPENFALL_").next().unwrap_or_default()).unwrap_or(Value::Null);
            let code = said["error"]["code"].as_str().unwrap_or_default();
            if e.starts_with("The provider rejected the key (401)") && !again {
                // Taken back, or too old: one new permission, then the person has to help.
                (again, self.token) = (true, access(&self.at, Some(&self.token))?.access);
                continue;
            }
            if let Some(words) = told(code) { return Err(words); }
            if e.starts_with("The provider rejected the key (401)") { return Err(failure::CHATGPT_AGAIN.into()); }
            if e.starts_with("The provider rejected the key (403)") { return Err(failure::CHATGPT_NOT_HERE.into()); }
            return Err(e);
        }
    }
}
/// Its own words for what has a name there, and whether waiting helps.
fn told(code: &str) -> Option<String> {
    use failure::*;
    let (words, status) = match code {
        "subscription_sharing_usage_limit_exceeded" => (CHATGPT_LIMIT, 429),
        "subscription_sharing_user_not_eligible" | "subscription_sharing_route_not_supported" => (CHATGPT_NOT_HERE, 403),
        "subscription_sharing_invalid_user" | "chatpass_v2_scope_not_authorized" | "chatpass_v2_invalid_authorization_context" => (CHATGPT_AGAIN, 401),
        _ => return None,
    };
    record(Some(Failure { status: Some(status), quota: true, ..Default::default() }));
    Some(words.into())
}

impl Model for ChatGpt {
    fn label(&self) -> String { format!("{NAME} {}", self.model) }
    fn sees(&self) -> bool { true }
    fn truncated(&self) -> bool { self.cut }
    fn careful(&mut self, on: bool) { self.careful = on; }
    fn ponder(&mut self, on: bool) { self.ponder = on; }
    fn thinks(&self) -> bool { self.effort() != "none" }
    fn fresh(&mut self) -> Result<bool> {
        self.history.truncate(1);
        if let Some(s) = self.socket.as_mut() { s.forget(); }
        Ok(true)
    }
    fn see(&mut self, shot: &Shot) -> bool { self.image = Some(shot.data_url()); true }
    fn turn(&mut self, user: &str, gate: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        let old = |h: &mut [Value]| strip_images(h, "image_url", json!({"type":"text","text":"(earlier screenshot removed)"}));
        if !self.socket.as_mut().is_some_and(|s| s.keeps_pictures()) { old(&mut self.history); }
        self.token = access(&self.at, None)?.access;
        self.history.push(match self.image.take() {
            Some(url) => json!({"role":"user","content":[{"type":"image_url","image_url":{"url":url,"detail":"high"}},{"type":"text","text":user}]}),
            None => json!({"role":"user","content":user}),
        });
        let (mut text, mut cut, mut usage) = (String::new(), false, usage::Request::default());
        let mut on = |ev: &Value| -> Result<()> {
            match ev["delta"].as_str() {
                Some(t) => { text.push_str(t); if !t.is_empty() && !on_text(t) { return Err(EARLY.into()); } }
                None => { usage.observe(ev); cut = ev["response"]["incomplete_details"]["reason"] == "max_output_tokens"; }
            }
            Ok(())
        };
        let mut got = Ok(false);
        if let Some(mut socket) = self.socket.take().filter(|s| s.usable()) {
            socket.with_key(&self.token);
            got = socket.ask(&self.body(), &self.history, gate, &mut on);
            self.socket = Some(socket);
        }
        if got == Ok(false) {
            if let Some((_, before)) = self.history.split_last_mut() { old(before); }
            got = self.plain(gate, &mut on).map(|()| true);
        }
        self.cut = cut;
        usage::record(&self.model, usage, false);
        match got {
            Err(e) if e != EARLY => { self.history.pop(); Err(e) }
            _ => { self.history.push(json!({"role":"assistant","content":text})); Ok(text) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Signed once with a key that was thrown away.
    const N: &str = "7R9nbnF6VEb3Ts7VqGn0qKav17V-DYiqsDfNd8bqXOcOTnS55e3-WsCb47jc-68Ud8kh4qDMc4XGiAsSS4W4qPM1KVilqbxvU_fvqBGUkSnz9h_d4oKXJSkM2gdmbgA3uHoSyUwtZ2Y676aG8AauzWsE1Ziy9CwO21cteJ88KIyu5pt4iBgfLNomih2pieHkknTp6VkjQPNZkhDAvnoqBaHAuj73iVtZl0yhObMP0C60ny1OZIo08neSNxXWzumAn5YhSkK4p7aKcEOf2acLvOVw1nD-pSJgDk5ynuUnNG1Wq7RnJ8bHBmMrtzrGVf71ERnTBWYyyQpDfSJoF_Dj9Q";
    const GOOD: &str = "eyJhbGciOiAiUlMyNTYiLCAia2lkIjogInRlc3QifQ.eyJpc3MiOiAiaHR0cHM6Ly9hdXRoLm9wZW5haS5jb20iLCAiYXVkIjogIm9haWFwcF90ZXN0IiwgInN1YiI6ICJ1c2VyLTEiLCAibm9uY2UiOiAibi0xIiwgImV4cCI6IDQxMDI0NDQ4MDB9.xNjwC1zO7nJlvsmlC0eioo-2G49KL2RMf_65UjbdvECde8vgTe_XUXw808yMRg6CGEyloeVuHKpexeV_WaUx1ywI22vjvYyNsuWc4KGtOhHVGC_2HFEJqFEn1MFiwONJMNbQ1YRwKMEjtEbpfhQEv_cKE6rTLDJUTbsp7V5aPwSxx1GiX9AHhKbsJYZt7tbDNlsabYM956nck7SIAy8hDc6_nxpZ_hBvllAsXE7OBELLPfwL5mBGgvcL42N4ux1QmUNupWwhQFICtIzIU9gbm-dSsNMSPmppy_D9eDJR_llUfl75SAwYHH2M7HmXqYDtsZzDVDWoLUwp6uTIkeY98w";
    const OTHER: &str = "eyJhbGciOiAiUlMyNTYiLCAia2lkIjogInRlc3QifQ.eyJpc3MiOiAiaHR0cHM6Ly9hdXRoLm9wZW5haS5jb20iLCAiYXVkIjogIm9haWFwcF90ZXN0IiwgInN1YiI6ICJ1c2VyLTIiLCAibm9uY2UiOiAibi0xIiwgImV4cCI6IDQxMDI0NDQ4MDB9.fUIoAgYElMI23OzJ4gV5oPtaTIBy2i1YbA1OHZv5Ei8pCTtizCb2-q1RTHN_7McHWqByO7PvBBOIGfUZiWYFKCrpEwod6EbjvSb7TZFSXLSQi2yALe3YiJgYiJNWXFmzW32Q-wayarVvJ7tzMRe8OJnm_h86043iUpvEcDaxwQuyfokdVHTL9eIISk8eOtHObhKbyPxwtBukPMwf6l3X6mPEhNTFi0DIuOvJzV7YSOP-yFrA3U7tfKoQzxXkxNeLpik1T7Htmh93SEMkidqg-IR66IMvN8hyaaTjJHHyvLWOyw61yMxzSgAT9E0l7CgEiRZhYnTDKF718-eTFtiCMA";
    struct Go;
    impl Gate for Go {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }
    fn keys() -> Value { json!({"keys":[{"kty":"RSA","kid":"old","n":"AQAB","e":"AQAB"},{"kty":"RSA","kid":"test","n":N,"e":"AQAB"}]}) }
    fn list() -> Value { json!({"models":[{"slug":"big","visibility":"list","description":"Our most capable model."},{"slug":"quick","visibility":"list","description":"Fast, for everyday work.","supported_reasoning_levels":[{"effort":"low"},{"effort":"high"}]},{"slug":"secret","visibility":"hide"}]}) }
    fn tokens(n: u32) -> Value { json!({"access_token":format!("access-{n}"),"refresh_token":format!("refresh-{n}"),"id_token":GOOD,"token_type":"Bearer","expires_in":3600,"scope":SCOPE}) }
    /// A place of its own, signed in with a permission that is good for so many seconds.
    fn place(root: &str, left: u64) -> Place {
        let dir = env::temp_dir().join(format!("openfall-test-chatgpt-{}", signin::random(8).unwrap()));
        let at = Place { auth: root.into(), api: format!("{root}/v1"), file: dir.join("chatgpt.json") };
        at.write(&Record { host: "urn:uuid:x".into(), client: "oaiapp_test".into(), access: "access-0".into(), refresh: "refresh-0".into(), expires: now() + left, models: list(), ..Default::default() }).unwrap();
        at
    }
    fn gone(at: &Place) { let _ = fs::remove_dir_all(at.file.parent().unwrap()); }
    fn sse(events: &[Value]) -> String { events.iter().map(|e| format!("event: x\ndata: {e}\n\n")).collect() }
    fn says(words: &str) -> String { sse(&[json!({"type":"response.created"}), json!({"type":"response.output_text.delta","output_index":0,"delta":words}), json!({"type":"response.completed","response":{"id":"r","usage":{"input_tokens":9,"output_tokens":2}}})]) }
    fn no(code: &str) -> String { json!({"error":{"code":code,"message":"a reason"}}).to_string() }

    #[test]
    fn only_what_openai_signed_for_this_question_says_who_it_is() {
        let who = |t: &str, client: &str, nonce: &str, at: u64| person(t, &keys(), client, Some(nonce), at);
        assert_eq!(who(GOOD, "oaiapp_test", "n-1", 1_800_000_000).as_deref(), Some("user-1"));
        for (client, nonce, at) in [("oaiapp_other", "n-1", 1_800_000_000), ("oaiapp_test", "n-2", 1_800_000_000), ("oaiapp_test", "n-1", 5_000_000_000)] { assert!(who(GOOD, client, nonce, at).is_none()); }
        // Somebody else's words under this signature.
        let (a, b): (Vec<_>, Vec<_>) = (GOOD.split('.').collect(), OTHER.split('.').collect());
        assert!(who(&[a[0], b[1], a[2]].join("."), "oaiapp_test", "n-1", 1_800_000_000).is_none());
        let none = signin::url64(br#"{"alg":"none","kid":"test"}"#);
        for bad in [format!("{none}.{}.", a[1]), format!("{}.{}.", a[0], a[1]), String::new(), "a.b".into()] { assert!(who(&bad, "oaiapp_test", "n-1", 1).is_none(), "{bad}"); }
    }
    #[test]
    fn a_first_sign_in_gets_a_name_and_a_later_one_uses_it() {
        let at = place("http://127.0.0.1:1", 0);
        let mut r = Record { host: "urn:uuid:h".into(), ..Default::default() };
        let first = page(&at, &r, "http://127.0.0.1:1455/auth/callback", "s", "n", "v");
        assert!(first.contains("client_id=dynamic_agent_client") && first.contains("agent_name_hint=Openfall") && first.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A1455%2Fauth%2Fcallback") && first.contains("resource=https%3A%2F%2Fapi.openai.com%2Fv1") && first.contains("ext_agent_host_id=urn%3Auuid%3Ah"));
        assert!(!first.contains("code_challenge=v"));
        r.client = "oaiapp_test".into();
        let later = page(&at, &r, "b", "s", "n", "v");
        assert!(later.contains("client_id=oaiapp_test") && !later.contains("agent_name_hint"));
        gone(&at);
    }
    #[test]
    fn a_code_becomes_a_permission_only_when_everything_fits() {
        let mut without = tokens(1);
        without["scope"] = json!("openid profile email");
        let (root, seen) = stubs::stub(vec![(200, tokens(1).to_string()), (200, keys().to_string()), (200, tokens(1).to_string()), (200, keys().to_string()), (200, without.to_string()), (200, keys().to_string()), (400, no("invalid_grant"))]);
        let at = place(&root, 0);
        let go = |client: &str, nonce: &str, r: &mut Record| enter(&at, client, "c", "v", nonce, "b", r);
        let mut r = Record::default();
        go("oaiapp_test", "n-1", &mut r).unwrap();
        assert!(r.subject == "user-1" && r.access == "access-1" && r.refresh == "refresh-1" && r.expires > now() + 3000);
        assert!(go("oaiapp_test", "n-9", &mut Record::default()).unwrap_err().contains("did not accept"));
        assert!(go("oaiapp_test", "n-1", &mut Record::default()).unwrap_err().contains("did not allow"));
        assert!(go("oaiapp_test", "n-1", &mut Record::default()).unwrap_err().contains("did not accept"));
        // Another name than the one that is kept, or none: not even asked.
        for client in ["oaiapp_evil", "", NEW] { assert!(go(client, "n-1", &mut r).is_err()); }
        assert_eq!(seen.lock().unwrap().iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["/api/accounts/oauth/token", "/.well-known/jwks.json", "/api/accounts/oauth/token", "/.well-known/jwks.json", "/api/accounts/oauth/token", "/.well-known/jwks.json", "/api/accounts/oauth/token"]);
        gone(&at);
    }
    #[test]
    fn a_permission_is_renewed_once_however_many_ask() {
        let (root, seen) = stubs::stub(vec![(200, tokens(1).to_string()), (200, list().to_string())]);
        let at = place(&root, 30);
        let all: Vec<_> = (0..6).map(|_| { let at = at.clone(); thread::spawn(move || access(&at, None).unwrap().access) }).collect();
        for one in all { assert_eq!(one.join().unwrap(), "access-1"); }
        assert_eq!((seen.lock().unwrap().len(), at.read().refresh), (2, "refresh-1".to_string()));
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; assert_eq!(fs::metadata(&at.file).unwrap().permissions().mode() & 0o777, 0o600); }
        gone(&at);
    }
    #[test]
    fn a_permission_taken_back_asks_to_sign_in_again() {
        let (root, _) = stubs::stub(vec![(400, json!({"error":"refresh_token_reused"}).to_string())]);
        let at = place(&root, 0);
        assert_eq!(access(&at, None).err().unwrap(), failure::CHATGPT_AGAIN);
        let r = at.read();
        assert!(r.refresh.is_empty() && r.access.is_empty() && r.client == "oaiapp_test" && r.host == "urn:uuid:x");
        gone(&at);
        // Nobody there: nothing is thrown away, and one that is still good is used.
        let at = place("http://127.0.0.1:9", 0);
        assert_eq!(access(&at, None).err().unwrap(), AWAY);
        assert_eq!(at.read().refresh, "refresh-0");
        gone(&at);
        let at = place("http://127.0.0.1:9", 60);
        assert_eq!(access(&at, None).unwrap().access, "access-0");
        gone(&at);
    }
    #[test]
    fn a_turn_sends_only_what_this_way_takes() {
        let (root, seen) = stubs::stub(vec![(200, says("click 1")), (200, says("done"))]);
        let at = place(&root, 3600);
        let mut m = ChatGpt::at(at.clone(), "", "rules").unwrap();
        assert_eq!(m.label(), "chatgpt quick");
        assert_eq!(m.turn("one", &Go, &mut |_| true).unwrap(), "click 1");
        m.careful(true);
        assert_eq!(m.turn("two", &Go, &mut |_| true).unwrap(), "done");
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].0, "/v1/responses");
        let body = seen[1].1.as_object().unwrap();
        let mut fields: Vec<_> = body.keys().map(String::as_str).collect();
        fields.sort();
        assert_eq!(fields, ["input", "model", "reasoning", "store", "stream"]);
        assert!(body["store"] == false && body["stream"] == true && body["reasoning"]["effort"] == "low");
        assert_eq!(body["input"].as_array().unwrap().iter().map(|i| i["role"].as_str().unwrap()).collect::<Vec<_>>(), ["developer", "user", "assistant", "user"]);
        gone(&at);
    }
    #[test]
    fn a_refused_permission_is_renewed_and_the_turn_goes_on() {
        let (root, seen) = stubs::stub(vec![(401, json!({"detail":"no"}).to_string()), (200, tokens(1).to_string()), (200, list().to_string()), (200, says("click 1"))]);
        let at = place(&root, 3600);
        assert_eq!(ChatGpt::at(at.clone(), "", "rules").unwrap().turn("one", &Go, &mut |_| true).unwrap(), "click 1");
        assert_eq!(seen.lock().unwrap().len(), 4);
        gone(&at);
    }
    #[test]
    fn a_limit_is_told_in_plain_words_and_not_tried_again() {
        let late = sse(&[json!({"type":"response.failed","response":{"error":{"code":"subscription_sharing_usage_limit_exceeded","message":"x"}}})]);
        for (status, body, words) in [(429, no("subscription_sharing_usage_limit_exceeded"), failure::CHATGPT_LIMIT), (200, late, failure::CHATGPT_LIMIT), (403, no("subscription_sharing_user_not_eligible"), failure::CHATGPT_NOT_HERE), (403, json!({"detail":"region"}).to_string(), failure::CHATGPT_NOT_HERE)] {
            let (root, _) = stubs::stub(vec![(status, body)]);
            let at = place(&root, 3600);
            let mut m = ChatGpt::at(at.clone(), "", "rules").unwrap();
            assert_eq!(m.turn("one", &Go, &mut |_| true).unwrap_err(), words);
            assert_eq!((m.history.len(), failure::told(words)), (1, Some((true, words.to_string()))));
            gone(&at);
        }
    }
    #[test]
    fn half_an_answer_is_no_answer() {
        let (root, _) = stubs::stub(vec![(200, sse(&[json!({"type":"response.output_text.delta","output_index":0,"delta":"click"})]))]);
        let at = place(&root, 3600);
        assert!(ChatGpt::at(at.clone(), "", "rules").unwrap().turn("one", &Go, &mut |_| true).unwrap_err().contains("middle of its answer"));
        gone(&at);
    }
    #[test]
    fn signing_out_takes_the_permission_back() {
        let (root, seen) = stubs::stub(vec![(200, String::new())]);
        let at = place(&root, 3600);
        assert_eq!(out(&at).unwrap(), "Signed out of ChatGPT.");
        assert!(at.read().refresh.is_empty() && !fs::read_to_string(&at.file).unwrap().contains("access-0"));
        assert_eq!(out(&at).unwrap(), "You are not signed in to ChatGPT here.");
        assert_eq!(seen.lock().unwrap()[0].0, "/api/accounts/oauth/revoke");
        gone(&at);
    }
}
