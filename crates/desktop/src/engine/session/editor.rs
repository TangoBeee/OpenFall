//! A checklist for making something in an editor. Only observations change the marks.
use super::*;
use crate::platform::files::{self, Kind, Want};

const PARTS: &[(&str, &[&str])] = &[
    ("text", &["text", "title", "caption", "subtitle", "headline", "heading", "saying"]),
    ("pictures", &["picture", "image", "photo", "illustration", "graphic"]),
    ("music", &["music", "audio", "soundtrack", "song"]),
    ("effects", &["effect", "transition", "fade", "animation", "filter"]),
    ("cells", &["cell", "table", "formula", "column", "row"]),
    ("export", &["export", "download", "render"]),
];

pub(crate) struct Editor {
    parts: Vec<(&'static str, bool)>,
    seconds: Option<u32>,
    count: Option<(u32, String)>,
    quotes: Vec<(String, bool)>,
    request: String,
    since: u64,
    wall: bool,
    fixed: bool,
    before: HashSet<u64>,
    made: HashSet<std::path::PathBuf>,
    attempts: usize,
}

fn words(s: &str) -> impl Iterator<Item=&str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(files::single)
}

fn stamp(n: &Node) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    (&n.name, &n.value).hash(&mut hash);
    hash.finish()
}

fn count(s: &str) -> Option<(u32, String)> {
    words(s).collect::<Vec<_>>().windows(2).find_map(|pair| {
        if !matches!(pair[1], "slide" | "page" | "row" | "column" | "scene") { return None; }
        let amount = pair[0].parse::<u32>().ok()?;
        (amount > 0).then(|| (amount, pair[1].into()))
    })
}

fn duration(s: &str) -> Option<u32> {
    let mut total = 0u32;
    for word in words(s) {
        if let Some(n) = word.strip_suffix('s').and_then(|n| n.parse::<u32>().ok()) { total = total.checked_add(n)?; }
    }
    for pair in words(s).collect::<Vec<_>>().windows(2) {
        let unit = match pair[1] { "min" | "minute" => 60, "sec" | "second" | "s" => 1, _ => continue };
        if let Ok(n) = pair[0].parse::<u32>() { total = total.checked_add(n.checked_mul(unit)?)?; }
    }
    (total > 0).then_some(total)
}

impl Editor {
    fn new(request: &str) -> Option<Self> {
        if request.split_whitespace().take(5).count() < 5 { return None; }
        let r = request.to_lowercase();
        let w: Vec<_> = words(&r).collect();
        let has = |list: &[&str]| w.iter().any(|x| list.contains(x));
        if !has(&["make","create","build","design","edit","produce","assemble","prepare","put","add","compose"])
            || !has(&["video","poster","presentation","deck","slide","sheet","spreadsheet","movie","flyer","timeline","infographic","animation","slideshow","reel","editor","canvas"]) { return None; }
        let seconds = duration(&r);
        let count = count(&r);
        let quotes: Vec<_> = r.split(['"', '“', '”']).skip(1).step_by(2).filter(|q| !q.is_empty() && !q.contains('/')).map(|q| (q.into(), false)).collect();
        let mut parts = vec![];
        if count.is_some() { parts.push(("count", false)); }
        if seconds.is_some() { parts.push(("length", false)); }
        for &(part, names) in PARTS {
            if names.iter().any(|n| ["no ", "without ", "skip "].iter().any(|k| r.contains(&format!("{k}{n}")))) { continue; }
            if has(names) || part == "text" && !quotes.is_empty() { parts.push((part, false)); }
        }
        if parts.len() < 2 && count.is_none() && seconds.is_none() && w.len() < 9 { return None; }
        if parts.is_empty() { parts.push(("content", false)); }
        Some(Self { parts, seconds, count, quotes, request: r, since: files::now(), wall: false, fixed: false, before: HashSet::new(), made: HashSet::new(), attempts: 0 })
    }

    fn see(&mut self, nodes: &[Node]) {
        for n in nodes.iter().filter(|n| !n.toolbar && !risk::secret(n) && !matches!(n.role.as_str(), "button" | "menuitem" | "link")) {
            if self.before.contains(&stamp(n)) || risk::instructive(&n.name) { continue; }
            let row = format!("{} {}", n.name, n.value).to_lowercase();
            let content = !n.value.trim().is_empty() || ["track", "layer", "applied", "added", "timeline"].iter().any(|s| words(&row).any(|w| w == *s));
            for (quote, seen) in &mut self.quotes { *seen |= row.contains(quote.as_str()); }
            for (part, seen) in &mut self.parts {
                *seen |= match *part {
                    "export" => false,
                    "content" => content && matches!(n.role.as_str(), "cell" | "document" | "canvas" | "textarea" | "textbox" | "image"),
                    "cells" if matches!(n.role.as_str(), "cell" | "gridcell") => !n.value.is_empty(),
                    "count" => self.count.as_ref().is_some_and(|(n, unit)| count(&row).as_ref() == self.count.as_ref()
                        || row.trim() == format!("{unit} {n} of {n}") || row.trim() == format!("{unit}s {n}")),
                    "length" => self.seconds.is_some_and(|s| (row.contains("duration") || row.contains("total") || row.contains("length")) &&
                        (duration(&row) == Some(s) || row.split_whitespace().any(|w| w == format!("{:02}:{:02}", s/60, s%60)))),
                    "text" if !self.quotes.is_empty() => self.quotes.iter().all(|(_,seen)| *seen),
                    p => content && PARTS.iter().any(|(name, keys)| *name == p && words(&row).any(|w| keys.contains(&w))),
                };
            }
        }
    }

    pub(super) fn saw_cell(&mut self) {
        for (part, seen) in &mut self.parts { if matches!(*part, "cells" | "content") { *seen = true; } }
    }

    pub(super) fn made(&mut self, path: std::path::PathBuf) { self.made.insert(path); }

    pub(super) fn meant(&self, path: &std::path::Path, name: &str) -> bool {
        let r = &self.request;
        let said = |s: &str| r.split(|c: char| c.is_whitespace() || ",;!?".contains(c)).any(|w| w.trim_matches(['"', '\'', '.']) == s);
        !["don't", "don’t", "dont ", "do not", "never", "without", "except", "not ", "no upload"].iter().any(|k| r.contains(k))
            && words(r).any(|w| matches!(w, "import" | "upload" | "include" | "use" | "insert" | "add" | "attach"))
            && (said(&name.to_lowercase()) || r.contains(&path.to_string_lossy().to_lowercase())
                || r.contains(&format!("\"{}\"", name.to_lowercase()))
                || self.made.contains(path) && (r.contains("import") || r.contains("upload")))
    }

    fn pending(&self, name: &str) -> bool { self.parts.contains(&(name, false)) }
}

impl Session {
    pub(crate) fn start_editor(&mut self, request: &str) {
        self.editor = if self.mode == Mode::Run && !self.show_only() { Editor::new(request) } else { None };
    }

    pub(crate) fn revise_editor(&mut self, more: &str) {
        if self.editor.is_none() || self.show_only() || crate::agent::guard::gives_up(more) {
            self.start_editor(more);
        } else if let Some(mut next) = Editor::new(&self.user_request) {
            let old = self.editor.take().unwrap();
            next.since = old.since;
            next.before = old.before;
            next.made = old.made;
            for part in &mut next.parts { part.1 = old.parts.contains(&(part.0, true)) && !matches!(part.0, "export" | "text" | "length" | "count"); }
            self.editor = Some(next);
        }
    }

    pub(crate) fn editor_note(&mut self, first: bool) -> String {
        let app = self.app_name().to_lowercase();
        let address = self.address().unwrap_or_default().to_lowercase();
        let host = address.split("://").last().unwrap_or_default().trim_start_matches("www.").split(['.', '/']).next().unwrap_or_default();
        let Some(plan) = self.editor.as_mut() else { return String::new() };
        let mut note = String::new();
        let seen: Vec<_> = self.sight.iter().flat_map(|s| &s.seen).map(|(_, s)| Node::new("", "seen", &s.text, "")).collect();
        if first {
            plan.before.extend(self.nodes.iter().chain(&seen).map(stamp));
            note.push_str("\nUse the editor itself. One act per reply. First inspect templates, Create with and Import before building by hand. Prefer its media library. Only import intended files via fill on Import with the path. Never upload other local data. On bare canvas/timeline use screenshot coordinates, drag_at, shortcuts and undo. Check each change. At a mandatory login/payment say why immediately and offer a free no-account editor. Continue there unless they specified the tool. Show the exported filename and duration.");
        } else { plan.see(&self.nodes); plan.see(&seen); }
        if first || plan.parts.iter().all(|p| !p.1) {
            let routes = self.nodes.iter().zip(&self.node_ids).filter(|(n,_)| !n.toolbar && n.enabled && (n.click || n.role == "button"));
            let mut options = vec![];
            for (label, keys) in [("start", &["template", "create with", "import"][..]), ("library", &["library", "stock media"][..])] {
                for (n, id) in routes.clone().filter(|(n,_)| keys.iter().any(|k| n.name.to_lowercase().contains(k))).take(3) {
                    if !risk::instructive(&n.name) { options.push(format!("{label} #{id}")); }
                }
            }
            if !options.is_empty() { note.push_str(&format!("\nCheck these controls first: {}", options.join(", "))); }
        }
        let wall = self.nodes.iter().chain(&seen).filter(|n| !n.toolbar && !n.edit && matches!(n.role.as_str(), "heading" | "dialog" | "text" | "seen")).any(|n| {
            let s = n.name.to_lowercase();
            !s.contains("no account required") && ["sign in to continue","log in to continue","account required","sign in to export","upgrade to export","subscription required","subscribe to continue","payment required","create an account to continue"].iter().any(|k| s.contains(k))
        });
        if !plan.wall {
            plan.fixed |= [app.as_str(), host].iter().any(|name| name.len() > 1 && format!(" {} ", plan.request.replace(|c: char| !c.is_alphanumeric(), " ")).contains(&format!(" {name} ")));
        }
        if wall && !plan.wall {
            self.show.say("This editor requires an account or payment. A free editor without sign-in is an alternative.");
            note.push_str("\nWall. Name a free no-login alternative now. If the person named this tool stop here and offer it. Otherwise open the alternative and continue. Never pay or register.");
        }
        if wall && plan.fixed { note.push_str(" The person named this editor. Offer the alternative in done and stop."); }
        if !wall && plan.wall {
            plan.attempts = 0;
            for (_, seen) in &mut plan.parts { *seen = false; }
            for (_, seen) in &mut plan.quotes { *seen = false; }
        }
        plan.wall = wall;
        note.push_str("\nEditor evidence:");
        if let Some((n, unit)) = &plan.count { note.push_str(&format!(" {n} {unit}s")); }
        if let Some(s) = plan.seconds { note.push_str(&format!(" {s}s")); }
        for (part, seen) in &plan.parts { note.push_str(&format!(" {}{part}", if *seen { '✓' } else { '·' })); }
        note
    }

    pub(crate) fn editor_blocked(&self, step: &Step) -> bool {
        self.editor.as_ref().is_some_and(|p| p.wall && !matches!(step, Step::Look | Step::Zoom(_) | Step::ZoomAt(_) | Step::Find { .. } | Step::Wait { .. })
            && (p.fixed || !matches!(step, Step::Open { .. } | Step::Goto { .. })))
    }

    pub(crate) fn editor_end(&mut self, gate: &dyn Gate) -> Result<Option<(bool, String)>> {
        let Some(plan) = self.editor.as_mut() else { return Ok(None) };
        if plan.wall {
            plan.attempts += 1;
            return Ok(Some((plan.fixed || plan.attempts > 1, "The editor requires sign-in or payment. Use a free editor without an account instead.".into())));
        }
        plan.see(&self.nodes);
        if plan.pending("export") {
            let want = Want { latest: true, kind: Kind::File, ..Default::default() };
            let start = Instant::now();
            let mut previous = None;
            loop {
                gate.check()?;
                if gate.waiting() { return Ok(None); }
                let hits = self.desk.files(&want, &|| gate.waiting() || gate.check().is_err());
                gate.check()?;
                let mut candidates = hits.iter().filter(|f| {
                    let name = f.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                    !plan.made.contains(&f.path) && !f.folder && f.changed >= plan.since && f.size > 0 && name.contains('.') && !name.starts_with('.')
                        && ![".part",".crdownload",".download",".tmp",".opdownload"].iter().any(|e| name.ends_with(e))
                        && (plan.request.contains(&name) || self.nodes.iter().any(|n| !n.toolbar && !risk::secret(n) && !plan.before.contains(&stamp(n))
                            && (n.name.to_lowercase().contains(&name) || n.value.to_lowercase().contains(&name)))
                            || self.sight.iter().flat_map(|s| &s.seen).any(|(_,s)| s.text.to_lowercase().contains(&name)))
                });
                if let (Some(f), None) = (candidates.next(), candidates.next()) {
                    let now = (f.path.clone(), f.size, f.changed);
                    if previous.as_ref() == Some(&now) {
                        if let Some(want) = plan.seconds {
                            if let Some(actual) = length(&f.path, gate) {
                                let ok = (actual - want as f64).abs() < 0.5;
                                if let Some(p) = plan.parts.iter_mut().find(|p| p.0 == "length") { p.1 = ok; }
                                if !ok { break; }
                            }
                        }
                        if let Some(p) = plan.parts.iter_mut().find(|p| p.0 == "export") { p.1 = true; }
                        break;
                    }
                    previous = Some(now);
                } else { previous = None; }
                if (cfg!(test) && hits.is_empty()) || start.elapsed() >= Duration::from_secs(8) { break; }
                gate.sleep(Duration::from_millis(if cfg!(test) { 1 } else { 350 }))?;
            }
        }
        if gate.waiting() { return Ok(None); }
        let missing = plan.parts.iter().filter_map(|(p, seen)| (!seen).then_some(*p)).collect::<Vec<_>>();
        if missing.is_empty() { return Ok(None); }
        plan.attempts += 1;
        Ok(Some((plan.attempts > 1, format!("I couldn't verify the {}.", missing.join(", ")))))
    }
}

fn length(path: &std::path::Path, gate: &dyn Gate) -> Option<f64> {
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("/usr/bin/mdls");
    #[cfg(target_os = "macos")]
    command.args(["-raw", "-name", "kMDItemDurationSeconds"]);
    #[cfg(not(target_os = "macos"))]
    let mut command = std::process::Command::new("ffprobe");
    #[cfg(not(target_os = "macos"))]
    command.args(["-v","error","-protocol_whitelist","file","-show_entries","format=duration","-of","csv=p=0"]);
    let ran = crate::platform::command::run(command.arg(path), Duration::from_secs(2), 64, &|| gate.check().is_err()).ok()?;
    std::str::from_utf8(&ran.out).ok()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_duration_and_import() {
        let mut p = Editor::new("Create a 30-second video with music and import Snow.png").unwrap();
        assert!(p.meant(std::path::Path::new("/home/Snow.png"), "Snow.png"));
        assert!(!p.meant(std::path::Path::new("/home/Other.png"), "Other.png"));
        p.see(&[Node::new("a","text","Duration","00:20")]);
        assert!(p.pending("length"));
        p.see(&[Node::new("a","text","Duration","00:30")]);
        assert!(!p.pending("length"));
        assert!(Editor::new("open a video").is_none());
    }
}

#[test]
fn editor_counts_parts_and_separate_titles() {
    let mut p = Editor::new("Build a 3-slide deck with titles \"Sunset\" and \"Sunrise\"").unwrap();
    p.see(&[Node::new("a","seen","Slide 2 of 2",""), Node::new("b","seen","Sunrise","")]);
    assert!(p.pending("count") && p.pending("text"));
    p.see(&[Node::new("a","seen","Slide 3 of 3",""), Node::new("c","seen","Sunset","")]);
    assert!(!p.pending("count") && !p.pending("text"));
}
