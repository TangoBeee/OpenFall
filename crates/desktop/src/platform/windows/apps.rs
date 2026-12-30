use super::*;
use crate::platform::{exactly, pick_error, rank, Pick};
use std::{path::Path, sync::Mutex};

fn bad(name: &str) -> bool {
    name.is_empty() || name.chars().any(|c| "&|<>^\"%\\/\r\n".contains(c))
}

/// Run without a console window; true when it exits successfully.
fn quiet(mut c: Command) -> bool {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x08000000);
    c.stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn walk(dir: &Path, depth: u8, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 4 {
                walk(&p, depth + 1, out);
            }
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_owned();
            if !stem.is_empty() && !stem.to_lowercase().contains("uninstall") {
                out.push((stem, p));
            }
        }
    }
}

/// Start Menu shortcuts (all users and this user), to depth 4.
fn shortcuts() -> Vec<(String, PathBuf)> {
    let mut out = vec![];
    for var in ["ProgramData", "AppData"] {
        if let Some(base) = std::env::var_os(var) {
            walk(&PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"), 0, &mut out);
        }
    }
    out
}

fn running(name: &str) -> bool {
    api().ok().is_some_and(|ui| find(&ui, name, true).is_some())
}

/// Apps without a shortcut file, with their ids: Settings, Calculator, Photos and all that comes
/// from the Store. Windows takes about a second to list them, so the list is kept for a while.
/// Without `ask` it is only what is known already.
fn store_apps(ask: bool) -> Vec<(String, String)> {
    static KNOWN: Mutex<Option<(Instant, Vec<(String, String)>)>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if ask && !known.as_ref().is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(60)) {
        use std::os::windows::process::CommandExt;
        let list = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-StartApps | ForEach-Object { $_.AppID + [char]9 + $_.Name }";
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", list]).creation_flags(0x08000000);
        let found = crate::platform::command::run(&mut cmd, Duration::from_secs(8), 512 * 1024, &|| false)
            .ok().filter(|o| o.code == Some(0) && !o.late && !o.cut)
            .map(|o| listed(&String::from_utf8_lossy(&o.out))).unwrap_or_default();
        // A list that did not come is asked for again the next time.
        if found.is_empty() { return known.as_ref().map(|(_, apps)| apps.clone()).unwrap_or_default(); }
        *known = Some((Instant::now(), found));
    }
    known.as_ref().map(|(_, apps)| apps.clone()).unwrap_or_default()
}

/// Registered under App Paths (chrome, msedge, notepad, winword, ...) or on PATH.
fn registered(name: &str) -> bool {
    let exe = if name.to_lowercase().ends_with(".exe") { name.to_owned() } else { format!("{name}.exe") };
    ["HKCU", "HKLM"].iter().any(|hive| {
        let mut c = Command::new("reg");
        c.args(["query", &format!(r"{hive}\Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}")]);
        quiet(c)
    }) || {
        let mut c = Command::new("where");
        c.arg(&exe);
        quiet(c)
    }
}

/// The one app a name means: a running window, a Start Menu shortcut, or a registered program.
pub fn resolve_name(name: &str) -> Result<String> {
    let name = name.trim();
    if bad(name) {
        return Err("That app name has characters Openfall will not pass to Windows".into());
    }
    let names: Vec<String> = shortcuts().into_iter().map(|s| s.0).collect();
    match rank(name, &names) {
        Pick::One(n) => Ok(n),
        Pick::None if running(name) || registered(name) => Ok(name.to_owned()),
        Pick::None => {
            let store: Vec<String> = store_apps(true).into_iter().map(|a| a.0).collect();
            match rank(name, &store) {
                Pick::One(n) => Ok(n),
                other => Err(pick_error(name, other, &[names, store].concat())),
            }
        }
        other => Err(pick_error(name, other, &[])),
    }
}

/// Launch a Start Menu shortcut through the shell, or a registered program by name.
pub(super) fn launch(name: &str) -> Result<()> {
    crate::keep_out::rules().app(name)?;
    if bad(name) {
        return Err("That app name has characters Openfall will not pass to Windows".into());
    }
    if let Some((_, path)) = shortcuts().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return Command::new("explorer.exe").arg(path).spawn().map(|_| ()).map_err(err);
    }
    if registered(name) {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", name]);
        if quiet(cmd) {
            return Ok(());
        }
    }
    if let Some((_, id)) = store_apps(true).into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return Command::new("explorer.exe").arg(format!(r"shell:AppsFolder\{id}")).spawn().map(|_| ()).map_err(err);
    }
    Err(format!("No app called {name:?} is installed"))
}

fn browser_exe(name: &str) -> Option<&'static str> {
    let l = name.to_lowercase();
    [("chrome", "chrome.exe"), ("edge", "msedge.exe"), ("firefox", "firefox.exe"), ("brave", "brave.exe"), ("opera", "opera.exe"), ("vivaldi", "vivaldi.exe")]
        .iter()
        .find(|(k, _)| l.contains(k))
        .map(|(_, exe)| *exe)
}

/// The full path App Paths records for an executable.
fn app_path(exe: &str) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    ["HKCU", "HKLM"].iter().find_map(|hive| {
        let mut cmd = Command::new("reg");
        cmd.args(["query", &format!(r"{hive}\Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}"), "/ve"])
            .creation_flags(0x08000000);
        let out = crate::platform::command::run(&mut cmd, Duration::from_secs(2), 16384, &|| false).ok()?;
        if out.code != Some(0) || out.late || out.cut { return None; }
        let text = String::from_utf8_lossy(&out.out);
        let value = text.lines().find_map(|l| l.split_once("REG_SZ").map(|(_, v)| v.trim().trim_matches('"').to_owned()))?;
        Some(PathBuf::from(value)).filter(|p| p.is_file())
    })
}

/// The browser links open in, by app name.
pub fn default_browser_os() -> Option<String> {
    #[link(name = "shlwapi")]
    extern "system" {
        fn AssocQueryStringW(flags: u32, what: i32, of: *const u16, extra: *const u16, out: *mut u16, len: *mut u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut path, mut n) = ([0u16; 1024], 1024);
    // ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE. What comes back counts the zero at the end.
    let found = unsafe { AssocQueryStringW(0x1000, 2, wide("https").as_ptr(), wide("open").as_ptr(), path.as_mut_ptr(), &mut n) } == 0;
    let path = found.then(|| String::from_utf16_lossy(&path[..(n as usize).clamp(1, path.len()) - 1]))?;
    Some(app_name(Path::new(&path).file_stem()?.to_str()?, "")).filter(|name| crate::platform::is_browser(name))
}

/// The default handler, or the named browser's executable with the link.
pub fn open_url_os(url: &str, app: Option<&str>) -> Result<()> {
    let Some(app) = app else {
        let mut c = Command::new("rundll32.exe");
        c.args(["url.dll,FileProtocolHandler", url]);
        return quiet(c).then_some(()).ok_or_else(|| "The browser did not open the page".into());
    };
    let exe = browser_exe(app).ok_or("app not installed, or it cannot open links")?;
    let path = app_path(exe).ok_or("app not installed")?;
    Command::new(path).arg(url).spawn().map(|_| ()).map_err(err)
}

pub(super) fn open_behind(url: &str, app: Option<&str>) -> Result<()> {
    use ::windows::{core::PCWSTR, Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNOACTIVATE}};
    let executable = app.map(|a| {
        let exe = browser_exe(a).ok_or("app not installed, or it cannot open links")?;
        app_path(exe).ok_or("app not installed")
    }).transpose()?;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let address = wide(url);
    let file = executable.as_ref().map(|p| {
        use std::os::windows::ffi::OsStrExt;
        p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>()
    });
    let args = wide(&format!("\"{url}\""));
    let _turn = crate::engine::acting_lock::focus(false)?;
    let front = unsafe { GetForegroundWindow() };
    let pid = owner(front);
    if pid == 0 { return Err("Could not identify the front window.".into()); }
    let opened = unsafe {
        ShellExecuteW(None, PCWSTR::null(), PCWSTR(file.as_ref().unwrap_or(&address).as_ptr()),
            if file.is_some() { PCWSTR(args.as_ptr()) } else { PCWSTR::null() }, PCWSTR::null(), SW_SHOWNOACTIVATE)
    };
    if opened.0 as isize <= 32 { return Err("The browser did not open the page".into()); }
    let end = Instant::now() + Duration::from_millis(1200);
    let browser = app.map(str::to_owned).or_else(default_browser_os);
    while Instant::now() < end && !crate::ui::show::stopped() {
        let now = unsafe { GetForegroundWindow() };
        if now != front {
            let name = process(owner(now)).ok().and_then(|(_, p)| Some(app_name(p.file_stem()?.to_str()?, "")));
            if name.as_ref().zip(browser.as_ref()).is_none_or(|(a,b)| !a.eq_ignore_ascii_case(b)) { break; }
            if owner(front) != pid { return Err("The original window closed.".into()); }
            unsafe { SetForegroundWindow(front); }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if unsafe { GetForegroundWindow() } == front { Ok(()) }
    else { Err("The page was opened, but the original window could not be kept in front.".into()) }
}

/// Open a file, a folder or a page of the settings ("ms-settings:bluetooth").
pub(super) fn show(what: &str) -> Result<()> {
    Command::new("explorer.exe").arg(what).spawn().map(|_| ()).map_err(err)
}

pub fn open_folder_os(folder: &str) -> Result<()> {
    let path = crate::platform::folder_path(folder).filter(|p| p.is_dir()).ok_or("Folder not found")?;
    Command::new("explorer.exe").arg(path).spawn().map(|_| ()).map_err(err)
}

/// Windows' own programs, which have no shortcut in the Start Menu.
const OWN: [&str; 12] = ["notepad", "calc", "mspaint", "wordpad", "explorer", "taskmgr", "regedit", "control", "snippingtool", "wt", "cmd", "powershell"];

/// Is an app installed under this very name, or the short one everybody uses for it? A window
/// title that contains the word, or some tool on the PATH, is no such app.
pub fn has_app(name: &str) -> bool {
    let name = name.trim();
    let names: Vec<String> = shortcuts().into_iter().map(|s| s.0).collect();
    !bad(name) && match exactly(name, &names) {
        Pick::One(_) => true,
        Pick::None => OWN.contains(&name.to_lowercase().as_str()) || app_path(&format!("{name}.exe")).is_some()
            || matches!(exactly(name, &store_apps(false).into_iter().map(|a| a.0).collect::<Vec<_>>()), Pick::One(_)),
        Pick::Ties(_) => false,
    }
}
