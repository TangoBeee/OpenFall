//! Outside a sandbox only argument-limited reads can skip review.
#![cfg_attr(not(any(windows,target_os="linux")), allow(dead_code))]
use super::command::{self, Ran};
use crate::engine::shell::{Job, Plan};
use std::{path::{Path,PathBuf}, process::Command, time::Duration};

#[derive(Clone,Copy)]
#[allow(dead_code)] // Each system uses its own; the tests use both.
pub enum Shell { Linux, Windows }
use Shell::*;

#[derive(Clone,Copy,Debug,PartialEq,Default)]
pub enum Review { #[default] None, Confined, Full }

struct Read {
    plan: Plan,
    args: Vec<String>,
    builtin: bool,
}

impl Shell {
    pub fn read_plan(self, line: &str, home: &Path) -> Option<Plan> {
        self.parse(line,home).map(|r| r.plan)
    }

    fn parse(self, line: &str, home: &Path) -> Option<Read> {
        let windows = matches!(self,Windows);
        if line.len() > 2000 || !line.bytes().all(|b| b.is_ascii_alphanumeric() || b" .-_/".contains(&b)
            || if windows { b == b'\\' } else { b == b'~' }) { return None; }
        let mut words = line.split_ascii_whitespace();
        let mut name = words.next()?.to_owned();
        if windows { name.make_ascii_lowercase(); }
        let mut plan = Plan::default();
        plan.programs.push(name.clone());
        let program = name.as_str();
        let builtin = windows && matches!(program,"dir"|"type"|"date"|"time"|"ver");
        let flags = match (self,program) {
            (Linux,"ls") => "-l -h -lh -lhS -lt -ltr -lht -1 -S -t -r -d",
            (Linux,"du") => "-h -s -sh -hs -k -sk -m -sm",
            (Linux,"df") => "-h -T -hT -k -i",
            (Linux,"wc") => "-l -w -c -m -L",
            (Linux,"head"|"tail") => "-n",
            (Linux,"stat") => "-f -t",
            (Linux,"file") => "-b -i",
            (Linux,"uptime") => "-p -s",
            (Linux,"free") => "-h -m -g -k",
            (Linux,"uname") => "-a -r -m -s -v -n",
            (Linux,"lscpu") => "-J -e",
            (Linux,"lsblk") => "-f -l -a -J",
            (Linux,"ps") => "-e -A -ef -aux aux",
            (Linux,"date") => "-u",
            (Linux,"id") => "-u -g -G -un -gn",
            (Linux,"cat"|"hostname") | (Windows,"ver"|"hostname"|"type"|"systeminfo") => "",
            (Windows,"dir") => "/b /o /od /on /os /w",
            (Windows,"date"|"time") => "/t",
            (Windows,"tasklist") => "/nh /v",
            (Windows,"ipconfig") => "/all",
            (Windows,"where") => "/q /t",
            _ => return None,
        };
        plan.reads = matches!(program,"wc"|"head"|"tail"|"cat"|"file"|"type");
        let mut args = vec![];
        while let Some(word) = words.next() {
            if flags.split_ascii_whitespace().any(|f| if windows { f.eq_ignore_ascii_case(word) } else { f == word }) {
                args.push(word.to_string());
                if word == "-n" && matches!(program,"head"|"tail") {
                    let count = words.next()?;
                    if !count.bytes().all(|b| b.is_ascii_digit()) || count.parse::<usize>().ok()? > 10000 { return None; }
                    args.push(count.to_string());
                }
                continue;
            }
            if word.starts_with('-') || windows && word.starts_with(['/','\\']) { return None; }
            if program == "where" {
                if word.contains(['/','\\']) || word.starts_with('.') { return None; }
                args.push(word.to_string());
                continue;
            }
            if !plan.reads && !matches!(program,"ls"|"du"|"df"|"stat"|"dir") { return None; }
            let relative = if windows {
                if word.contains('/') { return None; }
                word.replace('\\',"/")
            } else { word.strip_prefix("~/").unwrap_or(word).to_string() };
            let mut at = home.to_path_buf();
            for part in relative.trim_end_matches('/').split('/') {
                if part.is_empty() || part.starts_with('.') || part.contains('~') || windows && part.ends_with('.') { return None; }
                if windows {
                    let stem = part.split('.').next()?.to_ascii_uppercase();
                    if matches!(stem.as_str(),"CON"|"AUX"|"PRN"|"NUL") ||
                        ["COM","LPT"].iter().any(|p| stem.strip_prefix(p).is_some_and(|n| n.len()==1 && n.as_bytes()[0].is_ascii_digit())) { return None; }
                }
                at.push(part);
                let meta = at.symlink_metadata().ok()?;
                if meta.is_symlink() || !meta.is_file() && !meta.is_dir() { return None; }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & (0x400 | 2) != 0 { return None; }
                }
            }
            if plan.reads && !at.is_file() { return None; }
            plan.places.push(relative);
            args.push(if windows { word.to_string() } else { at.to_str()?.to_string() });
        }
        if (plan.reads || program == "du") && plan.places.is_empty() { return None; }
        if windows && matches!(program,"date"|"time") && args.len()!=1 { return None; }
        Some(Read {plan,args,builtin})
    }

    fn sandbox(self) -> Option<&'static str> {
        if matches!(self,Windows) { return None; }
        ["/usr/bin/bwrap","/bin/bwrap"].into_iter().find(|p| Path::new(p).is_file())
    }

    pub fn confined(self) -> bool { self.sandbox().is_some() }

    fn command(self, job: &Job, home: &Path, sandbox: Option<&str>) -> Result<Command,String> {
        // A simple read runs as it is: from inside a sandbox, ps, df and free would tell of the sandbox.
        let read = if job.review == Review::None { self.parse(&job.line,home) } else { None };
        let confined = job.review == Review::Confined || sandbox.is_some() && job.review == Review::None && read.is_none();
        if job.review == Review::None && !confined && read.is_none() { return Err("This line needs your approval.".into()); }
        let mut c = match self {
            Windows => {
                if confined { return Err("The sandbox is no longer available.".into()); }
                let root = std::env::var_os("SystemRoot").map(PathBuf::from)
                    .filter(|p| p.is_absolute()).ok_or("Cannot find the Windows system folder")?;
                let bin = root.join("System32");
                let mut c = if let Some(r) = read.filter(|r| !r.builtin) {
                    let mut c = Command::new(bin.join(format!("{}.exe",r.plan.programs[0])));
                    c.args(r.args);
                    c
                } else {
                    let mut c = Command::new(bin.join("cmd.exe"));
                    c.args(["/d","/v:off","/s","/c"]);
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        c.raw_arg(format!("\"{}\"",job.line));
                    }
                    c
                };
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    c.creation_flags(0x08000000);
                }
                c.env_clear().env("SystemRoot",root).env("PATH",bin);
                c
            }
            Linux => {
                let mut c = if let Some(r) = read {
                    let mut c = Command::new(Path::new("/usr/bin").join(&r.plan.programs[0]));
                    c.args(r.args);
                    c
                } else {
                    let mut c = if confined { wrap(sandbox.ok_or("The sandbox is no longer available.")?,home,job)? }
                        else { Command::new("/bin/sh") };
                    c.args(["-c",&job.line]);
                    c
                };
                c.env_clear().env("PATH","/usr/bin:/bin").env("HOME",home);
                c
            }
        };
        c.current_dir(home);
        Ok(c)
    }

    pub fn run(self, job: &Job, home: &Path, stop: &dyn Fn() -> bool) -> Result<Ran,String> {
        let mut c = self.command(job,home,self.sandbox())?;
        command::run(&mut c,Duration::from_secs(45),20_000,stop).map_err(|e| format!("Cannot run the command: {e}"))
    }
}

fn matches_star(pattern: &str, mut name: &str) -> bool {
    let Some((first,rest)) = pattern.split_once('*') else { return pattern == name };
    let Some(tail) = name.strip_prefix(first) else { return false };
    name = tail;
    let mut pieces = rest.split('*');
    let last = pieces.next_back().unwrap();
    for piece in pieces {
        let Some((_,tail)) = name.split_once(piece) else { return false };
        name = tail;
    }
    name.ends_with(last)
}

/// All that is hidden in a folder, however deep, and whether it is a folder itself: keys and settings
/// lie there, and no command reads them. A link leads nowhere inside, except to what is shared anyway.
fn hidden(root: &Path) -> Result<Vec<(PathBuf,bool)>,String> {
    let begun = std::time::Instant::now();
    let (mut out,mut todo,mut seen) = (vec![],vec![root.to_path_buf()],0);
    while let Some(dir) = todo.pop() {
        for entry in dir.read_dir().map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            seen += 1;
            if seen > 50_000 || out.len() > 500 || begun.elapsed() > Duration::from_secs(2) { return Err("That folder is too large to look through safely. Name a smaller one, or use run files.".into()); }
            if entry.file_name().to_string_lossy().starts_with('.') {
                if kind.is_symlink() { return Err("Use run files for a folder with hidden links.".into()); }
                out.push((entry.path(),kind.is_dir()));
            } else if kind.is_dir() { todo.push(entry.path()); }
        }
    }
    Ok(out)
}

fn wrap(bin: &str, home: &Path, job: &Job) -> Result<Command,String> {
    if !job.change.is_empty() || !job.take.is_empty() || job.trash { return Err("Use run files to keep changes.".into()); }
    let mut b = Command::new(bin);
    b.args(["--unshare-all","--die-with-parent","--new-session","--cap-drop","ALL","--proc","/proc","--dev","/dev","--tmpfs","/tmp"]);
    for path in ["/usr","/bin","/lib","/lib64","/etc/localtime"] {
        b.args(["--ro-bind-try",path,path]);
    }
    b.arg("--dir").arg(home);
    let mut bound: Vec<PathBuf> = vec![];
    for path in &job.read {
        let relative = path.strip_prefix(home).map_err(|_| "Only home files can be shared.")?;
        let mut paths = vec![home.to_path_buf()];
        for part in relative.iter() {
            let name = part.to_string_lossy();
            if name.starts_with('.') || name.contains(['?','[']) { return Err("Use run files for that path.".into()); }
            let mut next = vec![];
            for parent in paths {
                if name.contains('*') {
                    for entry in parent.read_dir().map_err(|e| e.to_string())? {
                        let entry = entry.map_err(|e| e.to_string())?;
                        let file = entry.file_name();
                        let file = file.to_string_lossy();
                        if !file.starts_with('.') && matches_star(&name,&file) { next.push(entry.path()); }
                    }
                } else { next.push(parent.join(part)); }
            }
            next.retain(|p| !p.is_symlink() && (p.is_file() || p.is_dir()));
            paths = next;
        }
        for path in paths {
            if bound.iter().any(|p| path.starts_with(p)) { continue; }
            b.arg("--ro-bind").arg(&path).arg(&path);
            if path.is_dir() {
                for (hidden,folder) in hidden(&path)? {
                    if folder { b.arg("--tmpfs"); } else { b.args(["--ro-bind","/dev/null"]); }
                    b.arg(hidden);
                }
            }
            bound.push(path);
        }
    }
    b.arg("--chdir").arg(home).args(["--","/bin/sh"]);
    Ok(b)
}

#[test]
fn portable_regression_only_simple_reads_skip_review() {
    let home = Path::new("/home/example");
    assert!(Windows.parse("DIR /b",home).is_some() && Linux.parse("uname -a",home).is_some());
    for line in ["dir & ver","dir %TEMP%","date","uname -a; date","uname\nid","date -s today","sed -i x","find . -delete","$(date)"] {
        for shell in [Linux,Windows] {
            if line == "date" && matches!(shell,Linux) { continue; }
            let job = Job { line:line.into(), ..Default::default() };
            assert!(shell.command(&job,home,None).is_err());
        }
    }
    let job = Job { line:"uname".into(), ..Default::default() };
    assert!(Linux.command(&Job { review: Review::Confined, ..job.clone() },home,None).is_err());
    assert_eq!(Linux.command(&job,home,Some("/usr/bin/bwrap")).unwrap().get_program(),"/usr/bin/uname");
    let c = Linux.command(&Job { line:"uname | wc -c".into(), ..job },home,Some("/usr/bin/bwrap")).unwrap();
    let args:Vec<_> = c.get_args().collect();
    assert!(args.iter().any(|s| *s == "--unshare-all"));
    assert!(!args.iter().any(|s| *s == "/" || *s == "--bind"));
}

#[test]
fn portable_regression_direct_and_confined() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let folder = home.join("Pages");
    std::fs::create_dir(&folder).unwrap();
    std::fs::create_dir(folder.join(".cache")).unwrap();
    std::fs::create_dir_all(folder.join("site/deep")).unwrap();
    std::fs::write(folder.join("site/deep/.env"),[]).unwrap();
    for name in ["a.txt","b.png",".private"] { std::fs::write(folder.join(name),[]).unwrap(); }
    for line in ["ls -lh Pages","du -sh Pages","df -h","wc -w Pages/a.txt","head -n 3 Pages/a.txt",
        "tail Pages/a.txt","cat Pages/a.txt","stat Pages","file Pages/a.txt","uptime","free -h","uname -a",
        "lscpu","lsblk","ps -ef","date","id","hostname"] { assert!(Linux.parse(line,&home).is_some(),"{line}"); }
    for line in ["ver","dir /b Pages",r"type Pages\a.txt","date /t","time /t","tasklist","systeminfo",
        "ipconfig /all","hostname","where tool"] { assert!(Windows.parse(line,&home).is_some(),"{line}"); }
    for line in ["cat Pages/.private","cat ../file","cat /etc/passwd","ls -a","hostname other","ipconfig /release",
        "tasklist /s host","dir /a","dir /b & ver","type NUL","type Pages/a.txt","where /r C:","ls 'Pages'"] {
        for shell in [Linux,Windows] { assert!(shell.parse(line,&home).is_none(),"{line}"); }
    }
    let mut job = Job { line:"wc -l Pages/a.txt".into(),read:vec![folder.clone()],..Default::default() };
    let direct = Linux.command(&job,&home,None).unwrap();
    assert_eq!(direct.get_program(),"/usr/bin/wc");
    job.line = "ls Pages | sort".into();
    assert!(Linux.command(&job,&home,None).is_err());
    job.review = Review::Confined;
    let args = |j: &Job| Linux.command(j,&home,Some("/bin/bwrap")).unwrap().get_args().map(|a| a.to_owned()).collect::<Vec<_>>();
    let all = args(&job);
    assert!(all.contains(&folder.clone().into_os_string()) && all.contains(&folder.join(".private").into_os_string()));
    assert!(all.contains(&folder.join(".cache").into_os_string()) && all.contains(&folder.join("site/deep/.env").into_os_string()));
    job.read = vec![folder.join("*.txt")];
    let files = args(&job);
    assert!(files.contains(&folder.join("a.txt").into_os_string()) && !files.contains(&folder.into_os_string()));
    job.change.push(home.join("out"));
    assert!(Linux.command(&job,&home,Some("/bin/bwrap")).is_err());
}
