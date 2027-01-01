//! What the Start menu and the login open on Windows. `openfall` also works in a terminal, so Windows would give it a
//! black console window, and closing that would end it. This one has no window and starts it without one.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

fn main() {
    let Ok(own) = std::env::current_exe() else { return };
    let mut openfall = std::process::Command::new(own.with_file_name(format!("openfall{}", std::env::consts::EXE_SUFFIX)));
    openfall.args(std::env::args_os().skip(1));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut openfall, 0x0800_0000);
    let _ = openfall.spawn();
}
