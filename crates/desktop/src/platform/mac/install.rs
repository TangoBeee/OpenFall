//! Putting an app that was downloaded where apps belong: what one does by dragging it to Applications. Nothing
//! runs on the way. macOS says first whether it knows who made it, and still asks the person at its first start.
use super::*;
use crate::platform::{command, files::Installed};
use std::{path::{Path, PathBuf}, process::Command};

const LONG: Duration = Duration::from_secs(300);

fn ran(program: &str, args: &[&std::ffi::OsStr], stop: &dyn Fn() -> bool) -> bool {
    command::run(Command::new(program).args(args), LONG, 20_000, stop).is_ok_and(|r| r.code == Some(0))
}
/// The one app in there. None when there are several, or none, as with an installer that asks things.
fn only_app(dir: &Path) -> Option<PathBuf> {
    let apps = |d: &Path| -> Vec<PathBuf> { std::fs::read_dir(d).into_iter().flatten().flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_dir())).map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "app")).collect() };
    match &apps(dir)[..] { [one] => Some(one.clone()), _ => None }
}

/// None: nothing was done, and it is to be opened as any file.
pub(super) fn install(file: &Path, into: &Path, stop: &dyn Fn() -> bool) -> Result<Option<Installed>> {
    let kind = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !matches!(kind.as_str(), "dmg" | "zip") { return Ok(None); }
    let room = std::env::temp_dir().join(format!("openfall-install-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())));
    std::fs::create_dir(&room).map_err(|e| format!("No room to unpack it: {e}"))?;
    let image = kind == "dmg";
    // One with a licence to agree to asks on the way. Nobody answers here, so it is left to the person.
    let there = if image { ran("/usr/bin/hdiutil", &["attach".as_ref(), "-nobrowse".as_ref(), "-readonly".as_ref(), "-noautoopen".as_ref(), "-mountpoint".as_ref(), room.as_os_str(), file.as_os_str()], stop) }
        else { ran("/usr/bin/ditto", &["-x".as_ref(), "-k".as_ref(), file.as_os_str(), room.as_os_str()], stop) };
    let done = if there { put(&room, file, into, stop) } else { Ok(None) };
    // Whatever came of it, nothing of ours stays.
    if image && there { let never = || false; if !ran("/usr/bin/hdiutil", &["detach".as_ref(), room.as_os_str()], &never) { ran("/usr/bin/hdiutil", &["detach".as_ref(), "-force".as_ref(), room.as_os_str()], &never); } let _ = std::fs::remove_dir(&room); }
    else if image { let _ = std::fs::remove_dir(&room); }
    else { let _ = std::fs::remove_dir_all(&room); }
    done
}

fn mark(of: &Path, stop: &dyn Fn() -> bool) -> Option<String> {
    command::run(Command::new("/usr/bin/xattr").args(["-p", "com.apple.quarantine"]).arg(of), Duration::from_secs(5), 2000, stop).ok().filter(|r| r.code == Some(0)).map(|r| String::from_utf8_lossy(&r.out).trim().to_string())
}
/// The mark that Finder sets on an app that the person moved to its place. Without it macOS starts the app from
/// a hidden folder each time, and what has to be in Applications, such as a camera of its own, does not work.
/// That it came from the internet stays noted, so macOS checks it and asks at the first start as ever.
fn settled(mark: &str) -> Option<String> {
    let (flags, rest) = mark.split_once(';')?;
    Some(format!("{:04x};{rest}", u32::from_str_radix(flags, 16).ok()? | 0x0100))
}
fn settle(app: &Path, from: Option<String>, stop: &dyn Fn() -> bool) -> bool {
    let Some(was) = from.or_else(|| mark(app, stop)) else { return true };
    let Some(now) = settled(&was) else { return false };
    mark(app, stop).as_ref() == Some(&now) || ran("/usr/bin/xattr", &["-w".as_ref(), "com.apple.quarantine".as_ref(), now.as_ref(), app.as_os_str()], stop)
}

/// macOS asks at the first start: "OBS" is an app downloaded from the internet, open it? They asked for this app
/// by name and it was checked, so that is answered with Open. True when it was. Any other window is left alone:
/// one that says the app is unsafe or damaged has no such button beside its name.
pub(super) fn let_in(app: &str) -> bool { answer(app, OPEN) }
const OPEN: &[&str] = &["Open", "Öffnen", "Ouvrir", "Abrir", "Apri", "Openen", "Öppna", "Åbn", "Åpne", "Avaa", "Otwórz", "Открыть", "Aç", "開く", "打开", "打開", "열기", "खोलें"];
fn answer(app: &str, with: &[&str]) -> bool { press("CoreServicesUIAgent", &|t| asks_to_open(app, t), with) }
/// Press one of these buttons in a window of this part of macOS whose texts are the ones meant.
fn press(owner: &str, meant: &dyn Fn(&[String]) -> bool, with: &[&str]) -> bool {
    let mut asked: Vec<i32> = windows_of(16).into_iter().filter(|w| w.name == owner).map(|w| w.pid).collect();
    asked.dedup();
    asked.into_iter().filter(|pid| proc_info(*pid).is_ok_and(|(_, path)| path.starts_with(&format!("/System/Library/CoreServices/{owner}.app/")))).any(|pid| {
        let Some(agent) = Element::app(pid) else { return false };
        agent.children().iter().any(|win| {
            let (mut texts, mut buttons, mut left) = (vec![], vec![], vec![win.clone()]);
            while let Some(e) = left.pop() {
                if texts.len() + buttons.len() > 60 { return false; }
                match e.string("AXRole").as_deref() {
                    Some("AXButton") => buttons.push((e.string("AXTitle").unwrap_or_default(), e)),
                    Some("AXStaticText") => texts.push(e.string("AXValue").unwrap_or_default()),
                    _ => left.extend(e.children()),
                }
            }
            meant(&texts) && buttons.iter().find(|(t, _)| with.contains(&t.as_str())).is_some_and(|(_, b)| b.act("AXPress") == 0)
        })
    })
}

/// While this lives, the question whether Openfall may use the Downloads, Desktop or Documents folder is
/// answered with Allow: the step that brings it up waits for that answer. For auto mode only.
pub(super) struct Folders(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl Folders {
    pub(super) fn new() -> Self {
        let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = over.clone();
        std::thread::spawn(move || while !seen.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
            press("UserNotificationCenter", &asks_for_folder, &["Allow", "OK"]);
        });
        Self(over)
    }
}
impl Drop for Folders { fn drop(&mut self) { self.0.store(true, std::sync::atomic::Ordering::Relaxed); } }
/// Openfall itself, and one of these three folders. Not another app, and not the camera, the microphone, the
/// screen, control of the computer, or anything else that macOS asks about.
fn asks_for_folder(texts: &[String]) -> bool {
    let all: Vec<&String> = texts.iter().filter(|t| t.contains("would like to")).collect();
    matches!(&all[..], [t] if ["Downloads", "Desktop", "Documents"].iter().any(|f| t.trim() == format!("“Openfall” would like to access files in your {f} folder.")))
}

/// Does this window ask about that very app? Its whole name stands there in quotation marks.
fn asks_to_open(app: &str, texts: &[String]) -> bool {
    let ends = |c: char| matches!(c, '“' | '”' | '„' | '"' | '«' | '»' | '「' | '」' | '\u{a0}' | '\u{202f}');
    texts.iter().any(|t| t.split(ends).skip(1).step_by(1).any(|part| part.trim().trim_end_matches(".app") == app) && t.contains(ends))
}

fn put(room: &Path, file: &Path, into: &Path, stop: &dyn Fn() -> bool) -> Result<Option<Installed>> {
    let Some(app) = only_app(room) else { return Ok(None) };
    let name = app.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let to = into.join(app.file_name().unwrap_or_default());
    if to.exists() {
        // Put there by a program that did not say so, it would still be started from elsewhere.
        settle(&to, None, stop);
        return Ok(Some(Installed { name, path: to, new: false }));
    }
    if !ran("/usr/sbin/spctl", &["--assess".as_ref(), "--type".as_ref(), "execute".as_ref(), app.as_os_str()], stop) {
        return Err(if stop() { "Stopped".into() } else { format!("Not installed: macOS does not know who made {name:?}, or it was changed on the way. Look for it on the site of its maker. If that is the one, only the person can let it in.") });
    }
    // Under another name until all of it is there.
    let part = into.join(format!(".openfall-{}-{name}.app", std::process::id()));
    let copied = ran("/usr/bin/ditto", &[app.as_os_str(), part.as_os_str()], stop);
    // Where it came from goes along with it, so macOS treats it like any download.
    let marked = settle(&part, mark(file, stop), stop);
    let moved = copied && marked && !stop() && !to.exists() && std::fs::rename(&part, &to).is_ok();
    if !moved {
        let _ = std::fs::remove_dir_all(&part);
        return if stop() { Err("Stopped".into()) } else { Ok(None) };
    }
    Ok(Some(Installed { name, path: to, new: true }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn room(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("openfall-test-install-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d }

    #[test]
    fn it_is_marked_as_put_in_its_place() {
        assert_eq!(settled("0081;6b2ee25a;Firefox;3955").as_deref(), Some("0181;6b2ee25a;Firefox;3955"));
        assert_eq!(settled("01c1;6b2ee25a;Firefox;").as_deref(), Some("01c1;6b2ee25a;Firefox;"));
        assert!(settled("nonsense").is_none());
        let about = |t: &str| asks_to_open("OBS", &["Downloaded today".into(), t.into()]);
        assert!(about("“OBS” is an app downloaded from the Internet. Are you sure you want to open it?") && about("„OBS“ ist eine aus dem Internet geladene App."));
        assert!(!about("“OBS Helper” is an app downloaded from the Internet.") && !about("OBS is an app") && !about("“Other” wants to open OBS"));
    }

    #[test]
    fn only_the_question_about_a_folder_is_answered() {
        let asks = |t: &str| asks_for_folder(&[t.to_string(), "So Openfall can find, open and sort the files you ask for.".into()]);
        for f in ["Downloads", "Desktop", "Documents"] { assert!(asks(&format!("“Openfall” would like to access files in your {f} folder.")), "{f}"); }
        for no in ["“OBS” would like to access files in your Downloads folder.", "“Openfall” would like to access the microphone.", "“Openfall” would like to access the camera.", "“Openfall” would like to record this computer's screen and audio.",
            "“Openfall” would like to access your Photos.", "“Openfall” would like to access files on a removable volume.", "“Openfall” would like to control this computer using accessibility features.", "“Openfall” would like to access data from other apps."] { assert!(!asks(no), "{no}"); }
    }

    /// An app that nobody signed is not let in, and nothing is left behind of the try.
    #[test]
    fn what_macos_does_not_know_stays_out() {
        let dir = room("unknown");
        let app = dir.join("from/Little.app/Contents/MacOS");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("Little"), "#!/bin/sh\n").unwrap();
        std::fs::write(dir.join("from/Little.app/Contents/Info.plist"), "<plist><dict><key>CFBundleExecutable</key><string>Little</string></dict></plist>").unwrap();
        let into = dir.join("Applications");
        std::fs::create_dir(&into).unwrap();
        let zip = dir.join("little.zip");
        assert!(ran("/usr/bin/ditto", &["-c".as_ref(), "-k".as_ref(), "--keepParent".as_ref(), dir.join("from/Little.app").as_os_str(), zip.as_os_str()], &|| false));
        assert!(install(&zip, &into, &|| false).err().is_some_and(|e| e.starts_with("Not installed")));
        assert_eq!(std::fs::read_dir(&into).unwrap().count(), 0);
        // One of that name is there already: it is left as it is.
        std::fs::create_dir(into.join("Little.app")).unwrap();
        assert!(install(&zip, &into, &|| false).unwrap().is_some_and(|i| !i.new && i.name == "Little"));
        assert!(install(&dir.join("a.pkg"), &into, &|| false).unwrap().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// OPENFALL_NEW=<a marked app that was never started>: the real question of macOS, answered with Cancel.
    #[test]
    #[ignore = "shows a real question on the screen"]
    fn the_real_question_is_found() {
        let app = PathBuf::from(std::env::var("OPENFALL_NEW").unwrap());
        Command::new("/usr/bin/open").arg("-g").arg(&app).spawn().unwrap();
        let (name, begun) = (app.file_stem().unwrap().to_string_lossy().into_owned(), Instant::now());
        while !answer(&name, &["Cancel"]) { assert!(begun.elapsed() < Duration::from_secs(15), "not found"); std::thread::sleep(Duration::from_millis(100)); }
        println!("answered after {:.1?}", begun.elapsed());
        std::thread::sleep(Duration::from_millis(700));
        assert!(!answer(&name, &["Cancel"]), "it is still there");
    }

    /// OPENFALL_INSTALL=<a real download>: into a folder of its own.
    #[test]
    #[ignore = "needs a real download"]
    fn a_real_download() {
        let (dir, from) = (room("real"), PathBuf::from(std::env::var("OPENFALL_INSTALL").unwrap()));
        let begun = Instant::now();
        let got = install(&from, &dir, &|| false).unwrap().unwrap();
        println!("{} in {:.1?}, new {}", got.name, begun.elapsed(), got.new);
        assert!(ran("/usr/sbin/spctl", &["--assess".as_ref(), "--type".as_ref(), "execute".as_ref(), got.path.as_os_str()], &|| false));
        println!("mark {:?}", mark(&got.path, &|| false).map(|m| m[..4].to_string()));
        assert!(mark(&got.path, &|| false).is_none_or(|m| settled(&m) == Some(m.clone())));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
