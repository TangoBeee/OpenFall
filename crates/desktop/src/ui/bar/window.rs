//! The window of the bar: what Openfall did, and every setting on a page of its own. The panel under
//! the bar keeps only what is needed at once.
use super::{activity::{Activity, Press}, *};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum Page { #[default] Activity, Agent, Voice, Look, Tasks, Memory, Tools, System }
impl Page {
    const ALL: [(Page, &'static str); 8] = [(Page::Activity, "Activity"), (Page::Agent, "Agent"), (Page::Voice, "Voice"), (Page::Look, "Shortcut and look"), (Page::Tasks, "Tasks"), (Page::Memory, "Memory"), (Page::Tools, "Connections"), (Page::System, "Updates and bar")];
    fn sign(self) -> controls::Sign {
        use controls::Sign::*;
        match self { Page::Activity => Bars, Page::Agent => Mind, Page::Voice => Voice, Page::Look => Keys, Page::Tasks => List, Page::Memory => Book, Page::Tools => Plug, Page::System => Gear }
    }
}
#[derive(Default)]
pub(super) struct Window { pub open: bool, pub page: Page, pub activity: Activity, busy: bool, before: String }

/// "Open Openfall settings", "show my Openfall activity": the page that is meant, when the sentence says nothing else.
pub(super) fn wish(text: &str) -> Option<Page> {
    const POLITE: &str = " please now the me hey hi ok okay can could you open show your my openfall openfall's of in and to go ";
    const SETTINGS: &str = " settings setting preferences options ";
    const REST: &str = " activity history dashboard window ";
    let text = text.to_lowercase().replace('\u{2019}', "'");
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
    let is = |list: &str, w: &str| list.contains(&format!(" {w} "));
    // Settings of what? Only Openfall's own open this window.
    if words.len() > 10 || !words.iter().any(|w| is(" openfall openfall's ", w)) || !words.iter().any(|w| is(" open show go ", w)) { return None; }
    let rest: Vec<&str> = words.into_iter().filter(|w| !is(POLITE, w)).collect();
    if rest.is_empty() || !rest.iter().all(|w| is(SETTINGS, w) || is(REST, w)) { return None; }
    Some(if rest.iter().any(|w| is(SETTINGS, w)) { Page::Agent } else { Page::Activity })
}

/// A part of a page: its name, and what belongs to it.
pub(super) fn part(ui: &mut egui::Ui, name: impl Into<String>, add: impl FnOnce(&mut egui::Ui)) {
    let name = name.into();
    ui.add_space(12.);
    ui.label(egui::RichText::new(&name).size(12.5).weak());
    controls::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.push_id(name, add);
    });
}

impl Bar {
    pub(super) fn open_window(&mut self, page: Page) {
        (self.window.open, self.window.page) = (true, page);
        // The answer to an earlier request does not belong to a setting.
        self.window.before.clone_from(&self.result);
        self.extras.refresh();
        self.refresh_waiting();
        self.instructions_draft = crate::agent::instructions::load();
        self.memory_facts = crate::agent::memory::Memory::load().all_facts();
        self.read_activity();
    }
    fn read_activity(&mut self) {
        self.window.activity.tasks = crate::agent::diary::overview();
        self.window.activity.days = crate::providers::usage::by_day(14);
    }
    pub(super) fn show_window(&mut self, ctx: &egui::Context) {
        if !self.window.open { return; }
        // A task that has just ended is in the log now.
        let busy = !self.procs.is_empty();
        if std::mem::replace(&mut self.window.busy, busy) && !busy { self.read_activity(); self.extras.refresh(); }
        let builder = egui::ViewportBuilder::default().with_title("Openfall").with_inner_size([820., 620.]).with_min_inner_size([640., 420.]).with_icon(self.icon.clone());
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("openfall-window"), builder, |ctx, kind| {
            if ctx.input(|i| i.viewport().close_requested()) { self.window.open = false; }
            if kind == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new("Openfall").open(&mut open).show(ctx, |ui| { ui.horizontal_wrapped(|ui| self.page_names(ui)); self.page(ui); });
                self.window.open &= open;
                return;
            }
            egui::SidePanel::left("pages").resizable(false).exact_width(196.).show_separator_line(false).frame(egui::Frame::new().fill(controls::SIDE).inner_margin(12.)).show(ctx, |ui| {
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    let (mark, _) = ui.allocate_exact_size(egui::vec2(36., 30.), egui::Sense::hover());
                    island::bird(ui.painter(), mark.center(), 22., 0.);
                    ui.label(egui::RichText::new("Openfall").size(16.).strong());
                });
                ui.add_space(8.);
                ui.spacing_mut().item_spacing.y = 3.;
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| self.page_names(ui));
            });
            egui::CentralPanel::default().frame(egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(26, 22))).show(ctx, |ui| {
                // Each page begins at its top.
                egui::ScrollArea::vertical().id_salt(self.window.page as u8).auto_shrink(false).show(ui, |ui| self.page(ui));
            });
        });
    }
    fn page_names(&mut self, ui: &mut egui::Ui) {
        for (page, name) in Page::ALL {
            if controls::tab(ui, self.window.page == page, page.sign(), name).clicked() && self.window.page != page { self.open_window(page); }
        }
    }
    fn page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // The faint words are made from this colour: from the usual one they would be too faint to read.
        ui.visuals_mut().override_text_color = Some(egui::Color32::from_gray(if ui.visuals().dark_mode { 228 } else { 38 }));
        let free = self.procs.is_empty() && self.live.is_none() && !self.is_listening();
        let mut start = None;
        ui.label(egui::RichText::new(Page::ALL.iter().find(|(p, _)| *p == self.window.page).map_or("", |(_, n)| *n)).size(24.));
        ui.add_space(4.);
        match self.window.page {
            Page::Activity => match self.window.activity.show(ui, self.extras.memory_on, |t| drawable(&ctx, t)) {
                Some(Press::Clear) => { crate::agent::diary::clear(); self.window.activity.open = None; self.read_activity(); }
                Some(Press::Open(id)) => self.window.activity.open = if self.window.activity.open.as_ref().is_some_and(|(o, _)| *o == id) { None } else { let steps = crate::agent::diary::one(&id); Some((id, steps)) },
                None => {}
            },
            Page::Agent => {
                part(ui, "Agent and model", |ui| { ui.add_enabled_ui(free, |ui| self.agent_choice(ui)); });
                part(ui, "Add another", |ui| self.keys(ui));
                part(ui, "Model on this computer", |ui| { ui.add_enabled_ui(free, |ui| self.local_model(ui)); });
                self.extras.draw_spending(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
                part(ui, "What it sees", |ui| { ui.add_enabled_ui(free, |ui| self.seeing(ui)); });
            }
            Page::Voice => { self.typing_choice(ui); self.voice_setting(ui); }
            Page::Look => { self.shortcut_choice(ui); self.look_setting(ui); }
            Page::Tasks => {
                if self.live.is_none() { part(ui, "Without being asked", |ui| { self.auto_mode(ui); if !self.offers { self.automatic_mode(ui); } }); }
                if !self.waiting_tasks.is_empty() { part(ui, "Later", |ui| self.waiting(ui)); }
                self.extras.draw_preview_mode(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
                part(ui, "Shown once, done again", |ui| self.watch.draw_menu(ui, &mut self.result, &self.send, &ctx, &mut start));
                self.extras.draw_workflows(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
            }
            Page::Memory => {
                self.extras.draw_memory(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
                self.instructions(ui);
                self.extras.draw_app_notes(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
                part(ui, "Your other devices", |ui| if ui.button("Linked devices…").clicked() { self.linked.open = true; });
            }
            Page::Tools => {
                #[cfg(feature = "realtime")]
                part(ui, "Browser extension", |ui| self.extension(ui));
                self.extras.draw_external_tools(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
            }
            Page::System => {
                part(ui, "Updates", |ui| { self.updates(ui); ui.weak(concat!("Version ", env!("CARGO_PKG_VERSION"))); });
                part(ui, "Bar", |ui| { self.monitor_choice(ui); });
            }
        }
        if self.window.page != Page::Activity && !self.result.is_empty() && self.result != self.window.before {
            ui.add_space(14.);
            ui.label(drawable(&ctx, &self.result));
        }
        if let Some(line) = start {
            // A task needs the app the person was in, not this window.
            (self.window.open, self.expanded) = (false, false);
            let cmds = self.tasks.start_task(&line, false);
            self.apply_cmds(cmds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_its_own_settings_open_the_window() {
        for said in ["Open Openfall settings", "show me the Openfall settings please", "open your settings in Openfall"] { assert_eq!(wish(said), Some(Page::Agent), "{said}"); }
        for said in ["show my Openfall activity", "open the Openfall window", "Openfall, show your history"] { assert_eq!(wish(said), Some(Page::Activity), "{said}"); }
        for said in ["open settings", "open the display settings", "open Openfall", "show my history", "open Openfall settings and turn on auto mode", "Openfall, open the settings of Firefox", ""] { assert_eq!(wish(said), None, "{said}"); }
    }
}
