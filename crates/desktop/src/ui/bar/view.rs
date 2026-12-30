use super::*;

impl eframe::App for Bar {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.request.is_none() { ctx.request_repaint_after(Duration::from_millis(500)); }
        #[cfg(windows)]
        if self.place_bar { crate::ui::overlay::exclude_window("Openfall"); }
        self.poll_lock(ctx);
        self.poll(ctx);
        if self.screen_locked {
            self.summon.changes();
            self.typing_key.changes();
            self.poll_tasks(ctx);
            return;
        }
        if self.updating {
            egui::CentralPanel::default().show(ctx, |ui| { ui.label("Updating… Openfall opens again by itself."); });
            return;
        }
        self.poll_phone(ctx);
        self.poll_typing(ctx);
        self.poll_ear(ctx);
        self.poll_movie(ctx);
        if self.edit.as_ref().is_some_and(|(until,_)| *until <= Instant::now()) { self.edit = None; }
        let show_signal = crate::providers::config_dir()
            .is_some_and(|d| crate::ui::shortcut::take_show_signal(&d, &mut self.show_seen));
        if show_signal && self.request.is_none() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        let signal = crate::providers::config_dir()
            .is_some_and(|d| crate::ui::shortcut::take_summon_signal(&d, &mut self.summon_seen));
        let pending = std::mem::take(&mut self.pending_summon);
        let summoned = self.summon.pressed() || signal || pending;
        if self.summon.busy() && !self.conflict_shown && self.procs.is_empty() && self.result.is_empty() {
            self.conflict_shown = true;
            self.result = self.summon.status.clone();
            self.sync_height(ctx);
        }
        if summoned && self.request.is_none() {
            self.on_summon(ctx);
        }
        self.poll_later(ctx);
        if let Some(wait) = crate::ui::later::next_poll_wait(
            self.automatic,
            &self.waiting_tasks,
            !self.window_hits.is_empty() || !self.window_watches.is_empty(),
            !self.signals.pending.is_empty(),
            chrono::Local::now().timestamp(),
        ) {
            ctx.request_repaint_after(wait);
        }
        if std::mem::take(&mut self.place_bar) { self.monitor(ctx, None); }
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
                    let mut enable_auto = false;
                    let mut refresh = false;
                    while let Ok(ev) = live.events.try_recv() {
                        match ev {
                            LiveEvent::Ended => ended = true,
                            LiveEvent::Automatic => enable_auto = true,
                            LiveEvent::Timer | LiveEvent::Done => refresh = true,
                            LiveEvent::Text(text) => self.result = text,
                        }
                    }
                    if enable_auto { self.enable_automatic_from_task(); }
                    if refresh {
                        self.last_later_poll = Instant::now() - Duration::from_secs(2);
                        self.refresh_waiting();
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
                    if self.is_listening() || self.live.is_some() || !self.draft.is_empty() { self.drop_check(); }
                }
                let tasks_changed = self.poll_tasks(ctx);
                if !self.procs.is_empty() {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                if tasks_changed {
                    self.sync_height(ctx);
                }
                // The tick is there for a moment, and the next task does not wait for it.
                if !self.procs.is_empty() || self.ticked.is_some_and(|t| t.elapsed() > Duration::from_millis(1600)) { self.ticked = None; }
                if self.ticked.is_some() { ctx.request_repaint_after(Duration::from_millis(100)); }
                ui.horizontal(|ui| {
                    let recording = self.movie.mark(ui);
                    // Amber while auto mode is on.
                    let (sign, color) = if self.ticked.is_some() { ("✔", Color32::from_rgb(134, 224, 157)) } else { ("☰", if self.auto { Color32::from_rgb(255, 181, 61) } else { Color32::from_rgb(255, 253, 242) }) };
                    if ui
                        .button(egui::RichText::new(sign).color(color))
                        .on_hover_text("Choose model")
                        .clicked()
                    {
                        self.expanded = !self.expanded;
                        if self.expanded {
                            self.extras.refresh();
                            self.watch.refresh();
                        } else {
                            self.preview = None;
                            self.preview_at = None;
                            self.practice = None;
                        }
                        self.sync_height(ctx);
                    }
                    match self.extras.run_mode {
                        crate::engine::session::Mode::DryRun => {
                            ui.label(egui::RichText::new("Preview").small().color(Color32::from_rgb(255, 181, 61)));
                        }
                        crate::engine::session::Mode::Guide => {
                            ui.label(egui::RichText::new("Guide").small().color(Color32::from_rgb(134, 224, 157)));
                        }
                        crate::engine::session::Mode::Run => {}
                    }
                    if let Some(mode) = &self.dictation {
                        let width = if recording { 152. } else { 212. };
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            ui.add(egui::Label::new(&mode.line).truncate());
                            ui.add(egui::ProgressBar::new(self.ear.level).desired_width(width).desired_height(3.));
                        });
                        if ui.button("Stop").clicked() { self.finish_typing(); }
                    } else if self.voice_download.is_some() {
                        ui.label("Downloading local speech model…");
                        ctx.request_repaint_after(Duration::from_millis(200));
                    } else if self.practice.is_some() || self.preview.is_some() {
                        ui.label("Local only · Nothing sent");
                    } else if self.pulling {
                        ui.label(&self.setup);
                    } else {
                        let hint = if self.tasks.asking.is_some() {
                            if self.is_listening() { "Say yes or no, or type…" } else { "Type yes or no…" }
                        } else if !self.procs.is_empty() {
                            if self.is_listening() { "Speak to steer, say stop, or type…" } else { "Ask another task, or stop…" }
                        } else if self.is_listening() {
                            self.ear.trouble.as_deref().unwrap_or(if self.ear.status.is_empty() { "Listening…" } else { &self.ear.status })
                        } else {
                            "Ask Openfall…"
                        };
                        let edit_w = if self.extras.run_mode == crate::engine::session::Mode::Run { 205. } else { 155. };
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut self.draft)
                                .hint_text(hint)
                                .desired_width(edit_w - if recording { 60. } else { 0. }),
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
                        // Only on-device listening can check a speaker before forwarding the request.
                        if self.live.is_some() || (!self.is_listening() && self.use_live_voice()) {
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
                                    None => {
                                        let can_offer = !self.automatic && self.inside();
                                        match Live::start(&self.provider, &self.model, self.automatic, can_offer) {
                                        Ok(live) => {
                                            self.live = Some(live);
                                            self.result = "Starting…".into();
                                            ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., 160.)));
                                        }
                                        Err(_) => self.result = "Could not start live voice.".into(),
                                    }},
                                }
                            }
                        } else {
                            let label = if self.is_listening() { "■" } else { "🎤" };
                            let tip = if self.is_listening() { "Stop listening" } else { "Listen continuously" };
                            if ui.button(label).on_hover_text(tip).clicked() {
                                if self.is_listening() {
                                    self.stop_listening();
                                    if self.procs.is_empty() && self.result.is_empty() && !self.expanded {
                                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., 46.)));
                                    }
                                } else {
                                    self.result.clear();
                                    self.start_listening(ctx);
                                }
                            }
                        }
                    }
                    if ui.button("×").clicked() {
                        close()
                    }
                });
                #[cfg(feature = "mic")]
                if let Some(samples) = &self.voice_enrollment {
                    ui.label(format!("Say short sentence {} of 3.", samples.len() + 1));
                }
                #[cfg(feature = "mic")]
                if let Some((notice, at)) = self.voice_notice.filter(|(_, at)| at.elapsed() < Duration::from_secs(4)) {
                    ui.small(notice);
                    ctx.request_repaint_after(Duration::from_secs(4).saturating_sub(at.elapsed()));
                }
                if self.expanded && !self.result.is_empty() {
                    ui.horizontal(|ui| {
                        let line = self.result.replace('\n', " ");
                        ui.add(egui::Label::new(drawable(ctx, &line)).truncate());
                        self.movie.show(ui, &self.result);
                    });
                }
                self.watch.draw_save_prompt(ui, &mut self.result, &self.send, ctx);
                if self.expanded {
                    if self.dictation.is_some() {
                        ui.horizontal(|ui| {
                            let edit = ui.add(egui::TextEdit::singleline(&mut self.draft).hint_text("Ask Openfall…").desired_width(205.));
                            if (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || ui.button("Send").clicked() {
                                self.submit();
                            }
                        });
                    }
                    if !self.movie.running() && ui.button("Record screen").clicked() {
                        self.movie_request("record my screen", false);
                    }
                    egui::ScrollArea::vertical()
                        .max_height(180.)
                        .show(ui, |ui| {
                            // Also during a task: who has second thoughts need not wait for its end.
                            if self.live.is_none() {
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
                            // Without an AI there is one thing to do first.
                            let first = self.keys.wrong() || self.practice.is_none() && !keys::thinks(&self.agents);
                            if first { self.keys(ui); ui.separator(); }
                            if self.procs.is_empty() && self.live.is_none() && !self.is_listening() {
                                self.tools(ui);
                                if self.practice.is_some() || self.preview.is_some() || self.pulling { return; }
                            }
                            self.voice_setting(ui);
                            self.look_setting(ui);
                            if ui.button("My instructions…").clicked() {
                                self.instructions_draft = crate::agent::instructions::load();
                                self.memory_facts = crate::agent::memory::Memory::load().all_facts();
                                self.instructions_open = true;
                            }
                            let mut start_task = None;
                            let mut mctx = super::menu::MenuCtx {
                                result: &mut self.result,
                                diary: &mut self.diary,
                                memory_facts: &mut self.memory_facts,
                                start_task: &mut start_task,
                            };
                            self.extras.draw(ui, &mut mctx);
                            self.watch.draw_menu(ui, &mut self.result, &self.send, ctx, &mut start_task);
                            if let Some(line) = start_task {
                                self.expanded = false;
                                let cmds = self.tasks.start_task(&line, false);
                                self.apply_cmds(cmds);
                                ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., 160.)));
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
                                } else { self.conflict_shown = false; self.bind_typing(); self.summon.set(self.shortcut); }
                            }
                            if self.save_failed {
                                ui.label("Could not save shortcut.");
                            }
                            ui.small(&self.summon.status);
                            if ui.checkbox(&mut self.dictate,"Type by voice · Ctrl-Alt-Space").changed() {
                                if preference("dictation-off",!self.dictate).is_err() { self.dictate = !self.dictate; }
                                if !self.dictate && self.dictation.is_some() { self.stop_listening(); }
                                self.bind_typing();
                            }
                            if ui.checkbox(&mut self.tidy,"Tidy up long dictation").on_hover_text("Send pieces over 40 words to the selected model for punctuation.").changed()
                                && preference("tidy-dictation",self.tidy).is_err() {
                                self.tidy = !self.tidy;
                            }
                            if self.dictate && self.shortcut == "Ctrl-Alt-Space" {
                                ui.small("Ctrl-Alt-Space opens the bar");
                            } else if self.dictate && !self.typing_key.status.starts_with("Global shortcut active") {
                                ui.small("Shortcut unavailable · Say “type what I say”");
                            }
                            if ui.checkbox(&mut self.resident, "Keep shortcut active after closing & at login").changed() {
                                let saved = preference("shortcut-after-quit", self.resident).is_ok()
                                    && crate::ui::shortcut::set_autostart(self.resident).is_ok();
                                if !saved {
                                    self.resident = !self.resident;
                                    let _ = preference("shortcut-after-quit", self.resident);
                                    self.setup = "Could not update login shortcut setting.".into();
                                }
                            }
                            ui.separator();
                            if !first { self.keys(ui); }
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
                    if self.voice_consent {
                        ui.separator();
                        ui.label(format!(
                            "Download the local speech model ({})? It stays on this computer.",
                            crate::voice::whisper::MODEL_SIZE_LABEL
                        ));
                        ui.horizontal(|ui| {
                            if ui.button("Download").clicked() {
                                self.begin_model_download(ctx);
                            }
                            if ui.button("Cancel").clicked() {
                                self.voice_consent = false;
                                if self.procs.is_empty() && self.result.is_empty() {
                                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., 46.)));
                                }
                            }
                        });
                    }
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
                            egui::ScrollArea::vertical().id_salt("approval").max_height(96.).show(ui, |ui| {
                                ui.add(egui::Label::new(egui::RichText::new(&asking.confirm.about).small()).wrap());
                            });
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
                                let title = self.linked.name(&w.id).map(|name| format!("{name} is working")).unwrap_or_else(|| w.label());
                                if self.tasks.running.len()>1 {
                                    let [r,g,b] = w.tint();
                                    let text = format!("{mark} {}",w.short_label());
                                    ui.label(egui::RichText::new(drawable(ctx,&text)).background_color(Color32::from_gray(24)).color(Color32::from_rgb(r,g,b)));
                                    ui.label(drawable(ctx,&w.progress));
                                } else { ui.label(drawable(ctx, &format!("{mark} {title} · {}", w.progress))); }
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
                    if self.watch.is_recording() {
                        ui.horizontal(|ui| {
                            ui.small("● Watching…");
                            if ui.small_button("Stop").clicked() {
                                self.watch.stop(false, &mut self.result, self.send.clone(), ctx.clone());
                            }
                        });
                    }
                    if !self.result.is_empty() {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if self.picture.of(&self.result) { self.picture.show(ui); }
                            ui.label(drawable(ctx, &self.result));
                            self.movie.show(ui, &self.result);
                        });
                    }
                }
                self.sync_height(ctx);
            }
        });
        self.linked.show(ctx);
        self.show_diary(ctx);
        self.show_instructions(ctx);
        self.show_background_cards(ctx);
        self.minis.show(ctx);
    }
}

/// The small picture of a hidden page. A broken one is simply not drawn.
fn picture(jpeg: &[u8]) -> Option<egui::ColorImage> {
    let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(jpeg));
    let pixels = decoder.decode().ok()?;
    let (w, h) = decoder.dimensions()?;
    (w > 0 && h > 0 && pixels.len() == w * h * 3).then(|| egui::ColorImage::from_rgb([w, h], &pixels))
}

impl Bar {
    pub(super) fn preview_look(&self) {
        if !self.procs.is_empty() || self.live.is_some() || !self.tasks.running.is_empty() {
            return;
        }
        let ev = self.look.event(true).to_string();
        thread::spawn(move || {
            let Ok(exe) = std::env::current_exe() else { return };
            let mut cmd = Command::new(exe);
            cmd.arg("--overlay").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            if let Ok(mut child) = cmd.spawn() {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = writeln!(stdin, "{ev}");
                    let _ = stdin.flush();
                }
                let _ = child.wait();
            }
        });
    }

    fn look_setting(&mut self, ui: &mut egui::Ui) {
        use crate::ui::look::{Color, CursorSpeed, WordSize};
        ui.menu_button("Look", |ui| {
            let before = self.look;
            ui.small("Colour");
            for c in Color::ALL {
                ui.selectable_value(&mut self.look.color, c, c.label());
            }
            ui.separator();
            ui.small("Words on screen");
            for s in WordSize::ALL {
                ui.selectable_value(&mut self.look.size, s, s.label());
            }
            ui.separator();
            ui.small("Cursor speed");
            for sp in CursorSpeed::ALL {
                ui.selectable_value(&mut self.look.speed, sp, sp.label());
            }
            if self.look != before {
                if self.look.save().is_err() {
                    self.result = "Could not save look settings.".into();
                } else {
                    self.preview_look();
                }
            }
        });
    }

    fn show_instructions(&mut self, ctx: &egui::Context) {
        if !self.instructions_open { return; }
        let mut close = false;
        let mut save = false;
        let mut clear = false;
        let mut forget_fact: Option<String> = None;
        let mut forget_all = false;
        let builder = egui::ViewportBuilder::default()
            .with_title("My instructions").with_inner_size([520., 420.]);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("my-instructions"), builder, |ctx, kind| {
            close |= ctx.input(|i| i.viewport().close_requested());
            let show = |ui: &mut egui::Ui| {
                ui.label("Sent with every task as your own wishes. They never approve risky steps or turn off questions.");
                let count = self.instructions_draft.chars().count();
                ui.small(format!("{count} / {} characters", crate::agent::instructions::MAX_CHARS));
                egui::ScrollArea::vertical().id_salt("inst-edit").max_height(150.).show(ui, |ui| {
                    let edit = egui::TextEdit::multiline(&mut self.instructions_draft)
                        .hint_text("Use the mail app of this computer. Answer in German.")
                        .desired_width(f32::INFINITY)
                        .desired_rows(6);
                    if ui.add(edit).changed() && self.instructions_draft.chars().count() > crate::agent::instructions::MAX_CHARS {
                        self.instructions_draft = self.instructions_draft.chars().take(crate::agent::instructions::MAX_CHARS).collect();
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() { save = true; }
                    if ui.button("Clear").clicked() { clear = true; }
                    if ui.button("Close").clicked() { close = true; }
                });
                if !self.memory_facts.is_empty() {
                    ui.separator();
                    ui.small("What Openfall remembers:");
                    egui::ScrollArea::vertical().id_salt("inst-mem").max_height(120.).show(ui, |ui| {
                        for fact in &self.memory_facts {
                            ui.horizontal(|ui| {
                                ui.label(drawable(ctx, fact));
                                if ui.small_button("Remove").clicked() {
                                    forget_fact = Some(fact.clone());
                                }
                            });
                        }
                    });
                    if ui.small_button("Forget everything").clicked() { forget_all = true; }
                }
            };
            if kind == egui::ViewportClass::Embedded {
                egui::Window::new("My instructions").show(ctx, show);
            } else {
                egui::CentralPanel::default().show(ctx, show);
            }
        });
        if save {
            match crate::agent::instructions::save(&self.instructions_draft) {
                Ok(saved) => { self.instructions_draft = saved; self.result = "Instructions saved.".into(); close = true; }
                Err(_) => { self.result = "Could not save instructions.".into(); }
            }
        }
        if clear {
            self.instructions_draft.clear();
            let _ = crate::agent::instructions::save("");
            self.result = "Instructions cleared.".into();
        }
        if let Some(fact) = forget_fact {
            let mut m = crate::agent::memory::Memory::load();
            if m.forget_fact(&fact) { self.memory_facts = m.all_facts(); }
        }
        if forget_all {
            let mut m = crate::agent::memory::Memory::load();
            m.clear();
            crate::agent::diary::clear();
            self.memory_facts.clear();
        }
        if close { self.instructions_open = false; }
    }

    fn voice_setting(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(feature = "mic"))]
        ui.label("Only my voice is unavailable in this build.");
        #[cfg(feature = "mic")]
        ui.menu_button("Only my voice", |ui| {
            if let Some(samples) = &self.voice_enrollment {
                ui.label(format!("Say short sentence {} of 3.", samples.len() + 1));
                if ui.button("Cancel").clicked() {
                    self.stop_listening();
                    self.voice_consent = false;
                    self.result.clear();
                    ui.close_menu();
                }
            } else if self.voice_print.is_some() {
                ui.label("On · Your voice print stays on this device.");
                if crate::providers::models::is_live(&self.provider) { ui.label(crate::voice::print::UNAVAILABLE); }
                if ui.button("Remove voice print").clicked() {
                    let removed = crate::providers::config_dir().is_some_and(|d| {
                        std::fs::remove_file(d.join(crate::voice::print::FILE))
                            .map_or_else(|e| e.kind() == io::ErrorKind::NotFound, |_| true)
                    });
                    if removed {
                        let listening = self.is_listening();
                        self.stop_listening();
                        self.voice_print = None;
                        if listening { self.start_listening(ui.ctx()); }
                    } else { self.result = "Could not remove your voice print.".into(); }
                    ui.close_menu();
                }
            } else {
                ui.label("Off · Your voice print stays on this device.");
                if ui.add_enabled(self.procs.is_empty() && self.live.is_none(), egui::Button::new("Set up")).clicked() {
                    self.stop_listening();
                    if crate::voice::whisper::model_status() == crate::voice::whisper::ModelStatus::Ready {
                        self.voice_enrollment = Some(Vec::new());
                        self.start_listening(ui.ctx());
                        if self.is_listening() { self.result.clear(); }
                        else { self.voice_enrollment = None; }
                    } else {
                        self.result = "Only my voice needs on-device speech. Set up local speech first.".into();
                    }
                    ui.close_menu();
                }
            }
        });
    }

    fn show_diary(&mut self, ctx: &egui::Context) {
        let Some(text) = self.diary.as_deref() else { return };
        let mut close = false;
        let mut clear = false;
        let builder = egui::ViewportBuilder::default()
            .with_title("What Openfall did lately").with_inner_size([680., 450.]);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("task-log"), builder, |ctx, kind| {
            close |= ctx.input(|i| i.viewport().close_requested());
            let show = |ui: &mut egui::Ui| {
                ui.label("Your last tasks, their steps, and what happened. This log stays on this device.");
                ui.horizontal(|ui| {
                    if ui.button("Close").clicked() { close = true; }
                    if ui.button("Copy").clicked() { ctx.copy_text(text.to_owned()); }
                    if ui.button("Clear").clicked() { clear = true; }
                });
                egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(drawable(ctx, text)).monospace()).selectable(true));
                });
            };
            if kind == egui::ViewportClass::Embedded {
                egui::Window::new("What Openfall did lately").show(ctx, show);
            } else {
                egui::CentralPanel::default().show(ctx, show);
            }
        });
        if clear {
            crate::agent::diary::clear();
            self.diary = Some(crate::agent::diary::show(30));
        }
        if close { self.diary = None; }
    }

    /// Draw stacked non-focusing live preview cards in the lower-right corner of the screen.
    fn show_background_cards(&mut self, ctx: &egui::Context) {
        if self.cards.cards.is_empty() {
            return;
        }
        let screen = ctx.input(|i| i.viewport().monitor_size)
            .map(|s| [0.0_f32, 0.0, s.x, s.y])
            .unwrap_or([0.0, 0.0, 1280.0, 800.0]);
        let rects = self.cards.layout_rects(screen, 280.0, 168.0, 16.0, 10.0);
        let mut stop_ids = Vec::new();
        let mut dismiss_ids = Vec::new();
        let mut take_over: Vec<(String, String)> = Vec::new();
        let mut give_back = Vec::new();
        for (id, [x, y, w, h]) in rects {
            let Some(card) = self.cards.get(&id).cloned() else { continue };
            if let Some(jpeg) = card.frame_jpeg.as_ref().filter(|_| self.card_pictures.get(&id).is_none_or(|(h, _)| *h != card.frame_hash)) {
                if let Some(picture) = picture(jpeg) {
                    self.card_pictures.insert(id.clone(), (card.frame_hash, ctx.load_texture(format!("card {id}"), picture, Default::default())));
                }
            }
            let picture = self.card_pictures.get(&id).map(|(_, t)| t.clone());
            let worker = self.tasks.running.iter().find(|w|w.id==id && w.grouped()).map(|w|{
                let [r,g,b] = w.tint();
                (w.short_label(),egui::Color32::from_rgb(r,g,b))
            });
            let vp_id = egui::ViewportId::from_hash_of(("bg-card", &card.id));
            let builder = egui::ViewportBuilder::default()
                .with_title(&card.title)
                .with_decorations(false)
                .with_active(false)
                .with_always_on_top()
                .with_position([x, y])
                .with_inner_size([w, h]);
            ctx.show_viewport_immediate(vp_id, builder, |vctx, _| {
                egui::CentralPanel::default().show(vctx, |ui| {
                    ui.horizontal(|ui| {
                        if let Some((label,tint)) = &worker {
                            ui.label(egui::RichText::new(drawable(vctx,label)).strong().color(egui::Color32::BLACK).background_color(*tint));
                        } else { ui.strong(drawable(vctx, &card.title)); }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            match card.state {
                                crate::ui::cards::CardState::Running
                                | crate::ui::cards::CardState::Waiting
                                | crate::ui::cards::CardState::PausedForUser => {
                                    if ui.small_button("Stop").clicked() {
                                        stop_ids.push(card.id.clone());
                                    }
                                }
                                _ => {
                                    if ui.small_button("×").clicked() {
                                        dismiss_ids.push(card.id.clone());
                                    }
                                }
                            }
                        });
                    });
                    ui.small(drawable(vctx, &card.step));
                    if !card.url.is_empty() {
                        ui.small(drawable(vctx, &card.url));
                    }
                    ui.separator();
                    if let Some(answer) = &card.answer {
                        egui::ScrollArea::vertical().max_height(84.0).show(ui, |ui| {
                            ui.label(drawable(vctx, answer));
                            for src in &card.sources {
                                ui.small(drawable(vctx, src));
                            }
                        });
                    } else if card.state == crate::ui::cards::CardState::PausedForUser {
                        if ui.button("Give back").clicked() {
                            give_back.push(card.id.clone());
                        }
                    } else {
                        if let Some(t) = &picture {
                            let rect = ui.add(egui::Image::new(t).max_size(egui::vec2(ui.available_width(), 74.0))).rect;
                            if let (Some((_,tint)),Some([x,y])) = (&worker,card.cursor) {
                                let pos = rect.min + rect.size()*egui::vec2(x as f32/1000.,y as f32/1000.);
                                ui.painter().circle(pos,4.,*tint,egui::Stroke::new(1.5,egui::Color32::BLACK));
                            }
                        }
                        if !card.url.is_empty() && ui.button("Open page").clicked() {
                            take_over.push((card.id.clone(), card.url.clone()));
                        }
                    }
                });
            });
        }
        for id in stop_ids {
            self.cards.mark_stopped(&id);
            let cmds = self.tasks.stop_one(&id);
            self.apply_cmds(cmds);
        }
        for (id, url) in take_over {
            if let Some(proc) = self.procs.get(&id) {
                let _ = proc.tx.send(Tell::Takeover(url));
            } else if url.starts_with("https://") || url.starts_with("http://") {
                // The task is over: the page simply opens in their own browser.
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
        }
        for id in give_back {
            if let Some(proc) = self.procs.get(&id) {
                let _ = proc.tx.send(Tell::Giveback);
            }
        }
        for id in dismiss_ids {
            self.card_pictures.remove(&id);
            self.cards.dismiss(&id);
        }
    }

    pub(super) fn desired_height(&self) -> f32 {
        #[cfg(feature = "mic")]
        let voice_notice = self.voice_notice.is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(4));
        #[cfg(not(feature = "mic"))]
        let voice_notice = false;
        #[cfg(feature = "mic")]
        let enrolling = self.voice_enrollment.is_some();
        #[cfg(not(feature = "mic"))]
        let enrolling = false;
        let has_content = self.offers
            || self.voice_consent
            || self.late_question.is_some()
            || enrolling
            || !self.tasks.backlog.is_empty()
            || !self.result.is_empty()
            || !self.tasks.running.is_empty()
            || self.tasks.asking.is_some()
            || self.watch.is_recording()
            || self.live.is_some()
            || voice_notice;
        let picture = if !self.expanded && self.picture.of(&self.result) { self.picture.height(330.) } else { 0. };
        bar_height(self.expanded, self.watch.pending.is_some(), has_content) + picture
    }

    pub(super) fn sync_height(&mut self, ctx: &egui::Context) {
        let height = self.desired_height();
        if height != self.last_height {
            self.last_height = height;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(350., height)));
        }
    }
}

pub(super) fn bar_height(expanded: bool, watch_pending: bool, has_content: bool) -> f32 {
    match (expanded, watch_pending, has_content) {
        (true, true, _) => 360.,
        (true, false, _) => 260.,
        (false, true, _) => 220.,
        (false, false, true) => 160.,
        (false, false, false) => 46.,
    }
}

#[cfg(test)]
mod tests {
    use super::bar_height;

    #[test]
    fn bar_height_keeps_save_prompt_and_messages_visible() {
        // Small bar with nothing to show.
        assert_eq!(bar_height(false, false, false), 46.);
        // A message arriving while collapsed grows the bar.
        assert_eq!(bar_height(false, false, true), 160.);
        // Save learned routine prompt is tall enough whether menu is closed or open.
        assert_eq!(bar_height(false, true, false), 220.);
        assert_eq!(bar_height(false, true, true), 220.);
        assert_eq!(bar_height(true, true, false), 360.);
        // Open menu without save prompt.
        assert_eq!(bar_height(true, false, false), 260.);
        assert_eq!(bar_height(true, false, true), 260.);
    }
}
