//! Letters and colours of the bar on Windows and Linux: the same three weights everywhere, and light or dark
//! windows like the system has them. The island itself is always black.
use super::island::{IVORY, NIGHT};
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Theme};

/// Without the signs that are not in the font and would be drawn as a box. Letters stay, whatever they are.
pub(super) fn drawable(ctx: &egui::Context, text: &str) -> String {
    ctx.fonts(|f| text.chars().filter(|&c| c.is_ascii() || c.is_alphanumeric() || c.is_whitespace() || f.has_glyph(&egui::FontId::default(), c)).collect())
}

pub(crate) fn regular(size: f32) -> FontId { FontId::proportional(size) }
pub(crate) fn medium(size: f32) -> FontId { FontId::new(size, FontFamily::Name("medium".into())) }
pub(crate) fn bold(size: f32) -> FontId { FontId::new(size, FontFamily::Name("bold".into())) }

/// Small pictures: letters of a font of their own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Sign { Bars, Person, Wave, Keys, List, Mind, Puzzle, Shield, Spark, Key, Terminal, Chats, Screen, Laptop, Cloud, Moon, Film, Alarm, Enter, Bang, Minus, Up, Check }
impl Sign {
    fn letter(self) -> char {
        use Sign::*;
        match self {
            Bars => '\u{e150}', Person => '\u{e4c4}', Wave => '\u{e802}', Keys => '\u{e2d8}', List => '\u{eadc}', Mind => '\u{e74e}', Puzzle => '\u{e596}', Shield => '\u{e40c}',
            Spark => '\u{e6a2}', Key => '\u{e2d6}', Terminal => '\u{eae8}', Chats => '\u{e17e}', Screen => '\u{e560}', Laptop => '\u{e586}', Cloud => '\u{e1aa}', Moon => '\u{e330}',
            Film => '\u{e792}', Alarm => '\u{e006}', Enter => '\u{e044}', Bang => '\u{e4e2}', Minus => '\u{e32c}', Up => '\u{e08e}', Check => '\u{e184}',
        }
    }
    pub(crate) fn draw(self, p: &egui::Painter, at: egui::Pos2, size: f32, color: Color32) {
        let full = self == Sign::Check;
        let font = FontId::new(size, FontFamily::Name(if full { "signs full" } else { "signs" }.into()));
        let one = p.layout_no_wrap(self.letter().to_string(), font, color);
        p.galley(at - one.size() / 2., one, color);
    }
}

/// Words and lines on a page: dark on a light one, light on a dark one.
pub(crate) fn ink(dim: bool, part: f32) -> Color32 { if dim { IVORY } else { Color32::from_rgb(23, 23, 26) }.gamma_multiply(part) }
pub(crate) fn paper(dim: bool) -> Color32 { if dim { Color32::from_rgb(29, 29, 31) } else { Color32::WHITE } }
pub(crate) const BLUE: Color32 = Color32::from_rgb(10, 122, 255);

/// `system` are the letters of the computer itself, for the scripts that ours do not have.
pub(crate) fn dress(ctx: &egui::Context, system: Option<Vec<u8>>) {
    let mut fonts = FontDefinitions::default();
    let rest = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut more = vec![];
    if let Some(bytes) = system { fonts.font_data.insert("system".into(), std::sync::Arc::new(FontData::from_owned(bytes))); more.push("system".to_owned()); }
    for (family, name, bytes) in [
        (FontFamily::Proportional, "Inter", &include_bytes!("font/Inter-Regular.ttf")[..]),
        (FontFamily::Name("medium".into()), "Inter Medium", &include_bytes!("font/Inter-Medium.ttf")[..]),
        (FontFamily::Name("bold".into()), "Inter SemiBold", &include_bytes!("font/Inter-SemiBold.ttf")[..]),
    ] {
        fonts.font_data.insert(name.into(), std::sync::Arc::new(FontData::from_static(bytes)));
        fonts.families.insert(family, [name.to_owned()].into_iter().chain(more.iter().cloned()).chain(rest.iter().cloned()).collect());
    }
    for (family, name, bytes) in [("signs", "Phosphor", &include_bytes!("font/Phosphor.ttf")[..]), ("signs full", "Phosphor Fill", &include_bytes!("font/Phosphor-Fill.ttf")[..])] {
        fonts.font_data.insert(name.into(), std::sync::Arc::new(FontData::from_static(bytes)));
        fonts.families.insert(FontFamily::Name(family.into()), vec![name.to_owned()]);
    }
    ctx.set_fonts(fonts);
    // The island is black in light mode too. A page asks for its own look with `page`.
    ctx.set_theme(Theme::Dark);
    for theme in [Theme::Dark, Theme::Light] { ctx.style_mut_of(theme, |s| style(s, theme == Theme::Dark)); }
}
fn style(s: &mut egui::Style, dim: bool) {
    for (kind, font) in [(egui::TextStyle::Body, regular(13.5)), (egui::TextStyle::Button, medium(13.)), (egui::TextStyle::Small, regular(12.)), (egui::TextStyle::Heading, bold(18.))] { s.text_styles.insert(kind, font); }
    s.spacing.button_padding = vec2(12., 5.);
    s.spacing.item_spacing = vec2(8., 8.);
    s.spacing.interact_size.y = 28.;
    s.spacing.scroll = egui::style::ScrollStyle::floating();
    s.interaction.selectable_labels = false;
    s.animation_time = 0.14;
    s.visuals = if dim { egui::Visuals::dark() } else { egui::Visuals::light() };
    let v = &mut s.visuals;
    v.panel_fill = paper(dim);
    v.window_fill = if dim { Color32::from_rgb(38, 38, 40) } else { Color32::WHITE };
    v.window_stroke = Stroke::new(1., ink(dim, 0.14));
    v.extreme_bg_color = if dim { Color32::from_rgb(22, 22, 23) } else { Color32::WHITE };
    v.faint_bg_color = ink(dim, 0.045);
    v.selection.bg_fill = BLUE.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1., ink(dim, 1.));
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_corner_radius = CornerRadius::same(12);
    let w = &mut v.widgets;
    for (look, fill, words) in [(&mut w.noninteractive, 0., 0.92), (&mut w.inactive, 0.11, 0.95), (&mut w.hovered, 0.18, 1.), (&mut w.active, 0.24, 1.), (&mut w.open, 0.16, 1.)] {
        look.corner_radius = CornerRadius::same(8);
        look.fg_stroke = Stroke::new(1.2, ink(dim, words));
        if fill > 0. { (look.bg_fill, look.weak_bg_fill) = (ink(dim, fill), ink(dim, fill)); look.bg_stroke = Stroke::NONE; }
        look.expansion = 0.;
    }
    w.noninteractive.bg_stroke = Stroke::new(1., ink(dim, 0.09));
}

/// Draws a window of its own in the light or dark of the system, and leaves the island as it is.
pub(crate) fn page<R>(ctx: &egui::Context, dim: bool, add: impl FnOnce(&egui::Context) -> R) -> R {
    ctx.set_theme(if dim { Theme::Dark } else { Theme::Light });
    let got = add(ctx);
    ctx.set_theme(Theme::Dark);
    got
}

/// Is the system dark? Asked anew when a window opens.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn dark() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "advapi32")]
        extern "system" { fn RegGetValueW(key: isize, path: *const u16, name: *const u16, flags: u32, kind: *mut u32, out: *mut u32, size: *mut u32) -> i32; }
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (path, name, mut light, mut size) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("AppsUseLightTheme"), 1u32, 4u32);
        // HKEY_CURRENT_USER, and only a number.
        unsafe { RegGetValueW(0x8000_0001u32 as i32 as isize, path.as_ptr(), name.as_ptr(), 0x10, std::ptr::null_mut(), &mut light, &mut size) == 0 && light == 0 }
    }
    #[cfg(target_os = "linux")]
    {
        // Every desktop answers this one: 1 is dark.
        std::process::Command::new("gdbus").args(["call", "--session", "--timeout", "1", "--dest", "org.freedesktop.portal.Desktop", "--object-path", "/org/freedesktop/portal/desktop",
            "--method", "org.freedesktop.portal.Settings.Read", "org.freedesktop.appearance", "color-scheme"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("uint32 1"))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    { true }
}

/// On the black of a bubble: the light button that goes on.
pub(crate) fn main_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(egui::RichText::new(text).font(bold(13.)).color(NIGHT)).fill(IVORY))
}
