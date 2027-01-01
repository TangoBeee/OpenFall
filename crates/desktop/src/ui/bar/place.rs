//! Where the island hangs, and what the system says about letters and movements.
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{pos2, Pos2, Rect, Vec2};

/// Room around the island inside its window: the small × stands out a little.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) const EDGE: f32 = 4.;

/// The middle of its upper edge, or of its lower one where it grows upward.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Hook { mid: f32, y: f32, up: bool }
/// On Linux a window gets its place, its size and its picture one after the other, and each time that would be seen as
/// a flicker. So it is always this large there, and what is empty of it lets clicks through.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) const ROOM: Vec2 = Vec2::new(super::island::MOST + 2. * EDGE, 640.);
impl Hook {
    /// The size of the window for something of this size.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn room(self, size: Vec2) -> Vec2 { if cfg!(target_os = "linux") && !self.up { size.max(ROOM) } else { size } }
    /// At the top middle of a screen, whose place is given in dots.
    pub(crate) fn top([x, y, w, _]: [f64; 4], scale: f32) -> Self { Self { mid: (x + w / 2.) as f32 / scale, y: y as f32 / scale + 6., up: false } }
    pub(crate) fn lower(self, by: f32) -> Self { Self { y: self.y + by, ..self } }
    /// The window was at `was` and is to go to `to`. In the lower part of the screen it must not grow out of it.
    pub(crate) fn beside([x, y]: [f32; 2], was: Rect) -> Self {
        let up = y > was.top() + 1.;
        Self { mid: x + was.width() / 2., y: if up { y + was.height() } else { y }, up }
    }
    pub(crate) fn at(self, size: Vec2) -> Pos2 { pos2((self.mid - size.x / 2.).round(), if self.up { self.y - size.y } else { self.y }) }
}
/// Windows makes no window narrower than this.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn least() -> f32 { if cfg!(windows) { 140. } else { 60. } }

/// The letters of the system itself, where there are some.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn letters() -> Option<Vec<u8>> {
    let files: Vec<std::path::PathBuf> = if cfg!(windows) {
        let fonts = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("Fonts");
        ["segoeui.ttf", "arial.ttf"].iter().map(|f| fonts.join(f)).collect()
    } else {
        ["cantarell/Cantarell-VF.otf", "truetype/ubuntu/Ubuntu-R.ttf", "truetype/noto/NotoSans-Regular.ttf", "noto/NotoSans-Regular.ttf", "google-noto/NotoSans-Regular.ttf", "truetype/dejavu/DejaVuSans.ttf", "TTF/DejaVuSans.ttf", "dejavu-sans-fonts/DejaVuSans.ttf"]
            .iter().map(|f| std::path::Path::new("/usr/share/fonts").join(f)).collect()
    };
    files.iter().filter(|f| f.extension().is_some_and(|e| e == "ttf")).find_map(|f| std::fs::read(f).ok())
}

/// The person has switched animations off in the settings of Windows.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn still() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" { fn SystemParametersInfoW(what: u32, n: u32, out: *mut i32, flags: u32) -> i32; }
        static STILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        // SPI_GETCLIENTAREAANIMATION
        *STILL.get_or_init(|| { let mut on = 1; unsafe { SystemParametersInfoW(0x1042, 0, &mut on, 0) != 0 && on == 0 } })
    }
    #[cfg(not(windows))]
    { false }
}

#[test]
fn it_stays_in_the_middle_and_on_the_screen() {
    let home = Hook::top([1920., 0., 2880., 1800.], 1.5);
    for wide in [88., 388., 448.] { let p = home.at(egui::vec2(wide, 44.)); assert_eq!((p.x + wide / 2., p.y), (2240., 6.)); }
    let was = Rect::from_min_size(pos2(766., 6.), egui::vec2(388., 44.));
    let low = Hook::beside([766., 1024.], was);
    assert_eq!(low.at(egui::vec2(388., 44.)), pos2(766., 1024.));
    assert_eq!(low.at(egui::vec2(388., 244.)), pos2(766., 824.));
    let side = Hook::beside([12., 6.], was);
    assert_eq!(side.at(egui::vec2(388., 244.)), pos2(12., 6.));
}
