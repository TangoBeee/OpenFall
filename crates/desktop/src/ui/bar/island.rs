//! The island of Windows and Linux, like the one of the Mac in every size, light and movement: small and black at the
//! top middle of the screen, with the bird at its left end and one round button at its right. It opens to a line or to
//! the field, and what it has to say stands in black bubbles. Only drawing: what a press does is decided in `view`.
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use super::letters::{bold, medium};
use super::place;
use egui::{pos2, vec2, Color32, Id, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

pub(crate) const HIGH: f32 = 36.;
/// As wide as the open island and every menu under it.
pub(crate) const WIDE: f32 = 380.;
/// It never gets wider than this.
pub(crate) const MOST: f32 = 440.;
pub(crate) const IVORY: Color32 = Color32::from_rgb(255, 253, 242);
pub(crate) const NIGHT: Color32 = Color32::from_rgb(12, 12, 11);
pub(crate) const LEAF: Color32 = Color32::from_rgb(143, 224, 158);
pub(crate) const AMBER: Color32 = Color32::from_rgb(255, 181, 61);
pub(crate) const EMBER: Color32 = Color32::from_rgb(255, 110, 92);
const WING: Color32 = Color32::from_rgb(185, 183, 174);
const COAL: Color32 = Color32::from_gray(43);
/// From one width to the next, in seconds; and when it has just come.
const MOVES: f64 = 0.2;
const COMES: f64 = 0.28;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Form { Small, Line, Open }
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Mood { Rests, Works, Waits }
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Knob { Mic, Hears(f32), Stop, Send }

pub(crate) struct Shown<'a> {
    pub form: Form,
    pub line: &'a str,
    pub jobs: &'a [(String, Color32)],
    pub hint: &'a str,
    pub mood: Mood,
    pub auto: bool,
    pub knob: Knob,
    pub ticked: bool,
    pub watching: bool,
    pub tag: Option<(&'a str, Color32)>,
    /// So many seconds of the screen are recorded.
    pub recording: Option<u64>,
    /// Who wants fewer movements gets none.
    pub still: bool,
    /// The keyboard goes into the field.
    pub focus: bool,
}
#[derive(Default)]
pub(crate) struct Pressed { pub mark: bool, pub middle: bool, pub menu: bool, pub knob: bool, pub close: bool, pub record: bool, pub sent: bool, pub changed: bool }

/// What it is in the middle of. All times are those of egui.
#[derive(Default)]
pub(crate) struct Island {
    pub(super) waiting: bool,
    from: f32, to: f32, since: f64, asked: f64, lasts: f64, born: Option<f64>,
    line: String, before: String, line_at: f64, form_at: f64, form: Option<Form>,
    flash: Option<(Color32, f64)>, ticked: bool, ticked_at: f64, works: bool, works_at: f64,
    knob: Option<u8>, knob_at: f64, bars: [f32; 4], heard: [f32; 4], heard_at: f64, near: bool, near_at: f64, near_from: f32,
    mouse: (Option<Pos2>, f64),
}

/// While a question is open: with a microphone it is said, in a call only together with its name, and else it is typed.
pub(crate) fn how_to_answer(hears: bool, call: bool) -> &'static str {
    if !hears { "Type yes or no…" } else if call { "Say “Openfall, yes” or “no”" } else { "Yes or no?" }
}
pub(crate) fn faint(color: Color32, part: f32) -> Color32 { color.gamma_multiply(part.clamp(0., 1.)) }
pub(crate) fn ease(t: f64) -> f32 { 1. - (1. - t.clamp(0., 1.) as f32).powi(3) }
/// The one movement of the island and its bubbles: how much of the way is left. It never goes past its end.
pub(crate) fn left(seconds: f64, time: f64) -> f32 {
    let t = 8. / time * seconds.max(0.);
    if seconds >= time { 0. } else { ((1. + t) * (-t).exp()) as f32 }
}

/// Black, round, with a light line around it: on a dark window only that line shows where it is.
pub(crate) fn frame() -> egui::Frame {
    egui::Frame::new().fill(NIGHT).corner_radius(18).stroke(Stroke::new(1.5, faint(IVORY, 0.9))).inner_margin(egui::Margin::symmetric(16, 13))
}
/// How far one that is seen for the first time has come, from 0 to 1.
fn comes(ui: &Ui, id: Id) -> f32 {
    let (now, pass) = (ui.input(|i| i.time), ui.ctx().cumulative_pass_nr());
    let since = ui.data_mut(|d| {
        let (since, last) = d.get_temp::<(f64, u64)>(id).filter(|(_, last)| last + 2 >= pass).unwrap_or((now, pass));
        d.insert_temp(id, (since, pass.max(last)));
        since
    });
    if place::still() || now - since >= 0.18 { return 1. }
    ui.ctx().request_repaint();
    ease((now - since) / 0.18)
}
/// A bubble under the island, in the middle. It comes out of the island.
#[track_caller]
pub(crate) fn bubble<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let part = comes(ui, Id::new(std::panic::Location::caller()));
    let all = ui.available_rect_before_wrap();
    let wide = WIDE.min(all.width());
    let place = Rect::from_min_size(pos2(all.center().x - wide / 2., all.top() - 6. * (1. - part)), vec2(wide, all.height()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(egui::Layout::top_down(egui::Align::LEFT)));
    child.multiply_opacity(part);
    let got = frame().show(&mut child, |ui| { ui.set_width(ui.available_width()); add(ui) });
    // Reserve the final height from the first frame. Only the paint rises.
    ui.advance_cursor_after_rect(Rect::from_min_size(pos2(place.left(), all.top()), child.min_size()));
    got
}
/// So wide that no last line has only one word in it: words of at most `most`, and no wider than their lines need.
pub(crate) fn fitted(ctx: &egui::Context, text: &str, font: egui::FontId, color: Color32, most: f32, space: f32) -> std::sync::Arc<egui::Galley> {
    let set = |wide: f32| {
        let mut job = egui::text::LayoutJob::simple(text.to_owned(), font.clone(), color, wide);
        for s in &mut job.sections { s.format.line_height = Some(font.size * 1.21 + space); }
        ctx.fonts(|f| f.layout_job(job))
    };
    let full = set(most);
    let (mut narrow, mut wide) = (80f32.min(full.size().x), full.size().x);
    while wide - narrow > 4. {
        let half = ((narrow + wide) / 2.).round();
        if set(half).size().y > full.size().y + 0.5 { narrow = half } else { wide = half }
    }
    set(wide.ceil() + 1.)
}
/// A word from the bar itself, right under the island: small, and only as wide as it is long.
pub(crate) fn note(ui: &mut Ui, text: &str) -> Response {
    let part = comes(ui, Id::new("island note"));
    let words = fitted(ui.ctx(), text, medium(13.), IVORY, 300., 2.);
    let size = words.size() + vec2(26., 16.);
    // With room for its shadow, which is softer and smaller than that of a reply.
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y + 16.), Sense::hover());
    let body = Rect::from_center_size(pos2(row.center().x, row.top() + size.y / 2. - 5. * (1. - part)), size);
    let mut p = ui.painter().clone();
    p.multiply_opacity(part);
    p.add(egui::Shadow { offset: [0, 4], blur: 13, spread: 0, color: Color32::from_black_alpha(84) }.as_shape(body, 14.));
    p.rect(body, 14., NIGHT, Stroke::new(1., faint(IVORY, 0.6)), StrokeKind::Inside);
    p.galley(body.min + vec2(13., 8.), words, IVORY);
    ui.interact(body, ui.next_auto_id(), Sense::click())
}

fn field(ui: &mut Ui, place: Rect, s: &Shown, draft: &mut String, opacity: f32, got: &mut Pressed) {
    let field = ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
        ui.set_clip_rect(place.expand2(vec2(1., 4.)));
        ui.set_opacity(opacity);
        ui.add_sized(place.size(), egui::TextEdit::singleline(draft).id(Id::new("island field")).frame(false).margin(vec2(2., 0.))
            .vertical_align(egui::Align::Center).font(medium(14.)).text_color(IVORY)
            .hint_text(egui::RichText::new(s.hint).font(medium(14.)).color(faint(IVORY, 0.5))))
    }).inner;
    if s.focus { field.request_focus(); }
    got.changed = field.changed();
    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        if draft.trim().is_empty() { field.request_focus(); } else { got.sent = true; }
    }
}

impl Island {
    /// In steps, so that a number that changes does not make it tremble.
    pub(crate) fn width(form: Form, words: f32, extra: f32) -> f32 {
        match form { Form::Small => 80. + extra, Form::Line => (((words + 82.) / 4.).ceil() * 4.).clamp(150., MOST) + extra, Form::Open => WIDE + extra }.min(MOST)
    }
    /// The room the window needs for it: also for the wider one of the two while it moves.
    pub(crate) fn room(&self, now: f64) -> f32 { if self.waiting { WIDE } else if self.moves(now) { self.from.max(self.to) } else { self.to } }
    fn moves(&self, now: f64) -> bool { now - self.since < self.lasts }
    pub(super) fn now(&self, now: f64) -> f32 { self.to + (self.from - self.to) * left(now - self.since, self.lasts) }
    pub(crate) fn flash(&mut self, color: Color32, now: f64) { self.flash = Some((color, now)); }

    fn hover(&self, now: f64) -> f32 {
        let t = ((now - self.near_at) / 0.12).clamp(0., 1.) as f32;
        self.near_from + (if self.near { 1. } else { 0. } - self.near_from) * t
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, s: &Shown, draft: &mut String) -> Pressed {
        let mut got = Pressed::default();
        let now = ui.input(|i| i.time);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
        // A person who starts typing before the bird lands still has the field.
        if self.waiting {
            if s.form == Form::Open { field(ui, area, s, draft, 0., &mut got); }
            return got;
        }
        let font = medium(13.);
        let words = if s.form == Form::Line { ui.fonts(|f| f.layout_no_wrap(s.line.to_owned(), font.clone(), IVORY).size().x) } else { 0. };
        let tag = s.tag.map(|(t, c)| ui.fonts(|f| f.layout_no_wrap(t.to_owned(), bold(10.), c)));
        let gap = tag.as_ref().map_or(0., |t| t.size().x.ceil() + 6.);
        let right = if s.recording.is_some() { 55. } else { 0. };
        let mut wide = Self::width(s.form, words, right + if s.form == Form::Open { 0. } else { gap });
        // Under the pointer it only gets wider: the stop button must not run away from a click.
        let current = if self.to == 0. { wide } else { self.now(now) };
        let near = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| Rect::from_center_size(area.center(), vec2(current, HIGH)).contains(p));
        // A desktop with Wayland may keep it to itself that the mouse has left. One that lies still is taken for gone.
        let mouse = ui.input(|i| i.pointer.hover_pos());
        if mouse != self.mouse.0 { self.mouse = (mouse, now); }
        let still = now - self.mouse.1;
        let near = near && (!cfg!(target_os = "linux") || still < 2.);
        if near && cfg!(target_os = "linux") { ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(2.05 - still)); }
        if near && s.form != Form::Open && self.form != Some(Form::Open) { wide = wide.max(self.to); }
        // It comes round the bird and opens to both sides.
        let born = *self.born.get_or_insert(now);
        if self.to == 0. { (self.from, self.to, self.since, self.lasts) = (if s.still { wide } else { HIGH }, wide, now, COMES); }
        if (wide - self.to).abs() > 0.5 { (self.from, self.to, self.since, self.lasts) = (if s.still { wide } else { self.now(now) }, wide, now, MOVES); self.asked = now; }
        // The window gets its room a moment later. It waits for that, or its first steps would not be seen.
        let waits = area.width() + 0.5 < self.from.max(self.to) && now - self.asked < 0.15;
        if waits { self.since = now; }
        if self.form != Some(s.form) {
            if self.form.is_some() { self.form_at = now; }
            self.form = Some(s.form);
            (self.line, self.before) = (s.line.to_owned(), String::new());
        }
        if waits { self.form_at = now; }
        if self.line != s.line { (self.before, self.line, self.line_at) = (std::mem::take(&mut self.line), s.line.to_owned(), now); }
        if s.ticked != self.ticked { self.ticked_at = now; if s.ticked { self.flash(LEAF, now); } }
        let works = s.mood == Mood::Works;
        if works != self.works {
            self.works_at = now;
            if works && self.flash.is_none_or(|(c, at)| c != EMBER || now - at >= 0.8) { self.flash(if s.auto { AMBER } else { IVORY }, now); }
        }
        if near != self.near { self.near_from = self.hover(now); (self.near, self.near_at) = (near, now); }
        (self.ticked, self.works) = (s.ticked, works);

        let whole_alpha = if s.still { 1. } else { ((now - born) / 0.1).clamp(0., 1.) as f32 };
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(whole_alpha);
        // What stands in it comes a little later than the black it stands on.
        let mut inside = painter.clone();
        if !s.still { inside.multiply_opacity(((now - born - 0.08) / 0.14).clamp(0., 1.) as f32); }

        let body = Rect::from_center_size(area.center(), vec2(self.now(now), HIGH));
        let light = if s.auto { AMBER } else { IVORY };
        painter.rect(body, HIGH / 2., NIGHT, Stroke::new(1., faint(light, if s.auto { 0.9 } else { 0.45 })), StrokeKind::Inside);
        let lit = { let t = ((now - self.works_at) / 0.25).clamp(0., 1.) as f32; if works { t } else { 1. - t } };
        if works && s.still { painter.rect_stroke(body, HIGH / 2., Stroke::new(1.75, light), StrokeKind::Inside); }
        else if !s.still && lit > 0. && self.works_at > 0. { run_round(&painter, body, faint(light, lit), now - self.works_at); }
        if s.mood == Mood::Waits {
            // Softly up and down: it is the person's turn.
            let glow = if s.still { 1. } else { 0.575 + 0.425 * (now * std::f64::consts::PI / 0.8).cos() as f32 };
            painter.rect_stroke(body, HIGH / 2., Stroke::new(1.75, faint(light, glow)), StrokeKind::Inside);
        }
        if let Some((color, at)) = self.flash {
            let gone = ((now - at) / 0.8) as f32;
            if gone >= 1. { self.flash = None; } else { painter.rect_stroke(body, HIGH / 2., Stroke::new(1.75, faint(color, 1. - gone * gone)), StrokeKind::Inside); }
        }

        // The whole island is one place to press; the ends lie on top of it.
        let whole = ui.interact(body, Id::new("island"), Sense::click());
        whole.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Ask Openfall"));
        let mark = Rect::from_center_size(pos2(body.left() + 18., body.center().y), Vec2::splat(28.));
        let on_mark = press(ui, mark, "island mark", "Openfall menu");
        // The bird flies up out of the way, the tick is drawn; then it comes down again.
        let (gone, up) = if s.still || self.ticked_at == 0. { (if s.ticked { 1. } else { 0. }, 0.) } else {
            let (t, rest) = (((now - self.ticked_at) / 0.15).clamp(0., 1.) as f32, left(now - self.ticked_at, MOVES));
            if s.ticked { (t, 9. * (1. - rest)) } else { (1. - t, 9. * rest) }
        };
        if gone < 1. {
            let (beat, bob) = if works && !s.still { beats(now - self.works_at) } else { (0., 0.) };
            let mut p = painter.clone();
            p.multiply_opacity(1. - gone);
            let shake = self.flash.filter(|(c, at)| *c == EMBER && !s.still && now - at < 0.5).map(|(_, at)| {
                let angles = [0., -0.3, 0.26, -0.2, 0.12, 0.];
                let t = (now - at) * 10.;
                let i = (t as usize).min(4);
                angles[i] + (angles[i + 1] - angles[i]) * ease(t - i as f64)
            });
            bird(&p, mark.center() - vec2(0., up + bob), 20., beat, shake);
        }
        if gone > 0. {
            let mut p = painter.clone();
            p.multiply_opacity(gone);
            tick(&p, mark.center(), if s.ticked && !s.still { ease((now - self.ticked_at - 0.06) / 0.26) } else { 1. });
        }
        if s.watching { painter.circle_filled(pos2(body.left() + 15., body.bottom() - 5.), 2., LEAF); }
        let mut from = body.left() + 36.;
        if let Some(tag) = tag { inside.galley(pos2(from - 2., body.center().y - tag.size().y / 2.), tag, IVORY); from += gap; }
        let knob = Rect::from_center_size(pos2(body.right() - 18., body.center().y), Vec2::splat(28.));
        if let Some(seconds) = s.recording {
            let place = Rect::from_min_size(pos2(body.right() - 86., body.top() + 4.), vec2(52., 28.));
            got.record = press(ui, place, "island record", "Stop screen recording").clicked();
            inside.text(place.center(), egui::Align2::CENTER_CENTER, format!("● {seconds}s"), bold(12.), EMBER);
        }
        if s.auto && s.form == Form::Small { zap(&inside, pos2(if gap > 0. { body.right() - 41. - right } else { body.center().x }, body.center().y)); }

        let middle = Rect::from_min_max(pos2(from, body.top()), pos2((body.right() - 36. - right).max(from), body.bottom()));
        // New in the middle: it comes softly.
        let soft = if s.still || self.form_at == 0. { 1. } else { ((now - self.form_at) / 0.12).clamp(0., 1.) as f32 };
        inside.multiply_opacity(soft);
        match s.form {
            Form::Open => {
                let place = Rect::from_min_size(pos2(middle.left(), middle.center().y - 12.), vec2((middle.width() - 4.).max(1.), 24.));
                field(ui, place, s, draft, soft, &mut got);
            }
            Form::Line => {
                // New words push the old ones up and out.
                let way = if s.still || self.line_at == 0. || self.before.is_empty() { 1. } else { ease((now - self.line_at) / 0.2) };
                let strip = Rect::from_min_max(pos2(middle.left(), middle.center().y - 9.), pos2(middle.right() - 4., middle.center().y + 9.));
                let clip = inside.with_clip_rect(strip);
                for (words, at) in [(&self.before, -18. * way), (&self.line, 18. * (1. - way))] {
                    if at.abs() > 17.9 { continue; }
                    let mut job = egui::text::LayoutJob::simple_singleline(words.clone(), font.clone(), IVORY);
                    if at >= 0. && !s.jobs.is_empty() {
                        job.sections.clear();
                        let mut start = 0;
                        for (label, color) in s.jobs {
                            let end = start + label.len();
                            if words.get(start..end) != Some(label.as_str()) { break; }
                            job.sections.push(egui::text::LayoutSection { leading_space: 0., byte_range: start..end, format: egui::TextFormat::simple(font.clone(), *color) });
                            start = end;
                        }
                        if start < words.len() {
                            job.sections.push(egui::text::LayoutSection { leading_space: 0., byte_range: start..words.len(), format: egui::TextFormat::simple(font.clone(), IVORY) });
                        }
                    }
                    (job.wrap.max_width, job.wrap.max_rows, job.wrap.break_anywhere) = ((self.to - 76. - gap - right).max(20.), 1, true);
                    let galley = ui.fonts(|f| f.layout_job(job));
                    clip.galley(pos2(strip.left(), strip.center().y - galley.size().y / 2. + at), galley, IVORY);
                }
            }
            Form::Small => {}
        }

        let kind = match s.knob { Knob::Mic => 0, Knob::Hears(_) => 1, Knob::Stop => 2, Knob::Send => 3 };
        if self.knob != Some(kind) { if self.knob.is_some() { self.knob_at = now; } self.knob = Some(kind); self.heard = [0.; 4]; }
        let on_knob = press(ui, knob, "island knob", match s.knob { Knob::Mic => "Talk to Openfall", Knob::Hears(_) => "Stop listening", Knob::Stop => "Stop", Knob::Send => "Send" });
        let voice = if let Knob::Hears(level) = s.knob { self.hear(level, now, s.still) } else { false };
        // It acts at the press, and gives way a little; another face comes from a little smaller.
        let size = if on_knob.is_pointer_button_down_on() { 0.92 } else if s.still || self.knob_at == 0. { 1. } else { 1. - 0.2 * left(now - self.knob_at, MOVES) };
        let mut p = painter.clone();
        if !s.still { p.multiply_opacity(((now - born - 0.08) / 0.14).clamp(0., 1.) as f32); }
        draw_knob(&p, knob.center(), s.knob, size, &self.bars);
        got.knob = on_knob.clicked();
        got.mark = on_mark.clicked();
        got.middle = whole.clicked() && !got.sent;
        got.menu = whole.secondary_clicked() || on_mark.secondary_clicked() || on_knob.secondary_clicked();
        ui.advance_cursor_after_rect(area);
        // The small way out is there while the pointer is over the island.
        let there = self.hover(now);
        if near || there > 0. {
            let shut = Rect::from_min_size(body.min, Vec2::splat(15.));
            let on = press(ui, shut, "island close", "Close Openfall");
            let mut p = painter.clone();
            p.multiply_opacity(there);
            let k = if near && !s.still { 1. - 0.6 * (1. - self.near_from) * left(now - self.near_at, MOVES) } else { 1. };
            let (fill, cross) = if on.hovered() { (IVORY, NIGHT) } else { (Color32::from_gray(92), IVORY) };
            p.circle(shut.center(), 7. * k, fill, Stroke::new(1., NIGHT));
            for (a, b) in [(-2.2, -2.2), (-2.2, 2.2)] { p.line_segment([shut.center() + vec2(a, b) * k, shut.center() - vec2(a, b) * k], Stroke::new(1.5, cross)); }
            got.close = near && on.clicked();
        }
        let busy = self.flash.is_some() || self.near_at > 0. && now - self.near_at < 0.12 || !s.still && (self.moves(now) || voice || now - born < 0.28
            || [self.line_at, self.form_at, self.ticked_at, self.works_at, self.knob_at, self.near_at].iter().any(|t| *t > 0. && now - t < 0.32));
        if busy { ui.ctx().request_repaint(); }
        else if s.mood != Mood::Rests && !s.still { ui.ctx().request_repaint_after(std::time::Duration::from_millis(16)); }
        got
    }

    /// The last moments of sound, newest first. Quiet, the bars are a small wave that stands still; the voice makes it
    /// grow and light up. Says whether they are on their way.
    fn hear(&mut self, level: f32, now: f64, still: bool) -> bool {
        if now - self.heard_at > 0.06 {
            let fresh = level.clamp(0., 1.).max(if self.heard[0] > 0.05 { self.heard[0] * 0.6 } else { 0. });
            self.heard = [fresh, self.heard[0], self.heard[1], self.heard[2]];
            self.heard_at = now;
        }
        let mut moves = false;
        for (bar, moment) in self.bars.iter_mut().zip([1, 0, 2, 3]) {
            let to = if still { 0. } else { self.heard[moment] };
            *bar += (to - *bar) * 0.35;
            if (to - *bar).abs() < 0.01 { *bar = to; } else { moves = true; }
        }
        moves || self.heard.iter().any(|h| *h > 0.01)
    }
}

fn press(ui: &Ui, place: Rect, id: &str, says: &str) -> Response {
    let r = ui.interact(place, Id::new(id), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, says));
    r
}

fn draw_knob(p: &egui::Painter, at: Pos2, knob: Knob, k: f32, bars: &[f32; 4]) {
    // Only the way to stop is bright: it is the one thing to find in a hurry.
    let (fill, ink) = if matches!(knob, Knob::Stop) { (IVORY, NIGHT) } else { (COAL, IVORY) };
    p.circle_filled(at, 14. * k, fill);
    let go = |x: f32, y: f32| at + vec2(x, y) * k;
    match knob {
        Knob::Stop => { p.rect_filled(Rect::from_center_size(at, Vec2::splat(10. * k)), 2., ink); }
        Knob::Send => {
            let line = Stroke::new(2. * k, ink);
            p.line_segment([go(0., 5.), go(0., -5.)], line);
            p.add(Shape::line(vec![go(-4.3, -0.8), go(0., -5.2), go(4.3, -0.8)], line));
        }
        Knob::Hears(_) => for (i, (rest, loud)) in [5., 9., 7., 4.].into_iter().zip(bars).enumerate() {
            let high = rest + (16. - rest) * loud;
            p.rect_filled(Rect::from_center_size(go((i as f32 - 1.5) * 4.5, 0.), vec2(2.5, high) * k), 1.25, faint(ink, 0.55 + 0.45 * (3. * loud).min(1.)));
        },
        Knob::Mic => mic(p, at, k, ink),
    }
}
pub(crate) fn mic(p: &egui::Painter, at: Pos2, k: f32, ink: Color32) {
    p.rect_filled(Rect::from_center_size(at - vec2(0., 2.2) * k, vec2(5.4, 9.6) * k), 2.7 * k, ink);
    let bow = (0..=14).map(|i| { let a = std::f32::consts::PI * i as f32 / 14.; at + vec2(4.9 * a.cos(), -0.6 + 4.9 * a.sin()) * k }).collect();
    p.add(Shape::line(bow, Stroke::new(1.5 * k, ink)));
    p.line_segment([at + vec2(0., 4.3) * k, at + vec2(0., 6.6) * k], Stroke::new(1.5 * k, ink));
    p.line_segment([at + vec2(-2.4, 6.8) * k, at + vec2(2.4, 6.8) * k], Stroke::new(1.5 * k, ink));
}
/// A line that is drawn from its first point on: so much of it is there.
pub(crate) fn drawn(points: &[Pos2], part: f32) -> Vec<Pos2> {
    let long: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    let (mut rest, mut out) = (long * part.clamp(0., 1.), vec![points[0]]);
    for w in points.windows(2) {
        let d = w[0].distance(w[1]);
        if rest <= 0. { break; }
        out.push(w[0].lerp(w[1], (rest / d).min(1.)));
        rest -= d;
    }
    out
}
fn tick(p: &egui::Painter, at: Pos2, part: f32) {
    let line = drawn(&[at + vec2(-6., 0.4), at + vec2(-1.8, 4.6), at + vec2(6., -4.8)], part);
    if line.len() > 1 { p.add(Shape::line(line, Stroke::new(2.6, LEAF))); }
}
fn zap(p: &egui::Painter, at: Pos2) {
    let points = [(1.5, -6.), (-3.8, 1.), (-0.4, 1.), (-1.5, 6.), (3.8, -1.), (0.4, -1.)];
    solid(p, points.iter().map(|(x, y)| at + vec2(*x, *y)).collect(), AMBER);
}
/// Two beats and a glide: how far the wing is down, and how high the bird is.
pub(crate) fn beats(now: f64) -> (f32, f32) {
    let t = (now.max(0.) % 1.6) / 1.6;
    let soft = |x: f64| (0.5 - 0.5 * (x.clamp(0., 1.) * std::f64::consts::PI).cos()) as f32;
    let beat = if t < 0.52 { let x = (t / 0.26).fract() * 2.; soft(if x < 1. { x } else { 2. - x }) } else { 0. };
    (beat, 1.4 * if t < 0.46 { soft(t / 0.46) } else { 1. - soft((t - 0.46) / 0.54) })
}
/// Along a curve of the third order, without its first point.
fn curve(out: &mut Vec<(f32, f32)>, a: (f32, f32), b: (f32, f32), end: (f32, f32)) {
    let from = *out.last().expect("a curve goes on from a point");
    for i in 1..=8 {
        let (t, u) = (i as f32 / 8., 1. - i as f32 / 8.);
        let mix = |p: [f32; 4]| u * u * u * p[0] + 3. * u * u * t * p[1] + 3. * u * t * t * p[2] + t * t * t * p[3];
        out.push((mix([from.0, a.0, b.0, end.0]), mix([from.1, a.1, b.1, end.1])));
    }
}
/// Drawn like site/brand/openfall.svg. The wing turns about the line where it joins the body.
pub(crate) fn bird(p: &egui::Painter, at: Pos2, side: f32, beat: f32, tilt: Option<f32>) {
    let k = side / 64.;
    let mut sail = vec![(3., 4.)];
    curve(&mut sail, (21., 5.), (33., 11.), (40., 22.));
    sail.push((29., 32.));
    curve(&mut sail, (17., 28.), (9., 19.), (3., 4.));
    sail.pop();
    let mut body = vec![(62., 9.)];
    curve(&mut body, (58., 30.), (49., 41.), (32., 47.));
    body.extend([(13., 61.), (19., 42.), (10., 36.)]);
    curve(&mut body, (24., 38.), (34., 32.), (43., 23.));
    // Down until its tip shows under the body.
    let (joint, along, turn) = ((34.5, 27.), (0.74, -0.673), (beat * 2.75).cos());
    let turn_body = egui::emath::Rot2::from_angle(tilt.unwrap_or_default());
    let place = |(x, y): (f32, f32)| at + turn_body * vec2(x - 32., y - 32.) * k;
    let sail: Vec<Pos2> = sail.into_iter().map(|(x, y): (f32, f32)| {
        let (dx, dy) = (x - joint.0, y - joint.1);
        let (a, b) = (dx * along.0 + dy * along.1, (-dx * along.1 + dy * along.0) * turn);
        place((joint.0 + a * along.0 - b * along.1, joint.1 + a * along.1 + b * along.0))
    }).collect();
    let body: Vec<Pos2> = body.into_iter().map(place).collect();
    if tilt.is_some() {
        // In the sky the bird needs a little shade to show against white: itself, dark and faint, a little to each side.
        for i in 0..8 {
            let by = egui::emath::Rot2::from_angle(i as f32 * std::f32::consts::FRAC_PI_4) * vec2(1.1, 0.);
            for part in [&sail, &body] { solid(p, part.iter().map(|q| *q + by).collect(), Color32::from_black_alpha(34)); }
        }
    }
    solid(p, sail, WING);
    solid(p, body, IVORY);
}
/// Fills any simple shape: egui itself only fills those without a hollow side.
fn solid(p: &egui::Painter, points: Vec<Pos2>, color: Color32) {
    let mut mesh = Mesh::default();
    for q in &points { mesh.colored_vertex(*q, color); }
    for [a, b, c] in ears(&points) { mesh.add_triangle(a, b, c); }
    p.add(Shape::mesh(mesh));
    // The line makes its edge soft.
    p.add(Shape::closed_line(points, Stroke::new(0.7, color)));
}
fn ears(points: &[Pos2]) -> Vec<[u32; 3]> {
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let area: f32 = (0..points.len()).map(|i| { let (a, b) = (points[i], points[(i + 1) % points.len()]); a.x * b.y - b.x * a.y }).sum();
    let way = if area < 0. { -1. } else { 1. };
    let (mut left, mut out): (Vec<usize>, _) = ((0..points.len()).collect(), vec![]);
    while left.len() > 2 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let [a, b, c] = [left[(i + n - 1) % n], left[i], left[(i + 1) % n]];
            let [pa, pb, pc] = [points[a], points[b], points[c]];
            cross(pa, pb, pc) * way > 0. && !left.iter().any(|&j| ![a, b, c].contains(&j) && {
                let q = points[j];
                [cross(pa, pb, q), cross(pb, pc, q), cross(pc, pa, q)].iter().all(|v| v * way >= 0.)
            })
        });
        let Some(i) = ear else { break };
        out.push([left[(i + n - 1) % n] as u32, left[i] as u32, left[(i + 1) % n] as u32]);
        left.remove(i);
    }
    out
}
/// Somewhere on the edge of the island, counted along it from the left end of its upper line.
fn on_edge(body: Rect, s: f32) -> Pos2 {
    let r = body.height() / 2.;
    let (flat, bow) = (body.width() - 2. * r, std::f32::consts::PI * r);
    let s = s.rem_euclid(2. * (flat + bow));
    let (l, mid) = (body.left() + r, body.center().y);
    if s < flat { pos2(l + s, body.top()) }
    else if s < flat + bow { let a = (s - flat) / r; pos2(l + flat + r * a.sin(), mid - r * a.cos()) }
    else if s < 2. * flat + bow { pos2(l + flat - (s - flat - bow), body.bottom()) }
    else { let a = (s - 2. * flat - bow) / r; pos2(l - r * a.sin(), mid + r * a.cos()) }
}
/// A soft light goes round its edge, at about the same speed whatever its width, and a little of it falls on the inside.
pub(crate) fn run_round(p: &egui::Painter, body: Rect, color: Color32, since: f64) {
    let long = 2. * (body.width() - body.height()) + std::f32::consts::PI * body.height();
    let lap = 1.1 + long as f64 / 420.;
    spot(p, body, color, on_edge(body.shrink(0.5), (since.max(0.) / lap).fract() as f32 * long));
}
/// The light at this place: strong in its middle, and gone at its rim.
pub(crate) fn spot(p: &egui::Painter, body: Rect, color: Color32, at: Pos2) {
    let glow = |d: f32| if d < 0.35 { 1. - 0.45 * d / 0.35 } else { 0.55 * (1. - (d - 0.35) / 0.65).max(0.) };
    let r = body.height() / 2.;
    // On the inside: a fan that ends where the island ends.
    let within = |q: Pos2| { let x = q.x.clamp(body.left() + r, body.right() - r); vec2(q.x - x, q.y - body.center().y).length() <= r - 0.4 };
    let from = body.shrink(1.).clamp(at);
    let mut fan = Mesh::default();
    fan.colored_vertex(from, faint(color, 0.22));
    const RAYS: u32 = 48;
    for i in 0..RAYS {
        let a = std::f32::consts::TAU * i as f32 / RAYS as f32;
        let way = vec2(a.cos(), a.sin());
        let (mut near, mut far) = (0., 37.);
        if within(from + way * far) { near = far; } else { for _ in 0..8 { let half = (near + far) / 2.; if within(from + way * half) { near = half } else { far = half } } }
        for part in [0.35f32, 1.] { let d = (37. * part).min(near); fan.colored_vertex(from + way * d, faint(color, 0.22 * glow(d / 37.))); }
    }
    for i in 0..RAYS {
        let (a, b) = (1 + 2 * i, 1 + 2 * ((i + 1) % RAYS));
        for t in [[0, a, b], [a, a + 1, b + 1], [a, b + 1, b]] { fan.add_triangle(t[0], t[1], t[2]); }
    }
    p.add(Shape::mesh(fan));
    // On the edge itself, with soft sides.
    let long = 2. * (body.width() - body.height()) + std::f32::consts::PI * body.height();
    let count = (long / 3.).ceil() as u32;
    let mut ring = Mesh::default();
    for i in 0..count {
        let q = on_edge(body, long * i as f32 / count as f32);
        let x = q.x.clamp(body.left() + r, body.right() - r);
        let into = (pos2(x, body.center().y) - q).normalized();
        let strength = glow(q.distance(at) / 48.);
        for (deep, part) in [(-0.4, 0.), (0.3, 1.), (1.5, 1.), (2.2, 0.)] { ring.colored_vertex(q + into * deep, faint(color, strength * part)); }
    }
    for i in 0..count {
        let (a, b) = (4 * i, 4 * ((i + 1) % count));
        for k in 0..3 { ring.add_triangle(a + k, a + k + 1, b + k + 1); ring.add_triangle(a + k, b + k + 1, b + k); }
    }
    p.add(Shape::mesh(ring));
}

#[cfg(test)]
#[path = "island_look.rs"]
mod look;
