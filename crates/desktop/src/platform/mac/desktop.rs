use super::*;
use crate::engine::session::{FocusedText, Replacement, TextFormat};

impl Desktop for Native {
    fn until_change(&mut self, d: Duration, gate: &dyn Gate) -> Result<()> { self.wait_for_change(d, gate) }
    fn document_url(&self) -> Option<String> { self.window()?.string("AXDocument") }
    fn landmarks(&self, area: crate::engine::session::Area) -> Result<Vec<Node>> { landmarks::read(self, area) }
    fn exposed(&self, at: Point) -> bool { landmarks::exposed(self, at) }
    fn can_play(&self) -> bool { true }
    fn hands(&mut self) -> Result<Box<dyn crate::engine::session::Hands>> { Ok(Box::new(self.quick()?)) }
    fn default_browser(&self) -> Option<String> { default_browser_os() }
    fn local_fact(&self, _fact: crate::platform::facts::Fact, _stop: &dyn Fn() -> bool) -> Option<String> { crate::platform::facts::answer(_fact, _stop) }
    fn files(&mut self, want: &crate::platform::files::Want, stop: &dyn Fn() -> bool) -> Vec<crate::platform::files::Found> { files::find(want, stop) }
    fn opens_with(&self, path: &std::path::Path) -> Option<String> { apps::app_for(path) }
    fn has_window(&self, app: &str) -> bool { arrange::has_window(app) }
    fn open_behind(&mut self, url: &str, app: Option<&str>) -> Result<bool> { apps::open_behind(url, app).map(|_| true) }
    fn arrange(&mut self, words: &str, gate: &dyn Gate, adjust: Option<(arrange::Placement, f64)>) -> Option<Result<(String, Option<arrange::Placement>)>> { arrange::run(self, words, gate, adjust) }
    fn open_apps(&self) -> Vec<String> {
        let mut seen = Vec::new();
        for w in window_list() {
            if w.layer == 0 && w.pid != std::process::id() as i32 && w.rect[2] > 0. && w.rect[3] > 0.
                && !w.name.is_empty() && !seen.iter().any(|s: &String| s.eq_ignore_ascii_case(&w.name))
            {
                seen.push(w.name);
            }
        }
        seen
    }
    fn person_busy(&self) -> bool {
        if unsafe { CGEventSourceButtonState(1, 0) } { return true; }
        [1, 3, 6, 7, 10].into_iter()
            .map(|kind| unsafe { CGEventSourceSecondsSinceLastEventType(1, kind) })
            .filter(|s| s.is_finite() && *s >= 0.)
            .any(|s| s < 0.5)
    }
    fn watch_window(&mut self, window_id: Option<u64>) -> crate::agent::later::WatchSample {
        use crate::agent::later::{Grey, WatchSample, WATCH_WIDTH};
        let list = window_list();
        if list.iter().any(|w| w.layer > 0 && matches!(w.name.as_str(), "loginwindow" | "ScreenSaverEngine")) {
            return WatchSample::Locked;
        }
        let (pid, number, name, title, rect) = match window_id.filter(|&id| id > 0) {
            Some(id) => match list.iter().find(|w| w.number == id as u32) {
                Some(w) => (w.pid, w.number, w.name.clone(), w.title.clone(), w.rect),
                None => {
                    // Option 1 is on-screen only; check full list (16) before saying Closed.
                    if windows_of(16).iter().any(|w| w.number == id as u32) {
                        return WatchSample::Hidden;
                    }
                    return WatchSample::Closed;
                }
            },
            None => {
                let Some(w) = self.front_window() else { return WatchSample::Closed };
                (w.pid, w.number, w.name, w.title, w.rect)
            }
        };
        if crate::keep_out::rules().app(&name).is_err() {
            return WatchSample::Refused("Excluded apps are never watched.".into());
        }
        if crate::engine::session::place::private_words(&title) {
            return WatchSample::Refused("Private windows are never watched.".into());
        }
        // This small picture never leaves the computer. Password fields are blacked out in the one for the model.
        if tree::watched(pid, rect, &title).iter().filter_map(|w| w.string("AXDocument")).any(|u| crate::keep_out::rules().url(&u).is_err()) {
            return WatchSample::Refused("Excluded sites are never watched.".into());
        }
        let Some(rgb) = capture::window_part(number, false, [0., 0., 1., 1.], WATCH_WIDTH) else {
            return WatchSample::Hidden;
        };
        let Some(grey) = Grey::from_rgb(&rgb, WATCH_WIDTH) else {
            return WatchSample::Hidden;
        };
        WatchSample::Picture { id: number as u64, grey, rect: Some(rect) }
    }
    fn watch_shot(&mut self, window_id: u64) -> Option<crate::capture::shot::Shot> {
        let list = window_list();
        if list.iter().any(|w| w.layer > 0 && matches!(w.name.as_str(), "loginwindow" | "ScreenSaverEngine")) {
            return None;
        }
        let w = list.iter().find(|w| w.number == window_id as u32)?;
        if crate::keep_out::rules().app(&w.name).is_err() { return None; }
        if crate::engine::session::place::private_words(&w.title) { return None; }
        // Pages of some browsers show their fields only once they were asked to. Nothing comes to the front.
        if self.pid != w.pid { let _ = self.bind_pid(w.pid, w.name.clone(), false); }
        let fields = tree::secret_fields(w.pid, w.rect, &w.title)?;
        let mut rgb = capture::window_part(w.number, false, [0., 0., 1., 1.], crate::agent::later::ASK_WIDTH)?;
        mask(&mut rgb, w.rect, &fields);
        rgb.shot(w.rect, true).ok()
    }
    fn settings(&self, words: &str) -> Option<(String, bool)> { settings::find(words) }
    fn show(&mut self, what: &str) -> Result<()> { apps::show(what) }
    fn allow_folders(&self) -> Option<Box<dyn std::any::Any>> { Some(Box::new(install::Folders::new())) }
    fn let_in(&mut self, app: &str) -> bool { install::let_in(app) }
    fn resumes(&self, stop: &dyn Fn() -> bool) -> Vec<(std::path::PathBuf, String)> { let all = resume::find(stop); all.into_iter().enumerate().map(|(i, p)| { let t = if i == 0 { resume::text(&p, stop) } else { String::new() }; (p, t) }).collect() }
    fn path_for_window(&mut self, path: &str, had: &std::collections::HashSet<String>, gate: &dyn Gate) -> Result<()> { self.give_path(path, had, gate) }
    fn asks_password(&self) -> bool { self.secure.any() }
    fn file_field(&self, index: usize, path: bool) -> bool {
        self.handles.get(index).is_some_and(|(e, _)| e.string("AXIdentifier").as_deref() == Some(if path { "PathTextField" } else { "saveAsNameTextField" }))
    }
    fn save_folder(&mut self, folder: &str, gate: &dyn Gate) -> Result<bool> { self.go_to_folder(folder, gate).map(|_| true) }
    fn install(&mut self, file: &std::path::Path, stop: &dyn Fn() -> bool) -> Result<Option<crate::platform::files::Installed>> { install::install(file, std::path::Path::new("/Applications"), stop) }
    fn command_line(&mut self, job: &crate::engine::shell::Job, stop: &dyn Fn() -> bool) -> Result<crate::platform::command::Ran> {
        shell::run(job, &crate::platform::folder_path("Home").ok_or("There is no home folder")?, stop)
    }
    fn instance(&self) -> Result<Option<crate::platform::Identity>> { self.identity().map(Some) }
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        doctor()?;
        if let Some(name) = app {
            let (pid, owner) = Self::find_app(name).or_else(|| resolve_app(name).and_then(|r| Self::find_app(&r))).ok_or_else(|| format!("{name} is not open. Use open first."))?;
            return self.attach_pid(pid, owner);
        }
        if let Some(pid) = std::env::var("OPENFALL_BROWSER_PID").ok().and_then(|p| p.parse::<i32>().ok()).filter(|p| *p > 0) {
            return self.bind_pid(pid, String::new(), false);
        }
        let (pid, name) = Self::in_use().ok_or("No app window to work in. Open an app first.")?;
        self.bind_pid(pid, name, false)
    }
    fn moved_on(&self) -> bool {
        if frontmost() != Some(self.pid) && Self::in_use().is_some_and(|(pid, _)| pid != self.pid) { return true; }
        // The same app, with another window or another page in it.
        self.window().and_then(|w| w.string("AXTitle")).is_some_and(|title| title != self.window)
    }
    fn app(&self) -> String {
        if self.window.is_empty() {
            self.name.clone()
        } else {
            format!("{} — {}", self.name, self.window)
        }
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        self.read_tree()
    }
    fn every(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> {
        self.search(want, most)
    }
    fn boxes(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> {
        self.boxed()
    }
    fn bring(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        self.show(want, nth)
    }
    fn truncation(&self) -> Truncation {
        self.trunc
    }
    fn rebind(&mut self) -> Result<()> {
        self.rebind_window()
    }
    fn pointer_position(&self) -> Option<Point> { Some(glide::here()) }
    fn reveal_command(&mut self, path: &[String]) -> Option<[f64; 4]> { self.reveal_title(path) }
    fn evidence(&self, copy: bool) -> crate::engine::session::Evidence {
        let mut proof = crate::engine::session::Evidence::default();
        if copy { proof.count = pasteboard_count(); }
        else if let Some(window) = self.window() {
            proof.window = Some(unsafe { CFHash(window.0.as_CFTypeRef()) });
            proof.edited = window.get("AXEdited").and_then(|v| v.downcast::<CFBoolean>()).map(bool::from);
            proof.file = document_time(&window);
        }
        proof
    }
    fn commands(&mut self, fresh: bool) -> Option<Vec<crate::engine::session::Command>> { self.choices(fresh) }
    fn command(&mut self, path: &[String]) -> Result<bool> { self.choose(path) }
    fn focused_text(&mut self) -> Option<crate::engine::session::FocusedText> {
        self.confirm_identity().ok()?;
        self.focused_text_state()
    }
    fn set_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> {
        let _turn = self.guard(input::Input::Keyboard)?;
        self.select_range(before, range, None)
    }
    fn text_format(&mut self, field: &FocusedText, range: std::ops::Range<usize>) -> Result<TextFormat> {
        if self.focused_text().as_ref() != Some(field) { return Err("Focus moved.".into()); }
        let el = self.cursor_in().ok_or("Focus moved.")?;
        if unsafe { CFHash(el.0.as_CFTypeRef()) } != field.field { return Err("Focus moved.".into()); }
        el.format_at(&field.text, range)
    }
    fn replace_selection(&mut self, field: &FocusedText, with: &str, method: Replacement) -> Result<bool> {
        let _turn = self.guard(input::Input::Keyboard)?;
        let el = self.cursor_in().ok_or("Focus moved.")?;
        if self.focused_text_state().as_ref() != Some(field) || unsafe { CFHash(el.0.as_CFTypeRef()) } != field.field {
            return Err("Selection changed.".into());
        }
        match method {
            Replacement::Selected => {
                if !el.settable("AXSelectedText") { return Ok(false); }
                Ok(el.set("AXSelectedText", &CFString::new(with).as_CFType()) == 0)
            }
            Replacement::Typing if !with.is_empty() && !with.contains(char::is_control) => {
                self.type_text(with)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
    fn replace_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: &str) -> Result<()> {
        let _turn = self.guard(input::Input::Keyboard)?;
        self.select_range(before, range, Some(with))
    }
    fn adjust(&mut self, index: usize, to: f64) -> Result<()> {
        let _turn = self.guard(input::Input::Target)?;
        let el = &self.handles.get(index).ok_or("Control missing")?.0;
        let now = || el.get("AXValue").and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_f64());
        // The app may take a moment to move it.
        let after = |was: f64, most: u64| {
            let begun = Instant::now();
            loop {
                let v = now().unwrap_or(was);
                if v != was || begun.elapsed() > Duration::from_millis(most) { return v; }
                thread::sleep(Duration::from_millis(8));
            }
        };
        let was = now().ok_or("This control tells no number")?;
        let mut at = was;
        if el.settable("AXValue") && el.set("AXValue", &CFNumber::from(to).as_CFType()) == 0 { at = after(was, 200); }
        // One step after the other, as far as each brings it closer.
        for _ in 0..400 {
            if (at - to).abs() < 1e-9 { break; }
            if crate::ui::show::stopped() { return Err("Stopped".into()); }
            if el.act(if to > at { "AXIncrement" } else { "AXDecrement" }) != 0 { break; }
            let next = after(at, 120);
            if (next - to).abs() >= (at - to).abs() { at = next; break; }
            at = next;
        }
        if at != was { Ok(()) } else { Err("The control does not take a number".into()) }
    }
    fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        let _turn = self.guard(match op {
            Op::Type(_) | Op::Key(_) => input::Input::Keyboard,
            _ => input::Input::Target,
        })?;
        if self.app.as_ref().and_then(Element::pid) != Some(self.pid) {
            return Err("The app quit".into());
        }
        let target = match index {
            Some(i) => Some(self.handles.get(i).ok_or("Control missing")?),
            None => None,
        };
        match (op, target) {
            (Op::Click, Some((el, web))) => {
                let (el, web) = (el.clone(), *web);
                // What a page calls a plain box may answer to a real press only. And a browser that has not
                // built all of it for others to use says yes to a press it does not offer, and does nothing.
                if let Some([x, y, w, h]) = el.rect().filter(|_| el.string("AXRole").as_deref() == Some("AXGroup") || web && !el.writes() && !el.presses()) {
                    if self.click_at(x + w / 2., y + h / 2., false).is_ok() { return Ok(()); }
                }
                let (writes, had) = if el.writes() { (true, self.cursor_in()) } else { (false, None) };
                if el.act("AXPress") == 0 {
                    // Browsers say yes to that on a text field too, and leave the cursor where it was.
                    if writes { self.cursor_into(&el, had); }
                    return Ok(());
                }
                // Rows and cells select instead of press.
                if el.set("AXSelected", &CFBoolean::true_value().as_CFType()) == 0 {
                    return Ok(());
                }
                if el.act("AXPick") == 0 || el.act("AXConfirm") == 0 {
                    return Ok(());
                }
                // A text field that takes no press: clicking it means putting the cursor there.
                if el.set("AXFocused", &CFBoolean::true_value().as_CFType()) == 0 {
                    return Ok(());
                }
                Err("The control refused the press".into())
            }
            (Op::Fill(t), Some((el, web))) => {
                if !web {
                    // All at once, and nothing can autocorrect it. For someone who wants to follow it,
                    // the text grows as if typed, and the last write is still the whole text.
                    let (began, mut so_far) = (Instant::now(), String::new());
                    let mut works = true;
                    for (key, gap) in if crate::platform::rhythm::slow() { crate::platform::rhythm::beats(t) } else { vec![] } {
                        self.may_type(began)?;
                        so_far.push_str(&key);
                        works = el.set("AXValue", &CFString::new(&so_far).as_CFType()) == 0;
                        if !works { break; }
                        thread::sleep(gap);
                    }
                    if works && (so_far == *t || el.set("AXValue", &CFString::new(t).as_CFType()) == 0) {
                        return Ok(());
                    }
                }
                // Web fields: real keystrokes so the page's scripts see the change.
                self.focus(el);
                // One for numbers tells no text and no selection.
                if el.string("AXRole").as_deref() == Some("AXIncrementor") {
                    self.press_chord("cmd+a")?;
                    thread::sleep(Duration::from_millis(30));
                    if t.is_empty() { self.post_key(51, 0)?; } else { self.type_text(t)?; }
                    return Ok(());
                }
                if !t.is_empty() && el.get("AXValue").is_some() && el.string("AXValue").is_none_or(|v| v.trim().is_empty()) {
                    self.mark(el, true);
                    return self.type_text(t);
                }
                self.select_text(el)?;
                if t.is_empty() {
                    self.post_key(51, 0)?;
                } else {
                    self.type_text(t)?;
                }
                Ok(())
            }
            (Op::Focus, Some((el, _))) => {
                if el.set("AXFocused", &CFBoolean::true_value().as_CFType()) == 0 {
                    Ok(())
                } else {
                    Err("Cannot focus that control".into())
                }
            }
            (Op::Type(t), target) => {
                if let Some((el, web)) = target {
                    self.focus(el);
                    if *web && frontmost() != Some(self.pid) { self.mark(el, false); }
                }
                self.type_text(t)
            }
            (Op::Key(k), _) => self.chord(k),
            (Op::Scroll(pages), target) => {
                let win = self.still_window().ok_or("Nothing to scroll")?;
                let middle = |el: &Element| el.rect().map(|[x, y, w, h]| CGPoint { x: x + w / 2., y: y + h / 2. });
                // Scrolling over something out of view reaches nothing: use the window.
                let at = target.and_then(|(el, _)| middle(el)).filter(|p| contains(&win.rect, p.x, p.y))
                    .or_else(|| middle(&self.window()?)).ok_or("Nothing to scroll")?;
                // The wheel turns whatever our own pointer is over.
                let front = frontmost() == Some(self.pid);
                self.own_mouse_event(5, at, &win, front, 0)?;
                thread::sleep(Duration::from_millis(12));
                for turn in rules::turns(crate::engine::session::pages(*pages).abs()) {
                    if crate::ui::show::stopped() { return Err("Stopped".into()); }
                    unsafe {
                        let ev = CGEventCreateScrollWheelEvent(ptr::null(), 0, 1, if *pages > 0 { -turn } else { turn });
                        if ev.is_null() {
                            return Err("Scroll failed".into());
                        }
                        CGEventSetLocation(ev, at);
                        CGEventSetFlags(ev, self.modifiers);
                        let sent = self.to_window(ev, at, &win);
                        CFRelease(ev);
                        sent?;
                    }
                    thread::sleep(Duration::from_millis(11));
                }
                Ok(())
            }
            _ => Err("That step needs a target".into()),
        }
    }
    fn open(&mut self, name: &str) -> Result<()> {
        if let Some((pid, owner)) = apps::running(name, false) { return self.go_to(pid, owner); }
        let resolved = resolve_name(name)?;
        let name = resolved.as_str();
        crate::keep_out::rules().app(name)?;
        let background = crate::engine::acting_lock::shared();
        let args = if background { vec!["-g", "-a", name] } else { vec!["-a", name] };
        let status = Command::new("/usr/bin/open")
            .args(&args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            // Open already, though it cannot be started from here.
            let (pid, owner) = apps::running(name, true).ok_or_else(|| format!("{name:?} could not be opened"))?;
            return self.go_to(pid, owner);
        }
        let start = Instant::now();
        let end = start + Duration::from_secs(8);
        let mut reopened = false;
        while Instant::now() < end {
            // Running with every window closed (common for browsers): a second open is a
            // "reopen", which makes the app show a new window.
            if !reopened && start.elapsed() > Duration::from_millis(700) {
                reopened = true;
                let _ = Command::new("/usr/bin/open").args(&args)
                    .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
            }
            if let Some((pid, owner)) = Self::find_app(name) {
                if self.attach_pid(pid, owner).is_ok() {
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(60));
        }
        Err(format!("{name} opened but showed no window"))
    }
    fn came_up(&self, since: std::time::SystemTime) -> Option<(String, bool)> { apps::came_up(self.pid, since) }
    fn leave(&mut self, since: std::time::SystemTime) -> bool { !excluded().contains(&self.pid) && apps::leave(self.pid, since) }
    fn running(&self, name: &str) -> Option<String> { apps::open_now(name).map(|(_, name)| name) }
    fn quit(&mut self, name: &str, _: &str, stop: &dyn Fn() -> bool) -> Result<bool> {
        let (pid, owner) = apps::open_now(name).filter(|(pid, _)| !excluded().contains(pid)).ok_or("It is not open")?;
        crate::keep_out::rules().app(&owner)?;
        apps::end(pid, Duration::from_millis(2000), stop)
    }
    fn user_idle(&self) -> Option<Duration> {
        // Openfall has a mouse of its own, so moving, scrolling or working in another app is no
        // reason to stop. Pressing a button or a key in the very app it works in is.
        if frontmost() != Some(self.pid) { return None; }
        [1, 3, 10].into_iter().map(|kind| unsafe { CGEventSourceSecondsSinceLastEventType(1, kind) })
            .filter(|s| s.is_finite() && *s >= 0.).min_by(f64::total_cmp).map(Duration::from_secs_f64)
    }
    fn sees(&mut self) -> bool {
        unsafe { CGPreflightScreenCaptureAccess() }
    }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        // One pixel per point is plenty, except when a large window has to be scaled down.
        let big = self.front_window().is_some_and(|w| w.rect[2].max(w.rect[3]) > 1280.);
        if let Some((mut img, win)) = self.capture_direct(full && big)? {
            if full { mask(&mut img, win.rect, self.secure.rects(win.rect)?); }
            return img.shot(win.rect, full);
        }
        let (_cleanup, png, win) = self.capture_file()?;
        if full {
            let fields = self.secure.rects(win.rect)?;
            if !fields.is_empty() {
                return masked_capture(&png, win.rect, fields);
            }
        }
        let (thumb, jpeg) = convert(&png, full)?;
        let mut shot = Shot { rect: win.rect, thumb, ..Default::default() };
        if let Some(jpeg) = jpeg {
            shot.size = jpeg_size(&jpeg).ok_or("Could not convert the screenshot.")?;
            shot.jpeg = jpeg;
        }
        Ok(shot)
    }
    fn capture_rgb(&mut self) -> Result<(Rgb, [f64; 4])> {
        if let Some((mut img, win)) = self.capture_direct(true)? {
            mask(&mut img, win.rect, self.secure.rects(win.rect)?);
            return Ok((img, win.rect));
        }
        let (_cleanup, png, win) = self.capture_file()?;
        Ok((masked_rgb(&png, win.rect, self.secure.rects(win.rect)?)?, win.rect))
    }
    fn held_key(&mut self, key: &str, down: bool) -> Result<()> {
        let _turn = self.guard(if down { input::Input::Keyboard } else { input::Input::Release })?;
        let (code, flag) = match key {
            "shift" => (56, 0x20000), "ctrl" => (59, 0x40000),
            "alt" => (58, 0x80000), "cmd" | "meta" => (55, 0x100000),
            _ => return Err("Unsupported modifier".into()),
        };
        unsafe {
            let ev = CGEventCreateKeyboardEvent(ptr::null(), code, down);
            if ev.is_null() { return Err("Cannot create modifier event".into()); }
            if down { self.modifiers |= flag; } else { self.modifiers &= !flag; }
            CGEventSetFlags(ev, self.modifiers);
            CGEventPostToPid(self.pid, ev);
            CFRelease(ev);
        }
        Ok(())
    }
    fn held_mouse(&mut self, at: Option<Point>) -> Result<()> {
        let _turn = self.guard(if at.is_some() { input::Input::Target } else { input::Input::Release })?;
        if let Some((x, y)) = at {
            let win = self.still_window().ok_or("No visible window")?;
            if !contains(&win.rect, x, y) { return Err("That point is outside the window".into()); }
            self.own_mouse_event(1, CGPoint { x, y }, &win, frontmost() == Some(self.pid), 1)?;
            self.held_at = Some((x, y));
            return Ok(());
        }
        let Some((x, y)) = self.held_at else { return Ok(()) };
        let win = self.still_window().ok_or("No visible window")?;
        self.own_mouse_event(2, CGPoint { x, y }, &win, true, 1)?;
        self.held_at = None;
        Ok(())
    }
    fn own_mouse(&self) -> Option<bool> {
        Some(self.takes_own_mouse)
    }
    fn own_drag(&self) -> bool { !web::gecko(self.pid) }
    fn knock(&mut self, at: Point) -> Result<bool> {
        if !self.takes_own_mouse { return Ok(false); }
        let _turn = self.guard(input::Input::Target)?;
        let win = self.still_window().ok_or("No visible window")?;
        // In Firefox one press is enough for the whole window. Elsewhere every page is a part of its own.
        let page = (win.number, if self.gecko { String::new() } else { self.window.clone() });
        if !contains(&win.rect, at.0, at.1) || self.knocked.contains(&page) { return Ok(false); }
        let (front, at) = (frontmost() == Some(self.pid), CGPoint { x: at.0, y: at.1 });
        self.own_mouse_event(25, at, &win, front, 0)?;
        thread::sleep(Duration::from_millis(8));
        self.own_mouse_event(26, at, &win, front, 0)?;
        self.knocked.push(page);
        Ok(true)
    }
    fn soft_breaks(&mut self, on: bool) { self.soft = on; }
    fn lend(&mut self, real: bool) {
        self.lent = real;
    }
    fn private_after_close(&mut self, old: &crate::platform::Identity) -> crate::engine::session::Result<()> {
        let _turn = crate::engine::acting_lock::focus(false)?;
        let (started, executable) = proc_info(self.pid)?;
        let current = crate::platform::Identity::new(self.pid as u32, started, executable, String::new());
        if !old.same_process(&current) || !self.in_front() || self.window().is_some() { return Err("The browser changed.".into()); }
        self.press_chord_raw(if self.gecko { "cmd+shift+p" } else { "cmd+shift+n" })
    }
    fn gecko(&self) -> bool { self.gecko }
    fn private_focus(&self) -> Result<Option<Box<dyn std::any::Any>>> {
        if crate::engine::acting_lock::shared() { Ok(Some(Box::new(self.borrow_focus()?))) } else { Ok(None) }
    }
    fn in_front(&self) -> bool { frontmost() == Some(self.pid) }
    fn elsewhere(&self) -> bool {
        !window_list().iter().any(|w| w.pid == self.pid && w.layer == 0 && w.rect[2] > 1. && w.rect[3] > 1.) && self.front_window().is_some()
    }
    fn gesture(&mut self, kind: Gesture, from: Point, to: Option<Point>, gate: &dyn Gate) -> Result<()> {
        let _turn = self.guard(if self.lent { input::Input::Borrow } else { input::Input::Target })?;
        if self.app.as_ref().and_then(Element::pid) != Some(self.pid) {
            return Err("The app quit".into());
        }
        let win = self.still_window().ok_or("No visible window")?;
        let code = |event| match event {
            Mouse::Move if !self.lent => self.arrives(),
            Mouse::Move => 5,
            Mouse::Drag => 6,
            Mouse::Down if kind == Gesture::RightClick => 3,
            Mouse::Up if kind == Gesture::RightClick => 4,
            Mouse::Down => 1,
            Mouse::Up => 2,
        };
        if !self.lent {
            let front = frontmost() == Some(self.pid);
            // It is there, and stays. Whoever pointed looks for what comes of it.
            if kind == Gesture::Hover {
                gate.check()?;
                if !contains(&win.rect, from.0, from.1) { return Err("That point is outside the window".into()); }
                return self.own_point(CGPoint { x: from.0, y: from.1 }, &win, front);
            }
            return pointer(kind, from, to, gate,
                |(x, y)| if contains(&win.rect, x, y) { Ok(()) } else { Err("That point is outside the window".into()) },
                |event, (x, y), count| self.own_mouse_event(code(event), CGPoint { x, y }, &win, front, count),
                || Ok(()));
        }
        glide::wait_free()?;
        let back = glide::here();
        pointer(kind, from, to, gate, |at| {
            // Browsers keep extra transparent windows of their own over the page; those are the
            // same app. Another app's window on top is not.
            self.uncovered(at)
        }, |event, (x, y), count| self.mouse(code(event), CGPoint { x, y }, count), || unsafe {
            let status = CGWarpMouseCursorPosition(CGPoint { x: back.0, y: back.1 });
            CGAssociateMouseAndMouseCursorPosition(true);
            if status != 0 {
                return Err("Cannot restore pointer position".into());
            }
            Ok(())
        })
    }
    fn click_at(&mut self, x: f64, y: f64, borrow: bool) -> Result<()> {
        let _turn = self.guard(if borrow { input::Input::Borrow } else { input::Input::Target })?;
        if self.app.as_ref().and_then(Element::pid) != Some(self.pid) {
            return Err("The app quit".into());
        }
        let win = self.still_window().ok_or("The app has no window on screen")?;
        if !contains(&win.rect, x, y) {
            return Err("That point is outside the window; scroll it into view first".into());
        }
        let at = CGPoint { x, y };
        if !borrow {
            let front = frontmost() == Some(self.pid);
            // Pages react to the pointer arriving before they react to a click.
            self.own_mouse_event(self.arrives(), at, &win, front, 0)?;
            thread::sleep(Duration::from_millis(12));
            self.own_mouse_event(1, at, &win, front, 1)?;
            thread::sleep(crate::ui::show::hold());
            return self.own_mouse_event(2, at, &win, front, 1);
        }
        // A real click lands on whatever is on top: only when that is this app.
        self.uncovered((x, y))?;
        glide::wait_free()?;
        glide::to((x, y), Duration::from_millis(if crate::platform::rhythm::slow() { 220 } else { 40 }))?;
        self.mouse(5, at, 0)?;
        thread::sleep(Duration::from_millis(12));
        self.mouse(1, at, 1)?;
        thread::sleep(crate::ui::show::hold());
        self.mouse(2, at, 1)?;
        glide::home();
        Ok(())
    }
    fn bounds(&mut self) -> Option<[f64; 4]> {
        self.still_window().map(|w| w.rect)
    }
    fn view(&self) -> Option<[f64; 4]> {
        self.page.map(|[x0, y0, x1, y1]| [x0, y0, x1 - x0, y1 - y0])
    }
    fn reveal(&mut self, index: usize) -> Result<bool> {
        let _turn = self.guard(input::Input::Target)?;
        Ok(self.handles.get(index).is_some_and(|(el, _)| el.act("AXScrollToVisible") == 0))
    }
    fn unfolded(&self, index: usize) -> Option<bool> { self.handles.get(index)?.0.get("AXExpanded").and_then(|v| v.downcast::<CFBoolean>()).map(bool::from) }
    fn place(&mut self, index: usize) -> Option<Option<[f64; 4]>> {
        let (el, _) = self.handles.get(index)?;
        // One that is gone says nothing at all any more.
        match el.rect() { Some(r) => Some(Some(r)), None => el.string("AXRole").is_none().then_some(None) }
    }
    fn hit(&mut self, x: f64, y: f64) -> Option<Node> {
        let mut el = self.app.as_ref()?.under(x, y)?;
        // Text inside a button names the button: collect names up to the control.
        let mut names: Vec<String> = vec![];
        for _ in 0..4 {
            let role = el.string("AXRole").unwrap_or_default();
            let kind = simple_role(&role, el.string("AXSubrole").as_deref());
            let name = ["AXTitle", "AXDescription", "AXValue"].iter().find_map(|k| el.string(k).filter(|s| !s.trim().is_empty())).unwrap_or_default();
            if !name.is_empty() && !names.contains(&name) {
                names.push(crate::engine::session::clip(&name, 120));
            }
            if !matches!(kind, "" | "text" | "image" | "group") {
                return Some(Node::new("", kind, &names.join(" "), ""));
            }
            match el.get("AXParent").and_then(Element::from) {
                Some(p) => el = p,
                None => break,
            }
        }
        (!names.is_empty()).then(|| Node::new("", "text", &names.join(" "), ""))
    }
}

fn pasteboard_count() -> Option<isize> {
    use objc2::{msg_send, runtime::{AnyClass, AnyObject}};
    #[link(name = "AppKit", kind = "framework")]
    extern "C" {}
    let class = AnyClass::get(c"NSPasteboard")?;
    // Only the generation number, regardless of what is on the pasteboard.
    unsafe {
        let board: *mut AnyObject = msg_send![class, generalPasteboard];
        if board.is_null() { return None; }
        Some(msg_send![board, changeCount])
    }
}

fn document_time(window: &Element) -> Option<(std::path::PathBuf, std::time::SystemTime)> {
    use core_foundation::{base::kCFAllocatorDefault, url::{CFURL, CFURLCreateWithString}};
    let doc = window.string("AXDocument")?;
    if !doc.starts_with("file:///") { return None; }
    let text = CFString::new(&doc);
    let path = unsafe {
        let link = CFURLCreateWithString(kCFAllocatorDefault, text.as_concrete_TypeRef(), ptr::null());
        if link.is_null() { return None; }
        CFURL::wrap_under_create_rule(link).to_path()?
    };
    let meta = std::fs::metadata(&path).ok()?;
    meta.is_file().then_some((path, meta.modified().ok()?))
}
