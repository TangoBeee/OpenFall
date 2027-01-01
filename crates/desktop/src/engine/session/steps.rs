use super::*;

/// Where a drawing goes: an element, or a point in percent of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Id(usize),
    Pct(f64, f64),
}
impl Anchor {
    /// "#12", "12", "30%,40%" or "30,40" (percent of the window).
    pub fn parse(s: &str) -> Option<Anchor> {
        let s = s.trim();
        if let Some((x, y)) = s.split_once(',') {
            let n = |t: &str| t.trim().trim_end_matches('%').parse::<f64>().ok().filter(|v| (0. ..=100.).contains(v));
            return Some(Anchor::Pct(n(x)?, n(y)?));
        }
        s.trim_start_matches('#').parse().ok().map(Anchor::Id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Draw on the overlay: arrow, line, box, circle, text, or clear. Sends no input.
    Draw { shape: String, a: Option<Anchor>, b: Option<Anchor>, text: String, color: Option<String> },
    Numbers,
    Select(usize),
    Point { id: usize, text: String },
    Zoom(usize),
    ZoomAt([u32; 4]),
    Hold { down: bool, key: Option<String>, id: Option<usize> },
    Gesture { kind: Gesture, id: usize, to: Option<usize> },
    GestureAt { kind: Gesture, at: (u32, u32), to: Option<(u32, u32)>, label: String },
    Click { id: usize, expect: Option<String> },
    Fill { id: usize, text: String },
    Type { id: Option<usize>, text: String },
    Key { keys: String },
    /// 0 pages is half a one.
    Scroll { id: Option<usize>, down: bool, pages: u8 },
    Focus { id: usize },
    Open { app: String },
    /// Ask an app to quit, wherever its windows are.
    Quit { app: String },
    /// Open a normalized https link, in the named browser when given.
    Goto { url: String, app: Option<String> },
    /// Look for text on the current screen.
    Find { text: String },
    /// A plain delay, at most 10 seconds.
    Pause { secs: f64 },
    Wait { text: String, absent: bool, secs: f64 },
    /// Draw shapes into this part of the last screenshot, with the tool that is chosen in the app.
    Sketch { area: [u32; 4], shapes: String },
    /// Type the words that are shown, as a typing test wants it.
    CopyType,
    /// Write into a cell of a spreadsheet. Tabs and line breaks go on with the next column and row.
    Cell { at: String, text: String },
    /// Select or replace a byte range in the focused text field without touching surrounding text.
    TextRange { edit: bool },
    /// Choose a command by its name: of the app's own menus, or of the menu that this one thing has.
    Menu { id: Option<usize>, name: String },
    /// Run a command of the system: a line for the shell.
    Run { line: String },
    /// Look something up on the web without a browser: some words, or the numbers of what was found.
    Web { what: String },
    /// Inspect full parameter schema of one external MCP tool.
    ToolInfo { target: String },
    /// Call one external MCP tool (`server/tool`) with JSON arguments.
    ToolCall { target: String, args: Value },
    /// Take a screenshot for the model.
    Look,
    /// Click a point on the last screenshot, in its pixels. `label` is what
    /// the model says is there; risk rules read it.
    ClickAt { x: u32, y: u32, label: String },
}
impl Step {
    /// The control this step acts on, by id.
    pub fn target(&self) -> Option<usize> {
        match self {
            Step::Click { id, .. } | Step::Fill { id, .. } | Step::Focus { id } | Step::Gesture { id, .. }
                | Step::Point { id, .. } | Step::Zoom(id) => Some(*id),
            Step::Type { id, .. } | Step::Scroll { id, .. } | Step::Menu { id, .. } => *id,
            _ => None,
        }
    }
    /// Does it need no app in front? Everything else needs the current screen.
    pub fn apart(&self) -> bool { matches!(self, Step::Open { .. } | Step::Quit { .. } | Step::Goto { .. } | Step::Pause { .. } | Step::Run { .. } | Step::Web { .. } | Step::ToolInfo { .. } | Step::ToolCall { .. }) }
    pub fn describe(&self, label: &dyn Fn(usize) -> String) -> String {
        match self {
            Step::Draw { shape, .. } if shape == "clear" => "Clear drawings".into(),
            Step::Draw { shape, text, .. } if !text.is_empty() => format!("Draw {shape} {:?}", clip(text, 40)),
            Step::Draw { shape, .. } => format!("Draw {shape}"),
            Step::Numbers => "Show numbers".into(),
            Step::Select(n) => format!("Select number {n}"),
            Step::Point { id, text } => format!("Point at {}: {}", label(*id), clip(text, 160)),
            Step::Zoom(id) => format!("Zoom {}", label(*id)),
            Step::ZoomAt(rect) => format!("Zoom {rect:?}"),
            Step::Hold { down, key, id } => format!("{} {}", if *down { "Hold" } else { "Release" },
                key.clone().unwrap_or_else(|| format!("mouse {}", id.map(label).unwrap_or_default()))),
            Step::Gesture { kind, id, to } => format!("{} {}{}", kind.name(), label(*id),
                to.map(|i| format!(" to {}", label(i))).unwrap_or_default()),
            Step::GestureAt { kind, at: (x, y), to, .. } => format!("{} {x},{y}{}", kind.name(),
                to.map(|(a, b)| format!(" to {a},{b}")).unwrap_or_default()),
            Step::Click { id, .. } => format!("Click {}", label(*id)),
            Step::Fill { id, .. } => format!("Fill {}", label(*id)),
            Step::Type { .. } => "Type text".into(),
            Step::Key { keys } => format!("Press {keys}"),
            Step::Scroll { down, .. } => format!("Scroll {}", if *down { "down" } else { "up" }),
            Step::Focus { id } => format!("Focus {}", label(*id)),
            Step::Open { app } => format!("Open {app}"),
            Step::Quit { app } => format!("Quit {app}"),
            Step::Goto { url, .. } => format!("Open {}", clip(url.strip_prefix("https://").unwrap_or(url), 80)),
            Step::Find { text } => format!("Find {:?}", clip(text, 40)),
            Step::Pause { secs } => format!("Wait {secs}s"),
            Step::Wait { text, absent, .. } => {
                format!("Wait for {:?} to {}", clip(text, 40), if *absent { "go" } else { "appear" })
            }
            Step::Sketch { shapes, .. } => format!("Draw {}", clip(shapes.trim(), 60)),
            Step::CopyType => "Type the words that are shown".into(),
            Step::Cell { at, .. } => format!("Fill the cell {}", clip(at, 12)),
            Step::TextRange { edit: true } => "Edit text".into(),
            Step::TextRange { edit: false } => "Select text".into(),
            Step::Menu { id: None, name } => format!("Choose {}", clip(name.trim(), 60)),
            Step::Menu { id: Some(id), name } => format!("{} {}", clip(name.trim(), 60), label(*id)),
            Step::Run { line } if line.starts_with("files ") => crate::platform::file_step::Action::parse(line[6..].trim()).map_or("Work with files".into(), |a| clip(&a.called(), 120)),
            Step::Run { line } => format!("Run {}", clip(line.trim(), 80)),
            Step::Web { what } => format!("Look up {}", clip(what.trim(), 80)),
            Step::ToolInfo { target } => format!("Inspect tool {}", clip(target.trim(), 80)),
            Step::ToolCall { target, .. } => format!("Use tool {}", clip(target.trim(), 80)),
            Step::Look => "Look at the window".into(),
            Step::ClickAt { label, .. } if !label.trim().is_empty() => format!("Click {:?}", clip(label, 40)),
            Step::ClickAt { x, y, .. } => format!("Click at {x},{y}"),
        }
    }
    /// Parse the structured form used by the MCP `act` tool.
    pub fn from_json(v: &Value) -> Result<Step> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let id = v.get("id").and_then(Value::as_u64).map(|n| n as usize);
        let need = |k: &str| s(k).filter(|t| !t.is_empty()).ok_or(format!("{k} is required"));
        let op = s("op").ok_or("op is required")?;
        let step = match op.as_str() {
            "click" => Step::Click { id: id.ok_or("id is required")?, expect: s("expect").filter(|t| !t.is_empty()) },
            "fill" => Step::Fill { id: id.ok_or("id is required")?, text: s("text").unwrap_or_default() },
            "type" => Step::Type { id, text: need("text")? },
            "key" => Step::Key { keys: need("keys")? },
            "scroll" => Step::Scroll {
                id,
                down: s("direction").as_deref() != Some("up"),
                pages: v.get("pages").and_then(Value::as_u64).unwrap_or(1).min(10) as u8,
            },
            "focus" => Step::Focus { id: id.ok_or("id is required")? },
            "open" => Step::Open { app: need("app")? },
            "quit" => Step::Quit { app: need("app")? },
            "goto" => Step::Goto { url: crate::net::navigation::target(&need("url")?)?.url, app: s("app").filter(|a| !a.is_empty()) },
            "wait" => Step::Wait {
                text: need("text")?,
                absent: v.get("absent").and_then(Value::as_bool).unwrap_or(false),
                secs: v.get("timeout").and_then(Value::as_f64).unwrap_or(5.).clamp(0., 15.),
            },
            "point" => Step::Point { id: id.ok_or("Missing id")?, text: s("text").unwrap_or_default() },
            "zoom" => Step::Zoom(id.ok_or("Missing id")?),
            "zoom_at" => {
                let n = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("Invalid zoom coordinate");
                Step::ZoomAt([n("x")?, n("y")?, n("w")?, n("h")?])
            }
            "hold" | "release" => Step::Hold { down: op == "hold", key: s("key"), id },
            "numbers" => Step::Numbers,
            "draw" => {
                let anchor = |k: &str| match &v[k] {
                    Value::Number(n) => n.as_u64().map(|n| Anchor::Id(n as usize)),
                    Value::String(s) => Anchor::parse(s),
                    Value::Array(p) if p.len() == 2 => Some(Anchor::Pct(p[0].as_f64()?.clamp(0., 100.), p[1].as_f64()?.clamp(0., 100.))),
                    _ => None,
                };
                Step::Draw {
                    shape: super::draw::shape_name(&s("shape").unwrap_or_else(|| "box".into()))?,
                    a: anchor("id").or_else(|| anchor("at")), b: anchor("to").or_else(|| anchor("to_at")),
                    text: s("text").unwrap_or_default(), color: s("color").filter(|c| !c.is_empty()),
                }
            }
            "select_number" => Step::Select(id.ok_or("Missing number")?),
            "look" => Step::Look,
            "copytype" => Step::CopyType,
            "menu" => Step::Menu { id, name: need("text")? },
            "run" => Step::Run { line: need("text")? },
            "web" => Step::Web { what: need("text")? },
            "cell" => Step::Cell { at: need("cell")?, text: s("text").unwrap_or_default() },
            "sketch" => {
                let n = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or(format!("{k} is required"));
                Step::Sketch { area: [n("x")?, n("y")?, n("w")?, n("h")?], shapes: need("shapes")? }
            }
            "double_click" | "right_click" | "hover" | "drag" => Step::Gesture {
                kind: Gesture::parse(&op).unwrap(), id: id.ok_or("id is required")?,
                to: if op == "drag" { Some(v["to"].as_u64().ok_or("to is required")? as usize) } else { None },
            },
            "click_at" | "double_click_at" | "right_click_at" | "hover_at" | "drag_at" => {
                let n = |k: &str| v.get(k).and_then(Value::as_f64).filter(|f| *f >= 0. && *f < 10000.).map(|f| f as u32).ok_or(format!("{k} is required"));
                let (x, y, label) = (n("x")?, n("y")?, s("label").or(s("text")).unwrap_or_default());
                if let Some(kind) = Gesture::parse(&op) {
                    let to = if kind == Gesture::Drag { Some((n("to_x")?, n("to_y")?)) } else { None };
                    Step::GestureAt { kind, at: (x, y), to, label }
                } else {
                    Step::ClickAt { x, y, label }
                }
            }
            _ => return Err(format!("Unknown op {op:?}")),
        };
        Ok(step)
    }
}
