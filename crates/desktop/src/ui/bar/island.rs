//! The island of Windows and Linux: small and black at the top middle of the screen, with the bird at its left end
//! and one round button at its right. It opens to a line or to the field, and what it has to say stands in black
//! bubbles under it. Only drawing: what a press does is decided in `view`.
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{pos2, vec2, Color32, CornerRadius, FontId, Id, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

pub(crate) const HIGH: f32 = 36.;
/// As wide as the open island and every bubble.
pub(crate) const WIDE: f32 = 380.;
pub(crate) const IVORY: Color32 = Color32::from_rgb(255, 253, 242);
pub(crate) const NIGHT: Color32 = Color32::from_rgb(12, 12, 11);
pub(crate) const LEAF: Color32 = Color32::from_rgb(143, 224, 158);
pub(crate) const AMBER: Color32 = Color32::from_rgb(255, 181, 61);
pub(crate) const EMBER: Color32 = Color32::from_rgb(255, 110, 92);
const WING: Color32 = Color32::from_rgb(185, 183, 174);
/// From one width to the next, in seconds.
const MOVES: f64 = 0.22;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Form { Small, Line, Open }
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Mood { Rests, Works, Waits }
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Knob { Mic, Hears(f32), Stop, Send }

pub(crate) struct Shown<'a> {
    pub form: Form,
    pub line: &'a str,
    pub hint: &'a str,
    pub mood: Mood,
    pub auto: bool,
    pub knob: Knob,
    pub ticked: bool,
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

#[derive(Default)]
pub(crate) struct Island { from: f32, to: f32, since: f64, line: String, line_at: f64, flash: Option<(Color32, f64)>, ticked: bool, works: bool }

fn faint(color: Color32, part: f32) -> Color32 { color.gamma_multiply(part.clamp(0., 1.)) }
fn ease(t: f64) -> f32 { 1. - (1. - t.clamp(0., 1.) as f32).powi(3) }

/// The letters of the system, and egui's own for the signs it does not have.
pub(crate) fn dress(ctx: &egui::Context, font: Option<Vec<u8>>) {
    if let Some(bytes) = font {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("system".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "system".into());
        ctx.set_fonts(fonts);
    }
    // A computer in light mode would otherwise get dark words on the black island.
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|s| {
        for (kind, size) in [(egui::TextStyle::Body, 14.), (egui::TextStyle::Button, 13.5), (egui::TextStyle::Small, 12.), (egui::TextStyle::Heading, 18.)] {
            s.text_styles.insert(kind, FontId::proportional(size));
        }
        s.spacing.button_padding = vec2(12., 6.);
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.interact_size.y = 28.;
        s.interaction.selectable_labels = false;
        s.visuals = egui::Visuals::dark();
        let v = &mut s.visuals;
        v.panel_fill = Color32::from_rgb(20, 20, 19);
        v.window_fill = Color32::from_rgb(28, 28, 27);
        v.window_stroke = Stroke::new(1., faint(IVORY, 0.16));
        v.extreme_bg_color = Color32::from_rgb(34, 34, 32);
        v.selection.bg_fill = Color32::from_rgb(72, 98, 78);
        v.selection.stroke = Stroke::new(1., IVORY);
        v.menu_corner_radius = CornerRadius::same(12);
        v.window_corner_radius = CornerRadius::same(14);
        let w = &mut v.widgets;
        for (look, fill, words) in [(&mut w.noninteractive, 0., 0.86), (&mut w.inactive, 0.11, 0.94), (&mut w.hovered, 0.19, 1.), (&mut w.active, 0.27, 1.), (&mut w.open, 0.16, 1.)] {
            look.corner_radius = CornerRadius::same(9);
            look.fg_stroke = Stroke::new(1.2, faint(IVORY, words));
            if fill > 0. { (look.bg_fill, look.weak_bg_fill) = (faint(IVORY, fill), faint(IVORY, fill)); look.bg_stroke = Stroke::NONE; }
            look.expansion = 0.;
        }
        w.noninteractive.bg_stroke = Stroke::new(1., faint(IVORY, 0.12));
    });
}

/// Black, round, with a light line around it: on a dark window only that line shows where it is.
pub(crate) fn frame() -> egui::Frame {
    egui::Frame::new().fill(NIGHT).corner_radius(18).stroke(Stroke::new(1., faint(IVORY, 0.4))).inner_margin(egui::Margin::symmetric(16, 13))
}
/// A bubble under the island, in the middle.
pub(crate) fn bubble<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let all = ui.available_rect_before_wrap();
    let wide = WIDE.min(all.width());
    let place = Rect::from_min_size(pos2(all.center().x - wide / 2., all.top()), vec2(wide, all.height()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(place).layout(egui::Layout::top_down(egui::Align::LEFT)), |ui| {
        let got = frame().show(ui, |ui| { ui.set_width(ui.available_width()); add(ui) });
        covers(ui.ctx(), got.response.rect, 18.);
        got
    }).inner
}
/// What the window shows in this moment: these places with their round corners, and nothing else.
fn covers(ctx: &egui::Context, place: Rect, round: f32) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<(Rect, f32)>>(Id::new("covered")).push((place, round)));
}
/// All of it since the last time, with the menus and hints that lie on top.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn covered(ctx: &egui::Context) -> Vec<(Rect, f32)> {
    let mut all = ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Vec<(Rect, f32)>>(Id::new("covered"))));
    ctx.memory(|m| for layer in m.areas().visible_layer_ids() {
        if layer.order != egui::Order::Background { all.extend(m.area_rect(layer.id).map(|r| (r, 12.))); }
    });
    all
}
/// The one button of a bubble that goes on: light, where the others are dark.
pub(crate) fn main_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(egui::RichText::new(text).color(NIGHT)).fill(IVORY))
}

impl Island {
    pub(crate) fn width(form: Form, words: f32, extra: f32) -> f32 {
        match form { Form::Small => 80. + extra, Form::Line => (words + 84. + extra).clamp(150., 440.), Form::Open => WIDE }
    }
    /// The room the window needs for it: also for the wider one of the two while it moves.
    pub(crate) fn room(&self, now: f64) -> f32 { if self.moves(now) { self.from.max(self.to) } else { self.to } }
    fn moves(&self, now: f64) -> bool { now - self.since < MOVES }
    fn now(&self, now: f64) -> f32 { self.from + (self.to - self.from) * ease((now - self.since) / MOVES) }
    pub(crate) fn flash(&mut self, color: Color32, now: f64) { self.flash = Some((color, now)); }

    pub(crate) fn show(&mut self, ui: &mut Ui, s: &Shown, draft: &mut String) -> Pressed {
        let mut got = Pressed::default();
        let now = ui.input(|i| i.time);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
        let font = FontId::proportional(13.5);
        let words = if s.form == Form::Line { ui.fonts(|f| f.layout_no_wrap(s.line.to_owned(), font.clone(), IVORY).size().x) } else { 0. };
        let tag = s.tag.map(|(t, c)| ui.fonts(|f| f.layout_no_wrap(t.to_owned(), FontId::proportional(11.), c)));
        let left = tag.as_ref().map_or(0., |t| t.size().x + 6.);
        let right = if s.recording.is_some() { 52. } else { 0. };
        let bolt = if s.auto && s.form == Form::Small { 14. } else { 0. };
        let mut wide = Self::width(s.form, words, left + right + bolt);
        // Under the pointer a line only gets wider: the stop button must not run away from a click.
        let near = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| Rect::from_center_size(area.center(), vec2(self.to.max(1.), HIGH)).contains(p));
        if near && s.form == Form::Line && self.to <= 440. { wide = wide.max(self.to); }
        if self.to == 0. { (self.from, self.to, self.since) = (wide, wide, now - MOVES); }
        if (wide - self.to).abs() > 0.5 { (self.from, self.to, self.since) = (if s.still { wide } else { self.now(now) }, wide, now); }
        if self.line != s.line { (self.line, self.line_at) = (s.line.to_owned(), now); }
        if s.ticked && !self.ticked { self.flash(LEAF, now); }
        if s.mood == Mood::Works && !self.works { self.flash(if s.auto { AMBER } else { IVORY }, now); }
        (self.ticked, self.works) = (s.ticked, s.mood == Mood::Works);

        let body = Rect::from_center_size(area.center(), vec2(self.now(now), HIGH - 1.));
        covers(ui.ctx(), body, body.height() / 2.);
        let painter = ui.painter().clone();
        let edge = if s.auto { faint(AMBER, 0.9) } else { faint(IVORY, 0.45) };
        painter.rect(body, body.height() / 2., NIGHT, Stroke::new(1., edge), StrokeKind::Inside);
        let light = if s.auto { AMBER } else { IVORY };
        match s.mood {
            Mood::Works if !s.still => run_round(&painter, body, light, now),
            Mood::Works => { painter.rect_stroke(body, body.height() / 2., Stroke::new(1.5, light), StrokeKind::Inside); }
            Mood::Waits => {
                let glow = if s.still { 1. } else { 0.55 + 0.45 * (now * 3.6).cos() as f32 };
                painter.rect_stroke(body, body.height() / 2., Stroke::new(2., faint(AMBER, glow)), StrokeKind::Inside);
            }
            Mood::Rests => {}
        }
        if let Some((color, at)) = self.flash {
            let gone = ((now - at) / 0.8) as f32;
            if gone >= 1. { self.flash = None; } else { painter.rect_stroke(body, body.height() / 2., Stroke::new(2., faint(color, 1. - gone * gone)), StrokeKind::Inside); }
        }

        // The whole island is one place to press; the ends lie on top of it.
        let whole = ui.interact(body, Id::new("island"), Sense::click());
        whole.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Ask Openfall"));
        let mark = Rect::from_center_size(pos2(body.left() + 18., body.center().y), Vec2::splat(28.));
        let on_mark = press(ui, mark, "island mark", "Openfall menu");
        if on_mark.hovered() { painter.circle_filled(mark.center(), 14., faint(IVORY, 0.1)); }
        if s.ticked { tick(&painter, mark.center()); } else {
            let beat = if s.mood == Mood::Works && !s.still { beats(now) } else { 0. };
            bird(&painter, mark.center() + vec2(0., -beat * 0.4), 20., beat);
        }
        let mut from = mark.right() + 4.;
        if let Some(tag) = tag { painter.galley(pos2(from, body.center().y - tag.size().y / 2.), tag, IVORY); from += left; }
        let knob = Rect::from_center_size(pos2(body.right() - 18., body.center().y), Vec2::splat(28.));
        let mut to = knob.left() - 4.;
        if let Some(seconds) = s.recording {
            let place = Rect::from_min_max(pos2(to - 48., body.top() + 4.), pos2(to, body.bottom() - 4.));
            got.record = press(ui, place, "island record", "Stop screen recording").clicked();
            painter.text(place.center(), egui::Align2::CENTER_CENTER, format!("● {seconds}s"), FontId::proportional(12.), EMBER);
            to -= 52.;
        }
        if bolt > 0. { zap(&painter, pos2((from + to) / 2., body.center().y)); }

        let middle = Rect::from_min_max(pos2(from, body.top()), pos2(to.max(from), body.bottom()));
        match s.form {
            Form::Open => {
                let place = Rect::from_center_size(middle.center(), vec2(middle.width(), 24.));
                let field = ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
                    ui.set_clip_rect(place.expand2(vec2(1., 4.)));
                    ui.add_sized(place.size(), egui::TextEdit::singleline(draft).id(Id::new("island field")).frame(false).margin(vec2(2., 0.))
                        .vertical_align(egui::Align::Center).font(FontId::proportional(14.5)).text_color(IVORY)
                        .hint_text(egui::RichText::new(s.hint).color(faint(IVORY, 0.5))))
                }).inner;
                if s.focus { field.request_focus(); }
                got.changed = field.changed();
                got.sent = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            }
            Form::Line => {
                let mut job = egui::text::LayoutJob::simple_singleline(s.line.to_owned(), font, IVORY);
                (job.wrap.max_width, job.wrap.max_rows, job.wrap.break_anywhere) = (middle.width() + 1., 1, true);
                let galley = ui.fonts(|f| f.layout_job(job));
                // New words come up from below.
                let came = if s.still { 1. } else { ease((now - self.line_at) / 0.18) };
                let at = pos2(middle.left(), middle.center().y - galley.size().y / 2. + 7. * (1. - came));
                painter.with_clip_rect(middle).galley_with_override_text_color(at, galley, faint(IVORY, came));
            }
            Form::Small => {}
        }

        let on_knob = press(ui, knob, "island knob", match s.knob { Knob::Mic => "Talk to Openfall", Knob::Hears(_) => "Stop listening", Knob::Stop => "Stop", Knob::Send => "Send" });
        draw_knob(&painter, knob.center(), s.knob, on_knob.hovered(), on_knob.is_pointer_button_down_on(), now, s.still);
        got.knob = on_knob.clicked();
        got.mark = on_mark.clicked();
        got.middle = whole.clicked() && !got.sent;
        got.menu = whole.secondary_clicked() || on_mark.secondary_clicked();
        ui.advance_cursor_after_rect(area);
        // The small way out is there while the pointer is over the island.
        if near {
            let shut = Rect::from_min_size(body.min + vec2(-1., -0.5), Vec2::splat(15.));
            covers(ui.ctx(), shut, 7.5);
            let on = press(ui, shut, "island close", "Close Openfall");
            painter.circle(shut.center(), 7.5, if on.hovered() { EMBER } else { Color32::from_rgb(70, 70, 66) }, Stroke::new(1., NIGHT));
            for (a, b) in [(-2.4, -2.4), (-2.4, 2.4)] { painter.line_segment([shut.center() + vec2(a, b), shut.center() - vec2(a, b)], Stroke::new(1.4, IVORY)); }
            got.close = on.clicked();
        }
        let busy = self.moves(now) || self.flash.is_some() || now - self.line_at < 0.2;
        if busy { ui.ctx().request_repaint(); }
        else if s.mood != Mood::Rests && !s.still || matches!(s.knob, Knob::Hears(_)) { ui.ctx().request_repaint_after(std::time::Duration::from_millis(33)); }
        got
    }
}

fn press(ui: &Ui, place: Rect, id: &str, says: &str) -> Response {
    let r = ui.interact(place, Id::new(id), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, says));
    r
}

fn draw_knob(p: &egui::Painter, at: Pos2, knob: Knob, near: bool, down: bool, now: f64, still: bool) {
    let r = if down { 13. } else { 14. };
    let (fill, ink) = match knob {
        Knob::Send => (IVORY, NIGHT),
        Knob::Stop => (faint(IVORY, if near { 0.3 } else { 0.18 }), IVORY),
        Knob::Hears(_) => (LEAF, NIGHT),
        Knob::Mic => (faint(IVORY, if near { 0.24 } else { 0.13 }), IVORY),
    };
    p.circle_filled(at, r, fill);
    match knob {
        Knob::Stop => { p.rect_filled(Rect::from_center_size(at, Vec2::splat(9.)), 2.5, ink); }
        Knob::Send => {
            let line = Stroke::new(2., ink);
            p.line_segment([at + vec2(0., 5.), at - vec2(0., 5.)], line);
            p.add(Shape::line(vec![at + vec2(-4.3, -0.8), at - vec2(0., 5.2), at + vec2(4.3, -0.8)], line));
        }
        Knob::Hears(level) => for (i, part) in [0.55, 1., 0.7].into_iter().enumerate() {
            let sway = if still { 1. } else { 0.75 + 0.25 * (now * 9. + i as f64 * 1.9).sin() as f32 };
            let high = 4. + 10. * level.clamp(0., 1.).sqrt() * part * sway;
            p.rect_filled(Rect::from_center_size(at + vec2(i as f32 * 4.5 - 4.5, 0.), vec2(2.4, high)), 1.2, ink);
        },
        Knob::Mic => {
            p.rect_filled(Rect::from_center_size(at - vec2(0., 2.4), vec2(5.2, 9.)), 2.6, ink);
            let bow = (0..=12).map(|i| { let a = std::f32::consts::PI * i as f32 / 12.; at + vec2(5. * a.cos(), -0.8 + 5. * a.sin()) }).collect();
            p.add(Shape::line(bow, Stroke::new(1.4, ink)));
            p.line_segment([at + vec2(0., 4.2), at + vec2(0., 7.)], Stroke::new(1.4, ink));
        }
    }
}
fn tick(p: &egui::Painter, at: Pos2) {
    p.add(Shape::line(vec![at + vec2(-5.5, 0.5), at + vec2(-1.6, 4.4), at + vec2(5.8, -4.2)], Stroke::new(2.4, LEAF)));
}
fn zap(p: &egui::Painter, at: Pos2) {
    let points = [(1.5, -6.), (-3.8, 1.), (-0.4, 1.), (-1.5, 6.), (3.8, -1.), (0.4, -1.)];
    solid(p, points.iter().map(|(x, y)| at + vec2(*x, *y)).collect(), AMBER);
}
/// Two beats and a glide.
fn beats(now: f64) -> f32 {
    let t = (now % 1.6) / 1.6;
    if t < 0.52 { ((t / 0.26).fract() * std::f64::consts::PI).sin() as f32 } else { 0. }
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
pub(crate) fn bird(p: &egui::Painter, at: Pos2, side: f32, beat: f32) {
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
    let place = |(x, y): (f32, f32)| at + vec2(x - 32., y - 32.) * k;
    let sail = sail.into_iter().map(|(x, y): (f32, f32)| {
        let (dx, dy) = (x - joint.0, y - joint.1);
        let (a, b) = (dx * along.0 + dy * along.1, (-dx * along.1 + dy * along.0) * turn);
        place((joint.0 + a * along.0 - b * along.1, joint.1 + a * along.1 + b * along.0))
    }).collect();
    solid(p, sail, WING);
    solid(p, body.into_iter().map(place).collect(), IVORY);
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
/// A light runs round its edge, at about the same speed whatever its width.
fn run_round(p: &egui::Painter, body: Rect, color: Color32, now: f64) {
    let r = body.height() / 2. - 0.8;
    let flat = body.width() - body.height();
    let long = 2. * flat + std::f32::consts::TAU * r;
    let at = |s: f32| {
        let s = s.rem_euclid(long);
        let (l, t, b, mid) = (body.left() + body.height() / 2., body.top() + 0.8, body.bottom() - 0.8, body.center().y);
        let bow = std::f32::consts::PI * r;
        if s < flat { pos2(l + s, t) }
        else if s < flat + bow { let a = (s - flat) / r; pos2(l + flat + r * a.sin(), mid - r * a.cos()) }
        else if s < 2. * flat + bow { pos2(l + flat - (s - flat - bow), b) }
        else { let a = (s - 2. * flat - bow) / r; pos2(l - r * a.sin(), mid + r * a.cos()) }
    };
    let head = (now % (1.1 + long as f64 / 420.) / (1.1 + long as f64 / 420.)) as f32 * long;
    let tail = (long * 0.34).min(150.);
    for i in 0..26 {
        let (a, b) = (i as f32 / 26., (i + 1) as f32 / 26.);
        p.line_segment([at(head - tail * a + 0.6), at(head - tail * b - 0.6)], Stroke::new(1.9, faint(color, (1. - a).powi(2))));
    }
}

#[cfg(test)]
#[path = "island_look.rs"]
mod look;
