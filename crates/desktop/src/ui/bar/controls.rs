//! What the settings and the welcome are made of on Windows and Linux: switches, choices, rows and buttons, in light
//! and in dark. Only drawing, like the island.
use super::letters::{bold, ink, medium, paper, regular, Sign, BLUE};
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{pos2, vec2, Align2, Color32, Rect, Response, RichText, Sense, Stroke, Ui};

fn dim(ui: &Ui) -> bool { ui.visuals().dark_mode }

/// One line with a switch at its right end. All of it can be pressed.
pub(crate) fn switch(ui: &mut Ui, on: &mut bool, name: impl Into<String>, why: &str) -> Response {
    let (name, dim) = (name.into(), dim(ui));
    let wide = ui.available_width();
    let room = wide - 56.;
    let head = ui.painter().layout(name.clone(), regular(13.5), ink(dim, 0.95), room);
    let tail = (!why.is_empty()).then(|| ui.painter().layout(why.to_owned(), regular(12.), ink(dim, 0.58), room));
    let high = head.size().y + tail.as_ref().map_or(0., |t| t.size().y + 2.);
    let (rect, mut got) = ui.allocate_exact_size(vec2(wide, high.max(22.) + 4.), Sense::click());
    if got.clicked() { *on = !*on; got.mark_changed(); }
    got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, &name));
    let top = rect.center().y - high / 2.;
    let after = top + head.size().y + 2.;
    let part = if ui.is_enabled() { 1. } else { 0.4 };
    ui.painter().galley(pos2(rect.left(), top), head, Color32::PLACEHOLDER);
    if let Some(t) = tail { ui.painter().galley(pos2(rect.left(), after), t, Color32::PLACEHOLDER); }
    let t = ui.ctx().animate_bool_with_time(got.id, *on, 0.16);
    let track = Rect::from_center_size(pos2(rect.right() - 18., rect.center().y), vec2(36., 20.));
    ui.painter().rect_filled(track, 10., ink(dim, if got.hovered() { 0.24 } else { 0.18 }).gamma_multiply(part));
    ui.painter().rect_filled(track, 10., BLUE.gamma_multiply(t * part));
    let knob = pos2(egui::lerp(track.left() + 10. ..=track.right() - 10., t), track.center().y);
    ui.painter().circle_filled(knob + vec2(0., 0.6), 8.4, Color32::from_black_alpha(26));
    ui.painter().circle_filled(knob, 8., Color32::WHITE.gamma_multiply(part));
    got
}

/// One of a few, side by side.
pub(crate) fn chip<T: PartialEq>(ui: &mut Ui, now: &mut T, this: T, name: impl Into<String>) -> Response {
    let (on, dim) = (*now == this, dim(ui));
    let words = RichText::new(name).font(medium(12.5)).color(if on { paper(dim) } else { ink(dim, 0.95) });
    let mut got = ui.add(egui::Button::new(words).fill(ink(dim, if on { 0.94 } else { 0.09 })).corner_radius(14));
    if got.clicked() && !on { *now = this; got.mark_changed(); }
    got
}

/// One of a list, below each other, with a line that says what it is. A ring at the right end shows which one is taken.
pub(crate) fn row(ui: &mut Ui, on: bool, name: &str, why: &str) -> Response { choice(ui, None, on, name, why, true) }
pub(crate) fn choice(ui: &mut Ui, sign: Option<Sign>, on: bool, name: &str, why: &str, first: bool) -> Response {
    let dim = dim(ui);
    let (rect, got) = ui.allocate_exact_size(vec2(ui.available_width(), if why.is_empty() { 36. } else { 50. }), Sense::click());
    got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), on, name));
    let p = ui.painter();
    let from = rect.left() + if sign.is_some() { 52. } else { 12. };
    if got.hovered() { p.rect_filled(rect, 12., ink(dim, 0.05)); }
    if !first { p.hline(from..=rect.right(), rect.top(), Stroke::new(1., ink(dim, 0.07))); }
    if let Some(sign) = sign { sign.draw(p, pos2(rect.left() + 27., rect.center().y), 21., ink(dim, 0.9)); }
    let at = pos2(rect.right() - 27., rect.center().y);
    let t = ui.ctx().animate_bool_with_time(got.id.with("ring"), on, 0.16);
    p.circle_stroke(at, 8.3, Stroke::new(1.5, ink(dim, 0.35 * (1. - t))));
    if t > 0. { p.circle_filled(at, 9., ink(dim, t)); p.circle_filled(at, 4. * (0.2 + 0.8 * t), paper(dim)); }
    let clip = p.with_clip_rect(Rect::from_min_max(rect.min, pos2(at.x - 14., rect.bottom())).intersect(p.clip_rect()));
    if why.is_empty() { clip.text(pos2(from, at.y), Align2::LEFT_CENTER, name, medium(13.5), ink(dim, 1.)); } else {
        clip.text(pos2(from, at.y - 8.5), Align2::LEFT_CENTER, name, bold(13.5), ink(dim, 1.));
        clip.text(pos2(from, at.y + 8.5), Align2::LEFT_CENTER, why, regular(12.), ink(dim, 0.58));
    }
    got
}
/// A request to try: it goes to the island with one click.
pub(crate) fn trial(ui: &mut Ui, sign: Sign, request: &str) -> Response {
    let dim = dim(ui);
    let (rect, got) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
    got.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, request));
    let rect = pressed(&got, rect, 0.985);
    let p = ui.painter();
    p.rect_filled(rect, 12., ink(dim, if got.hovered() { 0.13 } else { 0.07 }));
    sign.draw(p, pos2(rect.left() + 25., rect.center().y), 18., ink(dim, 0.8));
    p.text(pos2(rect.left() + 50., rect.center().y), Align2::LEFT_CENTER, request, medium(13.5), ink(dim, 1.));
    Sign::Enter.draw(p, pos2(rect.right() - 26., rect.center().y), 14., ink(dim, 0.45));
    got
}
/// What is held down gives way a little.
fn pressed(got: &Response, rect: Rect, small: f32) -> Rect { if got.is_pointer_button_down_on() { Rect::from_center_size(rect.center(), rect.size() * small) } else { rect } }

/// A button with a word on it: the one that goes on, or no more than the word.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Look { Main, Soft, Plain }
pub(crate) fn key(ui: &mut Ui, rect: Rect, name: &str, look: Look) -> Response {
    let dim = dim(ui);
    let got = ui.interact(rect, ui.id().with(("key", look == Look::Plain)), Sense::click());
    got.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    let rect = pressed(&got, rect, 0.96);
    let over = got.hovered();
    let (rest, near) = match look { Look::Main => (0.94, 1.), Look::Soft => (0.11, 0.18), Look::Plain => (0., 0.08) };
    ui.painter().rect_filled(rect, 10., ink(dim, if over { near } else { rest }));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, name, if look == Look::Main { bold(13.) } else { medium(13.) }, match look { Look::Main => paper(dim), Look::Soft => ink(dim, 0.95), Look::Plain => ink(dim, 0.6) });
    got
}

/// The ground on which the lines of one part stand.
pub(crate) fn card(ui: &Ui) -> egui::Frame { egui::Frame::new().fill(ink(dim(ui), 0.045)).corner_radius(12).inner_margin(egui::Margin::symmetric(12, 10)) }

/// The name of a page, with its sign.
pub(crate) fn tab(ui: &mut Ui, on: bool, sign: Sign, name: &str) -> Response {
    let dim = dim(ui);
    let (rect, got) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
    got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name));
    if on || got.hovered() { ui.painter().rect_filled(rect, 7., ink(dim, if on { 0.12 } else { 0.05 })); }
    sign.draw(ui.painter(), pos2(rect.left() + 18., rect.center().y), 17., if on { BLUE } else { ink(dim, 0.75) });
    ui.painter().text(pos2(rect.left() + 34., rect.center().y), Align2::LEFT_CENTER, name, if on { medium(13.) } else { regular(13.) }, ink(dim, if on { 1. } else { 0.88 }));
    got
}

/// How a task ended: a green tick, or a grey sign in a circle.
pub(crate) fn ended(p: &egui::Painter, at: egui::Pos2, dim: bool, end: &str) {
    match end {
        "done" => Sign::Check.draw(p, at, 16., if dim { Color32::from_rgb(50, 190, 90) } else { Color32::from_rgb(52, 180, 85) }),
        "stopped" | "left out" => Sign::Minus.draw(p, at, 16., ink(dim, 0.55)),
        _ => Sign::Bang.draw(p, at, 16., ink(dim, 0.55)),
    }
}
/// Where one is: the dot of this step is a longer one.
pub(crate) fn dots(ui: &Ui, at: egui::Pos2, count: usize, step: usize) {
    let dim = dim(ui);
    let mut x = at.x - (count as f32 * 14. + 6.) / 2.;
    for i in 0..count {
        let t = ui.ctx().animate_bool_with_time(ui.id().with(("dot", i)), i == step, 0.2);
        let wide = 6. + 14. * t;
        ui.painter().rect_filled(Rect::from_min_size(pos2(x, at.y - 3.), vec2(wide, 6.)), 3., ink(dim, 0.24 + 0.76 * t));
        x += wide + 8.;
    }
}
