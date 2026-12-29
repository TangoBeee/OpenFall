//! Adding a key or a licence: paste it, and the bar finds out whose it is.
use super::*;

#[derive(Default)]
pub(super) struct Keys { open: bool, text: String, said: String, busy: bool, asked: bool }

impl Keys {
    pub(super) fn done(&mut self, got: &Result<(&'static str, String), String>) {
        self.busy = false;
        self.said = match got { Ok((_, said)) => { self.open = false; said.clone() } Err(e) => e.clone() };
        if got.is_ok() { self.text.clear(); }
    }
}
/// Something that can think, not only direct commands.
pub(super) fn thinks(agents: &serde_json::Value) -> bool {
    agents.as_array().into_iter().flatten().any(|a| a["available"] == true && a["id"] != "local")
}
impl Bar {
    pub(super) fn keys(&mut self, ui: &mut egui::Ui) {
        // Who has no AI yet sees the field at once.
        if !self.keys.asked { (self.keys.asked, self.keys.open) = (true, !thinks(&self.agents)); }
        let plan = crate::providers::plan::address().is_some();
        if !self.keys.open {
            ui.horizontal(|ui| {
                if ui.button(if plan { "Add a licence or key…" } else { "Add a key…" }).clicked() { self.keys.open = true; self.keys.said.clear(); }
                if plan && self.agents.as_array().into_iter().flatten().any(|a| a["id"] == "openfall" && a["available"] == true) && ui.button("Your plan…").clicked() {
                    let (tx, ctx) = (self.send.clone(), ui.ctx().clone());
                    std::thread::spawn(move || { if let Err(e) = crate::providers::plan::open() { let _ = tx.send(Event::Said(e)); ctx.request_repaint(); } });
                }
            });
        } else {
            ui.label(if plan { "Paste your Openfall licence, or a key from OpenAI, Anthropic, Gemini or OpenRouter." } else { "Paste a key from OpenAI, Anthropic, Gemini or OpenRouter. It stays on this computer." });
            ui.horizontal(|ui| {
                let field = ui.add_enabled(!self.keys.busy, egui::TextEdit::singleline(&mut self.keys.text).password(true).desired_width(190.));
                let go = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let save = ui.add_enabled(!self.keys.busy && !self.keys.text.trim().is_empty(), egui::Button::new(if self.keys.busy { "Trying…" } else { "Save" })).clicked();
                if (go || save) && !self.keys.busy && !self.keys.text.trim().is_empty() {
                    self.keys.busy = true; self.keys.said.clear();
                    let (tx, ctx, key) = (self.send.clone(), ui.ctx().clone(), self.keys.text.clone());
                    std::thread::spawn(move || { let _ = tx.send(Event::Key(crate::providers::whose::add(&key))); ctx.request_repaint(); });
                }
                if !self.keys.busy && ui.button("Cancel").clicked() { self.keys.open = false; self.keys.text.clear(); self.keys.said.clear(); }
            });
        }
        if !self.keys.said.is_empty() { ui.label(&self.keys.said); }
    }
}
#[test]
fn direct_commands_alone_do_not_count_as_an_ai() {
    let with = |id: &str, on: bool| serde_json::json!([{"id":"local","available":true},{"id":id,"available":on}]);
    assert!(!thinks(&with("codex", false)) && thinks(&with("openai", true)) && !thinks(&serde_json::Value::Null));
}
#[test]
fn a_refused_key_stays_in_the_field_and_a_good_one_leaves_it() {
    let mut keys = Keys { open: true, text: "sk-made-up".into(), busy: true, ..Default::default() };
    keys.done(&Err("no".into()));
    assert!(keys.open && !keys.busy && keys.said == "no" && !keys.text.is_empty());
    keys.done(&Ok(("openai", "works".into())));
    assert!(!keys.open && keys.said == "works" && keys.text.is_empty());
}
