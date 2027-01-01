//! What the settings and the welcome are made of on Windows and Linux: switches, choices, rows and buttons, in light
//! and in dark. Only drawing, like the island.
use super::letters::{bold, ink, medium, paper, regular, Sign, BLUE};
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{pos2, vec2, Align2, Color32, Rect, Response, RichText, Sense, Stroke, Ui};

fn dim(ui: &Ui) -> bool { ui.visuals().dark_mode }
/// Like `ink`, but not see-through: what is locked is faded, and a half clear colour would turn white with it.
fn grey(dim: bool, part: f32) -> Color32 {
    let ([a, b, c, _], [x, y, z, _]) = (ink(dim, 1.).to_array(), paper(dim).to_array());
    let mix = |a: u8, x: u8| (a as f32 * part + x as f32 * (1. - part)).round() as u8;
    Color32::from_rgb(mix(a, x), mix(b, y), mix(c, z))
}

/// Lines of one part, below each other, with a thin line between them.
pub(crate) fn rows<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (spot, was) = (egui::Id::new("top of these rows"), ui.spacing().item_spacing);
    let (top, before) = (ui.cursor().top(), ui.data(|d| d.get_temp::<f32>(spot)));
    ui.data_mut(|d| d.insert_temp(spot, top));
    ui.spacing_mut().item_spacing.y = 0.;
    let got = add(ui);
    ui.spacing_mut().item_spacing = was;
    ui.data_mut(|d| match before { Some(y) => { d.insert_temp(spot, y); } None => { d.remove::<f32>(spot); } });
    got
}
/// The thin line above everything but the first.
fn divide(ui: &Ui) {
    let (at, wide) = (ui.cursor().min, ui.available_width());
    let first = ui.data(|d| d.get_temp::<f32>(egui::Id::new("top of these rows"))).is_none_or(|top| at.y < top + 1.);
    if !first { ui.painter().hline(at.x..=at.x + wide, at.y, Stroke::new(1., ink(dim(ui), 0.07))); }
}
/// What does not fit on a line: a text field, a longer explanation.
pub(crate) fn block<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    divide(ui);
    egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 10)).show(ui, |ui| { ui.set_width(ui.available_width()); ui.spacing_mut().item_spacing.y = 8.; add(ui) }).inner
}
/// The buttons of the window: flat and quiet, as on the Mac.
pub(crate) fn buttons(ui: &mut Ui) {
    let fill = grey(dim(ui), 0.12);
    ui.spacing_mut().button_padding = vec2(12., 4.);
    ui.spacing_mut().interact_size.y = 24.;
    let widgets = &mut ui.visuals_mut().widgets;
    for look in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] { look.corner_radius = egui::CornerRadius::same(6); }
    widgets.inactive.weak_bg_fill = fill;
    ui.style_mut().text_styles.insert(egui::TextStyle::Button, regular(13.));
}
/// A name, a grey line on what it is, and what one does with it at the right end, which is added from right to left.
pub(crate) fn line<R>(ui: &mut Ui, name: &str, why: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    divide(ui);
    let (from, wide) = (ui.cursor().min, ui.available_width());
    let strip = Rect::from_min_size(from + vec2(0., if why.is_empty() { 8.5 } else { 6.5 }), vec2(wide, 24.));
    let mut end = ui.new_child(egui::UiBuilder::new().id_salt(("line", name)).max_rect(strip).layout(egui::Layout::right_to_left(egui::Align::Center)));
    buttons(&mut end);
    let got = add(&mut end);
    let used = end.min_rect().width();
    let room = (wide - if used > 0. { used + 16. } else { 0. }).max(80.);
    let (high, _) = words(ui, name, why, from, room);
    let (_, all) = ui.allocate_exact_size(vec2(wide, high.max(if used > 0. { 41. } else { 37. })), Sense::hover());
    all.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, if why.is_empty() { name.to_owned() } else { format!("{name}. {why}") }));
    got
}
/// Writes the name and the grey line, and says how high the line is and where the middle of the name is.
fn words(ui: &Ui, name: &str, why: &str, from: egui::Pos2, room: f32) -> (f32, f32) {
    let dim = dim(ui);
    let head = ui.painter().layout(name.to_owned(), regular(13.), grey(dim, 0.95), room);
    let one = ui.fonts(|f| f.row_height(&regular(13.)));
    let top = if why.is_empty() { 20.5 } else { 18.5 } - one / 2.;
    let mut high = top + head.size().y;
    ui.painter().galley(from + vec2(0., top), head, Color32::PLACEHOLDER);
    if !why.is_empty() {
        let tail = ui.painter().layout(why.to_owned(), regular(12.), grey(dim, 0.55), room);
        let size = tail.size().y;
        ui.painter().galley(from + vec2(0., high + 2.), tail, Color32::PLACEHOLDER);
        high += 2. + size;
    }
    (high + if why.is_empty() { top } else { 11. }, top + one / 2.)
}

/// One line with a switch at its right end. All of it can be pressed.
pub(crate) fn switch(ui: &mut Ui, on: &mut bool, name: impl Into<String>, why: &str) -> Response {
    divide(ui);
    let name = name.into();
    let (from, wide) = (ui.cursor().min, ui.available_width());
    let (high, mid) = words(ui, &name, why, from, wide - 52.);
    let (rect, mut got) = ui.allocate_exact_size(vec2(wide, high), Sense::click());
    if got.clicked() { *on = !*on; got.mark_changed(); }
    got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, &name));
    knob(ui, &got, *on, pos2(rect.right() - 18., rect.top() + mid));
    got
}

/// The switch alone, for a line with something beside it.
pub(crate) fn toggle(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let (rect, mut got) = ui.allocate_exact_size(vec2(36., 24.), Sense::click());
    if got.clicked() { *on = !*on; got.mark_changed(); }
    got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, name));
    knob(ui, &got, *on, rect.center());
    got
}
fn knob(ui: &Ui, got: &Response, on: bool, at: egui::Pos2) {
    let dim = dim(ui);
    let part = if ui.is_enabled() { 1. } else { 0.5 };
    let t = ui.ctx().animate_bool_with_time(got.id, on, 0.16);
    let track = Rect::from_center_size(at, vec2(36., 16.));
    ui.painter().rect_filled(track, 8., ink(dim, if got.hovered() { 0.2 } else { 0.14 }).gamma_multiply(part));
    ui.painter().rect_filled(track, 8., BLUE.gamma_multiply(t * part));
    // A wide knob, as on the Mac.
    let knob = Rect::from_center_size(pos2(egui::lerp(track.left() + 12. ..=track.right() - 12., t), track.center().y), vec2(22., 14.));
    ui.painter().rect_filled(knob.translate(vec2(0., 0.5)).expand(0.4), 7.4, Color32::from_black_alpha(24));
    ui.painter().rect_filled(knob, 7., if dim && !on { Color32::from_gray(225) } else { Color32::WHITE }.gamma_multiply(part));
}
/// A field to write into.
pub(crate) fn field<'a>(ui: &Ui, text: &'a mut String, hint: &str) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(text).hint_text(hint).font(regular(13.)).margin(egui::Margin::symmetric(8, 5)).background_color(ink(dim(ui), 0.07))
}

/// What is taken of a list, with two small arrows. A click shows the list.
pub(crate) fn picker<T: PartialEq + Clone>(ui: &mut Ui, now: &mut T, all: &[(T, String)]) -> bool {
    let dim = dim(ui);
    let name = all.iter().find(|(t, _)| t == now).map_or("", |(_, n)| n.as_str());
    let words = ui.painter().layout_no_wrap(name.to_owned(), regular(13.), grey(dim, 0.95));
    let (rect, got) = ui.allocate_exact_size(vec2(words.size().x + 34., 24.), Sense::click());
    got.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, ui.is_enabled(), name));
    ui.painter().galley(pos2(rect.left(), rect.center().y - words.size().y / 2.), words, Color32::PLACEHOLDER);
    let at = pos2(rect.right() - 13., rect.center().y);
    ui.painter().circle_filled(at, 10., grey(dim, if got.hovered() { 0.17 } else { 0.1 }));
    for s in [-1., 1.] { ui.painter().line(vec![at + vec2(-3., s * 2.), at + vec2(0., s * 5.), at + vec2(3., s * 2.)], Stroke::new(1.3, ink(dim, 0.9))); }
    let id = got.id.with("list");
    if got.clicked() { ui.memory_mut(|m| m.toggle_popup(id)); }
    let mut new = None;
    egui::popup::popup_below_widget(ui, id, &got, egui::popup::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        let longest = all.iter().map(|(_, n)| ui.painter().layout_no_wrap(n.clone(), regular(13.), Color32::WHITE).size().x).fold(0., f32::max);
        ui.set_min_width(longest + 40.);
        egui::ScrollArea::vertical().max_height(320.).show(ui, |ui| for (this, name) in all {
            let (rect, got) = ui.allocate_exact_size(vec2(longest + 40., 26.), Sense::click());
            let on = this == now;
            got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name));
            if got.hovered() { ui.painter().rect_filled(rect, 6., BLUE); }
            let color = if got.hovered() { Color32::WHITE } else { grey(dim, 0.95) };
            if on { ui.painter().line(vec![rect.left_center() + vec2(8., 0.5), rect.left_center() + vec2(11., 3.5), rect.left_center() + vec2(16.5, -4.)], Stroke::new(1.5, color)); }
            ui.painter().text(rect.left_center() + vec2(24., 0.), Align2::LEFT_CENTER, name, regular(13.), color);
            if got.clicked() && !on { new = Some(this.clone()); }
        });
    });
    match new { Some(n) => { *now = n; true } None => false }
}

/// One of a few, side by side on one ground.
pub(crate) fn segments<T: PartialEq + Copy>(ui: &mut Ui, now: &mut T, all: &[(T, &str)]) -> bool {
    let (dim, mut new) = (dim(ui), None);
    let each = all.iter().map(|(_, n)| ui.painter().layout_no_wrap((*n).to_owned(), regular(13.), Color32::WHITE).size().x).fold(0., f32::max) + 20.;
    let (rect, _) = ui.allocate_exact_size(vec2(each * all.len() as f32, 24.), Sense::hover());
    ui.painter().rect_filled(rect, 6., ink(dim, 0.08));
    for (i, (this, name)) in all.iter().enumerate() {
        let place = Rect::from_min_size(rect.min + vec2(each * i as f32, 0.), vec2(each, 24.));
        let (on, got) = (this == now, ui.interact(place, ui.id().with(("segment", i)), Sense::click()));
        got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), on, *name));
        if on || got.hovered() { ui.painter().rect_filled(place, 6., ink(dim, if on { 0.15 } else { 0.05 })); }
        ui.painter().text(place.center(), Align2::CENTER_CENTER, name, regular(13.), ink(dim, if on { 0.95 } else { 0.55 }));
        if got.clicked() && !on { new = Some(*this); }
    }
    match new { Some(n) => { *now = n; true } None => false }
}

/// Colours to take one of. The last is added first, for a line that is filled from its right end.
pub(crate) fn colours<T: PartialEq + Copy>(ui: &mut Ui, now: &mut T, all: &[(T, &str, [u8; 3])]) -> bool {
    let (dim, was) = (dim(ui), *now);
    ui.spacing_mut().item_spacing.x = 0.;
    for (this, name, [r, g, b]) in all.iter().rev() {
        let (rect, got) = ui.allocate_exact_size(vec2(34., 24.), Sense::click());
        got.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), *this == was, *name));
        let at = rect.center() + vec2(4., 0.);
        ui.painter().circle_filled(at, if got.hovered() { 9.8 } else { 9. }, Color32::from_rgb(*r, *g, *b));
        if *this == was { ui.painter().circle_stroke(at, 12., Stroke::new(2., grey(dim, 0.95))); }
        if got.on_hover_text(*name).clicked() { *now = *this; }
    }
    *now != was
}

/// Something that does not work, and what helps.
pub(crate) fn trouble(ui: &mut Ui, text: &str) {
    block(ui, |ui| ui.horizontal_top(|ui| {
        let (at, _) = ui.allocate_exact_size(vec2(18., 16.), Sense::hover());
        let (c, orange) = (at.center(), Color32::from_rgb(240, 140, 50));
        ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(0., -5.), c + vec2(5.4, 5.), c + vec2(-5.4, 5.)], orange, Stroke::new(2.4, orange)));
        ui.painter().vline(c.x, c.y - 2.5..=c.y + 1.5, Stroke::new(1.5, Color32::WHITE));
        ui.painter().circle_filled(c + vec2(0., 3.8), 0.9, Color32::WHITE);
        ui.add(egui::Label::new(RichText::new(text).font(regular(13.))).wrap());
    }));
}
/// A grey word beside a button.
pub(crate) fn told(ui: &mut Ui, text: &str) { let dim = dim(ui); ui.label(RichText::new(text).font(regular(13.)).color(grey(dim, 0.55))); }

/// One of a list, below each other, with a line that says what it is. A ring at the right end shows which one is taken.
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

/// The name over the lines of one part.
pub(crate) fn heading(ui: &mut Ui, name: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.), Sense::hover());
    ui.painter().text(pos2(rect.left() + 10., rect.center().y), Align2::LEFT_CENTER, name, bold(13.), ink(dim(ui), 0.95));
    ui.add_space(10.);
}
/// The ground on which the lines of one part stand.
pub(crate) fn card(ui: &Ui) -> egui::Frame { egui::Frame::new().fill(ink(dim(ui), 0.035)).corner_radius(12).inner_margin(egui::Margin::symmetric(10, 0)) }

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
