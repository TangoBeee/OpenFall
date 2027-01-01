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
        if matches!(self,Windows) {
            #[cfg(windows)]
            return windows_appcontainer_sid().is_some().then_some("appcontainer");
            #[cfg(not(windows))]
            return None;
        }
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
                if confined { return Err("Confined Windows commands run through Shell::run.".into()); }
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
                    let mut c = Command::new(format!("/usr/bin/{}",r.plan.programs[0]));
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
        let sandbox = self.sandbox();
        #[cfg(windows)]
        if matches!(self, Windows) {
            let read = if job.review == Review::None { self.parse(&job.line, home) } else { None };
            let confined = job.review == Review::Confined || sandbox.is_some() && job.review == Review::None && read.is_none();
            if confined {
                if sandbox.is_none() { return Err("The sandbox is no longer available.".into()); }
                if !job.change.is_empty() || !job.take.is_empty() || job.trash { return Err("Use run files to keep changes.".into()); }
                if !job.read.is_empty() { return Err("Use run files to read home folders on Windows.".into()); }
                return run_windows_appcontainer(&job.line, stop);
            }
        }
        let mut c = self.command(job,home,sandbox)?;
        command::run(&mut c,Duration::from_secs(45),20_000,stop).map_err(|e| format!("Cannot run the command: {e}"))
    }
}

#[cfg(windows)]
fn windows_appcontainer_sid() -> Option<usize> {
    use std::sync::OnceLock;
    static SID: OnceLock<Option<usize>> = OnceLock::new();
    *SID.get_or_init(|| {
        #[link(name = "userenv")]
        extern "system" {
            fn CreateAppContainerProfile(
                name: *const u16,
                display: *const u16,
                desc: *const u16,
                caps: *const std::ffi::c_void,
                cap_count: u32,
                sid: *mut *mut std::ffi::c_void,
            ) -> i32;
            fn DeriveAppContainerSidFromAppContainerName(
                name: *const u16,
                sid: *mut *mut std::ffi::c_void,
            ) -> i32;
        }
        let name: Vec<u16> = "Openfall.Sandbox\0".encode_utf16().collect();
        let display: Vec<u16> = "Openfall Sandbox\0".encode_utf16().collect();
        let mut sid: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = unsafe { CreateAppContainerProfile(name.as_ptr(), display.as_ptr(), display.as_ptr(), std::ptr::null(), 0, &mut sid) };
        if hr >= 0 && !sid.is_null() {
            return Some(sid as usize);
        }
        // HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS) = 0x800700B7
        if hr == -2147024713i32 {
            let hr2 = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) };
            if hr2 >= 0 && !sid.is_null() {
                return Some(sid as usize);
            }
        }
        None
    })
}

#[cfg(windows)]
fn run_windows_appcontainer(line: &str, stop: &dyn Fn() -> bool) -> Result<Ran, String> {
    use std::{
        io::Read,
        os::windows::{ffi::OsStrExt, io::{FromRawHandle, RawHandle}},
        time::Instant,
    };
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::{
        Foundation::{CloseHandle, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, WAIT_OBJECT_0},
        Security::{PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES},
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            },
            Pipes::CreatePipe,
            Threading::{
                CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
                InitializeProcThreadAttributeList, ResumeThread, TerminateProcess,
                UpdateProcThreadAttribute, WaitForSingleObject, CREATE_NO_WINDOW,
                CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT,
                LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                STARTF_USESTDHANDLES, STARTUPINFOEXW,
            },
        },
    };
    struct OwnedHandle(HANDLE);
    impl OwnedHandle {
        fn into_raw(self) -> HANDLE {
            let h = self.0;
            std::mem::forget(self);
            h
        }
    }
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe { let _ = CloseHandle(self.0); }
            }
        }
    }
    struct AttrList(LPPROC_THREAD_ATTRIBUTE_LIST);
    impl Drop for AttrList {
        fn drop(&mut self) {
            unsafe { DeleteProcThreadAttributeList(self.0); }
        }
    }

    let sid = windows_appcontainer_sid().ok_or("The sandbox is no longer available.")? as *mut std::ffi::c_void;
    let root = std::env::var_os("SystemRoot").map(PathBuf::from)
        .filter(|p| p.is_absolute()).ok_or("Cannot find the Windows system folder")?;
    let bin = root.join("System32");
    let cmd_exe = bin.join("cmd.exe");
    let app_w: Vec<u16> = cmd_exe.as_os_str().encode_wide().chain([0]).collect();
    let mut cmd_w: Vec<u16> = format!("cmd.exe /d /v:off /s /c \"{line}\"\0").encode_utf16().collect();
    let cwd_w: Vec<u16> = bin.as_os_str().encode_wide().chain([0]).collect();
    let mut env_w: Vec<u16> = "SystemRoot=".encode_utf16().collect();
    env_w.extend(root.as_os_str().encode_wide());
    env_w.push(0);
    env_w.extend("PATH=".encode_utf16());
    env_w.extend(bin.as_os_str().encode_wide());
    env_w.extend([0, 0]);

    let sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: std::ptr::null_mut(), bInheritHandle: true.into() };
    let (mut out_r, mut out_w) = (HANDLE::default(), HANDLE::default());
    let (mut err_r, mut err_w) = (HANDLE::default(), HANDLE::default());
    unsafe { CreatePipe(&mut out_r, &mut out_w, Some(&sa), 0) }.map_err(|e| format!("Cannot run the command: {e}"))?;
    let (out_r, out_w) = (OwnedHandle(out_r), OwnedHandle(out_w));
    unsafe { CreatePipe(&mut err_r, &mut err_w, Some(&sa), 0) }.map_err(|e| format!("Cannot run the command: {e}"))?;
    let (err_r, err_w) = (OwnedHandle(err_r), OwnedHandle(err_w));
    unsafe { SetHandleInformation(out_r.0, HANDLE_FLAG_INHERIT.0, Default::default()) }
        .map_err(|e| format!("Cannot run the command: {e}"))?;
    unsafe { SetHandleInformation(err_r.0, HANDLE_FLAG_INHERIT.0, Default::default()) }
        .map_err(|e| format!("Cannot run the command: {e}"))?;

    let mut size = 0usize;
    let _ = unsafe { InitializeProcThreadAttributeList(None, 2, None, &mut size) };
    let mut buf = vec![0u8; size.max(1)];
    let mut caps = SECURITY_CAPABILITIES { AppContainerSid: PSID(sid), Capabilities: std::ptr::null_mut(), CapabilityCount: 0, Reserved: 0 };
    let mut inherit = [out_w.0, err_w.0];
    let attr_list = LPPROC_THREAD_ATTRIBUTE_LIST(buf.as_mut_ptr() as *mut _);
    unsafe { InitializeProcThreadAttributeList(Some(attr_list), 2, None, &mut size) }
        .map_err(|e| format!("Cannot run the command: {e}"))?;
    let attr = AttrList(attr_list);
    unsafe {
        UpdateProcThreadAttribute(
            attr.0,
            0,
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
            Some(&mut caps as *mut _ as *const _),
            std::mem::size_of::<SECURITY_CAPABILITIES>(),
            None,
            None,
        )
    }
    .map_err(|e| format!("Cannot run the command: {e}"))?;
    unsafe {
        UpdateProcThreadAttribute(
            attr.0,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            Some(inherit.as_mut_ptr() as *const _),
            std::mem::size_of_val(&inherit),
            None,
            None,
        )
    }
    .map_err(|e| format!("Cannot run the command: {e}"))?;

    let mut si: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    si.StartupInfo.hStdOutput = out_w.0;
    si.StartupInfo.hStdError = err_w.0;
    si.lpAttributeList = attr.0;
    let mut pi = PROCESS_INFORMATION::default();
    let created = unsafe {
        CreateProcessW(
            PCWSTR(app_w.as_ptr()),
            Some(PWSTR(cmd_w.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_NO_WINDOW | CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            Some(env_w.as_ptr() as *const _),
            PCWSTR(cwd_w.as_ptr()),
            &si.StartupInfo,
            &mut pi,
        )
    };
    drop(attr);
    drop(out_w);
    drop(err_w);
    created.map_err(|e| format!("Cannot run the command: {e}"))?;
    let proc = OwnedHandle(pi.hProcess);
    let thread = OwnedHandle(pi.hThread);

    let job = (|| -> std::result::Result<OwnedHandle, windows::core::Error> {
        let j = OwnedHandle(unsafe { CreateJobObjectW(None, None)? });
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        unsafe {
            SetInformationJobObject(
                j.0,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )?;
            AssignProcessToJobObject(j.0, proc.0)?;
        }
        Ok(j)
    })();
    let job = match job {
        Ok(j) => j,
        Err(e) => {
            unsafe { let _ = TerminateProcess(proc.0, 1); }
            return Err(format!("Cannot run the command: {e}"));
        }
    };
    if unsafe { ResumeThread(thread.0) } == u32::MAX {
        unsafe { let _ = TerminateProcess(proc.0, 1); }
        return Err("Cannot run the command: could not resume process".into());
    }

    let read_pipe = |h: OwnedHandle, most: usize| {
        let mut f = unsafe { std::fs::File::from_raw_handle(h.into_raw().0 as RawHandle) };
        std::thread::spawn(move || {
            let mut out = vec![];
            let mut buf = [0u8; 4096];
            let mut cut = false;
            loop {
                match f.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let room = most.saturating_sub(out.len());
                        out.extend_from_slice(&buf[..n.min(room)]);
                        if n > room { cut = true; }
                    }
                }
            }
            (out, cut)
        })
    };
    let out_t = read_pipe(out_r, 20_000);
    let err_t = read_pipe(err_r, 4_000);
    let start = Instant::now();
    let mut ran = Ran::default();
    loop {
        if unsafe { WaitForSingleObject(proc.0, 50) } == WAIT_OBJECT_0 {
            let mut exit_code = 1u32;
            ran.code = unsafe { GetExitCodeProcess(proc.0, &mut exit_code) }.ok().map(|()| exit_code as i32);
            break;
        }
        ran.late = start.elapsed() > Duration::from_secs(45);
        if ran.late || stop() { break; }
    }
    drop(job);
    let _ = unsafe { WaitForSingleObject(proc.0, 1000) };
    drop(proc);
    drop(thread);
    let done = Instant::now();
    while !(out_t.is_finished() && err_t.is_finished()) && done.elapsed() < Duration::from_millis(300) {
        std::thread::sleep(Duration::from_millis(2));
    }
    if out_t.is_finished() {
        let (text, cut) = out_t.join().unwrap_or_default();
        (ran.out, ran.cut) = (text, cut);
    }
    if err_t.is_finished() {
        ran.err = err_t.join().unwrap_or_default().0;
    }
    Ok(ran)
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
    // What Linux is given is only ever made on Linux.
    if cfg!(windows) { return; }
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
    if cfg!(windows) { return; }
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
