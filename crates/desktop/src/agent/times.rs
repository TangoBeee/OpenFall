use super::{private_flag, trace, Instant};

pub(super) struct Task(Instant, Option<Instant>);
impl Task {
    pub(super) fn start(at: Instant) -> Self {
        let old = private_flag().clock.lock().unwrap().replace(at);
        trace(at, "task started");
        Self(at, old)
    }
}
impl Drop for Task {
    fn drop(&mut self) {
        trace(self.0, "task finished");
        *private_flag().clock.lock().unwrap() = self.1;
    }
}

pub(super) fn clock(fallback: Instant) -> Instant {
    private_flag().clock.lock().unwrap().unwrap_or(fallback)
}

#[derive(Default)]
struct Row {
    last: f64,
    model: f64,
    silent: f64,
    doing: f64,
    waiting: f64,
    pending: f64,
    asking: bool,
    acting: bool,
    paused: bool,
    extras: usize,
}

impl Row {
    fn event(&mut self, at: f64, what: &str) {
        let elapsed = at - self.last;
        self.last = at;
        if self.paused { self.waiting += elapsed; }
        else if self.acting { self.doing += elapsed; }
        else if self.asking { self.pending += elapsed; }
        else { self.waiting += elapsed; }
        if matches!(what, "waiting for control" | "waiting for provider") { self.paused = true; }
        else if matches!(what, "control checked" | "provider ready") { self.paused = false; }
        else if what.starts_with("turn ") && what.contains(" sent ") || what.starts_with("question sent ") || what.contains(" turn ") && what.contains(" sent ") {
            self.asking = true;
        } else if what == "silent model extra request" || what.ends_with("gave no answer") || what.contains("is silent:") {
            self.extras += usize::from(what == "silent model extra request");
            self.silent += std::mem::take(&mut self.pending);
        } else if what.ends_with("step started") {
            self.paused = what.starts_with("Wait ") || what.starts_with("Pause ");
            self.acting = !self.paused;
            self.model += std::mem::take(&mut self.pending);
        } else if what.ends_with("step returned") || what.ends_with("step failed") {
            self.acting = false;
            self.paused = false;
        } else if matches!(what, "turn finished" | "question answered" | "task finished" | "transient provider error, retrying")
            || (what.starts_with("live turn ") || what.starts_with("board turn ")) && what.contains(": ") {
            self.asking = what == "transient provider error, retrying";
            self.model += std::mem::take(&mut self.pending);
        }
    }
}

fn rows(log: &str) -> Vec<Row> {
    let mut active = std::collections::HashMap::<u32, Row>::new();
    let mut done = vec![];
    for line in log.lines() {
        let mut words = line.split_whitespace();
        let (Some(pid), Some(at)) = (words.next().and_then(|s| s.parse().ok()), words.next().and_then(|s| s.parse::<f64>().ok())) else { continue };
        if !at.is_finite() || at < 0. { continue; }
        let what = words.collect::<Vec<_>>().join(" ");
        if what == "task started" { active.insert(pid, Row::default()); }
        let Some(row) = active.get_mut(&pid) else { continue };
        if at < row.last { continue; }
        row.event(at, &what);
        if what == "task finished" { done.push(active.remove(&pid).unwrap()); }
    }
    done
}

pub(crate) fn print() -> Result<(), String> {
    let path = crate::providers::config_dir().ok_or("No config folder")?.join("timing.log");
    let log = match std::fs::read_to_string(path) {
        Ok(log) => log,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    for r in rows(&log).iter().rev().take(10) {
        println!("{:.2} {:.2} {:.2} {:.2} {}", r.model, r.silent, r.doing, r.waiting, r.extras);
    }
    Ok(())
}

#[test]
fn one_clock_and_no_overlap() {
    let at = Instant::now() - std::time::Duration::from_secs(2);
    let _task = Task::start(at);
    assert_eq!(clock(Instant::now()), at);
    let log = "1 0 task started
1 1 turn 0 sent (20 chars)
2 0 task started
1 5 silent model extra request
1 5.5 waiting for control
1 6 control checked
1 6 Click step started
1 6.5 page there
2 1 task finished
1 7 Click step returned
1 7.5 turn finished
1 8 task finished";
    let r = rows(log);
    assert_eq!(r[0].waiting, 1.);
    let t = &r[1];
    assert_eq!((t.model, t.silent, t.doing, t.waiting, t.extras), (1., 4., 1., 2., 1));
}
