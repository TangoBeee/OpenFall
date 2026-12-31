//! What the settings and the welcome are made of on Windows and Linux: switches, choices, page signs and scenes.
//! Only drawing, like the island.
use super::island::{self, AMBER, IVORY, LEAF, NIGHT};
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui};

pub(crate) const SIDE: Color32 = Color32::from_rgb(15, 15, 14);
const CARD: Color32 = Color32::from_rgb(30, 30, 28);
fn soft(part: f32) -> Color32 { IVORY.gamma_multiply(part) }

/// One line with a switch at its right end. All of it can be pressed.
pub(crate) fn switch(ui: &mut Ui, on: &mut bool, name: impl Into<String>, why: &str) -> Response {
    let name = name.into();
    let wide = ui.available_width();
    let room = wide - 56.;
    let head = ui.painter().layout(name.clone(), FontId::proportional(14.), ui.visuals().text_color(), room);
    let tail = (!why.is_empty()).then(|| ui.painter().layout(why.to_owned(), FontId::proportional(12.), soft(0.58), room));
    let high = head.size().y + tail.as_ref().map_or(0., |t| t.size().y + 2.);
    let (rect, mut got) = ui.allocate_exact_size(vec2(wide, high.max(24.) + 4.), Sense::click());
    if got.clicked() { *on = !*on; got.mark_changed(); }
    got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, &name));
    let top = rect.center().y - high / 2.;
    let after = top + head.size().y + 2.;
    let dim = if ui.is_enabled() { 1. } else { 0.4 };
    ui.painter().galley(pos2(rect.left(), top), head, IVORY);
    if let Some(t) = tail { ui.painter().galley(pos2(rect.left(), after), t, IVORY); }
    let t = ui.ctx().animate_bool_with_time(got.id, *on, 0.14);
    let track = Rect::from_center_size(pos2(rect.right() - 20., rect.center().y), vec2(38., 22.));
    let off = soft(if got.hovered() { 0.26 } else { 0.18 });
    ui.painter().rect_filled(track, 11., off.gamma_multiply(dim));
    ui.painter().rect_filled(track, 11., Color32::from_rgb(76, 175, 104).gamma_multiply(t * dim));
    ui.painter().circle_filled(pos2(egui::lerp(track.left() + 11. ..=track.right() - 11., t), track.center().y), 8.5, IVORY.gamma_multiply(dim));
    got
}

/// One of a few, side by side.
pub(crate) fn chip<T: PartialEq>(ui: &mut Ui, now: &mut T, this: T, name: impl Into<String>) -> Response {
    let on = *now == this;
    let words = RichText::new(name).color(if on { NIGHT } else { IVORY });
    let mut got = ui.add(egui::Button::new(words).fill(if on { IVORY } else { soft(0.1) }).corner_radius(14));
    if got.clicked() && !on { *now = this; got.mark_changed(); }
    got
}

/// One of a list, below each other, with a line that says what it is.
pub(crate) fn row(ui: &mut Ui, on: bool, name: &str, why: &str) -> Response {
    let (rect, got) = ui.allocate_exact_size(vec2(ui.available_width(), if why.is_empty() { 36. } else { 48. }), Sense::click());
    got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), on, name));
    let p = ui.painter();
    p.rect(rect, 12., soft(if on { 0.13 } else if got.hovered() { 0.09 } else { 0.05 }), Stroke::new(1., soft(if on { 0.4 } else { 0. })), StrokeKind::Inside);
    let at = pos2(rect.left() + 20., rect.center().y);
    p.circle_stroke(at, 7., Stroke::new(1.5, soft(if on { 1. } else { 0.4 })));
    if on { p.circle_filled(at, 4., LEAF); }
    let clip = p.with_clip_rect(rect.shrink(6.));
    if why.is_empty() { clip.text(pos2(rect.left() + 40., at.y), Align2::LEFT_CENTER, name, FontId::proportional(14.), IVORY); } else {
        clip.text(pos2(rect.left() + 40., at.y - 9.), Align2::LEFT_CENTER, name, FontId::proportional(14.), IVORY);
        clip.text(pos2(rect.left() + 40., at.y + 9.), Align2::LEFT_CENTER, why, FontId::proportional(12.), soft(0.58));
    }
    got
}

/// The ground on which the lines of one part stand.
pub(crate) fn card() -> egui::Frame { egui::Frame::new().fill(CARD).corner_radius(14).inner_margin(egui::Margin::symmetric(16, 14)) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Sign { Bars, Mind, Voice, Keys, List, Book, Plug, Gear }
/// The name of a page, with its sign.
pub(crate) fn tab(ui: &mut Ui, on: bool, sign: Sign, name: &str) -> Response {
    let (rect, got) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
    got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name));
    if on || got.hovered() { ui.painter().rect_filled(rect, 9., soft(if on { 0.14 } else { 0.07 })); }
    let ink = soft(if on { 1. } else { 0.72 });
    draw(ui.painter(), sign, pos2(rect.left() + 19., rect.center().y), ink);
    ui.painter().text(pos2(rect.left() + 38., rect.center().y), Align2::LEFT_CENTER, name, FontId::proportional(14.), ink);
    got
}
fn draw(p: &egui::Painter, sign: Sign, at: Pos2, ink: Color32) {
    let pen = Stroke::new(1.5, ink);
    let go = |x: f32, y: f32| at + vec2(x, y);
    let line = |a: (f32, f32), b: (f32, f32)| { p.line_segment([go(a.0, a.1), go(b.0, b.1)], pen); };
    let edge = |x: f32, y: f32, w: f32, h: f32, r: u8| { p.rect_stroke(Rect::from_min_size(go(x, y), vec2(w, h)), CornerRadius::same(r), pen, StrokeKind::Middle); };
    match sign {
        Sign::Bars => for (x, h) in [(-5., 5.), (0., 11.), (5., 8.)] { p.rect_filled(Rect::from_min_max(go(x - 1.5, 6. - h), go(x + 1.5, 6.)), 1., ink); },
        Sign::Mind => { p.circle_stroke(go(0., -3.), 3.2, pen); p.add(Shape::line((0..=10).map(|i| { let a = std::f32::consts::PI * (1. + i as f32 / 10.); go(6. * a.cos(), 7. + 5.5 * a.sin()) }).collect(), pen)); }
        Sign::Voice => for (x, h) in [(-6., 2.), (-3., 5.), (0., 7.), (3., 4.), (6., 2.)] { line((x, -h), (x, h)); },
        Sign::Keys => { edge(-7.5, -5., 15., 10., 2); for x in [-4., 0., 4.] { p.circle_filled(go(x, -1.8), 0.9, ink); } line((-3.5, 2.), (3.5, 2.)); }
        Sign::List => for y in [-5., 0., 5.] { p.circle_filled(go(-6., y), 1.3, ink); line((-2.5, y), (7., y)); },
        Sign::Book => { edge(-6., -7., 12., 14., 2); line((-2.5, -7.), (-2.5, 7.)); }
        Sign::Plug => { line((-3., -7.), (-3., -3.)); line((3., -7.), (3., -3.)); edge(-5.5, -3., 11., 6., 2); line((0., 3.), (0., 7.)); }
        Sign::Gear => { p.circle_stroke(at, 4., pen); for i in 0..8 { let a = std::f32::consts::TAU * i as f32 / 8.; line((5.2 * a.cos(), 5.2 * a.sin()), (7.4 * a.cos(), 7.4 * a.sin())); } }
    }
}

fn fade(t: f32, from: f32, to: f32) -> f32 { let x = ((t - from) / (to - from)).clamp(0., 1.); x * x * (3. - 2. * x) }
/// The picture beside the words of the welcome. `now` is None for who wants no movements: then all is there at once.
pub(crate) fn scene(p: &egui::Painter, all: Rect, step: usize, key: &str, now: Option<f64>) {
    p.rect_filled(all, 18., Color32::from_rgb(47, 66, 84));
    let p = &p.with_clip_rect(all);
    let mid = all.center();
    match step {
        // Three receipts are put into a sheet, and it is seen how.
        0 => {
            let t = now.map_or(6.8, |n| (n % 8.) as f32);
            let sheet = Rect::from_min_max(pos2(all.left() + 28., all.top() + 92.), all.max - vec2(28., 34.));
            p.rect_filled(sheet, 12., Color32::from_rgb(247, 247, 243));
            p.rect_filled(Rect::from_min_size(sheet.min, vec2(sheet.width(), 30.)), CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }, Color32::from_rgb(226, 227, 221));
            p.text(sheet.min + vec2(14., 15.), Align2::LEFT_CENTER, "Trip costs", FontId::proportional(13.), NIGHT);
            let high = (sheet.height() - 42.) / 4.;
            let mut hand = pos2(sheet.right() - 40., sheet.bottom() - 16.);
            for (i, (what, cost)) in [("Train", "48.20"), ("Hotel", "173.40"), ("Dinner", "33.95"), ("Total", "255.55")].into_iter().enumerate() {
                let from = 1. + i as f32 * 1.1;
                let y = sheet.top() + 36. + high * (i as f32 + 0.5);
                let seen = fade(t, from + 0.35, from + 0.6);
                let ink = NIGHT.gamma_multiply(seen);
                p.hline(sheet.x_range().shrink(14.), y + high / 2., Stroke::new(1., Color32::from_rgb(222, 222, 216)));
                p.text(pos2(sheet.left() + 16., y), Align2::LEFT_CENTER, what, FontId::proportional(14.), ink);
                p.text(pos2(sheet.right() - 16., y), Align2::RIGHT_CENTER, cost, FontId::proportional(14.), ink);
                hand = hand.lerp(pos2(sheet.right() - 74., y + 6.), fade(t, from - 0.1, from + 0.4));
            }
            let done = t > 5.6;
            pill(p, pos2(mid.x, all.top() + 34.), if t < 0.9 { "Put my three receipts in a sheet" } else if done { "Done, 255.55 in total" } else { "Adding the receipts…" }, done, t);
            if !done { cursor(p, hand); }
        }
        // What is asked goes to the AI they picked, and to nobody else.
        1 => {
            let (a, b) = (pos2(all.left() + 82., mid.y - 20.), pos2(all.right() - 82., mid.y - 20.));
            p.line_segment([a, b], Stroke::new(2., soft(0.25)));
            for i in 0..3 {
                let t = now.map_or((i as f32 + 0.5) / 3., |n| ((n * 0.45 + i as f64 / 3.) % 1.) as f32);
                p.circle_filled(a.lerp(b, t), 3.5, LEAF.gamma_multiply((t * std::f32::consts::PI).sin()));
            }
            for at in [a, b] { p.circle(at, 40., NIGHT, Stroke::new(1., soft(0.4))); }
            island::bird(p, a, 42., 0.);
            draw_mind(p, b);
            p.text(a + vec2(0., 60.), Align2::CENTER_CENTER, "This computer", FontId::proportional(13.), IVORY);
            p.text(b + vec2(0., 60.), Align2::CENTER_CENTER, "Your AI", FontId::proportional(13.), IVORY);
            p.text(pos2(mid.x, all.bottom() - 46.), Align2::CENTER_CENTER, "What I see goes only to the AI you choose.", FontId::proportional(13.), soft(0.75));
        }
        // Where it is from now on.
        _ => {
            let t = now.map_or(2., |n| (n % 4.) as f32);
            let screen = Rect::from_center_size(mid - vec2(0., 34.), vec2(all.width() - 56., all.height() * 0.5));
            p.rect(screen, 12., Color32::from_rgb(112, 140, 164), Stroke::new(5., NIGHT), StrokeKind::Outside);
            p.rect_filled(Rect::from_min_max(screen.min + vec2(24., 52.), screen.max - vec2(60., 14.)), 8., Color32::from_rgb(240, 241, 238));
            let wide = 44. + 96. * (fade(t, 0.7, 1.) - fade(t, 3.4, 3.7));
            let island = Rect::from_center_size(pos2(screen.center().x, screen.top() + 17.), vec2(wide, 20.));
            p.rect(island, 10., NIGHT, Stroke::new(1., soft(0.45)), StrokeKind::Inside);
            island::bird(p, pos2(island.left() + 11., island.center().y), 11., 0.);
            p.circle_filled(pos2(island.right() - 10., island.center().y), 7., soft(0.2));
            let keys: Vec<&str> = key.split('-').filter(|k| !k.is_empty() && *k != "Off").collect();
            let widths: Vec<f32> = keys.iter().map(|k| 34. + 9. * k.len() as f32).collect();
            let mut x = mid.x - (widths.iter().sum::<f32>() + 12. * keys.len().saturating_sub(1) as f32) / 2.;
            let down = if (0.55..0.9).contains(&t) { 2. } else { 0. };
            for (k, w) in keys.iter().zip(widths) {
                let cap = Rect::from_min_size(pos2(x, all.bottom() - 72. + down), vec2(w, 38.));
                p.rect_filled(cap.translate(vec2(0., 4. - down)), 9., Color32::from_rgb(24, 34, 44));
                p.rect_filled(cap, 9., IVORY);
                p.text(cap.center(), Align2::CENTER_CENTER, k, FontId::proportional(15.), NIGHT);
                x += w + 12.;
            }
        }
    }
}
fn draw_mind(p: &egui::Painter, at: Pos2) {
    let pen = Stroke::new(2., AMBER);
    let points: Vec<Pos2> = (0..6).map(|i| { let a = std::f32::consts::TAU * i as f32 / 6.; at + 17. * vec2(a.cos(), a.sin()) }).collect();
    for q in &points { p.line_segment([at, *q], Stroke::new(1.2, AMBER.gamma_multiply(0.5))); }
    p.add(Shape::closed_line(points.clone(), pen));
    for q in points { p.circle_filled(q, 3.4, AMBER); }
    p.circle_filled(at, 4.5, IVORY);
}
fn pill(p: &egui::Painter, at: Pos2, words: &str, done: bool, t: f32) {
    let text = p.layout_no_wrap(words.to_owned(), FontId::proportional(13.), IVORY);
    let body = Rect::from_center_size(at, text.size() + vec2(58., 18.));
    p.rect(body, body.height() / 2., NIGHT, Stroke::new(1., if done { LEAF } else { soft(0.45) }), StrokeKind::Inside);
    island::bird(p, pos2(body.left() + 20., at.y), 18., if done || t < 0.9 { 0. } else { (t * 9.).sin().max(0.) });
    p.galley(pos2(body.left() + 38., at.y - text.size().y / 2.), text, IVORY);
}
fn cursor(p: &egui::Painter, at: Pos2) {
    let tip = [(0., 0.), (0., 17.), (4.6, 13.2), (11.6, 12.4)].map(|(x, y)| at + vec2(x, y));
    p.add(Shape::convex_polygon(vec![tip[0], tip[3], tip[2]], AMBER, Stroke::new(1., NIGHT)));
    p.add(Shape::convex_polygon(vec![tip[0], tip[2], tip[1]], AMBER, Stroke::new(1., NIGHT)));
}
