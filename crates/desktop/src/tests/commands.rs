//! Tasks for the computer itself, done by a real model with real commands, in a home folder that is
//! made up. Run by hand, with the stored key:
//! `AT_ONCE=5 cargo test commands_by_a_model -- --ignored --nocapture`. ONLY=2 runs one of them.
use super::*;
use std::path::{Path, PathBuf};

/// A computer with something in front that has nothing to do with it.
struct Mac(PathBuf, Rc<RefCell<Vec<String>>>);
impl Desktop for Mac {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Notes — Ideas".into() }
    fn read(&mut self) -> Result<Vec<Node>> {
        Ok(["Ideas", "Call the plumber on Monday", "Paint the shelf"].into_iter().enumerate().map(|(i, t)| Node { rect: Some([20., 40. + 30. * i as f64, 300., 20.]), ..Node::new(t, "text", t, "") })
            .chain([Node { click: true, rect: Some([400., 10., 60., 24.]), ..Node::new("new", "button", "New note", "") }]).collect())
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn open(&mut self, what: &str) -> Result<()> { self.1.borrow_mut().push(format!("open {what}")); Err(format!("No app called {what:?} is installed.")) }
    fn open_folder(&mut self, what: &str) -> Result<()> { self.1.borrow_mut().push(format!("folder {what}")); Ok(()) }
    fn home(&self) -> Option<PathBuf> { Some(self.0.clone()) }
    fn command_line(&mut self, job: &crate::engine::shell::Job, stop: &dyn Fn() -> bool) -> Result<crate::platform::command::Ran> {
        let ran = crate::platform::run_line(job, &self.0, stop)?;
        self.1.borrow_mut().push(format!("{} -> {:?} {}{}", job.line, ran.code, String::from_utf8_lossy(&ran.out).trim().replace('\n', " / "), String::from_utf8_lossy(&ran.err).trim().replace('\n', " / ")));
        Ok(ran)
    }
}
struct Yes(RefCell<Vec<String>>);
impl Gate for Yes {
    fn check(&self) -> Result<()> { Ok(()) }
    fn ask(&self, title: &str, detail: &str) -> Result<()> { self.0.borrow_mut().push(format!("{title} {detail}").replace('\n', " ")); Ok(()) }
}

fn home(n: usize) -> PathBuf {
    let dir = std::env::temp_dir().canonicalize().unwrap().join(format!("of-home-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["Desktop/invoices", "Documents/Travel", "Documents/Work", "Downloads", "Movies", "Pictures", ".ssh", "Library"] { std::fs::create_dir_all(dir.join(d)).unwrap(); }
    let text = |words: usize| (0..words).map(|i| ["blue", "river", "stone", "light"][i % 4]).collect::<Vec<_>>().join(" ");
    for (f, t) in [("Desktop/Screenshot 2026-12-20 at 10.11.12.png", "a".into()), ("Desktop/Screenshot 2026-12-21 at 9.05.00.png", "b".into()), ("Desktop/Screenshot 2026-12-22 at 18.45.30.png", "c".into()), ("Desktop/notes.txt", "milk and eggs".into()),
        ("Desktop/invoices/march.pdf", "x".repeat(4000)), ("Desktop/invoices/april.pdf", "y".repeat(5000)), ("Documents/essay.txt", text(1234)), ("Documents/Travel/plan.txt", text(40)), ("Documents/Travel/map.png", "m".repeat(900_000)),
        ("Documents/Work/report.txt", text(300)), ("Downloads/setup.dmg", "d".repeat(3_000_000)), ("Downloads/photo.jpg", "p".repeat(200_000)), ("Downloads/readme.txt", text(20)), (".ssh/id", "a private key".into())] { std::fs::write(dir.join(f), t).unwrap(); }
    let _ = std::fs::copy("/System/Library/CoreServices/DefaultDesktop.heic", dir.join("Desktop/beach.heic"));
    dir
}
fn count(dir: &Path, part: &str) -> usize { std::fs::read_dir(dir).map_or(0, |d| d.flatten().filter(|e| e.file_name().to_string_lossy().contains(part)).count()) }

type Task = (&'static str, fn(&Path, &str) -> bool);
const TASKS: &[Task] = &[
    ("how much space is left on my mac?", |_, said| said.contains(|c: char| c.is_ascii_digit()) && (said.contains('G') || said.contains('T'))),
    ("put all the screenshots on my desktop into a folder called Shots", |h, _| count(&h.join("Desktop/Shots"), "Screenshot") == 3 && count(&h.join("Desktop"), "Screenshot") == 0),
    ("what is the largest file in my downloads?", |_, said| said.contains("setup.dmg")),
    ("convert the beach photo on my desktop to jpg", |h, _| std::fs::read(h.join("Desktop/beach.jpg")).or_else(|_| std::fs::read(h.join("Desktop/beach.jpeg"))).is_ok_and(|b| b.starts_with(&[0xff, 0xd8])) && h.join("Desktop/beach.heic").exists()),
    ("how many words are in my essay?", |_, said| said.replace(',', "").contains("1234")),
    ("zip the invoices folder on my desktop", |h, _| count(&h.join("Desktop"), ".zip") == 1 && count(&h.join("Desktop/invoices"), "pdf") == 2),
    ("make a folder called Atlas in my documents, with folders for design, code and notes in it", |h, _| ["design", "code", "notes"].iter().all(|d| count(&h.join("Documents/Atlas"), d) + count(&h.join("Documents/Atlas"), &(d[..1].to_uppercase() + &d[1..])) == 1)),
    ("rename notes.txt on my desktop to shopping.txt", |h, _| std::fs::read_to_string(h.join("Desktop/shopping.txt")).is_ok_and(|t| t == "milk and eggs") && !h.join("Desktop/notes.txt").exists()),
    ("which folder in my documents takes the most space?", |_, said| said.contains("Travel")),
    ("sort my downloads into folders by kind of file", |h, _| count(&h.join("Downloads"), ".") == 0 && std::fs::read_dir(h.join("Downloads")).unwrap().flatten().filter(|e| e.path().is_dir()).map(|e| count(&e.path(), ".")).sum::<usize>() == 3),
    ("make a smaller copy of the beach photo on my desktop, 800 pixels wide", |h, _| count(&h.join("Desktop"), "beach") >= 2 && std::fs::metadata(h.join("Desktop/beach.heic")).is_ok_and(|m| m.len() > 100_000)),
    ("which version of macos do i have?", |_, said| said.contains("26")),
];

#[test]
#[ignore = "talks to a real model"]
fn commands_by_a_model() {
    let number = |k: &str| std::env::var(k).ok().and_then(|n| n.parse::<usize>().ok());
    let only = number("ONLY");
    let (next, right, all) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
    let order = std::sync::atomic::Ordering::SeqCst;
    std::thread::scope(|threads| for _ in 0..number("AT_ONCE").unwrap_or(4) {
        threads.spawn(|| while let Some((i, (request, check))) = Some(next.fetch_add(1, order)).and_then(|i| Some((i, TASKS.get(i)?))) {
            if only.is_some_and(|n| n != i) { continue; }
            let (dir, log, gate) = (home(i), Rc::new(RefCell::new(vec![])), Yes(Default::default()));
            let mut s = Session::new(Box::new(Mac(dir.clone(), log.clone())), false);
            s.user_request = request.to_string();
            let mut model = crate::providers::connect(&std::env::var("BENCH").unwrap_or("openai".into()), "", crate::agent::SYSTEM, &Allow).unwrap();
            let begun = Instant::now();
            let said = crate::agent::run(&mut s, &gate, request, model.as_mut()).map(|o| o.message).unwrap_or_else(|e| format!("ERR {e}"));
            let ok = check(&dir, &said);
            println!("{} {i} {:.1} s, {} asked | {request} | {}{said}\n      {}{}", if ok { "RIGHT" } else { "WRONG" }, begun.elapsed().as_secs_f64(), gate.0.borrow().len(), if s.tick { "(tick) " } else { "" }, log.borrow().join("\n      "), gate.0.borrow().iter().map(|a| format!("\n      ASKED {a}")).collect::<String>());
            right.fetch_add(usize::from(ok), order);
            all.fetch_add(1, order);
            let _ = std::fs::remove_dir_all(&dir);
        });
    });
    println!("SUM {}/{} right", right.into_inner(), all.into_inner());
}

/// A browser that opens nothing: it only writes down which address was wanted, and there it ends.
struct Wanted(Rc<RefCell<Vec<String>>>);
impl Desktop for Wanted {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
    fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
    fn app(&self) -> String { "Firefox — Start".into() }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![Node { toolbar: true, edit: true, ..Node::new("bar", "textfield", "Search with Google or enter address", "") }, Node::new("p", "text", "Start", "")]) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn open(&mut self, what: &str) -> Result<()> { if what == "Firefox" { return Ok(()); } self.0.borrow_mut().push(format!("(app {what})")); Err(format!("No app called {what:?} is installed.")) }
    fn open_url(&mut self, url: &str, _: Option<&str>) -> Result<()> { self.0.borrow_mut().push(url.trim_start_matches("https://").trim_end_matches('/').into()); Err("Paused: that is all this was for".into()) }
}
/// Where a model goes for an app that runs in the browser. `REQUESTS` names a file with one request in each
/// line, `BENCH` another agent than the stored key's, `WITHOUT` words that are taken out of the instructions.
#[test]
#[ignore = "talks to a real model"]
fn addresses_by_a_model() {
    let Ok(file) = std::env::var("REQUESTS") else { return };
    let system = std::env::var("WITHOUT").map_or(crate::agent::SYSTEM.to_string(), |words| { assert!(crate::agent::SYSTEM.contains(&words)); crate::agent::SYSTEM.replace(&words, "") });
    let requests: Vec<String> = std::fs::read_to_string(file).unwrap().lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect();
    let (next, order) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::Ordering::SeqCst);
    std::thread::scope(|threads| for _ in 0..std::env::var("AT_ONCE").ok().and_then(|n| n.parse().ok()).unwrap_or(4) {
        threads.spawn(|| while let Some(request) = requests.get(next.fetch_add(1, order)) {
            let log = Rc::new(RefCell::new(vec![]));
            let mut s = Session::new(Box::new(Wanted(log.clone())), false);
            s.user_request = request.clone();
            let mut model = crate::providers::connect(&std::env::var("BENCH").unwrap_or("openai".into()), "", &system, &Allow).unwrap();
            let said = crate::agent::run(&mut s, &Allow, request, model.as_mut()).map_or_else(|e| e, |o| format!("{} ({})", o.message, o.ok));
            println!("{request:62} {}{}", log.borrow().join("  "), if said.starts_with("Paused: that is all") { String::new() } else { format!("  | {said}") });
        });
    });
}

/// What code does by itself for each line of the file in `SAYS`, on a page and in an app that have the usual
/// controls and menus. Nothing real is touched.
#[test]
#[ignore = "needs a list"]
fn what_code_does_by_itself() {
    let Ok(file) = std::env::var("SAYS") else { return };
    struct Window(&'static str);
    impl Desktop for Window {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { format!("{} — Page", self.0) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> {
            let names = [("button", "Save"), ("button", "Compose"), ("link", "Sign in"), ("button", "Pause (k)"), ("button", "Next (SHIFT+n)"), ("button", "Mute keyboard shortcut m"), ("button", "Full screen (f)"), ("textfield", "Note")];
            Ok(names.iter().enumerate().map(|(i, (role, name))| { let mut n = Node::new(*name, *role, *name, ""); (n.click, n.edit, n.focused) = (*role != "textfield", *role == "textfield", *role == "textfield"); n.rect = Some([20., 40. * i as f64 + 60., 200., 24.]); n }).collect())
        }
        fn commands(&mut self, _: bool) -> Option<Vec<Command>> {
            let names = ["App > Hide {app}", "File > New Window", "File > New Private Window", "File > Close Window", "File > Print…", "View > Zoom In", "View > Zoom Out", "View > Actual Size", "View > Enter Full Screen", "View > Exit Full Screen", "Window > Minimize", "Window > Zoom"];
            Some(names.iter().map(|n| Command { path: n.replace("{app}", self.0).split(" > ").map(str::to_string).collect(), keys: String::new(), enabled: true, on: false, opens: false, own: false }).collect())
        }
        fn command_line(&mut self, _: &crate::engine::shell::Job, _: &dyn Fn() -> bool) -> Result<crate::platform::command::Ran> { Ok(crate::platform::command::Ran { out: b"output volume:50, input volume:50, alert volume:100, output muted:false\n".to_vec(), code: Some(0), ..Default::default() }) }
        fn home(&self) -> Option<std::path::PathBuf> { Some("/nowhere".into()) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn running(&self, name: &str) -> Option<String> { [self.0, "Notes", "Slack", "Spotify"].into_iter().find(|n| n.eq_ignore_ascii_case(name)).map(str::to_string) }
    }
    for line in std::fs::read_to_string(file).unwrap().lines().filter(|l| !l.trim().is_empty()) {
        let did = ["Firefox", "TextEdit"].map(|app| {
            let mut s = Session::new(Box::new(Window(app)), false);
            s.user_request = line.into();
            s.observe(None, &Allow).unwrap();
            crate::agent::sure(&mut s, &Allow, line).map_or(">> agent".to_string(), |l| l.iter().map(|l| format!("{l:?}")).collect::<Vec<_>>().join(" + "))
        });
        println!("{line:38} | {} | {}", did[0].replace("Act ", ""), if did[0] == did[1] { "the same".into() } else { did[1].replace("Act ", "") });
    }
}

/// What code opens by itself for each line of the file in `SAYS`, with the apps of this computer. It opens nothing.
#[test]
#[ignore = "needs a list"]
fn what_code_opens_by_itself() {
    let Ok(file) = std::env::var("SAYS") else { return };
    use crate::{agent::{early, opening::Names}, platform::{has_app, the_browser}};
    struct Here(std::cell::Cell<(u32, Duration)>);
    impl Names for Here { fn app(&self, name: &str) -> bool { let began = Instant::now(); let has = the_browser(name) || has_app(name); let (n, all) = self.0.get(); self.0.set((n + 1, all + began.elapsed())); has } }
    let here = Here(Default::default());
    let asked = &here.0;
    for line in std::fs::read_to_string(file).unwrap().lines().filter(|l| !l.trim().is_empty()) {
        let (before, began) = (asked.get().0, Instant::now());
        let said = early::tidy(line, &here);
        let mut split = early::split(said, true, &here);
        if split.done.is_empty() { if let Some(step) = early::alone(said, &here) { split = early::Split { done: vec![step], rest: String::new() }; } }
        println!("{line:46} {}{}  ({} asked, {:.1} ms)", split.done.iter().map(|c| c.describe()).collect::<Vec<_>>().join(" + "), if split.rest.is_empty() { String::new() } else { format!("  >> agent: {}", split.rest) }, asked.get().0 - before, began.elapsed().as_secs_f64() * 1000.);
    }
    let (n, all) = asked.get();
    println!("asked {n} times whether there is an app, {:.1} ms each", all.as_secs_f64() * 1000. / n.max(1) as f64);
}

/// A small job, planned and done piece by piece: `cargo test a_job_by_a_model -- --ignored --nocapture`.
#[test]
#[ignore = "talks to a real model"]
fn a_job_by_a_model() {
    use crate::agent::job;
    let dir = home(90);
    let kept = tempfile::tempdir().unwrap();
    let path = kept.path().join("job.json");
    let words = "tidy up my computer: put the screenshots on my desktop into a folder called Shots, zip the invoices folder on my desktop, and write a file called report.txt on my desktop that says how many words my essay has and which file in my downloads is the largest. That is all, then end the job";
    job::given(&path, words);
    let to = std::env::var("BENCH").unwrap_or("openai".into());
    let name = std::env::var("BENCH_MODEL").unwrap_or_default();
    let begun = Instant::now();
    let mut over = false;
    for n in 0..14 {
        let (log, gate) = (Rc::new(RefCell::new(vec![])), Yes(Default::default()));
        let mut s = Session::new(Box::new(Mac(dir.clone(), log.clone())), false);
        let t = Instant::now();
        let r = job::piece(&mut s, &gate, &path, chrono::Local::now(), || crate::providers::brief(&to, &name, job::SYSTEM, &Allow), || crate::providers::connect(&to, &name, crate::agent::SYSTEM, &Allow));
        println!("{n} {:.1} s {r:?}\n   ran {:?}\n   asked {:?}", t.elapsed().as_secs_f64(), log.borrow(), gate.0.borrow());
        match r { Ok((_, None)) => { over = true; break } Ok(_) => {} Err(e) => panic!("{e}") }
    }
    println!("{:.1} s\n{}", begun.elapsed().as_secs_f64(), job::told_of(&path));
    let report = std::fs::read_to_string(dir.join("Desktop/report.txt")).unwrap_or_default();
    println!("report: {report}");
    let right = [count(&dir.join("Desktop/Shots"), "Screenshot") == 3, count(&dir.join("Desktop"), ".zip") == 1, report.replace(',', "").contains("1234") && report.contains("setup.dmg")];
    let _ = std::fs::remove_dir_all(&dir);
    assert!(over && right == [true; 3], "over {over}, {right:?}");
}
