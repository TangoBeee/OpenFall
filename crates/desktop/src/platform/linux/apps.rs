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
            out.push(Entry { id: id.to_owned(), path: f.path(), name: field("Name="), generic: field("GenericName="), exec });
        }
    }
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
    list.iter().find(|e| [&e.name, &e.generic, &e.exec].iter().any(|f| f.to_lowercase() == k))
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
    let launcher = |name| {
        let mut cmd = Command::new(name);
        if behind { cmd.env_remove("DESKTOP_STARTUP_ID").env_remove("XDG_ACTIVATION_TOKEN"); }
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

/// Open a file, a folder or a page of the settings ("gnome-control-center wifi").
pub(super) fn show(what: &str) -> Result<()> {
    if let Some(page) = what.strip_prefix("gnome-control-center ") {
        return Command::new("gnome-control-center").arg(page).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ())
            .map_err(|_| "The settings of this system cannot be opened from here".into());
    }
    quiet(Command::new("xdg-open").arg(what)).then_some(()).ok_or_else(|| "Nothing on this computer opened it".into())
}

pub fn open_folder_os(folder: &str) -> Result<()> {
    let path = crate::platform::folder_path(folder).filter(|p| p.is_dir()).ok_or("Folder not found")?;
    quiet(Command::new("xdg-open").arg(path)).then_some(()).ok_or_else(|| "The folder did not open".into())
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
