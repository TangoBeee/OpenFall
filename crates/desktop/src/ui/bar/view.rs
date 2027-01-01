use super::*;

/// The window with what a task has said.
const REPLY: &str = "Openfall says";
/// Where only the desktop decides about places, all stands under the island.
fn own_window() -> bool {
    #[cfg(target_os = "linux")]
    { !crate::ui::kept_in_place() }
    #[cfg(not(target_os = "linux"))]
    { true }
}

/// GNOME forgets that a window is to stay above the others when that is said before it is seen. So it is said again.
fn on_top(ctx: &egui::Context, seconds: f64) {
    if cfg!(target_os = "linux") && seconds < 1.5 { ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop)); }
}

/// So long the picture of the island that flies off lies still over the island, which goes meanwhile.
const COVERS: Duration = Duration::from_millis(70);

/// On Linux the desktop pushes a window out from under its panels, and the bird would fly beside its island.
#[cfg_attr(not(target_os = "linux"), allow(unused_mut, unused_variables))]
fn in_sight(ctx: &egui::Context, nest: egui::Pos2, mut flight: flight::Flight) -> flight::Flight {
    #[cfg(target_os = "linux")]
    if let Some([x, y, w, h]) = crate::platform::work_area() {
        let part = egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32)) / ctx.pixels_per_point();
        if part.contains(nest) { flight.sky = flight.sky.intersect(part); }
    }
    flight
}

impl eframe::App for Bar {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let close = ctx.input(|i| i.viewport().close_requested());
        if close && self.quit_timer.is_none() { self.quit(ctx); }
        if self.quit_timer.is_some() {
            if self.screen_locked || ctx.input(|i| i.viewport().minimized == Some(true)) || !self.show_flight(ctx) {
                if !close { ctx.send_viewport_cmd(ViewportCommand::Close); }
            } else if close { ctx.send_viewport_cmd(ViewportCommand::CancelClose); }
            // The island stays until the picture that takes its place is really there.
            if self.flight.as_ref().is_some_and(|(start, _)| start.is_none_or(|t| t.elapsed() < COVERS / 2)) {
                egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(place::EDGE)).show(ctx, |ui| self.island(ui));
            }
            return;
        }
        if close { return; }
        #[cfg(windows)]
        if self.place_bar && std::env::var_os("OPENFALL_SHOWN").is_none() { crate::ui::overlay::exclude_window("Openfall"); }
        on_top(ctx, ctx.input(|i| i.time));
        self.poll_lock(ctx);
        self.poll(ctx);
        if self.screen_locked {
            self.summon.changes();
            self.typing_key.changes();
            self.poll_tasks(ctx);
            return;
        }
        if self.updating {
            self.island.waiting = false;
            egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(place::EDGE)).show(ctx, |ui| self.island(ui));
            self.fit(ctx, island::HIGH);
            return;
        }
        self.poll_phone(ctx);
        self.poll_typing(ctx);
        self.poll_ear(ctx);
        self.poll_movie(ctx);
        if self.edit.as_ref().is_some_and(|(until,_)| *until <= Instant::now()) { self.edit = None; }
        let show_signal = crate::providers::config_dir()
            .is_some_and(|d| crate::ui::shortcut::take_show_signal(&d, &mut self.show_seen));
        if show_signal && self.request.is_none() { self.come_back(ctx); }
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
        self.tend_cursor(ctx);
        if let Some(wait) = crate::ui::later::next_poll_wait(
            self.automatic,
            &self.waiting_tasks,
            !self.window_hits.is_empty() || !self.window_watches.is_empty(),
            !self.signals.pending.is_empty(),
            chrono::Local::now().timestamp(),
        ) {
            ctx.request_repaint_after(wait);
        }
        if std::mem::take(&mut self.place_bar) {
            self.monitor(ctx, None);
            if let Some(nest) = self.nest(ctx) {
                self.flight = Some((None, in_sight(ctx, nest, flight::Flight::arrive(nest))));
                self.bring_cursor(ctx, true);
            } else { self.bring_cursor(ctx, false); }
        }
        self.island.waiting = self.show_flight(ctx);
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(place::EDGE)).show(ctx, |ui| {
            // Taller than the window: what it holds says how high the window has to be.
            let room = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.available_width(), 1000.));
            let used = ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                ui.spacing_mut().item_spacing.y = 8.;
                if self.request.is_some() { self.review(ui); } else { self.island(ui); }
            }).response.rect;
            self.fit(ctx, used.height());
        });
        if self.island.waiting || self.quit_timer.is_some() { return; }
        self.linked.show(ctx);
        self.show_reply(ctx);
        self.show_window(ctx);
        self.show_tour(ctx);
        self.show_background_cards(ctx);
        self.minis.show(ctx);
    }
    /// Only the island and its bubbles are seen of the window.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { [0.; 4] }
}

impl Bar {
    fn nest(&self, ctx: &egui::Context) -> Option<egui::Pos2> {
        if self.request.is_some() || self.updating || self.screen_locked || !own_window() || place::still()
            || std::env::var_os("OPENFALL_SHOWN").is_some() || ctx.input(|i| i.viewport().minimized == Some(true)) { return None; }
        self.middle()
    }
    pub(super) fn middle(&self) -> Option<egui::Pos2> {
        let size = self.fitted.map_or(egui::vec2(island::WIDE, island::HIGH) + egui::Vec2::splat(2. * place::EDGE), |(size, _)| size);
        let at = self.hook?.at(size);
        Some(at + egui::vec2(size.x / 2., place::EDGE + island::HIGH / 2.))
    }
    /// Out of sight, with its pointer. The shortcut and the small bird beside the clock bring it back.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(super) fn go_away(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        self.away = true;
        if self.procs.is_empty() && self.live.is_none() { self.cursor_goes(ctx); }
    }
    pub(super) fn come_back(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        (self.typing, self.had_keyboard, self.focus_input) = (true, false, true);
        self.is_back(ctx);
    }
    pub(super) fn is_back(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.away) && !self.cursor.alive() { self.bring_cursor(ctx, true); }
    }

    pub(super) fn quit(&mut self, ctx: &egui::Context) {
        self.cursor_goes(ctx);
        tray::gone();
        let Some(nest) = self.nest(ctx) else { ctx.send_viewport_cmd(ViewportCommand::Close); return };
        let start = Instant::now();
        let width = self.island.now(ctx.input(|i| i.time)).max(island::HIGH);
        self.flight = Some((None, in_sight(ctx, nest, flight::Flight::leave(nest, width))));
        // A hidden window may never get another frame. Dropping the bar disarms the timer.
        let (cancel, timer) = mpsc::channel();
        self.quit_timer = Some(cancel);
        thread::spawn(move || {
            let left = Duration::from_secs_f64(flight::LEAVES + 0.4).saturating_sub(start.elapsed());
            if let Err(mpsc::RecvTimeoutError::Timeout) = timer.recv_timeout(left) { std::process::exit(0); }
        });
        ctx.request_repaint();
    }

    /// The island waits for the bird, then opens while the last of it fades.
    fn show_flight(&mut self, ctx: &egui::Context) -> bool {
        use crate::ui::FLIGHT;
        let Some((start, flight)) = &mut self.flight else { return false };
        // Making its window takes a moment. The clock starts when the first picture of it is there.
        let first = start.is_none();
        let start = *start.get_or_insert_with(Instant::now);
        let t = if flight.leaving() { start.elapsed().saturating_sub(COVERS) } else { start.elapsed() }.as_secs_f64();
        if flight.done(t) { self.flight = None; return false; }
        let builder = egui::ViewportBuilder::default()
            .with_title(FLIGHT)
            .with_app_id("openfall")
            .with_decorations(false)
            .with_active(false)
            .with_window_type(egui::X11WindowType::Notification)
            .with_always_on_top()
            .with_transparent(true)
            .with_taskbar(false)
            .with_resizable(false)
            .with_mouse_passthrough(true)
            .with_position(flight.sky.min)
            .with_inner_size(flight.sky.size());
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(FLIGHT), builder, |vctx, _| {
            on_top(vctx, t);
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(vctx, |ui| flight.draw(ui.painter(), t));
        });
        if first { if let Some((start, _)) = &mut self.flight { *start = Some(Instant::now()); } }
        #[cfg(windows)]
        crate::ui::overlay::exclude_window(FLIGHT);
        // Close is delivered on the next frame. Have it ready when the fade ends.
        let Some((_, flight)) = &self.flight else { return false };
        if flight.leaving() && t >= flight::LEAVES - 0.04 { ctx.send_viewport_cmd(ViewportCommand::Close); }
        ctx.request_repaint();
        flight.leaving() || flight.waiting(t)
    }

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

    /// Where the island and its bubbles are: the window can be larger.
    pub(super) fn seen(&self, ctx: &egui::Context) -> Option<egui::Rect> {
        match (self.hook, self.fitted) {
            (Some(hook), Some((size, _))) => Some(egui::Rect::from_min_size(hook.at(size), size)),
            _ => ctx.input(|i| i.viewport().outer_rect),
        }
    }
    /// The window is as big as what it shows, for what it covers nobody can click, and stays in the middle.
    fn fit(&mut self, ctx: &egui::Context, high: f32) {
        let wide = if self.has_bubbles() { island::WIDE } else { 0. }.max(self.island.room(ctx.input(|i| i.time))).max(place::least() - 2. * place::EDGE);
        let size = egui::vec2(wide, high).ceil() + egui::Vec2::splat(2. * place::EDGE);
        if self.fitted == Some((size, self.hook)) { return; }
        self.fitted = Some((size, self.hook));
        #[cfg(target_os = "linux")]
        if crate::ui::kept_in_place() { self.hook = None; }
        let room = self.hook.map_or(size, |h| h.room(size));
        if self.roomy != Some((room, self.hook)) {
            self.roomy = Some((room, self.hook));
            if let Some(hook) = self.hook { ctx.send_viewport_cmd(ViewportCommand::OuterPosition(hook.at(room))); }
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(room));
        }
        #[cfg(target_os = "linux")]
        if let Some(id) = self.own_id {
            let k = ctx.pixels_per_point();
            let part = egui::Rect::from_min_size(egui::pos2((room.x - size.x) / 2., 0.), size) * k;
            crate::platform::only_clicks(id, [part.left().floor() as i16, 0, part.width().ceil() as i16, part.height().ceil() as i16]);
        }
        ctx.request_repaint();
    }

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
        self.request.is_some() || self.expanded || self.welcomes() || (self.prompt.is_some() || self.tasks.asking.is_some()) && !own_window()
            || self.watch.is_recording() || self.watch.pending.is_some()
            || self.enrolling() || self.notice().is_some() || self.has_answer() && !self.beside()
    }
    /// Does the answer stand in its own window? A word from the bar itself stands under the island.
    fn beside(&self) -> bool { own_window() && self.result == self.replied }
    /// The first words, and later on only as long as there is no AI and the field is open.
    fn welcomes(&self) -> bool { self.tour.is_none() && !self.expanded && self.prompt.is_none() && self.procs.is_empty() && !self.has_answer() && (self.welcome || self.typing && self.needs_ai()) }
    pub(super) fn welcomed(&mut self) {
        if std::mem::take(&mut self.welcome) { let _ = preference("practiced", true); }
    }

    /// What the island is now: its form, its words and its button.
    fn state(&self, jobs: &[(String, Color32)]) -> (island::Form, String, island::Mood, island::Knob) {
        use island::{Form, Knob, Mood};
        let hears = self.is_listening() || self.live.is_some();
        let running = &self.tasks.running;
        let works = !self.procs.is_empty();
        let active = works && running.iter().any(|w| !w.watches);
        let waiting = self.tasks.asking.is_some() || active && running.iter().any(|w| !w.watches && ["Waiting ", "Paused", "Please"].iter().any(|p| w.progress.starts_with(*p)));
        let mood = if waiting { Mood::Waits } else if active || self.updating { Mood::Works } else { Mood::Rests };
        if let Some(mode) = &self.dictation { return (Form::Line, mode.line.clone(), mood, Knob::Stop); }
        let line = if self.updating { "Updating… Openfall opens again by itself.".into() }
            // How to answer, not that it waits: the question itself stands beside the window.
            else if self.tasks.asking.is_some() { island::how_to_answer(hears, hears && crate::ui::shortcut::in_call()).into() }
            else if !jobs.is_empty() {
                let mut labels = jobs.iter().map(|(s, _)| s.as_str()).collect::<String>();
                if !self.tasks.backlog.is_empty() { labels.push_str(&format!(" +{}", self.tasks.backlog.len())); }
                labels
            }
            else if self.voice_download.is_some() { "Downloading local speech model…".into() }
            else if self.pulling { self.setup.clone() }
            else if let Some(w) = running.first() {
                if w.progress == "Working…" {
                    if let Some(left) = self.procs.get(&w.id).and_then(|p| Duration::from_millis(850).checked_sub(p.began.elapsed())) {
                        self.repaint.request_repaint_after(left);
                        if !self.typing { return (Form::Small, String::new(), mood, Knob::Stop); }
                    }
                }
                let who = self.linked.name(&w.id).map(|name| format!("{name} is working"));
                who.unwrap_or_else(|| if w.progress.is_empty() { w.label() } else { w.progress.clone() })
            }
            else if self.only_says_it_hears() && self.result == "Starting…" { "Connecting…".into() }
            else if hears { self.ear.trouble.clone().unwrap_or_else(|| if self.ear.status == "Listening…" { String::new() } else { self.ear.status.clone() }) }
            else { String::new() };
        let form = if self.typing { Form::Open } else if line.is_empty() { Form::Small } else { Form::Line };
        let knob = if self.typing && !self.draft.trim().is_empty() { Knob::Send }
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
                    LiveEvent::Text(text) => { self.minute = reply::asks(&text); self.replied.clone_from(&text); self.result = text; }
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
        }
        if self.checking.is_some() && (self.is_listening() || self.live.is_some() || !self.draft.is_empty()) { self.drop_check(); }
        self.poll_tasks(ctx);
        if self.tasks.asking.is_some() { self.prompt = None; }
        if self.procs.is_empty() && self.hook != self.home { self.hook = self.home; }
        if let Some(at) = self.ticked {
            let left = Duration::from_millis(1600).saturating_sub(at.elapsed());
            if !self.procs.is_empty() || left.is_zero() { self.ticked = None; } else { ctx.request_repaint_after(left); }
        }
        // The person went on somewhere else: an empty field closes, a half-written request stays.
        if ctx.input(|i| i.focused) { self.had_keyboard = true; }
        else if std::mem::take(&mut self.had_keyboard) && self.draft.is_empty() {
            self.typing = false;
            if !self.offers && !self.needs_ai() { self.expanded = false; }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.expanded {
                (self.expanded, self.offers) = (false, false);
            } else {
                self.drop_check();
                if let Some(live) = self.live.take() { live.stop(); }
                if self.dictation.is_some() || !self.keep_listening && self.is_listening() { self.stop_listening(); }
                self.prompt = None;
                self.draft.clear();
                self.result.clear();
                (self.typing, self.focus_input) = (false, false);
                self.welcomed();
            }
        }
        if !self.typing && !self.expanded && self.prompt.is_none() && self.picture.of(&self.result) && self.tasks.asking.is_none() {
            let step = ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) as isize - i.key_pressed(egui::Key::ArrowLeft) as isize);
            if step != 0 && self.picture.turn(step) { ctx.request_repaint(); }
        }
        let mut jobs = Vec::new();
        if self.tasks.running.len() > 1 {
            for w in &self.tasks.running {
                let [r, g, b] = w.tint();
                let prefix = if jobs.is_empty() { "" } else { "  " };
                let dot = if w.watches { "◷" } else { "•" };
                jobs.push((drawable(ctx, &format!("{prefix}{dot} {}", w.short_label().replace('\n', " "))), Color32::from_rgb(r,g,b)));
            }
        }
        let (form, line, mood, knob) = self.state(&jobs);
        let hint = if self.tasks.asking.is_some() || self.prompt.is_some() { "Type yes or no…" }
            else if !self.procs.is_empty() { "Add to it, or ask something else…" }
            else { "Ask Openfall…" };
        let tag = match self.extras.run_mode {
            crate::engine::session::Mode::DryRun => Some(("Preview", island::AMBER)),
            crate::engine::session::Mode::Guide => Some(("Guide", island::LEAF)),
            crate::engine::session::Mode::Run => None,
        };
        let line = drawable(ctx, &line.replace('\n', " "));
        let shown = island::Shown { form, line: &line, jobs: &jobs, hint, mood, auto: self.auto && self.inside() && self.live.is_none(), knob, ticked: self.ticked.is_some(),
            watching: self.waiting_tasks.iter().any(|t| !t.paused) || self.watch.is_recording(), tag, recording: self.movie.seconds(),
            still: place::still(), focus: std::mem::take(&mut self.focus_input) };
        super::letters::learn(ctx, &self.draft);
        let got = self.island.show(ui, &shown, &mut self.draft);
        if got.changed && self.prompt.is_none() { self.prewarm(); }
        if self.quit_timer.is_some() { return; }
        if got.close { self.quit(ctx); return; }
        if got.record { self.movie.stop(); }
        if got.menu || got.mark {
            self.expanded = !self.expanded;
            ctx.request_repaint();
            if !self.expanded { self.offers = false; }
        } else if got.middle {
            self.expanded = false;
            ctx.request_repaint();
            (self.typing, self.focus_input) = (true, true);
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if got.sent || got.knob && matches!(knob, island::Knob::Send) {
            if !self.draft.trim().is_empty() {
                self.typing = false;
                self.welcomed();
                // What is asked is about the window from before, so that one is in front again first.
                self.give_back(ctx);
            }
            self.submit();
            ctx.request_repaint();
        } else if got.knob { self.press_knob(knob, ctx); }
        if self.island.waiting { return; }
        self.bubbles(ui, ctx);
        // A click on it is not a wish to write in it.
        if !self.typing && !self.expanded && !ctx.wants_keyboard_input() && ctx.input(|i| i.focused && !i.pointer.any_down()) { self.give_back(ctx); }
    }

    /// macOS gives the keyboard back by itself. Elsewhere it stays with the last window clicked.
    fn give_back(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.focused) || self.gave.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) { return; }
        #[cfg(target_os = "linux")]
        { let Some(id) = self.own_id else { return }; crate::platform::give_back(id); }
        #[cfg(windows)]
        crate::platform::give_back();
        self.gave = Some(Instant::now());
    }

    pub(super) fn press_knob(&mut self, knob: island::Knob, ctx: &egui::Context) {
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
                match Live::start(&self.provider, &self.model, self.automatic, can_offer, self.cursor.clone(), ctx) {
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
        if !own_window() && self.prompt.is_some() && self.tasks.asking.is_none() {
            if let Some(words) = self.question(ctx) {
                let got = island::note(ui, &words.text);
                reply::copy_menu(&got, &words.text);
                if matches!(self.prompt, Some(reply::Prompt::Speech)) && letters::main_button(ui, "Download").clicked() { self.prompt = None; self.begin_model_download(ctx); }
                let at = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(ui.id().with("prompt"), Instant::now));
                let left = Duration::from_secs(60).saturating_sub(at.elapsed());
                if got.clicked() || left.is_zero() && !got.hovered() && !got.context_menu_opened() { self.prompt = None; ctx.request_repaint(); }
                else { ctx.request_repaint_after(if left.is_zero() { Duration::from_secs(1) } else { left }); }
            }
        } else {
            ctx.data_mut(|d| d.remove::<Instant>(ui.id().with("prompt")));
            if let Some((asking, prompt)) = self.tasks.display_question().filter(|_| !own_window()) {
                let text = if asking.confirm.about.is_empty() { prompt } else { format!("{prompt}\n{}", asking.confirm.about) };
                island::bubble(ui, |ui| ui.label(drawable(ctx, &text)));
            }
        }
        if self.expanded && (self.tasks.running.len() > 1 || !self.tasks.backlog.is_empty()) {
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
            island::note(ui, &format!("Say short sentence {n} of 3."));
        }
        if let Some(notice) = self.notice() {
            island::note(ui, notice);

        }
        if self.has_answer() && !self.beside() { self.answer(ui, ctx); } else { self.said = None; }
    }

    /// A word from the bar, right under the island. It goes by itself, but not while the pointer is on it; a click puts it away.
    fn answer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.said.as_ref().is_none_or(|(s, _)| *s != self.result) { self.said = Some((self.result.clone(), Instant::now())); }
        let got = island::note(ui, &drawable(ctx, &self.result));
        reply::copy_menu(&got, &self.result);
        let time = Duration::from_secs_f64(if self.result == self.replied { reply::time(&self.result, self.minute) } else { reply::notice_time(&self.result) });
        let Some((_, since)) = &mut self.said else { return };
        let left = time.saturating_sub(since.elapsed());
        if got.clicked() || left.is_zero() && !got.hovered() && !got.context_menu_opened() { self.result.clear(); ctx.request_repaint(); }
        else { ctx.request_repaint_after(if left.is_zero() { Duration::from_secs(1) } else { left }); }
    }

    fn question(&self, ctx: &egui::Context) -> Option<reply::Words> {
        if let Some((asking, prompt)) = self.tasks.display_question() {
            return Some(reply::Words { text: drawable(ctx, &prompt), about: drawable(ctx, &asking.confirm.about), asked: true, ..Default::default() });
        }
        let text = match self.prompt.as_ref()? {
            reply::Prompt::Speech => format!("To hear you, I need a speech model ({}). It works on this computer only. Download it now?", crate::voice::whisper::MODEL_SIZE_LABEL),
            reply::Prompt::Late(_, question) => drawable(ctx, question),
        };
        Some(reply::Words { text, asked: true, ..Default::default() })
    }

    /// What a task ended with or asks, beside the window the person looks at.
    fn show_reply(&mut self, ctx: &egui::Context) {
        if !own_window() { return; }
        let now = ctx.input(|i| i.time);
        let question = self.question(ctx);
        let asks = question.is_some();
        let words = question.or_else(|| (self.has_answer() && self.beside()).then(|| {
            let (text, from) = reply::sourced(&self.result);
            reply::Words { text: drawable(ctx, text), from: drawable(ctx, from), asked: self.minute, ..Default::default() }
        }));
        let drawn = self.picture.drawn().filter(|_| !asks && self.picture.of(&self.result));
        let stays = words.as_ref().map_or(0., |w| reply::time(&w.text, w.asked)).max(if drawn.is_some() { self.picture.time() } else { 0. });
        // Nobody can say yes before it can listen.
        let speech = asks && self.tasks.asking.is_none() && matches!(self.prompt, Some(reply::Prompt::Speech));
        let button = speech || !asks && self.movie.made(&self.result);
        let new = self.reply.tell(ctx, words, drawn, button, now);
        if !self.reply.up() { return; }
        if new { self.reply.at = self.place_of_reply(ctx); }
        let builder = egui::ViewportBuilder::default()
            .with_title(REPLY)
            .with_app_id("openfall")
            .with_decorations(false)
            .with_active(false)
            .with_window_type(egui::X11WindowType::Notification)
            .with_always_on_top()
            .with_transparent(true)
            .with_taskbar(false)
            .with_resizable(false)
            .with_position(self.reply.window().min)
            .with_inner_size(self.reply.window().size());
        let (mut touched, mut load) = (reply::Touched::default(), false);
        let (reply, picture, movie, result) = (&mut self.reply, &mut self.picture, &self.movie, &self.result);
        // Each one has its own window: the next one does not jump out of the last one.
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(("reply", reply.came.to_bits())), builder, |vctx, _| {
            on_top(vctx, now - reply.came);
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(vctx, |ui| {
                touched = reply.draw(ui, place::still(), now, &mut |ui| picture.show(ui), &mut |ui| if speech { load = letters::main_button(ui, "Download").clicked(); } else { movie.show(ui, result) });
            });
        });
        #[cfg(windows)]
        if std::env::var_os("OPENFALL_SHOWN").is_none() { crate::ui::overlay::exclude_window(REPLY); }
        if load { self.prompt = None; self.begin_model_download(ctx); }
        if self.reply.settle(&touched, stays, || crate::platform::untouched().map(|t| t.as_secs_f64()), now) {
            if !asks { self.result.clear(); } else if self.tasks.asking.is_none() { self.prompt = None; }
        }
        ctx.request_repaint_after(Duration::from_secs_f64(self.reply.next(stays, now)));
    }
    fn place_of_reply(&self, ctx: &egui::Context) -> egui::Pos2 {
        let k = ctx.pixels_per_point();
        let rect = |[x, y, w, h]: [f64; 4]| egui::Rect::from_min_size(egui::pos2(x as f32, y as f32) / k, egui::vec2(w as f32, h as f32) / k);
        let window = crate::platform::front_frame().map(rect);
        let island = self.home.map(|h| egui::Rect::from_min_size(h.at(egui::vec2(island::MOST, island::HIGH)), egui::vec2(island::MOST, island::HIGH)));
        // The screen with most of that window, which need not be the one with the island.
        let shared = |s: &egui::Rect| { let r = s.intersect(window.unwrap_or(egui::Rect::NOTHING)); if r.is_positive() { r.area() } else { 0. } };
        let screens: Vec<egui::Rect> = crate::platform::displays().into_iter().map(|(_, r)| rect(r)).collect();
        let screen = screens.iter().copied().filter(|s| shared(s) > 0.).max_by(|a, b| shared(a).total_cmp(&shared(b)))
            .or_else(|| screens.iter().copied().find(|s| island.is_some_and(|i| s.contains(i.center()))))
            .or(screens.first().copied())
            .unwrap_or(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280., 800.)));
        let pointer = crate::platform::pointer_at().map(|[x, y]| egui::pos2(x as f32, y as f32) / k);
        reply::spot(self.reply.size, screen, window, pointer, island.unwrap_or(egui::Rect::NOTHING))
    }

    fn first_words(&mut self, ui: &mut egui::Ui) {
        if self.welcome {
            ui.heading("Hi, I’m Openfall");
            let key = if self.shortcut == "Off" { String::new() } else { format!(" Press {} to call me any time.", self.shortcut.replace('-', " + ")) };
            ui.label(format!("Tell me what you need done. I do it on this computer, in your own apps, while you watch.{key}"));
        }
        if self.needs_ai() {
            ui.label(egui::RichText::new("Which AI thinks for me?").font(letters::bold(13.5)));
            self.keys(ui);
            return;
        }
        for example in ["Explain how an eclipse works", "Compare this year’s three best films", "Remind me in 2 minutes to stretch"] {
            if ui.button(example).clicked() {
                (self.draft, self.typing, self.focus_input) = (example.into(), true, true);
                self.welcomed();
            }
        }
    }

    fn small_menu(&mut self, ui: &mut egui::Ui) {
        // What was asked waits for an AI: only that matters now.
        if self.keys.wrong() { controls::rows(ui, |ui| self.keys(ui)); return; }
        let ctx = ui.ctx().clone();
        let stop = if self.dictation.is_some() { Some("Stop voice typing") }
            else if self.live.is_some() { Some("End live voice") }
            else if !self.procs.is_empty() { Some("Stop request") }
            else if self.is_listening() { Some("Stop listening") } else { None };
        if let Some(label) = stop {
            if ui.button(label).clicked() {
                self.expanded = false;
                self.press_knob(if self.live.is_some() || self.procs.is_empty() { island::Knob::Hears(0.) } else { island::Knob::Stop }, &ctx);
                return;
            }
        }
        let recording = self.movie.running();
        if ui.button(if recording { "Stop screen recording" } else { "Record screen" }).clicked() {
            self.expanded = false;
            if recording { self.movie.stop(); } else { self.movie_request("record my screen", false); }
            return;
        }
        #[cfg(windows)]
        if !recording && ui.button("Hide Openfall").clicked() {
            self.expanded = false;
            self.go_away(&ctx);
        }
        ui.separator();
        if self.live.is_none() {
            controls::rows(ui, |ui| self.auto_mode(ui));
            if self.offers { return; }
        }
        if self.summon.busy() && ui.button("Shortcut does not work…").clicked() {
            self.open_window(window::Page::Look);
            self.expanded = false;
        }
        if self.needs_ai() && ui.button("Which AI thinks for me?").clicked() { self.open_window(window::Page::Agent); self.expanded = false; }
        if ui.button("Settings and activity…").clicked() { self.open_window(window::Page::default()); self.expanded = false; }
        ui.separator();
        if self.updating || self.release.is_some() { controls::rows(ui, |ui| self.update_now(ui)); }
        if ui.button("Quit Openfall").clicked() { self.expanded = false; self.quit(&ctx); }
    }
}


/// The small picture of a hidden page. A broken one is simply not drawn.
fn picture(jpeg: &[u8]) -> Option<egui::ColorImage> {
    let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(jpeg));
    let pixels = decoder.decode().ok()?;
    let (w, h) = decoder.dimensions()?;
    (w > 0 && h > 0 && pixels.len() == w * h * 3).then(|| egui::ColorImage::from_rgb([w, h], &pixels))
}

/// "gpt-6-luna" is "GPT 6 Luna", as on the Mac.
fn model_name(id: &str) -> String {
    let big = |w: &str| { let mut c = w.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) };
    if let Some(rest) = id.strip_prefix("gpt-") { return format!("GPT {}", rest.split('-').map(big).collect::<Vec<_>>().join(" ")); }
    if let Some((family, rest)) = id.strip_prefix("claude-").and_then(|r| r.split_once('-')) { return format!("{} {}", big(family), rest.replace('-', ".")); }
    if let Some((name, size)) = id.split_once(':') { return format!("{name} · {size}"); }
    big(id)
}

#[test]
fn models_are_named_as_on_the_mac() {
    for (id, name) in [("gpt-6-luna", "GPT 6 Luna"), ("gpt-6.1-terra", "GPT 6.1 Terra"), ("claude-haiku-5-5", "Haiku 5.5"), ("sonnet", "Sonnet"), ("qwen3:8b", "qwen3 · 8b")] { assert_eq!(model_name(id), name); }
}

impl Bar {
    pub(super) fn preview_look(&self) { self.cursor.say(&self.look.event(true).to_string()); }

    pub(super) fn waiting(&mut self, ui: &mut egui::Ui) {
        let (ctx, now) = (ui.ctx().clone(), chrono::Local::now());
        let mut cancel_id = None;
        for t in &self.waiting_tasks {
            ui.push_id(t.id, |ui| if controls::line(ui, &drawable(&ctx, &t.text), &t.label(now).to_string(), |ui| ui.button("Cancel").clicked()) { cancel_id = Some(t.id); });
        }
        if let Some(id) = cancel_id {
            let _ = crate::agent::later::Later::load().cancel(id);
            self.refresh_waiting();
        }
    }

    pub(super) fn shortcut_choice(&mut self, ui: &mut egui::Ui) {
        super::window::part(ui, "Shortcut", |ui| {
            let (previous, all) = (self.shortcut, SHORTCUTS.map(|k| (k, k.to_owned())));
            if controls::line(ui, "Open Openfall with", "", |ui| controls::picker(ui, &mut self.shortcut, &all)) {
                self.save_failed = save_shortcut(self.shortcut).is_err();
                if self.save_failed {
                    self.shortcut = previous;
                } else {
                    self.conflict_shown = false;
                    self.bind_typing();
                    self.summon.set(self.shortcut);
                    #[cfg(target_os = "linux")]
                    if self.shortcut == "Off" { crate::platform::gnome::forget_key(); }
                }
            }
            if self.save_failed { controls::trouble(ui, "Could not save the shortcut."); }
            else if self.summon.busy() || !["Global shortcut", "Registering"].iter().any(|w| self.summon.status.starts_with(w)) { controls::trouble(ui, &self.summon.status); }
            if controls::switch(ui, &mut self.resident, "Always ready", "The shortcut works after quitting and after the start of the computer").changed() {
                let saved = preference("shortcut-after-quit", self.resident).is_ok()
                    && crate::ui::shortcut::set_autostart(self.resident).is_ok();
                if !saved {
                    self.resident = !self.resident;
                    let _ = preference("shortcut-after-quit", self.resident);
                    self.result = "Could not change that setting.".into();
                }
            }
        });
    }

    pub(super) fn typing_choice(&mut self, ui: &mut egui::Ui) {
        super::window::part(ui, "Type by voice", |ui| {
            // Some Wayland desktops tell nobody how long a key is held.
            let holds = !self.dictate || self.shortcut != "Ctrl-Alt-Space" && self.typing_key.status.starts_with("Global shortcut active");
            let how = if holds { "Hold Ctrl + Alt + Space in any app and speak" } else { "Say “type what I say”, then speak" };
            if controls::switch(ui, &mut self.dictate, "Type by voice", how).changed() {
                if preference("dictation-off",!self.dictate).is_err() { self.dictate = !self.dictate; }
                if !self.dictate && self.dictation.is_some() { self.stop_listening(); }
                self.bind_typing();
            }
            if controls::switch(ui, &mut self.tidy, "Tidy up long dictation", "Over 40 words, the chosen model adds the punctuation").changed()
                && preference("tidy-dictation",self.tidy).is_err() {
                self.tidy = !self.tidy;
            }
        });
    }

    pub(super) fn agent_choice(&mut self, ui: &mut egui::Ui) {
        let Some(agents) = self.agents.as_array() else { return };
        let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
        let all: Vec<(String, String)> = agents.iter().filter(|a| a["available"] == true || a["id"] == self.provider.as_str()).map(|a| (text(&a["id"]), text(&a["name"]))).collect();
        let of = |id: &str| agents.iter().find(|a| a["id"] == id);
        let about = of(&self.provider).map(|a| text(&a["hint"])).unwrap_or_default();
        let mut provider = self.provider.clone();
        if controls::line(ui, "Agent", &about, |ui| controls::picker(ui, &mut provider, &all)) {
            self.model = if provider == "ollama" { of(&provider).map(|a| text(&a["models"][0])).unwrap_or_default() } else { String::new() };
            self.provider = provider;
        }
        let Some(entry) = of(&self.provider) else { return };
        let mut models: Vec<(String, String)> = entry["models"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(|m| (m.to_owned(), model_name(m))).collect();
        if models.is_empty() { return; }
        if self.provider != "ollama" { models.insert(0, (String::new(), entry["usual"].as_str().map_or("Default".into(), |m| format!("Default ({})", model_name(m))))); }
        controls::line(ui, "Model", "", |ui| controls::picker(ui, &mut self.model, &models));
    }

    /// Standing wishes, and what is remembered.
    pub(super) fn instructions(&mut self, ui: &mut egui::Ui) {
        use crate::agent::instructions::{self, MAX_CHARS};
        super::window::part(ui, "My instructions", |ui| {
            let edit = egui::TextEdit::multiline(&mut self.instructions_draft).frame(false).margin(egui::Margin::symmetric(0, 4)).font(letters::regular(13.)).desired_width(f32::INFINITY).desired_rows(5);
            if controls::block(ui, |ui| ui.add(edit)).changed() && self.instructions_draft.chars().count() > MAX_CHARS { self.instructions_draft = self.instructions_draft.chars().take(MAX_CHARS).collect(); }
            let count = self.instructions_draft.chars().count();
            let about = if count + 100 > MAX_CHARS { format!("{count} of {MAX_CHARS} characters") } else { "Sent with every task, such as “answer in Hindi”".into() };
            let new = self.instructions_draft.trim() != self.instructions_saved.trim();
            if controls::line(ui, &about, "", |ui| ui.add_enabled(new, egui::Button::new("Save")).clicked()) {
                match instructions::save(&self.instructions_draft) {
                    Ok(saved) => { self.instructions_saved.clone_from(&saved); self.instructions_draft = saved; }
                    Err(_) => self.result = "Could not save instructions.".into(),
                }
            }
        });
    }
    pub(super) fn remembered(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        super::window::part(ui, "What it remembers", |ui| {
            if self.memory_facts.is_empty() && self.memory_phrases.is_empty() { controls::block(ui, |ui| controls::told(ui, "Nothing yet. Say “remember that I am vegetarian”.")); }
            let (mut fact, mut phrase) = (None, None);
            for f in &self.memory_facts { if controls::line(ui, &drawable(&ctx, f), "", |ui| ui.button("Forget").clicked()) { fact = Some(f.clone()); } }
            for p in &self.memory_phrases { if controls::line(ui, &drawable(&ctx, p), "Voice shortcut", |ui| ui.button("Forget").clicked()) { phrase = Some(p.clone()); } }
            if fact.is_some() || phrase.is_some() {
                let mut m = crate::agent::memory::Memory::load();
                if let Some(f) = fact { m.forget_fact(&f); }
                if let Some(p) = phrase { m.forget_shortcut(&p); }
                self.read_memory();
            }
            if !self.forgets { self.forgets = controls::line(ui, "Everything, with the log", "", |ui| ui.button("Forget…").clicked()); return; }
            controls::block(ui, |ui| {
                ui.label(egui::RichText::new("Forget everything?").font(letters::bold(13.)));
                ui.label("What Openfall remembers and the log of your last tasks are deleted. Your instructions and app notes stay.");
                ui.horizontal(|ui| {
                    if ui.button("Forget everything").clicked() {
                        self.forgets = false;
                        crate::agent::memory::Memory::load().clear();
                        crate::agent::diary::clear();
                        self.read_memory();
                    }
                    if ui.button("Keep").clicked() { self.forgets = false; }
                });
            });
        });
    }
    pub(super) fn read_memory(&mut self) {
        let m = crate::agent::memory::Memory::load();
        (self.memory_facts, self.memory_phrases) = (m.all_facts(), m.shortcuts().iter().map(|s| s.phrase.clone()).collect());
    }

    pub(super) fn look_setting(&mut self, ui: &mut egui::Ui) {
        use crate::ui::look::{Color, CursorSpeed, WordSize};
        super::window::part(ui, "Cursor and drawings", |ui| {
            let before = self.look;
            let colours = Color::ALL.map(|c| (c, c.label(), if c == Color::Usual { [64, 140, 255] } else { c.rgb() }));
            controls::line(ui, "Colour", "", |ui| controls::colours(ui, &mut self.look.color, &colours));
            controls::line(ui, "Words on screen", "", |ui| controls::segments(ui, &mut self.look.size, &WordSize::ALL.map(|s| (s, s.label()))));
            controls::line(ui, "Cursor speed", "", |ui| controls::segments(ui, &mut self.look.speed, &CursorSpeed::ALL.map(|s| (s, s.label()))));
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
        #[cfg(feature = "mic")]
        super::window::part(ui, "", |ui| {
            let ready = self.procs.is_empty() && self.live.is_none() && self.dictation.is_none() && !self.enrolling();
            if ui.add_enabled_ui(ready, |ui| controls::switch(ui, &mut self.keep_listening, "Keep listening", "Talk on after a request. Say “stop listening” to end. Speech becomes text on this computer.")).inner.changed() {
                if preference("keep-listening-off", !self.keep_listening).is_err() { self.keep_listening = !self.keep_listening; }
                else if !self.keep_listening { self.stop_listening(); self.result = "Voice fills the field. Press Return to send.".into(); }
            }
            let key = if self.shortcut == "Off" { "the shortcut".into() } else { self.shortcut.replace('-', " + ") };
            if controls::switch(ui, &mut self.shortcut_mic, "Shortcut opens the microphone", &format!("Speak right after you press {key}")).changed()
                && preference("shortcut-mic-off", !self.shortcut_mic).is_err() { self.shortcut_mic = !self.shortcut_mic; }
            self.only_my_voice(ui);
        });
    }
    #[cfg(feature = "mic")]
    fn only_my_voice(&mut self, ui: &mut egui::Ui) {
        let free = self.procs.is_empty() && self.live.is_none();
        let about = match (&self.voice_enrollment, self.voice_print.is_some()) {
            (Some(samples), _) => format!("Say short sentence {} of 3.", samples.len() + 1),
            (None, true) if crate::providers::models::is_live(&self.provider) => format!("On. {}", crate::voice::print::UNAVAILABLE),
            (None, true) => "On. Other voices are ignored.".into(),
            (None, false) => "Off. Your voice print would stay on this computer.".into(),
        };
        let word = if self.voice_enrollment.is_some() { "Cancel" } else if self.voice_print.is_some() { "Remove" } else { "Set up…" };
        if !controls::line(ui, "Only my voice", &about, |ui| ui.add_enabled(word != "Set up…" || free, egui::Button::new(word)).clicked()) { return; }
        if self.voice_enrollment.is_some() {
            self.stop_listening();
            if matches!(self.prompt, Some(reply::Prompt::Speech)) { self.prompt = None; }
            self.result.clear();
        } else if self.voice_print.is_some() {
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
        } else {
            self.stop_listening();
            if crate::voice::whisper::model_status() == crate::voice::whisper::ModelStatus::Ready {
                self.voice_enrollment = Some(Vec::new());
                self.start_listening(ui.ctx());
                if self.is_listening() { self.result.clear(); }
                else { self.voice_enrollment = None; }
            } else {
                self.result = "Only my voice needs on-device speech. Set up local speech first.".into();
            }
        }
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
                if !card.state.over() { let pass = vctx.cumulative_pass_nr(); let first = vctx.data_mut(|d| *d.get_temp_mut_or_insert_with(egui::Id::new(("card came", &card.id)), || pass)); if pass < first + 6 { on_top(vctx, 0.); } }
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
