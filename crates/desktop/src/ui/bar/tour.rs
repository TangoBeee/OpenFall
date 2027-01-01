//! The first start, as on the Mac: on the left what there is to do, on the right a moving picture of it. Hello, which
//! AI thinks, and where Openfall is from now on.
use super::{demo::{self, Scene}, letters::{bold, ink, paper, regular, Sign}, *};
use egui::{pos2, vec2, Rect, UiBuilder};

const SIZE: [f32; 2] = [880., 560.];
const COLUMN: f32 = 440.;
const SIDE: f32 = 40.;
/// Which page is there since when, and which one was there before it.
#[derive(Clone, Copy, Default)]
struct Turn { step: usize, before: usize, at: f64 }

impl Bar {
    pub(super) fn show_tour(&mut self, ctx: &egui::Context) {
        let Some(step) = self.tour else { return };
        // Light or dark like the system, and it stays so while it is open.
        let id = egui::Id::new("welcome");
        let dim = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or_else(|| { let dim = letters::dark(); ctx.data_mut(|d| d.insert_temp(id, dim)); dim });
        let builder = egui::ViewportBuilder::default().with_title("Welcome to Openfall").with_inner_size(SIZE).with_resizable(false).with_maximize_button(false).with_icon(self.icon.clone());
        let builder = super::window::in_the_middle(ctx, builder, "welcome", SIZE);
        let mut end = false;
        letters::page(ctx, dim, |ctx| ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("openfall-welcome"), builder, |ctx, _| {
            end = ctx.input(|i| i.viewport().close_requested());
            super::window::in_front(ctx, "welcome");
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(paper(dim))).show(ctx, |ui| self.tour_page(ui, dim, step, &mut end));
        }));
        if end {
            ctx.data_mut(|d| { d.remove::<bool>(id); d.remove::<Turn>(id); });
            self.tour = None;
            self.welcomed();
            (self.typing, self.focus_input) = (true, true);
        }
    }

    fn tour_page(&mut self, ui: &mut egui::Ui, dim: bool, step: usize, end: &mut bool) {
        let (now, still, id) = (ui.input(|i| i.time), place::still(), egui::Id::new("welcome"));
        let all = ui.max_rect();
        let mut turn = ui.data(|d| d.get_temp::<Turn>(id)).unwrap_or(Turn { at: now, ..Turn::default() });
        if turn.step != step { turn = Turn { step, before: turn.step, at: now }; }
        ui.data_mut(|d| d.insert_temp(id, turn));
        let since = now - turn.at;

        // The picture gives way to the next one.
        let agents = self.agents.clone();
        let name = |id: &str| agents.as_array().into_iter().flatten().find(|a| a["id"] == id).and_then(|a| a["name"].as_str()).unwrap_or_default().to_owned();
        let (provider, shortcut) = (self.provider.clone(), self.shortcut);
        let scene = |step: usize| match step {
            0 => Scene::Job,
            1 => Scene::Brain { name: if provider == "local" { String::new() } else { name(&provider) }, near: ["ollama", "lmstudio"].contains(&provider.as_str()) },
            _ => Scene::Keys(shortcut.to_owned()),
        };
        let picture = Rect::from_min_size(pos2(all.right() - 12. - demo::SIZE.x, all.top() + 12.), demo::SIZE);
        let clock = (!still).then_some(since);
        let fresh = if still { 1. } else { (since / 0.2).clamp(0., 1.) as f32 };
        if fresh < 1. && turn.before != step { demo::draw(ui.painter(), picture, &scene(turn.before), dim, None); }
        let mut p = ui.painter().clone();
        p.multiply_opacity(fresh);
        demo::draw(&p, picture, &scene(step), dim, clock);

        // The bird sits above the pages; on the last one an arrow points to where it is now.
        let perch = Rect::from_min_size(all.min + vec2(SIDE, 52.), vec2(46., 46.));
        ui.painter().rect_filled(perch, 12., island::NIGHT);
        if step < 2 {
            // Two beats and a small hop: hello.
            let t = if still || since > 0.75 { 0. } else { since / 0.75 };
            let beat = ((t * 2.).fract() * std::f64::consts::PI).sin() as f32;
            island::bird(ui.painter(), perch.center() - vec2(0., 3.6 * (t * std::f64::consts::PI).sin() as f32), 28., beat, None);
        } else {
            let bob = if still { 0. } else { 0.5 - 2.5 * (now * std::f64::consts::PI / 0.7).cos() as f32 };
            Sign::Up.draw(ui.painter(), perch.center() - vec2(0., bob), 23., island::IVORY);
        }

        // Everything on it comes from the side where the page comes from, one thing after the other.
        let way = if still { 0. } else if step >= turn.before { 34. } else { -34. };
        let comes = |i: usize| { let t = since - 0.05 - 0.035 * i as f64; if still { (0., 1.) } else { (way * island::left(t, 0.45), (t / 0.24).clamp(0., 1.) as f32) } };
        let wide = COLUMN - 2. * SIDE;
        let (title, about, size) = match step {
            0 => ("Hi, I’m Openfall", "Tell me what you need done. I do it on this computer, in your own apps, while you watch.", 36.),
            1 => ("Which AI thinks for me?", "You can change it any time in Settings.", 28.),
            _ => ("I’m up there now", "At the top of your screen. Type there, or talk with the microphone on. Try one of these:", 28.),
        };
        let mut y = all.top() + if step == 0 { 176. } else { 118. };
        for (i, (text, font, part, gap)) in [(title, bold(size), 1., 7.), (about, regular(if step == 0 { 15.5 } else { 14. }), 0.7, 18.)].into_iter().enumerate() {
            let (x, seen) = comes(i);
            let mut job = egui::text::LayoutJob::simple(text.into(), font, ink(dim, part), wide);
            // Large letters stand too far apart.
            for s in &mut job.sections { if size > 20. && i == 0 { s.format.extra_letter_spacing = -0.4; } }
            let words = ui.fonts(|f| f.layout_job(job));
            let mut p = ui.painter().clone();
            p.multiply_opacity(seen);
            let high = words.size().y;
            p.galley(pos2(all.left() + SIDE + x, y), words, ink(dim, part));
            y += high + gap;
        }
        if step > 0 {
            let (x, seen) = comes(2);
            let place = Rect::from_min_max(pos2(all.left() + SIDE + x, y), pos2(all.left() + SIDE + x + wide, all.bottom() - 78.));
            ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                ui.set_opacity(seen);
                if step == 1 { self.which_ai(ui, dim) } else { self.try_it(ui, end) }
            });
        }

        // The buttons stand still.
        let ready = self.provider != "local";
        let (on, look) = match step { 0 => ("Let’s go", controls::Look::Main), 1 if ready => ("Continue", controls::Look::Main), 1 => ("Later", controls::Look::Soft), _ => ("Done", controls::Look::Main) };
        let foot = all.bottom() - 64.;
        let navigating = ui.memory(|m| m.focused().is_none());
        let next = controls::key(ui, Rect::from_min_size(pos2(all.left() + COLUMN - SIDE - 116., foot), vec2(116., 36.)), on, look).clicked()
            || navigating && ui.input(|i| i.key_pressed(egui::Key::Enter) || step < 2 && i.key_pressed(egui::Key::ArrowRight));
        let back = controls::key(ui, Rect::from_min_size(pos2(all.left() + 25., foot), vec2(62., 36.)), if step == 0 { "Skip" } else { "Back" }, controls::Look::Plain).clicked()
            || navigating && ui.input(|i| i.key_pressed(egui::Key::Escape) || step > 0 && i.key_pressed(egui::Key::ArrowLeft));
        controls::dots(ui, pos2(all.left() + COLUMN / 2., foot + 18.), 3, step);
        if next { if step < 2 { self.tour = Some(step + 1); } else { *end = true; } ui.ctx().request_repaint(); }
        if back { if step > 0 { self.tour = Some(step - 1); } else { *end = true; } ui.ctx().request_repaint(); }
        if !still {
            let quiet = since > 1. && step < 2 && demo::rests(&scene(step), since);
            if !quiet { ui.ctx().request_repaint_after(Duration::from_millis(16)); }
            else if step == 0 { ui.ctx().request_repaint_after(Duration::from_secs_f64(9.8 - since % 10.5)); }
        }
    }
    fn which_ai(&mut self, ui: &mut egui::Ui, dim: bool) {
        controls::buttons(ui);
        let ready: Vec<(String, String)> = self.agents.as_array().into_iter().flatten().filter(|a| a["available"] == true && a["id"] != "local")
            .map(|a| (a["id"].as_str().unwrap_or_default().to_owned(), a["name"].as_str().unwrap_or_default().to_owned())).collect();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if !ready.is_empty() {
                egui::Frame::new().fill(ink(dim, 0.045)).corner_radius(14).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    for (i, (id, name)) in ready.into_iter().enumerate() {
                        let (sign, why) = match id.as_str() {
                            "openfall" => (Sign::Cloud, "The AI is included in your plan"),
                            "codex" | "claude" => (Sign::Terminal, "With your own sign-in"), "chatgpt" => (Sign::Chats, "With your own sign-in"),
                            "ollama" | "lmstudio" => (Sign::Screen, "On this computer: nothing leaves it"),
                            "openai" | "anthropic" | "gemini" | "gemini-live" | "openrouter" => (Sign::Key, "Your API key"), _ => (Sign::Spark, "Ready to use"),
                        };
                        if controls::choice(ui, Some(sign), self.provider == id, &name, why, i == 0).clicked() { (self.provider, self.model) = (id, String::new()); }
                    }
                });
                ui.add_space(6.);
            }
            controls::card(ui).show(ui, |ui| { ui.set_width(ui.available_width()); controls::rows(ui, |ui| self.keys(ui)); });
        });
    }
    fn try_it(&mut self, ui: &mut egui::Ui, end: &mut bool) {
        for (sign, request) in [(Sign::Moon, "Explain how an eclipse works"), (Sign::Film, "Compare this year’s three best films"), (Sign::Alarm, "Remind me in 2 minutes to stretch")] {
            if controls::trial(ui, sign, request).clicked() { self.submit_text(request.into(), false); *end = true; }
        }
    }
}
