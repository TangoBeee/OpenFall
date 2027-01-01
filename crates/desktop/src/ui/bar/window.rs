//! The window of the bar: what Openfall did, and every setting on a page of its own. The panel under
//! the bar keeps only what is needed at once.
use super::{activity::{Activity, Press}, *};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum Page { #[default] Activity, Agent, Voice, Look, Tasks, Memory, Tools, System }
impl Page {
    const ALL: [(Page, &'static str); 8] = [(Page::Activity, "Activity"), (Page::Agent, "Agent"), (Page::Voice, "Voice"), (Page::Look, "Shortcut and look"), (Page::Tasks, "Tasks"), (Page::Memory, "Memory"), (Page::Tools, "Connections"), (Page::System, "Updates")];
    fn sign(self) -> letters::Sign {
        use letters::Sign::*;
        match self { Page::Activity => Bars, Page::Agent => Person, Page::Voice => Wave, Page::Look => Keys, Page::Tasks => List, Page::Memory => Mind, Page::Tools => Puzzle, Page::System => Shield }
    }
}
#[derive(Default)]
pub(super) struct Window { pub open: bool, asked: bool, dim: Option<bool>, pub page: Page, pub activity: Activity, busy: bool, before: String }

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

/// A part of a page: its name, if it needs one, and the lines that belong to it.
pub(super) fn part(ui: &mut egui::Ui, name: impl Into<String>, add: impl FnOnce(&mut egui::Ui)) {
    let name = name.into();
    let first = ui.min_rect().height() < 1.;
    ui.spacing_mut().item_spacing.y = 0.;
    if !first { ui.add_space(if name.is_empty() { 10. } else { 30. }); }
    if !name.is_empty() {
        controls::heading(ui, &name);
    }
    controls::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.push_id(name, |ui| controls::rows(ui, add));
    });
}

/// In the middle of the first screen. Some desktops would put it into the corner, under the island.
/// Asked once for each window: afterwards it stays where the person puts it.
pub(super) fn in_the_middle(ctx: &egui::Context, builder: egui::ViewportBuilder, name: &str, [wide, high]: [f32; 2]) -> egui::ViewportBuilder {
    let id = egui::Id::new(("place of", name));
    let at = ctx.data(|d| d.get_temp::<egui::Pos2>(id)).or_else(|| {
        // Not from the island: its window may be about to get its place.
        let (_, [x, y, w, h]) = crate::platform::displays().into_iter().next()?;
        let k = ctx.pixels_per_point();
        let [x, y, w, h] = [x, y, w, h].map(|n| n as f32 / k);
        let at = egui::pos2((x + (w - wide) / 2.).round(), (y + ((h - high) / 2.).max(60.)).round());
        ctx.data_mut(|d| d.insert_temp(id, at));
        Some(at)
    });
    match at { Some(at) => builder.with_position(at), None => builder }
}

/// A window that the person asked for takes the keyboard when it opens. GNOME would only say that it is ready, and Windows
/// opens it behind the others after a click on the tray.
pub(super) fn in_front(ctx: &egui::Context, name: &str) {
    let (id, now) = (egui::Id::new(("opened", name)), ctx.input(|i| i.time));
    let since = ctx.data_mut(|d| *d.get_temp_mut_or(id, now));
    if now - since < 0.5 && !ctx.input(|i| i.focused) { ctx.send_viewport_cmd(egui::ViewportCommand::Focus); }
}
/// It is not open, so the next time is a new one.
pub(super) fn is_shut(ctx: &egui::Context, name: &str) { ctx.data_mut(|d| d.remove::<f64>(egui::Id::new(("opened", name)))); }

impl Bar {
    pub(super) fn open_window(&mut self, page: Page) {
        (self.window.open, self.window.page, self.window.asked) = (true, page, true);
        // What hangs from the island would cover it.
        (self.expanded, self.offers) = (false, false);
        // The answer to an earlier request does not belong to a setting.
        self.window.before.clone_from(&self.result);
        self.extras.refresh();
        if page == Page::Tasks { self.watch.refresh(); }
        self.refresh_waiting();
        self.instructions_draft = crate::agent::instructions::load();
        self.instructions_saved.clone_from(&self.instructions_draft);
        self.read_memory();
        self.read_activity();
    }
    fn read_activity(&mut self) {
        self.window.activity.tasks = crate::agent::diary::overview();
        self.window.activity.days = crate::providers::usage::by_day(14);
    }
    pub(super) fn show_window(&mut self, ctx: &egui::Context) {
        if !self.window.open { is_shut(ctx, "window"); return; }
        let asked = std::mem::take(&mut self.window.asked);
        if asked { is_shut(ctx, "window"); }
        // A task that has just ended is in the log now.
        let busy = !self.procs.is_empty();
        if std::mem::replace(&mut self.window.busy, busy) && !busy { self.read_activity(); self.extras.refresh(); }
        let dim = *self.window.dim.get_or_insert_with(letters::dark);
        let builder = egui::ViewportBuilder::default().with_title("Openfall").with_inner_size([820., 600.]).with_min_inner_size([680., 440.]).with_icon(self.icon.clone());
        let builder = in_the_middle(ctx, builder, "window", [820., 600.]);
        letters::page(ctx, dim, |ctx| ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("openfall-window"), builder, |ctx, kind| {
            if !ctx.wants_keyboard_input() {
                let step = ctx.input(|i| i.key_pressed(egui::Key::ArrowDown) as isize - i.key_pressed(egui::Key::ArrowUp) as isize);
                if step != 0 {
                    let index = self.window.page as usize;
                    if let Some(&(page, _)) = Page::ALL.get(index.saturating_add_signed(step)).filter(|(p, _)| *p != self.window.page) { self.open_window(page); }
                }
            }
            if ctx.input(|i| i.viewport().close_requested() || i.modifiers.command && i.key_pressed(egui::Key::W)) { (self.window.open, self.window.dim) = (false, None); }
            if asked { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false)); }
            in_front(ctx, "window");
            if kind == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new("Openfall").open(&mut open).show(ctx, |ui| { ui.horizontal_wrapped(|ui| self.page_names(ui)); self.page(ui); });
                self.window.open &= open;
                return;
            }
            egui::SidePanel::left("pages").resizable(false).exact_width(214.).show_separator_line(false).frame(egui::Frame::new().fill(if dim { egui::Color32::from_rgb(40, 40, 42) } else { egui::Color32::from_rgb(240, 240, 242) }).inner_margin(10.)).show(ctx, |ui| {
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    let (mark, _) = ui.allocate_exact_size(egui::vec2(34., 30.), egui::Sense::hover());
                    ui.painter().rect_filled(egui::Rect::from_center_size(mark.center(), egui::vec2(26., 26.)), 7., island::NIGHT);
                    island::bird(ui.painter(), mark.center(), 17., 0., None);
                    ui.label(egui::RichText::new("Openfall").font(letters::bold(14.)));
                });
                ui.add_space(8.);
                ui.spacing_mut().item_spacing.y = 2.;
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| self.page_names(ui));
            });
            egui::CentralPanel::default().frame(egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin { left: 24, right: 14, top: 18, bottom: 0 })).show(ctx, |ui| {
                // Each page begins at its top.
                egui::ScrollArea::vertical().id_salt(self.window.page as u8).auto_shrink(false).show(ui, |ui| {
                    egui::Frame::new().inner_margin(egui::Margin { right: 10, bottom: 24, ..Default::default() }).show(ui, |ui| { ui.set_max_width(ui.available_width().min(712.)); self.page(ui) });
                });
            });
        }));
    }
    fn page_names(&mut self, ui: &mut egui::Ui) {
        for (page, name) in Page::ALL {
            if controls::tab(ui, self.window.page == page, page.sign(), name).clicked() && self.window.page != page { self.open_window(page); }
        }
    }
    fn page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let free = self.procs.is_empty() && self.live.is_none();
        let mut start = None;
        controls::buttons(ui);
        let busy_for_log = !self.procs.is_empty() || self.live.is_some();
        match self.window.page {
            Page::Activity => match self.window.activity.show(ui, self.extras.memory_on, busy_for_log, |t| drawable(&ctx, t)) {
                Some(Press::Clear) => { crate::agent::diary::clear(); self.window.activity.open = None; self.read_activity(); }
                Some(Press::Open(id)) => self.window.activity.open = if self.window.activity.open.as_ref().is_some_and(|(o, _)| *o == id) { None } else { let steps = crate::agent::diary::one(&id); Some((id, steps)) },
                None => {}
            },
            Page::Agent => {
                part(ui, "", |ui| { ui.add_enabled_ui(free, |ui| self.agent_choice(ui)); });
                part(ui, "Add another", |ui| {
                    self.keys(ui);
                    ui.add_enabled_ui(free, |ui| self.local_model(ui));
                    if !self.keys.wrong() && controls::line(ui, "Something new installed or started?", "", |ui| ui.button("Look again").clicked()) { self.agents = crate::providers::models::catalog(); }
                });
                part(ui, "Cost", |ui| {
                    self.extras.draw_spending(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
                    self.plan_line(ui);
                });
                part(ui, "What it works on", |ui| { ui.add_enabled_ui(free, |ui| self.seeing(ui)); });
            }
            Page::Voice => { self.voice_setting(ui); self.typing_choice(ui); }
            Page::Look => { self.shortcut_choice(ui); self.look_setting(ui); self.monitor_choice(ui); }
            Page::Tasks => {
                part(ui, "", |ui| {
                    if self.live.is_none() { self.auto_mode(ui); }
                    self.extras.draw_preview_mode(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
                });
                part(ui, "Later", |ui| {
                    if self.live.is_none() { self.automatic_mode(ui); }
                    self.waiting(ui);
                });
                part(ui, "Shown once, done again", |ui| self.watch.draw_menu(ui, &mut self.result, &self.send, &ctx, &mut start));
                self.extras.draw_workflows(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
            }
            Page::Memory => {
                self.extras.draw_memory(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
                self.instructions(ui);
                self.extras.draw_app_notes(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
                self.remembered(ui);
                part(ui, "", |ui| if controls::line(ui, "Use it on your other devices", "Off until you link one", |ui| ui.button("Linked devices…").clicked()) { self.linked.open = true; });
            }
            Page::Tools => {
                #[cfg(feature = "realtime")]
                part(ui, "Browser extension", |ui| self.extension(ui));
                self.extras.draw_external_tools(ui, &mut menu::MenuCtx { result: &mut self.result, memory_facts: &mut self.memory_facts, start_task: &mut start });
            }
            Page::System => {
                part(ui, "Updates", |ui| { self.updates(ui); controls::line(ui, "Version", "", |ui| controls::told(ui, env!("CARGO_PKG_VERSION"))); });
                part(ui, "", |ui| if controls::line(ui, "Quick tour", "", |ui| ui.add_enabled(free, egui::Button::new("Start")).clicked()) { (self.tour, self.window.open) = (Some(0), false); });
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
