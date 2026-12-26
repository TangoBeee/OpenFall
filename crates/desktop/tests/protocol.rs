//! Wire-level checks against the real binary in practice mode.
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

struct Server(Child, ChildStdin, BufReader<ChildStdout>, u64);
impl Server {
    fn start() -> Self {
        let mut c = Command::new(env!("CARGO_BIN_EXE_openfall"))
            .args(["mcp", "--demo"])
            .env("OPENFALL_OVERLAY", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (i, o) = (c.stdin.take().unwrap(), BufReader::new(c.stdout.take().unwrap()));
        Self(c, i, o, 0)
    }
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.3 += 1;
        writeln!(self.1, "{}", json!({"jsonrpc":"2.0","id":self.3,"method":method,"params":params})).unwrap();
        let mut line = String::new();
        self.2.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], self.3);
        v
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":args}))["result"].clone()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn handshake_and_tools() {
    let mut s = Server::start();
    let init = s.request("initialize", json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}));
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    let names: Vec<String> = s.request("tools/list", json!({}))["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["observe", "act", "status"]);
}

#[test]
fn observe_act_status_over_the_wire() {
    let mut s = Server::start();
    s.request("initialize", json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"t","version":"1"}}));
    let view = s.call("observe", json!({}));
    assert!(view["content"][0]["text"].as_str().unwrap().contains("#2 button \"Save\""));
    let act = s.call("act", json!({"steps":[{"op":"fill","id":1,"text":"Friday"},{"op":"click","id":2,"expect":"Saved"}]}));
    assert_eq!(act["isError"], false, "{act}");
    assert_eq!(act["structuredContent"]["all_verified"], true);
    let status = s.call("status", json!({}));
    let receipts = status["structuredContent"]["receipts"].as_array().unwrap();
    assert_eq!(receipts.len(), 2);
    assert!(!status.to_string().contains("Friday"));
}

#[test]
fn run_mode_handles_local_commands_without_a_model() {
    let mut c = Command::new(env!("CARGO_BIN_EXE_openfall"))
        .args(["run", "--provider", "local", "--demo"])
        .env("OPENFALL_OVERLAY", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Keep stdin open like the command bar does: closing it means Stop.
    let mut input = c.stdin.take().unwrap();
    writeln!(input, "Fill Note with Friday").unwrap();
    let mut text = String::new();
    std::io::Read::read_to_string(c.stdout.as_mut().unwrap(), &mut text).unwrap();
    let status = c.wait().unwrap();
    drop(input);
    assert!(status.success(), "{text}");
    assert!(text.contains("1 step verified"), "{text}");
}

#[test]
fn without_an_agent_the_way_out_is_named() {
    let mut c = Command::new(env!("CARGO_BIN_EXE_openfall"))
        .args(["run", "--provider", "local", "--demo"])
        .env("OPENFALL_OVERLAY", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = c.stdin.take().unwrap();
    writeln!(input, "Think of a better title for this").unwrap();
    let mut text = String::new();
    std::io::Read::read_to_string(c.stderr.as_mut().unwrap(), &mut text).unwrap();
    assert!(!c.wait().unwrap().success());
    drop(input);
    assert!(text.contains("Add an API key in the menu under Agent"), "{text}");
}
