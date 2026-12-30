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
    let mut c = Command::new("curl");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x08000000);
    let ok = c.args(["-q", "-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "60", "--max-filesize", "209715200", "-o"]).arg(to).arg(url)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if ok { Ok(()) } else { Err("The update could not be downloaded. Check the internet and try again.".into()) }
}
/// The checked file in this folder.
fn get(dir: &Path, tag: &str, key: &str, fetch: &dyn Fn(&str, &str, &Path) -> Result<()>) -> Result<PathBuf> {
    let (list, seal, file) = (dir.join(LIST), dir.join("Openfall-update.sig"), dir.join(FILE));
    fetch(tag, LIST, &list)?;
    fetch(tag, "Openfall-update.sig", &seal)?;
    if fs::metadata(&list).map_or(true, |m| m.len() > 65536) || fs::metadata(&seal).map_or(true, |m| m.len() > 1024) {
        return Err(DAMAGED.into());
    }
    let want = fs::read(&list).ok().zip(fs::read_to_string(&seal).ok()).and_then(|(l, s)| promised(&l, &s, key, tag, FILE)).ok_or(DAMAGED)?;
    fetch(tag, FILE, &file)?;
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
#[cfg(windows)]
fn put(file: &Path, _: &Path, _: u32) -> Result<()> {
    // The installer waits a moment, closes what is still open, and starts the new one.
    Command::new(file).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/FORCECLOSEAPPLICATIONS", "/relaunch=1"]).spawn().map(|_| ()).map_err(|_| BY_HAND.into())
}
#[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]
fn put(file: &Path, _: &Path, bar: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let place = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()).ok_or(BY_HAND)?;
    let new = place.with_file_name(format!(".Openfall-new-{}", std::process::id()));
    let done = fs::copy(file, &new).and_then(|_| fs::set_permissions(&new, fs::Permissions::from_mode(0o755))).and_then(|_| fs::rename(&new, &place));
    if done.is_err() { let _ = fs::remove_file(&new); return Err(BY_HAND.into()); }
    later(&place, bar, Path::new(""))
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
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
    able_with(KEY, super::update::REPOSITORY, cfg!(all(unix, not(any(target_os = "macos", target_os = "android")))), appimage.as_deref())
}

/// The app fetched the three files into this folder; it hands the last one to Android only if this says "good".
#[cfg(target_os = "android")]
pub fn command(args: &[String]) -> Result<()> {
    match args {
        [a] if a == "where" => println!("{}", if able() { super::update::REPOSITORY } else { "" }),
        [a, tag] if a == "newer" => println!("{}", super::update::newer(tag)),
        [a, tag, dir] if a == "check" && able() && super::update::newer(tag) => { get(Path::new(dir), tag, KEY, &|_, _, _| Ok(()))?; println!("good"); }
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
    let file = get(&dir, tag, KEY, &fetch)?;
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
            let got = get(dir.path(), tag, key, &|_, name, to| {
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
        let got = get(dir.path(), "v0.4.0", &key, &|_, name, to| {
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

    #[test]
    fn linux_requires_appimage_file_for_self_update() {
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
