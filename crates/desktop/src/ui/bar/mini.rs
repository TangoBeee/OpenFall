//! Sealed mini-app markup parser, result validator, QuickJS worker, and egui window.

use serde::{Deserialize, Deserializer};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};
use xml::reader::{EventReader, ParserConfig, XmlEvent};

pub(crate) const PAGE_LIMIT: usize = 24 * 1024;
pub(crate) const NOTES_LIMIT: usize = 4096;
const RESULT_LIMIT: usize = 36 * 1024;
const MAX_DEPTH: usize = 20;
const MAX_IDS: usize = 96;
const MAX_UPDATES: usize = 192;
const MAX_UPDATE_BYTES: usize = 16 * 1024;
const JS_MEMORY_LIMIT: usize = 32 * 1024 * 1024;
const JS_STACK_LIMIT: usize = 256 * 1024;
const JS_STEP_TIMEOUT: Duration = Duration::from_secs(2);
const PARENT_STEP_TIMEOUT: Duration = Duration::from_secs(5);
const JS_PROGRAM_LINE_LIMIT: usize = 48 * 1024;
const JS_CALL_LINE_LIMIT: usize = 96 * 1024;
#[cfg(not(any(target_os = "macos", target_os = "android")))]
const REPLY_LINE_LIMIT: usize = 50 * 1024;
const WIRE_LIMIT: usize = 128 * 1024;
const MAX_EVENT_QUEUE: usize = 16;
pub(crate) const STOPPED_MESSAGE: &str = "The mini app stopped working. Ask Openfall to reopen it.";

const ALLOWED_TAGS: &[&str] = &[
    "h1", "h2", "p", "div", "span", "strong", "em", "ul", "ol", "li", "label", "input", "button",
    "output", "section", "small", "br",
];

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct MiniPage {
    pub(crate) name: String,
    pub(crate) html: String,
    #[serde(default)]
    pub(crate) sources: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputType {
    Text,
    Number,
    Checkbox,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    pub(crate) tag: String,
    pub(crate) id: Option<String>,
    pub(crate) input_type: InputType,
    pub(crate) placeholder: String,
    pub(crate) children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Node {
    Element(Element),
    Text(String),
}

#[derive(Debug, Clone)]
pub(crate) struct MiniMarkup {
    pub(crate) body: Vec<Node>,
    pub(crate) code: String,
    pub(crate) inputs: HashSet<String>,
    pub(crate) buttons: HashSet<String>,
    pub(crate) outputs: HashSet<String>,
    pub(crate) input_types: HashMap<String, InputType>,
    pub(crate) initial_values: HashMap<String, String>,
}

fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 || !bytes[0].is_ascii_alphabetic() {
        return false;
    }
    if !bytes[1..].iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) {
        return false;
    }
    !matches!(id, "start" | "input" | "tick" | "constructor" | "prototype")
}

impl MiniMarkup {
    pub(crate) fn parse(source: &str) -> Option<Self> {
        if source.len() > PAGE_LIMIT || source.contains("<?") {
            return None;
        }
        let upper = source.to_ascii_uppercase();
        if upper.contains("<!DOCTYPE") || upper.contains("<!ENTITY") {
            return None;
        }

        let config = ParserConfig::new()
            .ignore_comments(true)
            .cdata_to_characters(false)
            .coalesce_characters(false)
            .trim_whitespace(false);
        let reader = EventReader::new_with_config(source.as_bytes(), config);

        let mut stack: Vec<String> = Vec::new();
        let mut open_elements: Vec<Element> = Vec::new();
        let mut body_nodes: Vec<Node> = Vec::new();
        let mut ids = HashSet::new();
        let mut inputs = HashSet::new();
        let mut buttons = HashSet::new();
        let mut outputs = HashSet::new();
        let mut input_types = HashMap::new();
        let mut initial_values = HashMap::new();
        let mut code = String::new();
        let mut has_root = false;
        let mut has_body = false;
        let mut has_script = false;

        for event in reader {
            match event.ok()? {
                XmlEvent::StartDocument { .. } | XmlEvent::EndDocument | XmlEvent::Comment(_) => {}
                XmlEvent::ProcessingInstruction { .. } => return None,
                XmlEvent::StartElement { name, attributes, namespace } => {
                    if stack.len() >= MAX_DEPTH {
                        return None;
                    }
                    if name.prefix.is_some() || name.namespace.is_some() {
                        return None;
                    }
                    if namespace.0.iter().any(|(k, v)| match k.as_str() {
                        "" => !v.is_empty(),
                        "xml" | "xmlns" => false,
                        _ => true,
                    }) {
                        return None;
                    }
                    let tag = name.local_name;
                    match (stack.last().map(String::as_str), tag.as_str()) {
                        (None, "html") if !has_root && attributes.is_empty() => {
                            has_root = true;
                            stack.push(tag);
                            continue;
                        }
                        (Some("html"), "body") if !has_body && attributes.is_empty() => {
                            has_body = true;
                            stack.push(tag);
                            continue;
                        }
                        (Some("body"), "script") if !has_script && attributes.is_empty() => {
                            has_script = true;
                            stack.push(tag);
                            continue;
                        }
                        _ => {}
                    }
                    let parent = stack.last().map(String::as_str)?;
                    if !has_body
                        || has_script
                        || stack.len() < 2
                        || matches!(parent, "input" | "br")
                        || !ALLOWED_TAGS.contains(&tag.as_str())
                    {
                        return None;
                    }
                    let mut id = None;
                    let mut input_type = InputType::Text;
                    let mut value = String::new();
                    let mut placeholder = String::new();

                    for attr in attributes {
                        if attr.name.prefix.is_some() || attr.name.namespace.is_some() {
                            return None;
                        }
                        match (tag.as_str(), attr.name.local_name.as_str()) {
                            (_, "id") if valid_id(&attr.value) && ids.len() < MAX_IDS && ids.insert(attr.value.clone()) => {
                                id = Some(attr.value);
                            }
                            ("label", "for") if valid_id(&attr.value) => {}
                            ("input", "type") => {
                                input_type = match attr.value.as_str() {
                                    "text" => InputType::Text,
                                    "number" => InputType::Number,
                                    "checkbox" => InputType::Checkbox,
                                    _ => return None,
                                };
                            }
                            ("input", "value") if attr.value.len() <= NOTES_LIMIT => {
                                value = attr.value;
                            }
                            ("input", "placeholder") if attr.value.len() <= NOTES_LIMIT => {
                                placeholder = attr.value;
                            }
                            _ => return None,
                        }
                    }

                    if matches!(tag.as_str(), "input" | "button" | "output") {
                        let elem_id = id.as_ref()?.clone();
                        match tag.as_str() {
                            "input" => {
                                inputs.insert(elem_id.clone());
                                input_types.insert(elem_id.clone(), input_type);
                                initial_values.insert(elem_id, value);
                            }
                            "button" => {
                                buttons.insert(elem_id);
                            }
                            _ => {
                                outputs.insert(elem_id);
                            }
                        }
                    }

                    stack.push(tag.clone());
                    open_elements.push(Element {
                        tag,
                        id,
                        input_type,
                        placeholder,
                        children: Vec::new(),
                    });
                }
                XmlEvent::EndElement { name } => {
                    let popped = stack.pop()?;
                    if popped != name.local_name {
                        return None;
                    }
                    if ALLOWED_TAGS.contains(&popped.as_str()) {
                        let elem = open_elements.pop()?;
                        if let Some(parent) = open_elements.last_mut() {
                            parent.children.push(Node::Element(elem));
                        } else {
                            body_nodes.push(Node::Element(elem));
                        }
                    }
                }
                XmlEvent::Characters(text) | XmlEvent::Whitespace(text) => {
                    if stack.last().map(String::as_str) == Some("script") {
                        code.push_str(&text);
                    } else if stack.len() >= 2
                        && !has_script
                        && !matches!(stack.last().map(String::as_str), Some("input" | "br"))
                    {
                        if let Some(parent) = open_elements.last_mut() {
                            parent.children.push(Node::Text(text));
                        } else {
                            body_nodes.push(Node::Text(text));
                        }
                    } else if !text.trim().is_empty() {
                        return None;
                    }
                }
                XmlEvent::CData(text) => {
                    if stack.last().map(String::as_str) != Some("script") {
                        return None;
                    }
                    code.push_str(&text);
                }
            }
        }

        if !has_root || !has_body || !has_script || code.trim().is_empty() || !stack.is_empty() {
            return None;
        }
        Some(Self {
            body: body_nodes,
            code,
            inputs,
            buttons,
            outputs,
            input_types,
            initial_values,
        })
    }
}

/// What a page shows or fills in: words, a number or a tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MiniValue {
    Words(String),
    Tick(bool),
}

impl MiniValue {
    pub(crate) fn words(&self) -> String {
        match self {
            Self::Words(s) => s.clone(),
            Self::Tick(b) => if *b { "true" } else { "false" }.to_owned(),
        }
    }

    pub(crate) fn as_bool(&self) -> bool {
        match self {
            Self::Tick(b) => *b,
            Self::Words(s) => s == "true",
        }
    }
}

impl<'de> Deserialize<'de> for MiniValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        match value {
            serde_json::Value::Bool(b) => Ok(Self::Tick(b)),
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Ok(Self::Words(i.to_string()))
                } else if let Some(u) = n.as_u64() {
                    Ok(Self::Words(u.to_string()))
                } else if let Some(f) = n.as_f64().filter(|f| f.is_finite()) {
                    if f == f.round() && f.abs() < 1e15 {
                        Ok(Self::Words((f as i64).to_string()))
                    } else {
                        Ok(Self::Words(f.to_string()))
                    }
                } else {
                    Err(serde::de::Error::custom("invalid number"))
                }
            }
            serde_json::Value::String(s) => Ok(Self::Words(s)),
            _ => Err(serde::de::Error::custom("expected string, number, or boolean")),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct MiniResult {
    text: Option<HashMap<String, MiniValue>>,
    fields: Option<HashMap<String, MiniValue>>,
    pub(crate) notes: Option<String>,
    pub(crate) after: Option<i64>,
}

impl MiniResult {
    pub(crate) fn decode(data: &[u8]) -> Option<Self> {
        if data.len() > RESULT_LIMIT {
            return None;
        }
        let result: Self = serde_json::from_slice(data).ok()?;
        if result.notes.as_ref().map_or(0, String::len) > NOTES_LIMIT {
            return None;
        }
        let count = result.text.as_ref().map_or(0, HashMap::len)
            + result.fields.as_ref().map_or(0, HashMap::len);
        if count > MAX_UPDATES {
            return None;
        }
        let text_bytes: usize = result
            .text
            .as_ref()
            .into_iter()
            .flat_map(|m| m.values())
            .map(|v| v.words().len())
            .sum();
        if text_bytes > MAX_UPDATE_BYTES {
            return None;
        }
        let field_bytes: usize = result
            .fields
            .as_ref()
            .into_iter()
            .flat_map(|m| m.values())
            .map(|v| v.words().len())
            .sum();
        if field_bytes > MAX_UPDATE_BYTES {
            return None;
        }
        if let Some(after) = result.after {
            if !(100..=86_400_000).contains(&after) {
                return None;
            }
        }
        Some(result)
    }

    /// Only what the page has is shown or filled in; anything else is passed over.
    pub(crate) fn shown(&self, page: &MiniMarkup) -> HashMap<String, String> {
        self.text
            .as_ref()
            .into_iter()
            .flat_map(|m| m.iter())
            .filter(|(k, _)| page.outputs.contains(*k))
            .map(|(k, v)| (k.clone(), v.words()))
            .collect()
    }

    pub(crate) fn filled(&self, page: &MiniMarkup) -> HashMap<String, MiniValue> {
        let mut merged = HashMap::new();
        if let Some(text) = &self.text {
            for (k, v) in text {
                if page.inputs.contains(k) {
                    merged.insert(k.clone(), v.clone());
                }
            }
        }
        if let Some(fields) = &self.fields {
            for (k, v) in fields {
                if page.inputs.contains(k) {
                    merged.insert(k.clone(), v.clone());
                }
            }
        }
        merged
    }
}

pub(crate) fn decode_b64(data: &str) -> Option<Vec<u8>> {
    let bytes = data.as_bytes();
    if bytes.len() % 4 != 0 {
        return None;
    }
    let val = |b: u8| match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks_exact(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        } else if chunk[3] != b'=' {
            return None;
        }
    }
    Some(out)
}

/// Bare QuickJS runner: no std, no os, no module loader, 32 MB heap, 256 KB stack, 2 s step limit.
pub(crate) struct MiniJs {
    // Field order matters: Persistent must drop before Context, and Context before Runtime.
    runner: rquickjs::Persistent<rquickjs::Function<'static>>,
    context: rquickjs::Context,
    _runtime: rquickjs::Runtime,
    origin: Instant,
    deadline_ms: Arc<AtomicU64>,
}

impl MiniJs {
    pub(crate) fn new(code: &str) -> Option<Self> {
        if code.len() > PAGE_LIMIT {
            return None;
        }
        let runtime = rquickjs::Runtime::new().ok()?;
        runtime.set_memory_limit(JS_MEMORY_LIMIT);
        runtime.set_max_stack_size(JS_STACK_LIMIT);
        let origin = Instant::now();
        let deadline_ms = Arc::new(AtomicU64::new(0));
        let check = deadline_ms.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            let limit = check.load(Ordering::Relaxed);
            limit != 0 && origin.elapsed().as_millis() as u64 >= limit
        })));
        let context = rquickjs::Context::full(&runtime).ok()?;
        let arm = |limit: Duration| {
            let at = (origin.elapsed().as_millis() as u64)
                .saturating_add(limit.as_millis() as u64)
                .max(1);
            deadline_ms.store(at, Ordering::Relaxed);
        };
        arm(JS_STEP_TIMEOUT);
        let runner = context.with(|ctx| -> Option<rquickjs::Persistent<rquickjs::Function<'static>>> {
            let func: rquickjs::Function = ctx
                .eval(
                    "((encode, parse) => (event, fieldsJson, notes) => encode(step(event, parse(fieldsJson), notes)))(JSON.stringify, JSON.parse)",
                )
                .ok()?;
            let saved = rquickjs::Persistent::save(&ctx, func);
            let _: rquickjs::Value = ctx.eval(code).ok()?;
            let is_fn: bool = ctx.eval("typeof step === 'function'").ok()?;
            if !is_fn {
                return None;
            }
            Some(saved)
        });
        deadline_ms.store(0, Ordering::Relaxed);
        Some(Self {
            runner: runner?,
            context,
            _runtime: runtime,
            origin,
            deadline_ms,
        })
    }

    pub(crate) fn step(&mut self, event: &str, fields_json: &str, notes: &str) -> Option<Vec<u8>> {
        let at = (self.origin.elapsed().as_millis() as u64)
            .saturating_add(JS_STEP_TIMEOUT.as_millis() as u64)
            .max(1);
        self.deadline_ms.store(at, Ordering::Relaxed);
        let result = self.context.with(|ctx| {
            let func = self.runner.clone().restore(&ctx).ok()?;
            let out: rquickjs::Value = func.call((event, fields_json, notes)).ok()?;
            let _ = ctx.drain_jobs();
            let json = out.as_string()?.to_string().ok()?;
            if json.len() > RESULT_LIMIT {
                return None;
            }
            let bytes = json.into_bytes();
            MiniResult::decode(&bytes)?;
            Some(bytes)
        });
        self.deadline_ms.store(0, Ordering::Relaxed);
        result
    }
}

fn read_bounded_line(reader: &mut impl BufRead, max_bytes: usize) -> Option<String> {
    let mut line = String::new();
    let n = reader.take((max_bytes + 2) as u64).read_line(&mut line).ok()?;
    if n == 0 {
        return None;
    }
    while line.ends_with('\n') || line.ends_with('\r') {
        line.pop();
    }
    (line.len() <= max_bytes).then_some(line)
}

#[derive(Deserialize)]
struct JsCall {
    event: String,
    fields: serde_json::Map<String, serde_json::Value>,
    notes: String,
}

fn serve_js_io(reader: &mut impl BufRead, writer: &mut impl Write) {
    let Some(first) = read_bounded_line(reader, JS_PROGRAM_LINE_LIMIT) else { return };
    let Ok(code) = serde_json::from_str::<String>(&first) else { return };
    let Some(mut runtime) = MiniJs::new(&code) else { return };
    while let Some(line) = read_bounded_line(reader, JS_CALL_LINE_LIMIT) {
        let Ok(call) = serde_json::from_str::<JsCall>(&line) else { return };
        let Ok(fields_json) = serde_json::to_string(&call.fields) else { return };
        let Some(result) = runtime.step(&call.event, &fields_json, &call.notes) else { return };
        // Reframe as a JSON string of base64 so embedded newlines cannot create a second reply.
        let Ok(encoded) = serde_json::to_string(&crate::capture::shot::base64(&result)) else { return };
        if writeln!(writer, "{encoded}").is_err() || writer.flush().is_err() {
            return;
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub(crate) fn serve_js() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    serve_js_io(&mut reader, &mut writer);
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
fn js_worker_command() -> io::Result<std::process::Command> {
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.arg("mini-js")
        .env_clear()
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Some(root) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", root);
        }
        cmd.creation_flags(0x08000000);
    }
    Ok(cmd)
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

fn valid_app_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() >= 2
        && bytes.len() <= 160
        && bytes.len() % 2 == 0
        && bytes.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
fn notes_file(id: &str) -> Option<PathBuf> {
    crate::providers::config_dir().map(|d| d.join("mini-apps").join(id).join("notes"))
}

fn read_notes(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take((NOTES_LIMIT + 1) as u64).read_to_end(&mut buf).ok()?;
    if buf.len() > NOTES_LIMIT {
        return None;
    }
    String::from_utf8(buf).ok()
}

fn save_notes(path: &Path, notes: &str) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| io::Error::other("No notes folder"))?;
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|_| io::Error::other("No entropy"))?;
    let nonce: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let temp = parent.join(format!(".notes-{nonce}.new"));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temp)?;
    let res = (|| -> io::Result<()> {
        file.write_all(notes.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temp, path)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    res
}

enum WorkerReq {
    Line(String),
    Stop,
}

enum WorkerReply {
    Result(MiniResult),
    Failed,
}

struct WorkerHandle {
    req_tx: mpsc::Sender<WorkerReq>,
    rep_rx: mpsc::Receiver<WorkerReply>,
}

impl WorkerHandle {
    /// Spawns the `mini-js` child process on a background thread so the UI thread never blocks.
    #[cfg(not(any(target_os = "macos", target_os = "android")))]
    fn spawn_process(code: String, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (req_tx, req_rx) = mpsc::channel();
        let (rep_tx, rep_rx) = mpsc::channel();
        thread::spawn(move || {
            let Ok(program) = serde_json::to_string(&code) else {
                let _ = rep_tx.send(WorkerReply::Failed);
                wake();
                return;
            };
            let Ok(mut cmd) = js_worker_command() else {
                let _ = rep_tx.send(WorkerReply::Failed);
                wake();
                return;
            };
            let Ok(mut child) = cmd.spawn() else {
                let _ = rep_tx.send(WorkerReply::Failed);
                wake();
                return;
            };
            let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
                let _ = child.kill();
                let _ = child.wait();
                let _ = rep_tx.send(WorkerReply::Failed);
                wake();
                return;
            };
            if writeln!(stdin, "{program}").is_err() || stdin.flush().is_err() {
                drop(stdin);
                let _ = child.kill();
                let _ = child.wait();
                let _ = rep_tx.send(WorkerReply::Failed);
                wake();
                return;
            }
            let rep_reader = rep_tx.clone();
            let wake_reader = wake.clone();
            thread::spawn(move || {
                let mut reader = io::BufReader::new(stdout);
                while let Some(line) = read_bounded_line(&mut reader, REPLY_LINE_LIMIT) {
                    let parsed = serde_json::from_str::<String>(&line)
                        .ok()
                        .and_then(|b64| decode_b64(&b64))
                        .and_then(|bytes| MiniResult::decode(&bytes));
                    match parsed {
                        Some(res) => {
                            if rep_reader.send(WorkerReply::Result(res)).is_err() {
                                return;
                            }
                            wake_reader();
                        }
                        None => {
                            let _ = rep_reader.send(WorkerReply::Failed);
                            wake_reader();
                            return;
                        }
                    }
                }
                let _ = rep_reader.send(WorkerReply::Failed);
                wake_reader();
            });
            for req in req_rx {
                match req {
                    WorkerReq::Line(line) => {
                        if writeln!(stdin, "{line}").is_err() || stdin.flush().is_err() {
                            break;
                        }
                    }
                    WorkerReq::Stop => break,
                }
            }
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
        });
        Self { req_tx, rep_rx }
    }

    #[cfg(test)]
    fn spawn_in_process(code: String, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (req_tx, req_rx) = mpsc::channel();
        let (rep_tx, rep_rx) = mpsc::channel();
        thread::spawn(move || {
            let Some(mut js) = MiniJs::new(&code) else {
                let _ = rep_tx.send(WorkerReply::Failed);
                wake();
                return;
            };
            for req in req_rx {
                match req {
                    WorkerReq::Line(line) => {
                        let parsed = serde_json::from_str::<JsCall>(&line)
                            .ok()
                            .and_then(|call| {
                                let fields = serde_json::to_string(&call.fields).ok()?;
                                let raw = js.step(&call.event, &fields, &call.notes)?;
                                MiniResult::decode(&raw)
                            });
                        match parsed {
                            Some(res) => {
                                if rep_tx.send(WorkerReply::Result(res)).is_err() {
                                    return;
                                }
                                wake();
                            }
                            None => {
                                let _ = rep_tx.send(WorkerReply::Failed);
                                wake();
                                return;
                            }
                        }
                    }
                    WorkerReq::Stop => return,
                }
            }
        });
        Self { req_tx, rep_rx }
    }

    fn send(&self, line: String) -> bool {
        self.req_tx.send(WorkerReq::Line(line)).is_ok()
    }

    fn stop(&self) {
        let _ = self.req_tx.send(WorkerReq::Stop);
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

struct MiniApp {
    page: MiniPage,
    markup: MiniMarkup,
    notes_path: PathBuf,
    notes: String,
    last_saved: String,
    texts: HashMap<String, String>,
    checks: HashMap<String, bool>,
    outputs: HashMap<String, String>,
    status: String,
    live: bool,
    failed: bool,
    in_flight: Option<serde_json::Map<String, serde_json::Value>>,
    deadline: Option<Instant>,
    next_tick: Option<Instant>,
    delay_ms: Option<i64>,
    queue: VecDeque<(String, serde_json::Map<String, serde_json::Value>)>,
    worker: Option<WorkerHandle>,
    ready: Option<Box<dyn FnOnce(bool)>>,
}

impl MiniApp {
    fn new(
        page: MiniPage,
        markup: MiniMarkup,
        notes_path: PathBuf,
        worker: WorkerHandle,
        ready: Box<dyn FnOnce(bool)>,
    ) -> Self {
        let notes = read_notes(&notes_path).unwrap_or_default();
        let last_saved = notes.clone();
        let mut app = Self {
            page,
            markup,
            notes_path,
            notes,
            last_saved,
            texts: HashMap::new(),
            checks: HashMap::new(),
            outputs: HashMap::new(),
            status: String::new(),
            live: false,
            failed: false,
            in_flight: None,
            deadline: None,
            next_tick: None,
            delay_ms: None,
            queue: VecDeque::new(),
            worker: Some(worker),
            ready: Some(ready),
        };
        app.reset_fields();
        app
    }

    fn reset_fields(&mut self) {
        self.outputs.clear();
        for (id, kind) in &self.markup.input_types {
            let initial = self.markup.initial_values.get(id).map(String::as_str).unwrap_or_default();
            match kind {
                InputType::Checkbox => { self.checks.insert(id.clone(), initial == "true"); }
                InputType::Text | InputType::Number => { self.texts.insert(id.clone(), truncate_utf8(initial, NOTES_LIMIT)); }
            }
        }
    }

    fn can_reopen(&self) -> bool {
        self.live && !self.failed
    }

    fn current_fields(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut map = serde_json::Map::new();
        for (id, kind) in &self.markup.input_types {
            match kind {
                InputType::Checkbox => {
                    map.insert(id.clone(), serde_json::Value::Bool(*self.checks.get(id).unwrap_or(&false)));
                }
                InputType::Text | InputType::Number => {
                    let s = self.texts.get(id).map(|v| truncate_utf8(v, NOTES_LIMIT)).unwrap_or_default();
                    map.insert(id.clone(), serde_json::Value::String(s));
                }
            }
        }
        map
    }

    fn trigger(&mut self, event: &str, now: Instant) {
        if self.failed {
            return;
        }
        if !matches!(event, "start" | "input" | "tick") && !self.markup.buttons.contains(event) {
            return;
        }
        let fields = self.current_fields();
        let Ok(encoded) = serde_json::to_vec(&fields) else { return };
        if encoded.len() > 32 * 1024 {
            return;
        }
        if event == "input" && self.queue.back().is_some_and(|(e, _)| e == "input") {
            self.queue.pop_back();
        }
        if self.queue.len() < MAX_EVENT_QUEUE {
            self.queue.push_back((event.to_owned(), fields));
        }
        self.dispatch_next(now);
    }

    fn dispatch_next(&mut self, now: Instant) {
        if self.failed || self.in_flight.is_some() {
            return;
        }
        let Some((event, fields)) = self.queue.pop_front() else { return };
        let call = serde_json::json!({"event": event, "fields": fields, "notes": self.notes});
        let Ok(line) = serde_json::to_string(&call) else {
            self.fail();
            return;
        };
        if self.worker.as_ref().is_some_and(|w| w.send(line)) {
            self.in_flight = Some(fields);
            self.next_tick = None;
            self.deadline = Some(now + PARENT_STEP_TIMEOUT);
        } else {
            self.fail();
        }
    }

    fn show(&mut self, now: Instant) {
        let first = !self.live;
        self.live = true;
        if first {
            let saved = read_notes(&self.notes_path).unwrap_or_default();
            if saved != self.last_saved {
                self.notes = saved.clone();
                self.last_saved = saved;
                self.reset_fields();
                self.trigger("start", now);
                return;
            }
            self.persist_notes();
            self.schedule_tick(now);
        }
    }

    fn persist_notes(&mut self) {
        if self.notes == self.last_saved {
            return;
        }
        match save_notes(&self.notes_path, &self.notes) {
            Ok(()) => self.last_saved = self.notes.clone(),
            Err(_) => self.status = "Could not save this mini app’s notes.".to_owned(),
        }
    }

    fn schedule_tick(&mut self, now: Instant) {
        self.next_tick = if self.live && !self.failed {
            self.delay_ms.map(|ms| now + Duration::from_millis(ms as u64))
        } else {
            None
        };
    }

    fn finish(&mut self, ok: bool) {
        if let Some(cb) = self.ready.take() {
            cb(ok);
        }
    }

    fn stop(&mut self) {
        self.failed = true;
        self.in_flight = None;
        self.deadline = None;
        self.next_tick = None;
        if let Some(w) = self.worker.take() {
            w.stop();
        }
    }

    fn fail(&mut self) {
        if self.failed {
            return;
        }
        self.stop();
        self.finish(false);
        self.status = STOPPED_MESSAGE.to_owned();
    }

    fn poll(&mut self, now: Instant) -> Option<Duration> {
        if self.failed {
            return None;
        }
        let mut replies = Vec::new();
        if let Some(w) = &self.worker {
            loop {
                match w.rep_rx.try_recv() {
                    Ok(r) => replies.push(r),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        replies.push(WorkerReply::Failed);
                        break;
                    }
                }
            }
        }
        for reply in replies {
            match reply {
                WorkerReply::Result(res) if self.in_flight.is_some() => {
                    let sent = self.in_flight.take().unwrap();
                    let current = self.current_fields();
                    for (id, text) in res.shown(&self.markup) {
                        self.outputs.insert(id, text);
                    }
                    for (id, value) in res.filled(&self.markup) {
                        if sent.get(&id) != current.get(&id) { continue; }
                        match self.markup.input_types.get(&id) {
                            Some(InputType::Checkbox) => {
                                self.checks.insert(id, value.as_bool());
                            }
                            Some(InputType::Text | InputType::Number) => {
                                self.texts.insert(id, truncate_utf8(&value.words(), NOTES_LIMIT));
                            }
                            None => {}
                        }
                    }
                    if let Some(notes) = res.notes {
                        self.notes = notes;
                        if self.live {
                            self.persist_notes();
                        }
                    }
                    self.finish(true);
                    self.delay_ms = res.after;
                    self.schedule_tick(now);
                    self.deadline = None;
                    self.dispatch_next(now);
                }
                _ => {
                    self.fail();
                    return None;
                }
            }
        }
        if self.deadline.is_some_and(|d| now >= d) {
            self.fail();
            return None;
        }
        if self.live && self.next_tick.is_some_and(|t| now >= t) {
            self.next_tick = None;
            self.trigger("tick", now);
        }
        let mut soonest: Option<Duration> = None;
        for target in [self.deadline, self.next_tick].into_iter().flatten() {
            let wait = target.saturating_duration_since(now);
            soonest = Some(soonest.map_or(wait, |cur| cur.min(wait)));
        }
        soonest
    }
}

#[derive(Deserialize)]
struct MiniWire {
    kind: String,
    id: String,
    seq: Option<usize>,
    page: Option<MiniPage>,
}

enum Pending {
    New { seq: usize, id: String, app: MiniApp },
    Reopen { seq: usize, id: String },
}

#[derive(Default)]
pub(crate) struct MiniWindows {
    shown: HashMap<String, MiniApp>,
    pending: HashMap<String, Pending>,
}

impl MiniWindows {
    #[cfg(not(any(target_os = "macos", target_os = "android")))]
    pub(super) fn wire(
        &mut self,
        line: &str,
        task_id: &str,
        tx: &mpsc::Sender<super::Tell>,
        ctx: &eframe::egui::Context,
    ) {
        let tx = tx.clone();
        let wake_ctx = ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || wake_ctx.request_repaint());
        self.wire_with(
            line,
            task_id,
            Instant::now(),
            notes_file,
            |code| WorkerHandle::spawn_process(code, wake.clone()),
            move |seq, ok| {
                let _ = tx.send(super::Tell::Wire(format!(
                    "\u{1}mini-result {seq} {}",
                    if ok { "ok" } else { "failed" }
                )));
            },
        );
    }

    fn wire_with(
        &mut self,
        line: &str,
        task_id: &str,
        now: Instant,
        notes_path: impl Fn(&str) -> Option<PathBuf>,
        spawn: impl FnOnce(String) -> WorkerHandle,
        reply: impl FnOnce(usize, bool) + 'static,
    ) {
        let Some(payload) = line.strip_prefix("\u{1}mini ") else { return };
        if payload.len() > WIRE_LIMIT {
            return;
        }
        let Ok(wire) = serde_json::from_str::<MiniWire>(payload) else { return };
        if !valid_app_id(&wire.id) {
            return;
        }
        let id = wire.id;
        match wire.kind.as_str() {
            "delete" => self.close(&id),
            "show" => {
                let Some(seq) = wire.seq else { return };
                let matches = match self.pending.get(task_id) {
                    Some(Pending::New { seq: s, id: sid, .. })
                    | Some(Pending::Reopen { seq: s, id: sid }) => *s == seq && *sid == id,
                    None => false,
                };
                if !matches {
                    return;
                }
                match self.pending.remove(task_id) {
                    Some(Pending::New { mut app, .. }) => {
                        if let Some(mut prev) = self.shown.remove(&id) {
                            prev.stop();
                        }
                        app.show(now);
                        self.shown.insert(id, app);
                    }
                    Some(Pending::Reopen { .. }) => {
                        if let Some(app) = self.shown.get_mut(&id) {
                            app.show(now);
                        }
                    }
                    None => {}
                }
            }
            "preview" => {
                let Some(seq) = wire.seq else { return };
                self.end(task_id);
                let Some(page) = wire.page else {
                    reply(seq, false);
                    return;
                };
                let Some(markup) = MiniMarkup::parse(&page.html) else {
                    reply(seq, false);
                    return;
                };
                let Some(path) = notes_path(&id) else {
                    reply(seq, false);
                    return;
                };
                if self.shown.get(&id).is_some_and(|w| w.page == page && w.can_reopen()) {
                    self.pending.insert(task_id.to_owned(), Pending::Reopen { seq, id });
                    reply(seq, true);
                    return;
                }
                let worker = spawn(markup.code.clone());
                let mut app = MiniApp::new(page, markup, path, worker, Box::new(move |ok| reply(seq, ok)));
                app.trigger("start", now);
                self.pending.insert(task_id.to_owned(), Pending::New { seq, id, app });
            }
            _ => {}
        }
    }

    pub(crate) fn end(&mut self, task_id: &str) {
        if let Some(Pending::New { mut app, .. }) = self.pending.remove(task_id) {
            app.stop();
        }
    }

    fn close(&mut self, id: &str) {
        if let Some(mut app) = self.shown.remove(id) {
            app.stop();
        }
    }

    pub(crate) fn close_all(&mut self) {
        for (_, pending) in self.pending.drain() {
            if let Pending::New { mut app, .. } = pending {
                app.stop();
            }
        }
        for (_, mut app) in self.shown.drain() {
            app.stop();
        }
    }

    pub(crate) fn poll_at(&mut self, now: Instant) -> Option<Duration> {
        let mut soonest: Option<Duration> = None;
        let mut merge = |w: Option<Duration>| {
            if let Some(d) = w {
                soonest = Some(soonest.map_or(d, |cur| cur.min(d)));
            }
        };
        for pending in self.pending.values_mut() {
            if let Pending::New { app, .. } = pending {
                merge(app.poll(now));
            }
        }
        for app in self.shown.values_mut() {
            merge(app.poll(now));
        }
        soonest
    }

    #[cfg(not(any(target_os = "macos", target_os = "android")))]
    pub(crate) fn show(&mut self, ctx: &eframe::egui::Context) {
        use eframe::egui;
        if let Some(wait) = self.poll_at(Instant::now()) {
            ctx.request_repaint_after(wait);
        }
        if self.shown.is_empty() {
            return;
        }
        let ids: Vec<String> = self.shown.keys().cloned().collect();
        let mut closed = Vec::new();
        for id in ids {
            let Some(app) = self.shown.get_mut(&id) else { continue };
            let vp_id = egui::ViewportId::from_hash_of(("mini-app", &id));
            let builder = egui::ViewportBuilder::default()
                .with_title(&app.page.name)
                .with_inner_size([400.0, 430.0])
                .with_min_inner_size([260.0, 220.0]);
            let mut close_now = false;
            let mut events: Vec<String> = Vec::new();
            ctx.show_viewport_immediate(vp_id, builder, |vctx, _| {
                if vctx.input(|i| i.viewport().close_requested()) {
                    close_now = true;
                    return;
                }
                vctx.set_visuals(match vctx.system_theme() {
                    Some(egui::Theme::Light) => egui::Visuals::light(),
                    _ => egui::Visuals::dark(),
                });
                egui::CentralPanel::default().show(vctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.add_enabled_ui(!app.failed, |ui| {
                            render_nodes(
                                ui,
                                vctx,
                                &app.markup.body,
                                &mut app.texts,
                                &mut app.checks,
                                &app.outputs,
                                &mut events,
                            );
                        });
                        if !app.page.sources.is_empty() {
                            ui.separator();
                            ui.small(format!("Web sources consulted: {}", app.page.sources.join(", ")));
                        }
                        if !app.status.is_empty() {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.small(super::drawable(vctx, &app.status));
                        }
                    });
                });
            });
            if close_now {
                closed.push(id);
            } else if !events.is_empty() {
                let now = Instant::now();
                for ev in events {
                    app.trigger(&ev, now);
                }
                if let Some(wait) = app.poll(now) {
                    ctx.request_repaint_after(wait);
                }
            }
        }
        for id in closed {
            self.close(&id);
        }
    }
}

impl Drop for MiniWindows {
    fn drop(&mut self) {
        self.close_all();
    }
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
fn plain_text(nodes: &[Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            Node::Text(t) => out.push_str(t),
            Node::Element(el) => out.push_str(&plain_text(&el.children)),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
fn render_nodes(
    ui: &mut eframe::egui::Ui,
    ctx: &eframe::egui::Context,
    nodes: &[Node],
    texts: &mut HashMap<String, String>,
    checks: &mut HashMap<String, bool>,
    outputs: &HashMap<String, String>,
    events: &mut Vec<String>,
) {
    for node in nodes {
        match node {
            Node::Text(t) => {
                let trimmed = t.trim();
                if !trimmed.is_empty() {
                    ui.label(super::drawable(ctx, trimmed));
                }
            }
            Node::Element(el) => render_element(ui, ctx, el, texts, checks, outputs, events),
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
fn render_element(
    ui: &mut eframe::egui::Ui,
    ctx: &eframe::egui::Context,
    el: &Element,
    texts: &mut HashMap<String, String>,
    checks: &mut HashMap<String, bool>,
    outputs: &HashMap<String, String>,
    events: &mut Vec<String>,
) {
    use eframe::egui;
    match el.tag.as_str() {
        "h1" => {
            ui.heading(super::drawable(ctx, &plain_text(&el.children)));
        }
        "h2" => {
            ui.label(egui::RichText::new(super::drawable(ctx, &plain_text(&el.children))).size(17.0).strong());
        }
        "strong" => {
            ui.strong(super::drawable(ctx, &plain_text(&el.children)));
        }
        "em" => {
            ui.label(egui::RichText::new(super::drawable(ctx, &plain_text(&el.children))).italics());
        }
        "small" => {
            ui.small(super::drawable(ctx, &plain_text(&el.children)));
        }
        "br" => {
            ui.add_space(4.0);
        }
        "ul" | "ol" => {
            let ordered = el.tag == "ol";
            let mut idx = 1usize;
            ui.indent(el.id.as_deref().unwrap_or(el.tag.as_str()), |ui| {
                for child in &el.children {
                    if let Node::Element(li) = child {
                        if li.tag == "li" {
                            let prefix = if ordered { format!("{idx}. ") } else { "• ".to_owned() };
                            idx += 1;
                            ui.horizontal_wrapped(|ui| {
                                ui.label(prefix);
                                render_nodes(ui, ctx, &li.children, texts, checks, outputs, events);
                            });
                            continue;
                        }
                    }
                    render_nodes(ui, ctx, std::slice::from_ref(child), texts, checks, outputs, events);
                }
            });
        }
        "li" => {
            ui.horizontal_wrapped(|ui| {
                render_nodes(ui, ctx, &el.children, texts, checks, outputs, events);
            });
        }
        "label" => {
            if el.children.iter().all(|n| matches!(n, Node::Text(_))) {
                let text = plain_text(&el.children);
                if !text.is_empty() {
                    ui.label(super::drawable(ctx, &text));
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    render_nodes(ui, ctx, &el.children, texts, checks, outputs, events);
                });
            }
        }
        "input" => {
            let Some(id) = el.id.as_deref() else { return };
            match el.input_type {
                InputType::Checkbox => {
                    let checked = checks.entry(id.to_owned()).or_insert(false);
                    if ui.checkbox(checked, "").changed() {
                        events.push("input".to_owned());
                    }
                }
                InputType::Text | InputType::Number => {
                    let buf = texts.entry(id.to_owned()).or_default();
                    let edit = egui::TextEdit::singleline(buf)
                        // The same field while the words around it change, so that typing goes on in it.
                        .id_salt(("mini", id))
                        .hint_text(super::drawable(ctx, &el.placeholder))
                        .desired_width(ui.available_width().min(320.0));
                    if ui.add(edit).changed() {
                        if buf.len() > NOTES_LIMIT {
                            *buf = truncate_utf8(buf, NOTES_LIMIT);
                        }
                        events.push("input".to_owned());
                    }
                }
            }
        }
        "button" => {
            let Some(id) = el.id.as_deref() else { return };
            let text = plain_text(&el.children);
            if ui.button(super::drawable(ctx, if text.is_empty() { id } else { &text })).clicked() {
                events.push(id.to_owned());
            }
        }
        "output" => {
            let Some(id) = el.id.as_deref() else { return };
            let text = outputs
                .get(id)
                .cloned()
                .unwrap_or_else(|| plain_text(&el.children));
            if !text.is_empty() {
                ui.add(egui::Label::new(super::drawable(ctx, &text)).wrap());
            }
        }
        "p" | "div" | "section" | "span" => {
            let inline = el.tag == "span"
                || el.children.iter().all(|n| match n {
                    Node::Text(_) => true,
                    Node::Element(c) => matches!(
                        c.tag.as_str(),
                        "span" | "strong" | "em" | "small" | "label" | "input" | "button"
                    ),
                });
            if inline {
                ui.horizontal_wrapped(|ui| {
                    render_nodes(ui, ctx, &el.children, texts, checks, outputs, events);
                });
            } else {
                ui.vertical(|ui| {
                    render_nodes(ui, ctx, &el.children, texts, checks, outputs, events);
                });
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(body: &str, js: &str) -> String {
        format!("<html><body>{body}<script><![CDATA[{js}]]></script></body></html>")
    }

    fn simple_page(body: &str) -> String {
        page(body, "function step() { return {}; }")
    }

    #[test]
    fn mini_markup_accepts_valid_page_and_tracks_controls() {
        let doc = MiniMarkup::parse(&page(
            r#"<h1>Tip</h1><label for="bill">Bill</label><input id="bill" type="number" placeholder="0" /><button id="calc">Calc</button><output id="amount" /><p>&lt;img src="https://sealed.invalid/"&gt;</p>"#,
            "function step(event, fields) { return {text: {amount: (Number(fields.bill) * .2).toFixed(2)}}; }",
        ))
        .unwrap();
        assert_eq!(doc.inputs, HashSet::from(["bill".into()]));
        assert_eq!(doc.buttons, HashSet::from(["calc".into()]));
        assert_eq!(doc.outputs, HashSet::from(["amount".into()]));
        assert_eq!(doc.input_types.get("bill"), Some(&InputType::Number));
        assert!(doc.code.contains("function step"));
        assert!(!doc.body.is_empty());
        assert!(matches!(&doc.body[0], Node::Element(el) if el.tag == "h1"));
    }

    #[test]
    fn mini_markup_rejects_disallowed_tags_attributes_and_xml_tricks() {
        let bad = [
            r#"<img src="https://sealed.invalid/" />"#,
            r#"<img src="file:///sealed" />"#,
            r#"<link rel="stylesheet" href="https://sealed.invalid/" />"#,
            r#"<meta http-equiv="refresh" content="0;url=https://sealed.invalid/" />"#,
            r#"<svg><image href="https://sealed.invalid/"/></svg>"#,
            r#"<div style="background:url(https://sealed.invalid/)">x</div>"#,
            r#"<iframe src="https://sealed.invalid/" />"#,
            r#"<iframe srcdoc="&lt;script&gt;" />"#,
            r#"<a target="_blank" href="https://sealed.invalid/">Open</a>"#,
            r#"<a href="data:text/plain,hello" download="note">Download</a>"#,
            r#"<form action="https://sealed.invalid/"><button id="send">Send</button></form>"#,
            r#"<input id="local" type="file" />"#,
            r#"<input id="local" type="&#102;ile" />"#,
            r#"<button id="clip" onclick="navigator.clipboard.readText()">Read</button>"#,
            r#"<button id="open" formaction="https://sealed.invalid/">Open</button>"#,
            r#"<div xmlns="http://www.w3.org/1999/xhtml">x</div>"#,
            r#"<script src="https://sealed.invalid/"/>"#,
            r#"<object data="https://sealed.invalid/" />"#,
            r#"<base href="file:///sealed/" />"#,
            r#"<video poster="https://sealed.invalid/" />"#,
            r#"<output id="_mini_status"/>"#,
            r#"<button id="start">Go</button>"#,
            r#"<button id="input">Go</button>"#,
            r#"<button id="tick">Go</button>"#,
            r#"<button id="constructor">Go</button>"#,
            r#"<button id="prototype">Go</button>"#,
            r#"<input type="text"/>"#,
            r#"<button>No id</button>"#,
            r#"<output/>"#,
            r#"<div id="dup"/><div id="dup"/>"#,
            r#"<input id="a"><span>child</span></input>"#,
            r#"<br>text</br>"#,
        ];
        for markup in bad {
            assert!(MiniMarkup::parse(&simple_page(markup)).is_none(), "should reject: {markup}");
        }
        let doctype = r#"<!DOCTYPE html [<!ENTITY remote SYSTEM "file:///sealed">]><html><body>&remote;<script><![CDATA[function step(){}]]></script></body></html>"#;
        assert!(MiniMarkup::parse(doctype).is_none());
        let pi = r#"<?xml version="1.0"?><html><body><script><![CDATA[function step(){}]]></script></body></html>"#;
        assert!(MiniMarkup::parse(pi).is_none());
        // Script must be last in body and non-empty.
        assert!(MiniMarkup::parse("<html><body><script><![CDATA[function step(){}]]></script><p>after</p></body></html>").is_none());
        assert!(MiniMarkup::parse("<html><body><p>no script</p></body></html>").is_none());
        assert!(MiniMarkup::parse("<html><body><script><![CDATA[   ]]></script></body></html>").is_none());
        // CDATA outside script is rejected.
        assert!(MiniMarkup::parse(&simple_page("<p><![CDATA[hi]]></p>")).is_none());
        // Size limit: > 24 KB rejected.
        let huge = simple_page(&format!("<p>{}</p>", "a".repeat(PAGE_LIMIT)));
        assert!(MiniMarkup::parse(&huge).is_none());
        // Depth limit: 20 nested elements (html + body + 18 divs = 20 OK, +1 = 21 rejected).
        let deep_ok = format!("{}{}", "<div>".repeat(18), "</div>".repeat(18));
        assert!(MiniMarkup::parse(&simple_page(&deep_ok)).is_some());
        let deep_bad = format!("{}{}", "<div>".repeat(19), "</div>".repeat(19));
        assert!(MiniMarkup::parse(&simple_page(&deep_bad)).is_none());
        // 96 IDs OK, 97 rejected.
        let ids_ok: String = (0..96).map(|i| format!(r#"<span id="x{i}"/>"#)).collect();
        assert!(MiniMarkup::parse(&simple_page(&ids_ok)).is_some());
        let ids_bad: String = (0..97).map(|i| format!(r#"<span id="x{i}"/>"#)).collect();
        assert!(MiniMarkup::parse(&simple_page(&ids_bad)).is_none());
    }

    #[test]
    fn mini_result_decode_filters_and_bounds() {
        let out = MiniMarkup::parse(&simple_page(
            r#"<output id="out"/><input id="item"/><input id="packed" type="checkbox"/>"#,
        ))
        .unwrap();
        let back = MiniResult::decode(
            br#"{"text":{"out":3,"item":"rope","none":"x"},"fields":{"packed":true,"out":"no"},"notes":"hat","after":250}"#,
        )
        .unwrap();
        assert_eq!(back.notes.as_deref(), Some("hat"));
        assert_eq!(back.after, Some(250));
        assert_eq!(back.shown(&out), HashMap::from([("out".into(), "3".into())]));
        let filled = back.filled(&out);
        assert_eq!(filled.len(), 2);
        assert_eq!(filled.get("packed"), Some(&MiniValue::Tick(true)));
        assert_eq!(filled.get("item"), Some(&MiniValue::Words("rope".into())));

        // Bounded after, notes, and size.
        assert!(MiniResult::decode(br#"{"after":0}"#).is_none());
        assert!(MiniResult::decode(br#"{"after":99}"#).is_none());
        assert!(MiniResult::decode(br#"{"after":86400001}"#).is_none());
        assert!(MiniResult::decode(br#"{"after":100}"#).is_some());
        let big_notes = serde_json::json!({"notes": "é".repeat(2049)}).to_string();
        assert!(MiniResult::decode(big_notes.as_bytes()).is_none());
        let ok_notes = serde_json::json!({"notes": "é".repeat(2048)}).to_string();
        assert!(MiniResult::decode(ok_notes.as_bytes()).is_some());
    }

    #[test]
    fn mini_js_calculator_and_notes() {
        let calc_code = r#"
            function step(event, fields) {
                return {text: {amount: (Number(fields.bill) * .2).toFixed(2)}};
            }
        "#;
        let doc = MiniMarkup::parse(&page(
            r#"<h1>Tip</h1><label for="bill">Bill</label><input id="bill" type="number" /><output id="amount" />"#,
            calc_code,
        ))
        .unwrap();
        let mut calc = MiniJs::new(&doc.code).unwrap();
        let raw = calc.step("input", r#"{"bill":"25"}"#, "").unwrap();
        let res = MiniResult::decode(&raw).unwrap();
        assert_eq!(res.shown(&doc), HashMap::from([("amount".into(), "5.00".into())]));

        let out = MiniMarkup::parse(&simple_page(
            r#"<output id="out"/><input id="item"/><input id="packed" type="checkbox"/>"#,
        ))
        .unwrap();
        let mut notes = MiniJs::new(
            r#"function step(event, fields, notes) { return {text:{out:notes}, notes:fields.item, after:250}; }"#,
        )
        .unwrap();
        let raw = notes.step("start", r#"{"item":"cord"}"#, "hat").unwrap();
        let res = MiniResult::decode(&raw).unwrap();
        assert_eq!(res.notes.as_deref(), Some("cord"));
        assert_eq!(res.shown(&out).get("out").map(String::as_str), Some("hat"));
        assert_eq!(res.after, Some(250));
        let too_long = serde_json::json!({"item": "é".repeat(2049)}).to_string();
        assert!(notes.step("start", &too_long, "").is_none());
    }

    #[test]
    fn mini_js_has_no_browser_file_clipboard_or_engine_apis() {
        let escapes = [
            "fetch('https://sealed.invalid')",
            "new XMLHttpRequest()",
            "new WebSocket('wss://sealed.invalid')",
            "new RTCPeerConnection()",
            "new webkitRTCPeerConnection()",
            "navigator.sendBeacon('https://sealed.invalid')",
            "new EventSource('https://sealed.invalid')",
            "new WebTransport('https://sealed.invalid')",
            "new Worker('https://sealed.invalid')",
            "open('https://sealed.invalid')",
            "window.open('https://sealed.invalid')",
            "window.location = 'file:///sealed'",
            "document.createElement('a').click()",
            "new FileReader()",
            "showOpenFilePicker()",
            "require('fs')",
            "navigator.clipboard.readText()",
            "navigator.clipboard.writeText('x')",
            "webkit.messageHandlers.mini.postMessage({event:'execute'})",
            "localStorage.getItem('secret')",
            "std.open('/etc/passwd', 'r')",
            "os.exec(['sh'])",
        ];
        for expr in escapes {
            let mut worker = MiniJs::new(&format!("function step() {{ {expr}; return {{text:{{out:'escaped'}}}}; }}")).unwrap();
            assert!(worker.step("start", "{}", "").is_none(), "should fail: {expr}");
        }
        let out = MiniMarkup::parse(&simple_page(r#"<output id="out"/>"#)).unwrap();
        let mut importing = MiniJs::new(
            r#"
            var outcome = "pending";
            function step(event) {
                if (event === "start") import("https://sealed.invalid/plugin.js").then(
                    () => { outcome = "loaded"; }, () => { outcome = "blocked"; });
                return {text:{out:outcome}};
            }
            "#,
        )
        .unwrap();
        let _ = importing.step("start", "{}", "");
        let raw = importing.step("tick", "{}", "").unwrap();
        let res = MiniResult::decode(&raw).unwrap();
        assert_eq!(res.shown(&out).get("out").map(String::as_str), Some("blocked"));
    }

    #[test]
    fn mini_js_interrupts_endless_loop_and_bounds_memory() {
        let mut looper = MiniJs::new("function step() { while (true) {} }").unwrap();
        let started = Instant::now();
        assert!(looper.step("start", "{}", "").is_none());
        assert!(started.elapsed() < Duration::from_secs(4));

        let mut hog = MiniJs::new("function step() { const a = []; while (true) a.push('x'.repeat(1024 * 1024)); }").unwrap();
        assert!(hog.step("start", "{}", "").is_none());
    }

    #[test]
    fn mini_js_worker_pipe_protocol() {
        let calc = r#"function step(e, f) { return {text: {amount: (Number(f.bill) * .2).toFixed(2)}}; }"#;
        let doc = MiniMarkup::parse(&page(r#"<input id="bill"/><output id="amount"/>"#, calc)).unwrap();
        let program = serde_json::to_string(calc).unwrap();
        let call = r#"{"event":"input","fields":{"bill":"50"},"notes":""}"#;
        let input = format!("{program}\n{call}\n");
        let mut cursor = io::Cursor::new(input.as_bytes());
        let mut out = Vec::new();
        serve_js_io(&mut cursor, &mut out);
        let line = String::from_utf8(out).unwrap();
        let b64: String = serde_json::from_str(line.trim()).unwrap();
        let bytes = decode_b64(&b64).unwrap();
        let res = MiniResult::decode(&bytes).unwrap();
        assert_eq!(res.shown(&doc), HashMap::from([("amount".into(), "10.00".into())]));
    }

    fn wait_reply(rx: &mpsc::Receiver<(usize, bool)>, windows: &mut MiniWindows) -> (usize, bool) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            windows.poll_at(Instant::now());
            if let Ok(ans) = rx.try_recv() {
                return ans;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for mini-result reply");
    }

    #[test]
    fn mini_slow_result_preserves_newer_typing_and_checkboxes() {
        let dir = tempfile::tempdir().unwrap();
        let html = page(r#"<input id="entry"/><input type="checkbox" id="marked"/>"#,
            "function step() { return {}; }");
        let page = serde_json::from_value(serde_json::json!({"name": "Practice", "html": html})).unwrap();
        let markup = MiniMarkup::parse(&html).unwrap();
        let (req_tx, req_rx) = mpsc::channel();
        let (rep_tx, rep_rx) = mpsc::channel();
        let mut app = MiniApp::new(page, markup, dir.path().join("notes"), WorkerHandle { req_tx, rep_rx }, Box::new(|_| {}));
        let now = Instant::now();
        app.trigger("start", now);
        assert!(matches!(req_rx.try_recv().unwrap(), WorkerReq::Line(_)));
        app.texts.insert("entry".into(), "new words".into());
        app.checks.insert("marked".into(), true);
        app.trigger("input", now);
        let old = MiniResult::decode(br#"{"fields":{"entry":"old words","marked":false}}"#).unwrap();
        assert!(rep_tx.send(WorkerReply::Result(old)).is_ok());
        app.poll(now);
        assert_eq!(app.texts["entry"], "new words");
        assert!(app.checks["marked"]);
    }

    #[test]
    fn mini_notes_do_not_recreate_a_deleted_folder() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        assert!(save_notes(&gone.join("notes"), "new words").is_err());
        assert!(!gone.exists());
    }

    #[test]
    fn mini_open_uses_empty_notes_if_preview_notes_were_removed() {
        let dir = tempfile::tempdir().unwrap();
        let notes = dir.path().join("notes");
        std::fs::write(&notes, "old words").unwrap();
        let html = page(r#"<input id="entry"/>"#, "function step() { return {}; }");
        let page = serde_json::from_value(serde_json::json!({"name": "Practice", "html": html})).unwrap();
        let markup = MiniMarkup::parse(&html).unwrap();
        let (req_tx, req_rx) = mpsc::channel();
        let (_rep_tx, rep_rx) = mpsc::channel();
        let mut app = MiniApp::new(page, markup, notes.clone(), WorkerHandle { req_tx, rep_rx }, Box::new(|_| {}));
        app.notes = "preview of old words".into();
        app.texts.insert("entry".into(), "old words".into());
        std::fs::remove_file(&notes).unwrap();
        app.show(Instant::now());
        let WorkerReq::Line(line) = req_rx.try_recv().unwrap() else { panic!("expected start") };
        let call: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(call["event"], "start");
        assert_eq!(call["notes"], "");
        assert_eq!(call["fields"]["entry"], "");
        assert!(!notes.exists());
    }

    #[test]
    fn mini_windows_preview_show_input_notes_reopen_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let id = "7469702063616c63756c61746f72"; // "tip calculator"
        std::fs::create_dir(root.join(id)).unwrap();
        let html = page(
            r#"<h1>Tip</h1><input id="bill" type="number" /><button id="clear">Clear</button><output id="amount" />"#,
            r#"
            function step(event, fields, notes) {
                if (event === "start" && notes) return {fields: {bill: notes}, text: {amount: (Number(notes) * .2).toFixed(2)}};
                if (event === "clear") return {fields: {bill: ""}, text: {amount: "0.00"}, notes: ""};
                const bill = fields.bill || "";
                return {text: {amount: (Number(bill) * .2).toFixed(2)}, notes: bill};
            }
            "#,
        );
        let mut windows = MiniWindows::default();
        let (tx, rx) = mpsc::channel();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let preview_line = format!(
            "\u{1}mini {}",
            serde_json::json!({"kind":"preview","id":id,"seq":1,"page":{"name":"Tip calculator","html":html}})
        );
        let root_c = root.clone();
        let wake_c = wake.clone();
        let tx_c = tx.clone();
        windows.wire_with(
            &preview_line,
            "task-1",
            Instant::now(),
            move |k| Some(root_c.join(k).join("notes")),
            move |code| WorkerHandle::spawn_in_process(code, wake_c),
            move |seq, ok| {
                let _ = tx_c.send((seq, ok));
            },
        );
        assert_eq!(wait_reply(&rx, &mut windows), (1, true));
        assert!(!windows.shown.contains_key(id));
        // Show moves preview into shown and is idle (no repaint requested).
        let show_line = format!("\u{1}mini {}", serde_json::json!({"kind":"show","id":id,"seq":1}));
        let root_c = root.clone();
        let wake_c = wake.clone();
        windows.wire_with(
            &show_line,
            "task-1",
            Instant::now(),
            move |k| Some(root_c.join(k).join("notes")),
            move |code| WorkerHandle::spawn_in_process(code, wake_c),
            |_, _| {},
        );
        assert!(windows.shown.contains_key(id));
        assert!(windows.poll_at(Instant::now()).is_none());

        // Type into bill and trigger input -> updates output and saves notes atomically.
        windows.shown.get_mut(id).unwrap().texts.insert("bill".into(), "40".into());
        windows.shown.get_mut(id).unwrap().trigger("input", Instant::now());
        let wait = Instant::now();
        while wait.elapsed() < Duration::from_secs(2) {
            windows.poll_at(Instant::now());
            if windows.shown[id].outputs.get("amount").map(String::as_str) == Some("8.00") {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(windows.shown[id].outputs.get("amount").map(String::as_str), Some("8.00"));
        assert_eq!(std::fs::read_to_string(root.join(id).join("notes")).unwrap(), "40");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(root.join(id).join("notes")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Reopen of identical live page succeeds immediately without spawning a new worker.
        let preview2 = format!(
            "\u{1}mini {}",
            serde_json::json!({"kind":"preview","id":id,"seq":2,"page":{"name":"Tip calculator","html":html}})
        );
        let root_c = root.clone();
        let tx_c = tx.clone();
        windows.wire_with(
            &preview2,
            "task-2",
            Instant::now(),
            move |k| Some(root_c.join(k).join("notes")),
            |_| panic!("reopen should not spawn a new worker"),
            move |seq, ok| {
                let _ = tx_c.send((seq, ok));
            },
        );
        assert_eq!(rx.try_recv().unwrap(), (2, true));

        // A second window has its own state. Closing and opening the first reads its notes.
        let second = preview_line.replace(id, "6162");
        let second_show = show_line.replace(id, "6162");
        let send = |windows: &mut MiniWindows, line: &str, task: &str| {
            let reply = tx.clone();
            windows.wire_with(line, task, Instant::now(), |k| Some(root.join(k).join("notes")),
                |code| WorkerHandle::spawn_in_process(code, wake.clone()),
                move |seq, ok| { let _ = reply.send((seq, ok)); });
        };
        send(&mut windows, &second, "second-window");
        assert_eq!(wait_reply(&rx, &mut windows), (1, true));
        send(&mut windows, &second_show, "second-window");
        assert_eq!(windows.shown["6162"].notes, "");
        windows.close(id);
        assert_eq!(windows.shown.len(), 1);
        send(&mut windows, &preview_line, "open-again");
        assert_eq!(wait_reply(&rx, &mut windows), (1, true));
        send(&mut windows, &show_line, "open-again");
        assert_eq!(windows.shown[id].texts["bill"], "40");
        assert_eq!(windows.shown.len(), 2);

        // Delete closes the window.
        let del_line = format!("\u{1}mini {}", serde_json::json!({"kind":"delete","id":id}));
        let root_c = root.clone();
        windows.wire_with(
            &del_line,
            "task-3",
            Instant::now(),
            move |k| Some(root_c.join(k).join("notes")),
            |_| unreachable!(),
            |_, _| {},
        );
        assert!(!windows.shown.contains_key(id));
    }

    #[test]
    fn mini_windows_failure_and_tick_scheduling() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let mut windows = MiniWindows::default();
        let (tx, rx) = mpsc::channel();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});

        // Bad markup fails preview immediately.
        let bad_line = format!(
            "\u{1}mini {}",
            serde_json::json!({"kind":"preview","id":"6162","seq":1,"page":{"name":"Bad","html":"<html><body><img src=\"x\"/></body></html>"}})
        );
        let root_c = root.clone();
        let tx_c = tx.clone();
        windows.wire_with(
            &bad_line,
            "t-bad",
            Instant::now(),
            move |k| Some(root_c.join(k).join("notes")),
            |_| panic!("bad markup should not spawn"),
            move |seq, ok| {
                let _ = tx_c.send((seq, ok));
            },
        );
        assert_eq!(rx.try_recv().unwrap(), (1, false));

        // App with tick schedules deferred repaint, and throwing on button fails only this app.
        let html = page(
            r#"<button id="boom">Boom</button><output id="out" />"#,
            r#"
            var n = 0;
            function step(event) {
                if (event === "boom") throw new Error("crash");
                n += 1;
                return {text: {out: String(n)}, after: 200};
            }
            "#,
        );
        let line = format!(
            "\u{1}mini {}",
            serde_json::json!({"kind":"preview","id":"6364","seq":2,"page":{"name":"Ticker","html":html}})
        );
        let root_c = root.clone();
        let wake_c = wake.clone();
        let tx_c = tx.clone();
        windows.wire_with(
            &line,
            "t-tick",
            Instant::now(),
            move |k| Some(root_c.join(k).join("notes")),
            move |code| WorkerHandle::spawn_in_process(code, wake_c),
            move |seq, ok| {
                let _ = tx_c.send((seq, ok));
            },
        );
        assert_eq!(wait_reply(&rx, &mut windows), (2, true));
        let show = format!("\u{1}mini {}", serde_json::json!({"kind":"show","id":"6364","seq":2}));
        let root_c = root.clone();
        windows.wire_with(
            &show,
            "t-tick",
            Instant::now(),
            move |k| Some(root_c.join(k).join("notes")),
            |_| unreachable!(),
            |_, _| {},
        );
        let wait = windows.poll_at(Instant::now());
        assert!(wait.is_some() && wait.unwrap() <= Duration::from_millis(250));

        let due = windows.shown["6364"].next_tick.unwrap();
        windows.poll_at(due);
        let until = Instant::now() + Duration::from_secs(2);
        while windows.shown["6364"].outputs.get("out").map(String::as_str) != Some("2") {
            assert!(Instant::now() < until, "the timer did not tick");
            thread::sleep(Duration::from_millis(10));
            windows.poll_at(due);
        }

        // Trigger crash -> status becomes STOPPED_MESSAGE.
        windows.shown.get_mut("6364").unwrap().trigger("boom", Instant::now());
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(2) {
            windows.poll_at(Instant::now());
            if windows.shown["6364"].failed {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(windows.shown["6364"].failed);
        assert_eq!(windows.shown["6364"].status, STOPPED_MESSAGE);
        assert!(windows.poll_at(Instant::now()).is_none());
    }
}
