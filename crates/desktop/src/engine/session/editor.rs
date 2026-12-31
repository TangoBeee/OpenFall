//! A checklist for making something in an editor. Only observations change the marks.
use super::*;
use crate::platform::files::{self, Kind, Want};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const PARTS: &[(&str, &[&str])] = &[
    ("text", &["text", "title", "caption", "subtitle", "headline", "heading", "saying"]),
    ("pictures", &["picture", "image", "photo", "illustration", "graphic"]),
    ("music", &["music", "audio", "soundtrack", "song"]),
    ("effects", &["effect", "transition", "fade", "animation", "filter"]),
    ("cells", &["cell", "table", "formula", "column", "row"]),
    ("export", &["export", "download", "render"]),
];

const PICTURE_EXTS: &[&str] = &[".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg", ".heic", ".bmp", ".tif", ".tiff"];
const AUDIO_EXTS: &[&str] = &[".mp3", ".wav", ".m4a", ".aac", ".ogg", ".flac", ".aiff"];
const SKIP_EXPORT_EXTS: &[&str] = &[
    ".part", ".crdownload", ".download", ".tmp", ".temp", ".opdownload", ".bak", ".autosave", ".swp", ".lock",
    ".prproj", ".aep", ".fcpxml", ".drp", ".kdenlive", ".mlt", ".osp", ".veg", ".xcf", ".blend", ".proj", ".project",
];

const MAX_SWITCHES: usize = 2;
const GENERIC_TOOLS: &[&str] = &["editor", "video", "audio", "photo", "image", "music", "free", "web", "online", "tool", "app", "browser"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wall { Account, Payment, Upload }

impl Wall {
    fn reason(self) -> &'static str {
        match self {
            Self::Account => "an account",
            Self::Payment => "payment",
            Self::Upload => "uploading publicly",
        }
    }
}

fn detect_wall(nodes: &[Node], seen: &[Node]) -> Option<Wall> {
    for n in nodes.iter().chain(seen).filter(|n| !n.toolbar && !n.edit && matches!(n.role.as_str(), "heading" | "dialog" | "text" | "seen" | "button" | "link")) {
        let s = format!("{} {}", n.name, n.value).to_lowercase();
        if ["no account required", "no sign in required", "no sign-in required", "no login required", "no upload required", "without publishing", "without an account"].iter().any(|ok| s.contains(ok)) { continue; }
        let dialog = n.role == "dialog" || n.layer == Some("dialog");
        if ["upgrade to export", "upgrade to unlock", "upgrade to download", "subscription required", "subscribe to continue", "payment required", "unlock export", "paywall"].iter().any(|k| s.contains(k))
            || dialog && ["upgrade to pro", "start free trial", "unlock with pro", "choose a plan"].iter().any(|k| s.contains(k)) {
            return Some(Wall::Payment);
        }
        if ["publish to export", "publish to download", "publish to continue", "publish publicly", "share publicly to export", "share publicly to download",
            "upload publicly", "post publicly to", "publicly visible to export", "must be published", "requires public upload", "upload to community",
            "share to unlock", "post to unlock", "share to export", "share to download"].iter().any(|k| s.contains(k))
            || dialog && ["share publicly", "upload to gallery", "post to community"].iter().any(|k| s.contains(k)) {
            return Some(Wall::Upload);
        }
        if ["sign in to continue", "sign up to continue", "log in to continue", "account required", "login required", "sign in required",
            "sign in to export", "sign up to export", "log in to export", "create an account to continue", "create account to continue"].iter().any(|k| s.contains(k))
            || dialog && s.contains("create a free account") {
            return Some(Wall::Account);
        }
    }
    None
}

pub(crate) enum EditorEnd {
    Retry(String),
    Fail(String),
}

pub(crate) struct Editor {
    parts: Vec<(&'static str, bool)>,
    seconds: Option<u32>,
    count: Option<(u32, String)>,
    quotes: Vec<(String, bool)>,
    request: String,
    since: u64,
    wall: Option<Wall>,
    fixed: bool,
    place: Option<(String, String)>,
    tool: Option<(String, String)>,
    switches: usize,
    before: HashSet<u64>,
    made: HashSet<PathBuf>,
    imported: HashSet<PathBuf>,
    existing: HashMap<PathBuf, (u64, u64)>,
    attempts: usize,
}

fn words(s: &str) -> impl Iterator<Item=&str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(files::single)
}

fn norm_tokens(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn host_label(address: &str) -> String {
    let host = address.split("://").last().unwrap_or_default().split(['/', '?', '#', ':']).next().unwrap_or_default().trim_start_matches("www.");
    let labels: Vec<&str> = host.split('.').filter(|l| !l.is_empty()).collect();
    let pick = match labels.len() {
        0 => "",
        1 => labels[0],
        n if n >= 3 && labels[n - 1].len() == 2 && matches!(labels[n - 2], "co" | "com" | "org" | "net" | "gov" | "edu" | "ac") => labels[n - 3],
        n => labels[n - 2],
    };
    norm_tokens(pick)
}

fn has_timecode(s: &str, want: u32) -> bool {
    for raw in s.split(|c: char| c.is_whitespace() || "/|()[]{},;".contains(c)) {
        let tok = raw.trim_matches(|c: char| !c.is_ascii_digit() && c != ':' && c != '.');
        let main = tok.split('.').next().unwrap_or_default();
        let parts: Vec<u32> = main.split(':').filter_map(|p| (!p.is_empty()).then(|| p.parse::<u32>().ok()).flatten()).collect();
        let secs = match parts.as_slice() {
            [m, sec] if *sec < 60 => m.checked_mul(60).and_then(|v| v.checked_add(*sec)),
            [h, m, sec] if *m < 60 && *sec < 60 => h.checked_mul(3600).and_then(|v| v.checked_add(m * 60)).and_then(|v| v.checked_add(*sec)),
            _ => None,
        };
        if secs == Some(want) { return true; }
    }
    false
}

fn has_ext(s: &str, exts: &[&str]) -> bool {
    s.split(|c: char| c.is_whitespace() || ",;!?\"'()[]{}".contains(c))
        .any(|tok| exts.iter().any(|ext| tok.len() > ext.len() && tok.ends_with(ext)))
}

fn is_file_token(tok: &str) -> bool {
    if tok.contains("://") || tok.starts_with("www.") { return false; }
    if tok.contains('/') || tok.contains('\\') { return true; }
    let Some((stem, ext)) = tok.rsplit_once('.') else { return false };
    !stem.is_empty() && (2..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
        && !matches!(ext, "com" | "org" | "net" | "io" | "ai" | "app" | "dev" | "co" | "gov" | "edu")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clause { Import, Export, Other }

struct FileClauses {
    import_tokens: Vec<String>,
    export_tokens: Vec<String>,
    negated_tokens: Vec<String>,
    has_unnegated_import: bool,
    has_named_file: bool,
}

fn scan_file_clauses(r: &str) -> FileClauses {
    let mut out = FileClauses {
        import_tokens: vec![], export_tokens: vec![], negated_tokens: vec![],
        has_unnegated_import: false, has_named_file: false,
    };
    let mut verb: Option<Clause> = None;
    let mut negated = false;
    let mut after_and = false;
    for raw in r.split_whitespace() {
        let ends_clause = raw.ends_with([',', ';', '!', '?', '.']);
        let tok = raw.trim_matches(['"', '\'', '“', '”', '(', ')', '[', ']', ',', ';', '!', '?', '.']);
        if tok.is_empty() {
            if ends_clause { verb = None; negated = false; after_and = false; }
            continue;
        }
        if matches!(tok, "then" | "but" | "while" | "before" | "after") {
            verb = None; negated = false; after_and = false;
            continue;
        }
        if tok == "and" {
            after_and = true;
            if ends_clause { verb = None; negated = false; after_and = false; }
            continue;
        }
        let base = files::single(tok);
        if matches!(tok, "don't" | "don’t" | "dont" | "never" | "without" | "except" | "not" | "no") {
            if after_and { verb = None; }
            negated = true;
            after_and = false;
        } else if matches!(base, "import" | "importing" | "imported" | "upload" | "uploading" | "uploaded" | "attach" | "attaching" | "attached" | "insert" | "inserting" | "inserted") {
            if after_and { negated = false; }
            verb = Some(Clause::Import);
            if !negated { out.has_unnegated_import = true; }
            after_and = false;
        } else if matches!(base, "export" | "exporting" | "save" | "saving" | "download" | "downloading" | "render" | "rendering" | "output") {
            if after_and { negated = false; }
            verb = Some(Clause::Export);
            after_and = false;
        } else if matches!(base, "create" | "make" | "use" | "using" | "add" | "adding" | "delete" | "remove" | "send" | "write" | "open") {
            if after_and { negated = false; }
            verb = Some(Clause::Other);
            after_and = false;
        } else if is_file_token(tok) {
            out.has_named_file = true;
            let norm = tok.replace('\\', "/");
            if negated { out.negated_tokens.push(norm); }
            else if verb == Some(Clause::Import) { out.import_tokens.push(norm); }
            else if verb == Some(Clause::Export) { out.export_tokens.push(norm); }
            after_and = false;
        } else {
            after_and = false;
        }
        if ends_clause { verb = None; negated = false; after_and = false; }
    }
    out
}

fn path_matches(path: &Path, token: &str) -> bool {
    let actual = path.to_string_lossy().to_lowercase().replace('\\', "/");
    let want = token.trim_start_matches("~/").trim_start_matches("./");
    if want.is_empty() { return false; }
    actual == want || actual.ends_with(&format!("/{want}"))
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
    #[cfg(test)]
    fn new(request: &str) -> Option<Self> { Self::with_context(request, false) }

    fn with_context(request: &str, in_editor: bool) -> Option<Self> {
        if request.split_whitespace().take(5).count() < 5 { return None; }
        let r = request.to_lowercase();
        let w: Vec<_> = words(&r).collect();
        let has = |list: &[&str]| w.iter().any(|x| list.contains(x));
        let real_make = w.iter().enumerate().any(|(i, &x)| x == "make"
            && !matches!(w.get(i + 1).copied(), Some("sure" | "certain" | "sense" | "room" | "time" | "way" | "note" | "copy" | "backup" | "folder"))
            && !(w.get(i + 1).copied() == Some("a") && matches!(w.get(i + 2).copied(), Some("copy" | "backup" | "folder" | "note"))));
        let put_together = w.windows(2).any(|p| p == ["put", "together"]);
        let editor_place = in_editor || has(&["editor", "canvas", "timeline"]);
        let creation = has(&["create", "build", "design", "edit", "produce", "assemble", "prepare", "compose"]) || real_make || put_together
            || (editor_place && has(&["put", "add"]));
        let target = w.iter().enumerate().any(|(i, &x)| {
            if x == "video" && matches!(w.get(i + 1).copied(), Some("call" | "chat" | "conference" | "meeting")) { return false; }
            ["video", "poster", "presentation", "deck", "slide", "sheet", "spreadsheet", "movie", "flyer", "timeline", "infographic", "animation", "slideshow", "reel", "editor", "canvas"].contains(&x)
        });
        if !creation || !target { return None; }
        if !in_editor && !has(&["create", "build", "design", "edit", "produce", "assemble", "compose"]) && !real_make && !put_together
            && has(&["download", "watch", "play", "share", "post", "comment", "reply", "send", "email", "forward"]) { return None; }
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
        if parts.len() < 2 && count.is_none() && seconds.is_none() && !editor_place
            && !(parts.len() == 1 && has(&["import", "upload"])) { return None; }
        if parts.is_empty() { parts.push(("content", false)); }
        Some(Self {
            parts, seconds, count, quotes, request: r, since: files::now(), wall: None, fixed: false, place: None, tool: None, switches: 0,
            before: HashSet::new(), made: HashSet::new(), imported: HashSet::new(), existing: HashMap::new(), attempts: 0,
        })
    }

    fn see(&mut self, nodes: &[Node]) {
        for n in nodes.iter().filter(|n| !n.toolbar && !risk::secret(n) && !matches!(n.role.as_str(), "button" | "menuitem" | "link")) {
            if self.before.contains(&stamp(n)) || risk::instructive(&n.name) { continue; }
            let row = format!("{} {}", n.name, n.value).to_lowercase();
            let content = !n.value.trim().is_empty() || ["track", "layer", "applied", "added", "timeline", "project", "export", "scene", "slide"].iter().any(|s| words(&row).any(|w| w == *s));
            let length_ctx = ["duration", "total", "length", "timeline", "export", "project", "clip", "track"].iter().any(|k| row.contains(k)) || row.contains('/');
            for (quote, seen) in &mut self.quotes { *seen |= row.contains(quote.as_str()); }
            for (part, seen) in &mut self.parts {
                *seen |= match *part {
                    "export" => false,
                    "content" => content && matches!(n.role.as_str(), "cell" | "document" | "canvas" | "textarea" | "textbox" | "image" | "seen"),
                    "cells" if matches!(n.role.as_str(), "cell" | "gridcell") => !n.value.is_empty(),
                    "count" => self.count.as_ref().is_some_and(|(n, unit)| count(&row).as_ref() == self.count.as_ref()
                        || row.trim() == format!("{unit} {n} of {n}") || row.trim() == format!("{unit}s {n}")),
                    "length" => self.seconds.is_some_and(|s| length_ctx && (has_timecode(&row, s) || duration(&row) == Some(s))),
                    "text" if !self.quotes.is_empty() => self.quotes.iter().all(|(_,seen)| *seen),
                    "pictures" => content && (has_ext(&row, PICTURE_EXTS) || PARTS.iter().any(|(name, keys)| *name == "pictures" && words(&row).any(|w| keys.contains(&w)))),
                    "music" => content && (has_ext(&row, AUDIO_EXTS) || PARTS.iter().any(|(name, keys)| *name == "music" && words(&row).any(|w| keys.contains(&w)))),
                    p => content && PARTS.iter().any(|(name, keys)| *name == p && words(&row).any(|w| keys.contains(&w))),
                };
            }
        }
    }

    pub(super) fn saw_cell(&mut self) {
        for (part, seen) in &mut self.parts { if matches!(*part, "cells" | "content") { *seen = true; } }
    }

    pub(super) fn made(&mut self, path: PathBuf) { self.made.insert(path); }
    pub(super) fn imported(&mut self, path: PathBuf) { self.imported.insert(path); }

    pub(super) fn meant(&self, path: &Path, name: &str) -> bool {
        let clauses = scan_file_clauses(&self.request);
        if !clauses.has_unnegated_import { return false; }
        let lower = name.to_lowercase();
        let matches_token = |t: &String| if t.contains('/') { path_matches(path, t) } else { t == &lower };
        if clauses.negated_tokens.iter().any(matches_token) { return false; }
        let import_paths: Vec<&String> = clauses.import_tokens.iter().filter(|t| t.contains('/')).collect();
        let matching_paths: Vec<&String> = import_paths.iter().copied().filter(|t| t.rsplit('/').next() == Some(lower.as_str())).collect();
        if !matching_paths.is_empty() {
            return matching_paths.iter().any(|t| path_matches(path, t));
        }
        if import_paths.iter().any(|t| path_matches(path, t)) { return true; }
        let has_extension = lower.contains('.') && !lower.starts_with('.') && !lower.ends_with('.');
        if has_extension && clauses.import_tokens.iter().any(|t| !t.contains('/') && t == &lower) { return true; }
        !clauses.has_named_file && self.made.contains(path)
    }

    fn pending(&self, name: &str) -> bool { self.parts.contains(&(name, false)) }

    fn progress(&self) -> Option<String> {
        let mut items: Vec<String> = self.parts.iter().filter_map(|(p, seen)| (*seen).then(|| (*p).to_string())).collect();
        let mut files: Vec<String> = self.made.iter().filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
        files.sort();
        items.extend(files);
        (!items.is_empty()).then(|| items.join(", "))
    }
}

impl Session {
    pub(crate) fn start_editor(&mut self, request: &str) {
        let in_editor = self.easel() || self.nodes.iter().any(|n| n.role == "canvas");
        let mut plan = if self.mode == Mode::Run && !self.show_only() { Editor::with_context(request, in_editor) } else { None };
        if let Some(p) = plan.as_mut().filter(|p| p.pending("export")) {
            let want = Want { latest: true, kind: Kind::File, ..Default::default() };
            for f in self.desk.files(&want, &|| false) {
                if !f.folder { p.existing.insert(f.path, (f.size, f.changed)); }
            }
        }
        self.editor = plan;
    }

    pub(crate) fn revise_editor(&mut self, more: &str) {
        if self.editor.is_none() || self.show_only() || crate::agent::guard::gives_up(more) {
            self.start_editor(more);
        } else if let Some(mut next) = Editor::with_context(&self.user_request, self.easel() || self.nodes.iter().any(|n| n.role == "canvas")) {
            let old = self.editor.take().unwrap();
            next.since = old.since;
            next.place = old.place;
            next.tool = old.tool;
            next.switches = old.switches;
            next.before = old.before;
            next.made = old.made;
            next.imported = old.imported;
            next.existing = old.existing;
            for part in &mut next.parts { part.1 = old.parts.contains(&(part.0, true)) && !matches!(part.0, "export" | "text" | "length" | "count"); }
            self.editor = Some(next);
        }
    }

    pub(crate) fn editor_note(&mut self, first: bool) -> String {
        let app = norm_tokens(&self.app_name());
        let address = self.address().unwrap_or_default().to_lowercase();
        let host = host_label(&address);
        let Some(plan) = self.editor.as_mut() else { return String::new() };
        let mut note = String::new();
        let seen: Vec<_> = self.sight.iter().flat_map(|s| &s.seen).map(|(_, s)| Node::new("", "seen", &s.text, "")).collect();
        let now_place = (app.clone(), address.clone());
        let now_tool = (app.clone(), host.clone());
        let navigated = !first && plan.place.as_ref().is_some_and(|p| p != &now_place);
        let switched_tool = !first && plan.tool.as_ref().is_some_and(|t| t != &now_tool);
        if first || navigated {
            plan.place = Some(now_place);
            plan.before.extend(self.nodes.iter().chain(&seen).map(stamp));
            if first {
                note.push_str("\nUse the editor itself. One act per reply. First inspect templates, Create with and Import before building by hand. Prefer its media library. Only import intended files via fill on Import with the path. Never upload other local data. On bare canvas/timeline use screenshot coordinates, drag_at, shortcuts and undo. Check each change. At a mandatory login, payment or public upload say why in one short line and switch to another free editor unless they named this tool. Never sign up or pay. Show the exported filename and duration.");
            }
        } else { plan.see(&self.nodes); plan.see(&seen); }
        plan.tool = Some(now_tool);
        if switched_tool && plan.wall.is_some() {
            plan.switches += 1;
            plan.attempts = 0;
            for (_, seen) in &mut plan.parts { *seen = false; }
            for (_, seen) in &mut plan.quotes { *seen = false; }
        }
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
        let wall = detect_wall(&self.nodes, &seen);
        if plan.wall.is_none() {
            let req = format!(" {} ", norm_tokens(&plan.request));
            plan.fixed |= [app.as_str(), host.as_str()].iter().any(|name| name.len() > 1 && !GENERIC_TOOLS.contains(name) && req.contains(&format!(" {name} ")));
        }
        if let Some(kind) = wall {
            let can_switch = !plan.fixed && plan.switches < MAX_SWITCHES;
            let progress = plan.progress();
            if plan.wall.is_none() || switched_tool {
                let mut line = if can_switch {
                    format!("Switching to another free editor because this one requires {}.", kind.reason())
                } else if plan.fixed {
                    format!("Stopping here because this editor requires {}.", kind.reason())
                } else {
                    format!("Stopping after two switches because this editor also requires {}.", kind.reason())
                };
                if let Some(done) = &progress { line.push_str(&format!(" Already made: {done}.")); }
                self.show.say(&line);
            }
            if can_switch {
                note.push_str(&format!("\nWall. This editor requires {}. Pick another free no-login editor now, open it and continue. Never sign up, pay, or upload publicly.", kind.reason()));
                if let Some(done) = &progress { note.push_str(&format!(" Already made: {done} — carry it over or reuse saved files; do not lose it silently.")); }
            } else if plan.fixed {
                note.push_str(&format!("\nWall. The person named this editor and it requires {}. Stay here, explain why in done and stop. Never sign up, pay, or upload publicly.", kind.reason()));
                if let Some(done) = &progress { note.push_str(&format!(" Tell them what was already made: {done}.")); }
            } else {
                note.push_str(&format!("\nWall. Already switched two times and this editor also requires {}. Stop here, explain why in done. Never sign up, pay, or upload publicly.", kind.reason()));
                if let Some(done) = &progress { note.push_str(&format!(" Tell them what was already made: {done}.")); }
            }
        } else if plan.wall.is_some() {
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
        self.editor.as_ref().is_some_and(|p| p.wall.is_some() && !matches!(step, Step::Look | Step::Zoom(_) | Step::ZoomAt(_) | Step::Find { .. } | Step::Wait { .. })
            && (p.fixed || p.switches >= MAX_SWITCHES || !matches!(step, Step::Open { .. } | Step::Goto { .. })))
    }

    pub(crate) fn editor_end(&mut self, gate: &dyn Gate) -> Result<Option<EditorEnd>> {
        let Some(plan) = self.editor.as_mut() else { return Ok(None) };
        if let Some(kind) = plan.wall {
            plan.attempts += 1;
            let mut msg = if plan.fixed {
                format!("This editor requires {}. Stopping here as requested.", kind.reason())
            } else if plan.switches >= MAX_SWITCHES {
                format!("Stopped after two switches: this editor also requires {}.", kind.reason())
            } else {
                format!("This editor requires {}. Switch to a free editor without an account instead.", kind.reason())
            };
            if let Some(done) = plan.progress() { msg.push_str(&format!(" Already made: {done}.")); }
            return Ok(Some(if plan.fixed || plan.switches >= MAX_SWITCHES || plan.attempts > 1 { EditorEnd::Fail(msg) } else { EditorEnd::Retry(msg) }));
        }
        let seen: Vec<_> = self.sight.iter().flat_map(|s| &s.seen).map(|(_, s)| Node::new("", "seen", &s.text, "")).collect();
        plan.see(&self.nodes);
        plan.see(&seen);
        if plan.pending("export") {
            let want = Want { latest: true, kind: Kind::File, ..Default::default() };
            let start = Instant::now();
            let limit = Duration::from_millis(if cfg!(test) { 500 } else { 12_000 });
            let step_wait = Duration::from_millis(if cfg!(test) { 1 } else { 500 });
            let mut previous: Option<(PathBuf, u64, u64)> = None;
            let mut stable = 0usize;
            let export_names: Vec<String> = scan_file_clauses(&plan.request).export_tokens.into_iter()
                .map(|t| t.rsplit('/').next().unwrap_or(&t).to_string()).collect();
            loop {
                gate.check()?;
                if gate.waiting() { return Ok(None); }
                let hits = self.desk.files(&want, &|| gate.waiting() || gate.check().is_err());
                gate.check()?;
                let fresh: Vec<_> = hits.iter().filter(|f| {
                    let name = f.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                    !plan.made.contains(&f.path) && !plan.imported.contains(&f.path)
                        && plan.existing.get(&f.path) != Some(&(f.size, f.changed))
                        && !f.folder && f.changed >= plan.since && f.size > 0 && name.contains('.') && !name.starts_with('.')
                        && !SKIP_EXPORT_EXTS.iter().any(|e| name.ends_with(e))
                }).collect();
                let visible = |f: &&files::Found| {
                    let name = f.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                    self.nodes.iter().any(|n| !n.toolbar && !risk::secret(n) && !plan.before.contains(&stamp(n))
                        && (n.name.to_lowercase().contains(&name) || n.value.to_lowercase().contains(&name)))
                        || seen.iter().any(|n| !plan.before.contains(&stamp(n)) && n.name.to_lowercase().contains(&name))
                };
                let picked = if !export_names.is_empty() {
                    let mut m = fresh.iter().copied().filter(|f| {
                        let name = f.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                        export_names.iter().any(|e| e == &name)
                    });
                    match (m.next(), m.next()) { (Some(f), None) => Some(f), _ => None }
                } else {
                    let vis: Vec<_> = fresh.iter().copied().filter(visible).collect();
                    let pool = if vis.is_empty() { &fresh } else { &vis };
                    (pool.len() == 1).then(|| pool[0])
                };
                if let Some(f) = picked {
                    let now = (f.path.clone(), f.size, f.changed);
                    if previous.as_ref() == Some(&now) {
                        stable += 1;
                        if stable >= 2 {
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
                    } else {
                        previous = Some(now);
                        stable = 0;
                    }
                } else {
                    previous = None;
                    stable = 0;
                }
                if (cfg!(test) && hits.is_empty()) || start.elapsed() >= limit { break; }
                gate.sleep(step_wait)?;
            }
        }
        if gate.waiting() { return Ok(None); }
        let missing = plan.parts.iter().filter_map(|(p, seen)| (!seen).then_some(*p)).collect::<Vec<_>>();
        if missing.is_empty() { return Ok(None); }
        plan.attempts += 1;
        let msg = format!("I couldn't verify the {}.", missing.join(", "));
        if plan.attempts > 1 {
            return Ok(Some(EditorEnd::Fail(msg)));
        }
        Ok(Some(EditorEnd::Retry(msg)))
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
        assert!(p.meant(Path::new("/home/Snow.png"), "Snow.png"));
        assert!(!p.meant(Path::new("/home/Other.png"), "Other.png"));
        p.see(&[Node::new("a","text","Duration","00:20")]);
        assert!(p.pending("length"));
        p.see(&[Node::new("a","text","Duration","00:30")]);
        assert!(!p.pending("length"));
        assert!(Editor::new("open a video").is_none());
    }

    #[test]
    fn ordinary_requests_do_not_start_editor() {
        for req in [
            "make sure to download the video and music",
            "add a comment on the video and music",
            "put the video and photo in the downloads folder",
            "make a copy of the video and music",
            "download the video and music from the page",
            "Make a video call with Alex and share my screen",
            "Make a presentation about the project for the team tomorrow",
        ] {
            assert!(Editor::new(req).is_none(), "unexpected editor for: {req}");
        }
        assert!(Editor::new("Make a 30-second video with music and export it").is_some());
        assert!(Editor::with_context("add text and music to the video", true).is_some());
    }

    #[test]
    fn editor_requires_timeline_or_project_context_for_length_and_media() {
        let mut p = Editor::new("Create a 30-second video with pictures and music").unwrap();
        p.see(&[
            Node::new("a", "seen", "0:30", ""),
            Node::new("b", "seen", "Snow.png", ""),
            Node::new("c", "seen", "loop.mp3", ""),
        ]);
        assert!(p.pending("length"));
        assert!(p.pending("pictures"));
        assert!(p.pending("music"));
        p.see(&[
            Node::new("d", "seen", "00:00 / 00:30", ""),
            Node::new("e", "seen", "Timeline: Snow.png", ""),
            Node::new("f", "text", "Audio track", "loop.mp3"),
        ]);
        assert!(!p.pending("length"));
        assert!(!p.pending("pictures"));
        assert!(!p.pending("music"));
    }

    #[test]
    fn editor_host_and_app_normalization() {
        assert_eq!(host_label("https://app.clipchamp.com/editor/123"), "clipchamp");
        assert_eq!(host_label("https://editor.site.com/new"), "site");
        assert_eq!(host_label("https://studio.example.co.uk/edit"), "example");
        assert_eq!(norm_tokens("Clip-Studio!"), "clip studio");
    }

    #[test]
    fn editor_meant_enforces_directory_extension_and_named_file() {
        let mut p = Editor::new("Create a video with music and import ~/Photos/Snow.png").unwrap();
        assert!(p.meant(Path::new("/home/u/Photos/Snow.png"), "Snow.png"));
        assert!(!p.meant(Path::new("/home/u/Other/Snow.png"), "Snow.png"));
        p.made(PathBuf::from("/home/u/gen.png"));
        assert!(!p.meant(Path::new("/home/u/gen.png"), "gen.png"));

        let p2 = Editor::new("Create a video with a photo and import it").unwrap();
        assert!(!p2.meant(Path::new("/home/u/photo"), "photo"));
        assert!(!p2.meant(Path::new("/home/u/video"), "video"));

        let mut p3 = Editor::new("Create a video with pictures and upload the generated graphic").unwrap();
        p3.made(PathBuf::from("/home/u/chart.png"));
        assert!(p3.meant(Path::new("/home/u/chart.png"), "chart.png"));
    }

    #[test]
    fn editor_meant_scopes_verbs_and_negations() {
        // Export clause with unrelated "use" must NOT authorize uploading Snow.mp4.
        let p = Editor::new("Create a video, use stock music, and export Snow.mp4").unwrap();
        assert!(!p.meant(Path::new("/home/u/Snow.mp4"), "Snow.mp4"));

        // Negation in another clause ("without music") must NOT block an explicit import clause.
        let p2 = Editor::new("Create a video without music and import Snow.png and export Out.mp4").unwrap();
        assert!(p2.meant(Path::new("/home/u/Snow.png"), "Snow.png"));
        assert!(!p2.meant(Path::new("/home/u/Out.mp4"), "Out.mp4"));

        // Negated import clause still blocks the file.
        let p3 = Editor::new("Create a video with music and don't import Snow.png").unwrap();
        assert!(!p3.meant(Path::new("/home/u/Snow.png"), "Snow.png"));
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
