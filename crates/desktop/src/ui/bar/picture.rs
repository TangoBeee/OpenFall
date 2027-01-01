//! Paints the pictures that come with an answer. They are laid out in `agent::picture`.
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{ pos2, vec2, Color32, Rect, Sense, Shape, Stroke};
use serde_json::Value;
use std::time::{Duration, Instant};
use super::reply::Drawn;

#[derive(Default)]
pub(super) struct Picture { pages: Vec<Value>, wide: f32, page: usize, since: Option<Instant>, words: String }

impl Picture {
    /// They belong to these words, and go when the bar says something else.
    pub(super) fn set(&mut self, json: &str, words: &str) {
        *self = Self { words: words.to_owned(), ..Self::default() };
        let Ok(scene) = serde_json::from_str::<Value>(json) else { return };
        self.wide = scene["w"].as_f64().unwrap_or(0.) as f32;
        self.pages = scene["pages"].as_array().into_iter().flatten().filter(|p| p["h"].as_f64().is_some_and(|h| h > 0. && h <= 600.)).cloned().collect();
        if self.wide <= 0. { self.pages.clear(); }
    }
    pub(super) fn clear(&mut self) { *self = Self::default(); }
    pub(super) fn of(&self, words: &str) -> bool { !self.is_empty() && self.words == words }
    fn is_empty(&self) -> bool { self.pages.is_empty() }
    pub(super) fn turn(&mut self, by: isize) -> bool {
        let Some(to) = self.page.checked_add_signed(by).filter(|p| *p < self.pages.len()) else { return false };
        (self.page, self.since) = (to, Some(Instant::now()));
        true
    }
    pub(super) fn drawn(&self) -> Option<Drawn> {
        let high = self.pages.get(self.page)?["h"].as_f64()? as f32;
        Some(Drawn { size: vec2(self.wide, high), pages: self.pages.len() > 1 })
    }
    /// How long one looks at all its pages.
    pub(super) fn time(&self) -> f64 { self.pages.iter().map(|p| time(p) as f64).sum::<f64>() + 2. }
    /// Says whether it was clicked where no other page is.
    pub(super) fn show(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(page) = self.pages.get(self.page).cloned() else { return false };
        let since = *self.since.get_or_insert_with(Instant::now);
        let k = ui.available_width().min(self.wide) / self.wide;
        let size = vec2(self.wide, page["h"].as_f64().unwrap_or(0.) as f32) * k;
        let (rect, got) = ui.allocate_exact_size(size, Sense::click());
        let alt = page["alt"].as_str().unwrap_or_default().to_owned();
        got.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, &alt));
        for item in page["items"].as_array().into_iter().flatten() { paint(ui.painter(), rect.min, k, item); }
        if self.pages.len() < 2 { return got.clicked(); }
        ui.horizontal(|ui| {
            ui.add_space((rect.width() - 16. * self.pages.len() as f32 + 8.) / 2.);
            ui.spacing_mut().item_spacing.x = 8.;
            for i in 0..self.pages.len() {
                let (dot, _) = ui.allocate_exact_size(vec2(8., 8.), Sense::hover());
                ui.painter().circle_filled(dot.center(), 3., Color32::from_rgba_unmultiplied(255, 253, 242, if i == self.page { 240 } else { 80 }));
            }
        });
        let step = ui.input(|i| i.key_pressed(egui::Key::ArrowRight) as isize - i.key_pressed(egui::Key::ArrowLeft) as isize);
        if step != 0 && self.turn(step) { ui.ctx().request_repaint(); return false; }
        if got.clicked() {
            let back = got.interact_pointer_pos().is_some_and(|p| p.x < rect.min.x + rect.width() / 4.);
            return !self.turn(if back { -1 } else { 1 });
        } else if self.page + 1 < self.pages.len() {
            // The next one comes by itself, but not while the pointer is on this one.
            match Duration::from_secs_f32(time(&page)).checked_sub(since.elapsed()) {
                Some(left) => ui.ctx().request_repaint_after(left),
                None if ui.input(|i| i.pointer.hover_pos().is_some()) => {
                    self.since = Some(Instant::now());
                    ui.ctx().request_repaint_after(Duration::from_secs_f32(time(&page)));
                }
                None => { self.turn(1); ui.ctx().request_repaint(); }
            }
        }
        false
    }
}
/// How long one looks at a page before the next one comes.
fn time(page: &Value) -> f32 {
    let words: usize = page["items"].as_array().into_iter().flatten().filter(|i| i[0] == "t").map(|i| i[9].as_str().unwrap_or_default().split_whitespace().count()).sum();
    (3. + 0.3 * words as f32).min(16.)
}

fn color(v: &Value) -> Option<Color32> {
    let hex = v.as_str()?.strip_prefix('#').filter(|h| h.len() == 8)?;
    let [r, g, b, a] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
    // Mixed as the other systems do it: egui's own way makes a soft colour too bright.
    let soft = |c: u8| (c as u16 * a as u16 / 255) as u8;
    Some(Color32::from_rgba_premultiplied(soft(r), soft(g), soft(b), a))
}

fn paint(painter: &egui::Painter, at: egui::Pos2, k: f32, i: &Value) {
    let n = |x: usize| i[x].as_f64().unwrap_or(0.) as f32 * k;
    let p = |x: f32, y: f32| pos2(at.x + x, at.y + y);
    match i[0].as_str().unwrap_or_default() {
        "r" => {
            let r = Rect::from_min_size(p(n(1), n(2)), vec2(n(3), n(4)));
            if let Some(c) = color(&i[6]) { painter.rect_filled(r, n(5), c); }
            if let Some(c) = color(&i[7]) { painter.rect_stroke(r, n(5), Stroke::new(1.5 * k, c), egui::StrokeKind::Middle); }
        }
        "c" => {
            let c = p(n(1), n(2));
            if let Some(f) = color(&i[4]) { painter.circle_filled(c, n(3), f); }
            if let Some(l) = color(&i[5]) { painter.circle_stroke(c, n(3), Stroke::new(1.5 * k, l)); }
        }
        kind @ ("l" | "a") => {
            let (a, b, Some(c)) = (p(n(1), n(2)), p(n(3), n(4)), color(&i[6])) else { return };
            let long = (b - a).length();
            if long < 0.5 { return; }
            let (u, tip) = ((b - a) / long, if kind == "a" { (n(5) * 2. + 4. * k).min(long) } else { 0. });
            painter.line_segment([a, b - u * tip * 0.8], Stroke::new(n(5), c));
            if tip > 0. {
                let (back, side) = (b - u * tip, vec2(-u.y, u.x) * tip * 0.55);
                painter.add(Shape::convex_polygon(vec![b, back + side, back - side], c, Stroke::NONE));
            }
        }
        "t" => {
            let (Some(c), Some(text)) = (color(&i[8]), i[9].as_str()) else { return };
            let text = super::letters::drawable(painter.ctx(), text);
            let (r, side) = (Rect::from_min_size(p(n(1), n(2)), vec2(n(3), n(4))), i[6].as_u64().unwrap_or(0));
            let mut size = n(5);
            // The place was only estimated: a little smaller rather than cut.
            let galley = loop {
                let mut job = egui::text::LayoutJob::simple(text.clone(), if i[7] == true { super::letters::bold(size) } else { super::letters::regular(size) }, c, r.width() + 0.5);
                job.halign = match side { 1 => egui::Align::Center, 2 => egui::Align::RIGHT, _ => egui::Align::LEFT };
                let whole = painter.ctx().fonts(|f| f.layout_job(job.clone()));
                if whole.size().y <= r.height() + 3. || size <= 8. {
                    job.wrap.max_rows = ((r.height() + 3.) / (size * 1.2)).floor().max(1.) as usize;
                    break if size <= 8. { painter.ctx().fonts(|f| f.layout_job(job)) } else { whole };
                }
                size -= 0.5;
            };
            let x = match side { 1 => r.center().x, 2 => r.max.x, _ => r.min.x };
            let y = if side == 3 { r.min.y } else { r.center().y - galley.size().y / 2. };
            painter.galley(pos2(x, y), galley, c);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_are_read_painted_and_turned() {
        let mut p = Picture::default();
        for broken in ["", "{}", r#"{"w":0,"pages":[{"h":5,"items":[]}]}"#, r#"{"w":380,"pages":[{"h":99999,"items":[]}]}"#] { p.set(broken, ""); assert!(p.is_empty()); }
        let a = crate::agent::picture::read(r#"picture steps "One" "a -> b -> c""#).unwrap().unwrap();
        let b = crate::agent::picture::read(r#"picture sketch "Two" "circle 20 20 10 blue Earth; arrow 40 20 60 20 a long label that needs room""#).unwrap().unwrap();
        p.set(&crate::agent::picture::scene(&[a, b]).unwrap().to_string(), "Yes");
        assert!(p.of("Yes") && !p.of("No"));
        assert!(!p.turn(-1));
        let ctx = egui::Context::default();
        super::super::letters::dress(&ctx, None);
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| { egui::CentralPanel::default().show(ctx, |ui| p.show(ui)); });
            assert!(out.shapes.len() > 5);
        }
        assert!(p.turn(1) && !p.turn(1));
        p.clear();
        assert!(p.is_empty());
    }
}
