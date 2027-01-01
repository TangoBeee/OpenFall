#[cfg(not(any(target_os = "macos", target_os = "android")))]
mod bar;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/mini.rs"]
mod mini;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/island.rs"]
mod island;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/flight.rs"]
#[allow(dead_code)]
mod flight;
#[cfg(not(any(target_os = "macos", target_os = "android")))]
const FLIGHT: &str = "Openfall flight";
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/place.rs"]
mod place;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/controls.rs"]
#[allow(dead_code)]
mod controls;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/letters.rs"]
#[allow(dead_code)]
mod letters;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/emoji.rs"]
#[allow(dead_code)]
mod emoji;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/demo.rs"]
#[allow(dead_code)]
mod demo;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/reply.rs"]
#[allow(dead_code)]
mod reply;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/activity.rs"]
#[allow(dead_code)]
mod activity;
#[cfg(all(test, target_os = "macos"))]
#[path = "bar/picture.rs"]
#[allow(dead_code)]
mod picture;
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub(crate) mod overlay;
#[cfg(any(test, not(any(target_os = "macos", target_os = "android"))))]
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod pointer;
#[cfg(any(windows, all(test, not(target_os = "android"))))]
mod paper;
#[cfg(windows)]
mod soft;
pub mod look;
pub(crate) mod show;
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub use bar::{run, run_summoned};
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub(crate) use bar::mini::serve_js as serve_mini_js;
#[cfg(any(test,not(any(target_os="macos", target_os = "android"))))]
mod summon;
#[cfg(any(test,not(any(target_os="macos", target_os = "android"))))]
pub(crate) mod shortcut;
#[cfg(any(test,not(any(target_os="macos", target_os = "android"))))]
pub(crate) mod later;
pub(crate) mod cards;
pub(crate) mod tasks;
mod review;
pub(crate) use review::review;

/// Opened by a double click, this program gets a black console window of its own, and closing that would end it.
/// It then starts itself once more without one. In a terminal it stays.
#[cfg(windows)]
pub fn leave_console() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetConsoleWindow() -> isize;
        fn GetConsoleProcessList(list: *mut u32, most: u32) -> u32;
    }
    const DONE: &str = "OPENFALL_NO_CONSOLE";
    let bar = matches!(std::env::args().nth(1).as_deref(), None | Some("--summoned" | "--shortcut-agent"));
    let mut others = [0u32; 2];
    if !bar || std::env::var_os(DONE).is_some() || unsafe { GetConsoleWindow() == 0 || GetConsoleProcessList(others.as_mut_ptr(), 2) != 1 } { return false; }
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut again = std::process::Command::new(exe);
    again.args(std::env::args_os().skip(1)).env(DONE, "1");
    std::os::windows::process::CommandExt::creation_flags(&mut again, 0x0800_0000);
    again.spawn().is_ok()
}

/// The bar could not open. Nobody sees what is written to a terminal then.
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub fn tell_failure(why: &str) {
    let text = failure_words(why);
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" { fn MessageBoxW(owner: isize, text: *const u16, title: *const u16, kind: u32) -> i32; }
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        // An error, in front of everything.
        unsafe { MessageBoxW(0, wide(&text).as_ptr(), wide("Openfall").as_ptr(), 0x10 | 0x1_0000 | 0x4_0000); }
    }
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("notify-send").args(["--app-name=Openfall", "--urgency=critical", "Openfall", &text])
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
}

#[cfg(any(test, not(any(target_os = "macos", target_os = "android"))))]
fn failure_words(why: &str) -> String {
    let low = why.to_lowercase();
    let drawing = ["opengl", "glutin", "egui_glow", "gl context", "glow"].iter().any(|w| low.contains(w));
    let help = if !drawing { "Please start it again." }
        else if cfg!(windows) { "The graphics driver is missing or too old. Install the newest one with Windows Update, then start Openfall again." }
        else { "The graphics driver is missing or too old. Install your system’s Mesa OpenGL packages, then start Openfall again." };
    format!("Openfall could not open its window. {help}\n\n{}", why.chars().take(300).collect::<String>())
}

#[test]
fn a_bar_that_cannot_open_says_why() {
    assert!(failure_words("egui_glow requires opengl 2.0+. ").contains("graphics driver"));
    assert!(failure_words("Found no glutin configs matching the template").contains("graphics driver"));
    assert!(!failure_words("No settings directory").contains("graphics"));
}

/// Under Wayland a window may neither place itself nor stay above the others, and a new one takes the keyboard.
/// Nearly every such desktop also runs X11 programs, where all of that works.
#[cfg(target_os = "linux")]
fn x11_beside_wayland() -> bool {
    static THERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    crate::platform::wayland() && *THERE.get_or_init(|| x11rb::connect(None).is_ok())
}
/// Only the desktop decides where our windows are.
#[cfg(target_os = "linux")]
pub(crate) fn kept_in_place() -> bool { crate::platform::wayland() && !x11_beside_wayland() }
#[cfg(target_os = "linux")]
fn event_loop() -> Option<eframe::EventLoopBuilderHook> {
    if !x11_beside_wayland() { return None; }
    Some(Box::new(|b| { winit::platform::x11::EventLoopBuilderExtX11::with_x11(b); }))
}
/// Opens the first window of this program and runs until it is closed.
#[cfg(windows)]
fn open(title: &'static str, viewport: eframe::egui::ViewportBuilder, make: eframe::AppCreator<'static>) -> Result<(), String> { soft::run(title, viewport, make) }
#[cfg(target_os = "linux")]
fn open(title: &'static str, viewport: eframe::egui::ViewportBuilder, make: eframe::AppCreator<'static>) -> Result<(), String> {
    eframe::run_native(title, eframe::NativeOptions { viewport, event_loop_builder: event_loop(), ..Default::default() }, make).map_err(|e| e.to_string())
}
