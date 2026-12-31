use super::*;

impl eframe::App for Bar {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.request.is_none() { ctx.request_repaint_after(Duration::from_millis(500)); }
        #[cfg(windows)]
        if self.place_bar && std::env::var_os("OPENFALL_SHOWN").is_none() { crate::ui::overlay::exclude_window("Openfall"); }
        if std::env::var_os("OPENFALL_BAR_LOG").is_some() {
            ctx.input(|i| eprintln!("{:.2} focused {} pointer {:?} events {} locked {} typing {} open {}", i.time, i.focused, i.pointer.latest_pos(), i.events.len(), self.screen_locked, self.typing, self.window.open));
        }
        self.poll_lock(ctx);
        self.poll(ctx);
        if self.screen_locked {
            self.summon.changes();
            self.typing_key.changes();
            self.poll_tasks(ctx);
            return;
        }
        if self.updating {
            egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(place::EDGE)).show(ctx, |ui| self.island(ui));
            self.fit(ctx, island::HIGH);
            self.cut(ctx, frame);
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
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(place::EDGE)).show(ctx, |ui| {
            // Taller than the window: what it holds says how high the window has to be.
            let room = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.available_width(), 1000.));
            let used = ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                ui.spacing_mut().item_spacing.y = 8.;
                if self.request.is_some() { self.review(ui); } else { self.island(ui); }
            }).response.rect;
            self.fit(ctx, used.height());
        });
        self.cut(ctx, frame);
        self.linked.show(ctx);
        self.show_window(ctx);
        self.show_tour(ctx);
        self.show_background_cards(ctx);
        self.minis.show(ctx);
    }
    /// Only the island and its bubbles are seen of the window.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { [0.; 4] }
}

impl Bar {
    /// An agent from outside asks whether it may do this.
    fn review(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(request) = &self.request else { return };
        let seconds = 45u64.saturating_sub(self.started.elapsed().as_secs());
        if seconds == 0 { ctx.send_viewport_cmd(ViewportCommand::Close); return; }
        let (mut close, mut allow) = (false, false);
        island::bubble(ui, |ui| {
            if !self.expanded {
                self.expanded = ui.button(format!("Openfall  ·  Review   {seconds}s")).clicked();
                return;
            }
            ui.heading(request["title"].as_str().unwrap_or_default());
            egui::ScrollArea::vertical().max_height(160.).show(ui, |ui| { ui.label(request["detail"].as_str().unwrap_or_default()); });
            ui.horizontal(|ui| {
                close = ui.button("Deny").clicked();
                allow = ui.button("Allow once").clicked();
                ui.weak(format!("{seconds}s"));
            });
        });
        if allow { println!("allow"); let _ = io::stdout().flush(); }
        if close || allow { ctx.send_viewport_cmd(ViewportCommand::Close); }
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    /// The window is as big as what it shows, for what it covers nobody can click, and stays in the middle.
    fn fit(&mut self, ctx: &egui::Context, high: f32) {
        let wide = if self.has_bubbles() { island::WIDE } else { 0. }.max(self.island.room(ctx.input(|i| i.time))).max(place::least() - 2. * place::EDGE);
        let size = egui::vec2(wide, high).ceil() + egui::Vec2::splat(2. * place::EDGE);
        if self.fitted == Some((size, self.hook)) { return; }
        self.fitted = Some((size, self.hook));
        #[cfg(target_os = "linux")]
        if crate::ui::kept_in_place() { self.hook = None; }
        if let Some(hook) = self.hook { ctx.send_viewport_cmd(ViewportCommand::OuterPosition(hook.at(size))); }
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        ctx.request_repaint();
    }

    /// Some graphics drivers paint what is transparent black. Windows cuts it off then, and clicks beside the island go through.
    #[cfg(windows)]
    fn cut(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle::Win32};
        let k = ctx.pixels_per_point();
        let parts: Vec<[i32; 5]> = island::covered(ctx).iter().map(|(r, round)| {
            let r = *r * k;
            // One more on each side: the soft edge stays where transparency works.
            [r.left().floor() as i32 - 1, r.top().floor() as i32 - 1, r.right().ceil() as i32 + 1, r.bottom().ceil() as i32 + 1, (2. * round * k) as i32]
        }).collect();
        if parts.is_empty() || parts == self.cut { return; }
        if let Ok(Win32(window)) = frame.window_handle().map(|h| h.as_raw()) {
            if crate::ui::overlay::cut_window(window.hwnd.get(), &parts) { self.cut = parts; }
        }
    }
    #[cfg(not(windows))]
    fn cut(&mut self, ctx: &egui::Context, _: &eframe::Frame) { island::covered(ctx); }

    fn enrolling(&self) -> bool {
        #[cfg(feature = "mic")]
        { self.voice_enrollment.is_some() }
        #[cfg(not(feature = "mic"))]
        { false }
    }
    fn notice(&self) -> Option<&'static str> {
        #[cfg(feature = "mic")]
        { self.voice_notice.filter(|(_, at)| at.elapsed() < Duration::from_secs(4)).map(|(n, _)| n) }
        #[cfg(not(feature = "mic"))]
        { None }
    }
    /// Without an AI there is one thing to do first.
    fn needs_ai(&self) -> bool { self.keys.wrong() || !keys::thinks(&self.agents) }
    /// Words that only say what the island shows by itself.
    fn only_says_it_hears(&self) -> bool { self.live.is_some() && ["Listening…", "Starting…"].contains(&self.result.as_str()) }
    fn has_answer(&self) -> bool { !self.result.is_empty() && !self.only_says_it_hears() && !(self.watch.is_recording() && self.result.starts_with("Watching")) }
    fn has_bubbles(&self) -> bool {
        self.request.is_some() || self.expanded || self.welcomes() || self.voice_consent || self.late_question.is_some() || self.tasks.asking.is_some()
            || self.tasks.running.len() > 1 || !self.tasks.backlog.is_empty() || self.watch.is_recording() || self.watch.pending.is_some()
            || self.enrolling() || self.notice().is_some() || self.has_answer()
    }
    /// The first words, and later on only as long as there is no AI and the field is open.
    fn welcomes(&self) -> bool { self.tour.is_none() && !self.expanded && self.procs.is_empty() && !self.has_answer() && (self.welcome || self.typing && self.needs_ai()) }
    pub(super) fn welcomed(&mut self) {
        if std::mem::take(&mut self.welcome) { let _ = preference("practiced", true); }
    }

    /// What the island is now: its form, its words and its button.
    fn state(&self) -> (island::Form, String, island::Mood, island::Knob) {
        use island::{Form, Knob, Mood};
        let hears = self.is_listening() || self.live.is_some();
        let running = &self.tasks.running;
        let works = !self.procs.is_empty();
        let mood = if self.tasks.asking.is_some() { Mood::Waits } else if works && !running.iter().all(|w| w.watches) || self.updating { Mood::Works } else { Mood::Rests };
        if let Some(mode) = &self.dictation { return (Form::Line, mode.line.clone(), mood, Knob::Stop); }
        let line = if self.updating { "Updating… Openfall opens again by itself.".into() }
            else if self.tasks.asking.is_some() { "Waiting for you".into() }
            else if self.voice_download.is_some() { "Downloading local speech model…".into() }
            else if self.pulling { self.setup.clone() }
            else if running.len() > 1 { running.iter().map(|w| w.short_label()).collect::<Vec<_>>().join("  ·  ") }
            else if let Some(w) = running.first() {
                let who = self.linked.name(&w.id).map(|name| format!("{name} is working"));
                who.unwrap_or_else(|| if w.progress.is_empty() { w.label() } else { w.progress.clone() })
            }
            else if self.only_says_it_hears() { self.result.clone() }
            else if hears { self.ear.trouble.clone().unwrap_or_else(|| if self.ear.status.is_empty() { "Listening…".into() } else { self.ear.status.clone() }) }
            else { String::new() };
        let form = if self.typing || !self.draft.is_empty() { Form::Open } else if line.is_empty() { Form::Small } else { Form::Line };
        let knob = if !self.draft.trim().is_empty() { Knob::Send }
            else if works { Knob::Stop }
            else if hears { Knob::Hears(self.ear.level) }
            else { Knob::Mic };
        (form, line, mood, knob)
    }

    fn island(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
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
                self.last_later_poll = super::ago(2);
                self.refresh_waiting();
            }
            if ended {
                if let Some(live) = self.live.take() { live.stop(); }
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.checking.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
            if self.is_listening() || self.live.is_some() || !self.draft.is_empty() { self.drop_check(); }
        }
        self.poll_tasks(ctx);
        if !self.procs.is_empty() { ctx.request_repaint_after(Duration::from_millis(100)); }
        // It went out of the way of a click: back to its place when the work is over.
        else if self.hook != self.home { self.hook = self.home; }
        // The tick is there for a moment, and the next task does not wait for it.
        if !self.procs.is_empty() || self.ticked.is_some_and(|t| t.elapsed() > Duration::from_millis(1600)) { self.ticked = None; }
        if self.ticked.is_some() || self.voice_download.is_some() { ctx.request_repaint_after(Duration::from_millis(100)); }
        // The person went on somewhere else: an empty field closes, a half-written request stays.
        if ctx.input(|i| i.focused) { self.had_keyboard = true; }
        else if std::mem::take(&mut self.had_keyboard) && self.draft.is_empty() {
            self.typing = false;
            if !self.offers && !self.needs_ai() { self.expanded = false; }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) { (self.typing, self.expanded) = (false, false); self.welcomed(); }

        let (form, line, mood, knob) = self.state();
        let hint = if self.tasks.asking.is_some() { "Type yes or no…" }
            else if !self.procs.is_empty() { "Add to it, or ask something else…" }
            else { "Ask Openfall…" };
        let tag = match self.extras.run_mode {
            crate::engine::session::Mode::DryRun => Some(("Preview", island::AMBER)),
            crate::engine::session::Mode::Guide => Some(("Guide", island::LEAF)),
            crate::engine::session::Mode::Run => None,
        };
        let line = drawable(ctx, &line.replace('\n', " "));
        let shown = island::Shown { form, line: &line, hint, mood, auto: self.auto, knob, ticked: self.ticked.is_some(), tag, recording: self.movie.seconds(),
            still: place::still(), focus: std::mem::take(&mut self.focus_input) };
        let got = self.island.show(ui, &shown, &mut self.draft);
        if got.changed { self.prewarm(); }
        if got.close { ctx.send_viewport_cmd(ViewportCommand::Close); }
        if got.record { self.movie.stop(); }
        if got.menu || got.mark && form == island::Form::Open {
            self.expanded = !self.expanded;
            if self.expanded { self.extras.refresh(); self.watch.refresh(); } else { (self.preview, self.preview_at, self.offers) = (None, None, false); }
        } else if got.mark || got.middle {
            (self.typing, self.focus_input) = (true, true);
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if got.sent || got.knob && matches!(knob, island::Knob::Send) {
            if !self.draft.trim().is_empty() { self.typing = false; self.welcomed(); }
            self.submit();
            ctx.request_repaint();
        } else if got.knob { self.press_knob(knob, ctx); }
        self.bubbles(ui, ctx);
    }

    fn press_knob(&mut self, knob: island::Knob, ctx: &egui::Context) {
        if self.dictation.is_some() { self.finish_typing(); return; }
        match knob {
            island::Knob::Stop => { let cmds = self.tasks.stop_all(); self.apply_cmds(cmds); }
            island::Knob::Hears(_) => match self.live.take() {
                Some(live) => { live.stop(); self.result.clear(); }
                None => self.stop_listening(),
            },
            // Only on-device listening can check a speaker before forwarding the request.
            island::Knob::Mic if self.use_live_voice() => {
                let can_offer = !self.automatic && self.inside();
                match Live::start(&self.provider, &self.model, self.automatic, can_offer) {
                    Ok(live) => { self.live = Some(live); self.typing = false; self.result = "Starting…".into(); }
                    Err(_) => self.result = "Could not start live voice.".into(),
                }
            }
            island::Knob::Mic => {
                self.result.clear();
                self.start_listening(ctx);
                self.typing &= !self.is_listening();
            }
            island::Knob::Send => {}
        }
        ctx.request_repaint();
    }

    fn bubbles(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.expanded {
            island::bubble(ui, |ui| self.small_menu(ui));
        } else if self.welcomes() {
            island::bubble(ui, |ui| self.first_words(ui));
        }
        if let Some((asking, prompt)) = self.tasks.display_question().map(|(a, p)| (a.clone(), p)) {
            let mut answer = None;
            island::bubble(ui, |ui| {
                ui.label(drawable(ctx, &prompt));
                if !asking.confirm.about.is_empty() {
                    egui::ScrollArea::vertical().id_salt("approval").max_height(96.).show(ui, |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&asking.confirm.about).small().weak()).wrap());
                    });
                }
                ui.horizontal(|ui| {
                    if island::main_button(ui, "Yes").clicked() { answer = Some(Answer::Yes { softly: false }); }
                    if ui.button("No").clicked() { answer = Some(Answer::No); }
                    if self.is_listening() || self.live.is_some() { ui.weak("or just say it"); }
                });
            });
            if let Some(answer) = answer { let cmds = self.tasks.answer_active(answer); self.apply_cmds(cmds); }
        }
        if self.voice_consent {
            let mut said = None;
            island::bubble(ui, |ui| {
                ui.label(format!("To hear you, I need a speech model ({}). It works on this computer only.", crate::voice::whisper::MODEL_SIZE_LABEL));
                ui.horizontal(|ui| {
                    if island::main_button(ui, "Download").clicked() { said = Some(true); }
                    if ui.button("Not now").clicked() { said = Some(false); }
                });
            });
            match said { Some(true) => self.begin_model_download(ctx), Some(false) => self.voice_consent = false, None => {} }
        }
        if let Some((text, question)) = self.late_question.clone() {
            let idle = self.automatic && self.inside() && self.procs.is_empty() && self.live.is_none();
            let (mut run, mut skip) = (false, false);
            island::bubble(ui, |ui| {
                ui.label(drawable(ctx, &question));
                ui.horizontal(|ui| {
                    run = ui.add_enabled(idle, egui::Button::new("Run now")).clicked();
                    skip = ui.button("Skip").clicked();
                });
            });
            if skip || run && self.start_due(text, None, None) { self.late_question = None; }
        }
        if self.tasks.running.len() > 1 || !self.tasks.backlog.is_empty() {
            let mut stop_id: Option<String> = None;
            island::bubble(ui, |ui| {
                for w in &self.tasks.running {
                    ui.horizontal(|ui| {
                        let [r, g, b] = w.tint();
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4., Color32::from_rgb(r, g, b));
                        ui.label(drawable(ctx, &w.short_label()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !w.cancelled && ui.small_button("Stop").clicked() { stop_id = Some(w.id.clone()); }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.add(egui::Label::new(egui::RichText::new(drawable(ctx, &w.progress)).weak()).truncate()); });
                        });
                    });
                }
                if !self.tasks.backlog.is_empty() { ui.weak(format!("Next: {} more", self.tasks.backlog.len())); }
            });
            if let Some(id) = stop_id { let cmds = self.tasks.stop_one(&id); self.apply_cmds(cmds); }
        }
        if self.watch.is_recording() {
            let mut stop = false;
            island::bubble(ui, |ui| ui.horizontal(|ui| { ui.colored_label(island::EMBER, "●"); ui.label("Watching"); stop = ui.button("Done").clicked(); }));
            if stop { self.watch.stop(false, &mut self.result, self.send.clone(), ctx.clone()); }
        }
        if self.watch.pending.is_some() { island::bubble(ui, |ui| self.watch.draw_save_prompt(ui, &mut self.result, &self.send, ctx)); }
        #[cfg(feature = "mic")]
        if let Some(samples) = &self.voice_enrollment {
            let n = samples.len() + 1;
            island::bubble(ui, |ui| ui.label(format!("Say short sentence {n} of 3.")));
        }
        if let Some(notice) = self.notice() {
            island::bubble(ui, |ui| ui.label(notice));
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.answer(ui, ctx);
    }

    /// What it has to say. It goes by itself, but not while the pointer is on it; a click puts it away.
    fn answer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.has_answer() { self.said = None; return; }
        if self.said.as_ref().is_none_or(|(s, _)| *s != self.result) { self.said = Some((self.result.clone(), Instant::now())); }
        let drawn = self.picture.of(&self.result);
        let got = island::bubble(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("answer").max_height(420.).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if drawn { self.picture.show(ui); }
                let words = ui.add(egui::Label::new(drawable(ctx, &self.result)).wrap().sense(egui::Sense::click()));
                words.context_menu(|ui| if ui.button("Copy").clicked() { ui.ctx().copy_text(self.result.clone()); ui.close_menu(); });
                self.movie.show(ui, &self.result);
                words.clicked()
            }).inner
        });
        let words = self.result.split_whitespace().count() as f32;
        let time = Duration::from_secs_f32((6. + 0.4 * words).clamp(12., 60.) + if drawn { 20. } else { 0. });
        let near = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| got.response.rect.contains(p));
        if near { if let Some((_, since)) = &mut self.said { *since = Instant::now(); } }
        let over = self.procs.is_empty() && self.said.as_ref().is_some_and(|(_, since)| since.elapsed() > time);
        if got.inner || over { self.result.clear(); ctx.request_repaint(); }
    }

    fn first_words(&mut self, ui: &mut egui::Ui) {
        if self.welcome {
            ui.heading("Hi, I’m Openfall");
            let key = if self.shortcut == "Off" { String::new() } else { format!(" Press {} to call me any time.", self.shortcut.replace('-', " + ")) };
            ui.label(format!("Tell me what you want done and I do it on this computer.{key}"));
        }
        if self.needs_ai() {
            ui.strong("One thing first: which AI should I think with?");
            self.keys(ui);
            return;
        }
        for example in ["Put my downloads in folders by kind", "Find a free table for two tonight", "Compare three laptops under 900"] {
            if ui.button(example).clicked() {
                (self.draft, self.typing, self.focus_input) = (example.into(), true, true);
                self.welcomed();
            }
        }
    }

    fn small_menu(&mut self, ui: &mut egui::Ui) {
        // Also during a task: who has second thoughts need not wait for its end.
        if self.live.is_none() {
            self.auto_mode(ui);
            if self.offers { return; }
        }
        if self.needs_ai() { self.keys(ui); }
        ui.horizontal_wrapped(|ui| {
            // What was begun in the window goes on there.
            if ui.button("Settings and activity…").clicked() { self.open_window(window::Page::default()); self.expanded = false; }
            if !self.movie.running() && ui.button("Record screen").clicked() { self.expanded = false; self.movie_request("record my screen", false); }
        });
        if self.updating || self.release.is_some() { self.update_now(ui); }
        if !self.summon.status.is_empty() && !self.summon.status.starts_with("Global shortcut active") { ui.weak(&self.summon.status); }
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

    pub(super) fn waiting(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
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

    pub(super) fn shortcut_choice(&mut self, ui: &mut egui::Ui) {
        super::window::part(ui, "Shortcut", |ui| {
            let previous = self.shortcut;
            ui.weak("Opens Openfall in any app");
            ui.horizontal_wrapped(|ui| for key in SHORTCUTS { controls::chip(ui, &mut self.shortcut, key, key.replace('-', " + ")); });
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
            if controls::switch(ui, &mut self.resident, "Always ready", "The shortcut works after closing Openfall and after the start of the computer").changed() {
                let saved = preference("shortcut-after-quit", self.resident).is_ok()
                    && crate::ui::shortcut::set_autostart(self.resident).is_ok();
                if !saved {
                    self.resident = !self.resident;
                    let _ = preference("shortcut-after-quit", self.resident);
                    self.setup = "Could not update login shortcut setting.".into();
                }
            }
        });
    }

    pub(super) fn typing_choice(&mut self, ui: &mut egui::Ui) {
        super::window::part(ui, "Type by voice", |ui| {
            if controls::switch(ui, &mut self.dictate, "Type by voice", "Hold Ctrl + Alt + Space in any app and speak").changed() {
                if preference("dictation-off",!self.dictate).is_err() { self.dictate = !self.dictate; }
                if !self.dictate && self.dictation.is_some() { self.stop_listening(); }
                self.bind_typing();
            }
            if controls::switch(ui, &mut self.tidy, "Tidy up long dictation", "Pieces over 40 words go to the chosen AI for punctuation").changed()
                && preference("tidy-dictation",self.tidy).is_err() {
                self.tidy = !self.tidy;
            }
            if self.dictate && self.shortcut == "Ctrl-Alt-Space" {
                ui.small("Ctrl-Alt-Space opens the bar");
            } else if self.dictate && !self.typing_key.status.starts_with("Global shortcut active") {
                ui.small("Shortcut unavailable · Say “type what I say”");
            }
        });
    }

    pub(super) fn agent_choice(&mut self, ui: &mut egui::Ui) {
        if let Some(agents) = self.agents.as_array() {
            for entry in agents {
                let id = entry["id"].as_str().unwrap_or_default();
                if entry["available"] != true {
                    continue;
                }
                let name = entry["name"].as_str().unwrap_or_default();
                if controls::row(ui, self.provider == id, name, "").clicked() && self.provider != id {
                    self.provider = id.into();
                    self.model = if id == "ollama" { entry["models"][0].as_str().unwrap_or_default().to_owned() } else { String::new() };
                }
                if self.provider == id {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(8.);
                        if id != "ollama" { controls::chip(ui, &mut self.model, String::new(), entry["usual"].as_str().map_or("Default".into(), |m| format!("Default ({m})"))); }
                        for model in entry["models"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) { controls::chip(ui, &mut self.model, model.to_owned(), model); }
                    });
                }
            }
        }
    }

    /// Standing wishes, and what is remembered.
    pub(super) fn instructions(&mut self, ui: &mut egui::Ui) {
        use crate::agent::instructions::{self, MAX_CHARS};
        let ctx = ui.ctx().clone();
        super::window::part(ui, "My instructions", |ui| {
            let edit = egui::TextEdit::multiline(&mut self.instructions_draft).hint_text("Use the mail app of this computer. Answer in German.").desired_width(f32::INFINITY).desired_rows(4);
            if ui.add(edit).changed() && self.instructions_draft.chars().count() > MAX_CHARS { self.instructions_draft = self.instructions_draft.chars().take(MAX_CHARS).collect(); }
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    match instructions::save(&self.instructions_draft) {
                        Ok(saved) => { self.instructions_draft = saved; self.result = "Instructions saved.".into(); }
                        Err(_) => self.result = "Could not save instructions.".into(),
                    }
                }
                ui.weak(format!("Sent with every task. They never approve a risky step. {} / {MAX_CHARS}", self.instructions_draft.chars().count()));
            });
        });
        super::window::part(ui, "What it remembers", |ui| {
            if self.memory_facts.is_empty() { ui.weak("Nothing yet. Say “remember that I am vegetarian”."); }
            let mut forget = None;
            for fact in &self.memory_facts {
                ui.horizontal_wrapped(|ui| { if ui.small_button("Forget").clicked() { forget = Some(fact.clone()); } ui.label(drawable(&ctx, fact)); });
            }
            if let Some(fact) = forget {
                let mut m = crate::agent::memory::Memory::load();
                if m.forget_fact(&fact) { self.memory_facts = m.all_facts(); }
            }
            if !self.forgets { self.forgets = ui.button("Forget everything…").clicked(); return; }
            ui.label("Everything it remembers and the log of your last tasks are deleted.");
            ui.horizontal(|ui| {
                if ui.button("Forget everything").clicked() {
                    self.forgets = false;
                    crate::agent::memory::Memory::load().clear();
                    crate::agent::diary::clear();
                    self.memory_facts.clear();
                }
                if ui.button("Keep").clicked() { self.forgets = false; }
            });
        });
    }

    pub(super) fn look_setting(&mut self, ui: &mut egui::Ui) {
        use crate::ui::look::{Color, CursorSpeed, WordSize};
        super::window::part(ui, "Cursor and drawings", |ui| {
            let before = self.look;
            ui.weak("Colour");
            ui.horizontal_wrapped(|ui| for c in Color::ALL {
                controls::chip(ui, &mut self.look.color, c, c.label());
            });
            ui.add_space(6.);
            ui.weak("Words on screen");
            ui.horizontal_wrapped(|ui| for s in WordSize::ALL {
                controls::chip(ui, &mut self.look.size, s, s.label());
            });
            ui.add_space(6.);
            ui.weak("Cursor speed");
            ui.horizontal_wrapped(|ui| for sp in CursorSpeed::ALL {
                controls::chip(ui, &mut self.look.speed, sp, sp.label());
            });
            if self.look != before {
                if self.look.save().is_err() {
                    self.result = "Could not save look settings.".into();
                } else {
                    self.preview_look();
                }
            }
        });
    }

    pub(super) fn voice_setting(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(feature = "mic"))]
        ui.label("Only my voice is unavailable in this build.");
        #[cfg(feature = "mic")]
        super::window::part(ui, "Only my voice", |ui| {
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

    /// Draw stacked non-focusing live preview cards in the lower-right corner of the screen.
    fn show_background_cards(&mut self, ctx: &egui::Context) {
        if self.cards.cards.is_empty() {
            return;
        }
        let screen = ctx.input(|i| i.viewport().monitor_size)
            .map(|s| [0.0_f32, 0.0, s.x, s.y])
            .unwrap_or([0.0, 0.0, 1280.0, 800.0]);
        let rects = self.cards.layout_rects(screen, 280.0, |c| {
            // No bigger than what there is to see.
            if c.answer.is_some() { 168.0 } else if c.frame_jpeg.is_some() && c.state != crate::ui::cards::CardState::PausedForUser { 240.0 } else { 112.0 }
        }, 16.0, 10.0);
        let mut stop_ids = Vec::new();
        let mut dismiss_ids = Vec::new();
        let mut take_over: Vec<(String, String)> = Vec::new();
        let mut give_back = Vec::new();
        let aside = self.tasks.running.iter().any(|w| w.acted_seq > 0);
        for (id, [x, y, w, h]) in rects {
            let Some(card) = self.cards.get(&id).cloned() else { continue };
            if aside && card.state.over() { continue; }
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
                .with_window_type(egui::X11WindowType::Notification)
                .with_window_level(if card.state.over() { egui::WindowLevel::Normal } else { egui::WindowLevel::AlwaysOnTop })
                .with_transparent(true)
                .with_taskbar(false)
                .with_mouse_passthrough(aside)
                .with_position([x, y])
                .with_inner_size([w, h]);
            ctx.show_viewport_immediate(vp_id, builder, |vctx, _| {
                egui::CentralPanel::default().frame(island::frame().inner_margin(12.)).show(vctx, |ui| {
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
                            let rect = ui.add(egui::Image::new(t).max_size(egui::vec2(ui.available_width(), 142.0))).rect;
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
}
