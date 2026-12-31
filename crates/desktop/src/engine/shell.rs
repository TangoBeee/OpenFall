//! `run`: commands of the system, for what takes many clicks by hand: how much room is left, the
//! largest files, putting files into folders, converting pictures.
//!
//! What a command can do is decided by the sandbox it runs in (`platform/mac/shell.rs`): no network,
//! nothing changed or removed that was there, nothing read that the person did not name, and no other
//! programs than those known here. This file reads the line, to find out what the person is asked
//! before. A line it reads wrongly can do no more than that sandbox lets it.
use crate::platform::files::{parts, plainly, single};
use std::path::{Path, PathBuf};

/// They tell what things are called, how large and how old they are, or something of the computer; or
/// make something new and empty.
const TELL: &[&str] = &["ls", "du", "df", "stat", "find", "mdls", "mdfind", "date", "cal", "uname", "sw_vers", "uptime", "whoami", "id", "hostname", "vm_stat", "pmset", "system_profiler", "sysctl",
    "ifconfig", "ipconfig", "netstat", "networksetup", "basename", "dirname", "echo", "printf", "true", "false", "test", "[", "seq", "jot", "expr", "bc", "which", "sleep", "cd", "pwd", "mdutil", "mkdir", "touch",
    "ln", "osascript", "export", "set", "wait", "read", "shift", "exit", "return", "break", "continue", "local", ":"];
/// They read what is in the files they are given. Some write something new from it.
const READ: &[&str] = &["file", "wc", "head", "tail", "cat", "sort", "uniq", "cut", "tr", "grep", "egrep", "fgrep", "awk", "sed", "diff", "cmp", "md5", "cksum", "column", "nl", "rev", "paste", "join", "comm",
    "fold", "fmt", "textutil", "sips", "cp", "ditto", "zip", "tar", "gzip", "gunzip", "unzip", "zipinfo", "split", "iconv", "afconvert", "avconvert", "afinfo", "qlmanage", "jq", "tee", "xargs", "mv", "rmdir", "trash"];

/// With these `find` starts another program.
const STARTS: [&str; 4] = ["-exec", "-execdir", "-ok", "-okdir"];

/// Programs that are never started from here, and what to do instead.
fn never(name: &str) -> Option<&'static str> {
    Some(match name {
        "sudo" | "su" | "doas" | "login" | "passwd" => "Nothing is run as the administrator.",
        "rm" | "srm" | "unlink" | "shred" => "Nothing is deleted for good. Use trash instead of rm: that can be taken back.",
        "curl" | "wget" | "ssh" | "scp" | "sftp" | "nc" | "ftp" | "telnet" | "ping" | "dig" | "nslookup" | "host" | "whois" | "traceroute" => "Commands have no internet here. Open it with goto, or read what a page says, also what it only draws, with web and its address: web \"example.com/page\".",
        "kill" | "killall" | "pkill" | "ps" | "top" => "Commands do not see other programs. quit \"Name\" ends an app, and open \"Name\" starts it or brings it to the front.",
        "mount" => "ls /Volumes shows what is mounted.",
        "defaults" => "Read a value with plutil -extract <key> raw <file.plist>. Settings are changed in the app or with open \"… settings\".",
        "hdiutil" | "installer" => "To install a download, give its file name to open, as in open \"Name.dmg\": it waits until all of it is there, puts the app in Applications and starts it.",
        "shutdown" | "reboot" | "halt" | "dd" | "diskutil" | "umount" | "fsck" | "newfs" | "csrutil" | "nvram" | "bless" | "spctl" | "tccutil" | "launchctl" | "crontab" | "at" | "batch" | "dscl" | "systemsetup" | "scutil"
            | "chown" | "chflags" | "security" => "The system itself is not changed by commands. Use its settings: open \"… settings\".",
        "open" => "Use the command open of your own, without run.",
        "pbpaste" | "pbcopy" => "The clipboard is not touched by commands. Use key cmd+c and cmd+v.",
        "screencapture" => "Use look.",
        "caffeinate" | "nohup" | "disown" | "bg" => "Nothing goes on in the background after a command.",
        _ => return None,
    })
}

/// What a line would do, as far as its words tell.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// The programs it starts, each once.
    pub programs: Vec<String>,
    /// The places in the file system that it speaks of, as they are written.
    pub places: Vec<String>,
    /// Where it puts things: the last name of a cp or mv, what comes after --out.
    pub targets: Vec<String>,
    /// Files it writes to by a > or the like.
    pub writes: Vec<String>,
    /// It reads what is in those places, and not only what they are called.
    pub reads: bool,
    /// It moves or renames.
    pub moves: bool,
    /// It puts something in the Trash.
    pub trashes: bool,
    /// What changes or removes something that is there.
    pub changes: Option<String>,
    /// What cannot be told from here.
    pub unknown: Option<String>,
    /// The folder that a cd went to, and how deep in lines inside of lines this is.
    dir: Option<String>,
    deep: u8,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok { Word(String, bool), Op(String) }
use Tok::{Op, Word};

/// Up to the bracket that closes the one before `from`.
fn closing(c: &[char], from: usize, open: char, close: char) -> Option<usize> {
    let (mut deep, mut quote, mut i) = (1, None, from);
    while i < c.len() {
        match (quote, c[i]) {
            (_, '\\') => i += 1,
            (Some(q), x) => if q == x { quote = None; },
            (None, x @ ('\'' | '"')) => quote = Some(x),
            (None, x) if x == open => deep += 1,
            (None, x) if x == close => { deep -= 1; if deep == 0 { return Some(i); } }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The words and signs of a line, and the lines inside it: "$(…)".
fn tokens(line: &str) -> Option<(Vec<Tok>, Vec<String>)> {
    let c: Vec<char> = line.chars().collect();
    let (mut out, mut inner, mut word, mut open, mut there) = (vec![], vec![], String::new(), false, false);
    let (mut i, mut quoted) = (0, false);
    macro_rules! end { () => { if std::mem::take(&mut there) { out.push(Word(std::mem::take(&mut word), std::mem::take(&mut open))); } }; }
    while i < c.len() {
        let (x, next) = (c[i], c.get(i + 1).copied().unwrap_or(' '));
        match x {
            '"' => { quoted = !quoted; there = true; }
            '\'' if !quoted => { let to = (i + 1..c.len()).find(|&j| c[j] == '\'')?; word.extend(&c[i + 1..to]); (i, there) = (to, true); }
            '\\' => { if next != '\n' { word.push(next); there = true; } i += 1; }
            '$' if next == '(' => {
                let to = closing(&c, i + 2, '(', ')')?;
                // Sums, "$((1 + 2))", start nothing.
                if c.get(i + 2) != Some(&'(') { inner.push(c[i + 2..to].iter().collect()); }
                (i, open, there) = (to, true, true);
            }
            '`' => { let to = (i + 1..c.len()).find(|&j| c[j] == '`')?; inner.push(c[i + 1..to].iter().collect()); (i, open, there) = (to, true, true); }
            '$' if next == '{' => {
                let to = closing(&c, i + 2, '{', '}')?;
                if c[i + 2..to].iter().collect::<String>() == "HOME" && (word.is_empty() || word.ends_with('=')) { word.push('~'); } else { open = true; }
                (i, there) = (to, true);
            }
            '$' if next.is_alphanumeric() || matches!(next, '_' | '@' | '*' | '#' | '?') => {
                let to = if next.is_alphanumeric() || next == '_' { (i + 1..c.len()).find(|&j| !(c[j].is_alphanumeric() || c[j] == '_')).unwrap_or(c.len()) } else { i + 2 };
                if c[i + 1..to].iter().collect::<String>() == "HOME" && (word.is_empty() || word.ends_with('=')) { word.push('~'); } else { open = true; }
                (i, there) = (to - 1, true);
            }
            _ if quoted => word.push(x),
            '#' if !there => { while i + 1 < c.len() && c[i + 1] != '\n' { i += 1; } }
            '\n' => { end!(); out.push(Op(";".into())); }
            x if x.is_whitespace() => end!(),
            ';' | '|' | '&' | '(' | ')' | '<' | '>' => {
                // The number in "2>" belongs to it.
                if matches!(x, '<' | '>') && there && word.chars().all(|d| d.is_ascii_digit()) { word.clear(); there = false; }
                end!();
                let two: String = [x, next].iter().collect();
                if ["&&", "||", ";;", ">>", "<<", "<(", ">(", "&>", ">&", "|&"].contains(&two.as_str()) { out.push(Op(two)); i += 1; } else { out.push(Op(x.into())); }
            }
            _ => { word.push(x); there = true; }
        }
        i += 1;
    }
    if quoted { return None; }
    end!();
    Some((out, inner))
}

/// Is this a place in the file system: "~/Desktop", "/Users/me/a.txt", "Documents/plan.pdf"?
fn place(word: &str) -> bool {
    !word.starts_with('-') && (word == "~" || word.starts_with("~/") || word.starts_with('/') || word.starts_with("./") || word.contains('/') && !word.contains(['{', '}', '(', '^', '\\', '=']) && !word.contains("  ")
        || crate::platform::home_folder(word).is_some() && word.starts_with(char::is_uppercase))
}

impl Plan {
    fn unsure(&mut self, why: &str) { self.unknown.get_or_insert_with(|| why.to_string()); }
    fn change(&mut self, what: &str) { self.changes.get_or_insert_with(|| what.to_string()); }

    /// A word that names a file: as it stands, or in the folder that a cd went to.
    fn placed(&self, word: &str) -> Option<String> {
        if place(word) && !word.starts_with("./") && (word.starts_with(['~', '/']) || self.dir.is_none()) { return Some(word.into()); }
        let dir = self.dir.as_ref()?;
        (!word.is_empty() && !word.starts_with('-') && word.chars().count() < 200 && !word.contains(['{', '}', '$', '|', '(', '^', '\\', '\n', ';', '=', ':'])).then(|| format!("{}/{word}", dir.trim_end_matches('/')))
    }

    fn line(&mut self, line: &str) -> Result<(), String> {
        let Some((all, inner)) = tokens(line).filter(|_| self.deep < 5) else { self.unsure("a line that cannot be followed"); return Ok(()) };
        self.deep += 1;
        self.walk(&all)?;
        // After it: a cd counts for them too.
        for line in inner { self.line(&line)?; }
        self.deep -= 1;
        Ok(())
    }
    fn walk(&mut self, all: &[Tok]) -> Result<(), String> {
        let (mut i, mut start) = (0, true);
        while i < all.len() {
            let word = match &all[i] {
                Op(op) => {
                    let target = match all.get(i + 1) { Some(Word(w, open)) => Some((w.clone(), *open)), _ => None };
                    match op.as_str() {
                        "&" => return Err("Nothing goes on in the background after a command.".into()),
                        "<<" | "<(" | ">(" | ";;" => self.unsure("a line that cannot be followed"),
                        ">" | ">>" | "&>" => { if let Some((to, open)) = target { self.wrote(&to, open); i += 1; } }
                        // "2>&1"
                        ">&" => i += 1,
                        "<" => { if let Some((from, _)) = target { self.places.extend(self.placed(&from)); self.reads = true; i += 1; } }
                        _ => start = true,
                    }
                    i += 1;
                    continue;
                }
                Word(w, open) => (w.as_str(), *open),
            };
            if !start { i += 1; continue; }
            match word.0 {
                "if" | "then" | "elif" | "else" | "fi" | "while" | "until" | "do" | "done" | "{" | "}" | "!" | "time" => { i += 1; continue; }
                "for" => {
                    // The words after "in" are what it goes through.
                    i += 2;
                    while let Some(Word(w, _)) = all.get(i) { if w != "in" { self.places.extend(self.placed(w)); } i += 1; }
                    continue;
                }
                "case" | "select" | "function" | "eval" | "exec" | "source" | "." | "trap" | "alias" => self.unsure(&format!("the word {}", word.0)),
                _ => {}
            }
            if let Some((name, value)) = word.0.split_once('=').filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_')) {
                // "IFS= read -r f" is for that one read, and the language of a sort changes only its order.
                let slight = name == "IFS" && matches!(all.get(i + 1), Some(Word(w, false)) if w == "read") || name.starts_with("LC_");
                if !slight && name.chars().all(|c| !c.is_lowercase()) && (["PATH", "IFS", "ENV", "HOME", "SHELLOPTS"].contains(&name) || name.contains("_")) { self.unsure(&format!("a change of {name}")); }
                if place(value) || value.contains(['.', '*']) { self.places.extend(self.placed(value)); }
                i += 1;
                continue;
            }
            // A program, with all up to the next sign.
            let mut args = vec![];
            i += 1;
            while let Some(tok) = all.get(i) {
                match tok {
                    Word(w, open) => args.push((w.clone(), *open)),
                    Op(op) if [">", ">>", "&>", "<", ">&"].contains(&op.as_str()) => {
                        if let Some(Word(w, open)) = all.get(i + 1) { match op.as_str() { "<" => { self.places.extend(self.placed(w)); self.reads = true; } ">&" => {} _ => self.wrote(w, *open) } i += 1; }
                    }
                    Op(op) if op == "(" => { self.unsure("a line that cannot be followed"); break; }
                    _ => break,
                }
                i += 1;
            }
            start = false;
            self.program(word.0, word.1, &args, false)?;
        }
        Ok(())
    }
    fn wrote(&mut self, to: &str, open: bool) { if open { self.unsure("a file whose name is made up on the way"); } else if to != "/dev/null" { self.writes.push(self.placed(to).unwrap_or(to.into())); } }

    /// One program and its words. With `fed` it gets more of them from what came before.
    fn program(&mut self, called: &str, open: bool, args: &[(String, bool)], fed: bool) -> Result<(), String> {
        let name = called.rsplit('/').next().unwrap_or(called);
        let system = !called.contains('/') || ["/bin/", "/usr/bin/", "/usr/sbin/", "/sbin/"].iter().any(|dir| called.strip_prefix(dir) == Some(name));
        if let Some(why) = never(name) { return Err(why.into()); }
        let has = |flags: &[&str]| args.iter().any(|(a, _)| flags.contains(&a.as_str()));
        // Flags of one letter may be written together: "-xzf".
        let letter = |l: char| args.iter().any(|(a, _)| a.starts_with('-') && !a.starts_with("--") && a[1..].chars().take_while(|c| c.is_alphabetic()).any(|c| c == l));
        if ["command", "nice", "builtin"].contains(&name) {
            let at = args.iter().position(|(a, _)| !a.starts_with('-') && a.parse::<i32>().is_err());
            return match at { Some(at) => self.program(&args[at].0, args[at].1, &args[at + 1..], fed), None => Ok(()) };
        }
        if name == "cd" {
            self.dir = args.iter().find(|(a, _)| !a.starts_with('-')).filter(|a| !a.1).and_then(|(a, _)| self.placed(a));
            if !self.programs.iter().any(|p| p == name) { self.programs.push(name.into()); }
            return Ok(());
        }
        if matches!(name, "sh" | "bash") && system {
            if let [(flag, false), (line, false), ..] = args { if flag == "-c" { return self.line(line); } }
        }
        let known = TELL.contains(&name) || READ.contains(&name);
        if !known || !system || open { self.unsure(&format!("the program {}", if open { "that is named on the way" } else { name })); }
        if !self.programs.iter().any(|p| p == name) { self.programs.push(name.into()); }
        // Of the others only what is written out counts as a place: "echo done", "date +%F".
        let files = (READ.contains(&name) && name != "tr") || matches!(name, "ls" | "du" | "stat" | "find" | "mdls" | "mkdir" | "touch" | "ln" | "test" | "[");
        let at = aim(name, args, fed);
        // What comes after these belongs to the program that they start.
        let own = match name { "find" => args.iter().position(|(a, _)| STARTS.contains(&a.as_str())).unwrap_or(args.len()), "xargs" => 0, _ => args.len() };
        let mut read = false;
        for (i, (a, _)) in args[..own].iter().enumerate() {
            let Some(there) = (if files { self.placed(a) } else { place(a).then(|| a.clone()) }) else { continue };
            if at == Some(i) { self.targets.push(there); } else { self.places.push(there); read = true; }
        }
        if READ.contains(&name) && !matches!(name, "mv" | "rmdir" | "trash") && (fed || read || args.iter().enumerate().any(|(i, a)| a.1 && at != Some(i))) { self.reads = true; }
        match name {
            "mv" => { self.moves = true; if letter('f') { self.change("mv -f, which may replace files"); } }
            "trash" => self.trashes = true,
            "rmdir" => self.change("rmdir, which removes empty folders"),
            "sed" if letter('i') || args.iter().any(|(a, _)| a.starts_with("--in-place")) => self.change("sed -i, which changes files"),
            "sips" if !has(&["--out", "-o"]) && args.iter().any(|(a, _)| a.starts_with('-') && !matches!(a.as_str(), "-g" | "--getProperty" | "-1" | "--oneLine")) => self.change("sips without --out, which changes the pictures themselves"),
            "gzip" | "gunzip" if !letter('k') && !letter('c') => self.change(&format!("{name}, which replaces the file by another")),
            "zip" if letter('m') || letter('d') => self.change("zip, which removes files"),
            "ln" if letter('f') => self.change("ln -f, which may replace files"),
            "sort" if letter('o') => self.writes.extend(args.iter().skip_while(|(a, _)| !a.starts_with("-o")).nth(1).map(|(a, _)| a.clone())),
            "tee" => { for (a, open) in args.iter().filter(|(a, _)| !a.starts_with('-')) { self.wrote(a, *open); } }
            "find" => {
                if has(&["-delete"]) { self.change("find -delete, which removes files"); }
                if args.iter().any(|(a, _)| a.starts_with("-fprint") || a == "-fls") { self.unsure("find with a list of its own"); }
                for (at, _) in args.iter().enumerate().filter(|(_, (a, _))| STARTS.contains(&a.as_str())) {
                    let rest: Vec<_> = args[at + 1..].iter().take_while(|(a, _)| a != ";" && a != "+").cloned().collect();
                    if let Some(((called, open), rest)) = rest.split_first() { self.program(called, *open, rest, true)?; }
                }
            }
            "xargs" => {
                // Its own flags, and the numbers and names that go with them.
                let mut at = 0;
                while let Some((a, _)) = args.get(at).filter(|(a, _)| a.starts_with('-')) { at += if matches!(a.as_str(), "-n" | "-I" | "-L" | "-P" | "-J" | "-R" | "-S" | "-s" | "-E") { 2 } else { 1 }; }
                if let Some((called, open)) = args.get(at) { self.program(called, *open, &args[at + 1..], true)?; }
            }
            "pmset" if !matches!(args.first(), Some((a, _)) if a == "-g") => return Err("The power settings are changed in their page: open \"battery settings\".".into()),
            "sysctl" if letter('w') || args.iter().any(|(a, _)| a.contains('=')) => return Err("The system itself is not changed by commands.".into()),
            "networksetup" if !args.first().is_some_and(|(a, _)| a.starts_with("-get") || a.starts_with("-list")) => return Err("The network is changed in its settings: open \"network settings\".".into()),
            "osascript" => {
                let script = args.iter().filter(|(a, _)| a != "-e").map(|(a, open)| if *open { "?".into() } else { plainly(a.trim()) }).collect::<Vec<_>>();
                let fine = |s: &String| { let s = s.as_str(); s == "get volume settings" || s == "output volume of (get volume settings)" || s.strip_prefix("set volume ").is_some_and(|r| r.split_whitespace().all(|w| w.parse::<f32>().is_ok() || ["output", "input", "alert", "volume", "muted", "true", "false", "with", "without"].contains(&w))) };
                if script.is_empty() || !script.iter().all(fine) { return Err("Other apps are not told what to do by scripts. Only the volume is: osascript -e \"set volume output volume 30\". Use menu, or do it by hand.".into()); }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Which of its words says where the program puts things.
fn aim(name: &str, args: &[(String, bool)], fed: bool) -> Option<usize> {
    let after = |flags: &[&str]| args.iter().position(|(a, _)| flags.contains(&a.as_str())).map(|i| i + 1).filter(|i| *i < args.len());
    let plain: Vec<usize> = args.iter().enumerate().filter(|(_, (a, _))| !a.starts_with('-')).map(|(i, _)| i).collect();
    match name {
        "cp" | "mv" | "ditto" | "ln" => plain.last().copied().filter(|_| plain.len() > 1 || fed),
        "zip" => plain.first().copied(),
        "sips" => after(&["--out", "-o"]),
        "textutil" => after(&["-output", "-outputdir"]),
        "unzip" => after(&["-d"]),
        "avconvert" => after(&["--output", "-o"]),
        "qlmanage" => after(&["-o"]),
        _ => None,
    }
}

/// What this line would do. The error is for one that is never run, and says what to do instead.
pub fn plan(line: &str) -> Result<Plan, String> {
    if line.trim().is_empty() { return Err("There is no command to run.".into()); }
    if line.chars().count() > 2000 || line.chars().any(|c| c.is_control() && c != '\n' && c != '\t') { return Err("That command is too long, or has signs in it that cannot be shown.".into()); }
    let mut plan = Plan::default();
    if let Some(s) = line.strip_prefix("files ") { return Ok(crate::platform::file_step::Action::parse(s)?.plan()); }
    plan.line(line)?;
    for list in [&mut plan.places, &mut plan.targets, &mut plan.writes] { let mut seen = std::collections::HashSet::new(); list.retain(|p| seen.insert(p.clone())); }
    if plan.programs.is_empty() && plan.unknown.is_none() { return Err("There is no command in that.".into()); }
    Ok(plan)
}

/// Where a written place is, from the home folder on. The part from its first sign that stands for
/// other letters ("*") is kept apart.
pub fn located(place: &str, home: &Path) -> (PathBuf, Option<String>) {
    let written = if place == "~" { home.to_path_buf() } else if let Some(rest) = place.strip_prefix("~/") { home.join(rest) } else { home.join(place) };
    let (mut path, mut rest) = (PathBuf::new(), Vec::<String>::new());
    // By its parts, not by its letters: a whole path on Windows starts with "\\?\", and that is no sign for others.
    for part in written.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => { if rest.pop().is_none() { path.pop(); } }
            std::path::Component::Normal(name) if !rest.is_empty() || name.to_string_lossy().contains(['*', '?', '[']) => rest.push(name.to_string_lossy().into_owned()),
            part => path.push(part),
        }
    }
    (path, (!rest.is_empty()).then(|| rest.join("/")))
}

const SMALL: &[&str] = &["the", "and", "file", "files", "folder", "folders", "all", "new", "from", "with", "into", "for", "that", "this", "them", "are", "how", "what", "users", "copy"];
/// The part of a place that the person spoke of: "how many words are in my essay" names
/// ~/Documents/essay.txt, and "on my desktop" all that is there. None when they named none of it.
pub fn named(at: &Path, rest: Option<&str>, home: &Path, said: &str) -> Option<PathBuf> {
    let words: Vec<String> = plainly(said).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2 && !SMALL.contains(w)).map(|w| single(w).to_string()).collect();
    let spoken = |name: &str| parts(name).iter().any(|p| words.iter().any(|w| w == single(p)));
    let below = at.strip_prefix(home).ok()?;
    let mut path = home.to_path_buf();
    for part in below.components() {
        path.push(part);
        if spoken(&part.as_os_str().to_string_lossy()) { return Some(path); }
    }
    let mut path = at.to_path_buf();
    for part in rest.into_iter().flat_map(|r| r.split('/')) {
        path.push(part);
        if spoken(part) { return Some(path); }
    }
    None
}

/// Is this about files or the computer itself? What a page asks for has no such words in it.
pub fn about(said: &str) -> bool {
    const WORDS: &[&str] = &["file", "folder", "directory", "disk", "drive", "space", "storage", "mac", "macbook", "computer", "laptop", "machine", "system", "desktop", "download", "document", "screenshot", "picture", "photo", "image", "video",
        "recording", "movie", "song", "music", "pdf", "zip", "unzip", "archive", "compress", "convert", "resize", "rename", "organize", "organise", "tidy", "size", "biggest", "largest", "heaviest", "memory", "ram", "cpu", "processor", "battery", "ip", "wifi",
        "network", "uptime", "version", "macos", "volume", "louder", "quieter", "mute", "unmute", "sound", "command", "terminal", "script", "duplicate", "trash", "spreadsheet", "csv", "word", "line", "count", "gb", "mb", "gigabyte"];
    let all = plainly(said);
    let all: Vec<&str> = all.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    all.iter().enumerate().any(|(i, w)| (WORDS.contains(w) || WORDS.contains(&single(w))) && !of_the_answer(&all, i))
}
/// "Tell me in one short line each", "in simple words", "read it word for word": how long the answer is to
/// be, and nothing in a file.
fn of_the_answer(all: &[&str], i: usize) -> bool {
    const HOW: &[&str] = &["short", "simple", "single", "quick", "brief", "plain", "easy", "clear", "small"];
    const MANY: &[&str] = &["a", "an", "one", "two", "three", "four", "five", "six", "ten", "few", "couple", "some"];
    if !matches!(single(all[i]), "line" | "word") && !matches!(all[i], "line" | "word") { return false; }
    if all.get(i + 1).is_some_and(|w| matches!(*w, "by" | "for")) && all.get(i + 2) == Some(&all[i]) || i > 1 && all[i - 2] == all[i] && matches!(all[i - 1], "by" | "for") { return true; }
    let mut at = i;
    while at > 0 && HOW.contains(&all[at - 1]) { at -= 1; }
    let how = at < i;
    let from = at;
    while at > 0 && (MANY.contains(&all[at - 1]) || all[at - 1].parse::<u32>().is_ok()) { at -= 1; }
    if at == from && !how { return false; }
    at > 0 && matches!(all[at - 1], "in" | "with" | "using" | "than" | "under" | "within") || all.get(i + 1).is_some_and(|w| matches!(*w, "each" | "per" | "summary" | "summaries" | "answer" | "answers" | "reply" | "about" | "for" | "description"))
}
/// Does the person want things moved or called something else?
pub fn wants_moved(said: &str) -> bool {
    const WORDS: &[&str] = &["move", "moving", "put", "rename", "renaming", "organize", "organise", "organizing", "organising", "sort", "sorting", "tidy", "clean", "arrange", "group", "collect", "gather", "separate", "shift", "file", "call", "name", "declutter"];
    plainly(said).split(|c: char| !c.is_alphanumeric()).any(|w| WORDS.contains(&w))
}

pub fn searches_home(line: &str, home: &Path) -> bool {
    let mut words = line.split_whitespace().map(|w| w.trim_matches(['"', '\'']));
    while let Some(w) = words.next() {
        if w.rsplit('/').next() == Some("find") {
            let root = words.find(|w| !matches!(*w, "-L" | "-H" | "-P")).unwrap_or(".");
            let root = root.trim_end_matches('/');
            if matches!(root, "~" | "$HOME" | "${HOME}" | ".") || Path::new(root) == home { return true; }
        }
    }
    false
}

#[test]
fn local_hearing_shell_search_scope() {
    let home = Path::new("/home/test");
    for line in ["find $HOME -name x", "find ~", "find /home/test/", "find ."] { assert!(searches_home(line, home)); }
    assert!(!searches_home("find ~/Downloads", home));
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Job {
    pub review: crate::platform::portable::Review,
    pub line: String,
    /// What may be started. Empty: anything, because the person said yes to it.
    pub programs: Vec<String>,
    /// Places whose files may be read.
    pub read: Vec<PathBuf>,
    /// Places from which things may be taken away: moved, or renamed.
    pub take: Vec<PathBuf>,
    /// Places where all may be changed: new ones, and those the person said yes to.
    pub change: Vec<PathBuf>,
    pub trash: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(line: &str) -> Plan { plan(line).unwrap_or_else(|e| panic!("{line}: {e}")) }

    #[test]
    fn what_only_tells_or_makes_new_things_is_plain() {
        for line in ["df -h /", "du -sh ~/Downloads/* | sort -h | tail -5", "ls -la ~/Desktop", "mkdir -p ~/Desktop/Screenshots", "find ~/Documents -name '*.pdf' -size +10M", "sw_vers", "system_profiler SPHardwareDataType | grep Memory",
            "sips -s format jpeg ~/Desktop/a.heic --out ~/Desktop/a.jpg", "for f in ~/Desktop/*.heic; do sips -s format jpeg \"$f\" --out \"${f%.*}.jpg\"; done", "cd ~/Desktop && wc -w essay.txt", "zip -r ~/Desktop/all.zip ~/Desktop/Shots",
            "textutil -convert txt -stdout ~/Documents/essay.docx | wc -w", "osascript -e \"set volume output volume 30\"", "osascript -e 'set volume with output muted'", "echo $((3 * 4)) # a sum", "ls ~/Desktop 2>/dev/null | wc -l", "ls ~/x 2>&1 | head -3",
            "find ~/Pictures -name '*.png' -exec sips -g pixelWidth {} \\;", "find ~/Documents -name '*.txt' -print0 | xargs -0 wc -w", "n=$(ls ~/Desktop | wc -l); echo \"$n files\"", "cp ~/Desktop/a.txt ~/Documents/", "if [ -d ~/Desktop/Shots ]; then ls ~/Desktop/Shots; fi",
            "pmset -g batt", "networksetup -getairportnetwork en0", "/usr/bin/du -sh ~/Documents", "command ls ~", "cd ~/Desktop && for f in *.heic; do sips -s format jpeg \"$f\" --out \"${f%.*}.jpg\"; done", "ls ~/Desktop | while IFS= read -r f; do echo \"$f\"; done", "du -sk ~/Documents/* | LC_ALL=C sort -n", "find ~/Desktop -name '*.txt' -exec sh -c 'wc -w \"$1\"' _ {} \\;"] {
            let plan = p(line);
            assert!(plan.unknown.is_none() && plan.changes.is_none() && !plan.moves && !plan.trashes, "{line}: {plan:?}");
        }
    }
    #[test]
    fn what_changes_something_or_is_not_known_is_told() {
        for (line, what) in [("sed -i '' 's/a/b/' ~/x.txt", "sed -i"), ("find ~/Desktop -name '*.tmp' -delete", "find -delete"), ("sips -Z 800 ~/Desktop/a.jpg", "sips without --out"), ("gzip ~/a.txt", "gzip"), ("mv -f ~/a ~/b", "mv -f"), ("rmdir ~/empty", "rmdir"), ("zip -m ~/a.zip ~/b", "zip")] {
            assert!(p(line).changes.is_some_and(|c| c.starts_with(what)), "{line}");
        }
        for line in ["python3 ~/x.py", "ffmpeg -i ~/a.mov ~/a.mp4", "find ~ -exec python3 {} \\;", "ls ~ | xargs node", "$(echo rm) ~/x", "`which python3` -c 1", "eval ls", "PATH=/tmp ls", "IFS=x; ls ~", "IFS=x ls ~", "DYLD_INSERT_LIBRARIES=/tmp/a ls", "cat <<END\nx\nEND", "~/bin/tool", "/opt/homebrew/bin/jq . ~/a.json", "\"$X\" ~/a", "sh -c \"$X\"", "zsh -c ls",
            "echo hi > \"$f\"", "f() { ls; }; f", "ls \"unclosed", "env ls"] { assert!(p(line).unknown.is_some(), "{line}: {:?}", p(line)); }
        assert!(p("mv ~/Desktop/Screenshot*.png ~/Desktop/Shots/").moves && p("trash ~/Desktop/old.txt").trashes);
        let found = p("find ~/Desktop -name 'Screenshot*' -exec mv {} ~/Desktop/Shots/ \\;");
        assert!(found.moves && found.unknown.is_none() && found.places == ["~/Desktop"] && found.targets == ["~/Desktop/Shots/"], "{found:?}");
        let each = p("mkdir -p ~/Desktop/Shots && find ~/Desktop -maxdepth 1 -type f \\( -iname 'Screenshot*' -o -iname 'Screen Shot*' \\) -print0 | while IFS= read -r -d '' f; do mv -n \"$f\" ~/Desktop/Shots/; done");
        assert!(each.moves && each.unknown.is_none() && each.changes.is_none(), "{each:?}");
        assert_eq!(p("ls ~ > ~/Desktop/list.txt").writes, ["~/Desktop/list.txt"]);
        assert_eq!(p("ls ~ | tee ~/Desktop/list.txt").writes, ["~/Desktop/list.txt"]);
    }
    #[test]
    fn some_are_never_run() {
        for line in ["sudo ls", "rm -rf ~/Desktop", "ls && rm ~/x", "find ~ -name x -exec rm {} \\;", "ls | xargs rm", "echo $(rm ~/x)", "curl https://example.org", "defaults write com.apple.dock x 1", "launchctl list", "kill -9 1", "sleep 100 &", "pmset sleepnow", "sysctl -w a=1",
            "networksetup -setairportpower en0 off", "osascript -e 'tell application \"Finder\" to quit'", "osascript -e \"$x\"", "osascript ~/x.scpt", "open -a Notes", "pbpaste", "", "   ", "command rm ~/x", "/bin/rm ~/x", "if true; then rm ~/x; fi", "# nothing"] {
            assert!(plan(line).is_err(), "{line}: {:?}", plan(line));
        }
        assert!(plan("rm ~/x").unwrap_err().contains("trash"));
    }
    #[test]
    fn whether_it_reads_what_is_in_the_files() {
        for (line, reads) in [("ls ~/Desktop | wc -l", false), ("du -sh ~/* | sort -h | tail -3", false), ("cat ~/a.txt", true), ("grep -r cat ~/Documents", true), ("wc -w < ~/a.txt", true), ("find ~ -name '*.txt' | xargs cat", true), ("find ~ -name a -exec head {} \\;", true),
            ("cd ~/Documents && cat plan.txt", true), ("for f in ~/Desktop/*; do cat \"$f\"; done", true), ("mkdir ~/x", false), ("mv ~/a ~/b", false), ("df -h | awk '{print $4}'", false)] { assert_eq!(p(line).reads, reads, "{line}: {:?}", p(line)); }
        let copy = p("cp ~/Desktop/a.txt Documents/b.txt $HOME/c /tmp/d");
        assert_eq!((copy.places, copy.targets), (["~/Desktop/a.txt", "Documents/b.txt", "~/c"].map(String::from).to_vec(), vec!["/tmp/d".to_string()]));
        // In the folder that it went to, and by way of a name of its own.
        let zip = p("cd ~/Desktop && zip -r invoices.zip invoices ../Documents/a.pdf");
        assert_eq!((zip.places, zip.targets, zip.reads), (["~/Desktop/invoices", "~/Desktop/../Documents/a.pdf"].map(String::from).to_vec(), vec!["~/Desktop/invoices.zip".to_string()], true));
        assert_eq!(p("cd ~/Documents; for f in *.txt; do wc -w \"$f\"; done; echo $(cat plan.md)").places, ["~/Documents/*.txt", "~/Documents/plan.md"]);
        assert_eq!(p("d=\"$HOME/Desktop/in\"; o=\"${HOME}/Desktop/out.zip\"; ditto -c -k \"$d\" \"$o\"").places, ["~/Desktop/in", "~/Desktop/out.zip"]);
        assert!(!p("cd ~/Documents && ls -la").reads);
        assert_eq!(p("grep -E '^a/b' ~/x.txt | awk '{print $1/2}'").places, ["~/x.txt"]);
    }
    // Windows writes its paths another way, and Openfall runs no commands there.
    #[cfg(not(windows))]
    #[test]
    fn what_the_person_spoke_of() {
        let home = Path::new("/home/me");
        let part = |place: &str, said: &str| { let (at, rest) = located(place, home); named(&at, rest.as_deref(), home, said).map(|p| p.display().to_string()) };
        assert_eq!(part("~/Desktop/a.txt", "sort the files on my desktop").as_deref(), Some("/home/me/Desktop"));
        assert_eq!(part("~/Documents/Work/essay.docx", "how many words are in my essay?").as_deref(), Some("/home/me/Documents/Work/essay.docx"));
        assert_eq!(part("~/Downloads/invoice*.pdf", "zip the invoices").as_deref(), Some("/home/me/Downloads/invoice*.pdf"));
        assert_eq!(part("Documents/a.txt", "what is in my documents").as_deref(), Some("/home/me/Documents"));
        for (place, said) in [("~/Documents/secret.txt", "summarize this page"), ("~", "how much space is on my mac"), ("/etc/hosts", "show the hosts"), ("~/files/x", "count the files")] { assert_eq!(part(place, said), None, "{place}"); }
        assert_eq!(located("~/Pictures/*/a?.png", home), ("/home/me/Pictures".into(), Some("*/a?.png".into())));
        assert_eq!(located("~/Desktop/./../Documents/", home), ("/home/me/Documents".into(), None));
        assert_eq!(located("~/Pictures/*/../b", home), ("/home/me/Pictures/b".into(), None));
    }
    #[cfg(windows)]
    #[test]
    fn a_whole_path_on_windows_holds_no_signs_for_others() {
        for home in [r"\\?\C:\Users\me", r"C:\Users\me"].map(Path::new) {
            assert_eq!(located("Pictures/a.png", home), (home.join("Pictures").join("a.png"), None));
            assert_eq!(located(r"Pictures\*.png", home), (home.join("Pictures"), Some("*.png".into())));
        }
    }
    #[test]
    fn what_it_is_about() {
        for yes in ["how much space is left on my mac", "move the screenshots into a folder", "convert these photos to jpg", "make it louder, volume 60", "what's my ip", "which folders are the largest"] { assert!(about(yes), "{yes}"); }
        for yes in ["how many words are in my essay", "count the lines in it", "delete the first two lines of my essay", "which line is the longest"] { assert!(about(yes), "{yes}"); }
        for no in ["open the top 3 stories on Hacker News one after the other and tell me in one short line each what they are about", "tell me in one line each what they change", "explain this in simple words", "what does he want, in two lines", "give me a one line summary", "one line for each please", "read it word for word", "answer with less than 20 words"] { assert!(!about(no), "{no}"); }
        for no in ["summarize this page", "order biryani from swiggy", "reply to mum", "play tum hi ho"] { assert!(!about(no), "{no}"); }
        assert!(wants_moved("put all screenshots in one folder") && wants_moved("Rename them") && !wants_moved("how large is it"));
    }
}
