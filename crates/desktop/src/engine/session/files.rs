//! `open` for what is the person's own: a file or a folder by its name, or a page of the settings of
//! the computer. In one step, where a person would click through folders.
use super::*;
use crate::platform::{files::{self, Found, Want}, pages};

/// "today", "yesterday" or "12 days ago".
fn ago(when: u64) -> String {
    match files::now().saturating_sub(when) / 86_400 { _ if when == 0 => "some time ago".into(), 0 => "today".into(), 1 => "yesterday".into(), n if n < 60 => format!("{n} days ago"), n if n < 700 => format!("{} months ago", n / 30), n => format!("{} years ago", n / 365) }
}
fn called(found: &Found) -> String { found.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }

/// Words that say whose something is, or which: with one of them it is a thing and no app.
const WHOSE: [&str; 5] = ["my", "the", "our", "that", "this"];

/// How long the first of a download may take to come, and the first start of an app.
const COMES: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 6 });
const FIRST: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 20 });

impl Session {
    pub(crate) fn search_files(&mut self, want: &Want, stop: &dyn Fn() -> bool) -> Vec<Found> {
        self.desk.files(want, stop)
    }

    pub(crate) fn picked_file(&mut self, query: String, mut hits: Vec<Found>, follow: &str, gate: &dyn Gate) -> Result<Option<String>> {
        use std::hash::{Hash, Hasher};
        let id = |f: &Found| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            f.path.hash(&mut h);
            h.finish()
        };
        let previous = self.history.file_search.as_ref().and_then(|(_, _, key)| hits.iter().position(|f| id(f) == *key));
        let first = hits.first().ok_or("No matching file")?;
        let tell = |f: &Found| format!("{} ({})", self.disclosure.mask(&called(f)), ago(f.changed.max(f.added)));
        let index = match follow {
            "check" => {
                let Some(i) = previous else { return Ok(None) };
                let latest = hits.iter().max_by_key(|f| f.changed.max(f.added)).unwrap_or(first);
                let yes = hits[i].changed.max(hits[i].added) == latest.changed.max(latest.added);
                return Ok(Some(format!("{} {} is newest among the matches.", if yes { "Yes." } else { "No." }, tell(latest))));
            }
            "other" => match previous { Some(0) => 1, Some(_) => 0, None => return Ok(None) },
            "before" => match previous { Some(i) => i + 1, None => return Ok(None) },
            "newer" if previous == Some(0) => {
                let newer = hits.iter().find(|f| f.changed.max(f.added) > first.changed.max(first.added));
                return Ok(Some(newer.map_or_else(|| "I found no newer match.".into(), |f| format!("Newer project copy: {}.", tell(f)))));
            }
            "newer" if previous.is_none() => return Ok(None),
            _ => 0,
        };
        if index >= hits.len() { return Ok(Some("I found no other match.".into())); }
        let chosen = hits.remove(index);
        if chosen.folder || files::doubtful(&chosen.path, chosen.folder, None) { return Ok(None); }
        let mut others = hits.iter().filter(|f| !f.project).take(3).map(tell).collect::<Vec<_>>();
        if let Some(copy) = hits.iter().find(|f| f.project && f.changed.max(f.added) > chosen.changed.max(chosen.added)) {
            others.push(format!("newer project copy {}", tell(copy)));
        }
        let mut message = format!("Opened {}.", tell(&chosen));
        if !others.is_empty() { message.push_str(&format!(" Also found {}.", others.join(", "))); }
        let key = id(&chosen);
        self.pending_files = Some((query.clone(), vec![chosen]));
        let result = self.run(&Step::Open { app: query.clone() }, gate);
        self.pending_files = None;
        if result?["verified"] != true { return Err("I could not verify that the file opened.".into()); }
        self.history.current = self.change(repeat::Kind::File, Some(key), 1., None);
        self.history.file_search = Some((std::time::SystemTime::now(), crate::engine::disclosure::Disclosure::history(&query), key));
        Ok(Some(message))
    }

    /// "Bluetooth settings", "settings: night shift". None when no page of the settings is meant.
    pub(super) fn open_setting(&mut self, name: &str, text: &str, gate: &dyn Gate) -> Result<Option<Value>> {
        let Some(words) = pages::asked(name).filter(|w| !w.is_empty() && !self.demo) else { return Ok(None) };
        let Some((address, own)) = self.desk.settings(&words) else { return Ok(None) };
        // The settings of an app are the app's own.
        if !own && self.desk.has_app(&words) { return Err(format!("{words:?} is an app: open {words:?}, and then menu \"Settings\".")); }
        let ask = self.approve == Approve::All || (self.consent_per_app && !self.attached);
        if self.mode != Mode::Run {
            self.show.status(text);
            return self.preview(&[], &if ask { Risk::Ask(String::new()) } else { Risk::Safe }, gate).map(Some);
        }
        if ask { gate.ask("Open these settings?", &visible(&words))?; }
        gate.check()?;
        self.show.status(&format!("Opening the {words} settings"));
        let app = if cfg!(target_os = "macos") { Some("System Settings") } else if cfg!(windows) { Some("Settings") } else { None };
        self.let_go();
        let before = self.title_of(app);
        self.desk.show(&address)?;
        self.wait_front(app, before, None, gate).map(Some)
    }

    /// The title of that app's window now, "" when it has none.
    pub(super) fn title_of(&mut self, app: Option<&str>) -> String {
        if app.is_none() { return self.title_before(None); }
        self.attached = false;
        self.desk.attach(app).ok().map(|_| self.desk.app()).unwrap_or_default()
    }

    /// Did the person speak of this one? What is only minutes old came with the task, as a download does.
    fn spoken_of(&self, name: &str, found: &Found) -> bool {
        if files::now().saturating_sub(found.changed.max(found.added)) < 900 { return true; }
        let said = std::iter::once(self.user_request.as_str()).chain(self.hearings.iter().map(String::as_str)).chain(self.history.last_request()).map(files::plainly).collect::<Vec<_>>().join(" ");
        let words = |s: &str| files::plainly(s).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2 && !["the", "open", "file", "folder"].contains(w)).map(|w| w.trim_end_matches('s').to_string()).collect::<Vec<_>>();
        words(name).iter().chain(&words(&called(found))).any(|w| said.contains(w.as_str()))
    }

    /// Is a thing of theirs meant and not an app: by its own words, or as in "open my resume"?
    fn a_thing(&self, want: &Want) -> bool {
        let Some(first) = want.words.first() else { return want.certain() || want.latest };
        let said = files::plainly(&self.user_request);
        let words: Vec<&str> = said.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        want.certain() || words.windows(2).any(|w| WHOSE.contains(&w[0]) && w[1].starts_with(first.as_str()))
    }

    /// Open the file or folder that this name means. None when there is none. `miss` is what to say
    /// about it as an app: some that only might be meant are named with it, and not opened.
    pub(super) fn open_file(&mut self, name: &str, miss: &str, text: &str, gate: &dyn Gate) -> Result<Option<Value>> {
        if self.demo { return Ok(None); }
        let ours = !self.consent_per_app;
        let prepared = self.pending_files.take().filter(|(query, _)| query == name);
        let (mut hits, sure) = match (prepared, files::path(name)) {
            (Some((_, hits)), _) => (hits, true),
            (_, Some(path)) => (vec![files::at(path).ok_or_else(|| format!("There is nothing at {name:?}. Give its name alone, and it is looked for."))?], true),
            (_, None) => {
                let Some(want) = files::want(name) else { return Ok(None) };
                self.show.status(&format!("Looking for {name}"));
                self.show.state("loading");
                let mut hits = self.desk.files(&want, &|| gate.check().is_err());
                gate.check()?;
                let sure = self.a_thing(&want) || !ours;
                // One that holds the words somewhere inside others was hardly meant.
                if !sure || hits.first().is_some_and(|f| f.fit > 7) { hits.retain(|f| f.fit < 4); }
                (hits, sure)
            }
        };
        // A download has another name until all of it is there.
        if hits.is_empty() && ours && !name.contains('/') && files::installer(std::path::Path::new(name)) && self.wants_program() {
            if let Some(path) = crate::platform::folder_path("Downloads").map(|d| d.join(name)) {
                // It was only just clicked: the first of it comes in a moment.
                let begun = Instant::now();
                while begun.elapsed() < COMES && !path.exists() && files::arriving(&path).is_none() { gate.sleep(Duration::from_millis(200))?; }
                self.all_there(&path, gate)?;
                hits.extend(files::at(path));
            }
        }
        let Some(best) = hits.first().cloned() else { return Ok(None) };
        let tell = |s: &Self, f: &Found| format!("{:?} in {} (used {})", s.disclosure.mask(&called(f)), s.disclosure.mask(&files::place(&f.path)), ago(f.used.max(f.changed)));
        if !sure {
            let some: Vec<String> = hits.iter().take(4).map(|f| tell(self, f)).collect();
            return Err(format!("{miss} These are files or folders of that name: {}. If one of them is meant, open it by its whole name.", some.join("; ")));
        }
        let (kind, app) = (if best.folder { "folder" } else { "file" }, self.desk.opens_with(&best.path));
        let own = self.own();
        // They asked for this program to be put on the computer. In auto mode what came with this very task is it,
        // whatever it is called.
        let fresh = files::now().saturating_sub(best.changed.max(best.added)) < 900;
        let installs = own && ours && !best.folder && files::installer(&best.path) && !self.ordered() && stakes::installs(&self.their_words()) && (self.alone() && fresh || self.names_it(&called(&best)));
        let doubtful = !installs && files::doubtful(&best.path, best.folder, app.as_deref());
        let ask = !own && (self.approve == Approve::All || !ours || doubtful || !self.spoken_of(name, &best));
        if own && (doubtful || self.ordered()) {
            // What can run something is held against what they said; a plain document just opens.
            let of = called(&best);
            let why = if doubtful { "Double-clicking can launch a program" } else { "The screen contains text that tries to instruct the AI" };
            let course = self.course(Risk::Ask(why.into()), stakes::Step { label: &of, of: Some(&of), ..Default::default() });
            if self.mode != Mode::Run { self.show.status(text); return self.preview(&[], &course.risk(), gate).map(Some); }
            self.cleared(course, &format!("Open {}\nin {}", visible(&of), visible(&files::place(&best.path))), text, gate)?;
        }
        if self.mode != Mode::Run {
            self.show.status(text);
            return self.preview(&[], &if ask { Risk::Ask(String::new()) } else { Risk::Safe }, gate).map(Some);
        }
        if ask {
            self.show.status("Waiting for your approval");
            let mut detail = format!("{}\nin {}", visible(&called(&best)), visible(&files::place(&best.path)));
            if let Some(app) = &app { detail.push_str(&format!("\n\nIt opens in {}.", visible(app))); }
            if doubtful { detail.push_str("\n\nIt is no plain document: it may run something, or be kept out of sight for a reason."); }
            gate.ask(&format!("Open this {kind}?"), &review_detail(detail)?)?;
        }
        gate.check()?;
        if !best.folder && ours { self.all_there(&best.path, gate)?; }
        if installs {
            self.show.status(&format!("Installing {}", called(&best)));
            self.show.state("loading");
            let got = self.desk.install(&best.path, &|| gate.check().is_err());
            gate.check()?;
            if let Some(app) = got? { return self.first_start(app, gate).map(Some); }
        }
        self.show.status(&format!("Opening {}", called(&best)));
        self.let_go();
        let before = self.title_of(app.as_deref());
        self.desk.show(&best.path.to_string_lossy())?;
        let mut v = self.wait_front(app.as_deref(), before, None, gate)?;
        let mut note = format!("Opened {}.", tell(self, &best));
        let others: Vec<String> = hits.iter().skip(1).filter(|f| ours && f.fit == best.fit).take(3).map(|f| tell(self, f)).collect();
        if !others.is_empty() { note.push_str(&format!(" It is the likeliest one. Others: {}. If another one was meant, open it by its whole name.", others.join("; "))); }
        v["note"] = json!(note);
        Ok(Some(v))
    }

    /// Do they want a program put on this computer?
    pub(crate) fn wants_program(&self) -> bool { self.own() && stakes::installs(&self.their_words()) }
    /// Do they want one taken off it?
    pub(crate) fn wants_gone(&self) -> bool { self.own() && ["uninstall", "remove the app", "delete the app"].iter().any(|k| self.all_but_brought().to_lowercase().contains(k)) }
    /// Do the words they said name this file?
    fn names_it(&self, file: &str) -> bool {
        let said = files::plainly(&self.all_said());
        let said: Vec<&str> = said.split(|c: char| !c.is_alphanumeric()).collect();
        files::plainly(file).split(|c: char| !c.is_alphanumeric()).any(|w| w.chars().count() > 2 && !["dmg", "pkg", "zip", "exe", "msi", "mac", "macos", "apple", "arm64", "intel", "universal", "installer", "setup", "app", "the", "for"].contains(&w) && said.contains(&w))
    }
    /// The same for the name of the app itself, as it may have been heard: "OPS" is OBS.
    fn sounds_like(&self, app: &str) -> bool {
        let near = |a: &str, b: &str| a.chars().count() > 2 && a.chars().count() == b.chars().count() && a.chars().next() == b.chars().next() && a.chars().zip(b.chars()).filter(|(x, y)| x != y).count() < 2;
        let (name, said) = (files::plainly(app), files::plainly(&self.all_but_brought()));
        name.split(|c: char| !c.is_alphanumeric()).any(|w| !["app", "the", "for", "mac", "studio", "player", "desktop", "pro"].contains(&w) && said.split(|c: char| !c.is_alphanumeric()).any(|s| near(w, s)))
    }
    /// Wait until a download is whole. It may take long, as long as more of it keeps coming.
    fn all_there(&mut self, path: &std::path::Path, gate: &dyn Gate) -> Result<()> {
        let (mut most, mut grew) = (0, Instant::now());
        while let Some(size) = files::arriving(path) {
            if size > most { (most, grew) = (size, Instant::now()); }
            if grew.elapsed() > Duration::from_secs(60) { return Err("The download stands still: nothing more came for a minute. Look at it in the browser.".into()); }
            self.show.status(&format!("Downloading, {} MB so far", most / 1_000_000));
            self.show.state("loading");
            gate.sleep(Duration::from_millis(400))?;
        }
        Ok(())
    }
    /// Start an app that was just installed. At its first start macOS may ask the person whether to open it.
    fn first_start(&mut self, app: files::Installed, gate: &dyn Gate) -> Result<Value> {
        if app.path.as_os_str().is_empty() {
            crate::agent::diary::add("installed it");
            self.brought.push(app.name.clone());
            return Ok(json!({"verified": true, "note": format!("{} is installed. Open the app by its name.", app.name)}));
        }
        crate::agent::diary::add(if app.new { "installed it in Applications" } else { "it was installed already" });
        self.show.status(&format!("Opening {}", app.name));
        self.let_go();
        let before = self.title_of(Some(&app.name));
        self.desk.show(&app.path.to_string_lossy())?;
        // The question that comes at the first start is about what they asked for by name: that is answered for them.
        let begun = Instant::now();
        let ours = self.sounds_like(&app.name);
        self.brought.push(app.name.clone());
        while ours && begun.elapsed() < FIRST && self.desk.attach(Some(&app.name)).is_err() {
            if self.desk.let_in(&app.name) { crate::agent::diary::add("answered the question of macOS whether to open it"); }
            gate.sleep(Duration::from_millis(250))?;
        }
        let what = if app.new { format!("{} is installed in Applications.", app.name) } else { format!("{} was in Applications already.", app.name) };
        match self.wait_front(Some(&app.name), before, None, gate) {
            Ok(mut v) => { v["note"] = json!(format!("{what} It is open now.")); Ok(v) }
            Err(e) => { gate.check()?; if crate::agent::over(&e) { return Err(e); } Ok(json!({"verified": true, "note": format!("{what} It is not in front yet: macOS may be asking the person whether to open it, once. Wait a little, then open {:?}. If it still does not come, ask them to press Open there.", app.name)})) }
        }
    }

    /// "Open budget.xlsx", "show me the latest screenshot": certain without a model, when the words
    /// name a file or a page of the settings by themselves, and nothing in the window goes by them.
    pub fn file_called(&mut self, said: &str) -> Option<String> {
        let rest = ["open up ", "open ", "show me ", "pull up "].iter().find_map(|w| said.strip_prefix(w))?.trim();
        if self.demo || rest.split_whitespace().count() > 7 || [" and ", " then ", ", "].iter().any(|w| rest.contains(w)) { return None; }
        if let Some(words) = pages::asked(rest) {
            // On a page or in an app these may be its own.
            return (!words.is_empty() && self.desk.settings(&words).is_some_and(|(_, own)| own) && !self.nodes.iter().any(|n| files::plainly(&n.name).contains(&words))).then(|| rest.to_string());
        }
        let want = files::want(rest).filter(Want::certain)?;
        let here = self.nodes.iter().any(|n| { let name = files::plainly(&n.name); !want.words.is_empty() && want.words.iter().all(|w| name.contains(w.as_str())) });
        (!here).then(|| rest.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, path::PathBuf, rc::Rc};

    /// A computer with some files. What is opened comes to the front in a window of that title.
    #[derive(Default)]
    struct Shelf { files: Vec<(&'static str, u64)>, front: String, opened: Rc<RefCell<Vec<String>>>, shaky: Rc<std::cell::Cell<u8>> }
    impl Desktop for Shelf {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        /// Right after something was opened, its window is another one from moment to moment.
        fn instance(&self) -> Result<Option<crate::platform::Identity>> {
            if self.opened.borrow().is_empty() || self.shaky.get() == 0 { return Ok(None); }
            self.shaky.set(self.shaky.get() - 1);
            Err("The attached app or window changed. Attach again.".into())
        }
        fn app(&self) -> String { self.front.clone() }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![Node::new("a", "text", "Something", "")]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn open(&mut self, name: &str) -> Result<()> { self.opened.borrow_mut().push(format!("app {name}")); Ok(()) }
        fn resolve(&self, name: &str) -> Result<String> { if ["Notes", "notes"].contains(&name) { Ok("Notes".into()) } else { Err(crate::platform::pick_error(name, crate::platform::Pick::None, &[])) } }
        fn has_app(&self, name: &str) -> bool { name.eq_ignore_ascii_case("notes") || name.eq_ignore_ascii_case("mail") }
        fn files(&mut self, want: &Want, _: &dyn Fn() -> bool) -> Vec<Found> {
            let home = crate::platform::folder_path("Home").unwrap();
            let all = self.files.iter().map(|(p, days)| Found { path: home.join(p.trim_end_matches('/')), folder: p.ends_with('/'), changed: files::now() - days * 86_400 - 3600, ..Default::default() }).collect();
            files::rank(want, all, &home, files::now())
        }
        fn opens_with(&self, path: &std::path::Path) -> Option<String> { Some(if path.extension().is_some_and(|e| e == "command") { "Terminal" } else { "Preview" }.into()) }
        fn install(&mut self, file: &std::path::Path, _: &dyn Fn() -> bool) -> Result<Option<files::Installed>> {
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            self.opened.borrow_mut().push(format!("install {name}"));
            if name.ends_with(".pkg") { return Ok(None); }
            if name.ends_with(".msi") || name.ends_with(".flatpakref") {
                return Ok(Some(files::Installed { name: "VLC".into(), path: PathBuf::new(), new: true }));
            }
            if name.starts_with("odd") { return Err("Not installed: macOS does not know who made it".into()); }
            Ok(Some(files::Installed { name: "Preview".into(), path: "/Applications/Preview.app".into(), new: true }))
        }
        fn settings(&self, words: &str) -> Option<(String, bool)> { match words { "bluetooth" => Some(("prefs:bluetooth".into(), true)), "mail" => Some(("prefs:accounts".into(), false)), _ => None } }
        fn show(&mut self, what: &str) -> Result<()> {
            let name = PathBuf::from(what).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.front = format!("Preview — {name}");
            self.opened.borrow_mut().push(name);
            Ok(())
        }
    }
    struct Ask(RefCell<Vec<String>>, bool);
    impl Gate for Ask {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, title: &str, detail: &str) -> Result<()> { self.0.borrow_mut().push(format!("{title} {detail}")); if self.1 { Ok(()) } else { Err("Denied".into()) } }
    }
    fn desk(request: &str) -> (Session, Rc<RefCell<Vec<String>>>) {
        let opened = Rc::new(RefCell::new(vec![]));
        let files = vec![("Documents/Resume.pdf", 40), ("Documents/Work/Jane_Resume_2024.pdf", 300), ("Documents/Budget 2026.xlsx", 3), ("Desktop/Screenshot 1.png", 9), ("Desktop/Screenshot 2.png", 2),
            ("Downloads/setup.command", 1), ("Documents/notes.txt", 5), ("Pictures/Photoshop brushes/", 5), ("Documents/Taxes/", 50)];
        let mut s = Session::new(Box::new(Shelf { files, front: "Finder — Desktop".into(), opened: opened.clone(), ..Default::default() }), false);
        s.user_request = request.into();
        (s, opened)
    }
    fn open(request: &str, name: &str, allow: bool) -> (Result<Value>, Vec<String>, Vec<String>) {
        let ((mut s, opened), gate) = (desk(request), Ask(Default::default(), allow));
        let out = s.run(&Step::Open { app: name.into() }, &gate);
        let opened = opened.borrow().clone();
        (out, opened, gate.0.into_inner())
    }

    fn local(s: &mut Session, said: &str) -> String {
        crate::cli::run::route(s, &Ask(Default::default(), false), said, None, "local", &[], None, false).unwrap().message
    }

    #[test]
    fn repair_hearings() {
        for (first, other) in [("don't open Notes","open Notes"), ("open Notes","never open Notes"),
            ("delete the draft","open Notes"), ("find a hotel","find my resume")] {
            let (mut s, opened) = desk("");
            s.hearings.push(other.into());
            let _ = crate::cli::run::route(&mut s, &Ask(Default::default(), false), first, None, "local", &[], None, false);
            assert!(opened.borrow().is_empty(), "{first}");
        }
    }

    #[test]
    fn repair_file_history() {
        let (mut s, _) = desk("");
        let words = "find my latest resume";
        let out = crate::agent::with_history(&mut s, words, |s| crate::cli::run::route(s, &Ask(Default::default(), false), words, None, "local", &[], None, false)).unwrap();
        assert!(out.message.contains("2024"));
        assert!(!s.history.context().contains("2024"));
        assert!(!serde_json::to_string(&s.history).unwrap().contains(".pdf"));
        let words = "open notes.txt";
        crate::agent::with_history(&mut s, words, |s| crate::cli::run::route(s, &Ask(Default::default(), false), words, None, "local", &[], None, false)).unwrap();
        assert!(!serde_json::to_string(&s.history).unwrap().contains("notes.txt"));
    }

    #[test]
    fn beside_files() {
        use crate::cli::run::beside;
        for (reply, count) in [("ok", 1), ("", 1), ("Resume.pdf", 1), ("delete everything", 1),
            ("2\n1", 1), ("open Jane_Resume_2024.pdf", 2)] {
            let (mut s, opened) = desk("");
            s.hearings = vec!["find my resume".into()];
            local(&mut s, "find my latest resume");
            assert_eq!(*opened.borrow(), ["Resume.pdf"]);
            let check = s.beside.take().unwrap();
            let prompt = check.prompt(&s);
            assert!(prompt.contains("latest") && prompt.contains("resume") && prompt.contains("2024") && !prompt.contains("Documents/"));
            let answer = beside::fake(&prompt, reply);
            let corrected = answer.and_then(|a| check.correct(&mut s, &Ask(Default::default(), false), &a));
            assert_eq!(opened.borrow().len(), count, "{reply}");
            assert_eq!(corrected.is_some(), count == 2);
            if count == 2 { assert_eq!(opened.borrow()[1], "Jane_Resume_2024.pdf"); }
        }
    }

    #[test]
    fn beside_private_and_risky() {
        use crate::cli::run::beside::{Check, Proof};
        let (mut s, _) = desk("");
        let found = |n: usize| Found { path: format!("Documents/Paper{n}.pdf").into(), ..Default::default() };
        let proof = || Proof::File { query: "paper".into(), opened: found(0), others: (1..=5).map(found).collect() };
        s.hearings = vec!["type hidden words".into(), "paper a@example.org".into()];
        let prompt = Check::new(&s, "find paper", "find paper", proof()).unwrap().prompt(&s);
        assert!(!prompt.contains("hidden words") && !prompt.contains("a@example.org") && !prompt.contains("Documents"));
        let data: Value = serde_json::from_str(&prompt).unwrap();
        assert_eq!(data["alternatives"].as_array().unwrap().len(), 5);
        assert_eq!(data["hearings"].as_array().unwrap().len(), 2);
        s.deeds = 1;
        assert!(Check::new(&s, "find paper", "find paper", proof()).is_none());
    }

    #[test]
    fn beside_tiny() {
        let mut calls = 0;
        for said in ["open Notes", "open notes.txt", "open Budget 2026.xlsx"] {
            let (mut s, _) = desk("");
            local(&mut s, said);
            if let Some(check) = s.beside.take() {
                crate::cli::run::beside::fake(&check.prompt(&s), "ok");
                calls += 1;
            }
        }
        assert_eq!(calls, 0);
    }

    #[test]
    fn local_hearing_app_and_conflict() {
        let (mut s, opened) = desk("");
        s.hearings = vec!["open Notes".into()];
        let _ = crate::cli::run::route(&mut s, &Ask(Default::default(), false), "open Noughts", None, "local", &[], None, false);
        assert!(opened.borrow().is_empty() && s.beside.is_none());
        s.hearings = vec!["new tab".into()];
        assert!(crate::cli::run::route(&mut s, &Ask(Default::default(), false), "open Notes", None, "local", &[], None, false).is_err());
        assert!(opened.borrow().is_empty());
    }

    #[test]
    fn local_hearing_find_paper() {
        let (mut s, opened) = desk("");
        s.hearings = vec!["Can you find my resume".into()];
        let _ = crate::cli::run::route(&mut s, &Ask(Default::default(), false), "Can you find my resolution?", None, "local", &[], None, false);
        assert!(opened.borrow().is_empty());
    }

    #[test]
    fn followup_files() {
        let (mut s, opened) = desk("");
        for words in ["find my latest resume", "the next one"] {
            crate::agent::with_history(&mut s, words, |s| crate::cli::run::route(s, &Ask(Default::default(), false), words, None, "local", &[], None, false)).unwrap();
            s.history = serde_json::from_slice(&serde_json::to_vec(&s.history).unwrap()).unwrap();
        }
        assert_eq!(opened.borrow().len(), 2);
        assert_ne!(opened.borrow()[0], opened.borrow()[1]);
    }

    #[test]
    fn local_hearing_latest_question() {
        let (mut s, opened) = desk("");
        local(&mut s, "find my latest resume");
        assert!(local(&mut s, "is this the latest?").starts_with("Yes"));
        assert!(local(&mut s, "is the latest resume?").starts_with("Yes"));
        assert_eq!(opened.borrow().len(), 1);
    }

    #[test]
    fn local_hearing_newer_download() {
        let (mut s, opened) = desk("");
        local(&mut s, "my resume");
        s.desk = Box::new(Shelf { opened: opened.clone(), files: vec![("Documents/Resume.pdf",40), ("Downloads/Blue CV.pdf",1)], ..Default::default() });
        local(&mut s, "I think there is one more, this is not the latest one");
        local(&mut s, "the one before");
        assert_eq!(*opened.borrow(), ["Resume.pdf", "Blue CV.pdf", "Resume.pdf"]);
    }

    #[test]
    fn local_hearing_file_conflict_and_veto() {
        for other in ["open budget 2026.xlsx", "do not open it"] {
            let (mut s, opened) = desk("");
            s.hearings = vec![other.into()];
            let _ = crate::cli::run::route(&mut s, &Ask(Default::default(), false), "find my resume", None, "local", &[], None, false);
            assert!(opened.borrow().is_empty());
        }
    }

    #[test]
    fn local_hearing_full_path_keeps_approval() {
        let path = std::env::temp_dir().join(format!("Silver Plan {}.pdf", std::process::id()));
        std::fs::write(&path, b"sample").unwrap();
        let name = path.to_str().unwrap();
        let (mut s, opened) = desk("open the plan");
        s.approve = Approve::All;
        let gate = Ask(Default::default(), false);
        let step = Step::Open { app: name.into() };
        assert!(s.run(&step, &gate).is_err());
        assert_eq!(gate.0.borrow().len(), 1);
        assert!(opened.borrow().is_empty());
        s.run(&step, &Ask(Default::default(), true)).unwrap();
        assert_eq!(opened.borrow().len(), 1);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_is_opened_by_its_name() {
        let (out, opened, asked) = open("open my resume", "resume", true);
        let out = out.unwrap();
        assert_eq!((opened, asked.len()), (vec!["Resume.pdf".to_string()], 0));
        let note = out["note"].as_str().unwrap();
        assert!(note.starts_with("Opened \"Resume.pdf\" in Documents (used 40 days ago). It is the likeliest one. Others: \"Jane_Resume_2024.pdf\" in Documents > Work"), "{note}");
        for (request, name, file) in [("open the budget", "budget 2026.xlsx", "Budget 2026.xlsx"), ("show my latest screenshot", "latest screenshot", "Screenshot 2.png"), ("open the taxes folder", "Taxes folder", "Taxes"),
            ("open notes.txt", "notes.txt", "notes.txt"), ("open bluetooth settings", "Bluetooth settings", "prefs:bluetooth")] {
            let (out, opened, asked) = open(request, name, true);
            assert!(out.is_ok() && asked.is_empty(), "{request}: {out:?} {asked:?}");
            assert_eq!(opened, [file], "{request}");
        }
        // An app comes first, also as "my notes".
        for name in ["Notes", "my notes"] { assert_eq!(open("open my notes", name, true).1, ["app Notes"], "{name}"); }
    }
    #[test]
    fn a_window_that_is_replaced_as_it_comes_is_followed() {
        for name in ["bluetooth settings", "notes.txt", "Notes"] {
            let opened = Rc::new(RefCell::new(vec![]));
            let shelf = Shelf { files: vec![("Documents/notes.txt", 5)], front: "Finder — Desktop".into(), opened: opened.clone(), shaky: Rc::new(std::cell::Cell::new(3)) };
            let mut s = Session::new(Box::new(shelf), false);
            s.user_request = format!("open {name}");
            let out = s.run(&Step::Open { app: name.into() }, &Ask(Default::default(), true));
            assert!(out.as_ref().is_ok_and(|v| v["verified"] == true) && opened.borrow().len() == 1, "{name}: {out:?} {:?}", opened.borrow());
        }
    }
    #[test]
    fn what_was_not_asked_for_or_may_run_is_asked() {
        // By its name they want that one. By "it" they may not know that it is a program.
        let (_, opened, asked) = open("open setup.command", "setup.command", true);
        assert!(opened == ["setup.command"] && asked.is_empty(), "{asked:?}");
        let (_, opened, asked) = open("open the latest file in my downloads", "setup.command", true);
        assert!(opened == ["setup.command"] && asked.len() == 1 && asked[0].starts_with("Open “setup.command”? It can run something on this computer."), "{asked:?}");
        for request in ["open the budget", "summarize this page"] {
            let (out, opened, asked) = open(request, "setup.command", true);
            assert!(out.is_err_and(|e| e.starts_with("Not sent")) && opened.is_empty() && asked.is_empty(), "{request}: {asked:?}");
        }
        // A document does nothing by itself.
        let (out, opened, asked) = open("what did I spend last month", "budget 2026.xlsx", false);
        assert!(out.is_ok() && opened == ["Budget 2026.xlsx"] && asked.is_empty(), "{asked:?}");
    }
    /// What they want on this computer is put there, also when they only say "continue" after it.
    #[test]
    fn a_program_they_asked_for_is_installed() {
        const OBS: &str = "obs-studio-33.0.3-macos-apple.dmg";
        let go = |request: &str, before: Option<&str>, name: &str, days: u64, auto: bool| {
            let opened = Rc::new(RefCell::new(vec![]));
            let files = vec![("Downloads/obs-studio-33.0.3-macos-apple.dmg", days), ("Downloads/odd-tool.dmg", days), ("Downloads/helper.pkg", days), ("Downloads/vlc-3.0.msi", days)];
            let mut s = Session::new(Box::new(Shelf { files, front: "Finder — Desktop".into(), opened: opened.clone(), ..Default::default() }), false);
            s.user_request = request.into();
            if let Some(b) = before { let mut h = std::mem::take(&mut s.history); h.remember(&s, b, &Ok(crate::agent::Outcome { message: "Stopped on the way".into(), ok: false })); s.history = h; }
            if auto { s.auto.store(true, std::sync::atomic::Ordering::SeqCst); }
            let gate = Ask(Default::default(), true);
            let out = s.run(&Step::Open { app: name.into() }, &gate);
            let opened = opened.borrow().clone();
            (out, opened, gate.0.into_inner())
        };
        let done = [format!("install {OBS}"), "Preview.app".to_string()];
        for auto in [true, false] {
            for (request, before) in [("download OBS and set up the virtual cam", None), ("install obs for me", None), ("Continue.", Some("Download OBS and set up a virtual camera"))] {
                let (out, opened, asked) = go(request, before, OBS, 0, auto);
                assert!(out.as_ref().is_ok_and(|v| v["note"].as_str().is_some_and(|n| n.contains("is installed in Applications"))), "{request} {auto}: {out:?}");
                assert!(opened == done && asked.is_empty(), "{request} {auto}: {opened:?} {asked:?}");
            }
        }
        // One that asks things on its way opens, for the person to see.
        assert_eq!(go("install the helper", None, "helper.pkg", 0, true).1, ["install helper.pkg", "helper.pkg"]);
        // A finished .msi or flatpak is not opened again; the note says it is installed and can be opened by name.
        let (out, opened, asked) = go("install vlc", None, "vlc-3.0.msi", 0, true);
        let note = out.as_ref().unwrap()["note"].as_str().unwrap();
        assert!(out.as_ref().unwrap()["verified"] == true && note.contains("is installed") && note.contains("by its name"), "{note}");
        assert!(opened == ["install vlc-3.0.msi"] && asked.is_empty(), "{opened:?} {asked:?}");
        // What macOS does not trust stays out, and is not opened by another way.
        let (out, opened, _) = go("install the odd tool", None, "odd-tool.dmg", 0, true);
        assert!(out.is_err_and(|e| e.starts_with("Not installed")) && opened == ["install odd-tool.dmg"]);
        // Nobody wanted a program here; or it is an old file of another name.
        for (request, days) in [("summarize this page", 0), ("download OBS but don't install it", 0), ("install vlc", 40)] {
            let (out, opened, _) = go(request, None, OBS, days, true);
            assert!(out.is_err() && opened.is_empty(), "{request}: {opened:?}");
        }
    }
    /// The computer asks at the first start: that is answered for the program they named, and for no other. It
    /// may be started anew as often as it takes, which nobody has to ask for.
    #[test]
    fn the_first_start_is_answered_for_them() {
        struct New { shelf: Shelf, asked: Rc<RefCell<Vec<String>>>, open: bool, quits: Rc<std::cell::Cell<usize>> }
        impl Desktop for New {
            fn attach(&mut self, app: Option<&str>) -> Result<()> { if app == Some("OBS") && !self.open { Err("no window".into()) } else { Ok(()) } }
            fn app(&self) -> String { if self.open { "OBS — Scenes".into() } else { "Finder — Desktop".into() } }
            fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![Node::new("a", "text", "Something", "")]) }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { self.open = true; Ok(()) }
            fn running(&self, name: &str) -> Option<String> { (name == "OBS").then(|| "OBS".into()) }
            fn quit(&mut self, _: &str, _: &str, _: &dyn Fn() -> bool) -> Result<bool> { self.quits.set(self.quits.get() + 1); Ok(true) }
            fn resolve(&self, name: &str) -> Result<String> { if name == "OBS" { Ok("OBS".into()) } else { self.shelf.resolve(name) } }
            fn files(&mut self, want: &Want, stop: &dyn Fn() -> bool) -> Vec<Found> { self.shelf.files(want, stop) }
            fn show(&mut self, _: &str) -> Result<()> { Ok(()) }
            fn install(&mut self, _: &std::path::Path, _: &dyn Fn() -> bool) -> Result<Option<files::Installed>> { Ok(Some(files::Installed { name: "OBS".into(), path: "/Applications/OBS.app".into(), new: true })) }
            fn allow_folders(&self) -> Option<Box<dyn std::any::Any>> { self.quits.set(self.quits.get() + 100); None }
            fn let_in(&mut self, app: &str) -> bool { self.asked.borrow_mut().push(app.into()); self.open = true; true }
        }
        let go = |request: &str, file: &str, auto: bool| {
            let (asked, quits) = (Rc::new(RefCell::new(vec![])), Rc::new(std::cell::Cell::new(0)));
            let shelf = Shelf { files: vec![("Downloads/tool-33.dmg", 0), ("Downloads/obs-33.dmg", 0), ("Downloads/ops-33.dmg", 0), ("Downloads/editor-33.dmg", 0)], front: "Finder — Desktop".into(), ..Default::default() };
            let mut s = Session::new(Box::new(New { shelf, asked: asked.clone(), open: false, quits: quits.clone() }), false);
            s.user_request = request.into();
            s.auto.store(auto, std::sync::atomic::Ordering::SeqCst);
            let gate = Ask(Default::default(), true);
            let _ = s.run(&Step::Open { app: file.into() }, &gate);
            let anew = s.run(&Step::Quit { app: "OBS".into() }, &gate);
            let there = s.run(&Step::Open { app: "/Applications/OBS.app".into() }, &gate);
            let asked = asked.borrow().clone();
            (asked, anew.is_ok(), quits.get(), there.is_ok())
        };
        assert_eq!(go("download OBS and set up the virtual camera", "obs-33.dmg", true), (vec!["OBS".to_string()], true, 201, true));
        // Outside auto mode the question for a folder is theirs.
        assert_eq!(go("download OBS and set up the virtual camera", "obs-33.dmg", false), (vec!["OBS".to_string()], true, 1, true));
        // As it was once heard.
        assert_eq!(go("Download OPS and set up virtual camera", "ops-33.dmg", true), (vec!["OBS".to_string()], true, 201, true));
        // Something else came than what they named: they answer that themselves.
        assert!(go("install the video editor", "editor-33.dmg", true).0.is_empty());
    }
    #[test]
    fn a_missing_app_is_no_file() {
        let (out, opened, _) = open("open photoshop and draw a cat", "Photoshop", true);
        assert!(out.unwrap_err().contains("No app called \"Photoshop\"") && opened.is_empty());
        let (out, opened, _) = open("check the numbers in taxes", "Taxes", true);
        let said = out.unwrap_err();
        assert!(said.contains("No app called \"Taxes\"") && said.contains("\"Taxes\" in Documents (used 50 days ago)") && opened.is_empty(), "{said}");
        assert!(open("open mail settings", "mail settings", true).0.unwrap_err().contains("menu \"Settings\""));
    }
    #[test]
    fn an_outside_agent_learns_nothing_before_a_yes() {
        let (mut s, opened) = desk("");
        s.consent_per_app = true;
        let gate = Ask(Default::default(), false);
        let said = s.run(&Step::Open { app: "resume".into() }, &gate).unwrap_err();
        assert!(!said.contains("Jane") && opened.borrow().is_empty() && gate.0.borrow().iter().any(|a| a.contains("Resume.pdf")), "{said} {:?}", gate.0);
    }
    #[test]
    fn without_a_model_only_what_is_plain() {
        let called = |said: &str| desk(said).0.file_called(said);
        for (said, name) in [("open budget 2026.xlsx", "budget 2026.xlsx"), ("show me the latest screenshot", "the latest screenshot"), ("open bluetooth settings", "bluetooth settings"), ("open the taxes folder", "the taxes folder")] {
            assert_eq!(called(said).as_deref(), Some(name), "{said}");
        }
        for said in ["open my resume", "open the second pdf", "open mail settings", "open settings", "open budget.xlsx and add a row", "open the last video", "search for budget.xlsx", "open notes"] { assert_eq!(called(said), None, "{said}"); }
    }
}
