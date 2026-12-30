//! Providers against a small server on this computer that answers the way each vendor documents it.
use super::*;
use crate::engine::session::Session;
use std::{net::TcpListener, sync::{Arc, Mutex}};

struct Go;
impl Gate for Go {
    fn check(&self) -> Result<()> { Ok(()) }
    fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
}

pub(super) type Seen = Arc<Mutex<Vec<(String, Value)>>>;
/// Answers each request with the next reply, and keeps the path and the body of what was asked.
pub(super) fn stub(replies: Vec<(u16, String)>) -> (String, Seen) {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let root = format!("http://{}", door.local_addr().unwrap());
    let seen = Seen::default();
    let log = seen.clone();
    thread::spawn(move || for (status, body) in replies {
        let (mut s, _) = door.accept().unwrap();
        let (mut got, mut buf) = (vec![], [0u8; 65536]);
        let asked = loop {
            let n = s.read(&mut buf).unwrap_or(0);
            got.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&got).into_owned();
            let Some((head, _)) = text.split_once("\r\n\r\n") else { if n == 0 { return } else { continue } };
            let at = head.len() + 4;
            let long = head.to_lowercase().lines().find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok()).unwrap_or(0);
            if got.len() >= at + long || n == 0 {
                break (head.split(' ').nth(1).unwrap_or_default().to_string(), serde_json::from_slice(&got[at..]).unwrap_or(Value::Null));
            }
        };
        log.lock().unwrap().push(asked);
        let _ = write!(s, "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
    });
    (root, seen)
}
fn sse(events: &[Value]) -> String { events.iter().map(|e| format!("data: {e}\n\n")).collect() }
fn lines(events: &[Value]) -> String { events.iter().map(|e| format!("{e}\n")).collect() }

fn show(thinks: bool) -> String {
    let mut can = vec!["completion", "vision"];
    if thinks { can.push("thinking"); }
    json!({"capabilities":can,"model_info":{"general.architecture":"qwen3vl","qwen3vl.context_length":262144}}).to_string()
}
fn says(parts: &[&str]) -> String {
    let mut all: Vec<_> = parts.iter().map(|t| json!({"message":{"role":"assistant","content":t},"done":false})).collect();
    all.push(json!({"message":{"role":"assistant","content":""},"done":true,"done_reason":"stop","prompt_eval_count":900,"eval_count":12}));
    lines(&all)
}

// ---------------------------------------------------------------- models on this computer

#[test]
fn ollama_offers_what_it_has() {
    let tags = json!({"models":[
        {"name":"gpt-oss:20b","modified_at":"2026-10-01T10:00:00Z","details":{"family":"gptoss"}},
        {"name":"llama3.2","modified_at":"2026-12-01T10:00:00Z","details":{"family":"llama"}},
        {"name":"gemma3:4b-it-qat","modified_at":"2026-11-01T10:00:00Z","details":{"family":"gemma3"}},
        // Not for this: one makes vectors, one runs on somebody else's computer, one has no name to pass on.
        {"name":"nomic-embed-text:latest","modified_at":"2026-12-09T10:00:00Z","details":{"family":"nomic-bert"}},
        {"name":"big:cloud","modified_at":"2026-12-09T10:00:00Z","remote_host":"https://ollama.com"},
        {"name":"--bad","modified_at":"2026-12-09T10:00:00Z"},
    ]});
    let (root, seen) = stub(vec![(200, tags.to_string())]);
    assert_eq!(local::ollama_models(&root, "5"), ["llama3.2:latest", "gemma3:4b-it-qat", "gpt-oss:20b"]);
    assert_eq!(seen.lock().unwrap()[0].0, "/api/tags");
}

#[test]
fn lm_studio_offers_what_it_has() {
    let (root, seen) = stub(vec![(200, json!({"data":[{"id":"text-embedding-nomic-embed-text-v1.5"},{"id":"qwen/qwen3-4b"}]}).to_string())]);
    assert_eq!(local::lmstudio_models(&root, "5"), ["qwen/qwen3-4b"]);
    assert_eq!(seen.lock().unwrap()[0].0, "/v1/models");
}

#[test]
fn nobody_listening_costs_no_time() {
    let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let begun = Instant::now();
    assert!(local::ollama_models(&format!("http://{free}"), local::SOON).is_empty());
    // A server that takes the call and then says nothing.
    let stuck = TcpListener::bind("127.0.0.1:0").unwrap();
    assert!(local::ollama_models(&format!("http://{}", stuck.local_addr().unwrap()), local::SOON).is_empty());
    assert!(begun.elapsed() < Duration::from_secs(4), "{:?}", begun.elapsed());
}

#[test]
fn ollama_host_is_read_the_way_ollama_writes_it() {
    for (said, meant) in [
        ("", "http://127.0.0.1:11434"), ("0.0.0.0", "http://127.0.0.1:11434"), ("0.0.0.0:11434", "http://127.0.0.1:11434"),
        ("127.0.0.1:11500", "http://127.0.0.1:11500"), (":11500", "http://127.0.0.1:11500"), ("localhost", "http://localhost:11434"),
        ("http://0.0.0.0:11434/", "http://127.0.0.1:11434"), ("[::]:11434", "http://127.0.0.1:11434"), ("[::1]", "http://[::1]:11434"),
        ("https://models.example.org", "https://models.example.org"), ("https://example.org/ollama/", "https://example.org/ollama"),
    ] {
        assert_eq!(local::ollama_at(said).as_deref(), Ok(meant), "{said}");
    }
    // Without TLS only this computer, as for every other server.
    for said in ["192.168.1.5:11434", "http://example.org", "user:pass@127.0.0.1", "ftp://127.0.0.1"] {
        assert!(local::ollama_at(said).is_err(), "{said}");
    }
}

#[test]
fn ollama_gets_room_and_no_thinking() {
    let (root, seen) = stub(vec![(200, show(true)), (200, says(&["fill 1 \"a", "b\"\n", "done \"ok\"\n"])), (200, says(&["done \"ok\"\n"]))]);
    let mut m = ollama::Ollama::new(&root, "qwen3-vl:2b", "rules").unwrap();
    assert!(m.sees());
    assert!(m.see(&Shot { jpeg: vec![1, 2, 3], ..Default::default() }));
    let mut parts = vec![];
    assert_eq!(m.turn("go", &Go, &mut |t| { parts.push(t.to_string()); true }).unwrap(), "fill 1 \"ab\"\ndone \"ok\"\n");
    assert_eq!(parts.len(), 3, "each piece as it comes");
    m.turn("on", &Go, &mut |_| true).unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!((seen[0].0.as_str(), &seen[0].1["model"]), ("/api/show", &json!("qwen3-vl:2b")));
    let (path, ask) = &seen[1];
    assert_eq!(path, "/api/chat");
    assert_eq!((&ask["options"]["num_ctx"], &ask["think"], &ask["stream"]), (&json!(16384), &json!(false), &json!(true)));
    assert_eq!(ask["options"]["num_predict"], 4000, "some think although they were told not to");
    assert_eq!(ask["messages"][0], json!({"role":"system","content":"rules"}));
    assert_eq!(ask["messages"][1], json!({"role":"user","content":"go","images":["AQID"]}));
    // Only the newest picture is worth its room.
    assert_eq!(seen[2].1["messages"][1], json!({"role":"user","content":"go"}));
}

#[test]
fn ollama_without_a_name_takes_the_newest() {
    let tags = json!({"models":[{"name":"old:8b","modified_at":"2025-01-01T00:00:00Z"},{"name":"new:4b","modified_at":"2026-01-01T00:00:00Z"}]});
    let (root, _) = stub(vec![(200, tags.to_string()), (200, show(false))]);
    assert_eq!(ollama::Ollama::new(&root, "", "rules").unwrap().label(), "ollama new:4b");
    let (root, _) = stub(vec![(404, json!({"error":"model 'x' not found"}).to_string())]);
    let e = ollama::Ollama::new(&root, "x", "rules").err().unwrap();
    assert!(e.contains("ollama pull x"), "{e}");
    let tiny = json!({"capabilities":["completion"],"model_info":{"general.architecture":"llama","llama.context_length":2048}}).to_string();
    let e = ollama::Ollama::new(&stub(vec![(200, tiny)]).0, "x", "rules").err().unwrap();
    assert!(e.contains("too little at once"), "{e}");
    let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let e = ollama::Ollama::new(&format!("http://{free}"), "x", "rules").err().unwrap();
    assert!(e.contains("Start Ollama"), "{e}");
}

#[test]
fn ollama_troubles_are_told() {
    // An error in the middle of a reply that began well can be tried again.
    let (root, _) = stub(vec![(200, show(false)), (200, lines(&[json!({"error":"an error was encountered while running the model"})]))]);
    let e = ollama::Ollama::new(&root, "x", "rules").unwrap().turn("go", &Go, &mut |_| true).unwrap_err();
    assert!(e.contains("while running the model") && failure::take().unwrap().transient(), "{e}");
    // An older server that does not know how to leave thinking out.
    let (root, seen) = stub(vec![(200, show(true)), (400, json!({"error":"think value false is not supported"}).to_string()), (200, says(&["done \"ok\"\n"]))]);
    assert!(ollama::Ollama::new(&root, "x", "rules").unwrap().turn("go", &Go, &mut |_| true).is_ok());
    assert_eq!(seen.lock().unwrap()[2].1.get("think"), None);
    // Cut off at the limit.
    let (root, _) = stub(vec![(200, show(false)), (200, lines(&[json!({"message":{"content":"click"},"done":true,"done_reason":"length"})]))]);
    let mut m = ollama::Ollama::new(&root, "x", "rules").unwrap();
    m.turn("go", &Go, &mut |_| true).unwrap();
    assert!(m.truncated());
}

#[test]
fn a_small_model_starts_a_new_page_in_time() {
    let small = json!({"capabilities":["completion"],"model_info":{"general.architecture":"llama","llama.context_length":8192}}).to_string();
    let (root, seen) = stub(vec![(200, small), (200, says(&["fill 1 \"Buy milk\"\n"])), (200, says(&["done \"Wrote it\"\n"]))]);
    let mut m = ollama::Ollama::new(&root, "x", &"rule ".repeat(4500)).unwrap();
    let mut s = Session::new(Box::<crate::platform::Notes>::default(), true);
    crate::agent::run(&mut s, &Go, "write buy milk", &mut m).unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[1].1["options"]["num_ctx"], 8192, "never more than the model can take");
    let second = seen[2].1["messages"].as_array().unwrap();
    assert_eq!(second.len(), 2, "the rules and one page of notes");
    assert!(second[1]["content"].as_str().unwrap().contains("in the middle of it"));
}

#[test]
fn lm_studio_tells_what_a_model_can_do() {
    let about = json!({"models":[{"key":"qwen/qwen3-4b","capabilities":{"vision":true},"loaded_instances":[{"config":{"context_length":8192}}]},{"key":"blind","capabilities":{"vision":false},"loaded_instances":[]}]}).to_string();
    let names = json!({"data":[{"id":"qwen/qwen3-4b"},{"id":"blind"}]}).to_string();
    let (root, _) = stub(vec![(200, names), (200, about.clone()), (200, about)]);
    let m = OpenAi::lmstudio(&root, "", "rules").unwrap();
    assert_eq!(m.label(), "lmstudio qwen/qwen3-4b");
    assert!(m.sees() && m.holds() < 20_000, "{}", m.holds());
    let m = OpenAi::lmstudio(&root, "blind", "rules").unwrap();
    assert!(!m.sees() && m.holds() > 1_000_000);
}

// ---------------------------------------------------------------- hosted

fn claude(root: &str, model: &str) -> Anthropic {
    let mut m = Anthropic::with(model, "rules", "x-api-key: stub".into());
    m.url = format!("{root}/v1/messages");
    m
}

#[test]
fn claude_goes_on_after_a_fallback_partway() {
    let part = |i: u64, t: &str| json!({"type":"content_block_delta","index":i,"delta":{"type":"text_delta","text":t}});
    let begin = |i: u64, b: Value| json!({"type":"content_block_start","index":i,"content_block":b});
    let first = sse(&[
        json!({"type":"message_start","message":{"usage":{}}}),
        begin(0, json!({"type":"thinking","thinking":"","signature":""})),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"abc"}}),
        begin(1, json!({"type":"text","text":""})), part(1, "click 1\ncli"),
        begin(2, json!({"type":"fallback","from":{"model":"claude-opus-5-5"},"to":{"model":"claude-opus-5"}})),
        begin(3, json!({"type":"thinking","thinking":"","signature":"def"})),
        begin(4, json!({"type":"text","text":""})), part(4, "ck 2\n"),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":20}}),
    ]);
    let (root, seen) = stub(vec![(200, first.clone()), (200, first)]);
    let mut m = claude(&root, "claude-opus-5-5");
    let mut parts = vec![];
    assert_eq!(m.turn("go", &Go, &mut |t| { parts.push(t.to_string()); true }).unwrap(), "click 1\nclick 2\n");
    assert_eq!(parts, ["click 1\ncli", "ck 2\n"], "nothing is taken back");
    m.turn("on", &Go, &mut |_| true).unwrap();
    // What goes back: the thoughts of the first model are left out, all else stays in its place.
    let sent = seen.lock().unwrap()[1].1["messages"][1]["content"].clone();
    let kinds: Vec<_> = sent.as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap().to_string()).collect();
    assert_eq!(kinds, ["text", "fallback", "thinking", "text"]);
}

#[test]
fn trouble_after_a_good_start_is_worth_another_try() {
    let late = |kind: &str| sse(&[json!({"type":"message_start","message":{"usage":{}}}), json!({"type":"error","error":{"type":kind,"message":"Overloaded"}})]);
    for (kind, again) in [("overloaded_error", true), ("rate_limit_error", true), ("api_error", true), ("invalid_request_error", false)] {
        let (root, _) = stub(vec![(200, late(kind))]);
        assert!(claude(&root, "claude-haiku-5-5").turn("go", &Go, &mut |_| true).is_err());
        assert_eq!(failure::take().unwrap().transient(), again, "{kind}");
    }
    for (code, again) in [(json!(429), true), (json!(502), true), (json!("server_error"), true), (json!(403), false)] {
        let (root, _) = stub(vec![(200, sse(&[json!({"id":"a","error":{"code":code,"message":"Provider disconnected"},"choices":[{"delta":{"content":""},"finish_reason":"error"}]})]))]);
        assert!(OpenAi::build("openrouter", &root, "m", vec![], "rules").turn("go", &Go, &mut |_| true).is_err());
        assert_eq!(failure::take().unwrap().transient(), again, "{code}");
    }
}

#[test]
fn a_field_a_server_refuses_is_left_out_from_then_on() {
    let ok = || (200, sse(&[json!({"id":"a","choices":[{"delta":{"content":"done \"ok\"\n"}}]})]));
    let (root, seen) = stub(vec![(400, json!({"error":{"message":"Unsupported parameter: temperature"}}).to_string()), ok(), ok()]);
    let mut m = OpenAi::build("lab", &root, "m", vec![], "rules");
    m.turn("go", &Go, &mut |_| true).unwrap();
    m.turn("on", &Go, &mut |_| true).unwrap();
    let asked: Vec<_> = seen.lock().unwrap().iter().map(|(_, b)| b.get("temperature").is_some()).collect();
    assert_eq!(asked, [true, false, false]);
}

#[test]
fn a_role_in_every_piece_does_not_start_the_reply_over() {
    let piece = |text: &str, end: Value| json!({"id":"a","choices":[{"delta":{"role":"assistant","content":text},"finish_reason":end}]});
    let (root, _) = stub(vec![(200, sse(&[piece("", Value::Null), piece("open ", Value::Null), piece("\"Notes\"", Value::Null), piece("", json!("stop"))]))]);
    assert_eq!(OpenAi::build("openrouter", &root, "m", vec![], "rules").turn("go", &Go, &mut |_| true).unwrap(), "open \"Notes\"");
}
