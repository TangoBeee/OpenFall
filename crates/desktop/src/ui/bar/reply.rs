//! What a task ended with, or asks: white words on black in a window of their own, beside the window the person
//! looks at. They go by themselves, but not while the pointer is on them; a click puts them away. As on the Mac.
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use super::island::{ease, faint, left, IVORY, NIGHT};
use super::letters::{medium, regular};
use egui::{pos2, vec2, Galley, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use std::sync::Arc;

const EDGE: Vec2 = vec2(19., 13.);
const LETTERS: f32 = 14.5;
const SPACE: f32 = 3.;
/// What a line with the site takes.
const UNDER: f32 = 20.;
/// The room around it for its soft shadow.
pub(crate) const SHADE: f32 = 22.;
/// Until it is gone.
const GOES: f64 = 0.15;
/// The room for one button under the words.
const BUTTON: Vec2 = vec2(100., 28.);
/// So long a reply waits for somebody who may not have looked yet.
const PATIENCE: f64 = 30.;

pub(super) enum Prompt { Late(String, String), Speech }

impl Prompt {
    pub(super) fn answer(&self, text: &str) -> Option<bool> {
        match text.trim().trim_end_matches(['.', '!', ',']).to_ascii_lowercase().as_str() {
            "yes" | "yes please" | "yes, please" | "yeah" | "sure" | "ok" | "okay" | "do it" => Some(true),
            "download" if matches!(self, Self::Speech) => Some(true),
            "run now" if matches!(self, Self::Late(..)) => Some(true),
            "no" | "no thanks" | "no, thanks" | "skip" | "not now" | "cancel" => Some(false),
            _ => None,
        }
    }
}

pub(super) fn asks(text: &str) -> bool {
    text.rsplit_once(['?', '？', '؟']).is_some_and(|(_, tail)| !tail.contains(char::is_alphanumeric))
}

pub(super) fn copy_menu(got: &egui::Response, text: &str) {
    got.context_menu(|ui| {
        if ui.button("Copy").clicked() { ui.ctx().copy_text(super::emoji::plain(sourced(text).0)); ui.close_menu(); }
    });
}

pub(super) fn notice_time(text: &str) -> f64 {
    (0.5 + 0.33 * text.split_whitespace().count() as f64).clamp(2.5, 14.)
}

/// Time to notice and to read it, and a minute to answer a question.
pub(crate) fn time(text: &str, asked: bool) -> f64 {
    if asked { return 60. }
    (2.5 + 0.33 * text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).count() as f64).clamp(5., 30.)
}

/// Beside the window in front, on the side with more room. When it fills the screen: at the right edge, or at the left
/// one while the pointer is over there. A fifth down from the top, never over the island or near the pointer, and whole.
pub(crate) fn spot(size: Vec2, screen: Rect, window: Option<Rect>, pointer: Option<Pos2>, island: Rect) -> Pos2 {
    let (inside, window) = (screen.shrink(16.), window.unwrap_or(screen));
    let (free_left, free_right) = ((window.left() - screen.left()).max(0.), (screen.right() - window.right()).max(0.));
    let left = if free_left < 60. { inside.left() } else { inside.left().max(window.left() - 16. - size.x) };
    let right = if free_right < 60. { inside.right() - size.x } else { (inside.right() - size.x).min(window.right() + 16.) };
    let fills = free_left.max(free_right) < 60. || free_left == free_right;
    let at_right = if fills { pointer.is_none_or(|p| p.x < screen.left() + screen.width() * 2. / 3.) } else { free_right > free_left };
    let level = screen.top() + screen.height() * 0.22;
    let near = pointer.map(|p| Rect::from_center_size(p, vec2(120., 120.)));
    let levels = [Some(level), near.map(|n| n.bottom()), near.map(|n| n.top() - size.y)];
    for x in if at_right { [right, left] } else { [left, right] } {
        // Where it belongs, or else below the pointer, or above it.
        for y in levels.into_iter().flatten() {
            let at = Rect::from_min_size(pos2(x.round(), y.round()), size);
            if inside.expand(0.5).contains_rect(at) && !near.is_some_and(|n| n.shrink(0.5).intersects(at)) && !at.intersects(island.expand(8.)) { return at.min; }
        }
    }
    pos2(if at_right { right } else { left }.round(), level.min(inside.bottom() - size.y).max(inside.top()).round())
}

/// At most 300 points wide and eight lines high; a long one gets some more. A shorter one is no wider than its lines
/// need: a last line with one word in it looks lost.
fn set(ctx: &egui::Context, text: &str, about: &str, picture: Option<f32>) -> Arc<Galley> {
    let make = |wide: f32, most: usize| {
        let mut job = egui::text::LayoutJob::default();
        for (words, font, ink) in [(text, medium(LETTERS), IVORY), (about, regular(13.), faint(IVORY, 0.85))] {
            if words.is_empty() { continue; }
            let words = super::emoji::held(words);
            let line = font.size * 1.21 + SPACE;
            let words = if job.is_empty() { words } else { format!("\n{words}") };
            job.append(&words, 0., egui::TextFormat { font_id: font, color: ink, line_height: Some(line), ..Default::default() });
        }
        (job.wrap.max_width, job.wrap.max_rows) = (wide, most);
        ctx.fonts(|f| f.layout_job(job))
    };
    if let Some(wide) = picture { return make(wide, 9); }
    let full = make(300., 9);
    if full.rows.len() > 8 { return make(390., 9); }
    let (mut narrow, mut wide) = (80f32.min(full.size().x), full.size().x);
    while wide - narrow > 4. {
        let half = ((narrow + wide) / 2.).round();
        if make(half, 9).size().y > full.size().y + 0.5 { narrow = half } else { wide = half }
    }
    make(wide.ceil() + 1., 9)
}
/// The site an answer is from: small and grey under it.
fn origin(ctx: &egui::Context, site: &str) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(site.to_owned(), regular(11.5), faint(IVORY, 0.68));
    job.wrap = egui::text::TextWrapping::truncate_at_width(300.);
    ctx.fonts(|f| f.layout_job(job))
}

/// What it says now.
#[derive(Clone, PartialEq, Default, Debug)]
pub(crate) struct Words { pub text: String, pub about: String, /// The site it is from.
    pub from: String, pub asked: bool }
/// An answer, and apart from it the site it is from.
pub(crate) fn sourced(said: &str) -> (&str, &str) {
    said.rsplit_once('\n').and_then(|(text, last)| Some((text, last.strip_prefix(crate::agent::telling::FROM)?))).unwrap_or((said, ""))
}

/// How high and wide the picture with it is, and whether it has pages.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(crate) struct Drawn { pub size: Vec2, pub pages: bool }

#[derive(Default)]
pub(crate) struct Reply {
    words: Option<Words>,
    drawn: Option<Drawn>,
    button: bool,
    galley: Option<Arc<Galley>>,
    site: Option<Arc<Galley>>,
    /// With how many fonts that was set: another one may have come since.
    fonts: usize,
    pub came: f64,
    /// The last moment in which it may not go yet.
    waits: f64,
    goes: Option<f64>,
    /// These were put away, though they are still there: a question that waits.
    away: Option<Words>,
    /// Where the black box stands and how large it is, without its shadow.
    pub at: Pos2,
    pub size: Vec2,
}

/// What the person did with it.
#[derive(Default)]
pub(crate) struct Touched { pub on: bool, pub closed: bool }

impl Reply {
    /// Takes over what is to be said. True where that is new and wants its place.
    pub(crate) fn tell(&mut self, ctx: &egui::Context, words: Option<Words>, drawn: Option<Drawn>, button: bool, now: f64) -> bool {
        if self.away != words { self.away = None; }
        let words = words.filter(|w| self.away.as_ref() != Some(w));
        let Some(words) = words else {
            if self.words.is_some() { self.goes.get_or_insert(now); }
            return false;
        };
        let same = self.goes.is_none() && self.words.as_ref() == Some(&words);
        let fonts = ctx.fonts(|f| f.lock().fonts.definitions().font_data.len());
        if same && self.drawn == drawn && self.button == button && self.fonts == fonts { return false; }
        self.fonts = fonts;
        let galley = set(ctx, &words.text, &words.about, drawn.map(|d| d.size.x));
        // No space between lines after the last one.
        let mut size = galley.size() - vec2(0., SPACE);
        self.site = (!words.from.is_empty()).then(|| origin(ctx, &words.from));
        if let Some(site) = &self.site { size = vec2(size.x.max(site.size().x), size.y + UNDER); }
        if let Some(d) = drawn { size = vec2(d.size.x.max(size.x), size.y + d.size.y + 14. + if d.pages { 18. } else { 0. }); }
        if button { size = vec2(size.x.max(BUTTON.x), size.y + 6. + BUTTON.y); }
        self.size = (size + 2. * EDGE).ceil();
        (self.words, self.drawn, self.button, self.galley) = (Some(words), drawn, button, Some(galley));
        if !same { (self.came, self.waits, self.goes) = (now, now, None); }
        !same
    }
    /// The window it needs, with its shadow.
    pub(crate) fn window(&self) -> Rect { Rect::from_min_size(self.at, self.size).expand(SHADE) }
    /// Is there anything to be seen?
    pub(crate) fn up(&self) -> bool { self.words.is_some() }

    /// After it was drawn. `idle` tells for how many seconds nobody has touched anything. True where its time is over.
    pub(crate) fn settle(&mut self, touched: &Touched, stays: f64, idle: impl FnOnce() -> Option<f64>, now: f64) -> bool {
        if let Some(goes) = self.goes {
            if now - goes >= GOES { *self = Self { away: self.away.take(), ..Self::default() }; }
            return false;
        }
        let Some(words) = &self.words else { return false };
        if touched.on { self.waits = self.waits.max(now + 1. - stays); }
        let up = now - self.came;
        if now - self.waits >= stays && up < PATIENCE && idle().is_some_and(|i| i > up) {
            self.waits = now + 1. - stays;
        }
        let over = now - self.waits >= stays && !touched.on;
        if touched.closed || over {
            self.away = Some(words.clone());
            self.goes = Some(now);
        }
        touched.closed || over
    }
    /// When there is something new to draw, in seconds.
    pub(crate) fn next(&self, stays: f64, now: f64) -> f64 {
        let up = now - self.came;
        if self.goes.is_some() || up < 0.9 { 0. } else { (self.waits + stays - now).max(0.) }
    }

    /// `picture` says whether a click on it is to put it all away.
    pub(crate) fn draw(&mut self, ui: &mut Ui, still: bool, now: f64, picture: &mut dyn FnMut(&mut Ui) -> bool, button: &mut dyn FnMut(&mut Ui)) -> Touched {
        let Some(words) = self.galley.clone() else { return Touched::default() };
        let up = now - self.came;
        let gone = self.goes.map_or(0., |g| ((now - g) / GOES).clamp(0., 1.));
        ui.multiply_opacity((up / 0.1).clamp(0., 1.) as f32 * (1. - gone as f32));
        let all = Rect::from_min_size(ui.max_rect().min + Vec2::splat(SHADE), self.size);
        let got = ui.interact(all, ui.id().with("reply"), egui::Sense::click());
        got.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, super::emoji::plain(words.text())));
        let large = if still { 1. } else { 1. - 0.1 * left(up, 0.2) - 0.06 * ease(gone) };
        let body = Rect::from_center_size(all.center(), all.size() * large);
        // Thick at first: what changes is noticed from the corner of the eye.
        let line = if still { 1.5 } else { 6. - 4.5 * ((up / 0.9).clamp(0., 1.) as f32).powi(2) };
        ui.painter().add(egui::Shadow { offset: [0, 5], blur: 17, spread: 0, color: egui::Color32::from_black_alpha(92) }.as_shape(body, 18. * large));
        ui.painter().rect(body, 18. * large, NIGHT, Stroke::new(line, faint(IVORY, 0.9)), StrokeKind::Inside);
        // The words come a moment after the box they stand in.
        let after = (up - 0.03).max(0.);
        let lift = if still { 0. } else { 7. * left(after, 0.2) };
        let shown = if still { 1. } else { ease(after / 0.14) };
        let mut ends = false;
        let mut top = all.top() + EDGE.y + lift;
        ui.scope(|ui| {
            ui.multiply_opacity(shown);
            if let Some(d) = self.drawn {
                let place = Rect::from_min_size(pos2(all.left() + EDGE.x, top), d.size + vec2(0., if d.pages { 18. } else { 0. }));
                ends = ui.scope_builder(egui::UiBuilder::new().max_rect(place), picture).inner;
                top += place.height() + 14.;
            }
            ui.painter().galley(pos2(all.left() + EDGE.x, top), words.clone(), IVORY);
            if let Some(site) = &self.site { ui.painter().galley(pos2(all.left() + EDGE.x, top + words.size().y - SPACE + UNDER - site.size().y), site.clone(), IVORY); }
            if self.button {
                let place = Rect::from_min_size(pos2(all.left() + EDGE.x, all.bottom() - EDGE.y - BUTTON.y), BUTTON);
                ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| button(ui));
            }
        });
        copy_menu(&got, words.text());
        Touched { on: ui.rect_contains_pointer(all) || got.context_menu_opened(), closed: got.clicked() || ends || ui.input(|i| i.key_pressed(egui::Key::Escape)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: Rect = Rect { min: Pos2::ZERO, max: Pos2::new(1440., 900.) };
    const ISLAND: Rect = Rect { min: Pos2::new(500., 6.), max: Pos2::new(940., 42.) };
    const SIZE: Vec2 = vec2(300., 80.);

    #[test]
    fn local_questions_take_only_clear_answers() {
        let late = Prompt::Late("Sort notes".into(), "Do it now?".into());
        assert_eq!(late.answer(" YES "), Some(true));
        assert_eq!(late.answer("yes but wait"), None);
        assert_eq!(late.answer("download"), None);
        assert_eq!(Prompt::Speech.answer("run now"), None);
        assert_eq!(Prompt::Speech.answer("Not now"), Some(false));
        assert!(asks("Ready？ 🙂") && !asks("Ready? Done."));
        assert_eq!((notice_time("OK"), notice_time(&"word ".repeat(60))), (2.5, 14.));
        assert_eq!((time("Hi", false), time("Ready?", true)), (5., 60.));
    }

    #[test]
    fn it_stands_beside_the_window_and_never_under_the_pointer() {
        let window = |x: f32, w: f32| Some(Rect::from_min_size(pos2(x, 100.), vec2(w, 700.)));
        let at = |w, p| spot(SIZE, SCREEN, w, p, ISLAND);
        // More room at the right, then at the left.
        assert_eq!(at(window(50., 900.), None), pos2(966., 198.));
        assert_eq!(at(window(450., 960.), None), pos2(134., 198.));
        // It fills the screen: at the right edge, unless the pointer is there.
        assert_eq!(at(None, None), pos2(1124., 198.));
        assert_eq!(at(None, Some(pos2(1200., 700.))), pos2(16., 198.));
        for x in (0..1440).step_by(90) {
            for y in (0..900).step_by(60) {
                let p = pos2(x as f32, y as f32);
                for w in [None, window(50., 900.), window(450., 960.), window(300., 840.)] {
                    let r = Rect::from_min_size(at(w, Some(p)), SIZE);
                    assert!(SCREEN.contains_rect(r) && !r.expand(55.).contains(p) && !r.intersects(ISLAND), "{p:?} {r:?}");
                }
            }
        }
    }

    #[test]
    fn it_comes_stays_and_goes() {
        let ctx = egui::Context::default();
        super::super::letters::dress(&ctx, None);
        let mut r = Reply::default();
        let turn = |r: &mut Reply, words: Option<&str>, asked: bool, on: bool, closed: bool, now: f64| {
            let mut new = false;
            let _ = ctx.run(egui::RawInput::default(), |ctx| new = r.tell(ctx, words.map(|t| Words { text: t.into(), asked, ..Default::default() }), None, false, now));
            (new, r.settle(&Touched { on, closed }, words.map_or(0., |w| time(w, asked)), || Some(0.), now))
        };
        assert_eq!(turn(&mut r, Some("Done! 🎉"), false, false, false, 1.), (true, false));
        assert!(r.up() && r.size.x < 160. && r.size.y < 60.);
        assert_eq!(turn(&mut r, Some("Done! 🎉"), false, true, false, 5.9), (false, false));
        // The pointer was on it: a second more.
        assert_eq!(turn(&mut r, Some("Done! 🎉"), false, false, false, 6.5), (false, false));
        assert_eq!(turn(&mut r, Some("Done! 🎉"), false, false, false, 7.), (false, true));
        assert_eq!(turn(&mut r, None, false, false, false, 7.2), (false, false));
        assert!(!r.up());
        // A question that was put away does not come back, but the next one does.
        assert_eq!(turn(&mut r, Some("Send it?"), true, false, false, 10.), (true, false));
        assert_eq!(turn(&mut r, Some("Send it?"), true, true, true, 11.), (false, true));
        for t in [11.1, 11.3, 20.] { assert_eq!(turn(&mut r, Some("Send it?"), true, false, false, t), (false, false)); }
        assert!(!r.up());
        assert_eq!(turn(&mut r, Some("Pay it?"), true, false, false, 21.), (true, false));
    }

    #[test]
    fn a_long_text_gets_wider_and_ends_with_dots() {
        let ctx = egui::Context::default();
        super::super::letters::dress(&ctx, None);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            assert_eq!(set(ctx, "Which one, the blue or the red one?", "Shirt, size M", None).rows.len(), 2);
            // The site it is from has a smaller line of its own, and none where there is none.
            assert_eq!(sourced("8,611 m\n\u{2063}en.wikipedia.org"), ("8,611 m", "en.wikipedia.org"));
            assert_eq!(sourced("One\nTwo"), ("One\nTwo", ""));
            assert_eq!(origin(ctx, "en.wikipedia.org").rows.len(), 1);
            let long = set(ctx, &"many words in a row ".repeat(80), "", None);
            assert!(long.rows.len() == 9 && long.size().x > 330. && long.size().x <= 391., "{:?} {}", long.size(), long.rows.len());
        });
    }
}
