use super::*;
use crate::platform::{Identity, is_browser};
use std::hash::{DefaultHasher, Hash, Hasher};

const LOST: &str = "I couldn't verify the requested browser window and tab. I stopped there.";
const PRIVATE: &[&str] = &["new incognito window", "new private window", "new inprivate window", "new private browsing window"];

fn stamp(x: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

// The bar starts a fresh process each turn. Keep only opaque control identities.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Place {
    window: Option<u64>,
    #[serde(default)]
    fixed: bool,
    tab: Option<u64>,
    private: bool,
    other: Option<u64>,
    new: bool,
}

pub(super) struct Tabs(u64, HashSet<u64>);

impl Tabs {
    fn keys(nodes: &[Node]) -> HashSet<u64> {
        nodes.iter().filter(|n| n.toolbar && n.role == "tab" && !n.key.is_empty()).map(|n| stamp(&n.key)).collect()
    }
    fn added(&self, window: &Identity, nodes: &[Node]) -> Option<(u64,u64)> {
        let tab = selected(nodes)?;
        let now = Self::keys(nodes);
        (self.0 == stamp(window.place_id()) && !self.1.is_empty() && !self.1.contains(&tab)
            && now.len() == self.1.len()+1 && self.1.is_subset(&now)).then_some((self.0,tab))
    }
}

fn selected(nodes: &[Node]) -> Option<u64> {
    let mut tabs = nodes.iter().filter(|n| n.toolbar && n.role == "tab" && n.value.eq_ignore_ascii_case("selected"));
    let key = &tabs.next()?.key;
    (tabs.next().is_none() && !key.is_empty()).then(|| stamp(key))
}

fn shortcut(keys: &str) -> String {
    keys.to_lowercase().replace(' ', "").replace("command+", "cmd+").replace("shift+ctrl+", "ctrl+shift+").replace("shift+cmd+", "cmd+shift+")
}

pub(super) fn private_key(keys: &str) -> bool {
    matches!(shortcut(keys).as_str(), "cmd+shift+n" | "ctrl+shift+n" | "cmd+shift+p" | "ctrl+shift+p")
}

pub(super) fn normal(action: &str) -> bool {
    matches!(shortcut(action.rsplit('>').next().unwrap_or_default()).as_str(), "newwindow" | "cmd+n" | "ctrl+n")
}

pub(crate) fn private_controls(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| {
        if !n.toolbar || n.edit || !matches!(n.role.as_str(), "button" | "menubutton" | "text" | "status" | "label") { return false; }
        let name = n.name.trim().to_lowercase();
        ["private browsing", "incognito", "inprivate", "private window"].iter().any(|word|
            name.strip_prefix(word).is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', '(', ':'])))
    })
}

pub(crate) fn private_words(text: &str) -> bool {
    let low = text.to_lowercase();
    ["incognito", "inprivate", "private window", "private browsing", "private tab"].iter().any(|w| low.contains(w))
}

impl LastTextEdit {
    fn fresh(&self) -> bool { self.at.elapsed().is_ok_and(|age| age.as_secs() < 180) }
    pub(crate) fn unpack(line: &str) -> Option<Self> {
        let (_,data) = line.split_once(' ')?;
        let bytes: Vec<u8> = serde_json::from_str(data).ok()?;
        let mut edit: Self = serde_json::from_slice(&bytes).ok()?;
        edit.imported = true;
        edit.fresh().then_some(edit)
    }
    pub(crate) fn pack(&self) -> Option<String> {
        if self.imported || !self.fresh() { return None; }
        // A single control line, even for line breaks and control characters.
        let expires = self.at.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() + 180_000;
        let data = serde_json::to_string(&serde_json::to_vec(self).ok()?).ok()?;
        (data.len() < 4000).then(|| format!("{expires} {data}"))
    }
}

impl Session {
    fn edit_place(&self) -> Option<(u64,u64)> {
        if self.private_task || self.truncation.truncated || private_controls(&self.nodes) || private_words(&self.app()) { return None; }
        let mut fields = self.nodes.iter().enumerate().filter(|(_,n)| n.focused && n.edit);
        let (index,n) = fields.next()?;
        if fields.next().is_some() || risk::secret(n) || !n.enabled
            || self.nodes.iter().filter(|m| m.edit && m.role == n.role && m.name == n.name && m.toolbar == n.toolbar).count() != 1 { return None; }
        let page = self.desk.document_url().or_else(|| self.address().map(str::to_owned));
        if is_browser(&self.app_name()) && page.as_deref().is_none_or(str::is_empty) { return None; }
        let id = self.instance.as_ref()?.place_id();
        if id.2.is_empty() || id.2 == "0" { return None; }
        Some((stamp((id,self.app(),page,selected(&self.nodes))), stamp((index,&n.role,&n.name,n.toolbar,n.layer))))
    }
    pub(super) fn remember_edit(&self, original: &str, inserted: &str, range: std::ops::Range<usize>, after: &str) -> Option<LastTextEdit> {
        if original.len() + inserted.len() > 720 { return None; }
        let (window,field) = self.edit_place()?;
        let left = after[..range.start].chars().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect();
        let right = after[range.end..].chars().take(12).collect();
        Some(LastTextEdit { window, field, after: stamp(after), left, right, range, original: original.into(), find: original.into(), inserted: inserted.into(),
            at: std::time::SystemTime::now(), imported: false })
    }
    pub(crate) fn verified_edit(&self, ft: &FocusedText) -> Option<&LastTextEdit> {
        let edit = self.last_text_edit.as_ref()?;
        (!ft.secure && edit.fresh() && self.edit_place()? == (edit.window,edit.field) && stamp(&ft.text) == edit.after
            && ft.text.get(edit.range.clone())? == edit.inserted
            && ft.text[..edit.range.start].ends_with(&edit.left) && ft.text[edit.range.end..].starts_with(&edit.right)).then_some(edit)
    }
}

impl Session {
    // A finished request may live on for a check or a follow-up.
    pub(crate) fn release_destination(&mut self) {
        self.acting = None;
        self.input_tab = None;
    }

    pub(super) fn check_input_tab(&self, nodes: &[Node]) -> Result<()> {
        if self.input_tab.is_some() && self.input_tab != selected(nodes) { return Err(LOST.into()); }
        Ok(())
    }

    // A model turn, approval or pointer animation can leave an old control index
    // pointing into another tab. Never reuse it after a change of identity.
    pub(super) fn input_target(&mut self, index: Option<usize>) -> Result<()> {
        let shared = crate::engine::acting_lock::shared();
        if shared {
            if let Some(id) = self.instance.as_ref().filter(|_| !self.demo) {
                let destination = stamp((id.place_id(), selected(&self.nodes)));
                if self.acting.as_ref().is_none_or(|(held, _)| *held != destination) {
                    // Independent fake desktops can use the same process and window numbers.
                    #[cfg(test)]
                    let key = stamp((destination, std::thread::current().id(), std::process::id()));
                    #[cfg(not(test))]
                    let key = destination;
                    self.acting = Some((destination, crate::engine::acting_lock::reserve(key)?));
                }
            }
        }
        if self.input_tab.is_none() && !shared { return Ok(()); }
        self.check_instance()?;
        if self.input_tab.is_none() {
            self.input_tab = self.history.browser.as_ref().and_then(|p| p.tab).or_else(|| selected(&self.nodes));
        }
        if self.input_tab.is_none() && self.nodes.iter().any(|n| n.toolbar && n.role == "tab") { return Err(LOST.into()); }
        if self.input_tab.is_some() {
            let live = self.desk.read()?;
            self.check_input_tab(&live)?;
            if let Some(i) = index {
                if self.nodes.get(i).zip(live.get(i)).is_none_or(|(a,b)| a.key.is_empty() || a.key != b.key) {
                    return Err("The control changed. Observe again.".into());
                }
            }
            self.check_instance()?;
        }
        Ok(())
    }

    // On conflict never replay an input against a different window. Separate at open,
    // before the worker sees its first set of control ids.
    pub(super) fn own_window(&mut self, gate: &dyn Gate) -> Result<()> {
        use crate::engine::acting_lock::{self, BUSY};
        if !acting_lock::shared() || self.instance.is_none() || self.demo { return Ok(()); }
        match self.input_target(None) {
            Err(e) if e == BUSY && !self.placed() && !self.private_task && self.mode==Mode::Run
                && self.approve == Approve::Risky && !self.consent_per_app && !self.unconfirmed => (),
            other => return other,
        }
        let previous = self.instance.clone().ok_or(BUSY)?;
        let name = self.app_name();
        let command = self.desk.commands(true).and_then(|all| all.into_iter().find(|c|
            c.enabled && !c.own && !c.opens && c.path.len()==2 && c.path[0].eq_ignore_ascii_case("File")
            && c.path[1].eq_ignore_ascii_case("New Window"))).ok_or(BUSY)?;
        if !self.safe_menu(&command.path.join(" > ")) { return Err(BUSY.into()); }
        gate.settle()?;
        gate.check()?;
        if gate.waiting() { return Err(BUSY.into()); }
        let _opening = acting_lock::transaction(&format!("new-window-{}.lock",previous.pid()))?;
        self.check_instance()?;
        self.guard_window("New Window")?;
        self.claim()?;
        if !self.desk.command(&command.path)? { return Err(BUSY.into()); }
        for _ in 0..20 {
            gate.sleep(Duration::from_millis(40))?;
            self.desk.attach(Some(&name))?;
            let now = self.desk.instance()?.ok_or(BUSY)?;
            if !previous.same_process(&now) { return Err(BUSY.into()); }
            if previous.place_id() == now.place_id() { continue; }
            self.on_attached(gate)?;
            if self.instance.as_ref()!=Some(&now) { return Err(BUSY.into()); }
            self.observe(None,gate)?;
            return self.input_target(None);
        }
        Err(BUSY.into())
    }

    pub(super) fn deliver(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
        self.input_target(index)?;
        let switch = self.input_tab.and_then(|_| match op {
            Op::Key(k) if matches!(shortcut(k).as_str(), "cmd+t" | "ctrl+t") => Some(None),
            Op::Click => index.and_then(|i| self.nodes.get(i))
                .filter(|n| n.toolbar && n.role == "tab" && !n.key.is_empty())
                .map(|n| Some(stamp(&n.key))),
            _ => None,
        });
        self.fresh = None;
        self.desk.perform(index, op)?;
        if let Some(target) = switch { self.follow_tab(target)?; }
        Ok(())
    }

    fn follow_tab(&mut self, target: Option<u64>) -> Result<()> {
        let before = self.tabs_before().ok_or(LOST)?;
        for _ in 0..30 {
            self.check_instance()?;
            let live = self.desk.read()?;
            let tab = selected(&live);
            if tab != self.input_tab || target == tab && target.is_some() {
                let id = self.desk.instance()?.ok_or(LOST)?;
                self.check_instance()?;
                let wanted = match target {
                    Some(t) => t,
                    None => before.added(&id, &live).ok_or(LOST)?.1,
                };
                if tab != Some(wanted) { return Err(LOST.into()); }
                self.input_tab = tab;
                if let Some(p) = &mut self.history.browser { p.tab = tab; }
                self.adopt(live);
                return Ok(());
            }
            if crate::ui::show::stopped() { return Err("Stopped".into()); }
            std::thread::sleep(Duration::from_millis(30));
        }
        Err(LOST.into())
    }

    pub(super) fn guarded_gesture(&mut self, kind: Gesture, from: Point, to: Option<Point>, gate: &dyn Gate) -> Result<()> {
        self.input_target(None)?;
        gate.check()?;
        self.fresh = None;
        self.desk.gesture(kind, from, to, gate)
    }

    pub(super) fn press_at(&mut self, x: f64, y: f64, borrow: bool) -> Result<()> {
        self.input_target(None)?;
        self.fresh = None;
        self.desk.click_at(x, y, borrow)
    }

    pub(super) fn tabs_before(&self) -> Option<Tabs> {
        Some(Tabs(stamp(self.instance.as_ref()?.place_id()), Tabs::keys(&self.nodes)))
    }

    pub(super) fn remember_early(&mut self, before: Tabs) {
        self.early_tab = self.instance.as_ref().and_then(|id| before.added(id, &self.nodes));
    }

    pub(super) fn close_early(&mut self, host: &str) -> bool {
        let Some((win,tab)) = self.early_tab.take() else { return false };
        let Ok(nodes) = self.desk.read() else { return false };
        self.adopt(nodes);
        self.on_site(host) && selected(&self.nodes) == Some(tab) && self.desk.in_front()
            && self.desk.instance().ok().flatten().map(|id| stamp(id.place_id())) == Some(win)
            && self.deliver(None, &Op::Key(if cfg!(target_os="macos") { "cmd+w" } else { "ctrl+w" }.into())).is_ok()
    }

    // Only the original window has a before picture. Never close by address alone.
    pub(super) fn recover_tab(&mut self, host: &str, gate: &dyn Gate) -> Result<()> {
        gate.check()?;
        let before = self.original_tabs.take().ok_or(LOST)?;
        let wrong = self.desk.instance()?.ok_or(LOST)?;
        if before.0 != stamp(wrong.place_id()) || !self.desk.in_front() { return Err(LOST.into()); }
        self.desk.rebind()?;
        let nodes = self.desk.read()?;
        self.early_tab = before.added(&wrong, &nodes);
        if !self.close_early(host) { return Err(LOST.into()); }
        for _ in 0..20 {
            gate.sleep(Duration::from_millis(50))?;
            if self.desk.instance()? == self.instance && self.desk.in_front() {
                self.desk.rebind()?;
                return Ok(());
            }
        }
        Err(LOST.into())
    }

    pub(crate) fn quotes_page(&self, question: &str) -> bool {
        self.desk.app().split_once(" — ").is_some_and(|(_,t)| !t.is_empty() && question.contains(t))
            || self.nodes.iter().any(|n| [&n.name,&n.value].iter().any(|v| v.len() > 5 && question.contains(v.as_str())))
    }

    pub(crate) fn forget_private_page(&mut self) {
        self.original_tabs = None; self.early_tab = None;
        self.found = Default::default();
        self.our_tabs.clear();
        self.clear_followups();
        self.left = None;
        self.ocr.clear();
        self.image = None;
        self.shot = None;
        self.sight = None;
        self.asked_in = None;
        self.said_last = None;
        self.games.clear();
        self.onward.clear();
        self.opened.clear();
        self.results = None;
        self.at_results = None;
        self.sought = None;
        self.nodes.clear();
        self.node_ids.clear();
        self.ids.clear();
        self.fresh = None;
        self.ahead = None;
    }

    pub(crate) fn placed(&self) -> bool { self.history.browser.is_some() }

    pub(crate) fn wants_private_window(&self) -> bool { self.history.browser.as_ref().is_some_and(|p| p.private && p.window.is_none()) }

    pub(crate) fn private_place(&self) -> bool { self.history.browser.as_ref().is_some_and(|p| p.private) }

    pub(crate) fn begin_place(&mut self, request: &str) {
        self.place_failed = false;
        let low = request.to_lowercase();
        let private = private_words(&low);
        let low = low.trim_end_matches(['.', '!', '?', ' ']);
        let new = low.contains("new window") || PRIVATE.iter().any(|p| low.contains(*p));
        let other = low.contains("other window") || low.contains("different window");
        let fixed = low.contains("this tab") || low.contains("current tab");
        let here = fixed || low.contains("this window") || low.contains("current window");
        let regular = low.contains("normal window") || low.contains("regular window");
        if (fixed || (private || here || regular) && self.nodes.is_empty()) && !new && self.attached && is_browser(&self.app_name()) {
            if let Ok(nodes) = self.desk.read() { self.adopt(nodes); }
        }
        let marked = private_controls(&self.nodes);
        let leaving_private = self.private_place() && (regular || other);
        if private || new || other || here || regular || marked {
            if !private && !marked && !self.placed() && !is_browser(&self.app_name()) && !self.nodes.iter().any(|n| n.toolbar && n.edit)
                && !low.contains("browser") && !crate::platform::names_browser(low)
                && !low.split_whitespace().any(|w| w.contains('.') && crate::net::navigation::place(w).is_some()) { return; }
            let origin = self.desk.instance().ok().flatten().map(|id| stamp(id.place_id()));
            let previous = self.history.browser.as_ref().filter(|p| p.private).and_then(|p| p.window);
            let known = previous.is_some() && previous == origin;
            let away = other || regular && (previous.is_some() || marked);
            if new || away || here || regular || !known {
                let fixed = fixed && !new && !away;
                self.history.browser = Some(Place {
                    fixed, tab: if fixed { selected(&self.nodes) } else { None },
                    private: private || !new && !away && (known || marked), new,
                    other: if away { previous.or(origin) } else { None },
                    window: if !new && !away && (!private || known || marked) { origin } else { None },
                });
            }
        }
        if self.private_place() || marked || leaving_private { self.hide_place(); }
    }

    pub(super) fn notice_private(&mut self, nodes: &[Node]) {
        if !self.private_task && self.attached && private_controls(nodes) {
            if !self.placed() {
                self.history.browser = Some(Place { private:true, window:self.instance.as_ref().map(|id| stamp(id.place_id())), ..Default::default() });
            }
            self.hide_place();
        }
    }

    pub(super) fn fixed_tab(&self) -> bool { self.history.browser.as_ref().is_some_and(|p| p.fixed) }

    fn hide_place(&mut self) {
        self.private.hidden.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(book) = &mut self.book { book.private(); }
        self.private_task = true;
        self.memory.off = true;
        crate::agent::diary::private_window();
    }

    pub(super) fn check_place(&self, live: Option<&Identity>) -> Result<()> {
        if let Some(window) = self.history.browser.as_ref().and_then(|p| p.window) {
            if !self.desk.in_front() || live.map(|id| stamp(id.place_id())) != Some(window) { return Err(LOST.into()); }
        }
        Ok(())
    }

    pub(super) fn check_tab(&self, nodes: &[Node]) -> Result<()> {
        if let Some(tab) = self.history.browser.as_ref().filter(|p| p.fixed).and_then(|p| p.tab) {
            if selected(nodes) != Some(tab) { return Err(LOST.into()); }
        }
        Ok(())
    }

    pub(super) fn at_place(&mut self, gate: &dyn Gate) -> Result<()> {
        // An app can still report its own focused window after another app took the front.
        self.attach(None, gate)?;
        self.observe(None, gate)?;
        let id = stamp(self.instance.as_ref().ok_or(LOST)?.place_id());
        let marked = private_controls(&self.nodes);
        if !is_browser(&self.app_name()) && !self.nodes.iter().any(|n| n.toolbar && n.edit) { return Err(LOST.into()); }
        self.check_tab(&self.nodes)?;
        let p = self.history.browser.as_mut().ok_or(LOST)?;
        if p.window.is_none() && (p.new || p.private && !marked || p.other == Some(id)) { return Err(LOST.into()); }
        p.window = Some(id);
        p.tab = selected(&self.nodes);
        p.private |= marked;
        if p.private { self.hide_place(); }
        Ok(())
    }

    // Called only after dispatch, so a refused command cannot establish a private window.
    pub(super) fn opened_window(&mut self, action: &str, menu: bool, gate: &dyn Gate) -> Result<()> {
        let low = if menu { action.to_lowercase() } else { shortcut(action) };
        let private = if menu { PRIVATE.contains(&low.as_str()) } else {
            matches!(low.as_str(), "cmd+shift+n" | "ctrl+shift+n" | "cmd+shift+p" | "ctrl+shift+p" | "shift+cmd+n" | "shift+cmd+p")
        };
        let tab = matches!(low.as_str(), "new tab" | "cmd+t" | "ctrl+t");
        if !private && !tab && !matches!(low.as_str(), "new window" | "cmd+n" | "ctrl+n") { return Ok(()); }
        if !is_browser(&self.app_name()) && !self.nodes.iter().any(|n| n.toolbar && n.edit) { return Ok(()); }
        if tab {
            if menu && self.input_tab.is_some() { self.follow_tab(None)?; }
            if let Some(p) = &mut self.history.browser { p.tab = self.input_tab; }
            return Ok(());
        }
        if !private && !self.placed() { return Ok(()); }
        if private && !self.placed() && !menu && (low.ends_with("+p") != self.desk.gecko()) { return Ok(()); }
        if !private && self.private_place() { return Err(LOST.into()); }
        self.history.browser = Some(Place { private, new: true, ..Default::default() });
        if private { self.hide_place(); }
        self.original_tabs = self.tabs_before();
        let old = self.instance.clone();
        for _ in 0..50 {
            gate.sleep(Duration::from_millis(40))?;
            if let Ok(Some(now)) = self.desk.instance() {
                if old.as_ref().is_none_or(|w| w.window_moved(&now)) {
                    self.desk.rebind()?;
                    if self.desk.instance()?.as_ref() != Some(&now) { continue; }
                    if !self.desk.in_front() { continue; }
                    if private && !menu && !private_controls(&self.desk.read()?) { continue; }
                    self.release_destination();
                    self.instance = Some(now.clone());
                    self.clear_followups();
                    self.history.browser = Some(Place { private, window: Some(stamp(now.place_id())), ..Default::default() });
                    return Ok(());
                }
            }
        }
        Err(LOST.into())
    }

    pub(crate) fn place_outcome(&self, out: &mut crate::agent::Outcome) {
        if let Some(p) = &self.history.browser {
            if !self.desk.in_front() || self.place_failed || p.window.is_none() || self.desk.instance().ok().flatten().as_ref().map(|id| stamp(id.place_id())) != p.window
                || self.check_tab(&self.nodes).is_err() || private_words(&out.message) && !p.private
                || crate::platform::names_browser(&out.message) && !self.app_name().split_whitespace().any(|w| is_browser(w) && out.message.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|word| word == w.to_lowercase())) {
                out.ok = false;
                out.message = LOST.into();
            }
        }
    }
}

impl Session {
    pub(super) fn after_last_tab(&mut self, gate: &dyn Gate) -> Result<Vec<Node>> {
        let old = self.instance.clone().ok_or(LOST)?;
        if !self.desk.in_front() || self.unconfirmed || !self.user_request.to_lowercase().contains("new") { return Err(LOST.into()); }
        let keys = if self.desk.gecko() { "cmd+shift+p" } else { "cmd+shift+n" };
        let risk = self.with_held(risk::assess(&Op::Key(keys.into()), None, &[], &self.app_name(), self.ordered()));
        let course = self.course(risk, stakes::Step { label: keys, ..Default::default() });
        self.cleared(course, "Open a private window", "Open a private window", gate)?;
        gate.check()?;
        self.desk.private_after_close(&old)?;
        self.instance = None;
        self.opened_window(keys, false, gate)?;
        if !self.instance.as_ref().is_some_and(|now| old.same_process(now)) { return Err(LOST.into()); }
        self.peek(gate)
    }

    pub(super) fn closed_place(&mut self, step: &Step) {
        if !self.placed() || !matches!(step, Step::Key { keys } if matches!(shortcut(keys).as_str(), "cmd+w" | "ctrl+w" | "cmd+shift+w" | "ctrl+shift+w")) { return; }
        if self.history.browser.as_ref().is_some_and(|p| p.window.is_some()) && self.desk.instance().ok().flatten() != self.instance {
            self.history.browser = None;
            self.place_failed = true;
        }
    }

    pub(super) fn guard_window(&self, action: &str) -> Result<()> {
        if self.private_place() && (normal(action) || private_key(action) && (shortcut(action).ends_with("+p") != self.desk.gecko())) { return Err(LOST.into()); }
        Ok(())
    }

    pub(super) fn before_place_step(&mut self, step: &Step, gate: &dyn Gate) -> Result<()> {
        if self.place_failed && !self.placed() && self.private_task { return Err(LOST.into()); }
        if !self.placed() { return Ok(()); }
        if self.private_place() && matches!(step,Step::Key { .. } | Step::Menu { .. }) && !self.desk.in_front() {
            if !self.wants_private_window() { return Err(LOST.into()); }
            if matches!(step, Step::Key { keys } if private_key(keys)) {
                let app = self.app_name();
                self.desk.open(&app)?;
                self.on_attached(gate)?;
                if !self.desk.in_front() { return Err(LOST.into()); }
            } else if !matches!(step, Step::Menu { id:None, .. }) { return Err(LOST.into()); }
        }
        match step {
            Step::Key { keys } => self.guard_window(keys)?,
            Step::Menu { name, .. } => self.guard_window(name)?,
            _ => ()
        }
        if matches!(step, Step::Web { .. } | Step::Run { .. }) { return Err("Use the requested window directly.".into()); }
        if matches!(step, Step::Look | Step::Pause { .. } | Step::Wait { .. } | Step::Open { .. } | Step::Goto { .. }) { return Ok(()); }
        if self.history.browser.as_ref().is_some_and(|p| p.window.is_none()) {
            match step {
                Step::Menu { id: None, .. } => return Ok(()),
                Step::Key { keys } if private_key(keys) || matches!(keys.to_lowercase().as_str(), "cmd+w" | "ctrl+w" | "command+w" | "cmd+n" | "ctrl+n" | "cmd+shift+n" | "ctrl+shift+n" | "cmd+shift+p" | "ctrl+shift+p" | "cmd+`" | "alt+tab") => return Ok(()),
                _ => ()
            }
            self.at_place(gate)?;
        } else if self.history.browser.as_ref().is_some_and(|p| p.fixed && p.tab.is_some()) {
            self.sync_instance()?;
            let nodes = self.peek(gate)?;
            self.check_tab(&nodes)?;
            self.adopt(nodes);
        }
        Ok(())
    }

    pub(super) fn after_place_step(&mut self, step: &Step) -> Result<()> {
        if !self.placed() || self.wants_private_window() && matches!(step,Step::Key { keys } if matches!(shortcut(keys).as_str(),"cmd+w" | "ctrl+w")) { return Ok(()); }
        let keys = match step { Step::Key { keys } => keys.to_lowercase(), _ => String::new() };
        if matches!(keys.as_str(), "cmd+w" | "ctrl+w" | "command+w") && self.history.browser.as_ref().is_some_and(|p| p.window.is_some()) {
            if self.private_place() {
                self.check_place(self.desk.instance()?.as_ref())?;
                if let Some(p) = &mut self.history.browser { p.tab = selected(&self.nodes); }
            } else { self.history.browser = None; }
            return Ok(());
        }
        self.check_place(self.desk.instance()?.as_ref())?;
        if let Some(p) = &mut self.history.browser {
            if p.window.is_some() && (p.tab.is_none() || matches!(keys.as_str(), "cmd+t" | "ctrl+t" | "command+t")) {
                p.tab = selected(&self.nodes);
            }
        }
        self.check_tab(&self.nodes)
    }

    pub(super) fn beside_place(&mut self, gate: &dyn Gate) -> Result<()> {
        let before = selected(&self.nodes);
        let old: HashSet<_> = self.nodes.iter().filter(|n| n.toolbar && n.role == "tab").map(|n| stamp(&n.key)).collect();
        self.check_instance()?;
        self.deliver(None, &Op::Key(if cfg!(target_os="macos") { "cmd+t" } else { "ctrl+t" }.into()))?;
        for _ in 0..30 {
            gate.sleep(Duration::from_millis(40))?;
            let nodes = self.peek(gate)?;
            if selected(&nodes).is_some_and(|t| Some(t) != before && !old.contains(&t)) {
                self.history.browser.as_mut().ok_or(LOST)?.tab = selected(&nodes);
                self.adopt(nodes);
                return Ok(());
            }
        }
        Err(LOST.into())
    }

    pub(crate) fn direct_window(&mut self, request: &str, gate: &dyn Gate) -> Option<Result<crate::agent::Outcome>> {
        let low = request.to_ascii_lowercase();
        let rest = low.strip_prefix("open a new ")?;
        let (kind, target) = rest.split_once(" and go to ")?;
        let private = matches!(kind, "incognito window" | "private window" | "inprivate window");
        if !private && kind != "window" || target.is_empty() || target.contains(char::is_whitespace) { return None; }
        let raw = request[request.len()-target.len()..].trim_end_matches('.');
        let url = if raw.contains('.') { crate::net::navigation::normalize_url(raw).ok()?.url }
            else { crate::net::navigation::known(target)?.to_string() };
        if self.observe(None, gate).is_err() || !is_browser(&self.app_name()) && !self.nodes.iter().any(|n| n.toolbar && n.edit) { return None; }
        let commands = self.desk.commands(false).or_else(|| self.desk.commands(true));
        let command = commands.as_ref().and_then(|all| all.iter().find(|c| c.enabled && c.path.last().is_some_and(|s| {
            let name = s.to_lowercase();
            if private { PRIVATE.contains(&name.as_str()) || private_key(&c.keys) && c.keys.to_lowercase().ends_with(if self.desk.gecko() { "+p" } else { "+n" }) } else { normal(&name) || normal(&c.keys) }
        })));
        let step = if let Some(c) = command { Step::Menu { id: None, name: c.path.join(" > ") } }
            else if private { Step::Key { keys: format!("{}+shift+{}", if cfg!(target_os="macos") { "cmd" } else { "ctrl" }, if self.desk.gecko() { "p" } else { "n" }) } }
            else { Step::Key { keys: if cfg!(target_os="macos") { "cmd+n" } else { "ctrl+n" }.into() } };
        Some((|| {
            self.run(&step, gate)?;
            self.run(&Step::Goto { url, app: None }, gate)?;
            Ok(crate::agent::Outcome { message: "Opened.".into(), ok: true })
        })())
    }
}

#[cfg(test)]
mod window_place {
    use super::*;
    use crate::agent::{with_history, Outcome};
    use std::{cell::RefCell, rc::Rc};

    struct Allow;
    impl Gate for Allow {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }
    #[derive(Default)]
    struct State {
        borrow: bool, missing: bool, last: bool, marked: bool, shift: bool, writing: bool, disabled: bool,
        reads: usize, behind: bool, moved: bool, diverted: bool, redirects: bool, gecko: bool, local: bool,
        app: String, window: usize, tab: usize, focused: bool, bar: String, page: String,
        sent: Vec<(usize, usize)>, system: usize, lost: bool, wrong: bool,
    }
    struct Desk(Rc<RefCell<State>>);
    impl Desktop for Desk {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn rebind(&mut self) -> Result<()> { Ok(()) }
        fn resolve(&self, app: &str) -> Result<String> { Ok(app.into()) }
        fn has_app(&self, _: &str) -> bool { false }
        fn gecko(&self) -> bool { self.0.borrow().gecko }
        fn private_focus(&self) -> Result<Option<Box<dyn std::any::Any>>> {
            if self.0.borrow().borrow { self.0.borrow_mut().behind = false; }
            Ok(None)
        }
        fn in_front(&self) -> bool { !self.0.borrow().behind }
        fn held_key(&mut self, _: &str, _: bool) -> Result<()> {
            let _turn = crate::engine::acting_lock::focus(false)?;
            Ok(())
        }
        fn private_after_close(&mut self, _: &Identity) -> Result<()> {
            let mut d = self.0.borrow_mut();
            assert!(d.missing);
            d.missing = false;
            d.window += 1;
            d.marked = true;
            Ok(())
        }
        fn instance(&self) -> Result<Option<Identity>> {
            if self.0.borrow().missing { return Err("No attached window".into()); }
            Ok(Some(Identity::new(7, 9, "Leaf".into(), self.0.borrow().window.to_string())))
        }
        fn app(&self) -> String { let d=self.0.borrow(); format!("{} — {}", if d.app.is_empty() { "Leaf" } else { &d.app }, d.page) }
        fn open(&mut self, _: &str) -> Result<()> { self.0.borrow_mut().behind = false; Ok(()) }
        fn open_url(&mut self, _: &str, _: Option<&str>) -> Result<()> { self.0.borrow_mut().system += 1; Ok(()) }
        fn commands(&mut self, _: bool) -> Option<Vec<Command>> {
            if self.gecko() { return None; }
            if self.0.borrow().local { return Some(vec![Command { path: vec!["Datei".into(), "Neues privates Fenster".into()], keys:"shift+ctrl+n".into(), enabled:true, ..Default::default() }]); }
            Some(["New Private Window", "New Window"].map(|s| Command { path: vec!["File".into(), s.into()], enabled: true, ..Default::default() }).to_vec())
        }
        fn command(&mut self, _: &[String]) -> Result<bool> {
            let mut d = self.0.borrow_mut();
            d.window += 1;
            d.page = "Blank".into();
            d.behind = false;
            Ok(true)
        }
        fn read(&mut self) -> Result<Vec<Node>> {
            let mut d = self.0.borrow_mut();
            d.reads += 1;
            let mut nodes = vec![Node { toolbar: true, edit: true, focused: d.focused, ..Node::new("url","textfield",if d.local { "Ort" } else { "Address" },&d.bar) },
                Node { toolbar: true, ..Node::new(format!("t{}",d.tab),"tab","Board","selected") },
                Node::new("body","text",&d.page,"")];
            if d.marked { nodes.push(Node { toolbar:true, ..Node::new("mode","menubutton","Incognito (2)","") }); }
            if d.shift && d.focused { nodes.insert(0,Node::new("extra","text","Hint","")); }
            if d.writing { nodes.push(Node { edit:true, ..Node::new("draft","textarea","Draft","unsaved") }); }
            if d.diverted { nodes.push(Node { toolbar:true, ..Node::new("t0","tab","Original","") }); }
            Ok(nodes)
        }
        fn perform(&mut self, index: Option<usize>, op: &Op) -> Result<()> {
            let mut d = self.0.borrow_mut();
            match op {
                Op::Click if d.diverted && index == Some(3) => { d.tab = 0; d.diverted = false; }
                Op::Focus => d.focused = true,
                Op::Fill(url) => { if d.shift { assert_eq!(index,Some(1)); } d.bar = url.clone(); if d.lost { d.window += 1; } }
                Op::Key(k) if k == "return" => {
                    let at = (d.window,d.tab);
                    d.sent.push(at);
                    d.page = d.bar.clone();
                    d.focused = false;
                    if d.redirects { d.bar.push_str("?moved"); d.focused = true; }
                    if d.moved { d.moved = false; d.window = 0; d.tab = 1; d.diverted = true; }
                    if d.wrong { d.bar = "elsewhere.example".into(); }
                }
                Op::Key(k) if d.last && k.ends_with("+w") => { assert!(!d.missing); d.missing = true; }
                Op::Key(k) if private_key(k) => { d.marked = !d.disabled; d.behind = false; d.window += 1; d.page = "Blank".into(); }
                Op::Key(k) if d.diverted && k.ends_with("+w") => { d.diverted = false; d.window = 1; d.tab = 0; d.bar.clear(); }
                Op::Key(k) if k.ends_with("+t") || k.ends_with("+w") => d.tab += 1,
                _ => return Err("unexpected action".into()),
            }
            Ok(())
        }
    }
    fn setup() -> (Session, Rc<RefCell<State>>) {
        let d = Rc::new(RefCell::new(State::default()));
        let mut s = Session::new(Box::new(Desk(d.clone())), false);
        s.observe(None, &Allow).unwrap();
        (s,d)
    }
    #[test]
    fn pinned_tab_changes_only_by_intent() {
        let (mut s,d) = setup();
        s.input_tab = selected(&s.nodes);
        d.borrow_mut().diverted = true;
        s.deliver(None, &Op::Key("cmd+t".into())).unwrap();
        assert_eq!(s.input_tab, Some(stamp("t1")));
        s.deliver(Some(3), &Op::Click).unwrap();
        assert_eq!(s.input_tab, Some(stamp("t0")));
        d.borrow_mut().tab = 2;
        assert!(s.guarded_gesture(Gesture::Hover, (1.,1.), None, &Allow).unwrap_err().contains("tab"));
    }

    #[test]
    fn private_shortcut_borrows_first() {
        let (mut s,d) = setup();
        d.borrow_mut().behind = true;
        d.borrow_mut().borrow = true;
        s.input_tab = selected(&s.nodes);
        s.begin_place("open a new private window");
        let key = if cfg!(target_os="macos") { "cmd+shift+n" } else { "ctrl+shift+n" };
        s.run(&Step::Key { keys: key.into() }, &Allow).unwrap();
        assert!(d.borrow().marked);
        assert!(s.input_tab.is_none());
    }

    #[test]
    fn menu_tab_adopts_only_one_new_tab() {
        let (mut s,d) = setup();
        s.input_tab = selected(&s.nodes);
        d.borrow_mut().diverted = true;
        d.borrow_mut().tab = 1;
        s.opened_window("New Tab", true, &Allow).unwrap();
        assert_eq!(s.input_tab, Some(stamp("t1")));
    }

    #[test]
    fn another_session_cannot_type_in_this_tab() {
        crate::engine::acting_lock::with_shared(true, || {
            let (mut first, _) = setup();
            let (mut other, desk) = setup();
            let enter = Op::Key("return".into());
            first.deliver(None, &enter).unwrap();
            assert!(other.deliver(None, &enter).is_err());
            assert!(desk.borrow().sent.is_empty());
            drop(first);
            other.deliver(None, &enter).unwrap();
        });
    }

    #[test]
    fn workers_take_separate_windows() {
        crate::engine::acting_lock::with_shared(true, || {
            let (mut first, _) = setup();
            let (mut other, desk) = setup();
            first.own_window(&Allow).unwrap();
            other.own_window(&Allow).unwrap();
            assert!(first.instance != other.instance);
            assert_ne!(first.acting.as_ref().unwrap().0,other.acting.as_ref().unwrap().0);
            assert!(desk.borrow().sent.is_empty());
        });
    }

    #[test]
    fn solo_opens_no_reservation() {
        crate::engine::acting_lock::with_shared(false, || {
            let (mut s, _) = setup();
            s.deliver(None, &Op::Key("return".into())).unwrap();
            assert!(s.acting.is_none());
        });
    }

    #[test]
    fn held_input_does_not_hold_acting_turn() {
        crate::engine::acting_lock::with_shared(true, || {
            let (mut s, _) = setup();
            s.hold(true, Some("shift".into()), None, "hold shift", &Allow).unwrap();
            // Another thread must be able to take a focus turn immediately (not blocked across model/approval turns).
            let done = std::thread::spawn(|| {
                crate::engine::acting_lock::with_shared(true, || crate::engine::acting_lock::focus(false).is_ok())
            }).join().unwrap();
            assert!(done);
            s.release_all().unwrap();
        });
    }

    #[test]
    fn solo_input_cost() {
        let (mut s, desk) = setup();
        let count = 10000;
        let reads = desk.borrow().reads;
        let op = Op::Key("return".into());
        let start = Instant::now();
        for _ in 0..count { s.desk.perform(None, &op).unwrap(); }
        let direct = start.elapsed();
        let start = Instant::now();
        for _ in 0..count { s.deliver(None, &op).unwrap(); }
        let guarded = start.elapsed();
        assert_eq!(desk.borrow().reads, reads);
        eprintln!("solo fake input: direct {:?}, guarded {:?} per operation", direct/count, guarded/count);
        assert!(guarded/count < Duration::from_micros(50));
    }

    #[test]
    fn two_tasks_and_a_stolen_turn() {
        let (mut a, left) = setup();
        let (mut b, right) = setup();
        right.borrow_mut().window = 2;
        right.borrow_mut().tab = 3;
        b.attach(None, &Allow).unwrap();
        b.observe(None, &Allow).unwrap();
        a.input_tab = selected(&a.nodes);
        b.input_tab = selected(&b.nodes);
        assert_ne!(a.input_tab, b.input_tab);
        let enter = Op::Key("return".into());
        for i in 0..200 {
            a.deliver(Some(0), &Op::Fill(format!("left {i}"))).unwrap();
            b.deliver(Some(0), &Op::Fill(format!("right {i}"))).unwrap();
            left.borrow_mut().tab = 3;
            assert!(a.deliver(None, &enter).is_err());
            b.deliver(None, &enter).unwrap();
            left.borrow_mut().tab = 0;
            left.borrow_mut().window = 2;
            assert!(a.deliver(None, &enter).is_err());
            left.borrow_mut().window = 0;
            a.deliver(None, &enter).unwrap();
        }
        assert_eq!(left.borrow().sent, vec![(0,0);200]);
        assert_eq!(right.borrow().sent, vec![(2,3);200]);
    }

    fn go(s: &mut Session) -> Result<Value> {
        s.run(&Step::Goto { url: "board.example".into(), app: Some("Leaf".into()) }, &Allow)
    }
    #[test]
    fn close_menu_address_and_private_followup() {
        let (mut s,d) = setup();
        let request = "close this tab, open a new incognito window and start a match there";
        s.user_request = request.into();
        with_history(&mut s, request, |s| {
            s.run(&Step::Key { keys: "cmd+w".into() }, &Allow)?;
            s.run(&Step::Menu { id: None, name: "File > New Private Window".into() }, &Allow)?;
            go(s)?;
            assert!(s.memory.off);
            Ok(Outcome { message: "board.example in private window".into(), ok: true })
        }).unwrap();
        assert!(s.ids.is_empty() && s.nodes.is_empty() && s.our_tabs.is_empty() && s.opened.is_empty());
        let serialized = serde_json::to_string(&s.history).unwrap();
        assert!(!serialized.contains("board") && !serialized.contains("match"));
        let mut next = Session::new(Box::new(Desk(d.clone())), false);
        next.history = serde_json::from_str(&serialized).unwrap();
        with_history(&mut next,"keep playing",|s| {
            s.keep_tabs = true;
            go(s)?;
            Ok(Outcome { message: "Done".into(), ok: true })
        }).unwrap();
        assert_eq!(d.borrow().sent, [(1,1),(1,2)]);
        assert_eq!(d.borrow().system, 0);
    }
    #[test]
    fn new_windows_without_a_model() {
        for kind in ["window", "incognito window"] {
            let (mut s,d) = setup();
            let words = format!("open a new {kind} and go to board.example");
            s.begin_place(&words);
            assert!(s.direct_window(&words, &Allow).unwrap().unwrap().ok);
            assert_eq!(d.borrow().sent, [(1,0)]);
            assert_eq!(d.borrow().system, 0);
        }
    }
    #[test]
    fn this_tab_and_other_window() {
        let (mut s,d) = setup();
        s.begin_place("in this tab");
        go(&mut s).unwrap();
        d.borrow_mut().tab += 1;
        assert!(go(&mut s).is_err());
        s.begin_place("in the other window");
        assert!(go(&mut s).is_err());
        d.borrow_mut().window += 1;
        go(&mut s).unwrap();
        assert_eq!(d.borrow().sent, [(0,0),(1,1)]);
        assert_eq!(d.borrow().system,0);
    }
    #[test]
    fn closed_during_fill_or_wrong_front() {
        for lost in [false,true] {
            let (mut s,d) = setup();
            s.begin_place("this tab");
            if lost { d.borrow_mut().lost = true; } else { d.borrow_mut().window += 1; }
            assert!(go(&mut s).is_err());
            assert!(d.borrow().sent.is_empty());
            assert_eq!(d.borrow().system,0);
        }
    }
    #[test]
    fn no_false_private_claim_or_unverified_page() {
        let (mut s,d) = setup();
        let o = with_history(&mut s, "in a private window", |s| {
            assert!(go(s).is_err());
            Ok(Outcome { ok:true, message:"Played in a private window.".into() })
        }).unwrap();
        assert!(!o.ok && !o.message.contains("Played"));
        s.begin_place("this tab");
        d.borrow_mut().wrong = true;
        assert!(go(&mut s).is_err());
        assert_eq!(d.borrow().system,0);
    }
    #[test]
    fn results_beside_the_page() {
        let (mut s,d) = setup();
        s.begin_place("this window");
        s.keep_tabs = true;
        let to = Results { url: "https://board.example/find?q=pawn".into(), text: "pawn".into(), all: true };
        assert!(s.to_results(to, &Allow).unwrap());
        assert_eq!(d.borrow().sent, [(0,1)]);
        assert_eq!(d.borrow().system, 0);
    }
    #[test]
    fn privacy_evidence_and_preflight() {
        let (mut s,d) = setup();
        for title in ["Board - Incognito", "Board (Private Window)"] {
            d.borrow_mut().page = title.into();
            s.begin_place("in a private window");
            assert!(go(&mut s).is_err());
            for step in [Step::Key { keys:"ctrl+n".into() }, Step::Menu { id:None, name:"File > New Window".into() }] {
                assert!(s.before_place_step(&step,&Allow).is_err());
            }
            assert_eq!(d.borrow().window,0);
        }
        assert!(private_controls(&[Node { toolbar:true, ..Node::new("mode","button","Private browsing","") }]));
    }

    #[test]
    fn lifetime_and_tab_scope() {
        let (mut s,d) = setup();
        for key in ["cmd+t","ctrl+n"] { s.opened_window(key,false,&Allow).unwrap(); assert!(!s.placed()); }
        s.nodes.clear();
        d.borrow_mut().app = "Zen".into();
        s.begin_place("this tab");
        d.borrow_mut().tab += 1;
        assert!(go(&mut s).is_err());
        s.begin_place("this window");
        d.borrow_mut().tab += 1;
        go(&mut s).unwrap();
        with_history(&mut s,"open a plain text editor",|s| {
            assert!(!s.placed()); Ok(Outcome { message:"Done".into(), ok:true })
        }).unwrap();
        s.nodes.clear();
        d.borrow_mut().app = "Paper".into();
        for request in ["open a new window.", "in this tab run a command"] {
            s.begin_place(request);
            assert!(!s.placed());
        }
    }

    #[test]
    fn closed_private_window_ends_binding() {
        let (mut s,d) = setup();
        s.begin_place("this window");
        s.history.browser.as_mut().unwrap().private = true;
        s.private_task = true;
        d.borrow_mut().window += 1;
        s.closed_place(&Step::Key { keys:"ctrl+w".into() });
        assert!(!s.placed());
        assert!(go(&mut s).is_err());
        assert_eq!(d.borrow().system,0);
    }

    #[test]
    fn foreground_and_normal_switch() {
        let (mut s,d) = setup();
        s.begin_place("this window");
        d.borrow_mut().behind = true;
        assert!(go(&mut s).is_err());
        assert!(d.borrow().sent.is_empty());
        d.borrow_mut().behind = false;
        s.history.browser.as_mut().unwrap().private = true;
        s.begin_place("go there in the normal window");
        assert!(go(&mut s).is_err());
        d.borrow_mut().window += 1;
        go(&mut s).unwrap();
    }

    #[test]
    fn localized_and_gecko() {
        for gecko in [false,true] {
            let (mut s,d) = setup();
            d.borrow_mut().gecko = gecko;
            d.borrow_mut().local = true;
            let words = "open a new private window and go to board.example";
            s.begin_place(words);
            s.direct_window(words,&Allow).unwrap().unwrap();
            assert_eq!(d.borrow().sent, [(1,0)]);
        }
        assert!(private_key("shift+ctrl+p") && private_key("shift+ctrl+n"));
    }

    #[test]
    fn late_private_qualifier() {
        let (mut s,d) = setup();
        let old = s.tabs_before().unwrap();
        d.borrow_mut().diverted = true;
        d.borrow_mut().tab = 1;
        d.borrow_mut().bar = "board.example".into();
        s.observe(None,&Allow).unwrap();
        s.remember_early(old);
        s.opened.insert("board.example".into());
        s.begin_place("open board.example and play there in incognito");
        let step = crate::agent::early::Certain::Site { host:"board.example".into(), browser:None };
        assert!(s.unopen(&step,std::time::SystemTime::now()));
        s.direct_window("open a new private window and go to board.example",&Allow).unwrap().unwrap();
        assert_eq!(d.borrow().sent,[(2,0)]);
        assert_eq!(d.borrow().system,0);
    }

    #[test]
    fn wrong_window_recovers_only_a_new_tab() {
        let (mut s,d) = setup();
        d.borrow_mut().moved = true;
        let words = "open a new private window and go to board.example";
        s.begin_place(words);
        s.direct_window(words,&Allow).unwrap().unwrap();
        assert_eq!(d.borrow().sent,[(1,0),(1,0)]);
        assert!(!d.borrow().diverted);
        let tabs = s.tabs_before().unwrap();
        s.remember_early(tabs);
        assert!(!s.close_early("board.example"));
    }

    #[test]
    fn redirected_address_and_alias() {
        let (mut s,d) = setup();
        d.borrow_mut().redirects = true;
        s.begin_place("this window");
        go(&mut s).unwrap();
        d.borrow_mut().app = "Google Chrome".into();
        let mut out = Outcome { message:"Opened in Chrome".into(), ok:true };
        s.place_outcome(&mut out);
        assert!(out.ok);
    }

    #[test]
    fn shortcut_requires_browser_evidence() {
        for (gecko,keys) in [(true,"cmd+shift+p"),(false,"cmd+shift+n")] {
            let (mut s,d) = setup();
            d.borrow_mut().gecko = gecko;
            d.borrow_mut().disabled = true;
            s.begin_place("open a new private window");
            assert!(s.run(&Step::Key { keys:keys.into() },&Allow).is_err());
            assert!(s.wants_private_window() && go(&mut s).is_err());
            assert_eq!(d.borrow().system,0);
        }
    }

    #[test]
    fn already_private_and_behind() {
        let (mut s,d) = setup();
        d.borrow_mut().app = "Zen".into();
        d.borrow_mut().marked = true;
        s.nodes.clear();
        s.begin_place("go there in a private window");
        assert!(s.private_place() && !s.wants_private_window());
        assert!(private_controls(&[Node { toolbar:true, ..Node::new("mode","text","Private Browsing: active","") }]));
        let (mut s,d) = setup();
        d.borrow_mut().behind = true;
        s.begin_place("open a new private window");
        s.run(&Step::Menu { id:None,name:"File > New Private Window".into() },&Allow).unwrap();
        go(&mut s).unwrap();
        assert_eq!(d.borrow().sent,[(1,0)]);
    }

    #[test]
    fn a_private_window_behind_is_left_alone() {
        // In another app, and the last window of the browser is a private one: nobody asked for that one.
        let (mut s,d) = setup();
        d.borrow_mut().marked = true;
        s.nodes.clear();
        s.attached = false;
        s.begin_place("open leaf.example and tell me what is new");
        let _ = s.run(&Step::Goto { url:"https://leaf.example/".into(), app:Some("Leaf".into()) },&Allow);
        assert_eq!((d.borrow().system, d.borrow().sent.len()),(1,0));
    }

    #[test]
    fn last_tab_then_private() {
        let (mut s,d) = setup();
        let request = "close this tab and open a new incognito window";
        s.user_request = request.into();
        d.borrow_mut().last = true;
        s.begin_place(request);
        s.run(&Step::Key { keys:"cmd+w".into() },&Allow).unwrap();
        go(&mut s).unwrap();
        assert_eq!(d.borrow().sent,[(1,0)]);
    }

    #[test]
    fn fixed_tab_and_shifted_address() {
        let (mut s,d) = setup();
        s.begin_place("in this window");
        let reads = d.borrow().reads;
        s.before_place_step(&Step::Key { keys:"cmd+l".into() },&Allow).unwrap();
        assert_eq!(d.borrow().reads,reads);
        s.begin_place("in this tab");
        d.borrow_mut().writing = true;
        d.borrow_mut().shift = true;
        go(&mut s).unwrap();
        assert_eq!(d.borrow().sent,[(0,0)]);
    }

    #[test]
    fn private_outcomes_and_scope() {
        let (mut s,_) = setup();
        s.user_request = "in a private window".into();
        assert!(go(&mut s).is_err());
        assert!(!crate::agent::is_private());
        for message in ["Which side?",crate::agent::stands::TIRED] {
            let (mut s,_) = setup();
            let out = with_history(&mut s,"private window",|s| {
                s.asking = message.ends_with('?');
                assert_eq!(crate::agent::public_text("Waiting for your approval"),"Waiting for your approval");
                Ok(Outcome { message:message.into(), ok:true })
            }).unwrap();
            assert_eq!(out.message,message);
            assert!(!crate::agent::is_private());
        }
    }

    #[test]
    fn two_sessions_isolate_privacy_and_clear_on_error_and_panic() {
        use std::sync::{atomic::Ordering::SeqCst, Arc, Barrier};
        let ready = Arc::new(Barrier::new(2));
        let done = Arc::new(Barrier::new(2));
        let (r1, d1) = (ready.clone(), done.clone());
        let private_thread = std::thread::spawn(move || {
            let (mut s, _) = setup();
            with_history(&mut s, "in a private window", |_| {
                r1.wait();
                assert!(crate::agent::is_private());
                assert_eq!(crate::ui::show::plain_step("Opening Notes"), "Working in a private window");
                d1.wait();
                Ok(Outcome { message: "secret".into(), ok: true })
            }).unwrap();
            assert!(!crate::agent::is_private());
            assert!(!s.private_flag().hidden.load(SeqCst));
        });
        let normal_thread = std::thread::spawn(move || {
            let (mut s, _) = setup();
            with_history(&mut s, "open Notes", |_| {
                ready.wait();
                assert!(!crate::agent::is_private());
                assert_eq!(crate::ui::show::plain_step("Opening Notes"), "Opening Notes");
                done.wait();
                Ok(Outcome { message: "Opened Notes.".into(), ok: true })
            }).unwrap();
            assert!(!crate::agent::is_private());
        });
        private_thread.join().unwrap();
        normal_thread.join().unwrap();

        // Cleared on error.
        let (mut s, _) = setup();
        let err = with_history(&mut s, "in a private window", |_| Err("boom".into()));
        assert!(err.is_err());
        assert!(!crate::agent::is_private() && !s.private_flag().hidden.load(SeqCst));

        // Cleared on panic.
        let (mut s, _) = setup();
        let flag = s.private_flag();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = with_history(&mut s, "in a private window", |_| -> Result<Outcome> {
                assert!(crate::agent::is_private());
                panic!("simulated panic");
            });
        }));
        assert!(panicked.is_err());
        assert!(!crate::agent::is_private() && !flag.hidden.load(SeqCst));
    }

    #[test]
    fn progress_belongs_to_the_session() {
        use crate::{agent::Privacy, ui::show};
        let (first, _) = setup();
        let (second, _) = setup();
        let _one = Privacy::enter(&first.private, false);
        show::set_live("Reading");
        {
            let _two = Privacy::enter(&second.private, true);
            show::set_live("Checking");
            assert_eq!(show::answer_status("status").unwrap(), "Working in a private window.");
        }
        let flag = first.private_flag();
        let reply = std::thread::spawn(move || {
            let _watch = Privacy::share(flag);
            show::answer_status("status").unwrap()
        }).join().unwrap();
        assert!(reply.starts_with("Reading"), "{reply}");
    }

    #[test]
    fn helper_thread_shares_session_privacy_until_task_ends() {
        use std::sync::atomic::Ordering::SeqCst;
        let (mut s, _) = setup();
        let flag = s.private_flag();
        let outer = crate::agent::Privacy::enter(&s.private, false);
        let out = with_history(&mut s, "in a private window", |_| {
            let f = flag.clone();
            let (seen, reply) = std::thread::spawn(move || {
                let _watch = crate::agent::Privacy::share(f);
                (crate::agent::is_private(), crate::ui::show::answer_status("Are you stuck?"))
            }).join().unwrap();
            assert!(seen);
            assert_eq!(reply.as_deref(), Some("Working in a private window."));
            // Exiting the helper thread must not clear the session's flag.
            assert!(crate::agent::is_private() && flag.hidden.load(SeqCst));
            Ok(Outcome { message: "secret".into(), ok: true })
        }).unwrap();
        assert_eq!(out.message, "I couldn't complete the private task.");
        // While the outer task guard still covers final message and log writing, privacy stays on.
        assert!(crate::agent::is_private() && flag.hidden.load(SeqCst));
        assert_eq!(crate::agent::public_text("Stopped: secret"), "Stopped in a private window.");
        let f = flag.clone();
        assert!(std::thread::spawn(move || {
            let _watch = crate::agent::Privacy::share(f);
            crate::agent::is_private()
        }).join().unwrap());
        drop(outer);
        assert!(!crate::agent::is_private() && !flag.hidden.load(SeqCst));
    }

    #[test]
    fn short_commands_profiles_and_files() {
        for words in ["open Notes.", "switch to Slack", "check my mail","open a new tab and search X"] {
            let (mut s,_) = setup();
            s.begin_place("this window");
            with_history(&mut s,words,|s| {
                assert!(!s.placed(),"{words}");
                Ok(Outcome { message:"ok".into(), ok:true })
            }).unwrap();
        }
        for words in ["open main.rs in a new window","open config.json in a new window"] {
            let (mut s,_) = setup();
            s.nodes.clear();
            s.begin_place(words);
            assert!(!s.placed());
        }
        for profile in ["work profile","personal profile","guest profile","profile 2"] {
            let (mut s,_) = setup();
            assert!(with_history(&mut s,&format!("open board.example in {profile}"), |_| unreachable!()).is_err());
        }
    }

    #[cfg(target_os="macos")]
    #[test]
    fn stable_window_number() {
        let id = |win:&str| Identity::new(1,2,"Leaf".into(),win.into());
        assert_eq!(stamp(id("42:11").place_id()),stamp(id("42:22").place_id()));
        assert_ne!(stamp(id("42:11").place_id()),stamp(id("43:11").place_id()));
    }

    #[test]
    fn ordinary_open_and_unfinished_speech() {
        let (mut s,d) = setup();
        let reads = d.borrow().reads;
        struct Count(std::cell::Cell<usize>);
        impl Gate for Count {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { unreachable!() }
            fn sleep(&self, d: Duration) -> Result<()> {
                assert_eq!(d, Duration::from_millis(200));
                self.0.set(self.0.get()+1);
                Ok(())
            }
        }
        let count = Count(Default::default());
        s.begin_place("open board.example and play");
        assert_eq!(reads,d.borrow().reads);
        s.passing = true;
        s.run(&Step::Goto { url: "board.example".into(), app: None }, &count).unwrap();
        assert_eq!(reads,d.borrow().reads);
        assert_eq!(count.0.get(),1);
        assert_eq!(d.borrow().system,1);
        use crate::agent::early::{early_ok, Certain};
        assert!(early_ok(&Certain::Site { host: "board.example".into(), browser: None }));
    }
}
