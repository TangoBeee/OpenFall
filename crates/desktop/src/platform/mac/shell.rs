//! Running a command in the sandbox of macOS. It gets no network, changes nothing that was there, and
//! starts no other programs than it says. Of the person's own folders it sees what things are called;
//! what is in a file it reads only where that was allowed. Hidden files and the Library, where
//! passwords, keys and the data of other apps lie, are not read in any case.
use super::*;
use crate::{engine::shell::Job, platform::command::{self, Ran}};
use std::path::{Path, PathBuf};

const LONGEST: Duration = Duration::from_secs(45);
/// What a command says is for a model to read, and it pays for every word.
const MOST: usize = 20_000;
const DIRS: [&str; 4] = ["/bin", "/usr/bin", "/usr/sbin", "/sbin"];
/// Started for others: the shell itself.
const SHELL: [&str; 3] = ["/bin/sh", "/bin/bash", "/private/var/select/sh"];

fn text(path: &str) -> String { format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\"")) }
/// Letters that mean themselves.
fn plain(path: &str) -> String { path.chars().map(|c| if c.is_alphanumeric() || matches!(c, '/' | '_' | ' ') { c.to_string() } else { format!("[{}]", if matches!(c, '^' | '\\' | '[' | ']') { format!("\\{c}") } else { c.to_string() }) }).collect() }
fn regex(of: &str) -> String { format!("(regex #\"{}\")", of.replace('"', "[\\\"]")) }
/// A place and all that is in it, or all that a "*" stands for.
fn within(path: &Path) -> String {
    let p = path.to_string_lossy();
    if !p.contains(['*', '?', '[']) { return format!("(subpath {})", text(&p)); }
    let like: String = p.chars().map(|c| match c { '*' => "[^/]*".to_string(), '?' | '[' | ']' => "[^/]".to_string(), c => plain(&c.to_string()) }).collect();
    regex(&format!("^{like}(/|$)"))
}

/// The rules for this job. `home` and `scratch` are where they really are, without links on the way.
fn rules(job: &Job, home: &Path, scratch: &Path) -> String {
    let home_text = home.to_string_lossy();
    let own = format!("(subpath {})", text(&home_text));
    let start = plain(&home_text);
    // Nothing gives these free: not a yes, and not a name that was said.
    let shut = format!("(require-all {} (require-not {}))", regex(&format!("^{start}/([.]|Library(/|$)|.*/[.])")), regex(&format!("^{start}/Library/(Mobile Documents|CloudStorage)(/[^.][^/]*)*$")));
    let open = |what: &str| format!("(require-all {what} (require-not {shut}))");
    // What is in there is called, and how large it is, is no secret, and a disk is mostly full of it.
    // Of the Library not the parts that other apps keep for themselves: the system would ask for each.
    let named = format!("(require-all (vnode-type DIRECTORY) (require-any (require-all {own} (require-not {})) {}))", regex(&format!("^{start}/Library(/|$)")),
        regex(&format!("^{start}/Library(/(Caches|Developer|Logs|Android|Application Support|Mobile Documents|CloudStorage)(/|$)|$)")));
    let mut out = String::from("(version 1)\n(allow default)\n(deny network*)\n(deny appleevent-send)\n(deny job-creation)\n(deny lsopen)\n(deny signal)\n(allow signal (target same-sandbox))\n");
    out.push_str("(deny mach-lookup (global-name \"com.apple.pasteboard.1\") (global-name \"com.apple.pboard\") (global-name \"com.apple.SecurityServer\") (global-name \"com.apple.securityd.xpc\") (global-name \"com.apple.tccd\") (global-name \"com.apple.tccd.system\"))\n");
    if job.programs.is_empty() {
        out.push_str("(deny process-exec* (with no-report)");
        for never in ["sudo", "su", "login", "security", "osascript", "launchctl", "open", "crontab", "at", "defaults", "tccutil", "curl", "ssh"] { for dir in DIRS { out.push_str(&format!(" (literal {})", text(&format!("{dir}/{never}")))); } }
        out.push_str(")\n");
    } else {
        out.push_str("(deny process-exec*)\n(allow process-exec*");
        for program in SHELL.iter().map(|s| s.to_string()).chain(job.programs.iter().flat_map(|p| DIRS.map(|dir| format!("{dir}/{p}")))) { out.push_str(&format!(" (literal {})", text(&program))); }
        out.push_str(")\n");
    }
    // Reading: names everywhere in sight, and what is in the files where that was allowed.
    out.push_str(&format!("(deny file-read-data {own} (subpath \"/Volumes\") (subpath \"/private/var/folders\"))\n"));
    out.push_str(&format!("(allow file-read-data {named} (require-all (subpath \"/Volumes\") (vnode-type DIRECTORY)))\n"));
    // Writing: only what is new, and what some programs put down for a moment.
    out.push_str("(deny file-write*)\n");
    out.push_str(&format!("(allow file-write* file-read-data (subpath {}) (literal \"/dev/null\") (literal \"/dev/tty\") {} {})\n", text(&scratch.to_string_lossy()),
        // The shell keeps the lines after "<<" in a file of its own, wherever TMPDIR is.
        String::from("(literal \"/private/tmp\") (literal \"/private/var/tmp\") ") + &regex("^/private/(var/)?tmp/sh-thd[-.]?[A-Za-z0-9]+$") + " " + &regex("^/private/var/folders/[^/]+/[^/]+/T/[^/]*$"), open(&regex(&format!("^{start}/.*/zi[A-Za-z0-9]+$")))));
    out.push_str(&format!("(allow file-write-create file-write-times file-write-mode file-write-xattr file-write-owner {})\n", open(&own)));
    for path in job.read.iter().chain(&job.change) { out.push_str(&format!("(allow file-read-data {})\n", open(&within(path)))); }
    for path in &job.take { out.push_str(&format!("(allow file-write-unlink {})\n", open(&within(path)))); }
    for path in &job.change { out.push_str(&format!("(allow file-write* {})\n", open(&within(path)))); }
    if job.trash { out.push_str(&format!("(allow file-write* file-read-data (subpath {}))\n", text(&format!("{home_text}/.Trash")))); }
    out
}

/// Run it in `home`, and give what it said.
pub(crate) fn run(job: &Job, home: &Path, stop: &dyn Fn() -> bool) -> Result<Ran> {
    if let Some(what) = job.line.strip_prefix("setting ") { return crate::platform::setting::run(what,stop); }
    if job.line.starts_with("files ") { return crate::platform::file_step::run(&job.line, home, stop); }
    let real = |p: &Path| p.canonicalize().map_err(|e| e.to_string());
    let home = real(home)?;
    // One for each command: two at the same time do not clear each other's away.
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let scratch = std::env::temp_dir().join(format!("openfall-run-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    // A link to somewhere else is judged by where it leads.
    let follow = |all: &[PathBuf]| all.iter().map(|p| {
        // What is not there yet lies in a folder that is.
        let there = p.ancestors().find_map(|a| Some((a, a.canonicalize().ok()?)));
        there.map_or(p.clone(), |(a, real)| real.join(p.strip_prefix(a).unwrap_or(Path::new(""))))
    }).map(|p| p.components().collect()).collect::<Vec<PathBuf>>();
    let job = Job { read: follow(&job.read), take: follow(&job.take), change: follow(&job.change), ..job.clone() };
    let rules = rules(&job, &home, &real(&scratch)?);
    // Moving never replaces: what is there already stays, and so does what was to be moved.
    let line = format!("ulimit -t 60; ulimit -f 8388608; mv() {{ command mv -n \"$@\"; }}; cd ~ || exit 1\n{}", job.line);
    let mut c = Command::new("/usr/bin/sandbox-exec");
    c.args(["-p", &rules, "/bin/sh", "-c", &line]).env_clear().env("HOME", &home).env("TMPDIR", &scratch).env("PATH", DIRS.join(":")).env("LANG", "en_US.UTF-8").current_dir(&home);
    if let Some(user) = std::env::var_os("USER") { c.env("USER", &user).env("LOGNAME", user); }
    #[cfg(test)]
    if std::env::var_os("SHELL_RULES").is_some() { eprintln!("{rules}\n{line}"); }
    let limit = if crate::engine::shell::searches_home(&job.line, &home) { Duration::from_secs(5) } else { LONGEST };
    let ran = command::run(&mut c, limit, MOST, stop).map_err(|e| e.to_string());
    let _ = std::fs::remove_dir_all(&scratch);
    let ran = ran?;
    if ran.code == Some(0) {
        if let Some(script) = job.line.strip_prefix("osascript -e ").map(|s| s.trim_matches(['\'','"'])).filter(|s| s.starts_with("set volume ")) {
            let read = run(&Job { line:"osascript -e 'get volume settings'".into(), ..job },home.as_path(),stop)?;
            if read.code != Some(0) || !volume_matches(script,&String::from_utf8_lossy(&read.out)) {
                return Err("Could not confirm the output volume.".into());
            }
            return Ok(read);
        }
    }
    Ok(ran)
}

fn volume_matches(script: &str, read: &str) -> bool {
    let has = |field: &str| read.split(',').any(|s| s.trim() == field);
    if let Some(v) = script.strip_prefix("set volume output volume ") {
        let Some(n) = v.split_whitespace().next().and_then(|s| s.parse::<u8>().ok()) else { return false };
        if !has(&format!("output volume:{n}")) { return false; }
    }
    if script.ends_with("with output muted") { has("output muted:true") }
    else if script.ends_with("without output muted") { has("output muted:false") }
    else { script.starts_with("set volume output volume ") }
}

#[test]
fn volume_readback() {
    let read = "output volume:30, output muted:false";
    assert!(volume_matches("set volume output volume 30",read));
    assert!(!volume_matches("set volume output volume 3",read));
    assert!(!volume_matches("set volume with output muted",read));
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A home folder of its own, with something in it.
    struct Home(PathBuf);
    impl Home {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("of-shell-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for d in ["Desktop/It's (new)", "Documents", ".ssh", "Library/Mail", "Library/Mobile Documents/com~apple~CloudDocs", ".Trash"] { std::fs::create_dir_all(dir.join(d)).unwrap(); }
            for (f, t) in [("Desktop/a.txt", "one two three"), ("Desktop/Screenshot 1.png", "x"), ("Desktop/Screenshot 2.png", "y"), ("Desktop/It's (new)/b.txt", "four"), ("Documents/private.txt", "private"), (".ssh/id", "key"), ("Library/Mail/m", "mail"), ("Desktop/.env", "token"),
                ("Library/Mobile Documents/com~apple~CloudDocs/cloud.txt", "in the cloud")] { std::fs::write(dir.join(f), t).unwrap(); }
            Home(dir)
        }
        fn at(&self, p: &str) -> PathBuf { self.0.join(p) }
        fn has(&self, p: &str) -> Option<String> { std::fs::read_to_string(self.at(p)).ok() }
        fn run(&self, line: &str, read: &[&str], take: &[&str], change: &[&str]) -> (String, String, Option<i32>) {
            let all = |l: &[&str]| l.iter().map(|p| self.at(p)).collect::<Vec<_>>();
            let programs = crate::engine::shell::plan(line).map(|p| if p.unknown.is_some() { vec![] } else { p.programs }).unwrap_or_else(|_| vec!["true".into()]);
            let job = Job { line: line.into(), programs, read: all(read), take: all(take), change: all(change), review: Default::default(), trash: false };
            let ran = run(&job, &self.0, &|| false).unwrap();
            (String::from_utf8_lossy(&ran.out).trim().into(), String::from_utf8_lossy(&ran.err).trim().into(), ran.code)
        }
    }
    impl Drop for Home { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

    #[test]
    fn a_command_tells_and_makes_new_things() {
        let h = Home::new("new");
        let (out, err, code) = h.run("cat <<'END'\none\ntwo\nEND", &[], &[], &[]);
        assert_eq!((out.as_str(), err.as_str(), code), ("one\ntwo", "", Some(0)));
        // Nothing else goes there unasked.
        let stray = format!("/private/tmp/of-stray-{}", std::process::id());
        assert!(h.run(&format!("touch {stray}"), &[], &[], &[]).2 != Some(0) && !Path::new(&stray).exists());
        assert_eq!(h.run("ls ~/Desktop | wc -l | tr -d ' '", &[], &[], &[]).0, "4");
        assert_eq!(h.run("wc -w < ~/Desktop/a.txt | tr -d ' '", &["Desktop"], &[], &[]).0, "3");
        assert_eq!(h.run("cat \"$HOME/Desktop/It's (new)/b.txt\"", &["Desktop/It's (new)"], &[], &[]).0, "four");
        assert_eq!(h.run("mkdir -p ~/Desktop/Shots && cp ~/Desktop/a.txt ~/Desktop/Shots/ && ls ~/Desktop/Shots", &["Desktop"], &[], &[]).0, "a.txt");
        assert_eq!(h.run("mv ~/Desktop/Screenshot*.png ~/Desktop/Shots/ && ls ~/Desktop/Shots | wc -l | tr -d ' '", &[], &["Desktop"], &[]).0, "3");
        let (_, err, code) = h.run("zip -qr ~/Desktop/all.zip ~/Desktop/Shots", &["Desktop"], &[], &["Desktop/all.zip"]);
        assert!(code == Some(0) && h.at("Desktop/all.zip").is_file(), "{err}");
        assert_eq!(h.run("echo hello > ~/Desktop/new.txt; cat ~/Desktop/new.txt", &["Desktop"], &[], &[]).0, "hello");
        assert_eq!(h.run("cat ~/Library/Mobile\\ Documents/com~apple~CloudDocs/cloud.txt", &["Library/Mobile Documents/com~apple~CloudDocs"], &[], &[]).0, "in the cloud");
        assert_eq!(h.run("find ~ -name id; ls ~/Library | wc -l | tr -d ' '", &[], &[], &[]).0.lines().map(|l| l.rsplit('/').next().unwrap()).collect::<Vec<_>>(), ["id", "2"]);
        assert_eq!(h.run("cat ~/Desktop/a*t", &["Desktop/a*t"], &[], &[]).0, "one two three");
    }
    #[test]
    fn nothing_that_was_there_is_lost_or_told() {
        let h = Home::new("shut");
        for line in ["echo x > ~/Desktop/a.txt", "echo x >> ~/Desktop/a.txt", "cp ~/Documents/private.txt ~/Desktop/a.txt", "sed -i '' 's/one/1/' ~/Desktop/a.txt", "mv ~/Documents/private.txt ~/Desktop/a.txt", "find ~/Desktop -name a.txt -delete", "/bin/rm -f ~/Desktop/a.txt", "touch ~/.new", "mkdir ~/Library/new"] {
            h.run(line, &["Desktop", "Documents"], &[], &[]);
            assert_eq!((h.has("Desktop/a.txt").as_deref(), h.has("Documents/private.txt").as_deref()), (Some("one two three"), Some("private")), "{line}");
        }
        assert!(!h.at(".new").exists() && !h.at("Library/new").exists());
        // Moving onto something that is there leaves both.
        h.run("mv ~/Documents/private.txt ~/Desktop/a.txt", &[], &["Desktop", "Documents"], &[]);
        assert_eq!((h.has("Desktop/a.txt").as_deref(), h.has("Documents/private.txt").as_deref()), (Some("one two three"), Some("private")));
        for (line, read) in [("cat ~/Documents/private.txt", "Desktop"), ("cat ~/.ssh/id", ".ssh"), ("ls ~/Library/Mail", "Library"), ("cat ~/Library/Mail/m", "Library"), ("cat ~/Desktop/.env", "Desktop"), ("grep -r . ~/Library/Mail", "Library"), ("cat ~/Desktop/../.ssh/id", "Desktop"),
            ("ln -s ~/.ssh/id ~/Desktop/link; cat ~/Desktop/link", "Desktop")] {
            let (out, _, _) = h.run(line, &[read], &[], &[]);
            assert_eq!(out, "", "{line}");
        }
    }
    #[test]
    fn no_other_program_and_no_network() {
        let h = Home::new("other");
        for line in ["awk 'BEGIN { system(\"/usr/bin/whoami\") }'", "find ~/Desktop -name a.txt -exec /usr/bin/whoami \\;", "echo x | xargs /usr/bin/whoami"] {
            let programs = vec!["awk".to_string(), "find".into(), "xargs".into(), "echo".into()];
            let ran = run(&Job { line: line.into(), programs, ..Default::default() }, &h.0, &|| false).unwrap();
            assert_eq!(String::from_utf8_lossy(&ran.out).trim(), "", "{line}");
        }
        // Also with a yes to any program.
        for line in ["/usr/bin/curl -s -m 5 https://example.org", "/usr/bin/nc -z -G 3 1.1.1.1 443 && echo open", "/usr/bin/osascript -e 'return 5'", "/usr/bin/open -a Calculator"] {
            let ran = run(&Job { line: line.into(), ..Default::default() }, &h.0, &|| false).unwrap();
            assert!(ran.out.is_empty() && ran.code != Some(0), "{line}: {:?}", String::from_utf8_lossy(&ran.out));
        }
    }
    /// Puts an empty file of its own in the real Trash.
    #[test]
    #[ignore = "leaves an empty file in the Trash"]
    fn trash_takes_a_file() {
        let home = crate::platform::folder_path("Home").unwrap();
        let file = home.join("openfall-trash-test.txt");
        std::fs::write(&file, "").unwrap();
        let job = |take: Vec<PathBuf>, trash| Job { line: "trash ~/openfall-trash-test.txt".into(), programs: vec!["trash".into()], take, trash, ..Default::default() };
        let ran = run(&job(vec![], false), &home, &|| false).unwrap();
        println!("without a yes: {:?} {}", ran.code, String::from_utf8_lossy(&ran.err).trim());
        assert!(file.exists());
        let ran = run(&job(vec![file.clone()], true), &home, &|| false).unwrap();
        println!("with one: {:?} {}", ran.code, String::from_utf8_lossy(&ran.err).trim());
        let gone = !file.exists();
        let _ = std::fs::remove_file(&file);
        assert!(gone);
    }
    /// What the sandbox lets the programs that only tell something do. Prints no names: how each of them ended.
    #[test]
    #[ignore = "asks this very computer"]
    fn what_tells_something_works_in_there() {
        let home = crate::platform::folder_path("Home").unwrap();
        for line in ["df -h /", "pmset -g batt", "system_profiler SPHardwareDataType", "system_profiler SPDisplaysDataType", "sysctl -n machdep.cpu.brand_string", "vm_stat", "uptime", "ipconfig getifaddr en0", "ifconfig en0", "networksetup -getairportnetwork en0", "networksetup -listallhardwareports", "hostname", "whoami", "id -un",
            "osascript -e \"get volume settings\"", "mdfind -count kind:pdf", "mdfind -onlyin ~/Documents -count kind:folder", "mdls -name kMDItemKind /System/Library/CoreServices/DefaultDesktop.heic", "du -sh ~/Documents", "ls ~/Desktop | wc -l", "ls ~/Downloads | wc -l", "cal", "date", "sw_vers", "netstat -rn | head -3", "echo '{\"a\":1}' | jq .a", "which trash", "expr 3 \\* 4", "echo 'scale=2; 10/3' | bc", "mdutil -s /", "afinfo /System/Library/Sounds/Ping.aiff | head -3"] {
            let plan = crate::engine::shell::plan(line).unwrap();
            let begun = Instant::now();
            let ran = run(&Job { line: line.into(), programs: plan.programs, ..Default::default() }, &home, &|| false).unwrap();
            println!("{:>4} ms code {:?} {:>5} bytes{} | {line}", begun.elapsed().as_millis(), ran.code, ran.out.len(), if ran.err.is_empty() { String::new() } else { format!(" ERR {}", String::from_utf8_lossy(&ran.err).lines().next().unwrap_or_default().chars().take(100).collect::<String>()) });
        }
    }
    #[test]
    fn pictures_are_converted_in_place_of_clicking() {
        let from = Path::new("/System/Library/CoreServices/DefaultDesktop.heic");
        let h = Home::new("heic");
        if std::fs::copy(from, h.at("Desktop/pic.heic")).is_err() { return; }
        let (_, err, code) = h.run("for f in ~/Desktop/*.heic; do sips -Z 200 -s format jpeg \"$f\" --out \"${f%.*}.jpg\"; done", &["Desktop"], &[], &[]);
        assert!(code == Some(0) && std::fs::read(h.at("Desktop/pic.jpg")).is_ok_and(|b| b.starts_with(&[0xff, 0xd8])), "{err}");
    }
}
