//! The first start: hello, which AI thinks, and where Openfall is from now on.
use super::*;

impl Bar {
    pub(super) fn show_tour(&mut self, ctx: &egui::Context) {
        let Some(step) = self.tour else { return };
        let builder = egui::ViewportBuilder::default().with_title("Welcome to Openfall").with_inner_size([820., 500.]).with_resizable(false).with_icon(self.icon.clone());
        let mut end = false;
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("openfall-welcome"), builder, |ctx, _| {
            end = ctx.input(|i| i.viewport().close_requested());
            egui::CentralPanel::default().frame(egui::Frame::central_panel(&ctx.style()).inner_margin(24.)).show(ctx, |ui| {
                let all = ui.max_rect();
                let picture = egui::Rect::from_min_max(egui::pos2(all.right() - 360., all.top()), all.max);
                let still = place::still();
                controls::scene(ui.painter(), picture, step, self.shortcut, (!still).then(|| ctx.input(|i| i.time)));
                if !still { ctx.request_repaint_after(Duration::from_millis(33)); }
                let words = egui::Rect::from_min_max(all.min, egui::pos2(picture.left() - 28., all.bottom()));
                ui.scope_builder(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(words.min + egui::vec2(8., 18.), words.max - egui::vec2(0., 50.))), |ui| {
                    ui.spacing_mut().item_spacing.y = 10.;
                    match step { 0 => self.hello(ui), 1 => self.which_ai(ui), _ => self.try_it(ui, &mut end) }
                });
                let foot = egui::Rect::from_min_max(egui::pos2(words.left() + 8., words.bottom() - 38.), words.max);
                ui.scope_builder(egui::UiBuilder::new().max_rect(foot).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                    if step < 2 { if island::main_button(ui, if step == 0 { "Let’s go" } else { "Continue" }).clicked() { self.tour = Some(step + 1); } }
                    else if island::main_button(ui, "Done").clicked() { end = true; }
                    if step > 0 && ui.button("Back").clicked() { self.tour = Some(step - 1); }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| for i in (0..3).rev() {
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, island::IVORY.gamma_multiply(if i == step { 1. } else { 0.25 }));
                    });
                });
            });
        });
        if end {
            self.tour = None;
            self.welcomed();
            (self.typing, self.focus_input) = (true, true);
        }
    }
    fn hello(&mut self, ui: &mut egui::Ui) {
        ui.add_space(70.);
        ui.label(egui::RichText::new("Hi, I’m Openfall").size(32.));
        ui.label(egui::RichText::new("Tell me what you need done. I do it on this computer, in your own apps, while you watch.").size(16.).weak());
    }
    fn which_ai(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Which AI thinks for me?").size(26.));
        ui.weak("You can change it any time in Settings.");
        let ready: Vec<(String, String)> = self.agents.as_array().into_iter().flatten().filter(|a| a["available"] == true && a["id"] != "local")
            .map(|a| (a["id"].as_str().unwrap_or_default().to_owned(), a["name"].as_str().unwrap_or_default().to_owned())).collect();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (id, name) in ready {
                let why = match id.as_str() {
                    "openfall" => "The AI is included in your plan", "codex" | "claude" | "chatgpt" => "With your own sign-in",
                    "ollama" | "lmstudio" => "On this computer: nothing leaves it", "openai" | "anthropic" | "gemini" | "gemini-live" | "openrouter" => "Your API key", _ => "Ready to use",
                };
                if controls::row(ui, self.provider == id, &name, why).clicked() { (self.provider, self.model) = (id, String::new()); }
            }
            ui.add_space(4.);
            self.keys(ui);
        });
    }
    fn try_it(&mut self, ui: &mut egui::Ui, end: &mut bool) {
        ui.label(egui::RichText::new("I’m up there now").size(26.));
        let key = if self.shortcut == "Off" { String::new() } else { format!(" {} opens me in any app.", self.shortcut.replace('-', " + ")) };
        ui.label(format!("At the top of your screen.{key} Say “stop” or press Escape twice to stop me."));
        ui.add_space(6.);
        ui.weak("Try one of these:");
        for request in ["Explain how an eclipse works", "Compare this year’s three best films", "Remind me in 2 minutes to stretch"] {
            if controls::row(ui, false, request, "").clicked() { self.submit_text(request.into(), false); *end = true; }
        }
    }
}
