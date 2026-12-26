//! The person's files through the index that the system keeps of them, which answers in a third of a
//! second for all of them. What the person has not let Openfall read is left out of its answers without
//! a word; looking in the folder itself makes the system ask them, once.
use super::*;
use crate::platform::{command, files::{self, Found, Kind, Want}};

/// The question to the index. The words hold letters and digits alone.
fn query(want: &Want) -> String {
    let named = |pattern: String| format!("kMDItemFSName == '{pattern}'cd");
    let mut all: Vec<String> = want.words.iter().map(|w| named(format!("*{}*", if w.len() > 3 { w.trim_end_matches('s') } else { w }))).collect();
    if let Some(end) = &want.ending { all.push(named(format!("*.{end}"))); }
    match want.kind {
        Kind::Of(ends) => all.push(format!("({})", ends.iter().map(|e| named(format!("*.{e}"))).collect::<Vec<_>>().join(" || "))),
        Kind::Folder => all.push("kMDItemContentTypeTree == 'public.folder'".into()),
        Kind::Any | Kind::File => {}
    }
    if want.latest { all.push("(kMDItemDateAdded >= $time.today(-120) || kMDItemFSContentChangeDate >= $time.today(-120))".into()); }
    all.join(" && ")
}

/// "2026-12-24 06:01:07 +0000" in seconds since 1970.
fn seconds(date: &str) -> u64 {
    let n: Vec<i64> = date.split(|c: char| !c.is_ascii_digit()).take(6).filter_map(|p| p.parse().ok()).collect();
    let [y, m, d, h, min, s] = n[..] else { return 0 };
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    (days * 86_400 + h * 3600 + min * 60 + s).max(0) as u64
}

const TOLD: [&str; 3] = ["kMDItemLastUsedDate", "kMDItemFSContentChangeDate", "kMDItemDateAdded"];
/// One line of its answer: the path, and then what was asked about it.
fn entry(line: &str) -> Option<Found> {
    let (mut rest, mut when) = (line, [0; 3]);
    for i in (0..3).rev() {
        let (before, value) = rest.rsplit_once(&format!("   {} = ", TOLD[i]))?;
        (rest, when[i]) = (before, seconds(value));
    }
    Some(Found { path: rest.into(), used: when[0], changed: when[1], added: when[2], ..Default::default() })
}

fn indexed(want: &Want, stop: &dyn Fn() -> bool) -> Vec<Found> {
    let Some(home) = crate::platform::folder_path("Home") else { return vec![] };
    let within = want.place.as_deref().and_then(crate::platform::home_folder).and_then(crate::platform::folder_path).unwrap_or(home);
    let mut c = Command::new("/usr/bin/mdfind");
    c.arg("-onlyin").arg(within);
    for told in TOLD { c.args(["-attr", told]); }
    let Ok(ran) = command::run(c.arg(query(want)), Duration::from_secs(4), 8_000_000, stop) else { return vec![] };
    String::from_utf8_lossy(&ran.out).lines().filter_map(entry).map(|mut f| { f.folder = f.path.is_dir(); f }).collect()
}

/// What this name may mean, the likeliest first.
pub(super) fn find(want: &Want, stop: &dyn Fn() -> bool) -> Vec<Found> {
    let Some(home) = crate::platform::folder_path("Home") else { return vec![] };
    let ranked = |all| files::rank(want, all, &home, files::now());
    let top = ranked(files::on_top(want, stop));
    if !top.is_empty() { return top; }
    let hits = ranked(indexed(want, stop));
    if hits.first().is_some_and(|f| f.fit < 3) || stop() { return hits; }
    // The index may be off, or silent about what it may not tell. One folder after the other: for
    // each of them the system asks the person when it is new.
    let mut all = hits;
    for dir in files::usual(want.place.as_deref()) {
        all.extend(files::walk(&[dir], want, 8, Duration::from_millis(1500), stop));
        all = ranked(all);
        if all.first().is_some_and(|f| f.fit < 3) || stop() { break; }
    }
    all
}

#[test]
fn the_index_is_asked_and_understood() {
    let want = files::want("my Tax Reports 2026.xlsx").unwrap();
    assert_eq!(query(&want), "kMDItemFSName == '*tax*'cd && kMDItemFSName == '*report*'cd && kMDItemFSName == '*2026*'cd && kMDItemFSName == '*.xlsx'cd");
    assert!(query(&files::want("latest pdf").unwrap()).starts_with("(kMDItemFSName == '*.pdf'cd) && (kMDItemDateAdded >= "));
    assert_eq!((seconds("1970-01-02 00:00:01 +0000"), seconds("2026-12-24 06:01:07 +0000"), seconds("(null)")), (86_401, 1_798_092_067, 0));
    let f = entry("/Users/me/A   b = c.pdf   kMDItemLastUsedDate = (null)   kMDItemFSContentChangeDate = 1970-01-02 00:00:00 +0000   kMDItemDateAdded = 1970-01-03 00:00:00 +0000").unwrap();
    assert_eq!((f.path.to_str(), f.used, f.changed, f.added), (Some("/Users/me/A   b = c.pdf"), 0, 86_400, 172_800));
    assert_eq!(entry("no such line"), None);
}
/// What a name finds on this Mac now, by its kind and place alone. Run by hand: NAME=... cargo test what_a_file_name_finds -- --ignored --nocapture
#[test]
#[ignore = "looks at the real system"]
fn what_a_file_name_finds() {
    for name in std::env::var("NAME").unwrap_or_default().split(';') {
        let Some(want) = files::want(name) else { println!("{name:?} asks for nothing"); continue };
        let t = Instant::now();
        let hits = find(&want, &|| false);
        println!("{name:?}: {} in {:?}, certain: {}", hits.len(), t.elapsed(), want.certain());
        for f in hits.iter().take(4) {
            println!("   fit {} .{} {} deep, {} days old, app {:?}", f.fit, f.path.extension().unwrap_or_default().to_string_lossy(), f.path.components().count() - 3,
                files::now().saturating_sub(f.used.max(f.changed)) / 86_400, apps::app_for(&f.path));
        }
    }
}
