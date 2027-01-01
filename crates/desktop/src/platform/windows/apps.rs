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
    find(name, true).is_some()
}

/// Apps without a shortcut file, with their ids: Settings, Paint, Photos and all that comes from the
/// Store. The shell's own folder of apps is read directly, in a few hundredths of a second.
pub(crate) fn know_apps() { store_apps(); }
fn store_apps() -> Vec<(String, String)> {
    static KNOWN: Mutex<Option<(Instant, Vec<(String, String)>)>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if !known.as_ref().is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(150)) {
        // A thread of its own: how this one talks to the shell is not ours to choose.
        let found = std::thread::spawn(|| unsafe { in_apps_folder() }.unwrap_or_default()).join().unwrap_or_default();
        // A list that did not come is asked for again the next time.
        if !found.is_empty() { *known = Some((Instant::now(), found)); }
    }
    known.as_ref().map(|(_, apps)| apps.clone()).unwrap_or_default()
}

unsafe fn in_apps_folder() -> ::windows::core::Result<Vec<(String, String)>> {
    use ::windows::Win32::{System::Com::*, UI::Shell::*};
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let read = || -> ::windows::core::Result<Vec<(String, String)>> {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let said = |item: &IShellItem, how| -> Option<String> {
            let text = item.GetDisplayName(how).ok()?;
            let own = text.to_string().ok();
            CoTaskMemFree(Some(text.0 as *const _));
            own.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
        };
        let mut out = vec![];
        loop {
            let (mut next, mut got) = ([None], 0);
            if items.Next(&mut next, Some(&mut got)).is_err() || got == 0 { break; }
            if let Some(item) = &next[0] {
                if let (Some(name), Some(id)) = (said(item, SIGDN_NORMALDISPLAY), said(item, SIGDN_PARENTRELATIVEPARSING)) { out.push((name, id)); }
            }
        }
        Ok(out)
    };
    let out = read();
    CoUninitialize();
    out
}

/// The program App Paths has for an executable.
fn recorded(exe: &str) -> Option<PathBuf> {
    use ::windows::{core::PCWSTR, Win32::System::Registry::*};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = wide(&format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}"));
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|hive| {
        let (mut text, mut size) = ([0u16; 1024], 2048u32);
        // Places like %SystemRoot% in it come back filled in.
        unsafe { RegGetValueW(hive, PCWSTR(key.as_ptr()), PCWSTR::null(), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
        let text = String::from_utf16_lossy(&text[..text.iter().position(|c| *c == 0)?]);
        Some(PathBuf::from(text.trim().trim_matches('"'))).filter(|p| !p.as_os_str().is_empty())
    })
}

/// Registered under App Paths (chrome, msedge, notepad, winword, ...) or on PATH.
fn registered(name: &str) -> bool {
    let exe = if name.to_lowercase().ends_with(".exe") { name.to_owned() } else { format!("{name}.exe") };
    recorded(&exe).is_some() || std::env::var_os("PATH").is_some_and(|all| std::env::split_paths(&all).any(|dir| dir.join(&exe).is_file()))
}

/// Start a program, or open what it is registered for, through the shell.
fn started(name: &str) -> bool {
    use ::windows::{core::PCWSTR, Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}};
    let file = name.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { ShellExecuteW(None, PCWSTR::null(), PCWSTR(file.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) }.0 as isize > 32
}

/// What people call the programs that come with Windows, and systems before it. An app of that very name goes first.
pub(super) fn usual(name: &str) -> &str {
    let own = match name.trim().to_lowercase().as_str() {
        "text editor" | "plain text editor" | "editor" => "Notepad",
        "file manager" | "files" | "explorer" | "windows explorer" | "my files" => "File Explorer",
        "system settings" | "windows settings" | "pc settings" | "computer settings" | "system preferences" => "Settings",
        "windows terminal" | "console" => "Terminal",
        "command line" | "cmd" => "Command Prompt",
        "activity monitor" | "system monitor" => "Task Manager",
        "screenshot tool" => "Snipping Tool",
        "app store" | "windows store" => "Microsoft Store",
        _ => return name,
    };
    if shortcuts().iter().any(|s| s.0.eq_ignore_ascii_case(name.trim())) { name } else { own }
}

/// The one app a name means: a running window, a Start Menu shortcut, or a registered program.
pub fn resolve_name(name: &str) -> Result<String> {
    let name = usual(name).trim();
    if bad(name) {
        return Err("That app name has characters Openfall will not pass to Windows".into());
    }
    let names: Vec<String> = shortcuts().into_iter().map(|s| s.0).collect();
    match rank(name, &names) {
        Pick::One(n) => Ok(n),
        Pick::None if running(name) || registered(name) => Ok(name.to_owned()),
        Pick::None => {
            let store: Vec<String> = store_apps().into_iter().map(|a| a.0).collect();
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
    let name = usual(name);
    crate::keep_out::rules().app(name)?;
    if bad(name) {
        return Err("That app name has characters Openfall will not pass to Windows".into());
    }
    if let Some((_, path)) = shortcuts().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return started(&path.to_string_lossy()).then_some(()).ok_or_else(|| format!("Windows could not open {name}"));
    }
    if registered(name) && started(name) {
        return Ok(());
    }
    if let Some((_, id)) = store_apps().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return started(&format!(r"shell:AppsFolder\{id}")).then_some(()).ok_or_else(|| format!("Windows could not open {name}"));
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
fn app_path(exe: &str) -> Option<PathBuf> { recorded(exe).filter(|p| p.is_file()) }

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
            bring(front);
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
    let name = usual(name).trim();
    let names: Vec<String> = shortcuts().into_iter().map(|s| s.0).collect();
    !bad(name) && match exactly(name, &names) {
        Pick::One(_) => true,
        Pick::None => OWN.contains(&name.to_lowercase().as_str()) || app_path(&format!("{name}.exe")).is_some()
            || matches!(exactly(name, &store_apps().into_iter().map(|a| a.0).collect::<Vec<_>>()), Pick::One(_)),
        Pick::Ties(_) => false,
    }
}
