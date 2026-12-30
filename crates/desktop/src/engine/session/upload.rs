//! A file for a page: "Attach resume" opens the computer's own window for it, and that is told where the file is.
use super::*;

const SAYS: &[&str] = &["upload", "attach", "choose file", "choose a file", "select file", "select a file", "browse", "add file", "resume", "cv", "drop file"];
/// Words that name a file of that kind.
const SAME: &[&[&str]] = &[&["resume", "cv", "curriculum", "vitae", "biodata"], &["cover", "letter"], &["photo", "picture", "image", "headshot"], &["portfolio"]];

fn words(s: &str) -> Vec<String> { s.to_lowercase().replace('é', "e").split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 1).map(String::from).collect() }
/// Is this a button that asks for a file?
fn takes_file(n: &Node) -> bool {
    let name = n.name.to_lowercase();
    !n.edit && !n.toolbar && !matches!(n.role.as_str(), "text" | "heading" | "checkbox" | "radio") && SAYS.iter().any(|k| if k.len() < 4 { words(&name).iter().any(|w| w == k) } else { name.contains(k) })
}
/// Does a file of this name belong there: the request speaks of it, or the button asks for just that? What goes
/// into a page leaves the computer, so nothing else does.
fn belongs(file: &str, button: &str, request: &str) -> bool {
    let (f, b, r) = (words(file), words(button), words(request));
    SAME.iter().any(|k| f.iter().any(|w| k.contains(&w.as_str())) && (b.iter().any(|w| k.contains(&w.as_str())) || r.iter().any(|w| k.contains(&w.as_str())))) || {
        let stem = file.rsplit_once('.').map_or(file, |s| s.0);
        let own: Vec<String> = words(stem).into_iter().filter(|w| w.len() > 3).collect();
        !own.is_empty() && own.iter().all(|w| r.contains(w))
    }
}

pub(crate) fn picker_wait<T>(desk: &mut (impl Desktop + ?Sized), gate: &dyn Gate, ready: impl Fn(&[Node]) -> Option<T>) -> Result<T> {
    let start = Instant::now();
    loop {
        gate.check()?;
        if gate.waiting() || !desk.in_front() { return Err("File selection interrupted.".into()); }
        // A sheet that comes up or goes away is another window of the same app.
        let nodes = match desk.read() {
            Ok(nodes) => nodes,
            Err(e) if start.elapsed() >= Duration::from_secs(3) => return Err(e),
            Err(_) => { desk.rebind()?; gate.sleep(Duration::from_millis(35))?; continue; }
        };
        if let Some(value) = ready(&nodes) {
            gate.check()?;
            if !gate.waiting() && desk.in_front() { return Ok(value); }
            return Err("File selection interrupted.".into());
        }
        if start.elapsed() >= Duration::from_secs(3) { return Err("Could not verify the file selection.".into()); }
        gate.sleep(Duration::from_millis(35))?;
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn picker_selected(nodes: &[Node], key: &str, file: &str, had: &HashSet<String>) -> bool {
    if nodes.iter().any(|n| n.key == key && n.focused) { return false; }
    let stem = file.rsplit_once('.').map(|(s, _)| s).filter(|s| !s.is_empty());
    let has_text = |n: &Node, f: &dyn Fn(&str) -> bool| f(n.name.trim()) || f(n.value.trim());
    let exact = |s: &str| s == file;
    nodes.iter().any(|btn| {
        if had.contains(&btn.key) || !btn.enabled || btn.role != "button"
            || !matches!(btn.name.trim(), "Open" | "Choose" | "Upload" | "Select") { return false; }
        let dialog: Vec<&Node> = nodes.iter().filter(|n| !had.contains(&n.key) && (!n.toolbar || n.layer.is_some()) && n.layer == btn.layer).collect();
        let item = |n: &&Node| matches!(n.role.as_str(), "row" | "cell" | "listitem" | "item" | "text");
        // In a list the row is chosen, and the name is a text that lies inside it.
        let in_chosen = |n: &Node| n.role == "text" && n.rect.is_some_and(|[x, y, w, h]| dialog.iter().any(|r| r.selected && matches!(r.role.as_str(), "row" | "cell")
            && r.rect.is_some_and(|[a, b, c, d]| (a..=a + c).contains(&(x + w / 2.0)) && (b..=b + d).contains(&(y + h / 2.0)))));
        let chosen = |n: &&Node| item(n) && (n.focused || n.selected || in_chosen(n));
        if dialog.iter().any(|n| chosen(n) && has_text(n, &exact)) { return true; }
        let Some(st) = stem else { return false };
        let prefix = format!("{st}.");
        // Stem-only matches only apply when extensions are hidden and no sibling shares that stem.
        let stem_matches = |s: &str| s == st;
        if dialog.iter().any(|n| has_text(n, &|s| s.starts_with(&prefix))) { return false; }
        let conflicting = dialog.iter().filter(|n| has_text(n, &stem_matches)).count();
        conflicting == 1 && dialog.iter().any(|n| chosen(n) && has_text(n, &stem_matches))
    })
}

pub(super) fn choose<D: Desktop + ?Sized>(desk: &mut D, path: &str, had: &HashSet<String>, gate: &dyn Gate) -> Result<()> {
    let window = desk.instance()?;
    let check = |desk: &D| {
        gate.check()?;
        if gate.waiting() || !desk.in_front() || desk.instance()? != window { return Err("File selection interrupted.".into()); }
        Ok::<(), String>(())
    };
    let button = |n: &Node| !had.contains(&n.key) && n.role == "button" && matches!(n.name.trim(), "Choose" | "Select" | "Upload" | "Open");
    let cancel = |n: &Node| !had.contains(&n.key) && n.role == "button" && n.name.trim() == "Cancel";
    let field = |nodes: &[Node]| {
        let mut fields = nodes.iter().enumerate().filter(|(_, n)| !had.contains(&n.key) && n.edit && n.enabled && !n.toolbar && !risk::secret(n)
            && matches!(n.name.trim_end_matches([':', ' ']).to_lowercase().as_str(), "file name" | "filename" | "location" | "path")
            && nodes.iter().any(|b| button(b) && b.layer == n.layer)
            && nodes.iter().any(|c| cancel(c) && c.layer == n.layer));
        let (i, n) = fields.next()?;
        fields.next().is_none().then(|| (i, n.key.clone()))
    };
    #[cfg(target_os = "linux")]
    if !cfg!(test) {
        gate.check()?;
        if gate.waiting() || !desk.in_front() { return Err("File selection interrupted.".into()); }
        if field(&desk.read()?).is_none() {
            let _turn = crate::engine::acting_lock::focus(false)?;
            check(desk)?;
            desk.perform(None, &Op::Key("ctrl+l".into()))?;
        }
    }
    let (i, key) = picker_wait(desk, gate, field)?;
    {
        let _turn = crate::engine::acting_lock::focus(false)?;
        check(desk)?;
        desk.perform(Some(i), &Op::Fill(path.into()))?;
    }
    let open = picker_wait(desk, gate, |nodes| {
        let (i, now) = field(nodes)?;
        if now != key || nodes[i].value != path { return None; }
        let mut buttons = nodes.iter().enumerate().filter(|(_, n)| button(n) && n.enabled && n.layer == nodes[i].layer);
        let (i, _) = buttons.next()?;
        buttons.next().is_none().then_some(i)
    })?;
    let _turn = crate::engine::acting_lock::focus(false)?;
    check(desk)?;
    desk.perform(Some(open), &Op::Click)
}

impl Session {
    /// The name field of the system's window to save a file, while one is open.
    fn save_field(&self) -> Option<usize> {
        self.nodes.iter().enumerate().filter(|(_, n)| n.edit && n.enabled && !n.toolbar && n.role == "textfield").take(20).map(|(i, _)| i).find(|&i| self.desk.file_field(i, false))
    }
    pub fn saving(&self) -> bool { self.save_field().is_some() }
    /// `fill <the name in a save window> "~/Documents/plan/list.pdf"`: its folder first, then the name.
    /// Such a field takes no path, and the way to the folder by hand is long.
    pub(super) fn save_as(&mut self, id: usize, to: &str, gate: &dyn Gate) -> Option<Result<Value>> {
        if !(to.starts_with("~/") || to.starts_with('/')) || to.contains(char::is_control) || self.save_field()? != self.index(id).ok()? { return None; }
        let path = to.strip_prefix("~/").map_or_else(|| Some(std::path::PathBuf::from(to)), |r| self.desk.home().map(|h| h.join(r)))?;
        let (folder, name) = (path.parent()?.to_str()?.to_owned(), path.file_name()?.to_str()?.to_owned());
        if !std::path::Path::new(&folder).is_dir() { return Some(Err(format!("There is no folder {folder:?} to save in."))); }
        match self.desk.save_folder(&folder, gate) { Ok(true) => {} Ok(false) => return None, Err(e) => return Some(Err(e)) }
        if let Err(e) = self.again_now(gate) { return Some(Err(e)); }
        let Some(i) = self.save_field() else { return Some(Err("The window to save in is not there any more. Look at the window.".into())); };
        let key = self.nodes[i].key.clone();
        let id = self.id_of(&key);
        Some(self.run(&Step::Fill { id, text: name }, gate))
    }
    /// `fill <button> "~/Documents/resume.pdf"`. None when that is no button for a file, or no path.
    pub(super) fn give_file(&mut self, id: usize, to: &str, gate: &dyn Gate) -> Option<Result<Value>> {
        let n = self.nodes[self.index(id).ok()?].clone();
        let import = self.editor.is_some() && !n.toolbar && !n.edit && (n.click || n.role == "button") && words(&n.name).iter().any(|w| w == "import");
        if !(to.starts_with("~/") || std::path::Path::new(to).is_absolute()) || !(takes_file(&n) || import) { return None; }
        Some(self.give(id, &n, to, gate))
    }
    fn give(&mut self, id: usize, n: &Node, to: &str, gate: &dyn Gate) -> Result<Value> {
        let home = self.desk.home().ok_or("There is no home folder")?;
        let path = to.strip_prefix("~/").map_or_else(|| std::path::PathBuf::from(to), |r| home.join(r));
        // Where a link leads counts, not what it is called.
        let path = path.canonicalize().map_err(|_| format!("There is no file {to:?}. Look for it with run: find."))?;
        let below = path.strip_prefix(home.canonicalize().unwrap_or(home.clone())).map_err(|_| "Only a file of the person's own folders is given to a page.".to_string())?;
        if !path.is_file() || below.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) || below.starts_with("Library") { return Err("That is no file to give to a page.".into()); }
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if self.editor.as_ref().is_some_and(|plan| !plan.meant(&path, &name)) { return Err("Not given: use the editor library or a file explicitly intended for import.".into()); }
        let resume = self.resumes.iter().any(|r| r.canonicalize().is_ok_and(|r| r == path)) && !words(&n.name).iter().any(|w| matches!(w.as_str(), "cover" | "photo" | "picture" | "image"));
        if !resume && !belongs(&name, &n.name, &self.user_request) && !belongs(&name, &n.name, &self.all_said()) { return Err(format!("Not given: neither the request nor this button speaks of a file like {name:?}. Take the one that is asked for.")); }
        let before = self.nodes.clone();
        // Extension lane: give the already-validated file directly to the page control without an OS picker.
        if self.desk.upload_file(self.index(id)?, &path)? {
            if let Some(plan) = self.editor.as_mut() { plan.imported(path.clone()); }
            self.again_now(gate)?;
            let stem = name.rsplit_once('.').map_or(name.as_str(), |s| s.0).chars().take(12).collect::<String>().to_lowercase();
            let shows = |s: &Self| s.nodes.iter().any(|x| !x.toolbar && (x.name.to_lowercase().contains(&stem) || x.value.to_lowercase().contains(&stem)));
            let begun = Instant::now();
            while !shows(self) && begun.elapsed() < Duration::from_secs(5) { gate.sleep(Duration::from_millis(200))?; self.again_now(gate)?; }
            let ok = shows(self);
            return Ok(self.outcome(&before, ok, (!ok).then(|| "The file was given; the page does not show its name yet. Look at it before you go on.".into())));
        }
        let had: HashSet<String> = before.iter().map(|x| x.key.clone()).collect();
        self.run(&Step::Click { id, expect: None }, gate)?;
        if let Some(picked) = self.desk.pick_in_system_picker(&path, gate)? {
            if !picked {
                return Ok(self.outcome(&before, false, Some("Could not pick the file in the system file picker. Choose it yourself.".into())));
            }
            if let Some(plan) = self.editor.as_mut() { plan.imported(path.clone()); }
            let _ = self.again_now(gate);
            let stem = name.rsplit_once('.').map_or(name.as_str(), |s| s.0).chars().take(12).collect::<String>().to_lowercase();
            let shows = |s: &Self| s.nodes.iter().any(|x| !x.toolbar && (x.name.to_lowercase().contains(&stem) || x.value.to_lowercase().contains(&stem)));
            let begun = Instant::now();
            while !shows(self) && begun.elapsed() < Duration::from_secs(5) { gate.sleep(Duration::from_millis(200))?; let _ = self.again_now(gate); }
            let ok = shows(self);
            return Ok(self.outcome(&before, ok, (!ok).then(|| "The file was given; the page does not show its name yet. Look at it before you go on.".into())));
        }
        // The computer's own window: it has a button to open and one to cancel, and both are new.
        let up = |s: &Self| { let new = |k: &[&str]| s.nodes.iter().any(|x| !had.contains(&x.key) && x.role == "button" && k.contains(&x.name.trim())); new(&["Cancel"]) && new(&["Open", "Upload", "Choose", "Select"]) };
        let begun = Instant::now();
        while !up(self) && begun.elapsed() < Duration::from_secs(4) { gate.sleep(Duration::from_millis(100))?; self.again_now(gate)?; }
        if !up(self) { return Ok(self.outcome(&before, false, Some("No window to choose a file in was seen. Look at the window.".into()))); }
        let chosen = path.clone();
        let path = path.to_str().filter(|p| !p.contains(char::is_control)).ok_or("Cannot enter this path safely.")?;
        #[cfg(windows)]
        let path = path.strip_prefix(r"\\?\").unwrap_or(path);
        let dismiss = |s: &mut Self| {
            for _ in 0..2 {
                if gate.waiting() || !s.desk.in_front() || s.again_now(gate).is_err() || !(up(s) || s.nodes.iter().enumerate().any(|(i, n)| n.edit && s.desk.file_field(i, true))) { break; }
                if s.deliver(None, &Op::Key("escape".into())).is_err() { break; }
            }
            if s.desk.in_front() { let _ = s.again_now(gate); }
        };
        self.input_target(None)?;
        if let Err(err) = self.desk.path_for_window(path, &had, gate) {
            dismiss(self);
            return Err(err);
        }
        if let Some(plan) = self.editor.as_mut() { plan.imported(chosen); }
        self.again_after_picker(gate)?;
        let begun = Instant::now();
        while up(self) && begun.elapsed() < Duration::from_secs(3) { gate.sleep(Duration::from_millis(150))?; self.again_after_picker(gate)?; }
        if up(self) {
            dismiss(self);
            return Ok(self.outcome(&before, false, Some("The window to choose a file did not take it, check the dialog.".into())));
        }
        // The page shows its name, most of them after a moment.
        let stem = name.rsplit_once('.').map_or(name.as_str(), |s| s.0).chars().take(12).collect::<String>().to_lowercase();
        let shows = |s: &Self| s.nodes.iter().any(|x| !x.toolbar && (x.name.to_lowercase().contains(&stem) || x.value.to_lowercase().contains(&stem)));
        let begun = Instant::now();
        while !shows(self) && begun.elapsed() < Duration::from_secs(5) { gate.sleep(Duration::from_millis(200))?; self.again_after_picker(gate)?; }
        let ok = shows(self);
        Ok(self.outcome(&before, ok, (!ok).then(|| "The file was given; the page does not show its name yet. Look at it before you go on.".into())))
    }

    /// What a form still wants: fields marked as needed that are empty, lists where nothing is chosen, a file.
    pub fn still_empty(&self) -> Vec<String> {
        let page = |n: &&Node| !n.toolbar && n.enabled;
        let marked = |n: &Node| n.name.contains(['*', '✱', '∗']) || n.name.to_lowercase().contains("required");
        let given = self.nodes.iter().any(|n| !n.toolbar && [".pdf", ".doc", ".docx"].iter().any(|e| n.name.to_lowercase().trim_end().ends_with(e) || n.value.to_lowercase().ends_with(e)));
        let id = |n: &Node| self.nodes.iter().position(|x| x.key == n.key).map(|i| self.node_ids[i]);
        self.nodes.iter().filter(page).filter(|n| {
            super::values::unchosen(n) || n.edit && marked(n) && n.value.trim().is_empty() && !Self::proves_human(&n.name)
                || !given && takes_file(n) && words(&n.name).iter().any(|w| w == "resume" || w == "cv")
        }).take(12).filter_map(|n| id(n).map(|i| format!("#{i} {} {:?}", n.role, clip(&self.disclosure.mask(&n.name), 50)))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_is_asked_for_is_given() {
        assert!(belongs("Asha_Resume_2026.pdf", "ATTACH RESUME/CV", "fill the job form"));
        assert!(belongs("my cv.pdf", "Browse", "upload my resume there"));
        assert!(belongs("budget march.xlsx", "Choose file", "upload the march budget"));
        for (f, b, r) in [("passport.pdf", "ATTACH RESUME/CV", "fill the job form"), ("budget.xlsx", "Choose file", "fill the form"), ("id_rsa", "Browse", "fill the form"), ("a.pdf", "Upload", "fill it")] { assert!(!belongs(f, b, r), "{f}"); }
    }

    #[test]
    fn picker_selected_accepts_selected_row_and_rejects_ambiguous_stem() {
        let had: HashSet<String> = ["old".into()].into_iter().collect();
        let mut open = Node::new("o", "button", "Open", "");
        open.layer = Some("dialog");
        let mut bg = Node::new("bg", "text", "Snow.png", "");
        bg.focused = true; // wrong layer (None)
        let mut unfocused = Node::new("u", "row", "Snow.png", "");
        unfocused.layer = Some("dialog");
        let mut pre = Node::new("old", "row", "Snow.png", "");
        pre.layer = Some("dialog");
        pre.focused = true;
        assert!(!picker_selected(&[open.clone(), bg, unfocused, pre], "k", "Snow.png", &had));

        // macOS NSOpenPanel row with AXSelected (not AXFocused) and unique stem
        let mut row = Node::new("r", "row", "Snow", "");
        row.layer = Some("dialog");
        row.selected = true;
        assert!(picker_selected(&[open.clone(), row.clone()], "k", "Snow.png", &had));

        // Ambiguous stem (another sibling shares the stem) is refused
        let mut other = Node::new("r2", "row", "Snow.jpg", "");
        other.layer = Some("dialog");
        assert!(!picker_selected(&[open.clone(), row.clone(), other], "k", "Snow.png", &had));

        let mut wrong = row.clone();
        wrong.value = "Snow.jpg".into();
        assert!(!picker_selected(&[open.clone(), wrong], "k", "Snow.png", &had));

        // Stem on a non-item dialog node (e.g. button) is refused
        let mut btn = Node::new("b", "button", "Snow", "");
        btn.layer = Some("dialog");
        btn.focused = true;
        assert!(!picker_selected(&[open.clone(), btn], "k", "Snow.png", &had));

        // Exact match with extension works even alongside same-stem sibling
        let mut exact = Node::new("r3", "row", "Snow.png", "");
        exact.layer = Some("dialog");
        exact.selected = true;
        let mut sib = Node::new("r4", "row", "Snow.jpg", "");
        sib.layer = Some("dialog");
        assert!(picker_selected(&[open.clone(), exact, sib], "k", "Snow.png", &had));

        // A browser's file window: outside the page, a chosen row without a name of its own, the name in a text on it.
        let at = |k: &str, role: &str, name: &str, y: f64, w: f64| {
            let mut n = Node::new(k, role, name, "");
            (n.layer, n.toolbar, n.rect) = (Some("dialog"), true, Some([10.0, y, w, 20.0]));
            n
        };
        let mut picked = at("p1", "row", "", 100.0, 400.0);
        picked.selected = true;
        let (mut sure, other_row) = (open.clone(), at("p2", "row", "", 120.0, 400.0));
        sure.toolbar = true;
        let (this, next) = (at("t1", "text", "Snow.png", 100.0, 60.0), at("t2", "text", "Rain.png", 120.0, 60.0));
        let window = [sure, picked, other_row, this, next];
        assert!(picker_selected(&window, "k", "Snow.png", &had));
        assert!(!picker_selected(&window, "k", "Rain.png", &had));

        let mut go_field = Node::new("k", "textfield", "Go", "/home/Snow.png");
        go_field.focused = true;
        assert!(!picker_selected(&[open, row, go_field], "k", "Snow.png", &had));
    }
}
