use super::*;
use crate::record_words::{self, Command as Words};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Arc,
};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::capture;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::capture;

const LIMIT: u64 = 1_000_000_000;
pub(super) const SAVED: &str = "Saved to Videos";

#[derive(Default)]
pub(super) struct Movie {
    active: Option<Active>,
    last: Option<(PathBuf, Instant)>,
    intent: Option<mpsc::Receiver<Result<String, String>>>,
}
struct Active {
    stop: Arc<AtomicBool>,
    worker: thread::JoinHandle<Result<PathBuf, String>>,
    events: mpsc::Receiver<Event>,
    since: Option<Instant>,
    task: Option<String>,
    spoken: bool,
    job: Option<String>,
    stop_at: Option<Instant>,
}
enum Event {
    Started,
    Notice(&'static str),
}

struct Request {
    window: bool,
    microphone: bool,
    seconds: Duration,
    stop: Arc<AtomicBool>,
    events: mpsc::Sender<Event>,
}
impl Request {
    fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }
    fn started(&self) {
        let _ = self.events.send(Event::Started);
    }
    fn notice(&self, text: &'static str) {
        let _ = self.events.send(Event::Notice(text));
    }
}

#[cfg(any(windows, target_os = "linux", test))]
pub(super) struct Reserved {
    path: Option<PathBuf>,
}

#[cfg(any(windows, target_os = "linux", test))]
impl Reserved {
    pub(super) fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }
    pub(super) fn keep(mut self) -> PathBuf {
        self.path.take().expect("reserved path already kept")
    }
}

#[cfg(any(windows, target_os = "linux", test))]
impl Drop for Reserved {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum StopTarget {
    Movie,
    Watch,
    None,
}

pub(super) fn stop_target(movie_running: bool, watch_recording: bool) -> StopTarget {
    if movie_running {
        StopTarget::Movie
    } else if watch_recording {
        StopTarget::Watch
    } else {
        StopTarget::None
    }
}

fn reserve(ext: &str) -> Result<(PathBuf, std::fs::File), String> {
    let folder = crate::platform::folder_path("Movies").ok_or("Can't find Videos.")?;
    std::fs::create_dir_all(&folder).map_err(|_| "Can't create Videos.")?;
    let name = chrono::Local::now().format("Screen Recording %Y-%m-%d at %H.%M.%S").to_string();
    for i in 1..=10000 {
        let suffix = if i == 1 { String::new() } else { format!(" ({i})") };
        let path = folder.join(format!("{name}{suffix}.{ext}"));
        let mut options = std::fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.write(true).create_new(true).open(&path) {
            Ok(f) => return Ok((path, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => break,
        }
    }
    Err("Can't save to Videos.".into())
}

impl Movie {
    pub(super) fn running(&self) -> bool {
        self.active.is_some() || self.intent.is_some()
    }
    pub(super) fn capturing(&self) -> bool {
        self.active.as_ref().is_some_and(|active| !active.stop.load(Relaxed))
    }
    pub(super) fn stop(&mut self) {
        self.intent = None;
        if let Some(active) = &self.active {
            active.stop.store(true, Relaxed);
        }
    }
    pub(super) fn shutdown(&mut self) {
        self.stop();
        if let Some(active) = self.active.take() {
            let _ = active.worker.join();
        }
    }
    pub(super) fn mark(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(a) = self.active.as_ref() else { return false };
        let seconds = a.since.map_or(0, |t| t.elapsed().as_secs());
        if ui
            .button(egui::RichText::new(format!("● {seconds}s")).color(Color32::LIGHT_RED))
            .on_hover_text("Stop recording")
            .clicked()
        {
            self.stop();
        }
        true
    }
    pub(super) fn show(&self, ui: &mut egui::Ui, result: &str) {
        if !result.ends_with(SAVED) {
            return;
        }
        if let Some((path, _)) = &self.last {
            if ui.button("Show").clicked() {
                let path = path.clone();
                thread::spawn(move || {
                    #[cfg(windows)]
                    let _ = Command::new("explorer.exe").arg("/select,").arg(path).spawn();
                    #[cfg(target_os = "linux")]
                    if let Some(folder) = path.parent() {
                        let _ = Command::new("xdg-open").arg(folder).spawn();
                    }
                });
            }
        }
    }
    pub(super) fn followup(&mut self, text: &str) -> Option<String> {
        let (path, at) = self.last.as_ref()?;
        let lower = text.trim().trim_end_matches(['.', '!']).to_lowercase();
        let words: Vec<_> = lower.split_whitespace().collect();
        let line = words.strip_prefix(&["please"]).unwrap_or(&words);
        if at.elapsed().as_secs() >= 600 || !path.is_file() {
            return None;
        }
        match line {
            ["send" | "share" | "put" | "move" | "copy" | "show" | "open" | "attach", rest @ ..]
                if matches!(rest, ["it", ..] | ["the", "recording" | "video", ..]) =>
            {
                Some(format!("{text} (use the screen recording file {})", serde_json::to_string(path).ok()?))
            }
            _ => None,
        }
    }
}

impl Bar {
    pub(super) fn movie_request(&mut self, text: &str, spoken: bool) -> bool {
        let command = record_words::read(text);
        if self.tasks.asking.is_some() && command != Some(Words::Stop) {
            return false;
        }
        match command {
            None if record_words::candidate(text) => {
                let (provider, model) = self.key();
                let text = text.to_owned();
                let (tx, rx) = mpsc::channel();
                self.movie.intent = Some(rx);
                thread::spawn(move || {
                    let _ = tx.send(crate::record_intent::interpret(&text, &provider, &model));
                });
            }
            None => return false,
            Some(Words::Stop) => match stop_target(self.movie.running(), self.watch.is_recording()) {
                StopTarget::Movie => self.movie.stop(),
                StopTarget::Watch => self.watch.stop_with_saved_ctx(false, &mut self.result, self.send.clone()),
                StopTarget::None => self.result = "No recording is running.".into(),
            },
            Some(Words::BadLength) => self.result = "Choose 1 second to 10 minutes.".into(),
            Some(Words::Start { window, microphone, seconds, task }) => {
                if self.movie.active.is_some() {
                    self.result = "Already recording.".into();
                    return true;
                }
                self.movie.intent = None;
                self.movie.last = None;
                let (events, rx) = mpsc::channel();
                let stop = Arc::new(AtomicBool::new(false));
                let request =
                    Request { window, microphone, seconds: Duration::from_secs(seconds.into()), stop: stop.clone(), events };
                self.movie.active = Some(Active {
                    stop,
                    worker: thread::spawn(move || capture(request)),
                    events: rx,
                    since: None,
                    task,
                    spoken,
                    job: None,
                    stop_at: None,
                });
                self.result = "Starting screen recording…".into();
            }
        }
        self.drop_warm();
        true
    }
    pub(super) fn poll_movie(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.movie.intent {
            ctx.request_repaint_after(Duration::from_millis(100));
            if let Ok(result) = rx.try_recv() {
                self.movie.intent = None;
                match result {
                    Ok(text) => {
                        self.movie_request(&text, false);
                    }
                    Err(e) => self.result = e,
                }
                self.sync_height(ctx);
            }
        }
        let Some(a) = self.movie.active.as_mut() else { return };
        ctx.request_repaint_after(Duration::from_millis(100));
        if a.worker.is_finished() {
            let active = self.movie.active.take().unwrap();
            self.result = match active.worker.join() {
                Ok(Ok(path)) => {
                    self.movie.last = Some((path, Instant::now()));
                    active
                        .events
                        .try_iter()
                        .find_map(|event| match event {
                            Event::Notice(msg) => Some(format!("{msg} {SAVED}")),
                            Event::Started => None,
                        })
                        .unwrap_or_else(|| SAVED.into())
                }
                Ok(Err(s)) => s,
                Err(_) => "Recording interrupted.".into(),
            };
            self.sync_height(ctx);
            return;
        }
        if let Some(id) = &a.job {
            if !self.procs.contains_key(id)
                && *a.stop_at.get_or_insert_with(|| Instant::now() + Duration::from_secs(1)) <= Instant::now()
            {
                a.stop.store(true, Relaxed);
            }
        }
        match a.events.try_recv() {
            Ok(Event::Started) if !a.stop.load(Relaxed) => {
                a.since = Some(Instant::now());
                self.result.clear();
                if let Some(task) = a.task.take() {
                    if self.tasks.running.len() >= crate::ui::tasks::MAX_RUNNING
                        || !self.tasks.running.is_empty() && self.tasks.running.iter().all(|w| w.cancelled)
                    {
                        a.stop.store(true, Relaxed);
                        self.result = "No room for a new task.".into();
                        return;
                    }
                    let cmds = self.tasks.start_task(&task, a.spoken);
                    a.job = cmds.iter().find_map(|cmd| if let TaskCmd::Start { id, .. } = cmd { Some(id.clone()) } else { None });
                    if a.job.is_none() {
                        a.stop.store(true, Relaxed);
                    }
                    self.apply_cmds(cmds);
                }
            }
            Ok(Event::Notice(msg)) => {
                self.result = msg.into();
                self.sync_height(ctx);
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_recording_prefers_screen_recording_then_watch_then_none() {
        assert_eq!(stop_target(true, false), StopTarget::Movie);
        assert_eq!(stop_target(false, true), StopTarget::Watch);
        assert_eq!(stop_target(true, true), StopTarget::Movie);
        assert_eq!(stop_target(false, false), StopTarget::None);
    }

    #[test]
    fn reserved_file_guard_deletes_on_failure_and_keeps_on_finish() {
        let dir = std::env::temp_dir();
        let fail_path = dir.join(format!("openfall-reserved-fail-{}.mp4", std::process::id()));
        std::fs::write(&fail_path, b"").unwrap();
        let res: Result<PathBuf, &'static str> = (|| {
            let _guard = Reserved::new(fail_path.clone());
            Err("encoder init failed")
        })();
        assert!(res.is_err());
        assert!(!fail_path.exists(), "reserved file was left behind on failure");

        let ok_path = dir.join(format!("openfall-reserved-ok-{}.mp4", std::process::id()));
        std::fs::write(&ok_path, b"mp4data").unwrap();
        let kept = {
            let guard = Reserved::new(ok_path.clone());
            guard.keep()
        };
        assert_eq!(kept, ok_path);
        assert!(ok_path.exists(), "finished file was wrongly removed");
        let _ = std::fs::remove_file(&ok_path);
    }
}
