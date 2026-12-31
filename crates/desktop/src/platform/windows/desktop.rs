use super::*;

use crate::{engine::session::Command as Choice, platform::menu::native as menus};

impl Native {
    pub(super) fn menu_items(&self) -> Option<Vec<(Choice,UIElement)>> {
        use menus::Part::*;
        let walker = self.ui().ok()?.get_control_view_walker().ok()?;
        menus::read(self.root().ok()?, |el| {
            let part = match el.get_control_type().ok()? {
                ControlType::Window | ControlType::Pane | ControlType::Group => Frame,
                ControlType::MenuBar => Bar,
                ControlType::Menu => Group,
                ControlType::MenuItem => {
                    let branch = el.get_pattern::<UIExpandCollapsePattern>().is_ok_and(|p| !matches!(p.get_state(), Ok(ExpandCollapseState::LeafNode)));
                    let on = matches!(el.get_pattern::<UITogglePattern>().and_then(|p| p.get_toggle_state()), Ok(ToggleState::On));
                    Entry(el.get_name().ok()?, el.is_enabled().unwrap_or(false), on, branch)
                }
                ControlType::Text | ControlType::Image => return Some((Decoration, vec![])),
                _ => return None,
            };
            let mut below = vec![];
            let mut next = walker.get_first_child(el).ok();
            while let Some(child) = next {
                if below.len() >= 1500 { return None; }
                next = walker.get_next_sibling(&child).ok();
                below.push(child);
            }
            Some((part,below))
        }, |el| unsafe { el.as_ref().CurrentAcceleratorKey().ok().map(|key| key.to_string()) })
    }
}

impl Desktop for Native {
    fn document_url(&self) -> Option<String> {
        if self.hwnd == 0 || !crate::platform::is_browser(&self.name) { return None; }
        let read_doc = |doc: &UIElement| -> Option<String> {
            if doc.is_offscreen().unwrap_or(true) { return None; }
            doc.get_pattern::<UIValuePattern>().ok()
                .and_then(|p| p.get_value().ok())
                .and_then(|v| crate::platform::clean_page_url(&v))
        };
        if let Some((hwnd, doc)) = self.doc.borrow().as_ref() {
            if *hwnd == self.hwnd {
                if let Some(url) = read_doc(doc) { return Some(url); }
            }
        }
        *self.doc.borrow_mut() = None;
        let ui = self.ui().ok()?;
        let root = self.root().ok()?;
        if let Ok(cond) = ui.create_property_condition(UIProperty::ControlType, (ControlType::Document as i32).into(), None) {
            if let Ok(docs) = root.find_all(uiautomation::types::TreeScope::Descendants, &cond) {
                for doc in docs {
                    if let Some(url) = read_doc(&doc) {
                        *self.doc.borrow_mut() = Some((self.hwnd, doc));
                        return Some(url);
                    }
                }
            }
        }
        let walker = ui.get_control_view_walker().ok()?;
        let mut queue = std::collections::VecDeque::from([(root, 0u8)]);
        let mut seen = 0usize;
        while let Some((el, depth)) = queue.pop_front() {
            seen += 1;
            if seen > 80 { break; }
            let kind = el.get_control_type().ok();
            if kind == Some(ControlType::Document) { continue; }
            if matches!(kind, Some(ControlType::Edit | ControlType::ComboBox)) {
                if el.is_offscreen().unwrap_or(true) { continue; }
                let focused = el.has_keyboard_focus().unwrap_or(true);
                if let Some(url) = el.get_pattern::<UIValuePattern>().ok()
                    .and_then(|p| p.get_value().ok())
                    .and_then(|v| crate::platform::address_bar_url(&v, focused))
                {
                    return Some(url);
                }
            }
            if depth >= 8 { continue; }
            let mut child = walker.get_first_child(&el).ok();
            while let Some(c) = child {
                child = walker.get_next_sibling(&c).ok();
                queue.push_back((c, depth + 1));
            }
        }
        None
    }
    fn gecko(&self) -> bool { self.gecko }
    fn in_front(&self) -> bool { (unsafe { GetForegroundWindow() }) == self.hwnd }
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
        click(&item)?;
        Ok(true)
    }
    fn portable_shell(&self) -> Option<crate::platform::portable::Shell> { Some(crate::platform::portable::Shell::Windows) }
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
        let hwnd = window_id.filter(|&id| id > 0).map(|id| id as isize).unwrap_or(self.hwnd);
        if hwnd == 0 || unsafe { IsWindow(hwnd) } == 0 { return WatchSample::Closed; }
        if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 { return WatchSample::Hidden; }
        let pid = owner(hwnd);
        if pid == 0 { return WatchSample::Closed; }
        let app_name = process(pid).ok()
            .and_then(|(_, p)| p.file_stem().and_then(|s| s.to_str()).map(str::to_owned))
            .unwrap_or_default();
        if crate::keep_out::rules().app(&app_name).is_err() {
            return WatchSample::Refused("Excluded apps are never watched.".into());
        }
        let title = window_title(hwnd);
        if crate::engine::session::place::private_words(&title) {
            return WatchSample::Refused("Private windows are never watched.".into());
        }
        let _px = PhysicalPixels::new();
        let mut r = Rect::default();
        if unsafe { GetWindowRect(hwnd, &mut r) } == 0 { return WatchSample::Hidden; }
        let (w, h) = (r.right.saturating_sub(r.left), r.bottom.saturating_sub(r.top));
        if w <= 0 || h <= 0 { return WatchSample::Hidden; }
        let mut data = vec![];
        if capture::pixels(hwnd, (w, h), &mut data).ok() != Some(true) || capture::black(&data) {
            return WatchSample::Hidden;
        }
        let Some(rgb) = Rgb::from_bgra(w as usize, h as usize, &data) else { return WatchSample::Hidden; };
        let Some(grey) = Grey::from_rgb(&rgb, WATCH_WIDTH) else { return WatchSample::Hidden; };
        WatchSample::Picture { id: hwnd as u64, grey, rect: Some([r.left as f64, r.top as f64, w as f64, h as f64]) }
    }
    fn watch_shot(&mut self, window_id: u64) -> Option<Shot> {
        let hwnd = window_id as isize;
        if hwnd == 0 || unsafe { IsWindow(hwnd) } == 0 || unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
            return None;
        }
        let pid = owner(hwnd);
        if pid == 0 { return None; }
        let app_name = process(pid).ok()
            .and_then(|(_, p)| p.file_stem().and_then(|s| s.to_str()).map(str::to_owned))
            .unwrap_or_default();
        if crate::keep_out::rules().app(&app_name).is_err() { return None; }
        if crate::engine::session::place::private_words(&window_title(hwnd)) { return None; }
        let _px = PhysicalPixels::new();
        let mut r = Rect::default();
        if unsafe { GetWindowRect(hwnd, &mut r) } == 0 { return None; }
        let (w, h) = (r.right.saturating_sub(r.left), r.bottom.saturating_sub(r.top));
        if w <= 0 || h <= 0 { return None; }
        let mut data = vec![];
        if capture::pixels(hwnd, (w, h), &mut data).ok() != Some(true) || capture::black(&data) { return None; }
        let rect = [r.left as f64, r.top as f64, w as f64, h as f64];
        let mut rgb = Rgb::from_bgra(w as usize, h as usize, &data)?;
        if hwnd == self.hwnd {
            mask(&mut rgb, rect, self.secure.rects(rect).ok()?);
        }
        rgb.fit(crate::agent::later::ASK_WIDTH).shot(rect, true).ok()
    }
    fn local_fact(&self, _fact: crate::platform::facts::Fact, _stop: &dyn Fn() -> bool) -> Option<String> { crate::platform::facts::answer(_fact, _stop) }
    fn files(&mut self, want: &crate::platform::files::Want, stop: &dyn Fn() -> bool) -> Vec<crate::platform::files::Found> { crate::platform::files::by_hand(want, stop) }
    fn resumes(&self, stop: &dyn Fn() -> bool) -> Vec<(std::path::PathBuf, String)> { crate::platform::resume::find_resumes(stop) }
    fn settings(&self, words: &str) -> Option<(String, bool)> { crate::platform::pages::pick(&crate::platform::pages::windows(), words) }
    fn arrange(&mut self, words: &str, gate: &dyn Gate, adjust: Option<(arrange::Placement, f64)>) -> Option<Result<(String, Option<arrange::Placement>)>> { arrange::run(self, words, gate, adjust) }
    fn show(&mut self, what: &str) -> Result<()> { show(what) }
    fn truncation(&self) -> Truncation { self.left_out }
    fn instance(&self) -> Result<Option<crate::platform::Identity>> { self.identity().map(Some) }
    fn rebind(&mut self) -> Result<()> {
        self.follow();
        self.rebind_window()
    }
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        let ui = api()?;
        let w = match app {
            Some(name) => find(&ui, name, false).ok_or_else(|| format!("{name} is not open. Use open first."))?,
            None => {
                let fg = unsafe { GetForegroundWindow() };
                let all = windows(&ui, false);
                let pick = all.iter().position(|w| w.hwnd == fg).unwrap_or(0);
                all.into_iter().nth(pick).ok_or("No app window is open")?
            }
        };
        crate::keep_out::rules().app(&w.name)?;
        self.take(ui, w);
        self.bind()
    }
    fn app(&self) -> String {
        if self.title.is_empty() || self.title == self.name { self.name.clone() } else { format!("{} — {}", self.name, self.title) }
    }
    fn open_apps(&self) -> Vec<String> {
        let Ok(ui) = api() else { return vec![] };
        let mut seen = Vec::new();
        for w in windows(&ui, false) {
            if !w.name.is_empty() && !seen.iter().any(|s: &String| s.eq_ignore_ascii_case(&w.name)) {
                seen.push(w.name);
            }
        }
        seen
    }
    fn open_windows(&self) -> Vec<(String, String)> {
        let Ok(ui) = api() else { return vec![] };
        windows(&ui, false).into_iter().map(|w| {
            let full = if w.title.is_empty() || w.title == w.name { w.name.clone() } else { format!("{} — {}", w.name, w.title) };
            (w.name, full)
        }).collect()
    }
    fn asks_password(&self) -> bool { self.secure.any() }
    fn file_field(&self, index: usize, path: bool) -> bool {
        use ::windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetDlgItem};
        if class(self.hwnd) != "#32770" { return false; }
        if !path {
            let Ok(button) = (unsafe { GetDlgItem(Some(HWND(self.hwnd as *mut _)), 1) }) else { return false };
            if !window_title(button.0 as isize).trim().trim_start_matches('&').eq_ignore_ascii_case("Save") { return false; }
        }
        self.element(Some(index)).is_ok_and(|e| {
            e.get_control_type().ok() == Some(ControlType::Edit) && (e.get_automation_id().is_ok_and(|a| a == "1148")
                || e.get_name().is_ok_and(|n| n.trim().trim_end_matches(':').eq_ignore_ascii_case("File name")))
        })
    }
    fn path_for_window(&mut self, path: &str, had: &std::collections::HashSet<String>, gate: &dyn Gate) -> Result<()> {
        crate::engine::session::enter_picker_path(self, path, had, gate, false, false)
    }
    fn open_behind(&mut self, url: &str, app: Option<&str>) -> Result<bool> { apps::open_behind(url, app).map(|_| true) }
    fn has_window(&self, app: &str) -> bool { api().ok().and_then(|ui| find(&ui, app, false)).is_some_and(|w| ordinary(&w)) }
    fn running(&self, name: &str) -> Option<String> {
        let ui = api().ok()?;
        find(&ui, name, true).map(|w| w.name)
    }
    fn quit(&mut self, name: &str, asked: &str, stop: &dyn Fn() -> bool) -> Result<bool> {
        const WM_CLOSE: u32 = 0x0010;
        let ui = api()?;
        let target = find(&ui, asked, true).filter(|w| w.name == name).ok_or("It is not open")?;
        crate::keep_out::rules().app(&target.name)?;
        let shared = target.exe.eq_ignore_ascii_case("explorer") || target.exe.eq_ignore_ascii_case("applicationframehost");
        let hwnds: Vec<isize> = if shared {
            vec![target.hwnd]
        } else {
            let mut list: Vec<isize> = windows(&ui, true).into_iter().filter(|w| w.pid == target.pid).map(|w| w.hwnd).collect();
            if list.is_empty() { list.push(target.hwnd); }
            list
        };
        let mut sent = false;
        for &hwnd in &hwnds {
            if owner(hwnd) == target.pid && unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) } != 0 {
                sent = true;
            }
        }
        if !sent { return Err("It did not take that".into()); }
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(2000) && !stop() {
            if shared {
                if unsafe { IsWindow(target.hwnd) } == 0 { return Ok(true); }
            } else if process(target.pid).is_err() {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        Ok(if shared { unsafe { IsWindow(target.hwnd) == 0 } } else { process(target.pid).is_err() || hwnds.iter().all(|&h| owner(h) != target.pid) })
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        self.confirm_identity()?;
        self.follow();
        let _px = PhysicalPixels::new();
        if let Some(t) = self.root()?.get_name().ok().map(|t| clean(&t)).filter(|t| !t.is_empty()) {
            self.title = t;
        }
        // A browser builds the tree of its page only once somebody asks, and that takes a moment:
        // the first answers are its bars alone.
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
        let _turn = crate::engine::acting_lock::focus(false)?;
        self.confirm_identity()?;
        let id = self.voice_field().ok_or("Typing unavailable")?;
        if !self.in_front() || field.is_some_and(|f| f != id) { return Err("Focus changed".into()); }
        if field.is_some() {
            for _ in 0..erase {
                if !self.in_front() || self.voice_field() != Some(id) { return Err("Focus changed".into()); }
                Keyboard::new().interval(0).send_keys("{BACKSPACE}").map_err(err)?;
            }
            if !words.is_empty() { letters(words)?; }
        }
        Ok(id)
    }
    fn evidence(&self, copy: bool) -> crate::engine::session::Evidence {
        // Only how often it changed, never what is in it.
        #[link(name = "user32")]
        extern "system" { fn GetClipboardSequenceNumber() -> u32; }
        let count = if copy { unsafe { GetClipboardSequenceNumber() } } else { 0 };
        crate::engine::session::Evidence { count: (count != 0).then_some(count as isize), ..Default::default() }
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
    fn select_everything(&mut self) -> bool {
        let Ok(_turn) = crate::engine::acting_lock::focus(false) else { return false };
        self.confirm_identity().is_ok() && self.in_front() && super::input::select_old_field(self.hwnd)
    }
    fn text_format(&mut self, field: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<crate::engine::session::TextFormat> {
        self.confirm_identity()?;
        self.format_at(field, range)
    }
    fn replace_selection(&mut self, field: &crate::engine::session::FocusedText, with: &str, method: crate::engine::session::Replacement) -> Result<bool> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        self.confirm_identity()?;
        if self.focused_text_state().as_ref() != Some(field) {
            return Err("Selection changed.".into());
        }
        match method {
            crate::engine::session::Replacement::Dictation => {
                if !self.in_front() || field.secure { return Err("Focus changed".into()); }
                if with.is_empty() {
                    if !field.range.is_empty() { Keyboard::new().interval(0).send_keys("{DELETE}").map_err(err)?; }
                } else { letters(with)?; }
                Ok(true)
            }
            crate::engine::session::Replacement::Typing if !with.contains(char::is_control) => {
                self.front()?;
                if self.focused_text_state().as_ref() != Some(field) {
                    return Err("Selection changed.".into());
                }
                if with.is_empty() {
                    if !field.range.is_empty() {
                        Keyboard::new().interval(0).send_keys("{DELETE}").map_err(err)?;
                    }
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
        if !self.replace_selection(&selected, with, crate::engine::session::Replacement::Typing)? {
            return Err("Could not replace selection".into());
        }
        Ok(())
    }
    fn adjust(&mut self, index: usize, to: f64) -> Result<()> {
        self.confirm_identity()?;
        self.element(Some(index))?.get_pattern::<UIRangeValuePattern>().and_then(|p| p.set_value(to)).map_err(err)
    }
    fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        self.confirm_identity()?;
        match op {
            Op::Click => click(self.element(index)?),
            Op::Focus => { let _turn = crate::engine::acting_lock::focus(false)?; self.confirm_identity()?; self.element(index)?.set_focus().map_err(err) },
            Op::Fill(text) => {
                let el = self.element(index)?;
                if let Ok(p) = el.get_pattern::<UIValuePattern>() {
                    if p.is_readonly().ok() == Some(false) && p.set_value(text).is_ok() {
                        return Ok(());
                    }
                }
                let _turn = crate::engine::acting_lock::focus(false)?;
                self.confirm_identity()?;
                // Rich editors without a writable Value: focus, select all, type.
                el.set_focus().map_err(err)?;
                self.front()?;
                Keyboard::new().interval(0).send_keys(if text.is_empty() { "{ctrl}(a){DELETE}" } else { "{ctrl}(a)" }).map_err(err)?;
                self.type_text(text)
            }
            Op::Type(text) => {
                let _turn = crate::engine::acting_lock::focus(false)?;
                self.confirm_identity()?;
                if let Some(i) = index {
                    let el = self.element(Some(i))?;
                    // Only an empty field has a known insertion point without focus.
                    if !text.contains(['\n','\r']) && el.is_password().ok() == Some(false) {
                        if let Ok(p) = el.get_pattern::<UIValuePattern>() {
                            if p.is_readonly().ok() == Some(false) && p.get_value().is_ok_and(|v| v.is_empty()) {
                                return p.set_value(text).map_err(err);
                            }
                        }
                    }
                    el.set_focus().map_err(err)?;
                }
                self.front()?;
                self.type_text(text)
            }
            Op::Key(k) => {
                let _turn = crate::engine::acting_lock::focus(false)?;
                self.confirm_identity()?;
                let expr = chord(k)?;
                if let Some(i) = index {
                    self.element(Some(i))?.set_focus().map_err(err)?;
                }
                self.front()?;
                Keyboard::new().interval(0).send_keys(&expr).map_err(err)
            }
            Op::Scroll(pages) => {
                // Half a page is a few lines.
                let half = pages.abs() == crate::engine::session::HALF;
                let times = if half { 8 } else { pages.unsigned_abs().max(1) };
                let amount = match (*pages > 0, half) { (true, false) => ScrollAmount::LargeIncrement, (false, false) => ScrollAmount::LargeDecrement, (true, true) => ScrollAmount::SmallIncrement, (false, true) => ScrollAmount::SmallDecrement };
                // The element itself, then its ancestors, then the window.
                let walker = self.ui()?.get_control_view_walker().map_err(err)?;
                let mut at = match index {
                    Some(i) => Some(self.element(Some(i))?.clone()),
                    None => self.ui()?.get_focused_element().ok().filter(|e| e.get_process_id().ok() == Some(self.pid)),
                };
                for _ in 0..12 {
                    let Some(el) = at else { break };
                    // A box that only goes sideways, or shows all it has, refuses: the next one around it.
                    if let Some(p) = scrolls(&el) {
                        for _ in 0..times {
                            p.scroll(ScrollAmount::NoAmount, amount).map_err(err)?;
                        }
                        return Ok(());
                    }
                    at = walker.get_parent(&el).ok();
                }
                if let Some(p) = self.root().ok().and_then(|r| scrolls(&r)) {
                    return p.scroll(ScrollAmount::NoAmount, amount).map_err(err);
                }
                let _turn = crate::engine::acting_lock::focus(false)?;
                self.confirm_identity()?;
                self.front()?;
                let key = if *pages > 0 { 0x22 } else { 0x21 };
                for _ in 0..if half { 1 } else { times } {
                    self.front()?;
                    one_key(key, 0, 1)?; // Extended navigation key.
                    one_key(key, 0, 3)?;
                }
                Ok(())
            }
        }
    }
    fn open(&mut self, name: &str) -> Result<()> {
        let ui = api()?;
        if let Some(w) = find(&ui, name, true) {
            crate::keep_out::rules().app(&w.name)?;
            let _turn = crate::engine::acting_lock::focus(false)?;
            unsafe {
                if IsIconic(w.hwnd) != 0 {
                    ShowWindowAsync(w.hwnd, 9); // SW_RESTORE, without waiting for an app that hangs
                    for _ in 0..50 {
                        if IsIconic(w.hwnd) == 0 { break; }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                // With a dialog open, it is the dialog that takes the keys.
                let top = GetLastActivePopup(w.hwnd);
                SetForegroundWindow(if top == 0 { w.hwnd } else { top });
            }
            self.take(ui, w);
            return self.bind();
        }
        launch(name)?;
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(250));
            if let Some(w) = find(&ui, name, false) {
                crate::keep_out::rules().app(&w.name)?;
                self.take(ui, w);
                return self.bind();
            }
        }
        Err(format!("Started {name}, but no window appeared"))
    }
    fn user_idle(&self) -> Option<Duration> {
        let mut info = LastInput { size: std::mem::size_of::<LastInput>() as u32, time: 0 };
        if unsafe { GetLastInputInfo(&mut info) } == 0 {
            return None;
        }
        Some(Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(info.time) as u64))
    }
    fn sees(&mut self) -> bool { crate::capture::ocr::available() }
    fn pictured(&mut self) -> bool { true }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        let (img, rect) = self.frame(full)?;
        img.shot(rect, full)
    }
    fn capture_rgb(&mut self) -> Result<(Rgb, [f64; 4])> {
        self.frame(true)
    }
    fn held_key(&mut self, key: &str, down: bool) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        if down { self.confirm_identity()?; self.front()?; }
        let vk = match key {
            "shift" => 0x10, "ctrl" | "cmd" => 0x11, "alt" => 0x12, "meta" => 0x5b,
            _ => return Err("Unsupported modifier".into()),
        };
        let input = Input { kind: 1, data: InputData { keyboard: KeyboardInput {
            vk, scan: 0, flags: if down { 0 } else { 2 }, time: 0, extra: 0,
        }}};
        if unsafe { SendInput(1, &input, std::mem::size_of::<Input>() as i32) } != 1 {
            return Err("Windows refused keyboard input".into());
        }
        Ok(())
    }
    fn held_mouse(&mut self, at: Option<Point>) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        let Some((x,y)) = at else { return mouse(4) };
        self.confirm_identity()?;
        let _px = PhysicalPixels::new();
        let p = Pt { x: x.round() as i32, y: y.round() as i32 };
        let [l, t, w, h] = self.geometry().ok_or("The window closed. Observe again.")?;
        if x < l || y < t || x >= l + w || y >= t + h { return Err("That point is outside the window".into()); }
        crate::platform::check_pointer(Mouse::Down, || covered_by(self.hwnd, self.pid, p), || raise_for_pointer(self.hwnd, self.pid))?;
        let mut actual = Pt::default();
        unsafe {
            if SetCursorPos(p.x,p.y) == 0 || GetCursorPos(&mut actual) == 0 || actual.x != p.x || actual.y != p.y {
                return Err("Cannot reach the attached window".into());
            }
        }
        crate::platform::check_pointer(Mouse::Drag, || covered_by(self.hwnd, self.pid, actual), || {})?;
        self.confirm_identity()?;
        mouse(2)
    }
    fn gesture(&mut self, kind: Gesture, from: Point, to: Option<Point>, gate: &dyn Gate) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        self.confirm_identity()?;
        self.root()?;
        let _px = PhysicalPixels::new();
        let mut back = Pt::default();
        if unsafe { GetCursorPos(&mut back) } == 0 {
            return Err("Cannot save pointer position".into());
        }
        let move_to = |x, y| {
            let mut actual = Pt::default();
            if unsafe { SetCursorPos(x, y) } == 0 || unsafe { GetCursorPos(&mut actual) } == 0
                || actual.x != x || actual.y != y {
                return Err("Cannot move pointer".into());
            }
            Ok(())
        };
        let bounds = self.geometry().ok_or("The window closed. Observe again.")?;
        let point = |(x, y): Point| Pt { x: x.round() as i32, y: y.round() as i32 };
        pointer(kind, from, to, gate, |(x, y)| {
            if x >= bounds[0] && y >= bounds[1] && x < bounds[0] + bounds[2] && y < bounds[1] + bounds[3] { Ok(()) }
            else { Err("That point is outside the window".into()) }
        }, |event, at, _| {
            crate::platform::check_pointer(event, || covered_by(self.hwnd, self.pid, point(at)), || raise_for_pointer(self.hwnd, self.pid))?;
            if event == Mouse::Down {
                if let Some(end) = to {
                    crate::platform::check_pointer(Mouse::Drag, || covered_by(self.hwnd, self.pid, point(end)), || {})?;
                }
                self.confirm_identity()?;
            }
            match event {
                Mouse::Move | Mouse::Drag => move_to(point(at).x, point(at).y),
                Mouse::Down if kind == Gesture::RightClick => mouse(8),
                Mouse::Up if kind == Gesture::RightClick => mouse(16),
                Mouse::Down => mouse(2),
                Mouse::Up => mouse(4),
            }
        }, || move_to(back.x, back.y))
    }
    fn own_mouse(&self) -> Option<bool> { Some(false) }
    fn own_drag(&self) -> bool { false }
    fn own_gestures(&self) -> bool { false }
    fn click_at(&mut self, x: f64, y: f64, borrow: bool) -> Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        self.confirm_identity()?;
        self.root()?;
        let _px = PhysicalPixels::new();
        let p = Pt { x: x.round() as i32, y: y.round() as i32 };
        let [l, t, w, h] = self.geometry().ok_or("The window closed. Observe again.")?;
        if x < l || y < t || x >= l + w || y >= t + h { return Err("That point is outside the window".into()); }
        crate::platform::check_pointer(if borrow { Mouse::Down } else { Mouse::Drag },
            || covered_by(self.hwnd, self.pid, p), || raise_for_pointer(self.hwnd, self.pid))?;
        let target = unsafe { WindowFromPoint(p) };
        if owner(target) != self.pid || unsafe { GetAncestor(target, 2) } != self.hwnd {
            return Err(crate::platform::covered(&covered_by(self.hwnd, self.pid, p).unwrap_or_default()));
        }
        if !borrow {
            // Window messages reach the app without touching the pointer.
            let mut c = p;
            unsafe { ScreenToClient(target, &mut c) };
            let lp = ((c.y as isize & 0xFFFF) << 16) | (c.x as isize & 0xFFFF);
            let post = |message, button| match unsafe { PostMessageW(target, message, button, lp) } {
                0 if std::io::Error::last_os_error().raw_os_error() == Some(5) => // ERROR_ACCESS_DENIED
                    Err(format!("{} runs as administrator, so Windows lets no other app click in it", self.name)),
                0 => Err("Windows refused the click".into()),
                _ => Ok(()),
            };
            post(0x0200, 0)?; // WM_MOUSEMOVE
            post(0x0201, 1)?; // WM_LBUTTONDOWN, MK_LBUTTON
            std::thread::sleep(Duration::from_millis(30));
            return post(0x0202, 0); // WM_LBUTTONUP
        }
        let mut back = Pt::default();
        let saved = unsafe { GetCursorPos(&mut back) } != 0;
        unsafe { SetCursorPos(p.x, p.y) };
        std::thread::sleep(Duration::from_millis(15));
        let down = mouse(0x0002); // LEFTDOWN
        std::thread::sleep(Duration::from_millis(30));
        let up = mouse(0x0004); // LEFTUP
        std::thread::sleep(Duration::from_millis(20));
        if saved {
            unsafe { SetCursorPos(back.x, back.y) };
        }
        down.and(up)
    }
    fn hit(&mut self, x: f64, y: f64) -> Option<Node> {
        let _px = PhysicalPixels::new();
        let p = Pt { x: x.round() as i32, y: y.round() as i32 };
        // By the window and not by the element: what is in a Store app belongs to a second process.
        if owner(unsafe { WindowFromPoint(p) }) != self.pid {
            return None;
        }
        let ui = self.ui().ok()?;
        let walker = ui.get_control_view_walker().ok()?;
        let mut el = ui.element_from_point(uiautomation::types::Point::new(p.x, p.y)).ok()?;
        let mut names: Vec<String> = vec![];
        for _ in 0..4 {
            let kind = el.get_control_type().map(simple_role).unwrap_or("");
            let name = el.get_name().unwrap_or_default();
            if !name.trim().is_empty() && !names.contains(&name) {
                names.push(crate::engine::session::clip(&name, 120));
            }
            if !matches!(kind, "" | "text" | "image") {
                return Some(Node::new("", kind, &names.join(" "), ""));
            }
            el = walker.get_parent(&el).ok()?;
        }
        (!names.is_empty()).then(|| Node::new("", "text", &names.join(" "), ""))
    }
}

/// What can go up and down.
fn scrolls(el: &UIElement) -> Option<UIScrollPattern> {
    el.get_pattern::<UIScrollPattern>().ok().filter(|p| p.is_vertically_scrollable().unwrap_or(false))
}

impl Native {
    /// One key at a time, at a quick person's pace.
    fn type_text(&self, text: &str) -> Result<()> {
        let text = text.replace("\r\n", "\n");
        let (all, mut breaks) = (text.matches('\n').count(), 0);
        for (key, gap) in crate::platform::rhythm::beats(&text) {
            if crate::ui::show::stopped() { return Err("Stopped".into()); }
            // Keys go to whatever is in front, and that can change while a long text goes in.
            if unsafe { GetForegroundWindow() } != self.hwnd {
                return Err(format!("Another window came in front of {} before all of the text was typed. Observe again.", self.title));
            }
            match key.as_str() {
                "\n" => {
                    breaks += 1;
                    let last = breaks == all && text.ends_with('\n');
                    Keyboard::new().interval(0).send_keys(if self.soft && !last { "{shift}({enter})" } else { "{enter}" }).map_err(err)?
                }
                "\t" => Keyboard::new().interval(0).send_keys("{tab}").map_err(err)?,
                _ => letters(&key)?,
            }
            std::thread::sleep(gap);
        }
        Ok(())
    }
}
