use super::*;
use crate::platform::{exactly, is_browser, pick_error, rank, titled, Pick};

fn quiet(c: &mut Command) -> Result<()> {
    let ok = c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map_err(|e| e.to_string())?;
    ok.success().then_some(()).ok_or_else(|| "The open command failed".to_string())
}

/// Is an app installed under this very name, or the short one everybody uses for it?
pub fn has_app(name: &str) -> bool {
    if running(name, false).is_some() { return true; }
    match exactly(name, &installed()) {
        Pick::One(_) => true,
        Pick::None => !name.trim().is_empty() && exact_app(name.trim()),
        Pick::Ties(_) => false,
    }
}

/// People say "chrome" or "vs code"; macOS wants "Google Chrome" or "Visual Studio Code".
pub fn resolve_app(name: &str) -> Option<String> {
    resolve_name(name).ok()
}

/// The one installed app a name means; ties and misses are errors the model can act on.
pub fn resolve_name(name: &str) -> Result<String> {
    let name = name.trim();
    // A game that is open already is what is meant, not the launcher that has its name.
    if running(name, false).is_some() { return Ok(name.to_string()); }
    match rank(name, &installed()) {
        Pick::One(n) => Ok(n),
        // Installed somewhere unusual: let LaunchServices find it by exact name.
        Pick::None if !name.is_empty() && (exact_app(name) || running(name, true).is_some()) => Ok(name.to_string()),
        other => Err(pick_error(name, other, &apps_in(&own_folders()))),
    }
}

/// Is this program an app in one of the folders for apps? A game that its launcher started is
/// often none: it goes by the name "java", or lies among the launcher's own files.
fn usual(path: &std::path::Path) -> bool {
    path.starts_with("/System") || own_folders().iter().any(|d| path.starts_with(d))
}
/// The program that is open under this name, and what the system calls it. With `any` also one whose
/// app is in the usual folders, by the name of its app or the title of its window.
pub(super) fn running(name: &str, any: bool) -> Option<(i32, String)> {
    let mut pids: Vec<(i32, bool)> = vec![];
    let all: Vec<Win> = windows_of(16).into_iter()
        .filter(|w| w.layer == 0 && w.rect[2] > 1. && w.rect[3] > 1. && !is_openfall(&w.name) && !is_browser(&w.name))
        .filter(|w| {
            let known = pids.iter().find(|(pid, _)| *pid == w.pid).map(|(_, ok)| *ok);
            known.unwrap_or_else(|| {
                let ok = any || proc_info(w.pid).is_ok_and(|(_, path)| !usual(&path));
                pids.push((w.pid, ok));
                ok
            })
        }).collect();
    if any {
        let names: Vec<String> = all.iter().map(|w| w.name.clone()).collect();
        if let Pick::One(n) = rank(name, &names) { return all.iter().find(|w| w.name == n).map(|w| (w.pid, w.name.clone())); }
    }
    all.iter().find(|w| titled(&w.title, name)).map(|w| (w.pid, w.name.clone())).or_else(|| {
        // Without that right the program itself has to say what its windows are called.
        let mut asked: Vec<i32> = all.iter().filter(|w| !w.title.is_empty()).map(|w| w.pid).collect();
        all.iter().filter(|w| w.rect[2] > 160. && w.rect[3] > 100. && !asked.contains(&w.pid) && { asked.push(w.pid); true })
            .find(|w| titles(w.pid).iter().any(|t| titled(t, name))).map(|w| (w.pid, w.name.clone()))
    })
}
/// The titles of a program's windows, as it says itself. On another desktop only its main one is told.
fn titles(pid: i32) -> Vec<String> {
    let Some(app) = Element::app(pid) else { return vec![] };
    unsafe { AXUIElementSetMessagingTimeout(app.raw(), 0.15) };
    let all = app.get("AXWindows").and_then(|v| v.downcast_into::<CFArray>())
        .map(|l| l.iter().filter_map(|v| Element::from(unsafe { CFType::wrap_under_get_rule(*v) })).collect::<Vec<_>>()).unwrap_or_default();
    all.into_iter().chain(["AXMainWindow", "AXFocusedWindow"].iter().filter_map(|k| app.get(k).and_then(Element::from)))
        .filter_map(|w| w.string("AXTitle")).filter(|t| !t.trim().is_empty()).collect()
}
/// Another app that came to the front without the person doing it: what a step opened, like the
/// game that a launcher starts. By the name that opens it, and whether it was only started since
/// then, while nobody touched the keys or the buttons of the mouse.
pub(super) fn came_up(ours: i32, since: std::time::SystemTime) -> Option<(String, bool)> {
    let pid = frontmost().filter(|p| *p != ours)?;
    let win = window_list().into_iter().find(|w| w.pid == pid && w.layer == 0 && w.rect[2] > 100. && w.rect[3] > 100. && !is_openfall(&w.name))?;
    let (started, path) = proc_info(pid).ok()?;
    // Questions of the system itself, such as for a password, are never gone into.
    if path.starts_with("/System/Library") || path.starts_with("/usr") { return None; }
    let age = micros(std::time::SystemTime::now()).saturating_sub(started) as f64 / 1e6;
    let idle = untouched();
    let new = started >= micros(since) && idle > age + 1.5;
    if !new && idle < 3. || excluded().contains(&pid) { return None; }
    if usual(&path) { return Some((win.name, new)); }
    // One without an app of its own is known by its window alone.
    let title = if win.title.is_empty() { titles(pid).into_iter().next().unwrap_or_default() } else { win.title };
    Some((if title.trim().is_empty() { win.name } else { title.trim().to_string() }, new))
}

fn micros(t: std::time::SystemTime) -> u64 { t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64) }
/// Seconds since the person last pressed a key or a button of the mouse.
fn untouched() -> f64 {
    [1, 3, 10].into_iter().map(|kind| unsafe { CGEventSourceSecondsSinceLastEventType(1, kind) }).filter(|s| s.is_finite() && *s >= 0.).fold(f64::MAX, f64::min)
}
/// Close a program that was started only since then and that nobody has touched: it is asked to quit,
/// as its own menu does it.
pub(super) fn leave(pid: i32, since: std::time::SystemTime) -> bool {
    let Ok((started, _)) = proc_info(pid) else { return false };
    let age = micros(std::time::SystemTime::now()).saturating_sub(started) as f64 / 1e6;
    started >= micros(since) && untouched() > age && quit(pid)
}
/// The programs that are open, each with the name of the app it is: by the file it runs, so that one
/// without a window counts as well, and none that only helps another one. Not the desktop itself.
fn open_apps() -> Vec<(i32, String)> {
    let mut pids = vec![0i32; 8192];
    // SAFETY: the size is that of the buffer; what is not filled stays 0.
    let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * 4) as i32) };
    pids.truncate(n.max(0) as usize);
    pids.into_iter().filter(|pid| *pid > 0).filter_map(|pid| {
        let (_, path) = proc_info(pid).ok()?;
        let (app, program) = path.to_str()?.split_once(".app/Contents/MacOS/")?;
        let (_, name) = app.rsplit_once('/')?;
        let ours = is_openfall(name) || app.starts_with("/System/Library/CoreServices/");
        (!program.contains('/') && !app.contains(".app/") && !ours).then(|| (pid, name.to_owned()))
    }).collect()
}
/// The one that goes by this very name. None when there are two of it: which one is meant has to be seen.
/// A program that only lies in the same folder, as a browser's crash reporter does, is no app to the system.
pub(super) fn open_now(name: &str) -> Option<(i32, String)> {
    let want = name.trim().to_lowercase();
    let mut all = open_apps().into_iter().filter(|(pid, n)| n.to_lowercase() == want && as_app(*pid, false));
    let one = all.next()?;
    all.next().is_none().then_some(one)
}
/// Ask a program to quit and wait for it. Whether it is gone.
pub(super) fn end(pid: i32, within: Duration, stop: &dyn Fn() -> bool) -> Result<bool> {
    if !quit(pid) { return Err("It did not take that".into()); }
    let begun = Instant::now();
    while begun.elapsed() < within && !stop() {
        if proc_info(pid).is_err() { return Ok(true); }
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(proc_info(pid).is_err())
}
fn quit(pid: i32) -> bool { as_app(pid, true) }
/// Is this program an app to the system? With `quit` it is asked to end: did it take that?
fn as_app(pid: i32, quit: bool) -> bool {
    use std::ffi::{c_char, c_void};
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }
    // SAFETY: the types are those of the two methods; the library is loaded only here, where it is
    // needed, and stays loaded. A program that is gone gives null.
    unsafe {
        if libc::dlopen(c"/System/Library/Frameworks/AppKit.framework/AppKit".as_ptr(), libc::RTLD_LAZY).is_null() { return false; }
        let class = objc_getClass(c"NSRunningApplication".as_ptr());
        if class.is_null() { return false; }
        let find: extern "C" fn(*mut c_void, *mut c_void, i32) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let app = find(class, sel_registerName(c"runningApplicationWithProcessIdentifier:".as_ptr()), pid);
        if app.is_null() || !quit { return !app.is_null(); }
        let end: extern "C" fn(*mut c_void, *mut c_void) -> bool = std::mem::transmute(objc_msgSend as *const ());
        end(app, sel_registerName(c"terminate".as_ptr()))
    }
}

fn exact_app(name: &str) -> bool {
    quiet(Command::new("/usr/bin/open").args(["-Ra", name])).is_ok()
}

/// Where the apps are that a person put there.
fn own_folders() -> Vec<std::path::PathBuf> {
    std::iter::once("/Applications".into()).chain(std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join("Applications"))).collect()
}
/// App names in the usual folders, one folder level deep.
fn installed() -> Vec<String> {
    let system = ["/System/Applications", "/System/Applications/Utilities", "/System/Cryptexes/App/System/Applications"];
    apps_in(&own_folders().into_iter().chain(system.map(std::path::PathBuf::from)).collect::<Vec<_>>())
}
fn apps_in(dirs: &[std::path::PathBuf]) -> Vec<String> {
    let mut names = vec![];
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for e in entries.flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if let Some(app) = file.strip_suffix(".app") {
                names.push(app.to_owned());
            } else if e.path().is_dir() {
                let inner = std::fs::read_dir(e.path()).into_iter().flatten().flatten();
                names.extend(inner.filter_map(|i| i.file_name().to_string_lossy().strip_suffix(".app").map(str::to_owned)));
            }
        }
    }
    names
}

#[cfg(test)]
pub(super) fn best_app(lower: &str, names: &[String]) -> Option<String> {
    match rank(lower, names) {
        Pick::One(n) => Some(n),
        _ => None,
    }
}

/// The app that a file or folder opens in, by its name.
pub(super) fn app_for(path: &std::path::Path) -> Option<String> {
    opener(core_foundation::url::CFURL::from_path(path, path.is_dir())?)
}
/// The browser macOS opens links in, by app name.
pub fn default_browser_os() -> Option<String> {
    use core_foundation::{base::{kCFAllocatorDefault, TCFType}, string::CFString, url::{CFURL, CFURLCreateWithString}};
    let text = CFString::new("https://example.org/");
    // SAFETY: a valid string and no base address; a non-null result is owned here.
    opener(unsafe {
        let link = CFURLCreateWithString(kCFAllocatorDefault, text.as_concrete_TypeRef(), std::ptr::null());
        if link.is_null() { return None; }
        CFURL::wrap_under_create_rule(link)
    })
}
fn opener(link: core_foundation::url::CFURL) -> Option<String> {
    use core_foundation::{base::TCFType, url::{CFURL, CFURLRef}};
    #[link(name = "CoreServices", kind = "framework")]
    extern "C" {
        fn LSCopyDefaultApplicationURLForURL(url: CFURLRef, roles: u32, error: *mut *const std::ffi::c_void) -> CFURLRef;
    }
    // SAFETY: `link` lives through the call; a non-null result is owned here.
    let app = unsafe {
        let app = LSCopyDefaultApplicationURLForURL(link.as_concrete_TypeRef(), u32::MAX, std::ptr::null_mut());
        if app.is_null() { return None; }
        CFURL::wrap_under_create_rule(app)
    };
    Some(app.to_path()?.file_stem()?.to_string_lossy().into_owned())
}

/// `open [-a App] url`. A named browser that is not installed is an error, never another browser.
pub fn open_url_os(url: &str, app: Option<&str>) -> Result<()> {
    let mut c = Command::new("/usr/bin/open");
    if let Some(a) = app {
        c.args(["-a", &resolve_name(a)?]);
    }
    quiet(c.arg(url)).map_err(|_| "The browser did not open the page".to_string())
}

/// The same, with the browser left where it is: what is in front stays there.
pub(super) fn open_behind(url: &str, app: Option<&str>) -> Result<()> {
    let mut c = Command::new("/usr/bin/open");
    c.arg("-g");
    if let Some(a) = app { c.args(["-a", &resolve_name(a)?]); }
    let front = super::frontmost();
    quiet(c.arg(url)).map_err(|_| "The browser did not open the page".to_string())?;
    // Some browsers come forward by themselves with a new page: what was in front goes back there.
    let (began, mut back) = (std::time::Instant::now(), 0);
    while let Some(pid) = front.filter(|_| back < 3 && began.elapsed() < Duration::from_millis(1200)) {
        if super::frontmost() != Some(pid) { super::activate_pid(pid); back += 1; }
        std::thread::sleep(Duration::from_millis(60));
    }
    Ok(())
}

/// Open a file, a folder or a page of the settings with what macOS has for it.
pub(super) fn show(what: &str) -> Result<()> {
    quiet(Command::new("/usr/bin/open").arg(what)).map_err(|_| "Nothing on this Mac opened it".to_string())
}

pub fn open_folder_os(folder: &str) -> Result<()> {
    let path = crate::platform::folder_path(folder).filter(|p| p.is_dir()).ok_or("Folder not found")?;
    quiet(Command::new("/usr/bin/open").arg(path)).map_err(|_| "The folder did not open".to_string())
}

#[test]
fn the_default_browser_is_a_browser() {
    // A machine without one (a bare CI image) gives none, never a wrong name.
    if let Some(name) = default_browser_os() { assert!(!name.is_empty() && !name.contains('/'), "{name}"); eprintln!("default browser: {name}"); }
}

/// What a name means on this Mac now. Run by hand: NAME=... cargo test what_a_name_means -- --ignored --nocapture
#[test]
#[ignore = "looks at the real system"]
fn what_a_name_means() {
    let name = std::env::var("NAME").unwrap_or_default();
    // The first question to the system in a process takes longer than all that follow.
    let t = Instant::now();
    println!("{} windows after {:?}; the front app after {:?} and again after {:?}", windows_of(16).len(), t.elapsed(), { frontmost(); t.elapsed() }, { frontmost(); t.elapsed() });
    for _ in 0..2 {
        let t = Instant::now();
        let there = running(&name, false).map(|(_, owner)| owner);
        println!("open, and no app of the usual folders: {there:?} after {:?}", t.elapsed());
    }
    let t = Instant::now();
    println!("open at all: {:?} after {:?}", running(&name, true).map(|(_, owner)| owner), t.elapsed());
    let t = Instant::now();
    println!("means: {:?} after {:?}", resolve_name(&name).map_err(|e| e.len()), t.elapsed());
    let t = Instant::now();
    println!("one that can be quit: {} after {:?}, of {} that are open", open_now(&name).is_some(), t.elapsed(), open_apps().len());
}

/// Opens Chess behind the other windows and quits it again, for real. Only with nobody at the Mac.
/// Run by hand: cargo test a_program_begun_by_mistake -- --ignored --nocapture
#[test]
#[ignore = "opens and quits an app"]
fn a_program_begun_by_mistake_is_quit() {
    let pids = || quiet_pids("Chess");
    assert!(pids().is_empty(), "Chess is open already: left alone");
    let since = std::time::SystemTime::now();
    quiet(Command::new("/usr/bin/open").args(["-g", "-a", "Chess"])).unwrap();
    let begun = Instant::now();
    while pids().is_empty() && begun.elapsed().as_secs() < 10 { std::thread::sleep(Duration::from_millis(50)); }
    let pid = *pids().first().expect("Chess did not open");
    std::thread::sleep(Duration::from_millis(1500));
    // One that was there before the task began is never closed.
    assert!(!leave(pid, std::time::SystemTime::now()) && pids() == [pid]);
    let asked = Instant::now();
    assert!(leave(pid, since), "not asked to quit");
    while !pids().is_empty() && asked.elapsed().as_secs() < 10 { std::thread::sleep(Duration::from_millis(50)); }
    println!("gone after {:?}", asked.elapsed());
    assert!(pids().is_empty(), "still there");
}
/// Opens the calculator behind the other windows and quits it by its name, for real. Only with nobody at
/// the Mac. Run by hand: cargo test an_app_is_quit_by_its_name -- --ignored --nocapture
#[test]
#[ignore = "opens and quits an app"]
fn an_app_is_quit_by_its_name() {
    let name = "Calculator";
    assert!(open_now(name).is_none() && quiet_pids(name).is_empty(), "{name} is open already: left alone");
    quiet(Command::new("/usr/bin/open").args(["-g", "-a", name])).unwrap();
    let begun = Instant::now();
    while open_now(name).is_none() && begun.elapsed().as_secs() < 10 { std::thread::sleep(Duration::from_millis(50)); }
    let (pid, called) = open_now("calculator").expect("it did not open");
    assert_eq!((called.as_str(), quiet_pids(name)), (name, vec![pid]));
    std::thread::sleep(Duration::from_millis(1500));
    let asked = Instant::now();
    assert!(end(pid, Duration::from_millis(2000), &|| false).unwrap(), "still there after {:?}", asked.elapsed());
    println!("gone after {:?}", asked.elapsed());
    assert!(open_now(name).is_none() && quiet_pids(name).is_empty());
}
#[cfg(test)]
fn quiet_pids(name: &str) -> Vec<i32> {
    let out = Command::new("/usr/bin/pgrep").args(["-x", name]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    out.split_whitespace().filter_map(|p| p.parse().ok()).collect()
}
