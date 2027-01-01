//! Openfall's own pointer lives as long as the bar, in a small process of its own. The engines say where it goes.
use super::*;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Held {
    child: Option<Child>,
    input: Option<ChildStdin>,
    jobs: Vec<(String, String, [u8; 3])>,
}
#[derive(Clone, Default)]
pub(super) struct Cursor(Arc<Mutex<Held>>);

impl Cursor {
    fn held(&self) -> std::sync::MutexGuard<'_, Held> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn alive(&self) -> bool {
        let mut h = self.held();
        h.input.is_some() && h.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }
    pub fn start(&self, look: &crate::ui::look::Look, send: mpsc::Sender<Event>, ctx: egui::Context) {
        if self.alive() || std::env::var("OPENFALL_OVERLAY").as_deref() == Ok("0") { return; }
        let Ok(exe) = std::env::current_exe() else { return };
        let mut cmd = Command::new(exe);
        cmd.args(["--overlay", "--persistent"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
        let Ok(mut child) = cmd.spawn() else { return };
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || for line in io::BufReader::new(out).lines().map_while(Result::ok) {
                // Escape twice.
                if line.trim() == "stop" { if send.send(Event::Halt).is_err() { return; } ctx.request_repaint(); }
            });
        }
        { let mut h = self.held(); (h.input, h.child) = (child.stdin.take(), Some(child)); }
        self.say(&look.event(false).to_string());
    }
    pub fn say(&self, line: &str) { self.held().write(line); }
    /// What the engine of this job says. While several work, each pointer hears only its own.
    pub fn relay(&self, line: &str, job: &str) {
        let mut h = self.held();
        match h.jobs.iter().find(|j| h.jobs.len() > 1 && j.0 == job) {
            Some(_) if line.contains(r#""ev":"end""#) || line.contains(r#""state":"idle""#) => {}
            Some((id, _, _)) if line.starts_with('{') => { let line = format!("{{\"worker\":{},{}", serde_json::json!(id), &line[1..]); h.write(&line); }
            _ => h.write(line),
        }
    }
    pub fn jobs(&self, jobs: Vec<(String, String, [u8; 3])>) {
        let mut h = self.held();
        if h.jobs == jobs { return; }
        let many = h.jobs.len() > 1 || jobs.len() > 1;
        h.jobs = jobs;
        if !many { return; }
        let list: Vec<_> = if h.jobs.len() < 2 { vec![] } else { h.jobs.iter().map(|(id, label, rgb)| serde_json::json!({"id": id, "label": label, "rgb": rgb})).collect() };
        h.write(&serde_json::json!({"ev": "workers", "jobs": list}).to_string());
    }
    /// Into this place, if there is one, and gone.
    pub fn leave(&self, to: Option<[f64; 2]>) {
        let mut h = self.held();
        if let Some(to) = to { h.write(&serde_json::json!({"ev": "leave", "to": to}).to_string()); }
        h.input = None;
        if let Some(mut child) = h.child.take() { std::thread::spawn(move || child.wait()); }
    }
}
impl Held {
    fn write(&mut self, line: &str) {
        if self.input.as_mut().is_some_and(|i| writeln!(i, "{line}").and_then(|_| i.flush()).is_err()) { self.input = None; }
    }
}

impl Bar {
    /// Beside the widest island. It comes out of the island when that is there.
    pub(super) fn bring_cursor(&mut self, ctx: &egui::Context, flies: bool) {
        if self.request.is_some() { return; }
        self.cursor.start(&self.look, self.send.clone(), ctx.clone());
        let Some(nest) = self.middle() else { return };
        let k = f64::from(ctx.pixels_per_point());
        let at = |x: f32| [f64::from(x) * k, f64::from(nest.y) * k];
        let mut home = serde_json::json!({"ev": "home", "at": at(nest.x + island::MOST / 2. + 24.)});
        if flies { home["from"] = serde_json::json!(at(nest.x)); home["after"] = serde_json::json!(1.1); }
        self.cursor.say(&home.to_string());
    }
    pub(super) fn cursor_goes(&mut self, ctx: &egui::Context) {
        let k = f64::from(ctx.pixels_per_point());
        self.cursor.leave(self.middle().map(|p| [f64::from(p.x) * k, f64::from(p.y) * k]));
    }
    /// Once in every turn: one that an engine could not tell about its end, and one that has gone, come back to rest.
    pub(super) fn tend_cursor(&mut self, ctx: &egui::Context) {
        let busy = !self.procs.is_empty() || self.live.is_some();
        if std::mem::replace(&mut self.cursor_works, busy) == busy { return; }
        if !busy { self.cursor.say(r#"{"ev":"rest"}"#); } else if !self.cursor.alive() && !self.away { self.bring_cursor(ctx, false); }
    }
}
