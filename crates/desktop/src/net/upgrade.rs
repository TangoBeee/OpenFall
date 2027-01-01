//! One press on "Update": fetches the new version, checks it, and puts it in the place of this one.
//! Nothing is installed that is not signed with the key this build was made with. The signed list names
//! its version, so an old one cannot be handed out again as new.
use ring::{digest::{Context, SHA256}, signature::{UnparsedPublicKey, ED25519}};
use std::{fs, io::Read, path::{Path, PathBuf}};
#[cfg(not(target_os = "android"))]
use std::process::{Command, Stdio};

type Result<T> = std::result::Result<T, String>;
const KEY: &str = match option_env!("OPENFALL_UPDATE_KEY") { Some(k) => k, None => "" };
const LIST: &str = "Openfall-update.txt";
const FILE: &str = if cfg!(target_os = "macos") { "Openfall-macOS.dmg" } else if cfg!(windows) { "Openfall-Windows-Setup.exe" } else if cfg!(target_os = "android") { "Openfall-Android.apk" } else { "Openfall-Linux-x86_64.AppImage" };
const DAMAGED: &str = "The update could not be checked, so it was not installed.";
#[cfg(not(target_os = "android"))]
const BY_HAND: &str = "This copy of Openfall has to be updated by hand.";

fn hex(text: &str) -> Option<Vec<u8>> {
    let t = text.trim();
    (t.len() % 2 == 0 && t.bytes().all(|b| b.is_ascii_hexdigit())).then(|| (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).unwrap()).collect())
}
/// What the signed list says that this file has to be: "v0.4.0", then "<sha256>  <name>" for each file.
fn promised(list: &[u8], seal: &str, key: &str, tag: &str, name: &str) -> Option<Vec<u8>> {
    UnparsedPublicKey::new(&ED25519, hex(key).filter(|k| k.len() == 32)?).verify(list, &hex(seal)?).ok()?;
    let mut lines = std::str::from_utf8(list).ok()?.lines();
    if lines.next()? != tag { return None; }
    lines.find_map(|l| l.split_once("  ").filter(|(_, n)| *n == name)).and_then(|(sum, _)| hex(sum)).filter(|s| s.len() == 32)
}
fn sum(file: &Path) -> std::io::Result<Vec<u8>> {
    let (mut file, mut all, mut part) = (fs::File::open(file)?, Context::new(&SHA256), vec![0; 1 << 16]);
    loop {
        let n = file.read(&mut part)?;
        if n == 0 { return Ok(all.finish().as_ref().to_vec()); }
        all.update(&part[..n]);
    }
}
#[cfg(not(target_os = "android"))]
fn fetch(tag: &str, name: &str, to: &Path) -> Result<()> {
    let url = format!("https://github.com/{}/releases/download/{tag}/{name}", super::update::REPOSITORY);
    #[cfg(windows)]
    let mut c = Command::new(PathBuf::from(std::env::var_os("SystemRoot").ok_or(BY_HAND)?).join("System32/curl.exe"));
    #[cfg(not(windows))]
    let mut c = Command::new("curl");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x08000000);
    let ok = c.args(["-q", "-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "60", "--max-filesize", "209715200", "-o"]).arg(to).arg(url)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if ok { Ok(()) } else { Err("The update could not be downloaded. Check the internet and try again.".into()) }
}
/// The checked file in this folder.
fn get(name: &str, dir: &Path, tag: &str, key: &str, fetch: &dyn Fn(&str, &str, &Path) -> Result<()>) -> Result<PathBuf> {
    let (list, seal, file) = (dir.join(LIST), dir.join("Openfall-update.sig"), dir.join(name));
    fetch(tag, LIST, &list)?;
    fetch(tag, "Openfall-update.sig", &seal)?;
    if fs::metadata(&list).map_or(true, |m| m.len() > 65536) || fs::metadata(&seal).map_or(true, |m| m.len() > 1024) {
        return Err(DAMAGED.into());
    }
    let want = fs::read(&list).ok().zip(fs::read_to_string(&seal).ok()).and_then(|(l, s)| promised(&l, &s, key, tag, name)).ok_or(DAMAGED)?;
    fetch(tag, name, &file)?;
    if sum(&file).map_err(|_| DAMAGED)? != want { let _ = fs::remove_file(file); return Err(DAMAGED.into()); }
    Ok(file)
}

/// The new one takes the place of the old one in two moves; if the second fails, the old one comes back.
#[cfg(any(target_os = "macos", test))]
fn swap(new: &Path, place: &Path, old: &Path) -> Result<()> {
    fs::rename(place, old).map_err(|_| BY_HAND)?;
    if fs::rename(new, place).is_err() {
        fs::rename(old, place).map_err(|_| "The update failed. Please install Openfall again.")?;
        return Err(BY_HAND.into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn put(file: &Path, dir: &Path, bar: u32) -> Result<()> {
    let quiet = |c: &mut Command| c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let exe = std::env::current_exe().map_err(|_| BY_HAND)?;
    let app = exe.ancestors().nth(3).filter(|p| p.extension().is_some_and(|e| e == "app") && !p.to_string_lossy().contains("/AppTranslocation/")).ok_or(BY_HAND)?;
    let beside = app.parent().ok_or(BY_HAND)?;
    let id = std::process::id();
    let (disk, new, old) = (dir.join("disk"), beside.join(format!(".Openfall-new-{id}.app")), beside.join(format!(".Openfall-old-{id}.app")));
    fs::create_dir_all(&disk).map_err(|_| BY_HAND)?;
    if !quiet(Command::new("/usr/bin/hdiutil").args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]).arg(&disk).arg(file)) { return Err(DAMAGED.into()); }
    let copied = quiet(Command::new("/usr/bin/ditto").arg(disk.join("Openfall.app")).arg(&new));
    quiet(Command::new("/usr/bin/hdiutil").args(["detach", "-force"]).arg(&disk));
    let good = copied && quiet(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&new));
    let done = if good { swap(&new, app, &old) } else { Err(if copied { DAMAGED } else { BY_HAND }.to_string()) };
    if done.is_err() { let _ = fs::remove_dir_all(&new); }
    done?;
    later(&app.join("Contents/MacOS/openfall"), bar, &old)
}
#[cfg(any(windows, test))]
fn setup_folder(exe: &Path) -> Option<std::ffi::OsString> {
    let parent = exe.parent()?;
    if !parent.join("unins000.dat").is_file() { return None; }
    let mut folder = std::ffi::OsString::from("/DIR=");
    folder.push(parent);
    Some(folder)
}

#[test]
fn setup_keeps_the_installed_folder_but_does_not_install_into_a_zip_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("test ü");
    fs::create_dir(&folder).unwrap();
    let exe = folder.join("openfall.exe");
    assert!(setup_folder(&exe).is_none());
    fs::write(folder.join("unins000.dat"), b"").unwrap();
    assert_eq!(setup_folder(&exe).unwrap(), std::ffi::OsString::from(format!("/DIR={}", folder.display())));
}

#[cfg(windows)]
fn put(file: &Path, _: &Path, _: u32) -> Result<()> {
    let exe = std::env::current_exe().map_err(|_| BY_HAND)?;
    let mut setup = Command::new(file);
    if let Some(folder) = setup_folder(&exe) { setup.arg(folder); }
    setup.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/FORCECLOSEAPPLICATIONS", "/relaunch=1"]).spawn().map(|_| ()).map_err(|_| BY_HAND.into())
}
#[cfg(any(target_os = "linux", all(test, unix)))]
fn replace_linux(dir: &Path, stage: &Path, names: &[&std::ffi::OsStr], launch: impl FnOnce() -> Result<()>) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    for (i, name) in names.iter().enumerate() {
        fs::set_permissions(stage.join(name), fs::Permissions::from_mode(0o755)).map_err(|_| BY_HAND)?;
        fs::hard_link(dir.join(name), stage.join(format!("old{i}"))).map_err(|_| BY_HAND)?;
    }
    let mut changed = 0;
    let result = names.iter().try_for_each(|name| {
        fs::rename(stage.join(name), dir.join(name)).map_err(|_| BY_HAND)?;
        changed += 1;
        Ok(())
    }).and_then(|()| launch());
    if result.is_err() {
        for (i, name) in names[..changed].iter().enumerate().rev() {
            fs::rename(stage.join(format!("old{i}")), dir.join(name)).map_err(|_| "Update failed. Please reinstall Openfall.")?;
        }
    }
    result
}

#[cfg(target_os = "linux")]
pub(crate) fn running_image() -> Option<PathBuf> {
    let image = PathBuf::from(std::env::var_os("APPIMAGE")?);
    let root = PathBuf::from(std::env::var_os("APPDIR")?);
    let exe = std::env::current_exe().ok()?;
    (image.is_absolute() && image.is_file() && exe == root.join("usr/bin/openfall")).then_some(image)
}

#[cfg(target_os = "linux")]
fn linux_place() -> Option<PathBuf> {
    if !cfg!(target_arch = "x86_64") { return None; }
    if std::env::var_os("APPIMAGE").is_some() { return running_image(); }
    let exe = std::env::current_exe().ok()?;
    (exe.ends_with("openfall") && exe.with_file_name("openfall-runner").is_file()).then_some(exe)
}

#[cfg(target_os = "linux")]
fn put(file: &Path, _: &Path, bar: u32) -> Result<()> {
    let place = linux_place().ok_or(BY_HAND)?;
    let dir = place.parent().ok_or(BY_HAND)?;
    let stage = tempfile::tempdir_in(dir).map_err(|_| BY_HAND)?;
    let mut names = vec![place.file_name().ok_or(BY_HAND)?];
    if std::env::var_os("APPIMAGE").is_some() {
        fs::copy(file, stage.path().join(names[0])).map_err(|_| BY_HAND)?;
    } else {
        names.push("openfall-runner".as_ref());
        let ok = Command::new("tar").arg("-xzf").arg(file).arg("-C").arg(stage.path()).args(&names)
            .env_remove("TAR_OPTIONS").status().is_ok_and(|s| s.success());
        if !ok { return Err(BY_HAND.into()); }
    }
    replace_linux(dir, stage.path(), &names, || later(&place, bar, Path::new("")))
}

/// The new version waits until the old bar is gone, and then opens itself.
#[cfg(all(unix, not(target_os = "android")))]
fn later(program: &Path, bar: u32, old: &Path) -> Result<()> {
    use std::os::unix::process::CommandExt;
    Command::new(program).args(["update", "finish", &bar.to_string()]).arg(old).env_remove("OPENFALL_PARENT").process_group(0)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|_| "Updated. Open Openfall again.".into())
}
#[cfg(all(unix, not(target_os = "android")))]
fn finish(bar: i32, old: &Path) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    // SAFETY: signal 0 only asks whether the process is there.
    while bar > 1 && unsafe { libc::kill(bar, 0) } == 0 { if std::time::Instant::now() > until { return; } std::thread::sleep(std::time::Duration::from_millis(100)); }
    let Ok(exe) = std::env::current_exe() else { return };
    #[cfg(target_os = "macos")]
    if let Some(app) = exe.ancestors().nth(3) {
        let _ = Command::new("/usr/bin/open").arg(app).status();
        if old.parent() == app.parent() && ours(old) { let _ = fs::remove_dir_all(old); }
    }
    #[cfg(not(target_os = "macos"))]
    { let _ = (old, Command::new(std::env::var_os("APPIMAGE").map_or(exe, PathBuf::from)).spawn()); }
}
/// Only what an update set aside is ever cleared away.
#[cfg(any(target_os = "macos", test))]
fn ours(old: &Path) -> bool { old.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix(".Openfall-old-")?.strip_suffix(".app")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) }

fn able_with(key: &str, repo: &str, needs_appimage: bool, appimage: Option<&Path>) -> bool {
    !key.is_empty() && !repo.is_empty() && (!needs_appimage || appimage.is_some_and(|p| p.is_file()))
}

/// Can this build update itself? If not, the page of the new version is opened, as before.
pub fn able() -> bool {
    #[cfg(target_os = "linux")]
    let appimage = linux_place();
    #[cfg(not(target_os = "linux"))]
    let appimage: Option<PathBuf> = None;
    able_with(KEY, super::update::REPOSITORY, cfg!(all(unix, not(any(target_os = "macos", target_os = "android")))), appimage.as_deref())
}

/// The app fetched the three files into this folder; it hands the last one to Android only if this says "good".
#[cfg(target_os = "android")]
pub fn command(args: &[String]) -> Result<()> {
    match args {
        [a] if a == "where" => println!("{}", if able() { super::update::REPOSITORY } else { "" }),
        [a, tag] if a == "newer" => println!("{}", super::update::newer(tag)),
        [a, tag, dir] if a == "check" && able() && super::update::newer(tag) => { get(FILE, Path::new(dir), tag, KEY, &|_, _, _| Ok(()))?; println!("good"); }
        _ => return Err(DAMAGED.into()),
    }
    Ok(())
}

/// Afterwards the bar has to close: the new one opens by itself.
#[cfg(not(target_os = "android"))]
pub fn install(tag: &str, bar: u32) -> Result<()> {
    if !able() { return Err(BY_HAND.into()); }
    if !super::update::newer(tag) { return Err("Openfall is up to date.".into()); }
    let dir = crate::providers::config_dir().ok_or(BY_HAND)?.join("update");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|_| "There is no room for the update.")?;
    let name = FILE;
    #[cfg(target_os = "linux")]
    let name = if std::env::var_os("APPIMAGE").is_none() { "Openfall-Linux-x86_64.tar.gz" } else { name };
    let file = get(name, &dir, tag, KEY, &fetch)?;
    let done = put(&file, &dir, bar);
    // On Windows the installer still runs from there.
    if !cfg!(windows) { let _ = fs::remove_dir_all(&dir); }
    done
}
#[cfg(not(target_os = "android"))]
pub fn command(args: &[String]) -> Result<()> {
    match args {
        #[cfg(unix)]
        [a, bar, old] if a == "finish" => finish(bar.parse().unwrap_or(0), Path::new(old)),
        [a] if a == "able" => println!("{}", able()),
        [tag, bar] => { install(tag, bar.parse().map_err(|_| "openfall update <version> <bar>")?)?; println!("ready"); }
        _ => return Err("openfall update <version> <bar>".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    fn text(b: &[u8]) -> String { b.iter().map(|b| format!("{b:02x}")).collect() }

    #[test]
    fn only_what_was_signed_for_this_version_is_taken() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key = text(pair.public_key().as_ref());
        let good = b"the new version".to_vec();
        let list = format!("v0.4.0\n{}  other.zip\n{}  {FILE}\n", "00".repeat(32), text(ring::digest::digest(&SHA256, &good).as_ref()));
        let seal = text(pair.sign(list.as_bytes()).as_ref());
        let run = |tag: &str, key: &str, list: &str, file: &[u8]| {
            let dir = tempfile::tempdir().unwrap();
            let asked = std::cell::RefCell::new(vec![]);
            let got = get(FILE, dir.path(), tag, key, &|_, name, to| {
                asked.borrow_mut().push(name.to_string());
                fs::write(to, match name { LIST => list.as_bytes(), "Openfall-update.sig" => seal.as_bytes(), _ => file }).map_err(|e| e.to_string())
            });
            (got.map(|f| fs::read(f).unwrap()), asked.into_inner().len(), dir.path().join(FILE).exists())
        };
        assert_eq!(run("v0.4.0", &key, &list, &good), (Ok(good.clone()), 3, true));
        // Another file under the same name is thrown away.
        assert_eq!(run("v0.4.0", &key, &list, b"something else"), (Err(DAMAGED.into()), 3, false));
        // A changed list, another key, none at all, an old list for a newer tag, and an oversized list: not even downloaded.
        for (tag, key, list) in [("v0.4.0", key.as_str(), list.replace("00", "11")), ("v0.4.0", &"ab".repeat(32), list.clone()), ("v0.4.0", "", list.clone()), ("v0.5.0", &key, list.clone()), ("v0.4.0", &key, "a".repeat(65537))] {
            assert_eq!(run(tag, key, &list, &good), (Err(DAMAGED.into()), 2, false));
        }
        // An oversized signature file is also refused before downloading the app.
        let dir = tempfile::tempdir().unwrap();
        let big = "0".repeat(1025);
        let got = get(FILE, dir.path(), "v0.4.0", &key, &|_, name, to| {
            fs::write(to, if name == LIST { list.as_bytes() } else { big.as_bytes() }).map_err(|e| e.to_string())
        });
        assert_eq!(got, Err(DAMAGED.into()));
    }

    #[test]
    fn the_old_one_comes_back_if_the_new_one_cannot_take_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        fs::create_dir(at("Openfall.app")).unwrap();
        fs::write(at("Openfall.app/which"), "old").unwrap();
        assert!(swap(&at("missing"), &at("Openfall.app"), &at(".Openfall-old-1.app")).is_err());
        assert_eq!(fs::read_to_string(at("Openfall.app/which")).unwrap(), "old");
        fs::create_dir(at("new")).unwrap();
        fs::write(at("new/which"), "new").unwrap();
        swap(&at("new"), &at("Openfall.app"), &at(".Openfall-old-1.app")).unwrap();
        assert!(fs::read_to_string(at("Openfall.app/which")).unwrap() == "new" && at(".Openfall-old-1.app").exists());
        assert!(ours(&at(".Openfall-old-12.app")) && !ours(&at("Openfall.app")) && !ours(&at(".Openfall-old-.app")) && !ours(Path::new("")));
    }

    #[cfg(unix)]
    #[test]
    fn linux_restores_both_programs_if_launch_fails() {
        let dir = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir_in(dir.path()).unwrap();
        let names: &[&std::ffi::OsStr] = &["bar ü".as_ref(), "runner".as_ref()];
        for name in names {
            fs::write(dir.path().join(name), "old").unwrap();
            fs::write(stage.path().join(name), "new").unwrap();
        }
        assert!(replace_linux(dir.path(), stage.path(), names, || {
            for name in names { assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"new"); }
            Err("launch".into())
        }).is_err());
        for name in names { assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"old"); }
    }

    #[test]
    fn linux_requires_an_installed_file_for_self_update() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Openfall.AppImage");
        fs::write(&file, b"appimage").unwrap();
        assert!(!able_with("k", "r", true, None));
        assert!(!able_with("k", "r", true, Some(&dir.path().join("missing.AppImage"))));
        assert!(!able_with("k", "r", true, Some(dir.path())));
        assert!(able_with("k", "r", true, Some(&file)));
        assert!(!able_with("", "r", true, Some(&file)));
        assert!(able_with("k", "r", false, None));
    }

    /// Runs from inside a made-up bundle, with a made-up image: UPGRADE_DMG, UPGRADE_DIR, UPGRADE_BAR.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn a_whole_bundle_changes_places() {
        let get = |n: &str| std::env::var(n).unwrap();
        put(Path::new(&get("UPGRADE_DMG")), Path::new(&get("UPGRADE_DIR")), get("UPGRADE_BAR").parse().unwrap()).unwrap();
    }
}
