use super::*;
use crate::platform::{exactly, is_browser, pick_error, rank, titled, Pick};

fn safe(name: &str) -> bool {
    !name.is_empty() && name.len() < 80 && name.chars().all(|c| c.is_alphanumeric() || " .-_+".contains(c))
}

struct Entry {
    id: String,
    path: std::path::PathBuf,
    name: String,
    generic: String,
    exec: String,
    /// It runs in a terminal window.
    terminal: bool,
    /// It is opened by a message on the session bus.
    over_bus: bool,
}

fn entries() -> Vec<Entry> {
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = [format!("{home}/.local/share/applications"), "/usr/share/applications".into(), "/var/lib/flatpak/exports/share/applications".into(), "/var/lib/snapd/desktop/applications".into()];
    let mut out = vec![];
    for dir in dirs {
        let Ok(files) = std::fs::read_dir(&dir) else { continue };
        for f in files.flatten() {
            let file = f.file_name().to_string_lossy().to_string();
            let Some(id) = file.strip_suffix(".desktop") else { continue };
            let Ok(text) = std::fs::read_to_string(f.path()) else { continue };
            let field = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).unwrap_or_default().trim().to_owned();
            if field("NoDisplay=") == "true" || field("Hidden=") == "true" {
                continue;
            }
            let exec = field("Exec=").split_whitespace().next().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_owned();
            out.push(Entry { id: id.to_owned(), path: f.path(), name: field("Name="), generic: field("GenericName="), exec, terminal: field("Terminal=") == "true", over_bus: field("DBusActivatable=") == "true" });
        }
    }
    // Several can be a "Text Editor": the one with a window of its own is meant.
    out.sort_by_key(|e| e.terminal);
    out
}

/// Match Name, then GenericName, then the executable name.
fn pick(want: &str, list: &[Entry], how: fn(&str, &[String]) -> Pick) -> Pick {
    let by = |f: &dyn Fn(&Entry) -> &str| {
        let mut keys: Vec<String> = list.iter().map(|e| f(e).to_owned()).filter(|k| !k.is_empty()).collect();
        keys.sort();
        keys.dedup();
        how(want, &keys)
    };
    match by(&|e| &e.name) {
        Pick::None => match by(&|e| &e.generic) {
            Pick::None => by(&|e| &e.exec),
            p => p,
        },
        p => p,
    }
}

fn entry<'a>(list: &'a [Entry], key: &str) -> Option<&'a Entry> {
    let k = key.to_lowercase();
    // Its own name comes before what kind of app another one is.
    [(|e: &Entry| &e.name) as fn(&Entry) -> &String, |e| &e.generic, |e| &e.exec].iter().find_map(|f| list.iter().find(|e| f(e).to_lowercase() == k))
}

#[test]
fn the_app_with_this_name_comes_before_one_of_this_kind() {
    let app = |id: &str, name: &str, generic: &str| Entry { id: id.into(), path: Default::default(), name: name.into(), generic: generic.into(), exec: id.into(), terminal: false, over_bus: false };
    let list = [app("vim", "Vim", "Text Editor"), app("gnome-text-editor", "Text Editor", "Text Editor"), app("firefox", "Firefox", "Web Browser")];
    for (said, id) in [("Text Editor", "gnome-text-editor"), ("vim", "vim"), ("web browser", "firefox")] { assert_eq!(entry(&list, said).map(|e| e.id.as_str()), Some(id)); }
}

/// Is a window open that says it is this program's?
fn running(name: &str) -> bool {
    connect().is_ok_and(|bus| window(&bus, |a, t, _| !is_browser(a) && (a.eq_ignore_ascii_case(name.trim()) || titled(t, name))).is_ok_and(|w| w.is_some()))
}

/// The display name of the one installed app a name means.
pub fn resolve_name(name: &str) -> Result<String> {
    if !safe(name.trim()) {
        return Err("That app name has characters Openfall will not launch".into());
    }
    let list = entries();
    let found = match pick(name, &list, exactly) {
        Pick::None => pick(name, &list, rank),
        exact => exact,
    };
    match found {
        Pick::One(k) => Ok(entry(&list, &k).map(|e| if e.name.is_empty() { k.clone() } else { e.name.clone() }).unwrap_or(k)),
        // Not installed the usual way, but there: a game out of its launcher's folder.
        Pick::None if running(name) => Ok(name.trim().to_owned()),
        other => Err(pick_error(name.trim(), other, &list.iter().map(|e| e.name.clone()).collect::<Vec<_>>())),
    }
}

/// The other names under which an installed app may be on the accessibility bus, in small letters.
pub(super) fn also_called(name: &str) -> Vec<String> {
    entry(&entries(), name).map(|e| other_names(&e.id, &e.exec)).unwrap_or_default()
}
/// What people call the app that says this name on the accessibility bus. Newer toolkits say the id
/// of the app there, and the rules for browsers and for risky keys know apps by their names.
pub(super) fn known_as(name: &str) -> Option<String> {
    let list = entries();
    let own = name.to_lowercase();
    if list.iter().any(|e| e.name.to_lowercase() == own) { return None; }
    list.into_iter().find(|e| !e.name.is_empty() && other_names(&e.id, &e.exec).contains(&own)).map(|e| e.name)
}

fn desktop_id(name: &str) -> Option<String> {
    let list = entries();
    entry(&list, name).map(|e| e.id.clone())
}
fn quiet(c: &mut Command) -> bool {
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}
pub(super) fn launch(name: &str) -> Result<()> {
    if !safe(name) {
        return Err("That app name has characters Openfall will not launch".into());
    }
    if let Some(e) = entry(&entries(), name) {
        let list = crate::keep_out::rules();
        list.app(&e.name)?;
        if !e.exec.is_empty() { list.app(&e.exec)?; }
        // One takes the id, the other only the file.
        // The app gets the keyboard only with the word that it was asked for.
        if let Some(ticket) = super::x11::starting(&e.path) {
            if e.over_bus && awake(&e.id, &ticket) || !e.over_bus && quiet(ticketed(Command::new("gio").arg("launch").arg(&e.path), &ticket)) { return Ok(()); }
        }
        if quiet(Command::new("gtk-launch").arg(&e.id)) || quiet(Command::new("gio").arg("launch").arg(&e.path)) {
            return Ok(());
        }
    }
    let bin = name.to_lowercase().replace(' ', "-");
    crate::keep_out::rules().app(&bin)?;
    if in_path(&bin) && quiet(&mut Command::new(&bin)) {
        return Ok(());
    }
    Err(format!("No app called {name:?} is installed"))
}
fn ticketed<'a>(cmd: &'a mut Command, ticket: &str) -> &'a mut Command { cmd.env("DESKTOP_STARTUP_ID", ticket).env("XDG_ACTIVATION_TOKEN", ticket) }
/// Some apps are opened by a message, and then nothing of our surroundings reaches them.
fn awake(id: &str, ticket: &str) -> bool {
    let name = id.trim_end_matches(".desktop");
    let path = format!("/{}", name.replace('.', "/").replace('-', "_"));
    Command::new("gdbus").args(["call", "--session", "--timeout", "5", "--dest", name, "--object-path", &path, "--method", "org.freedesktop.Application.Activate"])
        .arg(format!("{{'activation-token': <'{ticket}'>, 'desktop-startup-id': <'{ticket}'>}}"))
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}
fn in_path(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

/// The browser links open in, by app name.
pub fn default_browser_os() -> Option<String> {
    let out = Command::new("xdg-settings").args(["get", "default-web-browser"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let id = String::from_utf8(out.stdout).ok()?;
    let id = id.trim().trim_end_matches(".desktop");
    entries().iter().find(|e| e.id.trim_end_matches(".desktop") == id).map(|e| e.name.clone()).filter(|n| !n.is_empty())
}

/// `xdg-open url`, or the named browser's launcher with the url.
pub fn open_url_os(url: &str, app: Option<&str>) -> Result<()> { launch_url(url, app, false) }
pub(super) fn open_url_without_activation(url: &str, app: Option<&str>) -> Result<()> { launch_url(url, app, true) }

fn launch_url(url: &str, app: Option<&str>, behind: bool) -> Result<()> {
    let ticket = if behind { None } else { opener(app).and_then(|p| super::x11::starting(&p)) };
    let launcher = |name| {
        let mut cmd = Command::new(name);
        match (behind, &ticket) {
            (false, Some(ticket)) => { ticketed(&mut cmd, ticket); }
            _ => { cmd.env_remove("DESKTOP_STARTUP_ID").env_remove("XDG_ACTIVATION_TOKEN"); }
        }
        cmd
    };
    let Some(app) = app else {
        return quiet(launcher("xdg-open").arg(url)).then_some(()).ok_or_else(|| "The browser did not open the page".into());
    };
    let name = resolve_name(app)?;
    let id = desktop_id(&name).ok_or("app not installed")?;
    let ok = launcher("gtk-launch").arg(id).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status().is_ok_and(|s| s.success());
    ok.then_some(()).ok_or_else(|| format!("{name} did not open the page"))
}

/// The desktop file of the app with this name, or of the usual browser.
fn opener(app: Option<&str>) -> Option<std::path::PathBuf> {
    let name = match app { Some(app) => resolve_name(app).ok()?, None => default_browser_os()? };
    entry(&entries(), &name).map(|e| e.path.clone())
}
/// `xdg-open` for a file or a folder. What opens it comes to the front.
fn open_path(what: &std::ffi::OsStr) -> bool {
    let ask = |args: &[&std::ffi::OsStr]| {
        let out = Command::new("xdg-mime").arg("query").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        String::from_utf8(out.stdout).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
    };
    let ticket = std::path::Path::new(what).exists().then(|| {
        let kind = if std::path::Path::new(what).is_dir() { "inode/directory".into() } else { ask(&["filetype".as_ref(), what])? };
        let id = ask(&["default".as_ref(), kind.as_ref()])?;
        entries().into_iter().find(|e| e.path.file_name().is_some_and(|f| f == id.as_str())).and_then(|e| super::x11::starting(&e.path))
    }).flatten();
    let mut cmd = Command::new("xdg-open");
    if let Some(ticket) = &ticket { ticketed(&mut cmd, ticket); }
    quiet(cmd.arg(what))
}

/// Open a file, a folder or a page of the settings ("gnome-control-center wifi").
pub(super) fn show(what: &str) -> Result<()> {
    if let Some(page) = what.strip_prefix("gnome-control-center ") {
        return Command::new("gnome-control-center").arg(page).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ())
            .map_err(|_| "The settings of this system cannot be opened from here".into());
    }
    open_path(what.as_ref()).then_some(()).ok_or_else(|| "Nothing on this computer opened it".into())
}

pub fn open_folder_os(folder: &str) -> Result<()> {
    let path = crate::platform::folder_path(folder).filter(|p| p.is_dir()).ok_or("Folder not found")?;
    open_path(path.as_os_str()).then_some(()).ok_or_else(|| "The folder did not open".into())
}

/// Is an app installed under this very name, or the short one everybody uses for it? What kind
/// of app it is ("web browser") does not count: several can be of that kind.
pub fn has_app(name: &str) -> bool {
    let list = entries();
    let names: Vec<String> = list.iter().map(|e| e.name.clone()).collect();
    // A launcher that several apps share ("flatpak") is none of them.
    let own = |e: &&Entry| list.iter().all(|o| o.exec != e.exec || o.name == e.name);
    let programs: Vec<String> = list.iter().filter(own).map(|e| e.exec.clone()).collect();
    safe(name.trim()) && [names, programs].iter().any(|all| matches!(exactly(name, all), Pick::One(_)))
}
