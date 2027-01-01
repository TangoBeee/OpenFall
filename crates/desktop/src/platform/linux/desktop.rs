use super::*;

use crate::{engine::session::Command as Choice, platform::menu::native as menus};

impl Native {
    pub(super) fn menu_items(&self) -> Option<Vec<(Choice,Id)>> {
        use menus::Part::*;
        let bus = self.bus().ok()?;
        let win = self.win.as_ref()?;
        menus::read(win.clone(), |id| {
            if id.0 != win.0 { return None; }
            let p = proxy(bus,id,ACCESS).ok()?;
            let kind = role(&p);
            let part = match kind.as_str() {
                "frame" | "window" | "panel" | "root pane" | "filler" | "layered pane" => Frame,
                "menu bar" => Bar,
                "popup menu" => Group,
                "menu" | "menu item" | "check menu item" | "radio menu item" => {
                    let bits = states(&p);
                    Entry(name(&p),enabled(bits),bits[0] & CHECKED != 0,kind == "menu")
                }
                "label" | "image" | "static" => return Some((Decoration, vec![])),
                _ => return None,
            };
            Some((part, p.call("GetChildren", &()).ok()?))
        }, |id| {
            let n = action(bus,id,16)?;
            proxy(bus,id,ACTION).ok()?.call("GetKeyBinding", &(n,)).ok()
        })
    }
}

pub(super) fn read_document_url(
    bus: &Connection,
    app: &str,
    win: &Id,
    cached: &mut Option<(Id, Id)>,
) -> Option<String> {
    if !crate::platform::is_browser(app) { return None; }
    let read_doc = |id: &Id| -> Option<String> {
        let p = proxy(bus, id, ACCESS).ok()?;
        if state(&p) & SHOWING == 0 { return None; }
        let doc = proxy(bus, id, DOCUMENT).ok()?;
        if let Ok(attrs) = doc.call::<_, _, std::collections::HashMap<String, String>>("GetAttributes", &()) {
            for key in ["DocURL", "URI", "docurl", "uri"] {
                if let Some(url) = attrs.get(key).and_then(|v| crate::platform::clean_page_url(v)) {
                    return Some(url);
                }
            }
        }
        for key in ["DocURL", "URI"] {
            if let Ok(val) = doc.call::<_, _, String>("GetAttributeValue", &(key,)) {
                if let Some(url) = crate::platform::clean_page_url(&val) {
                    return Some(url);
                }
            }
        }
        None
    };
    if let Some((cached_win, doc_id)) = cached.as_ref() {
        if cached_win == win {
            if let Some(url) = read_doc(doc_id) { return Some(url); }
        }
    }
    *cached = None;
    let mut queue = std::collections::VecDeque::from([(win.clone(), 0u8)]);
    let mut seen = 0usize;
    let mut address_bar = None;
    while let Some((id, depth)) = queue.pop_front() {
        seen += 1;
        if seen > 120 { break; }
        let Ok(p) = proxy(bus, &id, ACCESS) else { continue };
        let kind = role(&p);
        if matches!(kind.as_str(), "document web" | "document frame" | "document") {
            if let Some(url) = read_doc(&id) {
                drop(p);
                *cached = Some((win.clone(), id));
                return Some(url);
            }
            continue;
        }
        if address_bar.is_none() && matches!(kind.as_str(), "entry" | "text" | "combo box") {
            let bits = state(&p);
            if bits & SHOWING != 0 {
                let focused = bits & FOCUSED != 0;
                if let Ok(t) = proxy(bus, &id, TEXT) {
                    if let Ok(val) = t.call::<_, _, String>("GetText", &(0i32, 512i32)) {
                        address_bar = crate::platform::address_bar_url(&val, focused);
                    }
                }
            }
        }
        if depth >= 8 { continue; }
        for child in children(&p).into_iter().take(40) {
            queue.push_back((child, depth + 1));
        }
    }
    address_bar
}

impl Desktop for Native {
    fn document_url(&self) -> Option<String> {
        let bus = self.bus().ok()?;
        let win = self.win.as_ref()?.clone();
        read_document_url(bus, &self.app, &win, &mut self.doc.borrow_mut())
    }
    fn gecko(&self) -> bool { self.toolkit.eq_ignore_ascii_case("Gecko") }
    fn in_front(&self) -> bool { self.win.as_ref().and_then(|w| proxy(self.bus().ok()?,w,ACCESS).ok()).is_some_and(|p| state(&p) & ACTIVE != 0) }
    fn commands(&mut self, fresh: bool) -> Option<Vec<Choice>> {
        if !fresh { return self.menus.cached(); }
        self.confirm_identity().ok()?;
        Some(self.menu_items()?.into_iter().map(|(c,_)| c).collect())
    }
    fn command(&mut self, path: &[String]) -> Result<bool> {
        self.confirm_identity()?;
        let all = self.menu_items().ok_or("The menu is no longer available")?;
        let Some(item) = menus::unique(all,path)? else { return Ok(false) };
        self.confirm_identity()?;
        let bus = self.bus()?;
        let n = action(bus,&item,16).ok_or("That command has no click action")?;
        if !proxy(bus,&item,ACTION)?.call::<_,_,bool>("DoAction",&(n,)).map_err(e)? {
            return Err("The app declined the command".into());
        }
        Ok(true)
    }
    fn portable_shell(&self) -> Option<crate::platform::portable::Shell> { Some(crate::platform::portable::Shell::Linux) }
    fn install(&mut self, file: &std::path::Path, stop: &dyn Fn() -> bool) -> Result<Option<crate::platform::files::Installed>> {
        crate::platform::install::install_file(file, stop)
    }
    fn command_line(&mut self, job: &crate::engine::shell::Job, stop: &dyn Fn() -> bool) -> Result<crate::platform::command::Ran> {
        if let Some(what) = job.line.strip_prefix("setting ") { return crate::platform::setting::run(what,stop); }
        if let Some(id) = job.line.strip_prefix("install ") { return crate::platform::install::run(id, stop); }
        let home = self.home().ok_or("There is no home folder")?;
        if job.line.starts_with("files ") { return crate::platform::file_step::run(&job.line, &home, stop); }
        self.portable_shell().unwrap().run(job, &home, stop)
    }
    fn can_play(&self) -> bool { true }
    fn hands(&mut self) -> Result<Box<dyn crate::engine::session::Hands>> { Ok(Box::new(self.quick()?)) }
    fn view(&self) -> Option<[f64; 4]> { self.page }
    fn soft_breaks(&mut self, on: bool) { self.soft = on; }
    fn default_browser(&self) -> Option<String> { default_browser_os() }
    fn watch_window(&mut self, window_id: Option<u64>) -> crate::agent::later::WatchSample {
        use crate::agent::later::{Grey, WatchSample, WATCH_WIDTH};
        if wayland() { return WatchSample::Unsupported; }
        let id = match window_id.filter(|&id| id > 0) {
            Some(id) => id as u32,
            None => {
                let (Ok(pid), Ok(r)) = (self.pid(), self.extents()) else { return WatchSample::Closed; };
                let Some(id) = x11::window_id(pid, &self.title, r) else { return WatchSample::Hidden; };
                id
            }
        };
        let Some((rgb, rect, app_name, title)) = x11::capture_id(id) else { return WatchSample::Hidden; };
        if crate::keep_out::rules().app(&app_name).is_err() {
            return WatchSample::Refused("Excluded apps are never watched.".into());
        }
        if crate::engine::session::place::private_words(&title) {
            return WatchSample::Refused("Private windows are never watched.".into());
        }
        let Some(grey) = Grey::from_rgb(&rgb, WATCH_WIDTH) else { return WatchSample::Hidden; };
        WatchSample::Picture { id: id as u64, grey, rect: Some(rect) }
    }
    fn watch_shot(&mut self, window_id: u64) -> Option<Shot> {
        if wayland() || window_id == 0 { return None; }
        let (mut rgb, rect, app_name, title) = x11::capture_id(window_id as u32)?;
        if crate::keep_out::rules().app(&app_name).is_err() { return None; }
        if crate::engine::session::place::private_words(&title) { return None; }
        if let (Ok(pid), Ok(r)) = (self.pid(), self.extents()) {
            if x11::window_id(pid, &self.title, r) == Some(window_id as u32) {
                mask(&mut rgb, rect, self.secure.rects(r).ok()?);
            }
        }
        rgb.fit(crate::agent::later::ASK_WIDTH).shot(rect, true).ok()
    }
    fn local_fact(&self, _fact: crate::platform::facts::Fact, _stop: &dyn Fn() -> bool) -> Option<String> { crate::platform::facts::answer(_fact, _stop) }
    fn files(&mut self, want: &crate::platform::files::Want, stop: &dyn Fn() -> bool) -> Vec<crate::platform::files::Found> { crate::platform::files::by_hand(want, stop) }
    fn resumes(&self, stop: &dyn Fn() -> bool) -> Vec<(std::path::PathBuf, String)> { crate::platform::resume::find_resumes(stop) }
    fn settings(&self, words: &str) -> Option<(String, bool)> { crate::platform::pages::pick(&crate::platform::pages::gnome(), words) }
    fn arrange(&mut self, words: &str, gate: &dyn Gate, adjust: Option<(arrange::Placement, f64)>) -> Option<Result<(String, Option<arrange::Placement>)>> { arrange::run(self, words, gate, adjust) }
    fn show(&mut self, what: &str) -> Result<()> { show(what) }
    fn instance(&self) -> Result<Option<crate::platform::Identity>> { self.identity().map(Some) }
    fn truncation(&self) -> Truncation { self.left_out }
    fn rebind(&mut self) -> Result<()> {
        self.follow()?;
        self.rebind_window()
    }
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        let bus = connect()?;
        let w = match app {
            Some(name) => find(&bus, name, &also_called(name))?.ok_or_else(|| format!("{name} is not open. Use open first.{}", hint()))?,
            None => active_window(&bus)?.ok_or_else(|| format!("No active app window. Click the app you want, then ask again.{}", hint()))?,
        };
        self.take(bus, w)?;
        self.bind()
    }
    fn app(&self) -> String {
        if self.title.is_empty() || self.title == self.app {
            self.app.clone()
        } else {
            format!("{} — {}", self.app, self.title)
        }
    }
    fn open_apps(&self) -> Vec<String> {
        let mut seen = Vec::new();
        for (app, _) in self.open_windows() {
            if !app.is_empty() && !seen.iter().any(|s: &String| s.eq_ignore_ascii_case(&app)) {
                seen.push(app);
            }
        }
        seen
    }
    fn open_windows(&self) -> Vec<(String, String)> {
        connect().map(|bus| all_windows(&bus)).unwrap_or_default()
    }
    fn asks_password(&self) -> bool { self.secure.any() }
    fn file_field(&self, index: usize, path: bool) -> bool {
        let Some(p) = self.gtk_file_window().and_then(|_| self.bus().ok())
            .and_then(|bus| proxy(bus, &self.handles.get(index)?.id, ACCESS).ok()) else { return false };
        self.handles[index].direct && gtk_file_field(&name(&p), path, self.gtk_saves)
    }
    fn save_folder(&mut self, folder: &str, gate: &dyn Gate) -> Result<bool> {
        if !self.gtk_saves || self.gtk_file_window().is_none() { return Ok(false); }
        let folder = format!("{}/", folder.trim_end_matches('/'));
        crate::engine::session::enter_picker_path(self, &folder, &Default::default(), gate, true, true)?;
        Ok(true)
    }
    fn path_for_window(&mut self, path: &str, had: &std::collections::HashSet<String>, gate: &dyn Gate) -> Result<()> {
        if self.gtk_file_window().is_none() { return Err("Could not identify a GTK file dialog.".into()); }
        crate::engine::session::enter_picker_path(self, path, had, gate, false, true)
    }
    fn before_system_picker(&mut self) {
        self.picker_before = self.bus().ok().map(|bus| portal_pickers(bus).into_iter().map(|w| w.win).collect());
    }
    fn pick_in_system_picker(&mut self, path: &std::path::Path, gate: &dyn Gate) -> Result<Option<bool>> {
        let Some(before) = self.picker_before.take() else { return Ok(None) };
        let bus = self.bus()?.clone();
        let end = Instant::now() + Duration::from_millis(1400);
        let picker = loop {
            gate.check()?;
            if gate.waiting() { return Err("File selection interrupted.".into()); }
            let mut new = portal_pickers(&bus).into_iter().filter(|w| !before.contains(&w.win) &&
                proxy(&bus, &w.win, ACCESS).is_ok_and(|p| state(&p) & ACTIVE != 0));
            if let Some(w) = new.next() {
                if new.next().is_some() { return Err("More than one system picker appeared.".into()); }
                break w;
            }
            if self.live().ok().as_ref() != self.win.as_ref() || Instant::now() >= end { return Ok(None); }
            gate.sleep(Duration::from_millis(70))?;
        };
        let path = path.to_str().filter(|p| !p.contains(char::is_control)).ok_or("Cannot enter this path safely.")?;
        let picked = picker.win.clone();
        let mut desk = Native::default();
        desk.take_window(bus.clone(), picker, false)?;
        desk.bind()?;
        desk.path_for_window(path, &Default::default(), gate)?;
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            gate.check()?;
            if gate.waiting() { return Err("File selection interrupted.".into()); }
            if !proxy(&bus, &picked, ACCESS).is_ok_and(|p| state(&p) & SHOWING != 0) { return Ok(Some(true)); }
            gate.sleep(Duration::from_millis(75))?;
        }
        Ok(Some(false))
    }
    fn open_behind(&mut self, url: &str, app: Option<&str>) -> Result<bool> {
        if wayland() { return Err("This Wayland desktop cannot keep the front window in place when opening a link.".into()); }
        x11::keep_front(app, || apps::open_url_without_activation(url, app)).map(|_| true)
    }
    fn has_window(&self, app: &str) -> bool {
        let Ok(bus) = connect() else { return false };
        find(&bus, app, &also_called(app)).ok().flatten().is_some_and(|w| {
            proxy(&bus, &w.win, ACCESS).is_ok_and(|p| state(&p) & SHOWING != 0 && matches!(role(&p).as_str(), "frame" | "window"))
        })
    }
    fn running(&self, name: &str) -> Option<String> {
        let bus = connect().ok()?;
        find(&bus, name, &also_called(name)).ok()?.map(|w| w.name)
    }
    fn quit(&mut self, name: &str, asked: &str, stop: &dyn Fn() -> bool) -> Result<bool> {
        let bus = connect()?;
        let others = also_called(asked);
        let target = find(&bus, asked, &others)?.filter(|w| w.name == name).ok_or("It is not open")?;
        crate::keep_out::rules().app(&target.name)?;
        let pid = pid_of(&bus, &target.win.0)?;
        let sent = (!wayland() && x11::close_pid(pid).is_some()) || close_action(&bus, &target.win);
        if !sent { return Err("It did not take that".into()); }
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(2000) && !stop() {
            if running(pid).is_none() { return Ok(true); }
            std::thread::sleep(Duration::from_millis(25));
        }
        Ok(running(pid).is_none() || matches!(find(&bus, asked, &others), Ok(None)))
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        self.confirm_identity()?;
        self.follow()?;
        // A browser builds the tree of its page a moment after its own bars.
        let wait = self.wait.take().map(|t| t + Duration::from_millis(2300));
        loop {
            let nodes = self.walk()?;
            if !self.no_page || wait.is_none_or(|t| Instant::now() >= t) || crate::ui::show::stopped() { return Ok(nodes); }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    fn every(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> {
        self.search(want, most)
    }
    fn boxes(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> {
        self.boxed()
    }
    fn bring(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        self.bring_into_view(want, nth)
    }
    fn dictation_keys(&mut self, field: Option<usize>, words: &str, erase: usize) -> Result<usize> {
        if field.is_some() && !crate::platform::wayland() { let _ = x11::hands_off(); }
        let _turn = crate::engine::acting_lock::focus(false)?;
        self.confirm_identity()?;
        let id = self.voice_field().ok_or("Typing unavailable")?;
        if !self.in_front() || field.is_some_and(|f| f != id) { return Err("Focus changed".into()); }
        if field.is_some() {
            for _ in 0..erase {
                if !self.in_front() || self.voice_field() != Some(id) { return Err("Focus changed".into()); }
                self.press("backspace")?;
            }
            if !words.is_empty() { self.dec()?.call::<_, _, ()>("GenerateKeyboardEvent", &(0i32, words, 4u32)).map_err(e)?; }
        }
        Ok(id)
    }
    fn evidence(&self, copy: bool) -> crate::engine::session::Evidence {
        crate::engine::session::Evidence { count: if copy { x11::copied_at() } else { None }, ..Default::default() }
    }
    fn focused_text(&mut self) -> Option<crate::engine::session::FocusedText> {
        self.confirm_identity().ok()?;
        self.focused_text_state()
    }
    fn set_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        self.confirm_identity()?;
        self.select_range(before, range)
    }
    fn text_format(&mut self, field: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<crate::engine::session::TextFormat> {
        self.confirm_identity()?;
        self.format_at(field, range)
    }
    fn replace_selection(&mut self, field: &crate::engine::session::FocusedText, with: &str, method: crate::engine::session::Replacement) -> Result<bool> {
        if method == crate::engine::session::Replacement::Dictation && !crate::platform::wayland() { let _ = x11::hands_off(); }
        let _turn = crate::engine::acting_lock::focus(false)?;
        self.confirm_identity()?;
        if self.focused_text_state().as_ref() != Some(field) {
            return Err("Selection changed.".into());
        }
        let (id, secure, ifaces) = self.focused_editable().ok_or("Focus moved.")?;
        if secure { return Err("Never edit password fields".into()); }
        match method {
            crate::engine::session::Replacement::Selected if ifaces.iter().any(|s| s == EDIT) => {
                let bus = self.bus()?.clone();
                let edit = proxy(&bus, &id, EDIT)?;
                let s_off = byte_to_char(&field.text, field.range.start).ok_or("Text range out of bounds")? as i32;
                let e_off = byte_to_char(&field.text, field.range.end).ok_or("Text range out of bounds")? as i32;
                let old = &field.text[field.range.clone()];
                let toolkit = &self.toolkit;
                let res = replace_editable(
                    s_off,
                    e_off,
                    old,
                    with,
                    |s, end| edit.call::<_, _, bool>("DeleteText", &(s, end)).map_err(e),
                    |at, text| edit.call::<_, _, bool>("InsertText", &(at, text, length(text, toolkit))).map_err(e),
                );
                // If InsertText timed out or returned false after the app applied it late, read only this field.
                if !matches!(res, Ok(true))
                    && self.read_text_of(&id).is_some_and(|after| crate::voice::typing::already_inserted(field, with, &after))
                {
                    return Ok(true);
                }
                res
            }
            crate::engine::session::Replacement::Dictation => {
                self.keyboard_target()?;
                if with.is_empty() {
                    if !field.range.is_empty() { self.press("backspace")?; }
                } else {
                    self.dec()?.call::<_, _, ()>("GenerateKeyboardEvent", &(0i32, with, 4u32)).map_err(e)?;
                }
                Ok(true)
            }
            crate::engine::session::Replacement::Typing if !with.contains(char::is_control) => {
                if with.is_empty() {
                    if !field.range.is_empty() { self.keys("backspace")?; }
                } else {
                    self.type_text(with)?;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
    fn replace_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: &str) -> Result<()> {
        self.set_text_range(before, range.clone())?;
        let selected = crate::engine::session::FocusedText { range, ..before.clone() };
        if self.replace_selection(&selected, with, crate::engine::session::Replacement::Selected)?
            || self.replace_selection(&selected, with, crate::engine::session::Replacement::Typing)? {
            return Ok(());
        }
        Err("Could not replace selection".into())
    }
    fn adjust(&mut self, index: usize, to: f64) -> Result<()> {
        self.confirm_identity()?;
        let bus = self.bus()?.clone();
        proxy(&bus, &self.handle(Some(index))?.id, VALUE)?.set_property("CurrentValue", to).map_err(|e| e.to_string())
    }
    fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        self.confirm_identity()?;
        let bus = self.bus()?.clone();
        match op {
            Op::Click => {
                let h = self.handle(index)?;
                if h.action.is_none() && h.edit { return self.focus(&h.id); }
                let n = h.action.ok_or("This control cannot be clicked through accessibility.")?;
                let ok: bool = proxy(&bus, &h.id, ACTION)?.call("DoAction", &(n,)).map_err(e)?;
                if ok {
                    Ok(())
                } else {
                    Err("The app declined the click".into())
                }
            }
            Op::Focus => self.focus(&self.handle(index)?.id),
            Op::Fill(text) => {
                let h = self.handle(index)?;
                if !h.direct {
                    let _turn = crate::engine::acting_lock::focus(false)?;
                    self.confirm_identity()?;
                    // Where the text cannot be set: select all of it with the keyboard and type.
                    self.focus(&h.id)?;
                    self.wait_for_focus(&h.id)?;
                    self.keys("ctrl+a")?;
                    return if text.is_empty() { self.keys("backspace") } else { self.type_text(text) };
                }
                let ok: bool = proxy(&bus, &h.id, EDIT)?.call("SetTextContents", &(text.as_str(),)).map_err(e)?;
                if ok {
                    Ok(())
                } else {
                    Err("The field would not accept text".into())
                }
            }
            Op::Type(text) => {
                let _turn = crate::engine::acting_lock::focus(false)?;
                self.confirm_identity()?;
                if let Some(i) = index {
                    let h = self.handle(Some(i))?;
                    // Insert at the caret when the field supports it: no key events needed.
                    if h.direct && !text.contains('\n') {
                        let caret = proxy(&bus, &h.id, TEXT).ok().and_then(|t| t.get_property::<i32>("CaretOffset").ok());
                        if let (Some(at @ 0..), Ok(edit)) = (caret, proxy(&bus, &h.id, EDIT)) {
                            let len = length(text, &self.toolkit);
                            if edit.call::<_, _, bool>("InsertText", &(at, text.as_str(), len)).unwrap_or(false) {
                                return Ok(());
                            }
                        }
                    }
                    let focused = self.focus(&h.id);
                    before_typing(h.edit, focused, || self.wait_for_focus(&h.id))?;
                }
                self.type_text(text)
            }
            Op::Key(k) => {
                let _turn = crate::engine::acting_lock::focus(false)?;
                self.confirm_identity()?;
                if wayland() && self.remote.is_none() && self.gtk_file_window().is_some() {
                    if k == "ctrl+l" && index.is_none() {
                        self.keyboard_target()?;
                        let mut buttons = self.handles.iter().enumerate().filter(|(_, h)| h.action.is_some() &&
                            proxy(&bus, &h.id, ACCESS).is_ok_and(|p| location_button(&name(&p), &role(&p))));
                        if let Some((i, _)) = buttons.next() {
                            if buttons.next().is_none() { return self.perform(Some(i), &Op::Click); }
                        }
                        return Err("The file dialog's location field could not be opened through accessibility.".into());
                    }
                    if k == "enter" && index.is_some_and(|i| self.file_field(i, true) || self.handles.get(i).is_some_and(|h| h.direct && h.focused)) {
                        let h = self.handle(index)?;
                        self.keyboard_target()?;
                        let a = proxy(&bus, &h.id, ACTION)?;
                        let count: i32 = a.get_property("NActions").map_err(e)?;
                        let n = (0..count.min(16)).find(|i| a.call::<_, _, String>("GetName", &(*i,)).is_ok_and(|n| n.eq_ignore_ascii_case("activate")))
                            .ok_or("The location field cannot be activated through accessibility.")?;
                        return if a.call::<_, _, bool>("DoAction", &(n,)).map_err(e)? { Ok(()) }
                            else { Err("The location field would not take the path.".into()) };
                    }
                }
                if let Some(i) = index {
                    let h = self.handle(Some(i))?;
                    if self.focus(&h.id).is_ok() && h.edit { let _ = self.wait_for_focus(&h.id); }
                }
                self.keys(k)
            }
            Op::Scroll(pages) => {
                let _turn = crate::engine::acting_lock::focus(false)?;
                self.confirm_identity()?;
                if let Some(i) = index {
                    let _ = self.focus(&self.handle(Some(i))?.id);
                }
                for _ in 0..crate::engine::session::pages(*pages).abs().max(1.) as u32 {
                    self.keys(if *pages > 0 { "pagedown" } else { "pageup" })?;
                }
                Ok(())
            }
        }
    }
    fn user_idle(&self) -> Option<Duration> {
        self.monitor.as_ref()?.idle()
    }
    // Under Wayland the system itself asks the person for each picture; on X11 only auto-OCR drawn windows.
    fn sees(&mut self) -> bool { linux_sees(wayland(), self.drawn, crate::capture::ocr::available) }
    fn pictured(&mut self) -> bool { !wayland() }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        let (img, rect) = self.frame(full)?;
        img.shot(rect, full)
    }
    fn capture_rgb(&mut self) -> Result<(Rgb, [f64; 4])> {
        self.frame(true)
    }
    fn held_key(&mut self, key: &str, down: bool) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        let code = if down {
            if wayland() { return Err("Held input is unavailable on Wayland".into()); }
            self.front()?;
            let sym = match key {
                "shift" => 0xffe1, "ctrl" | "cmd" => 0xffe3, "alt" => 0xffe9, "meta" => 0xffeb,
                _ => return Err("Unsupported modifier".into()),
            };
            x11::keycode(sym).ok_or("Cannot locate modifier")?
        } else {
            *self.pressed.get(key).ok_or("Modifier not held")?
        };
        self.dec()?.call::<_, _, ()>("GenerateKeyboardEvent", &(code, "", u32::from(!down))).map_err(e)?;
        if down { self.pressed.insert(key.into(), code); } else { self.pressed.remove(key); }
        Ok(())
    }
    fn held_mouse(&mut self, at: Option<Point>) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        if wayland() { return Err("Held input is unavailable on Wayland".into()); }
        let (x,y,code) = if let Some((x,y)) = at {
            self.confirm_identity()?;
            let (x,y) = (x.round() as i32, y.round() as i32);
            let (pid, rect) = (self.pid()?, self.extents()?);
            let (px, py) = (i16::try_from(x).map_err(|_| "Outside the window")?, i16::try_from(y).map_err(|_| "Outside the window")?);
            crate::platform::check_pointer(Mouse::Down, || x11::covered_by(pid, &self.title, rect, px, py), || {
                if x11::raise(pid, &self.title).is_some() { std::thread::sleep(Duration::from_millis(80)); }
            })?;
            (x,y,"b1p")
        } else { (-1,-1,"b1r") };
        self.dec()?.call("GenerateMouseEvent", &(x,y,code)).map_err(e)
    }
    fn gesture(&mut self, kind: Gesture, from: Point, to: Option<Point>, gate: &dyn Gate) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        self.confirm_identity()?;
        if wayland() {
            let r = self.extents()?;
            let inside = |(x, y): Point| -> Result<(f64, f64)> {
                if x < r[0] || y < r[1] || x >= r[0] + r[2] || y >= r[1] + r[3] {
                    Err("Outside the window".into())
                } else {
                    Ok((x - r[0], y - r[1]))
                }
            };
            let rel_from = inside(from)?;
            let rel_to = to.map(inside).transpose()?;
            return self.remote(r)?.gesture(kind, rel_from, rel_to, gate);
        }
        let r = self.extents()?;
        let pid = self.pid()?;
        let back = x11::pointer_position().ok_or("Cannot save pointer position")?;
        let dec = self.dec()?;
        let emit = |x, y, event: &str| dec.call::<_, _, ()>("GenerateMouseEvent", &(x, y, event)).map_err(e);
        let inside = |(x, y): Point| {
            if x < r[0] || y < r[1] || x >= r[0] + r[2] || y >= r[1] + r[3] {
                return Err("Outside the window".into());
            }
            Ok(())
        };
        let check = |event, (x, y): Point| crate::platform::check_pointer(event,
            || x11::covered_by(pid, &self.title, r, x.round() as i16, y.round() as i16),
            || { if x11::raise(pid, &self.title).is_some() { std::thread::sleep(Duration::from_millis(80)); } });
        let restore = || emit(back.0, back.1, "abs");
        if matches!(kind, Gesture::DoubleClick | Gesture::RightClick) {
            inside(from)?;
            gate.check()?;
            check(Mouse::Down, from)?;
            let code = if kind == Gesture::DoubleClick { "b1d" } else { "b3c" };
            return emit(from.0.round() as i32, from.1.round() as i32, code).and(restore());
        }
        pointer(kind, from, to, gate, inside, |event, at, _| {
            check(event, at)?;
            if event == Mouse::Down {
                if let Some(end) = to { check(Mouse::Drag, end)?; }
                self.confirm_identity()?;
            }
            let code = match event {
                Mouse::Move | Mouse::Drag => "abs",
                Mouse::Down => "b1p",
                Mouse::Up => "b1r",
            };
            emit(at.0.round() as i32, at.1.round() as i32, code)
        }, restore)
    }
    fn own_mouse(&self) -> Option<bool> {
        (!wayland()).then_some(false)
    }
    fn own_drag(&self) -> bool { false }
    fn own_gestures(&self) -> bool { false }
    fn click_at(&mut self, x: f64, y: f64, borrow: bool) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        self.confirm_identity()?;
        let r = self.extents()?;
        if !(x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]) {
            return Err("That point is outside the window".into());
        }
        if !borrow {
            if wayland() { return Err(NO_BACKGROUND.into()); }
            let (x, y) = (x.round() as i32, y.round() as i32);
            return x11::background_click(self.pid()?, &self.title, r, x, y);
        }
        if wayland() {
            return self.remote(r)?.click(x - r[0], y - r[1]);
        }
        let (x, y) = (x.round() as i32, y.round() as i32);
        let pid = self.pid()?;
        let (px, py) = (i16::try_from(x).map_err(|_| "Outside the window")?, i16::try_from(y).map_err(|_| "Outside the window")?);
        crate::platform::check_pointer(Mouse::Down, || x11::covered_by(pid, &self.title, r, px, py), || {
            if x11::raise(pid, &self.title).is_some() { std::thread::sleep(Duration::from_millis(80)); }
        })?;
        self.confirm_identity()?;
        self.dec()?.call::<_, _, ()>("GenerateMouseEvent", &(x, y, "b1c")).map_err(e)
    }
    fn hit(&mut self, x: f64, y: f64) -> Option<Node> {
        let bus = self.bus().ok()?;
        let win = self.win.as_ref()?;
        let kind = match self.place { Place::Screen => 0u32, Place::Window => 1, Place::Unknown => return None };
        let id: Id = proxy(bus, win, COMPONENT).ok()?.call("GetAccessibleAtPoint", &(x.round() as i32, y.round() as i32, kind)).ok()?;
        let p = proxy(bus, &id, ACCESS).ok()?;
        let kind = simple_role(&p.call::<_, _, String>("GetRoleName", &()).ok()?);
        let n = name(&p);
        (!n.trim().is_empty() || !kind.is_empty()).then(|| Node::new("", if kind.is_empty() { "text" } else { kind }, &crate::engine::session::clip(&n, 120), ""))
    }
    fn open(&mut self, name: &str) -> Result<()> {
        let bus = connect()?;
        let others = also_called(name);
        if let Some(w) = find(&bus, name, &others)? {
            self.take(bus, w)?;
            self.bind()?;
            // In front, because keys go there. Where the desktop does not allow it, clicks still work.
            let _ = self.front();
            return Ok(());
        }
        launch(name)?;
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(250));
            if let Some(w) = find(&bus, name, &others)? {
                self.take(bus, w)?;
                return self.bind();
            }
        }
        Err(format!("Started {name}, but its window did not appear.{}", hint()))
    }
}

fn location_button(name: &str, role: &str) -> bool {
    matches!(role, "push button" | "toggle button") && ["Location", "Type a file name", "Toggle location entry"]
        .iter().any(|label| name.trim().eq_ignore_ascii_case(label))
}

fn gtk_file_field(name: &str, path: bool, save: bool) -> bool {
    let name = name.trim().trim_end_matches(':');
    if path { ["Location", "Path"].iter().any(|label| name.eq_ignore_ascii_case(label)) }
    else { save && name.eq_ignore_ascii_case("Name") }
}

fn portal_pickers(bus: &Connection) -> Vec<Found> {
    let mut out = vec![];
    for (app, name) in apps(bus).unwrap_or_default() {
        let Some((_, _, exe)) = pid_of(bus, &app.0).ok().and_then(running) else { continue };
        if !matches!(exe.file_name().and_then(|n| n.to_str()), Some("xdg-desktop-portal-gtk" | "xdg-desktop-portal-gnome")) { continue; }
        let Ok(p) = proxy(bus, &app, ACCESS) else { continue };
        for win in children(&p).into_iter().take(32) {
            let Ok(p) = proxy(bus, &win, ACCESS) else { continue };
            if state(&p) & SHOWING != 0 && matches!(role(&p).as_str(), "file chooser" | "dialog") {
                out.push(Found { app: app.clone(), win: win.clone(), name: name.clone(), title: super::name(&p) });
            }
        }
    }
    out
}

impl Native {
    fn gtk_file_window(&self) -> Option<()> {
        if !self.toolkit.eq_ignore_ascii_case("gtk") { return None; }
        let p = proxy(self.bus().ok()?, self.win.as_ref()?, ACCESS).ok()?;
        matches!(role(&p).as_str(), "file chooser" | "dialog").then_some(())
    }

    fn walk(&mut self) -> Result<Vec<Node>> {
        let bus = self.bus()?.clone();
        let win = self.win.clone().ok_or("Attach first")?;
        let place = self.place;
        let root = proxy(&bus, &win, ACCESS).map_err(|_| "The window closed. Observe again.".to_string())?;
        let t = name(&root);
        if !t.is_empty() {
            self.title = t;
        }
        let start = Instant::now();
        let window = self.extents().ok();
        let browser = crate::platform::is_browser(&self.app);
        self.secure = SecureFields::at(window);
        self.handles.clear();
        self.page = None;
        self.left_out = Truncation::default();
        // Without a place for the window nothing is out of its view.
        let view = window.unwrap_or([f64::MIN, f64::MIN, f64::INFINITY, f64::INFINITY]);
        let inside = |id: &Id, layer| Rc::new(Within { id: id.clone(), end: None, web: false, layer, said: None, view });
        let within = inside(&win, layer(&role(&root), false));
        let mut stack: Vec<(Id, Rc<Within>)> = children(&root).into_iter().rev().map(|c| (c, within.clone())).collect();
        // A menu that is open is a window of its own under the app. Popped last-in first: it is read
        // before the window under it.
        for id in self.from.as_ref().and_then(|app| proxy(&bus, app, ACCESS).ok()).map_or(vec![], |app| children(&app)).into_iter().take(64) {
            let Ok(p) = proxy(&bus, &id, ACCESS) else { continue };
            if id == win || state(&p) & SHOWING == 0 || !matches!(role(&p).as_str(), "window" | "menu" | "popup menu") { continue; }
            let within = inside(&id, Some("menu"));
            stack.extend(children(&p).into_iter().rev().map(|c| (c, within.clone())));
        }
        self.gtk_saves = false;
        let mut nodes = vec![];
        let mut later: [Vec<(Id, Area)>; 2] = [vec![], vec![]];
        let (mut limit, mut visits, mut time) = budget(false);
        let (mut visited, mut largest, mut page) = (0, 0., None);
        while let Some((id, within)) = stack.pop() {
            visited += 1;
            if visited > visits || nodes.len() >= limit || start.elapsed() > time {
                self.left_out.truncated = true;
                break;
            }
            let Ok(p) = proxy(&bus, &id, ACCESS) else { continue };
            let Ok(raw) = p.call::<_, _, String>("GetRoleName", &()) else { continue };
            if raw == "menu bar" && !within.web {
                let (bus,win) = (bus.clone(),win.clone());
                self.menus.begin(move || {
                    let desk = Native { win: Some(win), bus: Some(bus), ..Default::default() };
                    Some(desk.menu_items()?.into_iter().map(|(c,_)| c).collect())
                });
            }
            if raw.contains("password") {
                self.secure.record(bounds(&bus, &id, place));
                continue;
            }
            let all = states(&p);
            let bits = all[0];
            let mut role = simple_role(&raw);
            let mut end = None;
            if bits & SHOWING == 0 {
                if control(role) {
                    // Only counted, never listed, and beyond a certain number not even that.
                    if enabled(all) && self.left_out.above.min(self.left_out.below) < MANY {
                        match bounds(&bus, &id, place).and_then(|r| way(r, within.view)) {
                            Some(0) => self.left_out.above += 1,
                            Some(_) => self.left_out.below += 1,
                            None => {}
                        }
                    }
                    continue;
                }
                if !matches!(role, "" | "row") { continue; }
                let next = stack.last().filter(|(_, w)| Rc::ptr_eq(w, &within)).map(|(id, _)| id);
                let Some(hangs) = hangs_to(&bus, &id, next, &within, place) else {
                    if let Some(i) = bounds(&bus, &id, place).and_then(|r| way(r, within.view)) { later[i].push((id.clone(), within.view)); }
                    continue;
                };
                end = hangs;
            }
            let layer = within.layer.or(layer(&raw, within.web));
            // The page itself, or a page in the page.
            if matches!(raw.as_str(), "document web" | "document frame") {
                (limit, visits, time) = budget(true);
                let rect = bounds(&bus, &id, place);
                let kids = children(&p);
                // The largest page is the one that counts: some apps keep a small empty one for good.
                let size = rect.map_or(0., |r| r[2] * r[3]);
                let view = if within.web { within.view } else { port(rect, view) };
                if !within.web && size >= largest {
                    (largest, page) = (size, Some(kids.is_empty()));
                    self.page = rect.map(|_| view);
                }
                let inside = Rc::new(Within { id: id.clone(), end, web: true, layer, said: None, view });
                stack.extend(kids.into_iter().rev().map(|c| (c, inside.clone())));
                continue;
            }
            let label = name(&p);
            let interfaces: Vec<String> = p.call("GetInterfaces", &()).unwrap_or_default();
            let has = |iface: &str| interfaces.iter().any(|s| s == iface);
            let edit = bits & EDITABLE != 0 && (has(EDIT) || has(TEXT));
            if edit && matches!(role, "" | "textfield") { role = if bits & MULTI_LINE != 0 { "textarea" } else { "textfield" }; }
            let mut node = Node::new(format!("{}{}", id.0, id.1.as_str()), role, &label, "");
            if has(TEXT) && (edit || role == "text" && label.is_empty()) {
                if let Ok(t) = proxy(&bus, &id, TEXT) {
                    let count = t.get_property::<i32>("CharacterCount").unwrap_or(0);
                    if let Ok(s) = t.call::<_, _, String>("GetText", &(0i32, count.clamp(0, 2001))) {
                        // Stands for a picture or a link in the text, which is read by itself.
                        let s = s.replace('\u{fffc}', "");
                        if role == "text" {
                            node.name = crate::engine::session::shorten(s.trim(), crate::engine::session::NAME);
                        } else {
                            node.value = crate::engine::session::clip(&s, 2000);
                        }
                    }
                }
            }
            node.edit = edit;
            let named = !node.name.trim().is_empty();
            let told = role == "text" && repeats(within.said.as_deref(), &node.name);
            // What is in a field is its value, whether the field has a name or not.
            if !edit && (!named || !whole(role)) {
                let said = if named && matches!(role, "text" | "heading" | "row" | "cell" | "treeitem") { Some(node.name.clone()) } else { within.said.clone() };
                let inside = Rc::new(Within { id: id.clone(), end, web: within.web, layer, said, view: within.view });
                stack.extend(children(&p).into_iter().take(2000).rev().map(|c| (c, inside.clone())));
            }
            if bits & SHOWING == 0 || told { continue; }
            let held = bits & if role == "tab" { SELECTED } else { CHECKED } != 0;
            if let Some(held) = crate::platform::held(role, if held { "1" } else { "0" }) { node.value = held.into(); }
            if matches!(role, "slider" | "stepper") && node.value.is_empty() && has(VALUE) {
                if let Ok(v) = proxy(&bus, &id, VALUE).and_then(|p| p.get_property::<f64>("CurrentValue").map_err(e)) { node.value = v.to_string(); }
            }
            // A field is clicked to write in it. Its own action is what Return does there.
            let action = if has(ACTION) && !edit { action(&bus, &id, if role == "text" { 1 } else { 6 }) } else { None };
            node.click = action.is_some();
            if node.role.is_empty() {
                if node.click {
                    node.role = "button".into();
                } else if node.name.is_empty() {
                    continue;
                } else {
                    node.role = "group".into();
                }
            }
            if node.name.is_empty() && node.value.is_empty() && !node.click && !node.edit {
                continue;
            }
            node.focused = bits & FOCUSED != 0;
            node.selected = bits & SELECTED != 0;
            node.enabled = !(node.click || node.edit) || enabled(all);
            node.layer = within.layer;
            node.toolbar = browser && !within.web;
            if has(COMPONENT) {
                node.rect = bounds(&bus, &id, place);
            }
            let focused = node.focused;
            nodes.push(node);
            self.handles.push(Handle { id: id.clone(), action, edit, direct: has(EDIT), focused });
        }
        self.drawn = is_drawn_window(&nodes);
        self.left_out.empty_web = page == Some(true);
        self.no_page = page != Some(false);
        for (i, boxes) in later.into_iter().enumerate() {
            let found = if i == 0 { &mut self.left_out.above } else { &mut self.left_out.below };
            look(boxes, found, |(id, view), more| {
                let Ok(p) = proxy(&bus, &id, ACCESS) else { return 0 };
                let raw = role(&p);
                let role = simple_role(&raw);
                if control(role) {
                    return usize::from(enabled(states(&p)) && bounds(&bus, &id, place).and_then(|r| way(r, view)) == Some(i));
                }
                if !whole(role) && !raw.contains("password") { more.extend(children(&p).into_iter().take(200).map(|id| (id, view))); }
                0
            }, || start.elapsed() > time);
        }
        let button = |label: &str| nodes.iter().any(|n| n.layer == Some("dialog") && n.role == "button" && n.name.trim().trim_start_matches('_').eq_ignore_ascii_case(label));
        self.gtk_saves = self.gtk_file_window().is_some() && button("Save") && button("Cancel");
        Ok(nodes)
    }

    /// Walk the whole window in page order, off-screen content included, reporting each node with
    /// its AT-SPI container path (`boxes`, outermost first). Never reads password fields.
    fn walk_all(&self, time: Duration, need_rect: bool, each: &mut dyn FnMut(&Id, Node, &[usize]) -> bool) -> Result<bool> {
        #[derive(Clone)]
        struct AllWithin { web: bool, layer: Option<&'static str>, said: Option<String> }
        let bus = self.bus()?.clone();
        let win = self.win.clone().ok_or("Attach first")?;
        let place = self.place;
        let root = proxy(&bus, &win, ACCESS).map_err(|_| "The window closed. Observe again.".to_string())?;
        let start = Instant::now();
        let browser = crate::platform::is_browser(&self.app);
        let within = Rc::new(AllWithin { web: false, layer: layer(&role(&root), false), said: None });
        let mut stack: Vec<(Id, Rc<AllWithin>, usize)> = children(&root).into_iter().rev().map(|c| (c, within.clone(), 0)).collect();
        for id in self.from.as_ref().and_then(|app| proxy(&bus, app, ACCESS).ok()).map_or(vec![], |app| children(&app)).into_iter().take(64) {
            let Ok(p) = proxy(&bus, &id, ACCESS) else { continue };
            if id == win || state(&p) & SHOWING == 0 || !matches!(role(&p).as_str(), "window" | "menu" | "popup menu") { continue; }
            let within = Rc::new(AllWithin { web: false, layer: Some("menu"), said: None });
            stack.extend(children(&p).into_iter().rev().map(|c| (c, within.clone(), 0)));
        }
        let (mut visited, mut boxes) = (0usize, vec![]);
        while let Some((id, within, depth)) = stack.pop() {
            visited += 1;
            boxes.truncate(depth);
            if visited > 20_000 || start.elapsed() > time { return Ok(false); }
            let Ok(p) = proxy(&bus, &id, ACCESS) else { continue };
            let Ok(raw) = p.call::<_, _, String>("GetRoleName", &()) else { continue };
            if raw.contains("password") { continue; }
            let all = states(&p);
            let bits = all[0];
            let mut role = simple_role(&raw);
            let layer = within.layer.or(layer(&raw, within.web));
            if matches!(raw.as_str(), "document web" | "document frame") {
                let inside = Rc::new(AllWithin { web: true, layer, said: None });
                boxes.push(visited);
                let next_depth = boxes.len();
                stack.extend(children(&p).into_iter().rev().map(|c| (c, inside.clone(), next_depth)));
                continue;
            }
            let label = name(&p);
            let interfaces: Vec<String> = p.call("GetInterfaces", &()).unwrap_or_default();
            let has = |iface: &str| interfaces.iter().any(|s| s == iface);
            let edit = bits & EDITABLE != 0 && (has(EDIT) || has(TEXT));
            if edit && matches!(role, "" | "textfield") { role = if bits & MULTI_LINE != 0 { "textarea" } else { "textfield" }; }
            let mut node = Node::new(format!("{}{}", id.0, id.1.as_str()), role, &label, "");
            if has(TEXT) && (edit || role == "text" && label.is_empty()) {
                if let Ok(t) = proxy(&bus, &id, TEXT) {
                    let count = t.get_property::<i32>("CharacterCount").unwrap_or(0);
                    if let Ok(s) = t.call::<_, _, String>("GetText", &(0i32, count.clamp(0, 2001))) {
                        let s = s.replace('\u{fffc}', "");
                        if role == "text" {
                            node.name = crate::engine::session::shorten(s.trim(), crate::engine::session::NAME);
                        } else {
                            node.value = crate::engine::session::clip(&s, 2000);
                        }
                    }
                }
            }
            node.edit = edit;
            let named = !node.name.trim().is_empty();
            let told = role == "text" && repeats(within.said.as_deref(), &node.name);
            if !edit && (!named || !whole(role)) {
                let said = if named && matches!(role, "text" | "heading" | "row" | "cell" | "treeitem") { Some(node.name.clone()) } else { within.said.clone() };
                let inside = Rc::new(AllWithin { web: within.web, layer, said });
                boxes.push(visited);
                let next_depth = boxes.len();
                stack.extend(children(&p).into_iter().take(2000).rev().map(|c| (c, inside.clone(), next_depth)));
            }
            if told { continue; }
            let held = bits & if role == "tab" { SELECTED } else { CHECKED } != 0;
            if let Some(held) = crate::platform::held(role, if held { "1" } else { "0" }) { node.value = held.into(); }
            if matches!(role, "slider" | "stepper") && node.value.is_empty() && has(VALUE) {
                if let Ok(v) = proxy(&bus, &id, VALUE).and_then(|p| p.get_property::<f64>("CurrentValue").map_err(e)) { node.value = v.to_string(); }
            }
            let act = if has(ACTION) && !edit { action(&bus, &id, if role == "text" { 1 } else { 6 }) } else { None };
            node.click = act.is_some();
            if node.role.is_empty() {
                if node.click { node.role = "button".into(); }
                else if node.name.is_empty() { continue; }
                else { node.role = "group".into(); }
            }
            if node.name.is_empty() && node.value.is_empty() && !node.click && !node.edit { continue; }
            node.focused = bits & FOCUSED != 0;
            node.selected = bits & SELECTED != 0;
            node.enabled = !(node.click || node.edit) || enabled(all);
            node.layer = within.layer;
            node.toolbar = browser && !within.web;
            if need_rect && has(COMPONENT) { node.rect = bounds(&bus, &id, place); }
            if !each(&id, node, &boxes) { return Ok(false); }
        }
        Ok(true)
    }

    /// Search the whole window, off-screen content included.
    fn search(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> {
        self.confirm_identity()?;
        let mut hits = vec![];
        let all = self.walk_all(Duration::from_secs(3), true, &mut |_, n, _| {
            if want(&n) {
                if hits.len() == most { return false; }
                hits.push(n);
            }
            true
        })?;
        Ok((hits, all))
    }

    /// All of the page, each thing with the boxes it is in. None when incomplete.
    fn boxed(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> {
        self.confirm_identity()?;
        let mut page = vec![];
        let all = self.walk_all(Duration::from_secs(3), false, &mut |_, n, boxes| {
            if !n.toolbar { page.push((n, boxes.to_vec())); }
            page.len() < 9000
        })?;
        Ok(all.then_some(page))
    }

    /// Scroll the `nth` matching element into view via AT-SPI Component::ScrollTo.
    fn bring_into_view(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        self.confirm_identity()?;
        let bus = self.bus()?.clone();
        let place = self.place;
        let view = self.page.or_else(|| self.extents().ok());
        let (mut here, mut side) = (vec![], vec![]);
        self.walk_all(Duration::from_millis(1500), false, &mut |id, n, _| {
            if !want(&n) { return here.len() <= nth; }
            if let (Some(v), true) = (view, place != Place::Unknown) {
                if let Some(r) = bounds(&bus, id, place) {
                    if r[2] > 4. || r[3] > 4. {
                        if beside(r, v) { side.push(id.clone()) } else { here.push(id.clone()) }
                    }
                }
            } else if place == Place::Unknown {
                here.push(id.clone());
            }
            here.len() <= nth
        })?;
        let Some(id) = pick_nth(here, side, nth) else { return Ok(None) };
        // ATSPI_SCROLL_ANYWHERE = 0
        let scrolled = proxy(&bus, &id, COMPONENT)
            .and_then(|p| p.call::<_, _, bool>("ScrollTo", &(0u32,)).map_err(e))
            .unwrap_or(false);
        Ok(bring_outcome(scrolled, || {
            let mut last = None;
            for _ in 0..10 {
                let visible = if let (Some(v), true) = (view, place != Place::Unknown) {
                    let now = bounds(&bus, &id, place).filter(|&r| shown(r, v));
                    let settled = now.is_some() && now == last;
                    last = now;
                    settled
                } else {
                    proxy(&bus, &id, ACCESS).is_ok_and(|p| state(&p) & SHOWING != 0)
                };
                if visible { return true; }
                std::thread::sleep(Duration::from_millis(40));
            }
            false
        }))
    }
}
