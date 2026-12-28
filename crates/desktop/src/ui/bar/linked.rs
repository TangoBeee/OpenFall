use super::*;
use serde_json::{json, Value};

enum Event {
    Line(Value),
    Input(ChildStdin),
    Finish,
}

#[derive(Default)]
pub(super) struct Linked {
    pub(super) open: bool,
    listener: Option<(mpsc::Sender<()>, thread::JoinHandle<()>)>,
    updates: Option<mpsc::Receiver<Event>>,
    input: Option<ChildStdin>,
    info: Value,
    invite: Value,
    confirm: Value,
    form: Option<bool>,
    name: String,
    address: String,
    access: String,
    room: String,
    share: bool,
    message: String,
}

fn command(action: &str) -> io::Result<Command> {
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(["link", action]).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    Ok(cmd)
}

impl Linked {
    pub(super) fn ready(&mut self) {
        crate::link::sync_soon();
        if self.listener.is_some() || !crate::providers::config_dir().is_some_and(|p| p.join("linked.db").is_file()) {
            return;
        }
        let (stop, gone) = mpsc::channel();
        let worker = thread::spawn(move || {
            let Ok(mut cmd) = command("listen") else { return };
            if let Ok(mut child) = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).spawn() {
                let _ = gone.recv();
                drop(child.stdin.take());
                let _ = child.wait();
            }
        });
        self.listener = Some((stop, worker));
    }

    fn run(&mut self, ctx: &egui::Context, action: &'static str, setup: String) {
        let (tx, rx) = mpsc::channel();
        self.updates = Some(rx);
        self.message.clear();
        let stop = (action != "devices-ui").then(|| self.listener.take()).flatten();
        let ctx = ctx.clone();
        thread::spawn(move || {
            if let Some((close, worker)) = stop { drop(close); let _ = worker.join(); }
            let run = || -> io::Result<()> {
                let mut cmd = command(action)?;
                let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
                let mut input = child.stdin.take().ok_or_else(|| io::Error::other("No input"))?;
                if !setup.is_empty() {
                    writeln!(input, "{setup}")?;
                    if matches!(action, "pair-ui" | "join-ui") { let _ = tx.send(Event::Input(input)); }
                }
                if let Some(out) = child.stdout.take() {
                    for line in BufReader::new(out).lines().map_while(Result::ok) {
                        let value = serde_json::from_str(&line).unwrap_or_else(|_| json!({"event":"done","data":line}));
                        let _ = tx.send(Event::Line(value));
                        ctx.request_repaint();
                    }
                }
                if !child.wait()?.success() { return Err(io::Error::other("Link unavailable")); }
                Ok(())
            };
            if run().is_err() {
                let _ = tx.send(Event::Line(json!({"event":"error","data":"Linked memory is unavailable."})));
            }
            let _ = tx.send(Event::Finish);
            ctx.request_repaint();
        });
    }

    pub(super) fn show(&mut self, ctx: &egui::Context) {
        if !self.open { return; }
        if self.info.is_null() && self.updates.is_none() { self.run(ctx, "devices-ui", String::new()); }
        let mut ended = false;
        let mut refresh = false;
        for event in self.updates.iter().flat_map(|rx| rx.try_iter()) {
            match event {
                Event::Input(input) => self.input = Some(input),
                Event::Line(line) => match line["event"].as_str() {
                    Some("invite") => self.invite = line["data"].clone(),
                    Some("confirm") => self.confirm = line["data"].clone(),
                    Some("done" | "error") => {
                        refresh = line["event"] == "done";
                        if !refresh && self.info.is_null() { self.info = json!({"unavailable":true}); }
                        self.message = line["data"].as_str().unwrap_or_default().into();
                    }
                    _ => self.info = line,
                },
                Event::Finish => ended = true,
            }
        }
        if ended {
            self.updates = None;
            self.input = None;
            self.invite = Value::Null;
            self.confirm = Value::Null;
            if self.form.take().is_some() || self.listener.is_none() && (refresh || self.info["linked"] == true) {
                self.ready();
            }
            if refresh {
                let message = self.message.clone();
                self.run(ctx, "devices-ui", String::new());
                self.message = message;
            }
        }
        let mut open = self.open;
        egui::Window::new("Linked devices").open(&mut open).show(ctx, |ui| {
            if !self.message.is_empty() { ui.label(&self.message); }
            if !self.invite.is_null() {
                ui.label("Choose Join a computer on the other device.");
                ui.monospace(self.invite["address"].as_str().unwrap_or_default());
                let room = self.invite["room"].as_str().unwrap_or_default();
                ui.monospace(room);
                if ui.button("Copy invitation").clicked() { ctx.copy_text(self.invite["invitation"].as_str().unwrap_or_default().to_owned()); }
            }
            if !self.confirm.is_null() {
                let name = self.confirm["name"].as_str().unwrap_or_default();
                let code = self.confirm["code"].as_str().unwrap_or_default();
                ui.label(format!("Pair with {name}? Both devices must show {code}."));
                ui.horizontal(|ui| {
                    let yes = ui.button("Pair").clicked();
                    if yes || ui.button("Cancel").clicked() {
                        if let Some(mut input) = self.input.take() { let _ = writeln!(input, "{}", if yes { "yes" } else { "no" }); }
                        self.confirm = Value::Null;
                    }
                });
            }
            if self.updates.is_some() || self.info["unavailable"] == true { return; }
            if let Some(joining) = self.form {
                ui.label("Name for this device");
                ui.text_edit_singleline(&mut self.name);
                ui.label(if joining { "Relay address (optional when pasting the full invitation)" } else { "Relay address (leave blank to use the local network)" });
                ui.text_edit_singleline(&mut self.address);
                if self.address.starts_with("wss://") || self.room.starts_with("wss://") {
                    ui.label("Relay access key");
                    ui.add(egui::TextEdit::singleline(&mut self.access).password(true));
                }
                if joining {
                    ui.label("Invitation from the computer");
                    ui.text_edit_singleline(&mut self.room);
                }
                ui.checkbox(&mut self.share, "Usually share what I ask Openfall to remember");
                if ui.button(if joining { "Join" } else { "Continue" }).clicked() {
                    let setup = json!({"name":self.name,"address":self.address.trim(),"access":self.access.trim(),
                        "room":self.room.trim(),"share":self.share});
                    self.access.clear();
                    self.run(ctx, if joining { "join-ui" } else { "pair-ui" }, setup.to_string());
                }
                return;
            }
            let linked = self.info["linked"] == true;
            let admin = self.info["admin"] == true;
            if linked && !admin { ui.label("Add or remove devices on the computer that started the link."); }
            let mut remove = None;
            for peer in self.info["peers"].as_array().into_iter().flatten() {
                ui.horizontal(|ui| {
                    ui.label(peer["name"].as_str().unwrap_or_default());
                    if admin && ui.button("Remove device").clicked() { remove = peer["id"].as_str().map(str::to_owned); }
                });
            }
            if let Some(id) = remove { self.run(ctx, "remove-ui", id); }
            if (!linked || admin) && ui.button("Link a device").clicked() {
                if linked { self.run(ctx, "pair-ui", "{}".into()); }
                else { self.form = Some(false); }
            }
            if !linked && ui.button("Join a computer").clicked() { self.form = Some(true); }
        });
        if !open && self.open {
            self.input = None;
            self.info = Value::Null;
        }
        self.open = open;
    }
}
