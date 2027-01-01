//! What Openfall did in the last two weeks, for the window: a few numbers, a column for each day, and
//! every task with its steps. The numbers come from the log and from what the keys cost, nothing else.
use super::{controls, letters::{bold, ink, regular, Sign}};
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{ vec2, Color32, CornerRadius, Rect, RichText, Sense, Stroke};
use serde_json::Value;

/// The columns: finished, and not.
fn colours(dim: bool) -> [Color32; 2] { if dim { [Color32::from_rgb(92, 158, 250), Color32::from_gray(115)] } else { [Color32::from_rgb(41, 120, 214), Color32::from_gray(178)] } }

#[derive(Default)]
pub(super) struct Activity {
    pub tasks: Vec<Value>,
    pub days: Vec<Value>,
    /// The task that is open, and all that was written down of it.
    pub open: Option<(String, String)>,
    asks: bool,
}
/// What was pressed.
pub(super) enum Press { Open(String), Clear }

fn text<'a>(v: &'a Value, key: &str) -> &'a str { v[key].as_str().unwrap_or_default() }
fn well(t: &Value) -> bool { t["end"] == "done" }

pub(super) fn span(seconds: f64) -> String {
    if seconds < 9.95 { return format!("{seconds:.1} s"); }
    let s = seconds.round() as u64;
    if s < 60 { format!("{s} s") } else if s < 3600 { format!("{} min {} s", s / 60, s % 60) } else { format!("{} h {} min", s / 3600, s % 3600 / 60) }
}
fn money(usd: f64, unknown: bool) -> String {
    let text = if usd > 0. && usd < 0.01 { "under $0.01".into() } else { format!("${usd:.2}") };
    if unknown { format!("at least {text}") } else { text }
}
/// Half of the finished tasks were faster than this.
fn usual(tasks: &[Value]) -> Option<f64> {
    let mut all: Vec<f64> = tasks.iter().filter(|t| well(t)).filter_map(|t| t["seconds"].as_f64()).collect();
    all.sort_by(f64::total_cmp);
    let n = all.len();
    (n > 0).then(|| if n % 2 == 1 { all[n / 2] } else { (all[n / 2 - 1] + all[n / 2]) / 2. })
}
/// "2026-12-31" as "31 Dec".
fn short(day: &str) -> String { chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map_or_else(|_| day.to_owned(), |d| d.format("%-d %b").to_string()) }

/// The same, and today and yesterday by their names.
fn when(day: &str, today: chrono::NaiveDate) -> String {
    match chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map(|d| (today - d).num_days()) { Ok(0) => "Today".into(), Ok(1) => "Yesterday".into(), _ => short(day) }
}

impl Activity {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, on: bool, busy: bool, clean: impl Fn(&str) -> String) -> Option<Press> {
        if !on || self.tasks.is_empty() {
            self.asks = false;
            ui.add_space(96.);
            ui.vertical_centered(|ui| {
                let dim = ui.visuals().dark_mode;
                let (sign, _) = ui.allocate_exact_size(vec2(56., 56.), Sense::hover());
                Sign::Bars.draw(ui.painter(), sign.center(), 54., ink(dim, 0.3));
                ui.label(RichText::new(if on { "Nothing yet" } else { "The log is off" }).font(bold(22.)).color(ink(dim, 0.55)));
                ui.set_max_width(360.);
                ui.label(RichText::new(if on { "What you ask Openfall shows up here: how it ended, how long it took and what it cost." } else { "It is off while Openfall remembers nothing between tasks. Turn that on under Memory." }).color(ink(dim, 0.55)));
            });
            return None;
        }
        let mut press = None;
        let done = self.tasks.iter().filter(|t| well(t)).count();
        let spent: f64 = self.days.iter().filter_map(|d| d["usd"].as_f64()).sum();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 40.;
            let mut figure = |value: String, name: &str| { ui.vertical(|ui| { ui.spacing_mut().item_spacing.y = 2.; ui.label(RichText::new(value).font(bold(22.))); ui.weak(name); }); };
            figure(format!("{done} of {}", self.tasks.len()), "tasks finished");
            if let Some(t) = usual(&self.tasks) { figure(span(t), "usual time"); }
            figure(money(spent, self.days.iter().any(|d| d["unknown"] == true)), "spent with API keys");
        });
        ui.add_space(14.);
        self.columns(ui);
        ui.add_space(16.);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Lately").font(bold(13.5)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if busy { self.asks = false; }
                if !self.asks { self.asks = ui.add_enabled(!busy, egui::Button::new("Clear…")).clicked(); return; }
                if ui.button("Keep").clicked() { self.asks = false; }
                if ui.button("Clear").clicked() { self.asks = false; press = Some(Press::Clear); }
            });
        });
        if self.asks {
            ui.label(RichText::new("Clear the log?").font(bold(13.5)));
            ui.weak("Everything Openfall wrote down about your last tasks is deleted. What it remembers stays.");
        }
        let (dim, today) = (ui.visuals().dark_mode, chrono::Local::now().date_naive());
        ui.spacing_mut().item_spacing.y = 7.;
        for t in &self.tasks {
            let id = text(t, "id");
            let open = self.open.as_ref().filter(|(o, _)| o == id);
            ui.separator();
            let row = ui.scope_builder(egui::UiBuilder::new().id_salt(id).sense(Sense::click()), |ui| {
                ui.horizontal(|ui| {
                    let (sign, _) = ui.allocate_exact_size(vec2(16., 18.), Sense::hover());
                    controls::ended(ui.painter(), sign.center(), dim, text(t, "end"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.allocate_ui_with_layout(vec2(84., 16.), egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.set_min_width(84.); ui.weak(t["seconds"].as_f64().map(span).unwrap_or_default()); });
                        ui.weak(format!("{} {}", when(text(t, "day"), today), text(t, "time")));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let asked = text(t, "asked");
                            ui.add(egui::Label::new(clean(if asked.is_empty() { "A task" } else { asked })).truncate().selectable(false));
                        });
                    });
                });
                if !well(t) {
                    let word = match text(t, "end") { "not done" => "Not done", "stopped" => "Stopped", "left out" => "Left out", _ => "No end noted" };
                    let said = clean(text(t, "said"));
                    ui.horizontal(|ui| { ui.add_space(24.); ui.add(egui::Label::new(RichText::new(if said.is_empty() { word.into() } else { said }).font(regular(12.)).weak()).truncate().selectable(false)); });
                }
            }).response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if row.clicked() { press = Some(Press::Open(id.to_owned())); }
            if let Some((_, steps)) = open {
                egui::Frame::group(ui.style()).inner_margin(10.).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(clean(steps)).monospace().size(11.)).wrap().selectable(true));
                    if ui.button("Copy").clicked() { ui.ctx().copy_text(steps.clone()); }
                });
            }
        }
        ui.add_space(10.);
        ui.weak("Kept on this computer for 14 days, at most 100 tasks.");
        press
    }

    fn columns(&self, ui: &mut egui::Ui) {
        let days: Vec<(&str, usize, usize)> = self.days.iter().map(|d| {
            let day = text(d, "day");
            let all: Vec<bool> = self.tasks.iter().filter(|t| text(t, "day") == day).map(well).collect();
            let done = all.iter().filter(|w| **w).count();
            (day, done, all.len() - done)
        }).collect();
        if days.is_empty() { return; }
        let head = ui.available_rect_before_wrap();
        ui.add_space(20.);
        let (all, seen) = ui.allocate_exact_size(vec2(ui.available_width(), 150.), Sense::hover());
        let (weak, line, font) = (ui.visuals().weak_text_color(), Stroke::new(1., ui.visuals().widgets.noninteractive.bg_stroke.color), regular(11.));
        let [done_colour, rest_colour] = colours(ui.visuals().dark_mode);
        let paint = ui.painter();
        let plot = Rect::from_min_max(all.min + vec2(22., 6.), all.max - vec2(0., 18.));
        let most = days.iter().map(|d| d.1 + d.2).max().unwrap_or(0).max(4);
        let step = [1, 2, 5, 10, 20, 50].into_iter().find(|s| most / s <= 3).unwrap_or(100);
        let y = |n: f32| plot.bottom() - n / most as f32 * plot.height();
        for n in (0..=most).step_by(step) {
            paint.hline(plot.x_range(), y(n as f32), line);
            paint.text(egui::pos2(all.left(), y(n as f32)), egui::Align2::LEFT_CENTER, n, font.clone(), weak);
        }
        let band = plot.width() / days.len() as f32;
        let mut told = format!("Tasks in the last {} days", days.len());
        for (i, (day, done, rest)) in days.iter().enumerate() {
            let middle = plot.left() + band * (i as f32 + 0.5);
            let bar = |from: f32, to: f32| Rect::from_min_max(egui::pos2(middle - 9., to), egui::pos2(middle + 9., from));
            let top = y(*done as f32);
            if *done > 0 { paint.rect_filled(bar(plot.bottom(), top), CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, done_colour); }
            if *rest > 0 { paint.rect_filled(bar(top - if *done > 0 { 2. } else { 0. }, y((done + rest) as f32)), 3., rest_colour); }
            // Counted from today, so that today always has its name.
            if (days.len() - 1 - i) % 2 == 0 { paint.text(egui::pos2(middle.min(all.right() - 18.), all.bottom()), egui::Align2::CENTER_BOTTOM, short(day), font.clone(), weak); }
            if seen.hover_pos().is_some_and(|p| (p.x - middle).abs() <= band / 2.) {
                let cost = self.days[i]["usd"].as_f64().filter(|c| *c > 0.).map(|c| format!(", {}", money(c, self.days[i]["unknown"] == true))).unwrap_or_default();
                told = if done + rest == 0 { format!("{}: no tasks{cost}", short(day)) } else { format!("{}: {done} of {} finished{cost}", short(day), done + rest) };
            }
        }
        let font = regular(12.);
        paint.text(head.min, egui::Align2::LEFT_TOP, told, font.clone(), weak);
        let mut right = head.right();
        for (name, colour) in [("Not finished", rest_colour), ("Finished", done_colour)] {
            let word = paint.text(egui::pos2(right, head.top()), egui::Align2::RIGHT_TOP, name, font.clone(), weak);
            paint.rect_filled(Rect::from_center_size(egui::pos2(word.left() - 9., word.center().y), vec2(9., 9.)), 2., colour);
            right = word.left() - 26.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_empty_states_and_the_log_draw_in_both_themes() {
        let ctx = egui::Context::default();
        super::super::letters::dress(&ctx, None);
        for dim in [true, false] {
            let mut log = Activity::default();
            for on in [false, true, true] {
                let out = super::super::letters::page(&ctx, dim, |ctx| ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        assert_eq!(ui.visuals().dark_mode, dim);
                        assert!(log.show(ui, on, false, str::to_owned).is_none());
                    });
                }));
                assert!(out.shapes.len() > 3);
                if on { log.tasks.push(serde_json::json!({"id":"a","asked":"Sort notes","end":"done","seconds":1.2})); }
            }
        }
    }
    #[test]
    fn the_numbers_are_those_of_the_log() {
        assert_eq!([0.44, 9.97, 59.6, 225.4, 7260.].map(span), ["0.4 s", "10 s", "1 min 0 s", "3 min 45 s", "2 h 1 min"]);
        assert_eq!([money(0., false), money(0.004, false), money(1.5, true)], ["$0.00", "under $0.01", "at least $1.50"]);
        let t = |end: &str, s: f64| serde_json::json!({ "end": end, "seconds": s });
        assert_eq!(usual(&[t("done", 4.), t("stopped", 90.), t("done", 8.)]), Some(6.));
        assert_eq!((usual(&[t("stopped", 90.)]), short("2026-12-31")), (None, "31 Dec".into()));
        let today = chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(["2027-01-01", "2026-12-31", "2026-12-30"].map(|d| when(d, today)), ["Today", "Yesterday", "30 Dec"]);
    }
}
