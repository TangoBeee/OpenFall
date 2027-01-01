//! A closed subset of shell and PowerShell. Interpret the whole script before the first
//! change. Only literal file jobs (and the system Trash on Mac) reach the desktop.
use super::*;
use crate::{agent::{diary, Outcome}, platform::file_step, providers::Model};
use std::fs;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Script { change: String, script: String, check: String }

const LIMIT: usize = 4096;
fn expired(start: Instant) -> bool { start.elapsed() >= Duration::from_secs(20) }

fn bulk(request: &str) -> Option<(usize,&str,&str,&str)> {
    let mut w = request.split_whitespace();
    let verb = w.next()?;
    let (n,dir,kind,part) = if verb.eq_ignore_ascii_case("rename") {
        let n = w.next()?;
        if w.next()? != "files" || w.next()? != "in" { return None; }
        let dir = w.next()?;
        if w.next()? != "with" { return None; }
        (n,dir,w.next()?,w.next()?)
    } else if verb.eq_ignore_ascii_case("add") {
        let (kind,part) = (w.next()?,w.next()?);
        if w.next()? != "to" { return None; }
        let n = w.next()?;
        if w.next()? != "files" || w.next()? != "in" { return None; }
        (n,w.next()?,kind,part)
    } else { return None; };
    let n = n.parse().ok()?;
    let dir = dir.strip_prefix("~/").unwrap_or(dir);
    if n<=5 || w.next().is_some() || !plain(part) || !dir.split('/').all(plain) { return None; }
    match kind { "prefix" => Some((n,dir,part,"")), "suffix" => Some((n,dir,"",part)), _ => None }
}

fn instructions(request: &str) -> String {
    let forms = if cfg!(windows) {
        "PowerShell: Move-Item A B, Copy-Item A B. Check Test-Path B. Batch: Get-ChildItem DIR -File | Rename-Item -NewName { 'PREFIX' + $_.Name } ; check Get-ChildItem DIR"
    } else if cfg!(target_os = "macos") {
        "sh: mv A B, cp A B (check test -f B); batch rename: for f in DIR/*; do mv \"$f\" \"DIR/PREFIX${f##*/}\"; done (check ls DIR); convert: for f in DIR/*.EXT; do sips -s format FMT \"$f\" --out \"OUT/${f%.*}.FMT\"; done (or textutil -convert FMT \"$f\" -output \"OUT/${f%.*}.FMT\") (check ls OUT); resize: for f in DIR/*.EXT; do sips -Z PX \"$f\" --out \"OUT/${f##*/}\"; done (check ls OUT); join: cat DIR/*.EXT > OUT (check test -f OUT); sort by date: for f in DIR/*; do cp \"$f\" \"OUT/$(date -r \"$f\" +%Y-%m-%d)/${f##*/}\"; done (check ls OUT); count: wc -l|-w|-c DIR/*.EXT > OUT (check test -f OUT); list table: ls -l DIR/*.EXT > OUT (check test -f OUT)"
    } else {
        "sh: mv A B, cp A B (check test -f B); batch rename: for f in DIR/*; do mv \"$f\" \"DIR/PREFIX${f##*/}\"; done (check ls DIR); join: cat DIR/*.EXT > OUT (check test -f OUT); sort by date: for f in DIR/*; do cp \"$f\" \"OUT/$(date -r \"$f\" +%Y-%m-%d)/${f##*/}\"; done (check ls OUT); count: wc -l|-w|-c DIR/*.EXT > OUT (check test -f OUT); list table: ls -l DIR/*.EXT > OUT (check test -f OUT)"
    };
    let forms = if bulk(request).is_some_and(|(_,_,_,after)| !after.is_empty()) {
        forms.replace("'PREFIX' + $_.Name","$_.Name + 'SUFFIX'").replace("PREFIX${f##*/}","${f##*/}SUFFIX")
    } else { forms.into() };
    let trash = if cfg!(target_os="macos") { " Or trash A with check test ! -e A." } else { "" };
    format!("Request: {request:?}\nOnly if ordinary steps are exhausted or one loop replaces many changes, give ONE smallest local script for {}. Otherwise reply done NONE. No network or downloads. Never overwrite existing files. For this reply only return done followed by JSON: done {{\"change\":\"one line\",\"script\":\"...\",\"check\":\"one command\"}}. Literal home-relative paths without spaces. One command per line. Only these forms: {forms}.{trash}",std::env::consts::OS)
}

const MAX_BATCH: usize = 200;
const FORMATS: &[&str] = &["jpeg", "jpg", "png", "webp", "gif", "tiff", "bmp", "pdf", "txt", "html", "rtf", "docx", "odt"];

struct Change { op: &'static str, from: String, to: Option<String> }

enum StepItem {
    File(Change),
    Folder(String),
    Command { op: &'static str, line: String, out: Option<String> },
}

fn plain(name: &str) -> bool {
    !name.is_empty() && !name.starts_with(['.','-']) && name.chars().all(|c| c.is_alphanumeric() || "._-".contains(c))
}

fn plain_path(p: &str) -> bool { !p.is_empty() && p.split('/').all(plain) }

/// Resolve a home-relative `DIR/*`, `DIR/*.EXT`, or `DIR` glob strictly within what the request named.
fn scan_glob(home: &Path, pattern: &str, request: &str, allow_bare_dir: bool, stop: &dyn Fn() -> bool) -> Option<(String, Vec<String>)> {
    let (dir, ext) = if let Some(d) = pattern.strip_suffix("/*") {
        (d, None)
    } else if let Some((d, e)) = pattern.rsplit_once("/*.") {
        if !plain(e) || e.contains('.') { return None; }
        (d, Some(e.to_ascii_lowercase()))
    } else if allow_bare_dir {
        (pattern, None)
    } else { return None; };
    if !plain_path(dir) { return None; }
    let dir_path = home.join(dir);
    if file_step::checked(&dir_path, home).ok() != Some(true) { return None; }
    if shell::named(&dir_path, None, home, request).is_none() { return None; }
    let mut files = vec![];
    for entry in fs::read_dir(&dir_path).ok()? {
        if stop() { return None; }
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        if name.starts_with('.') || !plain(&name) { continue; }
        let full = dir_path.join(&name);
        if file_step::checked(&full, home).ok() != Some(false) { continue; }
        if let Some(want) = &ext {
            if !full.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(want)) { continue; }
        }
        if files.len() >= MAX_BATCH { return None; }
        files.push(format!("{dir}/{name}"));
    }
    files.sort();
    (!files.is_empty()).then_some((dir.into(), files))
}

fn check_new_file(home: &Path, rel: &str) -> Option<PathBuf> {
    if !plain_path(rel) { return None; }
    let dest = home.join(rel);
    file_step::allowed(&dest, home).ok()?;
    let parent = dest.parent()?;
    if parent != home && file_step::checked(parent, home).ok() != Some(true) { return None; }
    if dest.try_exists().ok()? || dest.is_symlink() { return None; }
    Some(dest)
}

fn check_out_dir(home: &Path, out: &str) -> Option<bool> {
    if !plain_path(out) { return None; }
    let path = home.join(out);
    file_step::allowed(&path, home).ok()?;
    if path.is_symlink() { return None; }
    if path.try_exists().ok()? {
        if file_step::checked(&path, home).ok() != Some(true) { return None; }
        Some(false) // already exists
    } else {
        let parent = path.parent()?;
        if parent != home && file_step::checked(parent, home).ok() != Some(true) { return None; }
        Some(true) // needs creation
    }
}

impl Script {
    fn widened(&self, home: &Path, request: &str, stop: &dyn Fn() -> bool) -> Option<Vec<StepItem>> {
        if cfg!(windows) { return None; }
        let line = self.script.trim();
        if line.contains('\n') { return None; }
        let ok_file_check = |out: &str| self.check == if cfg!(windows) { format!("Test-Path {out}") } else { format!("test -f {out}") };
        let ok_dir_check = |out: &str| self.check == if cfg!(windows) { format!("Get-ChildItem {out}") } else { format!("ls {out}") };
        let words: Vec<&str> = line.split_whitespace().collect();
        // Join: cat DIR/*.EXT > OUT
        if let ["cat", pat, ">", out] = words.as_slice() {
            if !ok_file_check(out) { return None; }
            let (_, files) = scan_glob(home, pat, request, false, stop)?;
            check_new_file(home, out)?;
            let srcs = files.iter().map(|f| format!("~/{f}")).collect::<Vec<_>>().join(" ");
            return Some(vec![StepItem::Command { op: "joined", line: format!("cat {srcs} > ~/{out}"), out: Some((*out).into()) }]);
        }
        // Count: wc -l|-w|-c DIR/*.EXT [> OUT]
        if let ["wc", flag @ ("-l" | "-w" | "-c"), pat, ">", out] = words.as_slice() {
            if !ok_file_check(out) { return None; }
            let (_, files) = scan_glob(home, pat, request, false, stop)?;
            check_new_file(home, out)?;
            let srcs = files.iter().map(|f| format!("~/{f}")).collect::<Vec<_>>().join(" ");
            return Some(vec![StepItem::Command { op: "counted", line: format!("wc {flag} {srcs} > ~/{out}"), out: Some((*out).into()) }]);
        }
        if let ["wc", flag @ ("-l" | "-w" | "-c"), pat] = words.as_slice() {
            let (dir, files) = scan_glob(home, pat, request, false, stop)?;
            if self.check != line && !ok_dir_check(&dir) { return None; }
            let srcs = files.iter().map(|f| format!("~/{f}")).collect::<Vec<_>>().join(" ");
            return Some(vec![StepItem::Command { op: "counted", line: format!("wc {flag} {srcs}"), out: None }]);
        }
        // List to a table: ls -l DIR[/*.EXT] > OUT
        if let ["ls", "-l", pat, ">", out] = words.as_slice() {
            if !ok_file_check(out) { return None; }
            let (_, files) = scan_glob(home, pat, request, true, stop)?;
            check_new_file(home, out)?;
            let srcs = files.iter().map(|f| format!("~/{f}")).collect::<Vec<_>>().join(" ");
            return Some(vec![StepItem::Command { op: "listed", line: format!("ls -l {srcs} > ~/{out}"), out: Some((*out).into()) }]);
        }
        // Loop forms: for f in PAT; do ...; done
        let rest = line.strip_prefix("for f in ")?.strip_suffix("; done")?;
        let (pat, body) = rest.split_once("; do ")?;
        // Sort by date: cp "$f" "OUT/$(date -r "$f" +%Y-%m-%d)/${f##*/}"
        if let Some(out) = body.strip_prefix(r#"cp "$f" ""#).and_then(|s| s.strip_suffix(r#"/$(date -r "$f" +%Y-%m-%d)/${f##*/}""#)) {
            if !ok_dir_check(out) { return None; }
            let (dir, files) = scan_glob(home, pat, request, false, stop)?;
            if out == dir { return None; }
            let need_out = check_out_dir(home, out)?;
            let mut items = vec![];
            if need_out { items.push(StepItem::Folder(out.into())); }
            let mut dates = HashSet::new();
            for f in files {
                let full = home.join(&f);
                let modified = full.metadata().ok()?.modified().ok()?;
                let day = chrono::DateTime::<chrono::Local>::from(modified).format("%Y-%m-%d").to_string();
                let date_dir = format!("{out}/{day}");
                if dates.insert(date_dir.clone()) && !home.join(&date_dir).try_exists().ok()? {
                    items.push(StepItem::Folder(date_dir.clone()));
                }
                let name = Path::new(&f).file_name()?.to_str()?;
                let to = format!("{date_dir}/{name}");
                let dest = home.join(&to);
                file_step::allowed(&dest, home).ok()?;
                if dest.try_exists().ok()? || dest.is_symlink() { return None; }
                items.push(StepItem::File(Change { op: "copy", from: f, to: Some(to) }));
            }
            return Some(items);
        }
        // Convert: sips -s format FMT "$f" --out "OUT/${f%.*}.FMT" or textutil -convert FMT "$f" -output "OUT/${f%.*}.FMT"
        let convert = if cfg!(target_os = "macos") {
            body.strip_prefix("sips -s format ").map(|r| ("sips", r))
                .or_else(|| body.strip_prefix("textutil -convert ").map(|r| ("textutil", r)))
        } else { None };
        if let Some((tool, after)) = convert {
            let (fmt, tail) = after.split_once(' ')?;
            if !FORMATS.contains(&fmt) { return None; }
            let flag = if tool == "sips" { "--out" } else { "-output" };
            let out = tail.strip_prefix(&format!("\"$f\" {flag} \""))?.strip_suffix(&format!("/${{f%.*}}.{fmt}\""))?;
            if !ok_dir_check(out) { return None; }
            let (_, files) = scan_glob(home, pat, request, false, stop)?;
            let need_out = check_out_dir(home, out)?;
            let mut items = vec![];
            if need_out { items.push(StepItem::Folder(out.into())); }
            for f in files {
                let stem = Path::new(&f).file_stem()?.to_str()?;
                let to = format!("{out}/{stem}.{fmt}");
                if to == f { return None; }
                let dest = home.join(&to);
                file_step::allowed(&dest, home).ok()?;
                if dest.try_exists().ok()? || dest.is_symlink() { return None; }
                let cmd = if tool == "sips" {
                    format!("sips -s format {fmt} ~/{f} --out ~/{to}")
                } else {
                    format!("textutil -convert {fmt} ~/{f} -output ~/{to}")
                };
                items.push(StepItem::Command { op: "converted", line: cmd, out: Some(to) });
            }
            return Some(items);
        }
        // Resize: sips -Z PX "$f" --out "OUT/${f##*/}"
        if cfg!(target_os = "macos") {
            if let Some(after) = body.strip_prefix("sips -Z ") {
                let (px_s, tail) = after.split_once(' ')?;
                let px: u32 = px_s.parse().ok()?;
                if !(16..=16384).contains(&px) { return None; }
                let out = tail.strip_prefix(r#""$f" --out ""#)?.strip_suffix(r#"/${f##*/}""#)?;
                if !ok_dir_check(out) { return None; }
                let (dir, files) = scan_glob(home, pat, request, false, stop)?;
                if out == dir { return None; }
                let need_out = check_out_dir(home, out)?;
                let mut items = vec![];
                if need_out { items.push(StepItem::Folder(out.into())); }
                for f in files {
                    let name = Path::new(&f).file_name()?.to_str()?;
                    let to = format!("{out}/{name}");
                    let dest = home.join(&to);
                    file_step::allowed(&dest, home).ok()?;
                    if dest.try_exists().ok()? || dest.is_symlink() { return None; }
                    items.push(StepItem::Command { op: "resized", line: format!("sips -Z {px} ~/{f} --out ~/{to}"), out: Some(to) });
                }
                return Some(items);
            }
        }
        None
    }

    fn list(&self, home: &Path, request: &str, stop: &dyn Fn()->bool) -> Option<Vec<StepItem>> {
        if self.change.trim().is_empty() || self.change.chars().any(char::is_control) || self.change.len()>160 { return None; }
        if let Some((n,dir,prefix,suffix)) = bulk(request) {
            let (script,check) = if cfg!(windows) {
                let add = if prefix.is_empty() { format!("$_.Name + '{suffix}'") } else { format!("'{prefix}' + $_.Name") };
                (format!("Get-ChildItem {dir} -File | Rename-Item -NewName {{ {add} }}"),format!("Get-ChildItem {dir}"))
            } else {
                (format!("for f in {dir}/*; do mv \"$f\" \"{dir}/{prefix}${{f##*/}}{suffix}\"; done"),format!("ls {dir}"))
            };
            if self.script != script || self.check != check || !file_step::checked(&home.join(dir),home).ok()? { return None; }
            let mut list = vec![];
            for entry in fs::read_dir(home.join(dir)).ok()? {
                if stop() { return None; }
                let name = entry.ok()?.file_name().into_string().ok()?;
                if name.starts_with('.') { continue; }
                if list.len() >= n { return None; }
                list.push(Change { op:"move", from:format!("{dir}/{name}"),to:Some(format!("{dir}/{prefix}{name}{suffix}")) });
            }
            list.sort_by(|a,b| a.from.cmp(&b.from));
            return (list.len()==n).then(|| list.into_iter().map(StepItem::File).collect());
        }
        if let Some(wide) = self.widened(home, request, stop) { return Some(wide); }
        let mut list = vec![];
        for line in self.script.lines() {
            let words = line.split(' ').collect::<Vec<_>>();
            let (op,a,b) = match words.as_slice() {
                ["mv",a,b] if !cfg!(windows) => ("move",*a,Some(*b)),
                ["cp",a,b] if !cfg!(windows) => ("copy",*a,Some(*b)),
                ["Move-Item",a,b] if cfg!(windows) => ("move",*a,Some(*b)),
                ["Copy-Item",a,b] if cfg!(windows) => ("copy",*a,Some(*b)),
                ["trash",a] if cfg!(target_os="macos") => ("trash",*a,None),
                _ => return None,
            };
            if list.len()==5 { return None; }
            list.push(Change { op,from:a.into(),to:b.map(String::from) });
        }
        let proves = list.iter().any(|c| self.check == match &c.to {
            Some(b) if cfg!(windows) => format!("Test-Path {b}"),
            Some(b) => format!("test -f {b}"),
            None => format!("test ! -e {}",c.from),
        });
        proves.then(|| list.into_iter().map(StepItem::File).collect())
    }
}

struct ReadyJob { job: Job, op: &'static str, folder: bool, nonempty: bool }
struct Ready { jobs: Vec<ReadyJob>, ask: bool, summary: String }

fn verify_file(p: &Path, home: &Path, nonempty: bool) -> bool {
    if file_step::checked(p, home).ok() != Some(false) { return false; }
    let Ok(mut f) = fs::File::open(p) else { return false };
    if !nonempty { return true; }
    let mut b = [0u8; 1];
    p.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) && std::io::Read::read(&mut f, &mut b).is_ok_and(|n| n > 0)
}

impl Session {
    // Dry run: resolve every source and destination, including the last, before asking or running.
    fn prepare_script(&self, script: &Script, home: &Path, stop: &dyn Fn()->bool) -> Option<Ready> {
        let list = script.list(home,&self.user_request,stop)?;
        let mut seen = HashSet::new();
        let mut dirs = HashSet::new();
        let mut ready = Ready { jobs:vec![],ask:list.len()>50,summary:String::new() };
        for item in list {
            if stop() { return None; }
            match item {
                StepItem::Folder(dir) => {
                    if !plain_path(&dir) || !dirs.insert(dir.to_lowercase()) { return None; }
                    let dest = home.join(&dir);
                    file_step::allowed(&dest, home).ok()?;
                    if dest.try_exists().ok()? || dest.is_symlink() { return None; }
                    let line = format!("files {}", json!({"folder": dir}));
                    let plan = shell::plan(&line).ok()?;
                    let (job, why) = self.allowance(&line, &plan, home);
                    if let Some(why) = why.or_else(|| self.ordered().then(|| "Looks like a shell command".into())) {
                        let course = self.course(Risk::Ask(why), stakes::Step { text: &line, ..Default::default() });
                        if matches!(course, consent::Course::Block(_) | consent::Course::Leave { .. }) { return None; }
                        ready.ask = true;
                    }
                    ready.jobs.push(ReadyJob { job, op: "folder", folder: true, nonempty: false });
                }
                StepItem::File(c) => {
                    for name in std::iter::once(&c.from).chain(c.to.iter()) {
                        if !plain_path(name) || !seen.insert(name.to_lowercase()) { return None; }
                    }
                    let from = home.join(&c.from);
                    if file_step::checked(&from,home).ok()? { return None; }
                    let line = if let Some(to) = &c.to {
                        let dest = home.join(to);
                        file_step::allowed(&dest,home).ok()?;
                        let parent = dest.parent()?;
                        let rel_parent = parent.strip_prefix(home).ok().map(|p| p.to_string_lossy().to_lowercase());
                        let planned_dir = rel_parent.is_some_and(|p| dirs.contains(&p));
                        if !planned_dir && parent != home && !file_step::checked(parent,home).ok()? { return None; }
                        if !planned_dir && (from.parent() != Some(parent) || shell::named(&dest,None,home,&self.user_request).is_none()) { ready.ask = true; }
                        if dest.try_exists().ok()? || dest.is_symlink() { return None; }
                        format!("files {}",json!({(c.op):[c.from,to]}))
                    } else {
                        ready.ask = true;
                        format!("trash ~/{}",c.from)
                    };
                    let plan = shell::plan(&line).ok()?;
                    if plan.unknown.is_some() || plan.trashes != c.to.is_none() { return None; }
                    let (job,why) = self.allowance(&line,&plan,home);
                    if job.take.len()!=usize::from(c.op!="copy") || job.change.len()!=usize::from(c.to.is_some()) { return None; }
                    if let Some(why) = why.or_else(|| self.ordered().then(|| "Looks like a shell command".into())) {
                        let course = self.course(Risk::Ask(why),stakes::Step { text:&line,..Default::default() });
                        if matches!(course,consent::Course::Block(_) | consent::Course::Leave { .. }) { return None; }
                        ready.ask = true;
                    }
                    if ready.jobs.len()<5 { ready.summary.push_str(&format!("{} … ",c.op)); }
                    let op = if c.to.is_none() { "trashed" } else if c.op == "copy" { "copied" } else { "moved" };
                    ready.jobs.push(ReadyJob { job, op, folder: false, nonempty: false });
                }
                StepItem::Command { op, line, out } => {
                    if let Some(o) = &out {
                        if !plain_path(o) || !seen.insert(o.to_lowercase()) { return None; }
                        let dest = home.join(o);
                        file_step::allowed(&dest, home).ok()?;
                        if dest.try_exists().ok()? || dest.is_symlink() { return None; }
                        let parent = dest.parent()?;
                        let rel_parent = parent.strip_prefix(home).ok().map(|p| p.to_string_lossy().to_lowercase());
                        let planned_dir = rel_parent.is_some_and(|p| dirs.contains(&p));
                        if !planned_dir && shell::named(&dest, None, home, &self.user_request).is_none() { ready.ask = true; }
                    }
                    let plan = shell::plan(&line).ok()?;
                    if plan.unknown.is_some() || plan.changes.is_some() || plan.trashes || plan.moves { return None; }
                    let (job, why) = self.allowance(&line, &plan, home);
                    if let Some(why) = why.or_else(|| self.ordered().then(|| "Looks like a shell command".into())) {
                        let course = self.course(Risk::Ask(why), stakes::Step { text: &line, ..Default::default() });
                        if matches!(course, consent::Course::Block(_) | consent::Course::Leave { .. }) { return None; }
                        ready.ask = true;
                    }
                    if ready.jobs.len() < 5 { ready.summary.push_str(&format!("{op} … ")); }
                    ready.jobs.push(ReadyJob { job, op, folder: false, nonempty: out.is_some() });
                }
            }
        }
        if ready.jobs.len()>5 { ready.summary = format!("rename … ({} files)",ready.jobs.len()); }
        Some(ready)
    }

    // Only at the ordinary loop's terminal failure, or for an explicit repeated transformation.
    // This turn is never parsed as ordinary steps, recorded as a workflow or fed back for replay.
    pub(crate) fn script(&mut self, gate: &dyn Gate, model: &mut dyn Model, exhausted: bool) -> Result<Option<Outcome>> {
        if self.unconfirmed { return Ok(None); }
        let early = bulk(&self.user_request).is_some();
        if !exhausted && !early || exhausted && early { return Ok(None); }
        if exhausted && !shell::about(&self.user_request) && !self.user_request.contains('/') && !self.user_request.split_whitespace().any(|word| {
            word.trim_matches(|c: char| !c.is_alphanumeric()).rsplit_once('.').is_some_and(|(stem,end)|
                plain(stem) && end.starts_with(char::is_alphabetic) && end.chars().all(char::is_alphanumeric))
        }) { return Ok(None); }
        if self.mode!=Mode::Run || self.demo || self.user_request.is_empty() || self.show_only() || self.coaching() ||
            self.doubted || gate.waiting() || crate::keep_out::rules().active() { return Ok(None); }
        gate.settle()?;
        let Some(home) = self.desk.home().and_then(|p| p.canonicalize().ok()) else { return Ok(None) };
        self.claim()?;
        let result = self.try_script(gate,model,&home);
        // Drop even a denied script before the next request.
        if !matches!(result,Ok(None)) { let _ = model.fresh(); }
        result
    }

    fn try_script(&mut self, gate: &dyn Gate, model: &mut dyn Model, home: &Path) -> Result<Option<Outcome>> {
        let mut prompt = instructions(&self.user_request);
        let mut message = "That did not work. No files changed.".to_string();
        let mut ok = false;
        for attempt in 0..2 {
            gate.check()?;
            let mut bytes = 0;
            let answer = model.turn(&prompt,gate,&mut |part| { bytes += part.len(); bytes<=LIMIT })?;
            gate.check()?;
            let answer = answer.trim().strip_prefix("done ").unwrap_or(answer.trim());
            if attempt==0 && answer=="NONE" { return Ok(None); }
            if answer=="NONE" { break; }
            let start = Instant::now();
            let stop = || expired(start) || gate.check().is_err() || gate.waiting();
            let script = (bytes<=LIMIT && answer.len()<=LIMIT && !model.truncated()).then(|| serde_json::from_str::<Script>(answer).ok()).flatten();
            let Some((script,ready)) = script.as_ref().and_then(|s| Some((s,self.prepare_script(s,home,&stop)?))) else {
                gate.check()?;
                if stop() { break; }
                prompt = "One correction only. Use exactly the allowed forms and requested paths and count, or NONE.".into();
                continue;
            };
            let n = ready.jobs.len();
            diary::add(&format!("script: {} check …",ready.summary));
            if ready.ask {
                let title = if n>50 { format!("Run on {n} files?") } else { "Run this script?".into() };
                gate.ask(&title,&review_detail(format!("{}\n\n{}", script.change, script.script))?)?;
            }
            self.check_user(gate)?;
            if gate.waiting() { break; }
            self.let_go();
            let start = Instant::now();
            let stop = || expired(start) || gate.check().is_err() || gate.waiting();
            // A file may have arrived while the person was reading the question.
            if ready.ask {
                let Some(now) = self.prepare_script(script,home,&stop) else { gate.check()?; break };
                if !now.jobs.iter().map(|j| &j.job.line).eq(ready.jobs.iter().map(|j| &j.job.line)) { break; }
            }
            let mut done = 0;
            self.steps += 1;
            self.entered = true;
            self.show.step(self.steps,&script.change,"run");
            let mut effects = vec![];
            for item in ready.jobs {
                if stop() { break; }
                let ran = self.desk.command_line(&item.job,&stop);
                (self.last_act,self.unseen) = (Some(Instant::now()),true);
                gate.check()?;
                let Ok(ran) = ran else { break };
                if stop() || ran.code!=Some(0) || ran.late { break; }
                // Check every effect: folder exists, or file exists, opens, and is non-empty when generated.
                let bad_change = item.job.change.iter().any(|p| {
                    if item.folder { file_step::checked(p,home).ok() != Some(true) }
                    else { !verify_file(p, home, item.nonempty) }
                });
                if bad_change || item.job.take.iter().any(|p| !matches!(p.try_exists(),Ok(false))) { break; }
                if !item.job.line.starts_with("files ") && !item.folder && !item.job.change.is_empty() {
                    if let Ok(Some(mut h)) = file_step::undo::History::load(home, false) {
                        for p in &item.job.change {
                            if p.is_file() { let _ = h.note(home, p, None, false, &stop); }
                        }
                    }
                }
                if !item.folder { effects.push(item.op); }
                done += 1;
            }
            ok = done==n;
            let changes = ["moved","copied","trashed","converted","resized","joined","counted","listed"].into_iter().filter_map(|op| {
                let count = effects.iter().filter(|e| **e==op).count();
                (count>0).then(|| format!("{count} {op}"))
            }).collect::<Vec<_>>().join(", ");
            message = if ok { format!("Verified {changes}.") }
                else if done==0 { "That did not work. No changes verified. The first file may have changed.".into() }
                else { format!("That did not work. Verified {changes}. The next file may have changed.") };
            break;
        }
        self.finish(&message);
        Ok(Some(Outcome {ok,message}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs};

    struct Computer(PathBuf, bool);
    impl Drop for Computer {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    impl Desktop for Computer {
        fn home(&self) -> Option<PathBuf> { Some(self.0.clone()) }
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Desk".into() }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn command_line(&mut self, job: &Job, stop: &dyn Fn() -> bool) -> Result<Ran> {
            if self.1 { return Ok(Ran { code:Some(0),..Default::default() }); }
            crate::platform::file_step::run(&job.line, &self.0, stop)
        }
    }
    struct Ask(Cell<usize>);
    impl Gate for Ask {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { self.0.set(self.0.get()+1); Ok(()) }
    }
    struct Reply(usize, String);
    impl Model for Reply {
        fn label(&self) -> String { "test".into() }
        fn turn(&mut self, _: &str, _: &dyn Gate, _: &mut dyn FnMut(&str)->bool) -> Result<String> {
            self.0 += 1;
            Ok(self.1.clone())
        }
    }
    fn desk(name: &str, n: usize) -> (Session, Ask, PathBuf) {
        script_desk(name, n, false)
    }
    fn script_desk(name: &str, n: usize, pretend: bool) -> (Session, Ask, PathBuf) {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").canonicalize().unwrap().join(format!("script-{}-{name}",std::process::id()));
        fs::create_dir(&home).unwrap();
        let dir = home.join("Pebbles");
        fs::create_dir_all(&dir).unwrap();
        for i in 0..n { fs::write(dir.join(format!("stone{i}")), "blue").unwrap(); }
        let mut s = Session::new(Box::new(Computer(home,pretend)),false);
        s.user_request = format!("rename {n} files in Pebbles with prefix sky");
        (s, Ask(Cell::new(0)), dir)
    }
    fn reply(script: &str, check: &str) -> Reply {
        Reply(0,json!({"change":"Rename files","script":script,"check":check}).to_string())
    }
    fn batch() -> Reply {
        if cfg!(windows) { reply("Get-ChildItem Pebbles -File | Rename-Item -NewName { 'sky' + $_.Name }","Get-ChildItem Pebbles") }
        else { reply(r#"for f in Pebbles/*; do mv "$f" "Pebbles/sky${f##*/}"; done"#,"ls Pebbles") }
    }
    #[test]
    fn script_fixture_leaves_no_files() {
        let (s, _, dir) = desk("cleanup", 1);
        assert!(dir.join("stone0").is_file());
        drop(s);
        assert!(!dir.parent().unwrap().exists());
    }
    #[test]
    fn repair_destination() {
        let (mut s,_,d) = desk("destination",1);
        s.user_request = "move Pebbles/stone0".into();
        let home = d.parent().unwrap();
        fs::create_dir_all(home.join("Other")).unwrap();
        let (op,test) = if cfg!(windows) { ("Move-Item","Test-Path") } else { ("mv","test -f") };
        let script = Script { change:"Move".into(),script:format!("{op} Pebbles/stone0 Other/stone0"),check:format!("{test} Other/stone0") };
        assert!(s.prepare_script(&script,home,&|| false).unwrap().ask);
    }
    #[test]
    fn repair_period() {
        let (mut s,g,_) = desk("period",1);
        let mut m = Reply(0,"NONE".into());
        s.user_request = "Explain the chart.".into();
        s.script(&g,&mut m,true).unwrap();
        assert_eq!(m.0,0);
        s.user_request = "Inspect chart.ext.".into();
        s.script(&g,&mut m,true).unwrap();
        assert_eq!(m.0,1);
    }
    #[test]
    fn script_only_after_exhaustion_or_many_like_changes() {
        let (mut s,g,_) = desk("offer",1);
        let mut m = Reply(0,"NONE".into());
        assert!(s.script(&g,&mut m,false).unwrap().is_none());
        assert_eq!(m.0,0);
        s.script(&g,&mut m,true).unwrap();
        assert_eq!(m.0,1);
        s.mode = Mode::Guide;
        s.script(&g,&mut m,true).unwrap();
        assert_eq!(m.0,1);
    }
    #[cfg(target_os="macos")]
    #[test]
    fn script_hidden_delete_asks_before_any_change() {
        let (mut s,g,d) = desk("delete",2);
        s.user_request = "copy one file and trash another in Pebbles".into();
        let mut m = reply("cp Pebbles/stone0 Pebbles/new\ntrash Pebbles/stone1","test -f Pebbles/new");
        s.script(&g,&mut m,true).unwrap();
        assert_eq!((g.0.get(),m.0),(1,1));
        assert!(d.join("new").exists());
    }
    #[test]
    fn script_unreadable_tail_and_check_refused_one_repair() {
        let (mut s,g,d) = desk("opaque",2);
        for tail in ["eval thing", "sh -c x", "powershell -enc AAA", "$x Pebbles/stone1", "curl somewhere"] {
            let mut m = reply(&format!("cp Pebbles/stone0 Pebbles/new\n{tail}"),"test -f Pebbles/new");
            assert!(!s.script(&g,&mut m,true).unwrap().unwrap().ok);
            assert_eq!(m.0,2);
        }
        let mut m = batch();
        m.1 = m.1.replace("ls Pebbles","eval bad").replace("Get-ChildItem Pebbles\"","iex bad\"");
        assert!(!s.script(&g,&mut m,true).unwrap().unwrap().ok);
        assert!(!d.join("new").exists() && d.join("stone0").exists());
        assert_eq!(g.0.get(),0);
    }
    #[test]
    fn script_paths() {
        let (mut s,g,d) = desk("paths",1);
        let copy = if cfg!(windows) { "Copy-Item" } else { "cp" };
        let check = if cfg!(windows) { "Test-Path" } else { "test -f" };
        for dest in ["../out", "Pebbles/.hidden", "Library/out", "Pebbles/stone0"] {
            let mut m = reply(&format!("{copy} Pebbles/stone0 {dest}"),&format!("{check} {dest}"));
            assert!(!s.script(&g,&mut m,true).unwrap().unwrap().ok);
        }
        assert!(!d.join(".hidden").exists());
        assert_eq!(g.0.get(),0);
    }
    #[test]
    fn script_dry_list_must_match_before_writing() {
        let (mut s,g,d) = desk("dry",6);
        for request in ["rename 7 files in Pebbles with prefix sky","rename 6 files in Rocks with prefix sky"] {
            s.user_request = request.into();
            assert!(!s.script(&g,&mut batch(),false).unwrap().unwrap().ok);
        }
        fs::write(d.join("skystone5"),"old").unwrap();
        s.user_request = "rename 7 files in Pebbles with prefix sky".into();
        assert!(!s.script(&g,&mut batch(),false).unwrap().unwrap().ok);
        assert!(d.join("stone0").exists());
        assert_eq!(fs::read(d.join("skystone5")).unwrap(),b"old");
    }
    #[test]
    fn file_undo_script_batch() {
        use file_step::undo::Wish;
        let (mut s,g,d) = desk("undo",6);
        let home = d.parent().unwrap();
        Wish::On.run(home,&g,|| Ok(())).unwrap();
        assert!(s.script(&g,&mut batch(),false).unwrap().unwrap().ok);
        for _ in 0..6 { Wish::Undo.run(home,&g,|| Ok(())).unwrap(); }
        for i in 0..6 { assert_eq!(fs::read(d.join(format!("stone{i}"))).unwrap(),b"blue"); }
        assert_eq!(g.0.get(),6);
    }
    #[test]
    fn script_batch_verified_asks_once_over_fifty() {
        for n in [6,50,51] {
            let (mut s,g,d) = desk(&format!("batch{n}"),n);
            let out = s.script(&g,&mut batch(),false).unwrap().unwrap();
            assert!(out.ok,"{}",out.message);
            assert_eq!(g.0.get(),usize::from(n>50));
            assert_eq!(fs::read(d.join("skystone0")).unwrap(),b"blue");
            assert!(!d.join("stone0").exists());
        }
    }
    #[test]
    fn script_batch_through_agent() {
        let (mut s,g,d) = desk("agent",6);
        let request = "rename 6 files in Pebbles with suffix _new";
        s.user_request = request.into();
        let mut m = batch();
        m.1 = format!("done {}",m.1.replace("sky${f##*/}","${f##*/}_new").replace("'sky' + $_.Name","$_.Name + '_new'"));
        let out = crate::agent::run(&mut s,&g,request,&mut m).unwrap();
        assert!(out.ok && d.join("stone0_new").is_file(),"{} in {} calls",out.message,m.0);
        assert_eq!(m.0,1);
    }
    #[test]
    fn script_checks_disk_and_never_replays() {
        let (mut s,g,d) = script_desk("proof",6,true);
        let mut m = batch();
        let out = s.script(&g,&mut m,false).unwrap().unwrap();
        assert!(!out.ok && out.message.contains("No changes verified"));
        assert_eq!(m.0,1);
        assert!(d.join("stone0").exists());
    }
    #[test]
    fn script_denial_stops_and_diary_omits_names() {
        struct No;
        impl Gate for No {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { Err("Denied".into()) }
        }
        let (mut s,_,d) = desk("denied",51);
        let mut m = batch();
        let script: Script = serde_json::from_str(&m.1).unwrap();
        let ready = s.prepare_script(&script,d.parent().unwrap(),&||false).unwrap();
        assert_eq!(ready.summary,"rename … (51 files)");
        assert!(s.script(&No,&mut m,false).is_err());
        assert_eq!(m.0,1);
        assert!(d.join("stone0").exists());
    }
    #[test]
    fn script_rechecks_after_approval() {
        struct Arrival(PathBuf);
        impl Gate for Arrival {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> {
                fs::write(self.0.join("new"),"new").unwrap();
                Ok(())
            }
        }
        let (mut s,_,d) = desk("arrival",51);
        let out = s.script(&Arrival(d.clone()),&mut batch(),false).unwrap().unwrap();
        assert!(!out.ok && d.join("stone0").exists() && d.join("new").exists());
    }
    #[test]
    fn script_stop_between_files() {
        struct Stop(PathBuf);
        impl Gate for Stop {
            fn check(&self) -> Result<()> {
                if self.0.read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("sky")) { return Err("stop".into()); }
                Ok(())
            }
            fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
        }
        let (mut s,_,d) = desk("stop",6);
        assert!(s.script(&Stop(d.clone()),&mut batch(),false).is_err());
        assert_eq!(d.read_dir().unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("sky")).count(),1);
    }
    #[test]
    fn script_deadline() {
        assert!(!expired(Instant::now()));
        assert!(expired(Instant::now()-Duration::from_secs(20)));
    }
    #[cfg(not(windows))]
    #[test]
    fn script_widened_local_jobs_verify_undo_and_scope() {
        use file_step::undo::Wish;
        struct LocalDesk(PathBuf, bool);
        impl Desktop for LocalDesk {
            fn home(&self) -> Option<PathBuf> { Some(self.0.clone()) }
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Desk".into() }
            fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
            fn command_line(&mut self, job: &Job, stop: &dyn Fn() -> bool) -> Result<Ran> {
                if job.line.starts_with("files ") { return crate::platform::file_step::run(&job.line, &self.0, stop); }
                if self.1 {
                    // Simulate empty (0-byte) output to verify size/open check rejects it.
                    for p in &job.change { fs::write(p, b"").unwrap(); }
                    return Ok(Ran { code: Some(0), ..Default::default() });
                }
                if job.line.starts_with("cat ") {
                    let mut buf = Vec::new();
                    for tok in job.line.split_whitespace().skip(1).take_while(|t| *t != ">") {
                        let p = self.0.join(tok.trim_start_matches("~/"));
                        if p.is_file() { buf.extend(fs::read(p).unwrap()); buf.push(b'\n'); }
                    }
                    for p in &job.change { fs::write(p, &buf).unwrap(); }
                    return Ok(Ran { code: Some(0), ..Default::default() });
                }
                if job.line.starts_with("wc ") || job.line.starts_with("ls ") || job.line.starts_with("sips ") {
                    for p in &job.change { fs::write(p, b"verified-output\n").unwrap(); }
                    return Ok(Ran { out: b"3 total\n".to_vec(), code: Some(0), ..Default::default() });
                }
                Err("unexpected command".into())
            }
        }
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").canonicalize().unwrap().join(format!("script-wide-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let dir = home.join("Notes");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(home.join(".Trash")).unwrap();
        fs::create_dir_all(home.join("Other")).unwrap();
        fs::write(home.join("Other/x.txt"), "secret").unwrap();
        for i in 0..3 { fs::write(dir.join(format!("n{i}.txt")), format!("line {i}")).unwrap(); }
        let g = Ask(Cell::new(0));
        Wish::On.run(&home, &g, || Ok(())).unwrap();

        let mk = |req: &str, empty: bool| {
            let mut s = Session::new(Box::new(LocalDesk(home.clone(), empty)), false);
            s.user_request = req.into();
            s
        };
        // 1. Join files in Notes -> new file, verified, recorded in undo.
        let mut s = mk("join the txt files in Notes", false);
        let mut m = reply("cat Notes/*.txt > Notes/joined.txt", "test -f Notes/joined.txt");
        let out = s.script(&g, &mut m, true).unwrap().unwrap();
        assert!(out.ok && dir.join("joined.txt").is_file(), "{}", out.message);
        // Refuses overwriting existing joined.txt.
        let mut m2 = reply("cat Notes/*.txt > Notes/joined.txt", "test -f Notes/joined.txt");
        assert!(!s.script(&g, &mut m2, true).unwrap().unwrap().ok);
        // Undo removes joined.txt to Trash.
        Wish::Undo.run(&home, &g, || Ok(())).unwrap();
        assert!(!dir.join("joined.txt").exists());

        // 2. Scope: refuses folder not named in request ("Other" when request asks about "Notes").
        let mut m3 = reply("cat Other/*.txt > Other/joined.txt", "test -f Other/joined.txt");
        assert!(!s.script(&g, &mut m3, true).unwrap().unwrap().ok);

        // 3. Empty (0-byte) output fails verification.
        let mut s_empty = mk("count lines in Notes", true);
        let mut m4 = reply("wc -l Notes/*.txt > Notes/counts.txt", "test -f Notes/counts.txt");
        assert!(!s_empty.script(&g, &mut m4, true).unwrap().unwrap().ok);
        let _ = fs::remove_file(dir.join("counts.txt"));

        // 4. Count, list to table, sort by date, convert, resize all work through the same check.
        let mut s_cnt = mk("count lines in Notes", false);
        let mut m_cnt = reply("wc -l Notes/*.txt > Notes/counts.txt", "test -f Notes/counts.txt");
        assert!(s_cnt.script(&g, &mut m_cnt, true).unwrap().unwrap().ok);

        let mut s_tbl = mk("list files in Notes to a table", false);
        let mut m_tbl = reply("ls -l Notes/*.txt > Notes/table.csv", "test -f Notes/table.csv");
        assert!(s_tbl.script(&g, &mut m_tbl, true).unwrap().unwrap().ok);

        let mut s_sort = mk("sort files in Notes by date", false);
        let mut m_sort = reply(r#"for f in Notes/*.txt; do cp "$f" "Sorted/$(date -r "$f" +%Y-%m-%d)/${f##*/}"; done"#, "ls Sorted");
        assert!(s_sort.script(&g, &mut m_sort, true).unwrap().unwrap().ok);

        #[cfg(target_os = "macos")]
        {
            let mut s_conv = mk("convert images in Notes to jpeg", false);
            let mut m_conv = reply(r#"for f in Notes/*.txt; do sips -s format jpeg "$f" --out "Converted/${f%.*}.jpeg"; done"#, "ls Converted");
            assert!(s_conv.script(&g, &mut m_conv, true).unwrap().unwrap().ok);

            let mut s_res = mk("resize images in Notes", false);
            let mut m_res = reply(r#"for f in Notes/*.txt; do sips -Z 800 "$f" --out "Resized/${f##*/}"; done"#, "ls Resized");
            assert!(s_res.script(&g, &mut m_res, true).unwrap().unwrap().ok);
        }

        let _ = fs::remove_dir_all(&home);
    }
    #[cfg(not(windows))]
    #[test]
    fn widened_unnamed_destination_asks_before_writing() {
        let (mut s, _, d) = desk("wide-dest", 2);
        let home = d.parent().unwrap();
        fs::create_dir_all(home.join("Other")).unwrap();
        s.user_request = "join the files in Pebbles".into();
        let script = Script { change: "Join".into(), script: "cat Pebbles/* > Other/joined.txt".into(), check: "test -f Other/joined.txt".into() };
        assert!(s.prepare_script(&script, home, &|| false).unwrap().ask);
    }
}
