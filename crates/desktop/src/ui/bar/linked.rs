use super::*;
use serde_json::{json, Value};

enum Event {
    Line(Value),
    Input(ChildStdin),
    Finish,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Join,
    Relay,
}

#[derive(Default)]
pub(super) struct Linked {
    pub(super) open: bool,
    listener: Option<(mpsc::Sender<Value>, thread::JoinHandle<()>)>,
    events: Option<mpsc::Receiver<Value>>,
    phone: Option<(String, String, String)>,
    phone_question: Option<u64>,
    updates: Option<mpsc::Receiver<Event>>,
    input: Option<ChildStdin>,
    info: Value,
    taken: String,
    invite: Value,
    confirm: Value,
    form: Option<Form>,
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
    pub(super) fn ready(&mut self, ctx: &egui::Context) {
        crate::link::sync_soon();
        if self.listener.is_some() || !crate::providers::config_dir().is_some_and(|p| p.join("linked.db").is_file()) {
            return;
        }
        let (stop, gone) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        self.events = Some(rx);
        let ctx = ctx.clone();
        let worker = thread::spawn(move || {
            let Ok(mut cmd) = command("host") else { return };
            if let Ok(mut child) = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() {
                let Some(mut input) = child.stdin.take() else { return };
                let Some(output) = child.stdout.take() else { return };
                thread::spawn(move || {
                    for line in BufReader::new(output).lines().map_while(Result::ok) {
                        if let Ok(v) = serde_json::from_str::<Value>(&line) {
                            if tx.send(v["data"].clone()).is_err() { return; }
                            ctx.request_repaint();
                        }
                    }
                    let _ = tx.send(Value::Null);
                    ctx.request_repaint();
                });
                for message in gone {
                    if writeln!(input, "{message}").is_err() { break; }
                }
                drop(input);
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
                    Some("taken") => self.taken = line["data"].as_str().unwrap_or_default().into(),
                    Some("invite") => { self.taken.clear(); self.invite = line["data"].clone(); }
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
            self.taken.clear();
            self.invite = Value::Null;
            self.confirm = Value::Null;
            if self.form.take().is_some() || self.listener.is_none() && (refresh || self.info["linked"] == true) {
                self.ready(ctx);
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
            if !self.taken.is_empty() {
                ui.label(&self.taken);
                ui.horizontal(|ui| {
                    let yes = ui.button("Start over").clicked();
                    if yes || ui.button("Cancel").clicked() {
                        if let Some(input) = self.input.as_mut() {
                            let _ = writeln!(input, "{}", if yes { "yes" } else { "no" });
                            let _ = input.flush();
                        }
                        self.taken.clear();
                    }
                });
            }
            if !self.invite.is_null() {
                ui.label("Scan with your camera or paste this invitation in Join a computer within 90 seconds.");
                if let Some(qr) = self.invite["qr"].as_str().filter(|s| !s.is_empty()) {
                    let width = (qr.lines().count() + 8) as f32 * 4.;
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(width,width), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 0., Color32::WHITE);
                    for (y,row) in qr.lines().enumerate() {
                        for (x,_) in row.bytes().enumerate().filter(|(_,b)| *b == b'1') {
                            let origin = rect.min + egui::vec2((x+4) as f32*4.,(y+4) as f32*4.);
                            ui.painter().rect_filled(egui::Rect::from_min_size(origin,egui::vec2(4.,4.)),0.,Color32::BLACK);
                        }
                    }
                }
                let line = self.invite["invitation"].as_str().unwrap_or_default();
                ui.monospace(line);
                if ui.button("Copy invitation").clicked() { ctx.copy_text(line.to_owned()); }
            }
            if !self.confirm.is_null() {
                let name = self.confirm["name"].as_str().unwrap_or_default();
                let code = self.confirm["code"].as_str().unwrap_or_default();
                ui.label(format!("Pair with {name}? Both devices must show {code}."));
                ui.horizontal(|ui| {
                    let home = self.confirm["home"] == "yes";
                    let tasks = home && ui.button("Pair and allow tasks").clicked();
                    let yes = tasks || ui.button(if home { "Share memory only" } else { "Pair" }).clicked();
                    if yes || ui.button("Cancel").clicked() {
                        if let Some(mut input) = self.input.take() { let _ = writeln!(input, "{}", if tasks { "tasks" } else if yes { "yes" } else { "no" }); }
                        self.confirm = Value::Null;
                    }
                });
            }
            if self.updates.is_some() || self.info["unavailable"] == true { return; }
            if let Some(form) = self.form {
                match form {
                    Form::Join => {
                        ui.label("Paste the invitation from the computer.");
                        ui.text_edit_singleline(&mut self.room);
                        super::controls::switch(ui, &mut self.share, "Usually share what I ask Openfall to remember", "");
                        ui.horizontal(|ui| {
                            if ui.button("Join").clicked() {
                                let setup = json!({"room":self.room.trim(),"share":self.share});
                                self.room.clear();
                                self.run(ctx, "join-ui", setup.to_string());
                            }
                            if ui.button("Cancel").clicked() { self.form = None; }
                        });
                    }
                    Form::Relay => {
                        ui.label("Relay address (wss://)");
                        ui.text_edit_singleline(&mut self.address);
                        ui.label("Relay access key");
                        ui.add(egui::TextEdit::singleline(&mut self.access).password(true));
                        super::controls::switch(ui, &mut self.share, "Usually share what I ask Openfall to remember", "");
                        ui.horizontal(|ui| {
                            if ui.button("Continue").clicked() {
                                let setup = json!({"address":self.address.trim(),"access":self.access.trim(),"share":self.share});
                                self.access.clear();
                                self.run(ctx, "pair-ui", setup.to_string());
                            }
                            if ui.button("Cancel").clicked() { self.form = None; }
                        });
                    }
                }
                return;
            }
            let linked = self.info["linked"] == true;
            let admin = self.info["admin"] == true;
            if linked && !admin { ui.label("Add or remove devices on the computer that started the link."); }
            let mut grant = None;
            let mut remove = None;
            for peer in self.info["peers"].as_array().into_iter().flatten() {
                ui.horizontal(|ui| {
                    ui.label(peer["name"].as_str().unwrap_or_default());
                    let allowed = peer["tasks"] == "true";
                    if admin && ui.button(if allowed { "Stop tasks" } else { "Allow tasks" }).clicked() {
                        grant = Some((if allowed { "deny-ui" } else { "allow-ui" },peer["id"].as_str().unwrap_or_default().to_owned()));
                    }
                    if admin && ui.button("Remove device").clicked() { remove = peer["id"].as_str().map(str::to_owned); }
                });
            }
            if let Some((action,id)) = grant { self.run(ctx, action, id); }
            if let Some(id) = remove { self.run(ctx, "remove-ui", id); }
            if !linked { super::controls::switch(ui, &mut self.share, "Usually share what I ask Openfall to remember", ""); }
            if (!linked || admin) && ui.button("Link a device").clicked() {
                let setup = if linked { "{}".into() } else { json!({"share":self.share}).to_string() };
                self.run(ctx, "pair-ui", setup);
            }
            if !linked && ui.button("Join a computer").clicked() { self.form = Some(Form::Join); }
            if !linked && ui.button("Use my own relay").clicked() { self.form = Some(Form::Relay); }
        });
        if !open && self.open {
            self.input = None;
            self.info = Value::Null;
        }
        self.open = open;
    }
}

impl Linked {
    pub(super) fn name(&self, id: &str) -> Option<&str> {
        self.phone.as_ref().filter(|(job,..)| job == id).map(|(_,_,name)| name.as_str())
    }

    fn reply(&self, id: &str, mut value: Value) {
        value["id"] = json!(id);
        if let Some((tx,_)) = &self.listener { let _ = tx.send(value); }
    }

    pub(super) fn progress(&mut self, id: &str, event: &TaskEvent) -> bool {
        let Some((_,phone,_)) = self.phone.as_ref().filter(|(job,..)| job == id) else { return false };
        match event {
            TaskEvent::Confirm(c) => {
                self.phone_question = Some(c.n as u64);
                self.reply(phone,json!({"confirm":{"n":c.n,"question":c.question,"about":c.about}}));
                return true;
            }
            TaskEvent::Settled(n) => {
                if self.phone_question == Some(*n as u64) { self.phone_question = None; }
                self.reply(phone,json!({"settled":n}));
            }
            TaskEvent::Status(step) => self.reply(phone,json!({"step":step.chars().take(160).collect::<String>()})),
            _ => {}
        }
        false
    }

    pub(super) fn finish(&mut self, id: &str, done: &End) {
        if self.name(id).is_none() { return; }
        let (_,phone,_) = self.phone.take().unwrap();
        self.phone_question = None;
        let text = match done { End::Words(s) => s.as_str(), End::Tick => "Done.", End::Nothing => "Stopped." };
        self.reply(&phone,json!({"done":text.chars().take(950).collect::<String>()}));
    }
}

impl Bar {
    pub(super) fn stop_phone(&mut self) {
        if let Some((job,..)) = self.linked.phone.clone() {
            self.linked.finish(&job,&End::Nothing);
            let cmds = self.tasks.stop_one(&job);
            self.apply_cmds(cmds);
        }
    }

    pub(super) fn poll_phone(&mut self, ctx: &egui::Context) {
        if self.linked.listener.is_none() { self.stop_phone(); return; }
        while let Some(msg) = self.linked.events.as_ref().and_then(|rx| rx.try_recv().ok()) {
            let Some(id) = msg["id"].as_str() else { self.stop_phone(); self.linked.listener = None; break };
            if let Some(text) = msg["start"].as_str() {
                if !self.inside() {
                    self.linked.reply(id,json!({"done":"Choose an agent that supports phone approvals on the computer."}));
                    continue;
                }
                if !self.tasks.running.is_empty() || !self.tasks.backlog.is_empty() || self.request.is_some()
                    || self.live.is_some() || !self.draft.is_empty() || self.is_listening() {
                    self.linked.reply(id,json!({"done":"The computer is busy."}));
                    continue;
                }
                self.drop_check();
                let commands = self.tasks.start_task(text,false);
                let job = self.tasks.running.last().unwrap().id.clone();
                self.linked.phone = Some((job.clone(),id.into(),msg["name"].as_str().unwrap_or("Phone").into()));
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.request_repaint();
                self.apply_cmds(commands);
                if !self.procs.contains_key(&job) { self.linked.finish(&job,&End::Nothing); }
            } else if let Some((job,..)) = self.linked.phone.as_ref().filter(|(_,phone,_)| phone == id) {
                if msg["stop"] == true { self.stop_phone(); }
                else if let Some(proc) = self.procs.get(job) {
                    if let Some(line) = msg["answer"].as_str() {
                        if self.linked.phone_question.is_some_and(|n| msg["n"].as_u64() == Some(n)) {
                            self.linked.phone_question = None;
                            let _ = proc.tx.send(Tell::Wire(line.into()));
                        }
                    }
                    if let Some(text) = msg["more"].as_str() {
                        self.linked.phone_question = None;
                        let input = if msg["ambient"] == true { Tell::Wire(format!("\x01perhaps {text}")) } else { Tell::More(text.into()) };
                        let _ = proc.tx.send(input);
                    }
                }
            }
        }
    }
}
