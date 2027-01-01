//! Adding a key or a licence: paste it, and the bar finds out whose it is.
use super::*;

#[derive(Default)]
pub(super) struct Keys { open: bool, text: String, said: String, busy: bool, asked: bool,
    /// The AI could not go on, and what was asked then, if nothing of it was done.
    trouble: Option<Option<String>> }

impl Keys {
    pub(super) fn trouble(&mut self, again: Option<String>) {
        (self.trouble, self.asked, self.open) = (Some(again), true, true);
        self.said.clear();
    }
    pub(super) fn wrong(&self) -> bool { self.trouble.is_some() }
    #[cfg(feature = "realtime")]
    pub(super) fn told(&mut self, said: String) { self.said = said; }
    /// Something else is asked now.
    pub(super) fn settled(&mut self) { self.trouble = None; }
    /// Gives back what is to be asked once more.
    pub(super) fn done(&mut self, got: &Result<(&'static str, String), String>) -> Option<String> {
        self.busy = false;
        self.said = match got { Ok((_, said)) => { self.open = false; said.clone() } Err(e) => e.clone() };
        if got.is_err() { return None; }
        self.text.clear();
        self.trouble.take().flatten()
    }
}
impl Bar {
    pub(super) fn plan_line(&mut self, ui: &mut egui::Ui) {
        let has = self.agents.as_array().into_iter().flatten().any(|a| a["id"] == "openfall" && a["available"] == true);
        if has && crate::providers::plan::address().is_some() && controls::line(ui, "Your plan", "", |ui| ui.button("Open…").clicked()) {
            let (tx, ctx) = (self.send.clone(), ui.ctx().clone());
            std::thread::spawn(move || { if let Err(e) = crate::providers::plan::open() { let _ = tx.send(Event::Said(e)); ctx.request_repaint(); } });
        }
    }
}
/// Something that can think, not only direct commands.
pub(super) fn thinks(agents: &serde_json::Value) -> bool {
    agents.as_array().into_iter().flatten().any(|a| a["available"] == true && a["id"] != "local")
}
pub(super) fn first_that_thinks(agents: &serde_json::Value) -> Option<String> {
    agents.as_array()?.iter().find(|a| a["available"] == true && a["id"] != "local")?["id"].as_str().map(str::to_owned)
}
impl Bar {
    pub(super) fn keys(&mut self, ui: &mut egui::Ui) {
        // Who has no AI yet sees the field at once.
        if !self.keys.asked { (self.keys.asked, self.keys.open) = (true, !thinks(&self.agents)); }
        let plan = crate::providers::plan::address().is_some();
        if !self.keys.open {
            if controls::line(ui, if plan { "API key or licence" } else { "API key" }, "", |ui| ui.button("Add…").clicked()) { self.keys.open = true; self.keys.said.clear(); }
        } else { controls::block(ui, |ui| {
            ui.label(if plan { "Paste your Openfall licence, or a key from OpenAI, Anthropic, Gemini or OpenRouter." } else { "Paste a key from OpenAI, Anthropic, Gemini or OpenRouter. It stays on this computer." });
            ui.horizontal(|ui| {
                let edit = controls::field(ui, &mut self.keys.text, "Your key").password(true).desired_width(240.);
                let field = ui.add_enabled(!self.keys.busy, edit);
                let go = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let save = ui.add_enabled(!self.keys.busy && !self.keys.text.trim().is_empty(), egui::Button::new(if self.keys.busy { "Trying…" } else { "Save" })).clicked();
                if (go || save) && !self.keys.busy && !self.keys.text.trim().is_empty() {
                    self.keys.busy = true; self.keys.said.clear();
                    let (tx, ctx, key) = (self.send.clone(), ui.ctx().clone(), self.keys.text.clone());
                    std::thread::spawn(move || { let _ = tx.send(Event::Key(crate::providers::whose::add(&key))); ctx.request_repaint(); });
                }
                if !self.keys.busy && (thinks(&self.agents) || !self.keys.text.is_empty()) && ui.button("Cancel").clicked() { self.keys.open = false; self.keys.text.clear(); self.keys.said.clear(); }
            });
        }); }
        #[cfg(feature = "realtime")]
        {
            let has = |id: &str| self.agents.as_array().into_iter().flatten().any(|a| a["id"] == id && a["available"] == true);
            let (mut start, mut leave) = (None, false);
            controls::line(ui, "ChatGPT", "", |ui| if has("chatgpt") {
                leave = ui.button("Sign out").clicked();
                if ui.button("Usage…").clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab("https://chatgpt.com/settings/usage")); }
            } else if ui.button("Sign in…").clicked() { start = Some("chatgpt"); });
            for (id, name) in [("openrouter", "OpenRouter"), ("claude", "Claude Code"), ("codex", "Codex")] {
                controls::line(ui, name, "", |ui| {
                    if ui.button(if has(id) { "Sign in again…" } else { "Sign in…" }).clicked() { start = Some(id); }
                    if has(id) { controls::told(ui, "Ready"); }
                });
            }
            if leave {
                let (tx, ctx) = (self.send.clone(), ui.ctx().clone());
                std::thread::spawn(move || { let said = crate::providers::chatgpt::sign_out("chatgpt").unwrap_or_else(|e| e); let _ = tx.send(Event::Left(said, crate::providers::models::catalog())); ctx.request_repaint(); });
            }
            // The browser may stay open for minutes: meanwhile a key can still be pasted.
            if let Some(what) = start {
                self.keys.said = if ["claude", "codex"].contains(&what) { "Opening its own sign-in…" } else { "Finish signing in in your browser." }.into();
                let (tx, ctx) = (self.send.clone(), ui.ctx().clone());
                std::thread::spawn(move || { let _ = tx.send(Event::Key(crate::providers::signin::run(what))); ctx.request_repaint(); });
            }
        }
        if !self.keys.said.is_empty() { controls::block(ui, |ui| ui.label(&self.keys.said)); }
        // They signed in somewhere else, or take another AI from the list below.
        if self.keys.trouble.as_ref().is_some_and(|t| t.is_some()) && !self.keys.busy && self.procs.is_empty() && controls::line(ui, "Something new installed or started?", "", |ui| ui.button("Try again").clicked()) {
            self.agents = crate::providers::models::catalog();
            if self.provider == "local" { if let Some(id) = first_that_thinks(&self.agents) { (self.provider, self.model) = (id, String::new()); } }
            if self.provider == "local" { self.keys.said = "There is still no AI. Continue with ChatGPT, add a key, or sign in to Codex or Claude Code.".into(); return; }
            self.keys.open = false;
            if let Some(text) = self.keys.trouble.take().flatten() { self.submit_text(text, false); }
        }
    }
}
#[test]
fn direct_commands_alone_do_not_count_as_an_ai() {
    let with = |id: &str, on: bool| serde_json::json!([{"id":"local","available":true},{"id":id,"available":on}]);
    assert!(!thinks(&with("codex", false)) && thinks(&with("openai", true)) && first_that_thinks(&with("codex", true)).as_deref() == Some("codex") && first_that_thinks(&with("codex", false)).is_none() && !thinks(&serde_json::Value::Null));
}
#[test]
fn a_refused_key_stays_in_the_field_and_a_good_one_leaves_it() {
    let mut keys = Keys { open: true, text: "sk-made-up".into(), busy: true, ..Default::default() };
    keys.trouble(Some("paint a door".into()));
    (keys.text, keys.busy) = ("sk-made-up".into(), true);
    assert_eq!(keys.done(&Err("no".into())), None);
    assert!(keys.wrong(), "what was asked still waits");
    assert!(keys.open && !keys.busy && keys.said == "no" && !keys.text.is_empty());
    assert_eq!(keys.done(&Ok(("openai", "works".into()))).as_deref(), Some("paint a door"));
    assert!(!keys.wrong() && keys.done(&Ok(("openai", "works".into()))).is_none(), "once, not twice");
    assert!(!keys.open && keys.said == "works" && keys.text.is_empty());
}
