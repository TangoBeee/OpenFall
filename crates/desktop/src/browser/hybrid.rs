//! One desktop for the agent with two ways in. Normally everything, websites included, goes
//! through the person's own apps and browser (`native`), where they are already signed in.
//!
//! OPENFALL_WEB=on sends websites to a separate Chromium window with Openfall's own profile
//! instead (`web`), read straight from the page. Browsers only allow that kind of control on
//! a profile of its own, so the person has to sign in there once per site. The agent, its
//! safety rules and its checks are the same for both; only reading and acting differ.
use super::ext::Ext;
use super::web::{self, Web};
use crate::capture::shot::Shot;
use crate::engine::risk::Gesture;
use crate::engine::session::{Area, Desktop, FocusedText, Replacement, TextFormat, Gate, Hands, Node, Op, Result, Truncation};
use crate::platform::Point;
use crate::platform::Identity;
use std::time::Duration;

pub struct Hybrid {
    native: Box<dyn Desktop>,
    web: Option<Web>,
    on_web: bool,
    ext: Option<Ext>,
    on_ext: bool,
    background: bool,
    background_request: String,
}

impl Hybrid {
    pub fn new(native: Box<dyn Desktop>) -> Self {
        Self { native, web: None, on_web: false, ext: None, on_ext: false, background: false, background_request: String::new() }
    }
    #[cfg(test)]
    pub(crate) fn with_ext(native: Box<dyn Desktop>, ext: Ext) -> Self {
        Self { native, web: None, on_web: false, ext: Some(ext), on_ext: false, background: false, background_request: String::new() }
    }
    #[cfg(test)]
    pub(crate) fn with_web(native: Box<dyn Desktop>, web: Web, background: bool, request: &str) -> Self {
        Self { native, web: Some(web), on_web: true, ext: None, on_ext: false, background, background_request: request.to_owned() }
    }
    fn enabled() -> bool {
        matches!(std::env::var("OPENFALL_WEB").as_deref(), Ok("on" | "1" | "true"))
    }
    fn in_browser(&self) -> bool { self.on_web || self.on_ext }
    /// The web window, when it is the one in use.
    fn page(&mut self) -> Option<&mut Web> {
        if self.on_web { self.web.as_mut() } else { None }
    }
    fn ext_page(&mut self) -> Option<&mut Ext> {
        if self.on_ext { self.ext.as_mut() } else { None }
    }
    fn drop_if_lost(&mut self) {
        if self.ext.as_ref().is_some_and(|e| e.lost_reason().is_some()) {
            self.on_ext = false;
            self.ext = None;
        }
    }
    fn is_web_app(&mut self, name: &str) -> bool {
        let n = name.trim().to_lowercase();
        let n = n.split(" — ").next().unwrap_or(&n).to_string();
        self.web.as_mut().is_some_and(|w| w.name.to_lowercase() == n && w.alive())
    }
    fn is_ext_app(&self, name: &str) -> bool {
        self.ext.as_ref().is_some_and(|e| e.alive() && e.matches_browser(name))
    }
}

impl Desktop for Hybrid {
    fn document_url(&self) -> Option<String> {
        if self.on_ext { self.ext.as_ref().and_then(Ext::url) }
        else if self.on_web { self.web.as_ref().filter(|w| w.background).and_then(Web::url) }
        else if self.background { None }
        else { self.native.document_url() }
    }
    fn landmarks(&self, area: Area) -> Result<Vec<Node>> { self.native.landmarks(area) }
    fn exposed(&self, at: Point) -> bool { !self.in_browser() && self.native.exposed(at) }
    fn can_play(&self) -> bool { !self.in_browser() && self.native.can_play() }
    fn hands(&mut self) -> Result<Box<dyn Hands>> {
        if self.in_browser() { return Err("Playing live works in the person's own browser, not in the separate web window".into()) }
        self.native.hands()
    }
    fn view(&self) -> Option<[f64; 4]> {
        if self.in_browser() { None } else { self.native.view() }
    }
    fn bounds(&mut self) -> Option<[f64; 4]> {
        if self.in_browser() { None } else { self.native.bounds() }
    }
    fn unfolded(&self, index: usize) -> Option<bool> { if self.in_browser() { None } else { self.native.unfolded(index) } }
    fn place(&mut self, index: usize) -> Option<Option<[f64; 4]>> {
        if self.in_browser() { None } else { self.native.place(index) }
    }
    fn pointer_position(&self) -> Option<(f64, f64)> { if self.in_browser() { None } else { self.native.pointer_position() } }
    fn reveal_command(&mut self, path: &[String]) -> Option<[f64; 4]> { if self.in_browser() { None } else { self.native.reveal_command(path) } }
    fn evidence(&self, copy: bool) -> crate::engine::session::Evidence {
        if self.in_browser() && !copy { Default::default() } else { self.native.evidence(copy) }
    }
    fn commands(&mut self, fresh: bool) -> Option<Vec<crate::engine::session::Command>> {
        if self.in_browser() { None } else { self.native.commands(fresh) }
    }
    fn command(&mut self, path: &[String]) -> Result<bool> {
        if self.in_browser() { Err("Not in the separate web window".into()) } else { self.native.command(path) }
    }
    fn adjust(&mut self, index: usize, to: f64) -> Result<()> {
        if self.in_browser() { Err("Not in the separate web window".into()) } else { self.native.adjust(index, to) }
    }
    fn reveal(&mut self, index: usize) -> Result<bool> {
        if self.in_browser() { Ok(false) } else { self.native.reveal(index) }
    }
    fn boxes(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> {
        if self.in_browser() { Ok(None) } else { self.native.boxes() }
    }
    fn default_browser(&self) -> Option<String> {
        self.native.default_browser()
    }
    fn has_app(&self, name: &str) -> bool {
        self.native.has_app(name)
    }
    fn local_fact(&self, _fact: crate::platform::facts::Fact, _stop: &dyn Fn() -> bool) -> Option<String> { self.native.local_fact(_fact, _stop) }
    fn files(&mut self, want: &crate::platform::files::Want, stop: &dyn Fn() -> bool) -> Vec<crate::platform::files::Found> {
        self.native.files(want, stop)
    }
    fn opens_with(&self, path: &std::path::Path) -> Option<String> {
        self.native.opens_with(path)
    }
    fn has_window(&self, app: &str) -> bool { self.native.has_window(app) }
    fn open_behind(&mut self, url: &str, app: Option<&str>) -> Result<bool> { if self.background { Ok(false) } else { self.native.open_behind(url, app) } }
    fn arrange(&mut self, words: &str, gate: &dyn crate::engine::session::Gate, adjust: Option<(crate::engine::session::repeat::Placement, f64)>) -> Option<crate::engine::session::Result<(String, Option<crate::engine::session::repeat::Placement>)>> {
        self.native.arrange(words, gate, adjust)
    }
    fn open_apps(&self) -> Vec<String> { self.native.open_apps() }
    fn person_busy(&self) -> bool { self.native.person_busy() }
    fn watch_window(&mut self, window_id: Option<u64>) -> crate::agent::later::WatchSample {
        self.native.watch_window(window_id)
    }
    fn watch_shot(&mut self, window_id: u64) -> Option<crate::capture::shot::Shot> {
        self.native.watch_shot(window_id)
    }
    fn open_windows(&self) -> Vec<(String, String)> {
        self.native.open_windows()
    }
    fn settings(&self, words: &str) -> Option<(String, bool)> {
        self.native.settings(words)
    }
    fn home(&self) -> Option<std::path::PathBuf> {
        self.native.home()
    }
    fn portable_shell(&self) -> Option<crate::platform::portable::Shell> { self.native.portable_shell() }
    fn command_line(&mut self, job: &crate::engine::shell::Job, stop: &dyn Fn() -> bool) -> Result<crate::platform::command::Ran> {
        self.native.command_line(job, stop)
    }
    fn read_web(&mut self, urls: &[String], time: std::time::Duration, enough: usize, stop: &dyn Fn() -> bool) -> Vec<Result<crate::net::fetch::Got>> {
        self.native.read_web(urls, time, enough, stop)
    }
    fn allow_folders(&self) -> Option<Box<dyn std::any::Any>> { self.native.allow_folders() }
    fn let_in(&mut self, app: &str) -> bool { self.native.let_in(app) }
    fn resumes(&self, stop: &dyn Fn() -> bool) -> Vec<(std::path::PathBuf, String)> { self.native.resumes(stop) }
    fn ensure_resume(&mut self, gate: &dyn Gate) -> Result<()> { self.native.ensure_resume(gate) }
    fn before_system_picker(&mut self) { if !self.in_browser() && !self.background { self.native.before_system_picker(); } }
    fn pick_in_system_picker(&mut self, path: &std::path::Path, gate: &dyn Gate) -> Result<Option<bool>> { self.native.pick_in_system_picker(path, gate) }
    fn path_for_window(&mut self, path: &str, had: &std::collections::HashSet<String>, gate: &dyn Gate) -> Result<()> { self.native.path_for_window(path, had, gate) }
    fn asks_password(&self) -> bool { !self.in_browser() && !self.background && self.native.asks_password() }
    fn file_field(&self, index: usize, path: bool) -> bool { !self.in_browser() && !self.background && self.native.file_field(index, path) }
    fn save_folder(&mut self, folder: &str, gate: &dyn Gate) -> Result<bool> { self.native.save_folder(folder, gate) }
    fn install(&mut self, file: &std::path::Path, stop: &dyn Fn() -> bool) -> Result<Option<crate::platform::files::Installed>> { self.native.install(file, stop) }
    fn show(&mut self, what: &str) -> Result<()> {
        if self.background { return Err("Background tasks do not open desktop windows.".into()); }
        self.on_web = false;
        self.on_ext = false;
        self.native.show(what)
    }
    fn instance(&self) -> Result<Option<Identity>> {
        if self.in_browser() { Ok(None) } else { self.native.instance() }
    }
    fn capture_rgb(&mut self) -> Result<(crate::capture::shot::Rgb, [f64; 4])> {
        if self.in_browser() { return Err("Native close-ups unavailable".into()) }
        self.native.capture_rgb()
    }
    fn held_key(&mut self, key: &str, down: bool) -> Result<()> {
        if self.in_browser() { return Err("Held keys are not used on web pages; use key".into()) }
        self.native.held_key(key, down)
    }
    fn held_mouse(&mut self, at: Option<Point>) -> Result<()> {
        if self.in_browser() { return Err("Hold and drag are not available on web pages yet".into()) }
        self.native.held_mouse(at)
    }
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        if self.background {
            if self.web.as_mut().is_some_and(Web::alive) {
                self.on_web = true;
                self.on_ext = false;
                return Ok(());
            }
            return Ok(());
        }
        match app {
            Some(a) if self.is_ext_app(a) => {
                self.on_ext = true;
                self.on_web = false;
                Ok(())
            }
            Some(a) if self.is_web_app(a) => {
                self.on_web = true;
                self.on_ext = false;
                Ok(())
            }
            Some(a) => {
                self.on_web = false;
                self.on_ext = false;
                self.native.attach(Some(a))
            }
            // "The app in front": while working in the extension tab or web window, keep it.
            None if self.on_ext && self.ext.as_ref().is_some_and(Ext::alive) => Ok(()),
            None if self.on_web && self.web.as_mut().is_some_and(Web::alive) => Ok(()),
            None => {
                self.on_web = false;
                self.on_ext = false;
                self.native.attach(None)
            }
        }
    }
    fn app(&self) -> String {
        if self.on_ext {
            if let Some(e) = &self.ext { return e.app(); }
        }
        match (&self.web, self.on_web) {
            (Some(w), true) => w.app(),
            _ if self.background => "Background Browser".into(),
            _ => self.native.app(),
        }
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        if self.on_ext {
            let res = self.ext.as_mut().ok_or("Browser extension disconnected")?.read();
            self.drop_if_lost();
            return res;
        }
        let bg = self.background;
        match self.page() {
            Some(w) => w.read(),
            None if bg => Ok(vec![Node::new("wstart", "text", "No page is open yet. This task runs out of sight on web pages: go to an address.", "")]),
            None => self.native.read(),
        }
    }
    fn truncation(&self) -> Truncation {
        if self.in_browser() { Truncation::default() } else { self.native.truncation() }
    }
    fn rebind(&mut self) -> Result<()> {
        if self.in_browser() { Ok(()) } else { self.native.rebind() }
    }
    fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        if self.on_ext {
            let close_key = matches!(op, Op::Key(k) if matches!(k.to_lowercase().replace(' ', "").as_str(), "cmd+w" | "ctrl+w" | "command+w"));
            let res = if close_key {
                self.ext.as_mut().ok_or("Browser extension disconnected")?.close_own_tab()
            } else {
                self.ext.as_mut().ok_or("Browser extension disconnected")?.perform(index, op)
            };
            self.drop_if_lost();
            return res;
        }
        let bg = self.background;
        match self.page() {
            Some(w) => w.perform(index, op),
            None if bg => Err("Open a web page first in background mode.".into()),
            None => self.native.perform(index, op),
        }
    }
    fn open(&mut self, name: &str) -> Result<()> {
        if self.background {
            return Err("Background tasks only open web pages and never touch desktop apps.".into());
        }
        if self.is_ext_app(name) {
            self.on_ext = true;
            self.on_web = false;
            return Ok(());
        }
        if self.is_web_app(name) {
            self.on_web = true;
            self.on_ext = false;
            if let Some(w) = self.web.as_mut() { w.front() }
            return Ok(());
        }
        self.on_web = false;
        self.on_ext = false;
        self.native.open(name)
    }
    fn came_up(&self, since: std::time::SystemTime) -> Option<(String, bool)> { self.native.came_up(since) }
    fn leave(&mut self, since: std::time::SystemTime) -> bool { self.native.leave(since) }
    fn running(&self, name: &str) -> Option<String> { self.native.running(name) }
    fn quit(&mut self, name: &str, asked: &str, stop: &dyn Fn() -> bool) -> Result<bool> { self.native.quit(name, asked, stop) }
    fn resolve(&self, name: &str) -> Result<String> {
        // The name this browser was told under is itself, and no program to look for.
        if self.background && name.trim().eq_ignore_ascii_case("background browser") { return Ok(name.trim().into()); }
        self.native.resolve(name)
    }
    fn open_url(&mut self, url: &str, app: Option<&str>) -> Result<()> {
        if self.background {
            super::background::check_background_url(url, &self.background_request, crate::keep_out::rules()).into_result()?;
            let browser = match app {
                Some(a) if web::executable(a).is_some() => Some(a.to_string()),
                // Their own browser may be one that cannot work out of sight: any that can will do.
                _ => self.web.as_ref().map(|w| w.name.clone()).or_else(web::default_browser).or_else(web::any_chromium),
            };
            let reuse = self.web.as_mut().is_some_and(|w| w.alive() && browser.as_deref().is_none_or(|b| w.name == b));
            if reuse {
                self.web.as_mut().unwrap().navigate(url)?;
            } else {
                let b = browser.ok_or("Working in the background needs Chrome, Edge, Brave or Chromium on this computer.")?;
                self.web = Some(Web::open_background(&b, url, &self.background_request)?);
            }
            self.on_web = true;
            self.on_ext = false;
            return Ok(());
        }
        // Extension lane: chosen automatically when connected, never required.
        if !self.ext.as_ref().is_some_and(Ext::alive) {
            self.ext = Ext::connect();
            if self.ext.is_none() { self.on_ext = false; }
        }
        if let Some(ext) = self.ext.as_mut() {
            if app.is_none_or(|a| ext.matches_browser(a)) {
                match ext.open_url(url) {
                    Ok(()) => {
                        self.on_ext = true;
                        self.on_web = false;
                        return Ok(());
                    }
                    Err(e) if ext.lost_reason().is_none() => return Err(e),
                    Err(_) => {
                        // Extension went away: fall back to the normal way.
                        self.on_ext = false;
                        self.ext = None;
                    }
                }
            }
        }
        if Self::enabled() {
            // The named browser when it is Chromium; with no name, the web window in use or
            // an installed Chromium browser.
            let browser = match app {
                Some(a) => web::executable(a).map(|_| a.to_string()),
                None => self.web.as_ref().map(|w| w.name.clone()).or_else(web::default_browser),
            };
            if let Some(b) = browser {
                let reuse = self.web.as_mut().is_some_and(|w| w.name == b && w.alive());
                if reuse {
                    self.web.as_mut().unwrap().navigate(url)?;
                } else {
                    self.web = Some(Web::open(&b, url)?);
                }
                self.on_web = true;
                self.on_ext = false;
                return Ok(());
            }
        }
        self.on_web = false;
        self.on_ext = false;
        self.native.open_url(url, app)
    }
    fn open_folder(&mut self, folder: &str) -> Result<()> {
        if self.background { return Err("Background tasks do not open folders.".into()); }
        self.on_web = false;
        self.on_ext = false;
        self.native.open_folder(folder)
    }
    fn find(&mut self, text: &str) -> Result<Vec<Node>> {
        if self.on_ext {
            let res = self.ext.as_mut().ok_or("Browser extension disconnected")?.find(text);
            self.drop_if_lost();
            return res;
        }
        let bg = self.background;
        match self.page() {
            Some(w) => w.find(text),
            None if bg => Ok(vec![]),
            None => self.native.find(text),
        }
    }
    fn bring(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        if self.in_browser() { Ok(None) } else { self.native.bring(want, nth) }
    }
    fn every(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> {
        if !self.in_browser() { return self.native.every(want, most); }
        let mut hits = self.read()?;
        hits.retain(|n| want(n));
        hits.truncate(most);
        // Its reader does not tell what is further down.
        Ok((hits, false))
    }
    fn user_idle(&self) -> Option<Duration> {
        self.native.user_idle()
    }
    fn sees(&mut self) -> bool {
        if self.on_ext { return true; }
        !self.on_web && self.native.sees()
    }
    fn pictured(&mut self) -> bool {
        if self.on_ext { return true; }
        !self.on_web && self.native.pictured()
    }
    fn words(&mut self, shot: &Shot) -> Vec<(String, [f64; 4])> {
        self.native.words(shot)
    }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        if self.on_ext {
            let res = self.ext.as_mut().ok_or("Browser extension disconnected")?.capture();
            self.drop_if_lost();
            return res;
        }
        if self.on_web || self.background { return Err("Use the listed page elements; screenshots are not needed for web pages.".into()) }
        self.native.capture(full)
    }
    fn click_at(&mut self, x: f64, y: f64, borrow: bool) -> Result<()> {
        if self.on_ext { return Err("Use the listed page elements in the browser extension tab.".into()); }
        let bg = self.background;
        match self.page() {
            Some(w) => w.click_at(x, y),
            None if bg => Err("Open a web page first in background mode.".into()),
            None => self.native.click_at(x, y, borrow),
        }
    }
    fn own_mouse(&self) -> Option<bool> {
        if self.in_browser() { Some(true) } else { self.native.own_mouse() }
    }
    fn own_drag(&self) -> bool { self.in_browser() || self.native.own_drag() }
    fn own_gestures(&self) -> bool { self.in_browser() || self.native.own_gestures() }
    fn knock(&mut self, at: Point) -> Result<bool> { if self.in_browser() { Ok(false) } else { self.native.knock(at) } }
    fn soft_breaks(&mut self, on: bool) { if let Some(w) = self.web.as_mut() { w.soft = on; } self.native.soft_breaks(on) }
    fn lend(&mut self, real: bool) {
        self.native.lend(real)
    }
    fn private_after_close(&mut self, old: &crate::platform::Identity) -> crate::engine::session::Result<()> { if self.in_browser() { return Err("No native browser window.".into()); } self.native.private_after_close(old) }
    fn gecko(&self) -> bool { !self.in_browser() && self.native.gecko() }
    fn private_focus(&self) -> Result<Option<Box<dyn std::any::Any>>> { if self.in_browser() { Ok(None) } else { self.native.private_focus() } }
    fn until_change(&mut self, d: Duration, gate: &dyn Gate) -> crate::engine::session::Result<()> {
        if self.in_browser() { gate.sleep(d) } else { self.native.until_change(d, gate) }
    }
    fn in_front(&self) -> bool { self.background || self.in_browser() || self.native.in_front() }
    fn moved_on(&self) -> bool { !self.background && !self.in_browser() && self.native.moved_on() }
    fn elsewhere(&self) -> bool {
        !self.background && !self.in_browser() && self.native.elsewhere()
    }
    fn gesture(&mut self, kind: Gesture, from: Point, to: Option<Point>, gate: &dyn Gate) -> Result<()> {
        if self.in_browser() { return Err("Drag gestures are not available on web pages yet".into()) }
        self.native.gesture(kind, from, to, gate)
    }
    fn hit(&mut self, x: f64, y: f64) -> Option<Node> {
        if self.in_browser() { None } else { self.native.hit(x, y) }
    }
    #[cfg(any(test,windows,target_os="linux"))]
    fn dictation_keys(&mut self, field: Option<usize>, words: &str, erase: usize) -> Result<usize> {
        if self.in_browser() { return Err("No native field".into()); }
        self.native.dictation_keys(field, words, erase)
    }
    fn focused_text(&mut self) -> Option<crate::engine::session::FocusedText> {
        if self.on_ext { None }
        else if self.on_web { self.page()?.focused_range().map(|s| s.0) }
        else { self.native.focused_text() }
    }
    fn set_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>) -> Result<()> {
        if self.on_ext { return Err("Range text selection unavailable in extension tab".into()); }
        if self.on_web { return self.page().ok_or("Page gone")?.select_range(before,range); }
        self.native.set_text_range(before, range)
    }
    fn select_everything(&mut self) -> bool { !self.on_ext && !self.on_web && self.native.select_everything() }
    fn text_format(&mut self, field: &FocusedText, range: std::ops::Range<usize>) -> Result<TextFormat> {
        if self.on_ext { return Err("Text formatting unavailable in extension tab".into()); }
        if !self.on_web { return self.native.text_format(field,range); }
        self.page().and_then(Web::focused_range).filter(|(f,_)| f == field).map(|(_,style)| style).ok_or("Page selection changed.".into())
    }
    fn replace_selection(&mut self, field: &FocusedText, with: &str, method: Replacement) -> Result<bool> {
        if self.on_ext { return Ok(false); }
        if !self.on_web { return self.native.replace_selection(field,with,method); }
        if method != Replacement::Page { return Ok(false); }
        self.page().ok_or("Page gone")?.insert_selection(field,with)
    }
    fn replace_text_range(&mut self, before: &crate::engine::session::FocusedText, range: std::ops::Range<usize>, with: &str) -> Result<()> {
        if self.in_browser() { return Err("Range text editing unavailable in separate web window".into()); }
        self.native.replace_text_range(before, range, with)
    }
    fn upload_file(&mut self, index: usize, path: &std::path::Path) -> Result<bool> {
        if self.on_ext {
            let res = self.ext_page().ok_or("Browser extension disconnected")?.upload(index, path).map(|()| true);
            self.drop_if_lost();
            return res;
        }
        if self.on_web || self.background { return Ok(false); }
        self.native.upload_file(index, path)
    }
    fn set_background(&mut self, on: bool, request: &str) {
        self.background = on;
        self.background_request = request.to_owned();
        if on {
            self.on_ext = false;
            if let Some(w) = self.web.as_mut() {
                w.background = true;
            }
        } else {
            // Closes its tab too.
            self.web = None;
            self.on_web = false;
        }
    }
    fn preview_frame(&mut self) -> Result<Option<Vec<u8>>> {
        if let Some(w) = self.page() {
            return w.capture_preview().map(Some);
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::session::Session;
    struct Allow;
    impl Gate for Allow {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }
    /// The app always goes through here. What is not passed on falls back to the trait's own answer,
    /// "not on this system", without a word, while the tests of the system itself stay green.
    #[test]
    fn what_the_system_can_do_is_passed_on() {
        struct Able;
        impl Desktop for Able {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Game".into() }
            fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
            fn can_play(&self) -> bool { true }
            fn hands(&mut self) -> Result<Box<dyn Hands>> { Err("its own hands".into()) }
            fn view(&self) -> Option<[f64; 4]> { Some([1., 2., 3., 4.]) }
            fn bounds(&mut self) -> Option<[f64; 4]> { Some([0., 0., 5., 6.]) }
            fn reveal(&mut self, index: usize) -> Result<bool> { Ok(index == 7) }
            fn place(&mut self, index: usize) -> Option<Option<[f64; 4]>> { Some((index == 7).then_some([0., 0., 1., 1.])) }
            fn boxes(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> { Ok(Some(vec![])) }
            fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
            fn has_app(&self, name: &str) -> bool { name == "Its own" }
        }
        let mut desk = Hybrid::new(Box::new(Able));
        assert!(desk.can_play());
        assert_eq!(desk.hands().err().as_deref(), Some("its own hands"));
        assert_eq!(desk.view(), Some([1., 2., 3., 4.]));
        assert_eq!((desk.bounds(), desk.reveal(7), desk.reveal(1)), (Some([0., 0., 5., 6.]), Ok(true), Ok(false)));
        assert_eq!((desk.place(7), desk.place(1)), (Some(Some([0., 0., 1., 1.])), Some(None)));
        assert_eq!((desk.boxes().unwrap().map(|b| b.len()), desk.default_browser().as_deref(), desk.has_app("Its own")), (Some(0), Some("Firefox"), true));
        // Read from the source itself: the next one that is forgotten shows here.
        let names = |source: &str, start: &str| -> Vec<String> {
            let source = source.replace("\r\n", "\n");
            let body = source.split_once(start).unwrap().1.split_once("\n}\n").unwrap().0.to_string();
            body.lines().filter_map(|l| Some(l.strip_prefix("    fn ")?.split(['(', '<']).next()?.to_string())).collect()
        };
        let here = names(include_str!("hybrid.rs"), "\nimpl Desktop for Hybrid {");
        let mut missing = names(include_str!("../engine/session/mod.rs"), "\npub trait Desktop {");
        assert!(missing.len() > 30 && here.len() > 25, "{missing:?} {here:?}");
        missing.retain(|n| !here.contains(n));
        assert!(missing.is_empty(), "answered by the trait and not by the system: {missing:?}");
        // In the separate web window neither belongs to what is in front.
        desk.on_web = true;
        assert!(!desk.can_play());
        assert!(desk.hands().err().unwrap().contains("separate web window") && desk.view().is_none());
        assert_eq!((desk.bounds(), desk.reveal(7), desk.place(7)), (None, Ok(false), None));
    }
    #[test]
    fn hybrid_uses_connected_extension_and_falls_back_on_loss() {
        use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
        let native_opens = Arc::new(AtomicUsize::new(0));
        struct NativeStub(Arc<AtomicUsize>);
        impl Desktop for NativeStub {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Native Browser".into() }
            fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
            fn open_url(&mut self, _: &str, _: Option<&str>) -> Result<()> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../target/hybrid-ext-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (core, _handle) = crate::browser::ext::tests::fake_bridge(&dir, |cmd, out| {
            let op = cmd["op"].as_str().unwrap();
            match op {
                "open_tab" => Some(serde_json::json!({"ok": true, "data": {"tab": 9, "url": cmd["url"], "title": "Portal"}})),
                "wait" => Some(serde_json::json!({"ok": true, "data": {}})),
                "snap" => Some(serde_json::json!({"ok": true, "data": {"title": "Portal", "url": "https://portal.example/", "rows": [{"id": 1, "role": "button", "name": "Submit"}]}})),
                "click" => {
                    // Simulate tab closed mid-action.
                    crate::browser::bridge::write_native(out, &serde_json::json!({"v":1,"type":"event","event":"tab_closed","tab":9})).unwrap();
                    Some(serde_json::json!({"ok": true, "data": {}}))
                }
                _ => None,
            }
        });
        let ext = Ext::from_core(core.clone()).unwrap();
        let mut desk = Hybrid::with_ext(Box::new(NativeStub(native_opens.clone())), ext);
        desk.open_url("https://portal.example/", None).unwrap();
        assert_eq!(native_opens.load(Ordering::SeqCst), 0);
        assert_eq!(desk.app(), "Firefox — Portal");
        assert_eq!(desk.document_url().as_deref(), Some("https://portal.example/"));
        assert!(desk.in_front() && !desk.moved_on() && !desk.elsewhere());
        let nodes = desk.read().unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].name, "Submit");
        // Tab closes during click: Hybrid reports it and drops extension mode.
        let err = desk.perform(Some(0), &Op::Click).unwrap_err();
        assert!(err.contains("closed"), "{err}");
        assert!(!desk.on_ext && desk.ext.is_none());
        // Next open_url falls back to native automatically.
        desk.open_url("https://portal.example/", None).unwrap();
        assert_eq!(native_opens.load(Ordering::SeqCst), 1);
        core.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn background_web_uses_own_hidden_tab_never_activates_and_never_touches_native() {
        use std::sync::{mpsc, Arc, Mutex, atomic::{AtomicUsize, Ordering}};

        let native_hits = Arc::new(AtomicUsize::new(0));
        struct PanickingNative(Arc<AtomicUsize>);
        impl Desktop for PanickingNative {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { self.0.fetch_add(1, Ordering::SeqCst); Ok(()) }
            fn app(&self) -> String { self.0.fetch_add(1, Ordering::SeqCst); "FrontApp".into() }
            fn read(&mut self) -> Result<Vec<Node>> { self.0.fetch_add(1, Ordering::SeqCst); Ok(vec![]) }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { self.0.fetch_add(1, Ordering::SeqCst); Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { self.0.fetch_add(1, Ordering::SeqCst); Ok(()) }
            fn open_url(&mut self, _: &str, _: Option<&str>) -> Result<()> { self.0.fetch_add(1, Ordering::SeqCst); Ok(()) }
        }

        let (c2s_tx, c2s_rx) = mpsc::channel::<String>();
        let (s2c_tx, s2c_rx) = mpsc::channel::<String>();
        let methods = Arc::new(Mutex::new(Vec::<(String, serde_json::Value)>::new()));
        let recorded = methods.clone();
        let jpeg_b64 = crate::capture::shot::base64(&[0xFF, 0xD8, 0xFF, 0xD9]);
        let server_jpeg = jpeg_b64.clone();
        let events = s2c_tx.clone();
        let mut edits = 0;
        let server = std::thread::spawn(move || {
            while let Ok(txt) = c2s_rx.recv() {
                let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
                let id = v["id"].as_u64().unwrap();
                let method = v["method"].as_str().unwrap().to_string();
                let params = v["params"].clone();
                recorded.lock().unwrap().push((method.clone(), params.clone()));
                let result = match method.as_str() {
                    "Target.createTarget" => serde_json::json!({"targetId": "bg-tab-1"}),
                    "Target.attachToTarget" => serde_json::json!({"sessionId": "bg-sess-1"}),
                    "Page.getFrameTree" => serde_json::json!({"frameTree": {"frame": {"id": "frame-1"}}}),
                    "Page.createIsolatedWorld" => serde_json::json!({"executionContextId": 42}),
                    "Runtime.evaluate" => {
                        let expr = params["expression"].as_str().unwrap_or("");
                        if expr.contains("\"op\":\"quiet\"") {
                            serde_json::json!({"result": {"value": {"ready": "complete", "idle": 500}}})
                        } else if expr.contains("\"op\":\"snap\"") {
                            assert!(expr.contains(&format!("\"prose\":{}", crate::engine::session::PAGE_TEXT)));
                            serde_json::json!({"result": {"value": {"title": "Laptop Specs", "text": "Details", "rows": [{"id": 1, "role": "text", "name": "Model A: 16GB"}]}}})
                        } else if expr.contains("\"op\":\"edit\"") {
                            edits += 1;
                            match edits {
                                1 => serde_json::json!({"result": {"value": {"edit": true, "secure": true}}}),
                                2 => serde_json::json!({}),
                                _ => serde_json::json!({"result": {"value": {"edit": true, "secure": false}}}),
                            }
                        } else {
                            serde_json::json!({"result": {"value": {}}})
                        }
                    }
                    "Page.getLayoutMetrics" => serde_json::json!({"cssVisualViewport": {"pageX": 0, "pageY": 0, "clientWidth": 1280, "clientHeight": 800}}),
                    "Page.captureScreenshot" => serde_json::json!({"data": server_jpeg}),
                    "Browser.getVersion" => serde_json::json!({"product": "Chrome/130"}),
                    _ => serde_json::json!({}),
                };
                let _ = s2c_tx.send(serde_json::json!({"id": id, "result": result}).to_string());

            }
        });

        let web = Web::start_background_fake(c2s_tx, s2c_rx, "Chrome", "https://reviews.example.org/laptops", "compare three laptops in the background").unwrap();
        let mut desk = Hybrid::with_web(Box::new(PanickingNative(native_hits.clone())), web, true, "compare three laptops in the background");

        for (opener, tab) in [("bg-tab-1", "child-a"), ("bg-tab-1", "child-b"), ("unrelated", "other")] {
            events.send(serde_json::json!({"method":"Target.targetCreated","params":{"targetInfo":{
                "type":"page","openerId":opener,"targetId":tab
            }}}).to_string()).unwrap();
        }
        // Never touches native desktop.
        assert_eq!(desk.document_url().as_deref(), Some("https://reviews.example.org/laptops"));
        assert!(desk.in_front() && !desk.moved_on() && !desk.elsewhere());
        let nodes = desk.read().unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].name, "Details");
        assert_eq!(nodes[1].name, "Model A: 16GB");
        assert!(!methods.lock().unwrap().iter().any(|(_, p)| p["expression"].as_str().is_some_and(|e| e.contains("\"op\":\"prose\""))));
        // Preview frame comes straight from CDP Page.captureScreenshot.
        let frame = desk.preview_frame().unwrap().unwrap();
        assert_eq!(frame, vec![0xFF, 0xD8, 0xFF, 0xD9]);
        // Local/private address and hidden Google are blocked in code.
        assert!(desk.open_url("http://127.0.0.1:8080/secret", None).is_err());
        assert!(desk.open_url("https://www.google.com/search?q=laptops", None).is_err());
        // Password field typing is blocked even without prior read() of the field.
        assert!(desk.perform(None, &Op::Type("hunter2".into())).is_err());
        let unknown = desk.perform(None, &Op::Type("unknown".into()));
        desk.perform(None, &Op::Type("one\ntwo".into())).unwrap();
        // Secret key typing is blocked in code.
        let fake_key = ["sk", "-1234567890abcdefghijklmnop"].concat();
        assert!(desk.perform(None, &Op::Type(fake_key)).is_err());
        // Opening a native desktop app is blocked in background mode.
        assert!(desk.open("Notes").is_err());
        assert_eq!(native_hits.load(Ordering::SeqCst), 0, "background mode must never touch native desktop");

        drop(desk);
        let _ = server.join();
        let calls = methods.lock().unwrap();
        assert!(calls.iter().any(|(m, p)| m == "Target.createTarget" && p["background"] == true), "must create background tab");
        assert!(!calls.iter().any(|(m, _)| m == "Target.activateTarget"), "must never activate tab");
        let mut closed: Vec<_> = calls.iter().filter(|(m, _)| m == "Target.closeTarget")
            .map(|(_, p)| p["targetId"].as_str().unwrap()).collect();
        closed.sort();
        let keys = calls.iter().any(|(m, _)| m == "Input.dispatchKeyEvent");
        assert_eq!((unknown.is_err(), keys, closed), (true, false, vec!["bg-tab-1", "child-a", "child-b"]));
        assert!(calls.iter().any(|(m, p)| m == "Input.insertText" && p["text"] == "one\ntwo"));
    }

    #[test]
    fn background_session_stops_on_bot_check_and_asks_on_cross_site_and_risky_actions() {
        use std::sync::{Arc, Mutex};
        struct CountingGate(Arc<Mutex<Vec<String>>>, bool);
        impl Gate for CountingGate {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, title: &str, _: &str) -> Result<()> {
                self.0.lock().unwrap().push(title.to_owned());
                if self.1 { Ok(()) } else { Err("Denied by user".into()) }
            }
        }
        struct FakeBgDesk {
            url: String,
            title: String,
            nodes: Vec<Node>,
        }
        impl Desktop for FakeBgDesk {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { format!("Chrome — {}", self.title) }
            fn document_url(&self) -> Option<String> { Some(self.url.clone()) }
            fn read(&mut self) -> Result<Vec<Node>> { Ok(self.nodes.clone()) }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        }

        // 1. Bot check stops immediately without solving.
        let bot_desk = FakeBgDesk {
            url: "https://shop.example.org/item".into(),
            title: "Just a moment...".into(),
            nodes: vec![Node::new("1", "checkbox", "Verify you are human", "")],
        };
        let mut s = Session::new(Box::new(bot_desk), false);
        s.enable_background("compare laptops in the background");
        let asked = Arc::new(Mutex::new(Vec::new()));
        let gate = CountingGate(asked.clone(), true);
        let err = crate::agent::run_local(&mut s, &gate, &["look".into()]).err().expect("bot check must stop");
        assert!(err.to_lowercase().contains("bot check"), "{err}");

        // 2. Signed-in page data cannot be typed into a different site without asking.
        let mail_desk = FakeBgDesk {
            url: "https://mail.example.com/inbox".into(),
            title: "Inbox".into(),
            nodes: vec![
                Node::new("1", "button", "Sign out", ""),
                Node::new("2", "text", "Private invoice #551920 for Mira", ""),
            ],
        };
        let mut s = Session::new(Box::new(mail_desk), false);
        s.enable_background("check inbox in the background");
        let _ = crate::agent::run_local(&mut s, &gate, &["look".into()]).unwrap();
        // Now verify cross-site guard requires asking on another origin.
        assert_eq!(
            s.cross_site.check_outbound("https://other.example.org/search", "Private invoice #551920 for Mira"),
            crate::browser::background::CrossSiteDecision::AskUser {
                from_origin: "https://mail.example.com".into(),
                to_origin: "https://other.example.org".into(),
            }
        );

        // 3. Risky action (Pay now) still asks via Gate::ask in background mode.
        let mut pay_btn = Node::new("p1", "button", "Pay now", "");
        pay_btn.click = true;
        let pay_desk = FakeBgDesk {
            url: "https://store.example.org/checkout".into(),
            title: "Checkout".into(),
            nodes: vec![pay_btn],
        };
        let mut s = Session::new(Box::new(pay_desk), false);
        s.enable_background("check checkout in the background");
        let asked_pay = Arc::new(Mutex::new(Vec::new()));
        let deny_gate = CountingGate(asked_pay.clone(), false);
        let _ = crate::agent::run_local(&mut s, &deny_gate, &["look".into()]).unwrap();
        let res = crate::agent::run_local(&mut s, &deny_gate, &[r#"click "Pay now""#.into()]);
        assert!(res.is_err(), "Pay now must be blocked when user denies");
        assert!(!asked_pay.lock().unwrap().is_empty(), "Pay now must ask the person");
    }
    /// The whole agent path (session, safety checks, verification, settling) through the
    /// web lane, headless and in a throwaway profile. Opens example.com, so it needs the
    /// network and a Chromium browser:
    /// cargo test -p openfall agent_path_through_web -- --ignored --nocapture
    #[test]
    #[ignore]
    fn agent_path_through_web() {
        let Some(browser) = ["Google Chrome", "Google Chrome for Testing", "Microsoft Edge"].iter().find(|n| web::executable(n).is_some()).map(|n| n.to_string()) else { return };
        let dir = std::env::temp_dir().join(format!("of-web-agent-{}", std::process::id()));
        std::env::set_var("OPENFALL_WEB_DIR", &dir);
        std::env::set_var("OPENFALL_WEB", "on");
        std::env::set_var("OPENFALL_WEB_HEADLESS", "1");
        let mut s = Session::new(Box::new(Hybrid::new(Box::<crate::platform::Notes>::default())), false);
        let run = |s: &mut Session, line: &str| {
            let t = std::time::Instant::now();
            let out = crate::agent::run_local(s, &Allow, &[line.to_string()]);
            eprintln!("{line}: {:?} in {:?}", out.as_ref().map(|o| (&o.message, o.ok)), t.elapsed());
            out
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let out = run(&mut s, &format!("goto \"example.com\" in \"{browser}\"")).unwrap();
            assert!(out.ok, "{}", out.message);
            assert!(s.app().ends_with("— Example Domain"), "{}", s.app());
            let rows = s.rows();
            eprintln!("{}", rows.join("\n"));
            assert!(rows.iter().any(|r| r.contains("link") && r.contains("Learn more")), "{rows:?}");
            let out = run(&mut s, r#"click "Learn more""#).unwrap();
            assert!(out.ok, "{}", out.message);
            assert!(!s.app().ends_with("— Example Domain"), "the link opened its page: {}", s.app());
        }));
        let _ = std::process::Command::new("pkill").arg("-f").arg(dir.to_string_lossy().to_string()).status();
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&dir);
        if let Err(e) = result { std::panic::resume_unwind(e) }
    }
}
