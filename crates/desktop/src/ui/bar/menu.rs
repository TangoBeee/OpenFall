//! Parts of the window of the Windows and Linux bar: Memory, Preview/Guide, API spending,
//! External tools, App notes, and Workflows. Cached on menu open so update() never reads disk per frame.
use crate::{
    agent::{app_notes, memory::Memory, workflows},
    cli::{memory as cli_mem, workflow as cli_wf},
    engine::session::Mode,
    mcp::client::config::{config_path, remove_server_in, split_command, ServerConfig, ToolsConfig},
    providers::limit,
};
use super::window::part;
use eframe::egui;
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

pub(super) struct MenuExtras {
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
        part(ui, "Memory", |ui| {
            let mut on = self.memory_on;
            let changed = super::controls::switch(ui, &mut on, "Remember between tasks", "What you told it and what it learned. It stays on this computer.").changed();
            if changed { self.asks_off = !on; }
            if self.asks_off {
                ui.label("Stop remembering?");
                ui.weak("The log of your last tasks is deleted, and nothing new is remembered.");
                if ui.button("Keep").clicked() { self.asks_off = false; }
                if !ui.button("Turn off").clicked() { return; }
                (self.asks_off, on) = (false, false);
            } else if !changed { return; }
            {
                let mut mem = Memory::load();
                mem.turn(on);
                if !on {
                    crate::agent::diary::clear();
                    m.memory_facts.clear();
                }
                self.memory_on = on;
                *m.result = if on { "Memory is on.".into() } else { "Memory is off.".into() };
            }
        });
    }

    pub(super) fn draw_preview_mode(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        part(ui, "On a request, Openfall", |ui| {
            let before = self.run_mode;
            for (mode, name) in [(Mode::Run, "Does it"), (Mode::DryRun, "Only says what it would do"), (Mode::Guide, "Shows me how")] {
                if super::controls::row(ui, self.run_mode == mode, name, "").clicked() { self.run_mode = mode; }
            }
            if self.run_mode != before {
                if cli_mem::save_bar_mode(self.run_mode).is_err() {
                    self.run_mode = before;
                    *m.result = "Could not save mode.".into();
                } else {
                    *m.result = match self.run_mode {
                        Mode::Run => "Normal mode.".into(),
                        Mode::DryRun => "Preview (dry run) is on.".into(),
                        Mode::Guide => "Guide mode is on.".into(),
                    };
                }
            }
        });
    }

    pub(super) fn draw_spending(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        part(ui, "Cost", |ui| {
            ui.label("API keys today");
            ui.label(&self.spending);
            ui.weak("Daily limit in US dollars, or off");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.limit_draft).desired_width(110.).hint_text("5.00 or off"));
                if ui.button("Save").clicked() {
                    match limit::set_text(&self.limit_draft) {
                        Ok(msg) => {
                            *m.result = msg;
                            self.limit_draft.clear();
                            self.spending = limit::summary();
                            ui.close_menu();
                        }
                        Err(e) => *m.result = e,
                    }
                }
                if ui.button("Turn off").clicked() {
                    match limit::set_text("off") {
                        Ok(msg) => {
                            *m.result = msg;
                            self.spending = limit::summary();
                            ui.close_menu();
                        }
                        Err(e) => *m.result = e,
                    }
                }
            });
        });
    }

    pub(super) fn draw_external_tools(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        part(ui, "Tools from others (MCP)", |ui| {
            let mut on = self.tools.enabled;
            if super::controls::switch(ui, &mut on, "Enable external tools", "").changed() {
                if let Some(path) = config_path() {
                    match set_tools_enabled_in(&path, on) {
                        Ok(cfg) => {
                            self.tools = cfg;
                            *m.result = if on { "External tools enabled.".into() } else { "External tools are off.".into() };
                        }
                        Err(e) => *m.result = e,
                    }
                }
            }
            if !self.tools.servers.is_empty() {
                ui.separator();
                let mut toggle: Option<(String, bool)> = None;
                let mut remove: Option<String> = None;
                for s in &self.tools.servers {
                    let kind = if s.is_https() { "https" } else { "stdio" };
                    let ro = if s.read_only { " · read-only" } else { "" };
                    let mut srv_on = s.enabled;
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(self.tools.enabled, |ui| {
                            if ui.checkbox(&mut srv_on, format!("{} ({kind}{ro})", s.name)).changed() {
                                toggle = Some((s.name.clone(), srv_on));
                            }
                        });
                        if ui.small_button("Remove").clicked() {
                            remove = Some(s.name.clone());
                        }
                    });
                }
                if let Some((name, srv_on)) = toggle {
                    if let Some(path) = config_path() {
                        match toggle_tool_in(&path, &name, srv_on) {
                            Ok(cfg) => {
                                self.tools = cfg;
                                *m.result = format!("{} {name}.", if srv_on { "Enabled" } else { "Disabled" });
                            }
                            Err(e) => *m.result = e,
                        }
                    }
                }
                if let Some(name) = remove {
                    if let Some(path) = config_path() {
                        match remove_tool_in(&path, &name) {
                            Ok(cfg) => {
                                self.tools = cfg;
                                *m.result = format!("Removed {name}.");
                            }
                            Err(e) => *m.result = e,
                        }
                    }
                }
            }
            ui.separator();
            ui.small("Add external tool");
            ui.horizontal(|ui| {
                super::controls::chip(ui, &mut self.tool_https, false, "Local (stdio)");
                super::controls::chip(ui, &mut self.tool_https, true, "Remote (https://)");
            });
            ui.add(egui::TextEdit::singleline(&mut self.tool_name).desired_width(210.).hint_text("Name (e.g. calendar)"));
            let hint = if self.tool_https { "https://..." } else { "Command path" };
            ui.add(egui::TextEdit::singleline(&mut self.tool_target).desired_width(210.).hint_text(hint));
            ui.add(egui::TextEdit::singleline(&mut self.tool_secret_env).desired_width(210.).hint_text("Secret env var (optional)"));
            super::controls::switch(ui, &mut self.tool_readonly, "Read-only", "It may look, but change nothing");
            if ui.button("Add").clicked() {
                if let Some(path) = config_path() {
                    match add_tool_in(&path, &self.tool_name, self.tool_https, &self.tool_target, &self.tool_secret_env, self.tool_readonly) {
                        Ok(cfg) => {
                            let added = self.tool_name.trim().to_owned();
                            self.tools = cfg;
                            self.tool_name.clear();
                            self.tool_target.clear();
                            self.tool_secret_env.clear();
                            self.tool_readonly = false;
                            *m.result = format!("Added {added}.");
                        }
                        Err(e) => *m.result = e,
                    }
                }
            }
        });
    }

    pub(super) fn draw_app_notes(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        part(ui, "For one app", |ui| {
            let mut remove: Option<String> = None;
            for (app, note) in &self.app_notes {
                ui.horizontal(|ui| {
                    let short: String = note.chars().take(48).collect();
                    ui.small(format!("{app}: {short}"));
                    if ui.small_button("Remove").clicked() {
                        remove = Some(app.clone());
                    }
                });
            }
            if let Some(app) = remove {
                match app_notes::set(&app, "") {
                    Ok(()) => {
                        self.app_notes = app_notes::list();
                        *m.result = format!("Cleared note for {app}.");
                    }
                    Err(e) => *m.result = e,
                }
            }
            if !self.app_notes.is_empty() {
                ui.separator();
            }
            ui.add(egui::TextEdit::singleline(&mut self.note_app).desired_width(200.).hint_text("App name"));
            ui.add(egui::TextEdit::singleline(&mut self.note_text).desired_width(200.).hint_text("Instruction for this app"));
            if ui.button("Save").clicked() {
                let app = self.note_app.trim().to_owned();
                let text = self.note_text.trim().to_owned();
                if app.is_empty() {
                    *m.result = "Enter an app name.".into();
                } else {
                    match app_notes::set(&app, &text) {
                        Ok(()) => {
                            self.app_notes = app_notes::list();
                            self.note_app.clear();
                            self.note_text.clear();
                            *m.result = if text.is_empty() { format!("Cleared note for {app}.") } else { format!("Saved note for {app}.") };
                        }
                        Err(e) => *m.result = e,
                    }
                }
            }
        });
    }

    pub(super) fn draw_workflows(&mut self, ui: &mut egui::Ui, m: &mut MenuCtx<'_>) {
        part(ui, "Saved workflows", |ui| {
            let mut forget: Option<String> = None;
            let mut run_req: Option<(String, Vec<(String, String)>)> = None;
            for (name, params) in &self.workflows {
                ui.menu_button(name, |ui| {
                    let entry = self.wf_args.entry(name.clone()).or_default();
                    for p in params {
                        let val = entry.entry(p.clone()).or_default();
                        ui.horizontal(|ui| {
                            ui.small(p);
                            ui.add(egui::TextEdit::singleline(val).desired_width(130.));
                        });
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Run").clicked() {
                            let pairs = params
                                .iter()
                                .map(|p| (p.clone(), entry.get(p).cloned().unwrap_or_default()))
                                .collect();
                            run_req = Some((name.clone(), pairs));
                            ui.close_menu();
                        }
                        if ui.button("Forget").clicked() {
                            forget = Some(name.clone());
                            ui.close_menu();
                        }
                    });
                });
            }
            if let Some((name, pairs)) = run_req {
                *m.start_task = Some(workflows::format_run(&name, &pairs));
            }
            if let Some(name) = forget {
                match cli_wf::forget_saved(&name) {
                    Ok(()) => {
                        self.workflows = cli_wf::list_saved();
                        *m.result = format!("Forgot workflow {name}.");
                    }
                    Err(e) => *m.result = e,
                }
            }
            if !self.workflows.is_empty() {
                ui.separator();
            }
            ui.small("Save workflow");
            ui.add(egui::TextEdit::singleline(&mut self.wf_name).desired_width(200.).hint_text("Name (e.g. daily-mail)"));
            ui.add(egui::TextEdit::singleline(&mut self.wf_req).desired_width(200.).hint_text("Request to record"));
            if ui.button("Save").clicked() {
                let name = self.wf_name.trim().to_owned();
                let req = self.wf_req.trim().to_owned();
                if name.is_empty() || req.is_empty() {
                    *m.result = "Enter a name and request.".into();
                } else {
                    *m.start_task = Some(workflows::format_save(&name, &req));
                    self.wf_name.clear();
                    self.wf_req.clear();
                    ui.close_menu();
                }
            }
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
