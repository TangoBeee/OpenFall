//! Parts of the window of the Windows and Linux bar: Memory, Preview/Guide, API spending,
//! External tools, App notes, and Workflows. Cached on menu open so update() never reads disk per frame.
use crate::{
    agent::{app_notes, memory::Memory, workflows},
    cli::{memory as cli_mem, workflow as cli_wf},
    engine::session::Mode,
    mcp::client::config::{config_path, remove_server_in, split_command, ServerConfig, ToolsConfig},
    providers::limit,
};
use super::{controls, letters, window::part};
use eframe::egui;
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

/// What is open to be filled in, under its line.
#[derive(Clone, PartialEq, Debug)]
enum Form { Limit, Tool, Note, Flow(String), Forget(String), Save }

pub(super) struct MenuExtras {
    form: Option<Form>,
    pub memory_on: bool,
    asks_off: bool,
    pub run_mode: Mode,
    pub spending: String,
    limit_draft: String,
    pub tools: ToolsConfig,
    tool_https: bool,
    tool_name: String,
    tool_target: String,
    tool_secret_env: String,
    tool_readonly: bool,
    pub app_notes: BTreeMap<String, String>,
    note_app: String,
    note_text: String,
    pub workflows: Vec<(String, Vec<String>)>,
    wf_args: HashMap<String, HashMap<String, String>>,
    wf_name: String,
    wf_req: String,
    pub loaded: bool,
}

impl Default for MenuExtras {
    fn default() -> Self {
        Self {
            form: None,
            memory_on: true,
            asks_off: false,
            run_mode: Mode::Run,
            spending: "$0.00 of $5.00".into(),
            limit_draft: String::new(),
            tools: ToolsConfig::default(),
            tool_https: false,
            tool_name: String::new(),
            tool_target: String::new(),
            tool_secret_env: String::new(),
            tool_readonly: false,
            app_notes: BTreeMap::new(),
            note_app: String::new(),
            note_text: String::new(),
            workflows: Vec::new(),
            wf_args: HashMap::new(),
            wf_name: String::new(),
            wf_req: String::new(),
            loaded: false,
        }
    }
}

pub(super) struct MenuCtx<'a> {
    pub result: &'a mut String,
    pub memory_facts: &'a mut Vec<String>,
    pub start_task: &'a mut Option<String>,
}

impl MenuExtras {
    pub(super) fn refresh(&mut self) {
        self.asks_off = false;
        self.form = None;
        self.memory_on = !Memory::load().off;
        self.run_mode = cli_mem::load_bar_mode();
        self.spending = limit::summary();
        self.tools = config_path()
            .and_then(|p| ToolsConfig::load(&p).ok())
            .unwrap_or_default();
        self.app_notes = app_notes::list();
        self.workflows = cli_wf::list_saved();
        self.loaded = true;
    }

    pub(super) fn draw_memory(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        part(ui, "", |ui| {
            let mut on = self.memory_on;
            let changed = controls::switch(ui, &mut on, "Remember between tasks", "What you told it and what it learned. It stays on this computer.").changed();
            if changed { self.asks_off = !on; }
            if self.asks_off {
                let (mut keep, mut off) = (false, false);
                controls::block(ui, |ui| {
                    ui.label(egui::RichText::new("Stop remembering?").font(letters::bold(13.)));
                    ui.label("The log of your last tasks is deleted, and nothing new is remembered.");
                    ui.horizontal(|ui| { off = ui.button("Turn off").clicked(); keep = ui.button("Keep").clicked(); });
                });
                if keep { self.asks_off = false; }
                if !off { return; }
                (self.asks_off, on) = (false, false);
            } else if !changed { return; }
            let mut mem = Memory::load();
            mem.turn(on);
            if !on {
                crate::agent::diary::clear();
                m.memory_facts.clear();
            }
            self.memory_on = on;
        });
    }

    pub(super) fn draw_preview_mode(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        let all = [(Mode::Run, "Does it"), (Mode::DryRun, "Only says what it would do"), (Mode::Guide, "Shows me how")].map(|(mode, name)| (mode, name.to_owned()));
        let before = self.run_mode;
        if controls::line(ui, "On a request, Openfall", "", |ui| controls::picker(ui, &mut self.run_mode, &all)) && cli_mem::save_bar_mode(self.run_mode).is_err() {
            self.run_mode = before;
            *m.result = "Could not change that setting.".into();
        }
    }

    pub(super) fn draw_spending(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        if controls::line(ui, "API keys today", &self.spending, |ui| ui.button("Daily limit…").clicked()) { self.opens(Form::Limit); }
        if self.form != Some(Form::Limit) { return; }
        controls::block(ui, |ui| ui.horizontal(|ui| {
            let field = controls::field(ui, &mut self.limit_draft, "5.00").desired_width(80.);
            ui.label("$");
            ui.add(field);
            let save = ui.button("Save").clicked();
            let off = ui.button("No limit").clicked();
            if ui.button("Cancel").clicked() { self.form = None; }
            if save || off {
                match limit::set_text(if off { "off" } else { &self.limit_draft }) {
                    Ok(_) => {
                        (self.form, self.limit_draft, self.spending) = (None, String::new(), limit::summary());
                        m.result.clear();
                    }
                    Err(e) => *m.result = e,
                }
            }
        }));
    }
    /// A second press shuts it again.
    fn opens(&mut self, form: Form) { self.form = if self.form.as_ref() == Some(&form) { None } else { Some(form) }; }

    pub(super) fn draw_external_tools(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        part(ui, "Tools from others (MCP)", |ui| {
            let Some(path) = config_path() else { return };
            let mut new = None;
            let mut on = self.tools.enabled;
            if controls::switch(ui, &mut on, "Use external tools", "Programs and services you add yourself").changed() { new = Some(set_tools_enabled_in(&path, on)); }
            for s in &self.tools.servers {
                let about = format!("{}{}", if s.is_https() { "Service on the web" } else { "Program on this computer" }, if s.read_only { ", only reads" } else { "" });
                let mut used = s.enabled;
                controls::line(ui, &s.name, &about, |ui| {
                    if ui.add_enabled_ui(self.tools.enabled, |ui| controls::toggle(ui, &mut used, &s.name)).inner.changed() { new = Some(toggle_tool_in(&path, &s.name, used)); }
                    if ui.button("Remove").clicked() { new = Some(remove_tool_in(&path, &s.name)); }
                });
            }
            if controls::line(ui, if self.tools.servers.is_empty() { "A program or service with more abilities" } else { "Another one" }, "", |ui| ui.button("Add…").clicked()) { self.opens(Form::Tool); }
            if self.form == Some(Form::Tool) {
                controls::block(ui, |ui| {
                    controls::segments(ui, &mut self.tool_https, &[(false, "On this computer"), (true, "On the web")]);
                    for (text, hint) in [(&mut self.tool_name, "Name, such as calendar"), (&mut self.tool_target, if self.tool_https { "https://…" } else { "Command" }), (&mut self.tool_secret_env, "Variable with its secret (optional)")] {
                        let field = controls::field(ui, text, hint).desired_width(300.);
                        ui.add(field);
                    }
                    ui.checkbox(&mut self.tool_readonly, "It may look, but change nothing");
                    ui.horizontal(|ui| {
                        if ui.button("Add").clicked() {
                            let got = add_tool_in(&path, &self.tool_name, self.tool_https, &self.tool_target, &self.tool_secret_env, self.tool_readonly);
                            if got.is_ok() {
                                for t in [&mut self.tool_name, &mut self.tool_target, &mut self.tool_secret_env] { t.clear(); }
                                (self.tool_readonly, self.form) = (false, None);
                            }
                            new = Some(got);
                        }
                        if ui.button("Cancel").clicked() { self.form = None; }
                    });
                });
            }
            match new { Some(Ok(cfg)) => { self.tools = cfg; m.result.clear(); } Some(Err(e)) => *m.result = e, None => {} }
        });
    }

    pub(super) fn draw_app_notes(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        part(ui, "For one app", |ui| {
            let (mut edit, mut set): (Option<(String, String)>, Option<(String, String)>) = (None, None);
            for (app, note) in &self.app_notes {
                controls::line(ui, app, &letters::drawable(ui.ctx(), note), |ui| {
                    if ui.button("Remove").clicked() { set = Some((app.clone(), String::new())); }
                    if ui.button("Edit…").clicked() { edit = Some((app.clone(), note.clone())); }
                });
            }
            if controls::line(ui, if self.app_notes.is_empty() { "A note that is sent only when that app is used" } else { "Another app" }, "", |ui| ui.button("Add…").clicked()) {
                (self.note_app, self.note_text) = Default::default();
                self.opens(Form::Note);
            }
            if let Some(both) = edit { (self.note_app, self.note_text) = both; self.form = Some(Form::Note); }
            if self.form == Some(Form::Note) {
                controls::block(ui, |ui| {
                    let app = controls::field(ui, &mut self.note_app, "App").desired_width(300.);
                    ui.add(app);
                    let note = controls::field(ui, &mut self.note_text, "What to keep in mind there").desired_width(f32::INFINITY);
                    ui.add(note);
                    ui.horizontal(|ui| {
                        let whole = !self.note_app.trim().is_empty() && !self.note_text.trim().is_empty();
                        if ui.add_enabled(whole, egui::Button::new("Save")).clicked() { set = Some((self.note_app.trim().to_owned(), self.note_text.trim().to_owned())); }
                        if ui.button("Cancel").clicked() { self.form = None; }
                    });
                });
            }
            if let Some((app, text)) = set {
                match app_notes::set(&app, &text) {
                    Ok(()) => { self.app_notes = app_notes::list(); if !text.is_empty() { self.form = None; } m.result.clear(); }
                    Err(e) => *m.result = e,
                }
            }
        });
    }

    pub(super) fn draw_workflows(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        part(ui, "Saved workflows", |ui| {
            let (mut press, mut go): (Option<Form>, Option<(String, Vec<(String, String)>)>) = (None, None);
            for (name, params) in &self.workflows {
                let about = if params.is_empty() { String::new() } else { format!("Asks for {}", params.join(", ")) };
                controls::line(ui, name, &about, |ui| {
                    if ui.button("Forget…").clicked() { press = Some(Form::Forget(name.clone())); }
                    if ui.button(if params.is_empty() { "Run" } else { "Run…" }).clicked() {
                        if params.is_empty() { go = Some((name.clone(), vec![])); } else { press = Some(Form::Flow(name.clone())); }
                    }
                });
                if self.form == Some(Form::Flow(name.clone())) {
                    let entry = self.wf_args.entry(name.clone()).or_default();
                    controls::block(ui, |ui| {
                        for p in params { let field = controls::field(ui, entry.entry(p.clone()).or_default(), p).desired_width(300.); ui.add(field); }
                        ui.horizontal(|ui| {
                            if ui.button("Run").clicked() { go = Some((name.clone(), params.iter().map(|p| (p.clone(), entry.get(p).cloned().unwrap_or_default())).collect())); }
                            if ui.button("Cancel").clicked() { press = Some(Form::Flow(name.clone())); }
                        });
                    });
                }
            }
            if let Some(Form::Forget(name)) = self.form.clone() {
                controls::block(ui, |ui| {
                    ui.label(egui::RichText::new(format!("Forget “{name}”?")).font(letters::bold(13.)));
                    ui.horizontal(|ui| {
                        if ui.button("Forget").clicked() {
                            match cli_wf::forget_saved(&name) { Ok(()) => self.workflows = cli_wf::list_saved(), Err(e) => *m.result = e }
                            self.form = None;
                        }
                        if ui.button("Keep").clicked() { self.form = None; }
                    });
                });
            }
            if controls::line(ui, if self.workflows.is_empty() { "A request you make often, under a name" } else { "Another one" }, "", |ui| ui.button("Save…").clicked()) { press = Some(Form::Save); }
            if self.form == Some(Form::Save) {
                controls::block(ui, |ui| {
                    let name = controls::field(ui, &mut self.wf_name, "Name, such as daily mail").desired_width(300.);
                    ui.add(name);
                    let request = controls::field(ui, &mut self.wf_req, "What you ask for").desired_width(f32::INFINITY);
                    ui.add(request);
                    ui.horizontal(|ui| {
                        let whole = !self.wf_name.trim().is_empty() && !self.wf_req.trim().is_empty();
                        if ui.add_enabled(whole, egui::Button::new("Save")).clicked() {
                            *m.start_task = Some(workflows::format_save(self.wf_name.trim(), self.wf_req.trim()));
                            (self.wf_name, self.wf_req, self.form) = (String::new(), String::new(), None);
                        }
                        if ui.button("Cancel").clicked() { self.form = None; }
                    });
                });
            }
            if let Some(form) = press { self.opens(form); }
            if let Some((name, pairs)) = go { self.form = None; *m.start_task = Some(workflows::format_run(&name, &pairs)); }
        });
    }
}

fn set_tools_enabled_in(path: &Path, enabled: bool) -> Result<ToolsConfig, String> {
    let mut cfg = ToolsConfig::load(path)?;
    cfg.enabled = enabled;
    cfg.save(path)?;
    Ok(cfg)
}

fn toggle_tool_in(path: &Path, name: &str, enabled: bool) -> Result<ToolsConfig, String> {
    let mut cfg = ToolsConfig::load(path)?;
    let srv = cfg.servers.iter_mut().find(|s| s.name == name).ok_or_else(|| format!("No tool server named {name:?}."))?;
    srv.enabled = enabled;
    cfg.save(path)?;
    Ok(cfg)
}

fn remove_tool_in(path: &Path, name: &str) -> Result<ToolsConfig, String> {
    remove_server_in(path, name)
}

fn add_tool_in(path: &Path, name: &str, https: bool, target: &str, secret_env: &str, read_only: bool) -> Result<ToolsConfig, String> {
    let name = name.trim();
    let target = target.trim();
    let env_name = secret_env.trim();
    if name.is_empty() || target.is_empty() {
        return Err("Name and command or URL are required.".into());
    }
    let mut cfg = ToolsConfig::load(path)?;
    if cfg.servers.iter().any(|s| s.name == name) {
        return Err(format!("A tool server named {name:?} already exists."));
    }
    let (command, args) = if https {
        (None, vec![])
    } else {
        let (c, a) = split_command(target)?;
        (Some(c), a)
    };
    let srv = ServerConfig {
        name: name.to_owned(),
        enabled: false,
        read_only,
        summary: String::new(),
        command,
        args,
        env_vars: if !https && !env_name.is_empty() { vec![env_name.to_owned()] } else { vec![] },
        url: https.then(|| target.to_owned()),
        bearer_env: (https && !env_name.is_empty()).then(|| env_name.to_owned()),
        header_env: BTreeMap::new(),
        secret_file: None,
        oauth: None,
    };
    srv.validate()?;
    cfg.servers.push(srv);
    cfg.save(path)?;
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_tools_add_toggle_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tools.json");
        let cfg = add_tool_in(&path, "cal", true, "https://example.invalid/mcp", "CAL_TOKEN", true).unwrap();
        assert!(!cfg.enabled && cfg.servers.len() == 1 && !cfg.servers[0].enabled && cfg.servers[0].read_only);
        let cfg = toggle_tool_in(&path, "cal", true).unwrap();
        assert!(cfg.servers[0].enabled);
        let cfg = remove_tool_in(&path, "cal").unwrap();
        assert!(cfg.servers.is_empty());
    }

    #[test]
    fn add_tool_splits_command_args_and_validates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tools.json");
        let cfg = add_tool_in(&path, "srv", false, "npx -y some-server", "", false).unwrap();
        assert_eq!(cfg.servers[0].command.as_deref(), Some("npx"));
        assert_eq!(cfg.servers[0].args, vec!["-y", "some-server"]);
        // Secret inline in args is still rejected by ServerConfig::validate.
        assert!(add_tool_in(&path, "bad", false, "npx --api-key=sk-12345", "", false).is_err());
    }

    #[test]
    fn damaged_tools_file_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tools.json");
        std::fs::write(&path, b"{damaged").unwrap();
        assert!(add_tool_in(&path, "cal", true, "https://example.invalid/mcp", "", false).is_err());
        assert!(set_tools_enabled_in(&path, true).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"{damaged");
    }

    #[test]
    fn remove_tool_deletes_managed_secret_file_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tools.json");
        let managed_dir = crate::mcp::client::config::secret_dir(&path);
        std::fs::create_dir_all(&managed_dir).unwrap();
        let managed_secret = managed_dir.join("cal.secret");
        std::fs::write(&managed_secret, b"BEARER_TOKEN=abc\n").unwrap();
        let external_secret = dir.path().join("other.secret");
        std::fs::write(&external_secret, b"BEARER_TOKEN=xyz\n").unwrap();

        let mut cfg = add_tool_in(&path, "cal", true, "https://example.invalid/mcp", "", false).unwrap();
        cfg.servers[0].secret_file = Some(managed_secret.to_string_lossy().into_owned());
        cfg.save(&path).unwrap();
        let mut cfg = add_tool_in(&path, "ext", true, "https://example.invalid/mcp", "", false).unwrap();
        cfg.servers[1].secret_file = Some(external_secret.to_string_lossy().into_owned());
        cfg.save(&path).unwrap();

        let cfg = remove_tool_in(&path, "cal").unwrap();
        assert_eq!(cfg.servers.len(), 1);
        assert!(!managed_secret.exists(), "managed secret file should be removed");

        let cfg = remove_tool_in(&path, "ext").unwrap();
        assert!(cfg.servers.is_empty());
        assert!(external_secret.exists(), "unmanaged secret file should be kept");
    }
}
