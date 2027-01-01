//! Files and folders by the names people give them: "my resume", "budget.xlsx", "latest
//! screenshot", "the invoices folder", "invoice in downloads".
use super::{folder_path, home_folder};
use std::{
    cmp::Reverse,
    collections::VecDeque,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const DOCS: &[&str] = &["pdf", "doc", "docx", "pages", "odt", "rtf", "rtfd", "txt", "md", "markdown", "tex", "epub"];
const SHEETS: &[&str] = &["xlsx", "xls", "csv", "tsv", "numbers", "ods"];
const SLIDES: &[&str] = &["pptx", "ppt", "key", "odp", "pdf"];
const IMAGES: &[&str] = &["png", "jpg", "jpeg", "heic", "gif", "webp", "tiff", "tif", "bmp", "svg", "psd", "xcf", "avif", "fig", "sketch", "drawio", "blend"];
const VIDEOS: &[&str] = &["mp4", "mov", "mkv", "avi", "webm", "m4v", "osp"];
const AUDIO: &[&str] = &["mp3", "m4a", "wav", "aac", "flac", "ogg", "aiff"];
const RECORDED: &[&str] = &["mov", "mp4", "mkv", "webm", "m4a", "mp3", "wav"];
const PACKED: &[&str] = &["zip", "tar", "gz", "tgz", "7z", "rar"];
/// Shown as text or as a page by whatever opens them, on every system.
const TEXTS: &[&str] = &["json", "xml", "yaml", "yml", "toml", "ini", "conf", "log", "html", "htm", "css", "srt", "vtt", "rs", "c", "h", "cpp", "hpp", "java", "go", "kt", "swift",
    "ts", "tsx", "jsx", "sql", "bib", "ipynb", "diff", "patch"];
/// Text to an editor, but some systems run them when they are opened.
const SCRIPTS: &[&str] = &["js", "mjs", "py", "rb", "pl", "php", "lua", "sh", "zsh", "bash", "r"];
/// What people keep, and what shows them without running anything.
static KNOWN: [&[&str]; 8] = [DOCS, SHEETS, SLIDES, IMAGES, VIDEOS, AUDIO, PACKED, TEXTS];
/// What runs when it is opened, or puts something on the computer.
const RUNS: &[&str] = &["command", "tool", "dmg", "pkg", "exe", "msi", "bat", "cmd", "ps1", "jar", "deb", "rpm", "appimage", "iso", "workflow", "docm", "xlsm", "pptm"];
/// What people work on, for "the last file I worked on".
const WORK: &[&str] = &["pdf", "doc", "docx", "pages", "odt", "rtf", "txt", "md", "xlsx", "xls", "csv", "numbers", "ods", "pptx", "ppt", "key", "odp", "png", "jpg", "jpeg", "psd", "xcf", "svg", "fig", "sketch", "blend", "mp4", "mov", "osp"];
/// Endings of files that end the names of websites as well: "docs.rs".
pub const SITES: &[&str] = &["rs", "sh", "py", "md", "pl", "zip", "mov"];
/// Folders full of files that no person named.
const HEAPS: &[&str] = &["Library", "node_modules", "target", "build", "dist", "vendor", "venv", "site-packages", "__pycache__", "Pods", "DerivedData", "AppData", "Caches", "go"];
/// Folders that are one thing to the person.
const PACKAGES: &[&str] = &["app", "bundle", "framework", "photoslibrary", "musiclibrary", "tvlibrary", "imovielibrary", "xcodeproj", "xcworkspace", "playground", "lproj", "appex", "plugin", "kext"];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Any,
    File,
    Folder,
    /// Files with one of these endings.
    Of(&'static [&'static str]),
}

/// What the words of a name ask for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Want {
    /// Words that its name holds, in small letters and without accents.
    pub words: Vec<String>,
    /// How it ends, when the whole name was given: "xlsx".
    pub ending: Option<String>,
    pub kind: Kind,
    pub latest: bool,
    pub oldest: bool,
    pub biggest: bool,
    pub days_back: Option<u8>,
    /// The folder it is in.
    pub place: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub folder: bool,
    /// In seconds since 1970, 0 where it is not known: last opened, last changed, first there.
    pub used: u64,
    pub changed: u64,
    pub added: u64,
    pub size: u64,
    pub inside: bool,
    pub project: bool,
    /// How well it fits, 0 best. Those of the same number fit as well as each other.
    pub fit: u8,
}

/// Small letters without accents, for names that are the same to a person.
pub fn plainly(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| !matches!(c, '\u{300}'..='\u{36f}')).map(|c| match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' | 'ı' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'š' | 'ś' | 'ş' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        'ł' => 'l',
        c => c,
    }).collect()
}

/// The words of a file's name: "TaxReport_2026" is tax, report and 2026.
pub fn parts(name: &str) -> Vec<String> {
    let (mut out, mut word, mut last): (Vec<String>, String, Option<char>) = (vec![], String::new(), None);
    for c in name.chars() {
        let turn = last.is_some_and(|l| l.is_lowercase() && c.is_uppercase() || l.is_ascii_digit() != c.is_ascii_digit() && l.is_alphanumeric() && c.is_alphanumeric());
        if (!c.is_alphanumeric() && !matches!(c, '\u{300}'..='\u{36f}') || turn) && !word.is_empty() { out.push(plainly(&std::mem::take(&mut word))); }
        if c.is_alphanumeric() || matches!(c, '\u{300}'..='\u{36f}') { word.push(c); }
        last = Some(c);
    }
    if !word.is_empty() { out.push(plainly(&word)); }
    out
}
/// Without the s of more than one.
pub fn single(word: &str) -> &str { if word.len() > 3 { word.strip_suffix('s').unwrap_or(word) } else { word } }

fn ending_of(path: &Path) -> String { path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }
fn known_ending(ending: &str) -> bool { KNOWN.iter().any(|l| l.contains(&ending)) || SCRIPTS.contains(&ending) || RUNS.contains(&ending) }

/// What this name asks for. None when it names nothing that could be looked for.
pub fn want(name: &str) -> Option<Want> {
    let mut text = name.trim().trim_matches(['"', '“', '”', '\'']).trim_end_matches(['.', '!', '?']).trim().to_string();
    let mut out = Want::default();
    let plain = plainly(&text);
    // "Invoice in my downloads", "the plan from the Atlas folder".
    if let Some((at, word)) = [" in ", " from ", " inside ", " on ", " under "].iter().filter_map(|w| Some((plain.rfind(w)?, *w))).max() {
        let place = plain[at + word.len()..].trim();
        let bare = ["my ", "the ", "our "].iter().fold(place, |p, w| p.strip_prefix(w).unwrap_or(p));
        let folder = [" folder", " directory"].iter().find_map(|end| bare.strip_suffix(end));
        let short = bare.split_whitespace().count() < 3 && matches!(word, " in " | " inside ");
        if home_folder(bare).is_some() || folder.is_some() || short {
            out.place = Some(folder.unwrap_or(bare).to_string());
            text = text.chars().take(plain[..at].chars().count()).collect();
        }
    }
    // A whole name with its ending.
    if let Some((stem, end)) = text.rsplit_once('.').filter(|(stem, end)| !stem.trim().is_empty() && known_ending(&end.to_lowercase())) {
        out.ending = Some(end.to_lowercase());
        text = stem.to_string();
    }
    let said: Vec<String> = text.split(|c: char| c.is_whitespace() || matches!(c, '_' | '-' | ',')).map(plainly).filter(|w| !w.is_empty()).collect();
    out.days_back = match said.last().map(String::as_str) { Some("today") => Some(0), Some("yesterday") => Some(1), _ => None };
    out.latest = out.days_back.is_some();
    let mut skip = false;
    for (i, word) in said.iter().enumerate() {
        if std::mem::take(&mut skip) { continue; }
        let next = said.get(i + 1).map_or("", String::as_str);
        let kind = match word.as_str() {
            "app" | "application" | "website" | "site" | "tab" | "page" if out.ending.is_none() => return None,
            "my" | "the" | "a" | "an" | "our" | "this" | "that" | "of" | "for" | "called" | "named" | "most" | "with" | "and" | "from" | "in" | "on" | "about" | "by" => continue,
            "last" if ["year", "month", "week", "night", "quarter"].iter().any(|w| next.starts_with(w)) => { skip = true; continue }
            "today" | "yesterday" if out.days_back.is_some() => continue,
            "oldest" => { out.latest = true; out.oldest = true; continue }
            "biggest" | "largest" => { out.latest = true; out.biggest = true; continue }
            "latest" | "newest" | "recent" | "last" => { out.latest = true; continue }
            "downloaded" if out.latest => { out.place = Some("downloads".into()); continue }
            // "The last file I worked on".
            "i" | "we" | "was" | "have" | "worked" | "working" | "opened" | "used" | "edited" | "made" | "saved" | "created" if out.latest => continue,
            "word" if next == "document" || next == "file" || next == "doc" => Kind::Of(&["docx", "doc"]),
            "text" if next == "file" || next == "document" => Kind::Of(&["txt", "md", "rtf"]),
            "folder" | "directory" => Kind::Folder,
            "file" | "files" => Kind::File,
            "document" | "doc" => Kind::Of(DOCS),
            "spreadsheet" | "excel" | "sheet" => Kind::Of(SHEETS),
            "presentation" | "slides" | "slideshow" | "powerpoint" | "deck" => Kind::Of(SLIDES),
            "image" | "picture" | "photo" | "pic" => Kind::Of(IMAGES),
            "video" | "movie" | "clip" => Kind::Of(VIDEOS),
            "recording" => Kind::Of(RECORDED),
            "song" | "audio" => Kind::Of(AUDIO),
            "archive" => Kind::Of(PACKED),
            "download" | "downloads" if out.latest => { out.place = Some("downloads".into()); continue }
            "screenshot" | "screenshots" => { out.words.push("screenshot".into()); Kind::Of(IMAGES) }
            // "The sales csv". Those that are words of their own as well do not count.
            end if known_ending(end) && end.len() > 2 && !["key", "pages", "numbers", "log", "sketch", "fig", "blend", "swift", "java", "patch", "conf", "bash"].contains(&end) => {
                match KNOWN.iter().flat_map(|l| l.iter()).find(|e| **e == end) { Some(e) => Kind::Of(std::slice::from_ref(e)), None => continue }
            }
            _ => { out.words.extend(parts(word)); continue }
        };
        // The first one that tells more than "a file".
        if matches!(out.kind, Kind::Any | Kind::File) { out.kind = kind; }
    }
    if out.biggest && out.kind == Kind::Any { out.kind = Kind::File; }
    if out.latest && !out.biggest && out.kind == Kind::File && out.words.is_empty() { out.kind = Kind::Of(WORK); }
    let enough = out.words.iter().map(|w| w.chars().count()).sum::<usize>() > 1 || out.ending.is_some() && !out.words.is_empty() || out.latest && (out.kind != Kind::Any || out.place.is_some());
    enough.then_some(out)
}

pub const PAPERS: &[&str] = &["resume", "cv", "curriculum vitae"];

pub fn request(said: &str) -> Option<(String, Want)> {
    let lower = plainly(said);
    let rest = ["find ", "open ", "show me "].iter().find_map(|v| lower.strip_prefix(v)).unwrap_or(&lower);
    if rest == lower && !["my ", "the ", "latest ", "last ", "newest ", "oldest ", "biggest "].iter().any(|p| rest.starts_with(p)) { return None; }
    if rest.split_whitespace().count() > 8 || rest.contains([',', '/', '?', ';']) || rest.split_whitespace().any(|w|
        matches!(w, "online" | "web" | "news" | "phone" | "and" | "then" | "or" | "not" | "don't" | "send" | "delete" | "buy" | "pay" | "template")) { return None; }
    let mut w = want(rest)?;
    let paper = PAPERS.contains(&w.words.join(" ").as_str());
    let media = matches!(w.kind, Kind::Of(l) if l == VIDEOS || l == AUDIO);
    if media && w.place.is_none() && w.ending.is_none() { return None; }
    let named = !w.words.is_empty() && (w.kind == Kind::File || w.place.as_deref().and_then(home_folder).is_some() || media);
    if !paper && !named && !w.certain() && !(w.latest && matches!(w.kind, Kind::Of(_))) && !(w.biggest && w.place.is_some()) { return None; }
    if rest == lower && !paper && !w.latest { return None; }
    if paper {
        w.words = vec!["resume".into()];
        if w.kind == Kind::Any { w.kind = Kind::Of(DOCS); }
    }
    if w.kind == Kind::Folder { return None; }
    if w.kind == Kind::Any && w.place.is_none() { w.kind = Kind::File; }
    Some((rest.to_string(), w))
}

impl Want {
    pub(super) fn paper(&self) -> bool {
        (self.latest || self.kind == Kind::Of(DOCS)) && self.words.len() == 1 && matches!(self.words[0].as_str(), "resume" | "cv")
    }

    /// Do its words say themselves that it is a file or a folder of the person's, and not an app or
    /// something on the screen? "The second video" may be on the page in front.
    pub fn certain(&self) -> bool {
        const HERE: &[&str] = &["first", "second", "third", "next", "previous", "other", "all", "new", "same", "it", "top", "bottom", "left", "right"];
        if self.words.iter().any(|w| HERE.contains(&w.as_str())) { return false; }
        self.ending.is_some() || self.latest && self.words == ["screenshot"] || self.latest && self.place.as_deref() == Some("downloads")
            || !self.words.is_empty() && match self.kind { Kind::Folder => true, Kind::Of(l) => [DOCS, SHEETS, SLIDES].contains(&l) || l.len() == 1, _ => false }
    }
    fn fits_kind(&self, folder: bool, ending: &str) -> bool {
        self.ending.as_ref().is_none_or(|e| e == ending) && match self.kind {
            Kind::Any => true,
            Kind::Folder => folder && ending.is_empty() || folder && !PACKAGES.contains(&ending) && !known_ending(ending),
            Kind::File => !folder || known_ending(ending),
            Kind::Of(l) => l.contains(&ending),
        }
    }
}

/// A name that is a place in the file system: "~/Documents/plan.pdf", "Documents/plan.pdf".
pub fn path(name: &str) -> Option<PathBuf> {
    let name = name.trim().trim_matches(['"', '\'']);
    if let Some(rest) = name.strip_prefix("~/") { return Some(folder_path("Home")?.join(rest)); }
    let drive = cfg!(windows) && name.get(1..3).is_some_and(|c| c == ":\\" || c == ":/");
    if name.starts_with('/') && !name.starts_with("//") || drive { return Some(PathBuf::from(name)); }
    let (first, rest) = name.split_once(['/', '\\'])?;
    Some(folder_path(home_folder(first).filter(|f| *f != "Home")?)?.join(rest))
}

/// Out of the way of a person's own things, or inside something that is one thing to them.
pub(super) fn hidden(rest: &Path) -> bool { excluded(rest, false) }

pub(super) fn excluded(rest: &Path, include_builds: bool) -> bool {
    let all: Vec<String> = rest.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    // What the person keeps in the cloud lies there as well.
    let cloud = all.starts_with(&["Library".into(), "Mobile Documents".into()]) || all.starts_with(&["Library".into(), "CloudStorage".into()]);
    all.iter().enumerate().any(|(i, name)| {
        let end = name.rsplit_once('.').map_or("", |(_, e)| e);
        name.starts_with('.') || HEAPS.contains(&name.as_str()) && !(cloud && i == 0)
            && !(include_builds && matches!(name.as_str(), "build" | "dist" | "target" | "Caches")) || PACKAGES.contains(&end)
            || i + 1 < all.len() && known_ending(&end.to_lowercase()) && !end.is_empty()
    })
}
/// May opening it need the person's yes: it is no document, or lies where secrets are kept?
pub fn installer(path: &Path) -> bool { matches!(ending_of(path).as_str(), "dmg" | "pkg" | "mpkg" | "msi" | "msix" | "appx" | "exe" | "zip" | "deb" | "rpm" | "appimage" | "flatpakref") }
/// An app that was put where apps belong, or was there before.
pub struct Installed { pub name: String, pub path: PathBuf, pub new: bool }
/// How much of a download is there, while more of it is to come. None once it is whole. Browsers keep it under
/// a name of their own until then: Firefox "app.Xy12.dmg.part" beside an empty "app.dmg", Chrome "Unconfirmed
/// 123.crdownload", Safari a folder "app.dmg.download".
pub fn arriving(path: &Path) -> Option<u64> {
    let size = |p: &Path| p.metadata().map_or(0, |m| if m.is_dir() { std::fs::read_dir(p).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum() } else { m.len() });
    let (name, there) = (path.file_name()?.to_string_lossy().into_owned(), path.exists());
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let part = std::fs::read_dir(path.parent()?).ok()?.flatten().find(|f| {
        let own = f.file_name().to_string_lossy().into_owned();
        let Some((of, end)) = own.rsplit_once('.') else { return false };
        if !matches!(end, "part" | "crdownload" | "download" | "opdownload") { return false; }
        // An old one that broke off is waited for by nobody.
        let late = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 90);
        !late && (of == name || of.strip_prefix(&stem).is_some_and(|r| r.starts_with('.') && r.matches('.').count() == 2) || !there && of.starts_with("Unconfirmed "))
    });
    part.map(|p| size(&p.path())).or_else(|| (there && !path.is_dir() && size(path) == 0).then_some(0))
}
/// Is this no plain document: may it run something?
pub fn doubtful(path: &Path, folder: bool, app: Option<&str>) -> bool {
    let home = folder_path("Home").unwrap_or_default();
    if hidden(path.strip_prefix(&home).unwrap_or(path)) { return true; }
    let end = ending_of(path);
    if folder { return !end.is_empty() && PACKAGES.contains(&end.as_str()); }
    if KNOWN.iter().any(|l| l.contains(&end.as_str())) { return false; }
    // A script, or a file without an ending, is text to an editor. Other programs run it.
    let runs = |app: &str| { let app = app.to_lowercase(); ["terminal", "iterm", "launcher", "installer", "console", "python", "java", "wine", "script host", "warp", "kitty", "ghostty"].iter().any(|w| app.contains(w)) };
    !((end.is_empty() || SCRIPTS.contains(&end.as_str())) && app.is_some_and(|a| !runs(a)))
}

/// How well this one fits, 0 best; None when it does not.
pub(super) fn fit(want: &Want, path: &Path, folder: bool) -> Option<u8> {
    let ending = ending_of(path);
    if !want.fits_kind(folder, &ending) { return None; }
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let names = parts(if folder && !known_ending(&ending) { path.file_name()?.to_str().unwrap_or(&stem) } else { &stem });
    let whole = names.concat();
    if want.paper() {
        return (names.iter().any(|n| PAPERS.contains(&n.as_str())) || whole.contains("curriculumvitae")).then_some(0);
    }
    let near = want.words.iter().map(|w| {
        let w1 = single(w);
        if names.iter().any(|n| n == w || single(n) == w1) { Some(0) }
        else if names.iter().any(|n| n.starts_with(w1)) { Some(1) }
        else { (w1.chars().count() > 2 && whole.contains(w1)).then_some(2) }
    }).try_fold(0u8, |most, n| n.map(|n| most.max(n)))?;
    // "Tax report" is the name TaxReport as well.
    let near = if near > 0 && whole == want.words.concat() { 0 } else { near };
    let what = match () {
        _ if want.kind != Kind::Any || want.ending.is_some() || want.latest => 0,
        _ if folder && !known_ending(&ending) => if whole == want.words.concat() { 0 } else { 1 },
        _ if [DOCS, SHEETS, SLIDES, IMAGES, VIDEOS, AUDIO].iter().any(|l| l.contains(&ending.as_str())) => 0,
        _ if known_ending(&ending) && !RUNS.contains(&ending.as_str()) => 2,
        _ => 3,
    };
    Some(near * 4 + what)
}

/// Those that fit, the one that was most likely meant first.
pub fn rank(want: &Want, all: Vec<Found>, home: &Path, now: u64) -> Vec<Found> {
    let named = want.words.concat();
    let inside = |path: &Path| want.place.as_ref().is_none_or(|place| {
        if let Some(folder) = home_folder(place) {
            // The latest download is one of those that lie there, not what came along inside one.
            let near = |dir: &Path| path.starts_with(dir) && !(want.latest && want.kind == Kind::Any && want.words.is_empty() && path.parent() != Some(dir));
            return folder == "Home" || folder_path(folder).is_some_and(|f| near(&f)) || near(&home.join(folder));
        }
        let words: Vec<String> = place.split_whitespace().map(|w| single(w).to_string()).collect();
        path.parent().into_iter().flat_map(|p| p.components()).any(|c| { let c = plainly(&c.as_os_str().to_string_lossy()); words.iter().all(|w| c.contains(w.as_str())) })
    });
    let day = |t: u64| chrono::DateTime::from_timestamp(t as i64, 0).map(|d| d.with_timezone(&chrono::Local).date_naive());
    let target = want.days_back.and_then(|n| day(now)?.checked_sub_days(chrono::Days::new(n.into())));
    let mut out: Vec<Found> = all.into_iter().filter_map(|mut f| {
        let rest = f.path.strip_prefix(home).unwrap_or(&f.path);
        if rest.as_os_str().is_empty() || excluded(rest, want.latest) || !inside(&f.path) { return None; }
        if target.is_some() && target != day(if want.place.as_deref() == Some("downloads") && f.added != 0 { f.added } else { f.changed.max(f.added) }) { return None; }
        f.fit = if f.inside && want.fits_kind(f.folder, &ending_of(&f.path)) { 0 } else { fit(want, &f.path, f.folder)? };
        if want.latest {
            f.project = rest.parent().into_iter().flat_map(Path::iter)
                .any(|p| matches!(p.to_string_lossy().to_ascii_lowercase().as_str(), "code" | "src" | "repos" | "projects" | "cache" | "caches" | "build" | "target" | "dist"));
        }
        Some(f)
    }).collect();
    out.sort_by_cached_key(|f| {
        if want.latest {
            let time = f.changed.max(f.added);
            if want.biggest { return (0, 0, u64::MAX - f.size, Reverse(time), f.path.clone()); }
            let order = if want.oldest { if time == 0 { u64::MAX } else { time } } else { u64::MAX - time };
            return (f.project as u8, f.fit, order, Reverse(time), f.path.clone());
        }
        let days = |t: u64| (now.saturating_sub(t) / 86_400).min(3000);
        let stem = parts(&f.path.file_stem().unwrap_or_default().to_string_lossy()).concat();
        let deep = f.path.strip_prefix(home).unwrap_or(&f.path).components().count() as u64;
        // A name that is just these words is worth two months, and each folder further down two weeks.
        let score = days(f.used.max(f.changed).max(f.added)) + if stem == named { 0 } else { 60 } + deep.saturating_sub(2) * 15;
        (0, f.fit, score, Reverse(f.used.max(f.changed)), f.path.clone())
    });
    out.dedup_by(|a, b| a.path == b.path);
    out
}

pub fn now() -> u64 { secs(SystemTime::now()) }
fn secs(t: SystemTime) -> u64 { t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// What is known of the file at this path.
pub fn at(path: PathBuf) -> Option<Found> {
    let about = std::fs::metadata(&path).ok()?;
    let time = |t: std::io::Result<SystemTime>| t.map_or(0, secs);
    Some(Found { folder: about.is_dir(), changed: time(about.modified()), added: time(about.created()), size: about.len(), path, ..Default::default() })
}

/// "The last thing I downloaded" lies in that folder itself: nobody means what is deep inside of it.
#[cfg(target_os = "macos")]
pub fn on_top(want: &Want, stop: &dyn Fn() -> bool) -> Vec<Found> {
    let Some(dir) = want.place.as_deref().filter(|_| want.words.is_empty()).and_then(home_folder).filter(|f| *f != "Home").and_then(folder_path) else { return vec![] };
    walk(&[dir], want, 0, Duration::from_millis(1500), stop)
}
/// Look through these folders by hand, the nearest first and so deep, for as long as this at most.
pub fn walk(roots: &[PathBuf], want: &Want, most_deep: u8, most: Duration, stop: &dyn Fn() -> bool) -> Vec<Found> {
    walk_if(roots,want,most_deep,most,stop,&|_| true)
}
pub(super) fn walk_if(roots: &[PathBuf], want: &Want, most_deep: u8, most: Duration, stop: &dyn Fn() -> bool, allow: &dyn Fn(&Path) -> bool) -> Vec<Found> {
    let (begun, mut out, mut seen) = (Instant::now(), vec![], 0u32);
    let mut todo: VecDeque<(PathBuf, u8)> = roots.iter().map(|r| (r.clone(), 0)).collect();
    while let Some((dir, deep)) = todo.pop_front() {
        if begun.elapsed() > most || seen > 300_000 || stop() { break; }
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen % 64 == 0 && (begun.elapsed() > most || stop()) { return out; }
            let (name, Ok(kind)) = (e.file_name(), e.file_type()) else { continue };
            if kind.is_symlink() || excluded(Path::new(&name), want.latest) { continue; }
            let path = e.path();
            if !allow(&path) { continue; }
            if fit(want, &path, kind.is_dir()).is_some() { out.extend(at(path.clone())); }
            if kind.is_dir() && deep < most_deep && !known_ending(&ending_of(&path)) { todo.push_back((path, deep + 1)); }
        }
    }
    out
}
/// What this name may mean, the likeliest first, where the system keeps no list of its own: the
/// folders of the person's own things first, and then all they have.
#[cfg(not(target_os = "macos"))]
pub fn by_hand(want: &Want, stop: &dyn Fn() -> bool) -> Vec<Found> {
    let owned = want.clone();
    bounded(stop, move |stop| by_hand_inner(&owned, stop)).unwrap_or_default()
}

#[cfg(not(target_os = "macos"))]
fn by_hand_inner(want: &Want, stop: &dyn Fn() -> bool) -> Vec<Found> {
    let Some(home) = folder_path("Home") else { return vec![] };
    let start = Instant::now();
    let expired = || start.elapsed() >= Duration::from_millis(2850) || stop();
    let mut all = super::index::paths(&home, want, &expired);
    let mut roots = usual(want.place.as_deref());
    if want.place.is_none() { roots.push(home.clone()); }
    all.extend(walk(&roots, want, 8, Duration::from_millis(if all.is_empty() { 1750 } else { 350 }), &expired));
    rank(want, all, &home, now())
}
/// The folders where a person's own files are, those of `place` alone when that is one of them.
pub fn usual(place: Option<&str>) -> Vec<PathBuf> {
    if let Some(folder) = place.and_then(home_folder).filter(|f| *f != "Home") { return folder_path(folder).into_iter().collect(); }
    ["Documents", "Desktop", "Downloads"].iter().filter_map(|f| folder_path(f)).collect()
}

/// "Documents > Taxes", for a person and for a model.
pub fn place(path: &Path) -> String {
    let home = folder_path("Home").unwrap_or_default();
    let dir = path.parent().unwrap_or(path);
    let Ok(rest) = dir.strip_prefix(&home) else { return dir.display().to_string() };
    let names: Vec<String> = rest.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).filter(|c| !matches!(c.as_str(), "Library" | "Mobile Documents")).map(|c| if c == "com~apple~CloudDocs" { "iCloud Drive".into() } else { c }).collect();
    if names.is_empty() { "the home folder".into() } else { names.join(" > ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400;
    fn have(list: &[(&str, u64)]) -> Vec<Found> {
        list.iter().map(|(p, days)| Found { path: PathBuf::from("/home/me").join(p.trim_end_matches('/')), folder: p.ends_with('/'), changed: 1000 * DAY - days * DAY, ..Default::default() }).collect()
    }
    fn best(said: &str, list: &[(&str, u64)]) -> Vec<String> {
        let want = want(said).unwrap_or_else(|| panic!("{said} asks for nothing"));
        rank(&want, have(list), Path::new("/home/me"), 1000 * DAY).iter().map(|f| f.path.strip_prefix("/home/me").unwrap().display().to_string()).collect()
    }

    /// As browsers really leave them while they load: what is there already, and what is to come.
    #[test]
    fn a_download_on_its_way_is_seen() {
        let dir = std::env::temp_dir().join(format!("openfall-test-arriving-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (put, file) = (|n: &str, t: &str| std::fs::write(dir.join(n), t).unwrap(), dir.join("obs-studio-33.0.3-macos-apple.dmg"));
        assert!(arriving(&file).is_none());
        // Firefox: an empty one under its name, and the real one beside it.
        put("obs-studio-33.0.3-macos-apple.dmg", "");
        assert_eq!(arriving(&file), Some(0));
        put("obs-studio-33.0.3-macos-apple.EwTjR2Xq.dmg.part", "12345");
        put("other.Ab12.dmg.part", "1");
        assert_eq!(arriving(&file), Some(5));
        std::fs::remove_file(dir.join("obs-studio-33.0.3-macos-apple.EwTjR2Xq.dmg.part")).unwrap();
        put("obs-studio-33.0.3-macos-apple.dmg", "1234567");
        assert!(arriving(&file).is_none());
        // Chrome gives it no name at all, Safari a folder.
        let next = dir.join("vlc.dmg");
        put("Unconfirmed 4711.crdownload", "123");
        assert!(arriving(&next) == Some(3) && arriving(&file).is_none());
        std::fs::create_dir(dir.join("vlc.dmg.download")).unwrap();
        put("vlc.dmg.download/vlc.dmg", "1234");
        std::fs::remove_file(dir.join("Unconfirmed 4711.crdownload")).unwrap();
        assert_eq!(arriving(&next), Some(4));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn what_a_name_asks_for() {
        let w = |s: &str| want(s).unwrap();
        assert_eq!(w("my resume"), Want { words: vec!["resume".into()], ..Default::default() });
        assert_eq!(w("Budget 2026.xlsx"), Want { words: vec!["budget".into(), "2026".into()], ending: Some("xlsx".into()), ..Default::default() });
        assert_eq!(w("the invoices folder"), Want { words: vec!["invoices".into()], kind: Kind::Folder, ..Default::default() });
        assert_eq!(w("latest screenshot"), Want { words: vec!["screenshot".into()], kind: Kind::Of(IMAGES), latest: true, ..Default::default() });
        assert_eq!(w("the most recent pdf in my downloads"), Want { kind: Kind::Of(&["pdf"]), latest: true, place: Some("downloads".into()), ..Default::default() });
        assert_eq!(w("last download"), Want { latest: true, place: Some("downloads".into()), ..Default::default() });
        assert_eq!(w("plan from the Atlas folder"), Want { words: vec!["plan".into()], place: Some("atlas".into()), ..Default::default() });
        assert_eq!(w("last year's tax spreadsheet"), Want { words: vec!["tax".into()], kind: Kind::Of(SHEETS), ..Default::default() });
        assert_eq!(w("word document about cats").kind, Kind::Of(&["docx", "doc"]));
        assert_eq!(w("Résumé").words, ["resume"]);
        assert_eq!((w("the last file I worked on").kind, w("last file").kind, w("setup.command").ending.as_deref()), (Kind::Of(WORK), Kind::Of(WORK), Some("command")));
        assert_eq!(w("the last pdf I downloaded"), Want { kind: Kind::Of(&["pdf"]), latest: true, place: Some("downloads".into()), ..Default::default() });
        for nothing in ["", "my", "the notes app", "x", "the file", "that page"] { assert_eq!(want(nothing), None, "{nothing}"); }
    }
    #[test]
    fn a_file_for_certain_or_not() {
        for yes in ["budget.xlsx", "tax report.pdf", "latest screenshot", "the last download", "the invoices folder", "sales csv", "resume pdf", "marketing presentation"] { assert!(want(yes).unwrap().certain(), "{yes}"); }
        // These may as well be on the page in front, or an app.
        for no in ["my resume", "the second pdf", "the last video", "the next document", "cat photo", "my order", "settings", "latest news"] { assert!(!want(no).is_some_and(|w| w.certain()), "{no}"); }
    }
    #[test]
    fn the_one_that_is_meant_comes_first() {
        let files = [("Documents/Work/Jane_Resume_2025.pdf", 200), ("Documents/Resume.pdf", 180), ("code/site/resume.ts", 1), ("Downloads/presume.pdf", 2), ("Documents/resume notes/", 3),
            ("Library/Caches/resume.pdf", 0), ("code/app/node_modules/resume/", 0), (".config/resume.pdf", 0)];
        assert_eq!(best("my resume", &files), ["Documents/Resume.pdf", "Documents/Work/Jane_Resume_2025.pdf", "Documents/resume notes", "code/site/resume.ts", "Downloads/presume.pdf"]);
        // One that is much newer is the one in use.
        assert_eq!(best("resume", &[("Documents/Resume.pdf", 700), ("Documents/Resume_2026.pdf", 5)])[0], "Documents/Resume_2026.pdf");
        assert_eq!(best("resume.ts", &files), ["code/site/resume.ts"]);
        assert_eq!(best("resume notes folder", &files), ["Documents/resume notes"]);
        assert_eq!(best("tax report", &[("Documents/TaxReport.docx", 9), ("Documents/report on taxis.docx", 1)])[0], "Documents/TaxReport.docx");
        assert_eq!(best("invoice", &[("Downloads/invoice-0231.pdf", 40), ("Downloads/invoice-0232.pdf", 8), ("Documents/Invoices/", 1)])[0], "Downloads/invoice-0232.pdf");
        assert_eq!(best("Invoices", &[("Downloads/invoice-0232.pdf", 80), ("Documents/Invoices/", 1)])[0], "Documents/Invoices");
    }
    #[test]
    fn repair_file_cues() {
        for said in ["find my hotel","show me the latest video","latest movie","latest song"] {
            assert!(request(said).is_none(),"{said}");
        }
        assert!(!request("find my tax file").unwrap().1.latest);
        assert!(request("find my latest video in downloads").is_some());
    }

    #[test]
    fn repair_latest_fit() {
        assert_eq!(best("latest tax file", &[("Tax.pdf",30),("syntax.txt",1)])[0],"Tax.pdf");
    }

    #[test]
    fn local_hearing_order_and_wrong_friends() {
        for said in ["find my phone", "find a resume template online", "latest news"] { assert!(request(said).is_none()); }
        assert_eq!(request("the PDF I downloaded today").unwrap().1.days_back, Some(0));
        assert_eq!(request("the screenshot from yesterday").unwrap().1.days_back, Some(1));
        let files = [("Documents/Resume.pdf", 90), ("Downloads/My CV.pdf", 2), ("code/resume.pdf", 1)];
        assert_eq!(best("latest resume", &files)[0], "Downloads/My CV.pdf");
        assert_eq!(best("oldest resume", &files)[0], "Documents/Resume.pdf");
        assert_eq!(best("latest resume", &[("build/CV.pdf", 0), ("Documents/Resume.pdf", 4)]), ["Documents/Resume.pdf", "build/CV.pdf"]);
        let mut hits = have(&[("Documents/Resume.pdf", 2), ("Downloads/CV.pdf", 12)]);
        hits[1].added = 1000 * DAY;
        assert!(rank(&want("latest resume").unwrap(), hits, Path::new("/home/me"), 1000 * DAY)[0].path.ends_with("CV.pdf"));
    }

    #[test]
    fn the_newest_and_where() {
        let files = [("Desktop/Screenshot 2026-12-01.png", 23), ("Desktop/Screenshot 2026-12-23.png", 1), ("Pictures/cat.png", 0), ("Downloads/a.zip", 4), ("Downloads/b.pdf", 5), ("Downloads/stuff/c.pdf", 0)];
        assert_eq!(best("the latest screenshot", &files)[0], "Desktop/Screenshot 2026-12-23.png");
        assert_eq!(best("latest download", &files), ["Downloads/a.zip", "Downloads/b.pdf"]);
        assert_eq!(best("latest pdf", &files)[0], "Downloads/stuff/c.pdf");
        assert_eq!(best("latest zip in downloads", &files), ["Downloads/a.zip"]);
        assert_eq!(best("plan in atlas", &[("code/Atlas/plan.md", 9), ("Documents/plan.md", 1)]), ["code/Atlas/plan.md"]);
    }
    #[test]
    fn what_may_do_harm_is_told_apart() {
        let me = folder_path("Home").unwrap();
        for (path, folder, app, asks) in [("Documents/plan.pdf", false, None, false), ("Desktop/setup.command", false, Some("Terminal"), true), ("Downloads/thing.pkg", false, None, true), ("Downloads/Game.app", true, None, true),
            ("code/app.py", false, Some("Visual Studio Code"), false), ("code/app.py", false, Some("Python Launcher"), true), ("code/app.py", false, None, true), ("code", true, None, false),
            (".ssh/id_rsa", false, None, true), ("Documents/README", false, Some("TextEdit"), false), ("bin/tool", false, Some("Terminal"), true), ("Library/notes.txt", false, None, true), ("Library/Mobile Documents/com~apple~CloudDocs/plan.txt", false, None, false), ("Documents/letter.docm", false, None, true)] {
            assert_eq!(doubtful(&me.join(path), folder, app), asks, "{path}");
        }
        assert!(doubtful(Path::new("/etc/hosts"), false, None));
    }
    #[test]
    fn a_name_that_is_a_place() {
        let me = folder_path("Home").unwrap();
        assert_eq!(path("~/Documents/plan.pdf"), Some(me.join("Documents/plan.pdf")));
        assert_eq!(path("downloads/a.zip"), Some(me.join("Downloads/a.zip")));
        for none in ["plan.pdf", "example.com/plan.pdf", "//server/x", "either/or"] { assert_eq!(path(none), None, "{none}"); }
        assert_eq!(place(&me.join("Documents/Taxes/a.pdf")), "Documents > Taxes");
        assert_eq!(place(&me.join("a.pdf")), "the home folder");
    }
    #[test]
    fn a_folder_is_looked_through() {
        let dir = std::env::temp_dir().join(format!("of-files-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Taxes/2026")).unwrap();
        std::fs::create_dir_all(dir.join("node_modules")).unwrap();
        for f in ["Taxes/2026/Tax Report.pdf", "tax report.txt", "node_modules/tax report.pdf", ".tax report.pdf"] { std::fs::write(dir.join(f), "x").unwrap(); }
        let want = want("tax report").unwrap();
        let mut hits: Vec<String> = walk(&[dir.clone()], &want, 8, Duration::from_secs(5), &|| false).iter().map(|f| f.path.strip_prefix(&dir).unwrap().display().to_string().replace('\\', "/")).collect();
        hits.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(hits, ["Taxes/2026/Tax Report.pdf", "tax report.txt"]);
    }
}

// A filesystem call can block between two cancellation checks. Never join it on the request thread.
pub(super) fn bounded<T: Send + 'static>(stop: &dyn Fn() -> bool, work: impl FnOnce(&dyn Fn() -> bool) -> T + Send + 'static) -> Option<T> {
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc};
    let start = Instant::now();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        let value = work(&|| flag.load(Ordering::Relaxed));
        let _ = tx.send(value);
    }).ok()?;
    while start.elapsed() < Duration::from_millis(2850) && !stop() {
        match rx.recv_timeout(Duration::from_millis(10)) {
            Ok(value) => return Some(value),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {}
        }
    }
    cancel.store(true, Ordering::Relaxed);
    None
}

#[test]
fn stuck_index_and_walk_cannot_hold_the_request() {
    let start = Instant::now();
    let stalled = |walk| std::thread::spawn(move || {
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let result = bounded(&|| false, move |stop| {
            if walk { while !stop() { std::thread::sleep(Duration::from_millis(10)); } }
            else { let _ = wait.recv(); }
            vec![Found::default()]
        });
        drop(release);
        assert!(result.is_none());
    });
    let both = [stalled(false), stalled(true)];
    for worker in both { worker.join().unwrap(); }
    assert!(start.elapsed() < Duration::from_secs(3));
}


#[test]
fn biggest_means_size_for_any_file_in_the_folder() {
    let (_, want) = request("The biggest file in Drafts").unwrap();
    assert_eq!(want.kind, Kind::File);
    let home = Path::new("home");
    let file = |name, size| Found { path: home.join(name), size, ..Default::default() };
    let ranked = rank(&want, vec![file("Drafts/page.txt", 5), file("Drafts/projects/export.bin", 20), file("Elsewhere/backup.bin", 100)], home, 0);
    assert_eq!(ranked[0].path, home.join("Drafts/projects/export.bin"));
}
