use super::*;

impl eframe::App for Bar {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if self.edit.as_ref().is_some_and(|(until,_)| *until <= Instant::now()) { self.edit = None; }
        let summoned = self.summon.pressed();
        if summoned {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if std::mem::take(&mut self.place_bar) { self.monitor(ctx, None); }
        if let Some(Ok(result)) = self.listening.as_ref().map(|rx| rx.try_recv()) {
            self.listening = None;
            match result {
                Ok(text) => {
                    let draft = std::mem::replace(&mut self.draft, text);
                    self.submit();
                    self.draft = draft;
                }
                Err(e) => {
                    self.result = format!("{e} Use whisper.cpp or Realtime for voice.");
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., 160.)));
                }
            }
        }
        ctx.set_visuals(egui::Visuals::dark());
        let close = || ctx.send_viewport_cmd(ViewportCommand::Close);
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(request) = &self.request {
                let seconds = 45u64.saturating_sub(self.started.elapsed().as_secs());
                if seconds == 0 {
                    close();
                    return;
                }
                if !self.expanded {
                    if ui
                        .button(format!("Openfall  ·  Review   {seconds}s"))
                        .clicked()
                    {
                        self.expanded = true;
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(380., 260.)));
                    }
                } else {
                    ui.heading(request["title"].as_str().unwrap_or_default());
                    egui::ScrollArea::vertical()
                        .max_height(160.)
                        .show(ui, |ui| {
                            ui.label(request["detail"].as_str().unwrap_or_default());
                        });
                    ui.horizontal(|ui| {
                        if ui.button("Deny").clicked() {
                            close()
                        }
                        if ui.button("Allow once").clicked() {
                            println!("allow");
                            let _ = io::stdout().flush();
                            close()
                        }
                        ui.label(format!("{seconds}s"));
                    });
                }
                ctx.request_repaint_after(Duration::from_secs(1));
            } else {
                if let Some(live) = &self.live {
                    let mut ended = false;
                    while let Ok(text) = live.events.try_recv() {
                        if text == "\u{0}" {
                            ended = true;
                        } else {
                            self.result = text;
                        }
                    }
                    if ended {
                        if let Some(live) = self.live.take() {
                            live.stop();
                        }
                    }
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                if self.checking.is_some() {
                    ctx.request_repaint_after(Duration::from_millis(50));
                    if self.listening.is_some() || self.live.is_some() || !self.draft.is_empty() { self.drop_check(); }
                }
                let update = self.task.as_ref().or(self.checking.as_ref()).map(|rx| rx.try_recv());
                if matches!(update, Some(Err(mpsc::TryRecvError::Disconnected))) { self.drop_check(); }
                if let Some(Ok((end, checking, proof))) = update {
                    if self.task.is_some() && self.stop.is_some() {
                        self.edit = proof.and_then(|data| {
                            let expires = data.split_once(' ')?.0.parse::<u64>().ok()?;
                            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?;
                            let remaining = Duration::from_millis(expires).checked_sub(now)?.min(Duration::from_secs(180));
                            ctx.request_repaint_after(remaining);
                            Some((Instant::now() + remaining, data))
                        });
                    }
                    self.checking = self.task.take().filter(|_| checking);
                    if !checking { self.stop = None; }
                    self.ticked = (end == End::Tick).then(Instant::now);
                    self.result = if let End::Words(text) = end { text } else { String::new() };
                    let height = if self.expanded { 260. } else if self.result.is_empty() { 46. } else { 160. };
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., height)));
                }
                // The tick is there for a moment, and the next task does not wait for it.
                if self.task.is_some() || self.ticked.is_some_and(|t| t.elapsed() > Duration::from_millis(1600)) { self.ticked = None; }
                if self.ticked.is_some() { ctx.request_repaint_after(Duration::from_millis(100)); }
                ui.horizontal(|ui| {
                    // Amber while auto mode is on.
                    let (sign, color) = if self.ticked.is_some() { ("✔", Color32::from_rgb(134, 224, 157)) } else { ("☰", if self.auto { Color32::from_rgb(255, 181, 61) } else { Color32::from_rgb(255, 253, 242) }) };
                    if ui
                        .button(egui::RichText::new(sign).color(color))
                        .on_hover_text("Choose model")
                        .clicked()
                    {
                        self.expanded = !self.expanded;
                        if !self.expanded {
                            self.preview = None;
                            self.preview_at = None;
                            self.practice = None;
                        }
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(
                            350.,
                            if self.expanded { 260. } else { 46. },
                        )));
                    }
                    if self.listening.is_some() {
                        ui.label("Listening…");
                        if ui.button("Cancel").clicked() { self.listening = None; }
                        ctx.request_repaint_after(Duration::from_millis(100));
                    } else if self.task.is_some() {
                        ui.label("Working…");
                        if ui.button("Stop").clicked() {
                            if let Some(sender) = self.stop.take() {
                                let _ = sender.send(Tell::Stop);
                            }
                        }
                        ctx.request_repaint_after(Duration::from_millis(100));
                    } else if self.practice.is_some() || self.preview.is_some() {
                        ui.label("Local only · Nothing sent");
                    } else if self.pulling {
                        ui.label(&self.setup);
                    } else {
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut self.draft)
                                .hint_text("Ask Openfall…")
                                .desired_width(205.),
                        );
                        if summoned { edit.request_focus(); }
                        if edit.changed() {
                            self.prewarm()
                        }
                        if (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                            || ui.button("Send").clicked()
                        {
                            self.submit();
                            // It was about auto mode: there is a question, or an answer at once.
                            if self.task.is_none() && self.live.is_none() && (self.offers || !self.result.is_empty()) {
                                ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., if self.expanded { 260. } else { 160. })));
                            }
                        }
                        // Live voice needs the realtime agent and a build with the microphone.
                        if cfg!(feature = "mic") && self.provider == "realtime" {
                            let label = if self.live.is_some() { "■" } else { "🎤" };
                            let hint = if self.live.is_some() { "Stop listening" } else { "Talk to Openfall" };
                            if ui.button(label).on_hover_text(hint).clicked() {
                                match self.live.take() {
                                    Some(live) => {
                                        live.stop();
                                        // The button shows it.
                                        self.result.clear();
                                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., if self.expanded { 260. } else { 46. })));
                                    }
                                    None => match Live::start(&self.model) {
                                        Ok(live) => {
                                            self.live = Some(live);
                                            self.result = "Starting…".into();
                                            ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., 160.)));
                                        }
                                        Err(e) => self.result = format!("Could not start voice: {e}"),
                                    },
                                }
                            }
                        } else if ui.button("🎤").on_hover_text("Dictate locally and send").clicked() {
                            let (tx, rx) = mpsc::channel();
                            self.listening = Some(rx);
                            self.result.clear();
                            std::thread::spawn(move || { let _ = tx.send(crate::voice::whisper::dictate()); });
                        }
                    }
                    if ui.button("×").clicked() {
                        close()
                    }
                });
                if self.expanded {
                    egui::ScrollArea::vertical()
                        .max_height(180.)
                        .show(ui, |ui| {
                            // Also during a task: who has second thoughts need not wait for its end.
                            if self.live.is_none() && self.listening.is_none() {
                                self.auto_mode(ui);
                                if self.offers { return; }
                            }
                            if self.task.is_none() && self.live.is_none() && self.listening.is_none() {
                                self.tools(ui);
                                if self.practice.is_some() || self.preview.is_some() || self.pulling { return; }
                            }
                            let previous = self.shortcut;
                            egui::ComboBox::from_label("Summon shortcut")
                                .selected_text(self.shortcut)
                                .show_ui(ui, |ui| {
                                    for key in SHORTCUTS {
                                        ui.selectable_value(&mut self.shortcut, key, key);
                                    }
                                });
                            if previous != self.shortcut {
                                self.save_failed = save_shortcut(self.shortcut).is_err();
                                if self.save_failed {
                                    self.shortcut = previous;
                                } else { self.summon.set(self.shortcut); }
                            }
                            if self.save_failed {
                                ui.label("Could not save shortcut.");
                            }
                            ui.small(self.summon.status);
                            ui.separator();
                            if let Some(agents) = self.agents.as_array() {
                                for entry in agents {
                                    let id = entry["id"].as_str().unwrap_or_default();
                                    if entry["available"] != true {
                                        continue;
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut self.provider,
                                            id.into(),
                                            entry["name"].as_str().unwrap_or_default(),
                                        )
                                        .changed()
                                    {
                                        self.model = if id == "ollama" {
                                            entry["models"][0]
                                                .as_str()
                                                .unwrap_or_default()
                                                .to_owned()
                                        } else {
                                            String::new()
                                        };
                                    }
                                    if self.provider == id {
                                        if id != "ollama" {
                                            ui.selectable_value(
                                                &mut self.model,
                                                String::new(),
                                                entry["usual"].as_str().map_or("Default".into(), |m| format!("Default ({m})")),
                                            );
                                        }
                                        for model in entry["models"]
                                            .as_array()
                                            .into_iter()
                                            .flatten()
                                            .filter_map(|v| v.as_str())
                                        {
                                            ui.selectable_value(
                                                &mut self.model,
                                                model.to_owned(),
                                                model,
                                            );
                                        }
                                    }
                                }
                            }
                        });
                } else if !self.result.is_empty() {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.label(drawable(ctx, &self.result));
                    });
                }
            }
        });
    }
}
