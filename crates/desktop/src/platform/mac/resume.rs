//! The person's own resume: found through the index by its name, or by what stands in it, whatever it is called.
//! Only looked for when they want a form filled in. A list of file names tells nobody whose resume one is, so
//! one with their own name in it goes first.
use super::*;
use crate::platform::command;
use std::path::{Path, PathBuf};

const ENDS: &str = "(kMDItemFSName == '*.pdf'c || kMDItemFSName == '*.docx'c || kMDItemFSName == '*.doc'c)";
const NAMED: &str = "(kMDItemFSName == '*resume*'cd || kMDItemFSName == '*curriculum*'cd || kMDItemFSName == 'cv*'cd || kMDItemFSName == '*cv.*'cd || kMDItemFSName == '*_cv_*'cd || kMDItemFSName == '* cv *'cd)";
const HOLDS: &str = "(kMDItemTextContent == 'education'cd && kMDItemTextContent == 'experience'cd && kMDItemTextContent == 'skills'cd)";

fn ask(c: &mut Command, stop: &dyn Fn() -> bool) -> String { command::run(c, Duration::from_secs(4), 2_000_000, stop).map(|r| String::from_utf8_lossy(&r.out).into_owned()).unwrap_or_default() }

/// The person's full name, as this Mac has it.
fn their_name(stop: &dyn Fn() -> bool) -> Vec<String> {
    ask(Command::new("/usr/bin/id").arg("-F"), stop).split_whitespace().filter(|w| w.chars().count() > 2 && w.chars().all(char::is_alphabetic)).map(str::to_lowercase).collect()
}
fn listed(home: &Path, query: &str, stop: &dyn Fn() -> bool) -> Vec<PathBuf> {
    ask(Command::new("/usr/bin/mdfind").arg("-onlyin").arg(home).arg(query), stop).lines().map(PathBuf::from).filter(|p| likely(home, p)).collect()
}
/// Not in what programs keep for themselves, nor deep in some project.
fn likely(home: &Path, path: &Path) -> bool {
    path.strip_prefix(home).is_ok_and(|b| {
        let all: Vec<String> = b.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        all.len() < 7 && !all.iter().any(|c| c.starts_with('.') || matches!(c.as_str(), "Library" | "node_modules" | "site-packages" | "testdata" | "fixtures" | "Applications"))
    })
}
/// The better the lower: whose it is, whether it is called so, and then the newest.
fn rank(path: &Path, name: &[String], theirs: bool, named: bool) -> (bool, bool) {
    let file = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    (!(theirs || name.iter().any(|w| file.contains(w))), !named)
}

pub(super) fn find(stop: &dyn Fn() -> bool) -> Vec<PathBuf> {
    let Some(home) = crate::platform::folder_path("Home") else { return vec![] };
    // Looking into a folder makes the system ask the person for it, once; the index leaves out in silence what is not allowed.
    for dir in crate::platform::files::usual(None) { let _ = std::fs::read_dir(dir).map(|mut d| d.next().is_some()); }
    let name = their_name(stop);
    let mine = name.iter().map(|w| format!("kMDItemTextContent == '{w}'cd")).collect::<Vec<_>>().join(" && ");
    let named = listed(&home, &format!("{ENDS} && {NAMED}"), stop);
    let theirs = if mine.is_empty() { vec![] } else { listed(&home, &format!("{ENDS} && ({NAMED} || {HOLDS}) && {mine}"), stop) };
    let mut all: Vec<PathBuf> = named.iter().chain(&theirs).cloned().collect();
    all.sort();
    all.dedup();
    let when = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    all.sort_by(|a, b| rank(a, &name, theirs.contains(a), named.contains(a)).cmp(&rank(b, &name, theirs.contains(b), named.contains(b))).then(when(b).cmp(&when(a))));
    all.truncate(3);
    all
}

/// What stands in it.
pub(super) fn text(path: &Path, stop: &dyn Fn() -> bool) -> String {
    let pdf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let out = if pdf {
        // The path goes in as an argument, never as a part of the script.
        ask(Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", "function run(a){ObjC.import('PDFKit');const d=$.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(a[0]));return d.isNil()?'':ObjC.unwrap(d.string)||''}"]).arg(path), stop)
    } else { ask(Command::new("/usr/bin/textutil").args(["-convert", "txt", "-stdout"]).arg(path), stop) };
    out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_own_one_goes_first() {
        let name = ["asha".to_string(), "rao".to_string()];
        let r = |p: &str, theirs, named| rank(Path::new(p), &name, theirs, named);
        assert!(r("/h/Asha 2026.pdf", false, false) < r("/h/Ben resume.pdf", false, true) && r("/h/x.pdf", true, true) < r("/h/y.pdf", true, false));
        let home = Path::new("/Users/a");
        assert!(likely(home, Path::new("/Users/a/Documents/Jobs/cv.pdf")) && !likely(home, Path::new("/Users/a/Library/cv.pdf")) && !likely(home, Path::new("/Users/a/x/node_modules/cv.pdf")) && !likely(home, Path::new("/etc/cv.pdf")));
    }
    /// Tells only how many and how long, and nothing of what they are.
    #[test]
    #[ignore = "looks for the resume on this very computer"]
    fn it_is_found_here() {
        let begun = Instant::now();
        let all = find(&|| false);
        let took = begun.elapsed();
        let t = all.first().map(|p| text(p, &|| false)).unwrap_or_default();
        println!("found {} in {took:?}; first: {} letters, an @ in it: {}, named by its owner: {}, all {:?}", all.len(), t.len(), t.contains('@'), their_name(&|| false).iter().any(|w| t.to_lowercase().contains(w)), begun.elapsed());
    }
}
