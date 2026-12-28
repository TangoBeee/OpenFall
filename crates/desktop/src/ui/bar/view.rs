use super::*;

impl eframe::App for Bar {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if self.edit.as_ref().is_some_and(|(until,_)| *until <= Instant::now()) { self.edit = None; }
        let signal = crate::providers::config_dir()
            .is_some_and(|d| crate::ui::shortcut::take_summon_signal(&d, &mut self.summon_seen));
        let summoned = self.summon.pressed() || signal || std::mem::take(&mut self.pending_summon);
        if summoned && self.request.is_none() {
            self.on_summon(ctx);
        }
        self.poll_later(ctx);
        if self.automatic || !self.waiting_tasks.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        // First typed key while listening ends listening immediately and is kept in the draft.
        if self.listening.is_some() {
            let typed: String = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(t) | egui::Event::Paste(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect()
            });
            let mut active = true;
            if crate::ui::shortcut::interrupt_listening_with_typed(&mut active, &mut self.draft, &typed) {
                self.listening = None;
                self.focus_input = true;
            }
        }
        if std::mem::take(&mut self.place_bar) { self.monitor(ctx, None); }
        if let Some(Ok(result)) = self.listening.as_ref().map(|rx| rx.try_recv()) {
            self.listening = None;
            match result {
                Ok(text) => {
                    self.submit_text(text, true);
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
                let tasks_changed = self.poll_tasks(ctx);
                if !self.procs.is_empty() {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                if tasks_changed {
                    let height = if self.expanded { 260. }
                        else if self.tasks.asking.is_some() || !self.tasks.running.is_empty() || !self.result.is_empty() { 160. }
                        else { 46. };
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., height)));
                }
                // The tick is there for a moment, and the next task does not wait for it.
                if !self.procs.is_empty() || self.ticked.is_some_and(|t| t.elapsed() > Duration::from_millis(1600)) { self.ticked = None; }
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
                    } else if self.practice.is_some() || self.preview.is_some() {
                        ui.label("Local only · Nothing sent");
                    } else if self.pulling {
                        ui.label(&self.setup);
                    } else {
                        let hint = if self.tasks.asking.is_some() {
                            "Type yes or no…"
                        } else if !self.procs.is_empty() {
                            "Ask another task, or stop…"
                        } else {
                            "Ask Openfall…"
                        };
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut self.draft)
                                .hint_text(hint)
                                .desired_width(205.),
                        );
                        if std::mem::take(&mut self.focus_input) { edit.request_focus(); }
                        if edit.changed() {
                            self.prewarm()
                        }
                        if (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                            || ui.button("Send").clicked()
                        {
                            self.submit();
                            let tall = self.expanded || self.offers || !self.result.is_empty() || !self.tasks.running.is_empty() || self.tasks.asking.is_some();
                            if tall {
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
                                self.automatic_mode(ui);
                                if self.offers_automatic { return; }
                            }
                            if !self.waiting_tasks.is_empty() {
                                ui.separator();
                                ui.small("Waiting tasks & timers:");
                                let now = chrono::Local::now();
                                let mut cancel_id = None;
                                for t in &self.waiting_tasks {
                                    ui.horizontal(|ui| {
                                        let short: String = t.text.chars().take(36).collect();
                                        ui.small(drawable(ctx, &format!("{} · {short}", t.label(now))));
                                        if ui.small_button("Cancel").clicked() {
                                            cancel_id = Some(t.id);
                                        }
                                    });
                                }
                                if let Some(id) = cancel_id {
                                    let _ = crate::agent::later::Later::load().cancel(id);
                                    self.refresh_waiting();
                                }
                            }
                            if self.procs.is_empty() && self.live.is_none() && self.listening.is_none() {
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
                            ui.small(&self.summon.status);
                            if ui.checkbox(&mut self.resident, "Keep shortcut active after closing & at login").changed() {
                                let saved = preference("shortcut-after-quit", self.resident).is_ok()
                                    && crate::ui::shortcut::set_autostart(self.resident).is_ok();
                                if !saved {
                                    self.resident = !self.resident;
                                    self.setup = "Could not update login shortcut setting.".into();
                                }
                            }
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
                } else {
                    if let Some((text, question)) = self.late_question.clone() {
                        ui.separator();
                        ui.label(drawable(ctx, &question));
                        ui.horizontal(|ui| {
                            if ui.button("Skip").clicked() {
                                self.late_question = None;
                            }
                            let idle = self.automatic && self.inside() && self.procs.is_empty() && self.live.is_none();
                            if ui.add_enabled(idle, egui::Button::new("Run now")).clicked() && self.start_due(text, None, None) {
                                self.late_question = None;
                            }
                        });
                    }
                    if let Some((asking, prompt)) = self.tasks.display_question().map(|(a, p)| (a.clone(), p)) {
                        ui.separator();
                        ui.label(drawable(ctx, &prompt));
                        if !asking.confirm.about.is_empty() {
                            ui.small(drawable(ctx, &asking.confirm.about));
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Deny").clicked() {
                                let cmds = self.tasks.answer_active(Answer::No);
                                self.apply_cmds(cmds);
                            }
                            if ui.button("Allow once").clicked() {
                                let cmds = self.tasks.answer_active(Answer::Yes { softly: false });
                                self.apply_cmds(cmds);
                            }
                        });
                    }
                    if !self.tasks.running.is_empty() || !self.tasks.backlog.is_empty() {
                        ui.separator();
                        let mut stop_id: Option<String> = None;
                        let mut stop_all = false;
                        for w in &self.tasks.running {
                            ui.horizontal(|ui| {
                                let mark = if w.watches { "◷" } else { "•" };
                                ui.label(drawable(ctx, &format!("{mark} {} · {}", w.label(), w.progress)));
                                if !w.cancelled && ui.button("Stop").clicked() {
                                    stop_id = Some(w.id.clone());
                                }
                            });
                        }
                        if !self.tasks.backlog.is_empty() {
                            ui.small(format!("Queued: {}", self.tasks.backlog.len()));
                        }
                        if self.tasks.active_count() > 1 && ui.button("Stop all").clicked() {
                            stop_all = true;
                        }
                        if stop_all {
                            let cmds = self.tasks.stop_all();
                            self.apply_cmds(cmds);
                        } else if let Some(id) = stop_id {
                            let cmds = self.tasks.stop_one(&id);
                            self.apply_cmds(cmds);
                        }
                    }
                    if !self.result.is_empty() {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.label(drawable(ctx, &self.result));
                        });
                    }
                }
            }
        });
    }
}
