//! Waiting for what a step loads. Asking the model too early only makes it search again, or end
//! with "it still shows the homepage"; waiting longer than needed is time lost. So a step that
//! sets out for another page notes what it left, and the wait ends as soon as something else is
//! there and holds still.
use super::{targets::boxy, verify::{navigation_like, same}, *};

/// What was on screen when a step set out for another page.
pub(super) struct Left {
    at: Instant,
    /// It is a page in a browser, which takes as long as its site takes.
    pub(super) web: bool,
    /// A link was followed or a search was sent off, so something has to come.
    pub(super) sent: bool,
    /// The text that is searched for.
    search: Option<String>,
    /// Typing it brought something already. A site that searches while one types has no more to come.
    shown: bool,
    /// It is what was searched for last, and that page is still there: there is no more to come either.
    again: bool,
    /// The field Enter was pressed in when that was no search, and what it held.
    field: Option<(String, String)>,
    address: Option<String>,
    title: String,
    /// The browser was loading something already: that it does so tells nothing.
    busy: bool,
    /// It has said since that it is loading. Once it says no more, all of the page is there.
    began: std::cell::Cell<bool>,
    /// The window right before the step, where it can be seen. Since when the browser's own bars have
    /// looked as they did then, and whether all of it does.
    picture: Option<crate::capture::shot::Thumb>,
    calm: std::cell::Cell<Option<Instant>>,
    asis: std::cell::Cell<bool>,
    /// Name and value of what the page listed, by key.
    listed: HashMap<String, (String, String)>,
    /// All of the page as it was.
    was: Vec<Node>,
    /// What the step's own check has watched so far.
    pub(super) watch: Option<Watch>,
}

/// How long a page that is surely another one has to hold still, in milliseconds. And one that
/// its browser has loaded to the end, by its own word.
pub(super) const STILL: u64 = 350;
pub(super) const DONE: u64 = 180;

/// A page that is watched until it holds still.
pub(super) struct Watch {
    /// How it was when it began to hold still.
    was: Vec<Node>,
    since: Instant,
    /// The first look at it, and the last one.
    came: Instant,
    seen: Instant,
}
impl Watch {
    pub(super) fn new(now: &[Node]) -> Self {
        let at = Instant::now();
        Watch { was: now.to_vec(), since: at, came: at, seen: at }
    }
    /// Has it held still for so many milliseconds? One that never does is there all the same.
    pub(super) fn over(&self, need: u64) -> bool {
        self.since.elapsed() >= Duration::from_millis(need) || self.came.elapsed() >= Duration::from_millis(if need <= DONE { 800 } else { need.max(1500) })
    }
    /// One more look. It is compared with how it was at first, so what comes bit by bit counts too.
    pub(super) fn look(&mut self, now: &[Node], still: fn(&[Node], &[Node]) -> bool) {
        if !still(&self.was, now) { *self = Watch { came: self.came, ..Watch::new(now) }; }
        self.seen = Instant::now();
    }
    /// How long to rest before the next look, which takes a while itself: the last one is to come
    /// when the time is up, not some time after.
    pub(super) fn rest(&self, need: u64, look: Duration) -> Duration {
        let (ms, still) = (Duration::from_millis, self.since.elapsed());
        if still >= ms(need) { ms(100) } else { ms(need).saturating_sub(still + look).clamp(ms(10), ms(100)) }
    }
}

/// Does a page hold still, as far as it matters? A timer, a carousel or an ad may go on changing,
/// so one row in ten may be another one now. What still fills in has more to read than before.
pub(super) fn calm(was: &[Node], now: &[Node]) -> bool {
    fn rows(nodes: &[Node]) -> impl Iterator<Item = (&str, &str, &str)> {
        nodes.iter().filter(|n| !n.toolbar).map(|n| (n.role.as_str(), n.name.as_str(), n.value.as_str()))
    }
    let size = |nodes: &[Node]| rows(nodes).map(|(_, name, value)| 10 + name.len() + value.len()).sum::<usize>();
    let mut gone: HashMap<_, usize> = HashMap::new();
    for row in rows(was) { *gone.entry(row).or_default() += 1; }
    let (mut all, mut new) = (0, 0);
    for row in rows(now) {
        all += 1;
        match gone.get_mut(&row) { Some(n) if *n > 0 => *n -= 1, _ => new += 1 }
    }
    let few = (all / 10).max(1);
    new <= few && gone.values().sum::<usize>() <= few && size(now) <= size(was) + size(was) / 50
}

/// Does this say that something is on its way?
pub(super) fn working(n: &Node) -> bool {
    matches!(n.role.as_str(), "progressbar" | "progressindicator" | "busyindicator") || n.name.trim().to_lowercase().starts_with("loading")
}

fn progress_text(n: &Node) -> &str { if n.name.trim().is_empty() { n.value.trim() } else { n.name.trim() } }

/// Does this say that something was begun which ends by itself: "Exporting…", "Saving 3 files...", "Uploading 40%"?
/// Not what goes on until it is stopped, such as a recording, not what a page loads by itself, and not the
/// title of a text that was cut short: "Saving money when you travel by…".
pub(super) fn under_way(n: &Node) -> bool {
    const WORKS: &[&str] = &["export", "sav", "upload", "download", "send", "submit", "process", "render", "import", "convert", "creat", "generat", "publish", "post", "install", "updat", "copy", "mov", "delet", "remov", "prepar", "print", "deploy", "encod", "compress", "archiv",
        "pay", "plac", "book", "verif", "calculat", "analy", "finali", "apply", "restor", "duplicat", "merg", "scan", "extract", "optimi", "transcod", "zipp", "unzipp", "compil", "test", "runn", "finish", "complet", "working"];
    let t = progress_text(n).to_lowercase();
    let first = t.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
    !n.toolbar && !n.edit && n.role != "link" && t.chars().count() < 40 && t.split_whitespace().count() <= 4
        && (t.starts_with("please wait") || first.ends_with("ing") && WORKS.iter().any(|w| first.starts_with(w)) && (t.ends_with('…') || t.ends_with("...") || t.contains('%')))
}
#[test]
fn work_in_progress_is_told_from_a_title() {
    let n = |role: &str, name: &str| under_way(&Node::new("a", role, name, ""));
    for name in ["Exporting…", "Saving changes...", "Uploading 40%", "Please wait", "Processing payment…", "Sending…", "Running tests…", "Rendering… 12%"] { assert!(n("heading", name) && n("text", name), "{name}"); }
    for name in ["Export finished", "Loading…", "Recording…", "Playing…", "Ana is typing…", "Saving money when you travel by train or bus…", "Saving", "Printing", "Creating a REST API with Rust in…", "Something…", "Searching…"] { assert!(!n("text", name), "{name}"); }
    assert!(!n("link", "Saving money…"));
}
impl Session {
    /// The signs of work in progress that stand on the screen: "Exporting…".
    pub fn going_on(&self) -> Vec<String> { self.nodes.iter().filter(|n| under_way(n)).map(|n| progress_text(n).to_owned()).collect() }
    /// Something that this request began is still going on. Wait for its end: what it was called, and whether it is
    /// over now. `before` are the signs that were there when the request came. A sign that stays as it is and
    /// has neither a bar nor a dialog of its own may be anything: that one is not waited for as long.
    pub fn until_over(&mut self, before: &[String], gate: &dyn Gate) -> Result<Option<(String, bool)>> {
        let Some(what) = self.going_on().into_iter().find(|w| !before.contains(w)) else { return Ok(None) };
        let label = if what.to_lowercase().contains("export") { "Waiting for the export" }
            else if what.to_lowercase().contains("render") { "Waiting for render" }
            else if what.to_lowercase().contains("download") { "Waiting for download" }
            else if what.to_lowercase().contains("upload") { "Waiting for upload" }
            else { "Waiting for it to finish" };
        self.show.status(label);
        let begun = Instant::now();
        // Between two parts of the work there may be nothing for a moment.
        let mut quiet = 0;
        let mut last_tick = 0u64;
        while quiet < 2 {
            if gate.waiting() { return Ok(Some((what, false))); }
            let secs = begun.elapsed().as_secs();
            if secs >= 2 && secs >= last_tick + 2 {
                last_tick = secs;
                self.show.status(&format!("{label} ({secs}s)"));
            }
            gate.sleep(Duration::from_millis(120))?;
            // Its window may close with the end of the work: that is an end as well.
            let now = match self.sync_instance().and_then(|_| self.read(gate)) {
                Ok(now) => now,
                Err(e) if !crate::agent::over(&e) && begun.elapsed() < self.load_for => { gate.check()?; quiet = 0; continue; }
                Err(e) if crate::agent::over(&e) => return Err(e),
                Err(_) => break,
            };
            let on = now.iter().find(|n| under_way(n) && !before.iter().any(|b| b == progress_text(n)));
            let sure = on.is_some_and(|n| n.layer.is_some()) || now.iter().any(|n| matches!(n.role.as_str(), "progressbar" | "progressindicator" | "busyindicator"));
            quiet = if on.is_some() { 0 } else { quiet + 1 };
            self.adopt(now);
            if begun.elapsed() > if sure { self.load_for * 6 } else { self.load_for } { return Ok(Some((what, quiet > 0))); }
        }
        Ok(Some((what, true)))
    }
}

/// An app or a page that draws itself lists next to nothing: that this stays the same says nothing.
pub(super) fn bare(nodes: &[Node]) -> bool { nodes.iter().filter(|n| !n.toolbar && (n.click || n.edit)).count() < 3 }

/// The text that last went into a field.
pub(super) struct Entry {
    text: String,
    /// It went into a search field.
    search: bool,
    /// What the page listed before it did, by key. Anything else may be a suggestion.
    known: HashMap<String, String>,
}
impl Entry {
    fn new(text: String, search: bool, before: &[Node]) -> Self {
        Entry { text, search, known: before.iter().filter(|n| !n.toolbar).map(|n| (n.key.clone(), n.name.clone())).collect() }
    }
}

/// How far the page is that a step set out for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    /// It is there once it holds still for this many milliseconds. For more than `STILL` when it
    /// may be the page from before after all: then nothing at all may change in that time.
    Here(u64),
    /// An empty page, a spinner, a new address without its content, a list of suggestions that closed.
    Coming,
    /// Nothing changed yet, and maybe nothing will: see `idle`.
    Unclear,
}
impl Page {
    /// It is surely the other page, so what moves on it by itself does not matter.
    fn sure(self) -> bool { matches!(self, Page::Here(need) if need <= STILL) }
    /// What counts as holding still.
    fn rule(self) -> fn(&[Node], &[Node]) -> bool { if self.sure() { calm } else { same } }
}

/// What `catch_up` found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Since {
    /// The list is another one than after the last step.
    pub moved: bool,
    /// What the last step set out for has not come.
    pub missing: bool,
}

/// The site a browser's own bar shows.
pub(super) fn address(nodes: &[Node]) -> Option<&str> {
    nodes.iter().filter(|n| n.toolbar && n.edit).map(|n| n.value.trim()).find(|v| v.contains('.') && !v.contains(' '))
}

/// How many things on the page name a word of what was looked for.
pub(super) fn naming(nodes: &[Node], text: &str) -> usize {
    let words: Vec<String> = text.to_lowercase().split_whitespace().filter(|w| w.chars().count() > 2).map(str::to_string).collect();
    nodes.iter().filter(|n| !n.edit && !n.toolbar && { let name = n.name.to_lowercase(); words.iter().any(|w| name.contains(w.as_str())) }).count()
}

/// Does this name belong to a search field or its button? In the languages most people use.
fn about_search(name: &str) -> bool {
    let name = name.to_lowercase();
    ["search", "find", "looking for", "suche", "cherche", "busca", "pesquis", "cerca", "zoek", "sök", "søk", "søg", "szukaj", "hledat", "tìm", "поиск", "найти",
        "αναζήτηση", "検索", "搜", "검색", "खोज", "ค้นหา", "بحث", "חיפוש"].iter().any(|k| name.contains(k))
}

/// "0 results for pineapple pizza": the end of a search that found nothing.
fn nothing_for(line: &str, words: &[&str]) -> bool {
    let line = line.to_lowercase();
    !words.is_empty() && words.iter().all(|w| line.contains(w)) && (line.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "0" | "no" | "zero" | "nothing" | "none" | "keine" | "aucun" | "aucune" | "sin" | "nessun" | "nenhum" | "geen" | "inga" | "ingen" | "brak" | "ничего"))
        || ["not find", "n't find", "not match", "nicht gefunden", "नहीं", "没有", "未找到", "見つかりません", "0件", "없습니다"].iter().any(|k| line.contains(k)))
}

/// Is this a page's or an app's own search field?
pub(super) fn searches(n: &Node) -> bool {
    (n.edit || boxy(n)) && !n.toolbar && (n.role == "searchfield" || about_search(&n.name))
}

/// Does a page say only that something went wrong? Then the button that tries once more, if it has
/// one. Never where an order or a payment might be sent a second time.
pub(super) fn failed(nodes: &[Node]) -> Option<Option<usize>> {
    let page = || nodes.iter().enumerate().filter(|(_, n)| !n.toolbar && !n.edit && !n.name.trim().is_empty());
    let low = |n: &Node| n.name.trim().to_lowercase();
    let says = |n: &Node| { let t = low(n); t.chars().count() < 120 && ["something went wrong", "something's gone wrong", "something isn't right", "an error occurred", "unable to connect", "this site can’t be reached", "this site can't be reached", "this page isn’t working", "this page isn't working",
        "we couldn't load", "couldn't load this page", "failed to load", "service unavailable", "bad gateway", "gateway timeout", "server not found", "the connection has timed out"].iter().any(|k| t.contains(k)) };
    if page().count() > 30 || !page().any(|(_, n)| says(n)) { return None; }
    if page().any(|(_, n)| low(n).split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "pay" | "paid" | "payment" | "payments" | "order" | "transaction" | "booking" | "checkout" | "card" | "bank" | "refund"))) { return Some(None); }
    Some(page().find(|(_, n)| n.enabled && matches!(low(n).trim_end_matches(['.', '!']), "retry" | "try again" | "reload" | "reload page" | "reload this page" | "refresh" | "refresh page" | "refresh the page")).map(|(i, _)| i))
}

/// Is that page still there, but for a row in twenty?
fn kept(page: &[Node], now: &[Node]) -> bool {
    let row = |n: &Node| (n.role.clone(), n.name.clone());
    let here: HashSet<_> = now.iter().filter(|n| !n.toolbar).map(row).collect();
    let was: Vec<_> = page.iter().filter(|n| !n.toolbar && !n.edit && !n.name.trim().is_empty()).map(row).collect();
    !was.is_empty() && was.iter().filter(|r| !here.contains(r)).count() * 20 <= was.len()
}

/// Are these in one line, side by side?
fn beside(a: &Node, b: &Node) -> bool {
    a.rect.zip(b.rect).is_some_and(|(a, b)| (a[1] + a[3] / 2. - b[1] - b[3] / 2.).abs() < a[3] / 2.
        && (b[0] - a[0] - a[2]).max(a[0] - b[0] - b[2]) < 80.)
}

impl Left {
    fn now(nodes: &[Node], title: String) -> Self {
        Left { at: Instant::now(), web: false, sent: true, search: None, shown: false, again: false, field: None, address: address(nodes).map(str::to_owned), title, busy: false, began: Default::default(), picture: None, calm: Default::default(), asis: Default::default(),
            listed: nodes.iter().filter(|n| !n.toolbar).map(|n| (n.key.clone(), (n.name.clone(), n.value.clone()))).collect(), was: nodes.to_vec(), watch: None }
    }

    /// How long the next page has to hold still.
    pub(super) fn still(&self, loading: Option<bool>) -> u64 {
        if loading == Some(true) && !self.busy { self.began.set(true); }
        if loading == Some(false) && self.began.get() { DONE } else { STILL }
    }

    /// How long the page may take, by what the browser says about it.
    pub(super) fn patience(&self, loading: Option<bool>, load_for: Duration) -> Duration {
        match loading.filter(|_| !self.busy) {
            _ if !self.web || !self.sent => Duration::from_secs(3),
            Some(true) => (load_for * 2).min(Duration::from_secs(8)),
            // A link that loads nothing changes this page soon or never. A search may still be
            // on its way, on sites that fetch the results themselves.
            Some(false) if self.search.is_none() => load_for.min(Duration::from_secs(3)),
            _ => load_for,
        }
    }

    /// How long nothing at all may change before nothing will. A browser that says it loads nothing
    /// is right for all but the pages that fetch what they show themselves, and those soon say so.
    /// What comes later still is told with the results of the next step.
    pub(super) fn idle(&self, loading: Option<bool>, load_for: Duration) -> Duration {
        let most = self.patience(loading, load_for);
        if self.nothing_loads(loading) && self.asis.get() { most.min(Duration::from_millis(1200)) }
        else if self.had_all(loading) { most.min(Duration::from_millis(1500)) } else if self.nothing_loads(loading) { most.min(Duration::from_secs(2)) } else { most }
    }
    /// The browser says that there is nothing on its way, and that word can be trusted.
    fn nothing_loads(&self, loading: Option<bool>) -> bool { loading == Some(false) && !self.busy }
    /// What it looks for may have been there before it was sent off.
    pub(super) fn had_all(&self, loading: Option<bool>) -> bool { self.shown && (self.busy || loading != Some(true)) }

    fn page(&self, now: &[Node], title: &str, loading: Option<bool>) -> Page {
        // Where nothing is on its way any more, what may not be all of it shows that much sooner.
        let (still, less) = (self.still(loading), |ms: u64| if self.nothing_loads(loading) { ms / 2 } else { ms });
        // The field took the key for itself: a message that was sent, a new line.
        let took = self.field.as_ref().is_some_and(|(key, held)| now.iter().any(|n| n.key == *key && n.value != *held));
        if took { return Page::Here(STILL); }
        let page: Vec<&Node> = now.iter().filter(|n| !n.toolbar).collect();
        if page.iter().all(|n| n.name.trim().is_empty()) {
            // An empty page fills up. One that draws everything itself never says a word.
            return if self.sent || self.listed.values().any(|(name, _)| !name.trim().is_empty()) { Page::Coming } else { Page::Here(STILL) };
        }
        let moved = self.address.is_some() && address(now).is_some_and(|a| self.address.as_deref() != Some(a));
        // Suggestions that come late are not the results, and the head of a site is on all its pages.
        let words: Vec<&str> = self.search.iter().flat_map(|s| s.split_whitespace()).collect();
        let suggests = |n: &Node| !moved && !words.is_empty() && { let name = n.name.to_lowercase(); words.iter().all(|w| name.contains(w)) };
        let old: HashSet<&str> = self.listed.values().map(|(name, _)| name.trim()).collect();
        let named: Vec<&Node> = page.iter().copied().filter(|n| !n.edit && !n.name.trim().is_empty()).collect();
        let new: Vec<&&Node> = named.iter().filter(|n| !old.contains(n.name.trim()) && !suggests(n)).collect();
        let busy = new.iter().any(|n| working(n));
        // Some browsers show only the name of the site; there the title says that it is another page.
        let titled = title != self.title;
        // Pictures that take turns bring new names to the page from before, too, each in the place
        // of an old one. A panel that opens on it only adds some.
        let turns = !moved && !titled && calm(&self.was, now) && {
            let names: HashSet<&str> = named.iter().map(|n| n.name.trim()).collect();
            old.iter().filter(|name| !name.is_empty() && !names.contains(*name)).count() * 2 >= new.len()
        };
        // A page to sign in on is that short: a field to fill in counts for more than a name.
        let form = if self.search.is_some() { 0 } else { page.iter().filter(|n| n.edit && !searches(n) && !self.listed.contains_key(&n.key) && !old.contains(n.name.trim())).count() };
        if new.len() + 2 * form >= 4 && !(turns && loading == Some(true) && !self.busy) {
            return Page::Here(if busy { 1000 } else if turns || self.web && self.search.is_some() && !moved && !titled { less(1000) } else { still });
        }
        if busy || loading == Some(true) && !self.busy { return Page::Coming; }
        // Few new names: a short page, the same results once more on new elements, or suggestions.
        // A search closes its own and rewrites its field at once, so that alone is nothing yet.
        let sure = self.sent && self.search.is_some();
        let keys: HashSet<&str> = page.iter().map(|n| n.key.as_str()).collect();
        let other = !new.is_empty() || named.iter().any(|n| !self.listed.contains_key(&n.key)) || !sure && (self.listed.keys().any(|k| !keys.contains(k.as_str()))
            || page.iter().any(|n| self.listed.get(&n.key).is_some_and(|(name, value)| *name != n.name || *value != n.value)));
        // One that says it failed has no more to come. It may be gone again at once, though.
        if other && failed(now).is_some() { return Page::Here(600); }
        // It says itself that there is nothing, and its browser has nothing on the way.
        if loading == Some(false) && named.iter().any(|n| !n.click && !old.contains(n.name.trim()) && nothing_for(&n.name, &words)) { return Page::Here(500); }
        if other { return Page::Here(less(if moved || self.search.is_some() && !self.again { 2500 } else { 1000 })); }
        // Pressing the button took the focus out of the field, no more.
        let rest = |v: &[Node]| v.iter().filter(|n| !n.toolbar).map(|n| Node { focused: false, ..n.clone() }).collect::<Vec<_>>();
        if moved || self.sent && !same(&rest(&self.was), &rest(now)) { Page::Coming } else { Page::Unclear }
    }
}

impl Session {
    /// Note what the step leaves behind if it sets out for another page: Return, a link, the
    /// button of a search, or a suggestion under its field.
    pub(super) fn sets_out(&mut self, op: &Op, node: Option<&Node>, focused: Option<&Node>, before: &[Node]) {
        let web = crate::platform::is_browser(&self.app_name());
        let enters = navigation_like(op, None);
        let link = !enters && navigation_like(op, node);
        // The text that is searched for, and whether pressing this surely starts the search.
        let (mut search, mut sure, mut shown) = (None, true, false);
        // Suggestions come while one types, too, and are no answer: they repeat what was typed, or
        // hang in a list of their own. A line about the search in the place of another is one:
        // "0 results for pizza".
        let came = |e: &Entry| {
            let page = || before.iter().filter(|n| !n.toolbar);
            let new: Vec<&Node> = page().filter(|n| !n.edit && !n.name.trim().is_empty() && e.known.get(&n.key).is_none_or(|was| *was != n.name && n.name.to_lowercase().contains(&e.text))).collect();
            let gone = || { let here: HashSet<(&str, &str)> = page().map(|n| (n.key.as_str(), n.name.as_str())).collect(); e.known.iter().any(|(key, name)| !name.trim().is_empty() && !here.contains(&(key.as_str(), name.as_str()))) };
            let typed = |n: &Node| { let name = n.name.to_lowercase(); n.layer == Some("menu") || n.click && e.text.split_whitespace().all(|w| name.contains(w)) };
            new.iter().filter(|n| !typed(n)).count() > 2 || new.iter().any(|n| !n.click && n.name.to_lowercase().contains(&e.text)) && gone()
        };
        match (op, node, self.entry.take()) {
            (Op::Fill(t) | Op::Type(t), ..) => {
                let into = node.filter(|n| n.edit || boxy(n)).or(focused).is_some_and(searches);
                let text = t.trim().to_lowercase();
                if enters { search = Some(text).filter(|t| into && !t.is_empty()); }
                else if !text.is_empty() { self.entry = Some(Entry::new(text, into, before)); }
            }
            // Return in another field is not about the search.
            (Op::Key(_), _, Some(e)) if enters && e.search && focused.is_none_or(|f| ["", &e.text].contains(&f.value.trim().to_lowercase().as_str())) => (shown, search) = (came(&e), Some(e.text)),
            (Op::Click, Some(n), entry) if web && !n.edit && !n.toolbar => {
                let name = n.name.trim().to_lowercase();
                let field = before.iter().find(|f| searches(f) && !f.value.trim().is_empty());
                let typed = entry.as_ref().filter(|e| e.search);
                // The button says what it is, or it was beside the field before any suggestion was.
                let button = about_search(&name) && (entry.is_some() || field.is_some())
                    || typed.is_some_and(|e| name == "go" || e.known.contains_key(&n.key) && field.is_some_and(|f| beside(f, n)));
                // A suggestion starts the search too, but it may also be just a choice, such as a city.
                let choice = typed.is_some_and(|e| name.contains(&e.text) || name.chars().count() > 2 && e.text.contains(&name));
                if button || choice {
                    shown = button && typed.is_some_and(came);
                    search = Some(typed.map(|e| e.text.clone()).unwrap_or_default());
                    sure = button;
                } else {
                    self.entry = entry;
                }
            }
            (_, _, entry) => self.entry = entry,
        }
        let again = self.answered.as_ref().zip(search.as_ref()).is_some_and(|((was, page), now)| was == now && kept(page, before));
        let sent = link || sure && search.is_some();
        let picture = (web && sent && self.desk.sees()).then(|| self.desk.capture(false).ok()).flatten().map(|p| p.thumb);
        self.left = (enters || link || search.is_some()).then(|| Left {
            web, sent, picture,
            field: focused.filter(|n| enters && search.is_none() && n.edit && !n.toolbar).map(|n| (n.key.clone(), n.value.clone())),
            search, shown: shown || again, again,
            busy: self.truncation.loading == Some(true),
            ..Left::now(before, self.desk.app())
        });
    }

    /// Not every browser says whether it is loading, but all of them show it, in their own bars: there
    /// something turns or grows. Where these look as they did before the step, and go on doing so,
    /// nothing is on its way. That takes a moment to begin, and a look costs time, so not at once.
    pub(super) fn see_loading(&mut self, left: &Left) {
        let Some(was) = left.picture.as_ref().filter(|_| left.at.elapsed() > Duration::from_millis(900) && self.truncation.loading != Some(true)) else { return };
        let Ok(now) = self.desk.capture(false) else { return };
        left.asis.set(was.diff(&now.thumb, None) <= 0.0002);
        if self.truncation.loading.is_some() || !self.nodes.iter().any(|n| n.toolbar && n.edit && n.rect.is_some()) { return; }
        let [x, y, w, h] = now.rect;
        let page = self.desk.view().unwrap_or_else(|| {
            let bars = self.nodes.iter().filter(|n| n.toolbar).filter_map(|n| n.rect).map(|r| r[1] + r[3]).filter(|b| *b < y + h * 0.3).fold(y, f64::max);
            [x, bars, w, y + h - bars]
        });
        let around = [(page[0] - x) / w, (page[1] - y) / h, (page[0] + page[2] - x) / w, (page[1] + page[3] - y) / h];
        // Bars that cannot be seen tell nothing.
        if around[1] * h < 30. || !was.like_around(&now.thumb, around) { left.calm.set(None); return; }
        let since = left.calm.get().unwrap_or_else(Instant::now);
        left.calm.set(Some(since));
        if since.elapsed() >= Duration::from_millis(200) { self.truncation.loading = Some(false); }
    }

    /// The page only says that it could not be shown. Once more is what anyone would try first: with
    /// its own button. True when it still says no more than that.
    pub fn retry_page(&mut self, gate: &dyn Gate) -> Result<bool> {
        if !crate::platform::is_browser(&self.app_name()) { return Ok(false); }
        let Some(button) = failed(&self.nodes) else { return Ok(false) };
        let Some(id) = button.map(|i| self.node_ids[i]) else { return Ok(true) };
        self.expect_page();
        let left = self.left.take();
        if self.run(&Step::Click { id, expect: None }, gate).is_err() { gate.check()?; return Ok(true); }
        self.left = self.left.take().or(left);
        self.catch_up(true, gate)?;
        Ok(failed(&self.nodes).is_some())
    }
    /// Is something on its way that the last step set out for?
    pub fn on_the_way(&self) -> bool { self.left.is_some() }
    /// Was a search just sent off?
    pub fn searching(&self) -> bool { self.left.as_ref().is_some_and(|l| l.sent && l.search.is_some()) }
    /// The page on screen is not the one that is wanted: the next `catch_up` waits for another.
    pub fn expect_page(&mut self) {
        if self.left.is_none() {
            let web = crate::platform::is_browser(&self.app_name());
            self.left = Some(Left { web, ..Left::now(&self.nodes, self.desk.app()) });
        }
    }

    /// Read again before the model's next turn. After something that loads a page, first wait
    /// for the page to be there and hold still.
    pub fn catch_up(&mut self, loading: bool, gate: &dyn Gate) -> Result<Since> {
        self.catch_up_for(loading, gate, Duration::MAX)
    }

    pub fn catch_up_for(&mut self, loading: bool, gate: &dyn Gate, most: Duration) -> Result<Since> {
        let mut left = self.left.take().filter(|_| loading);
        if !self.attached { return Ok(Since::default()); }
        let told = self.nodes.clone();
        let ms = Duration::from_millis;
        let before = left.as_mut().and_then(|l| l.watch.take());
        let look = |s: &Self, now: &[Node]| left.as_ref().map_or(Page::Here(STILL), |l| l.page(now, &s.desk.app(), s.truncation.loading));
        // The last step has only just read all of it, and nothing was sent since.
        if left.is_none() && !loading && self.just_read() { return Ok(Since::default()); }
        // The step's own check has only just seen that very page hold still.
        if before.as_ref().is_some_and(|w| w.seen.elapsed() < ms(60) && [&w.was, &told].iter().all(|v| matches!(look(self, v), Page::Here(need) if need <= STILL && w.over(need)))) {
            self.entry = None;
            self.learn(left.as_ref());
            return Ok(Since::default());
        }
        let mut looked = Instant::now();
        let mut last = match self.sync_instance().and_then(|_| self.read(gate)) {
            Ok(n) => n,
            Err(_) => { gate.check()?; return Ok(Since::default()); }
        };
        let mut took = looked.elapsed();
        let begun = Instant::now();
        if let Some(l) = &left { self.see_loading(l); }
        let (mut page, mut said) = (look(self, &last), false);
        // It has watched this page already: that time counts.
        let mut watch = before.filter(|w| look(self, &w.was) == page).unwrap_or_else(|| Watch::new(&last));
        watch.look(&last, page.rule());
        if !page.sure() { watch.came = begun; }
        let limit = most.min((self.load_for * 2 + ms(3000)).min(Duration::from_secs(8)));
        while loading && !gate.waiting() && begun.elapsed() < limit {
            let ready = match page {
                Page::Here(need) => watch.over(need),
                Page::Unclear => left.as_ref().is_none_or(|l| l.at.elapsed() >= l.idle(self.truncation.loading, self.load_for)),
                // It changed a little, and since then nothing any more: neither says the browser that more
                // is coming, nor the page.
                Page::Coming => left.as_ref().is_none_or(|l| l.at.elapsed() >= l.patience(self.truncation.loading, self.load_for) || l.nothing_loads(self.truncation.loading)
                    && l.at.elapsed() >= ms(2500) && watch.over(1500) && last.iter().any(|n| !n.toolbar && !n.name.trim().is_empty()) && !last.iter().any(working)),
            };
            if ready { break; }
            if !said && begun.elapsed() > ms(800) {
                said = true;
                self.show.status("Waiting for the page");
            }
            let rest = match page { Page::Here(need) => watch.rest(need, took), _ => ms(100) };
            self.wait_change(rest.min(limit.saturating_sub(begun.elapsed())), gate)?;
            looked = Instant::now();
            let Ok(now) = self.sync_instance().and_then(|_| self.read(gate)) else { gate.check()?; break };
            took = looked.elapsed();
            if let Some(l) = &left { self.see_loading(l); }
            let next = look(self, &now);
            // Another page has only just come, however much it is like the one before.
            if next != page {
                if !same(&last, &now) { watch = Watch::new(&now); }
                watch.came = Instant::now();
            }
            watch.look(&now, next.rule());
            (last, page) = (now, next);
        }
        let missing = left.as_ref().is_some_and(|l| !(page == Page::Unclear && l.shown)) && !matches!(page, Page::Here(_));
        // What was typed on the page before means nothing on this one.
        if left.is_some() && !missing { self.entry = None; }
        let moved = !same(&told, &last);
        self.adopt(last);
        if !missing { self.learn(left.as_ref()); }
        Ok(Since { moved, missing })
    }

    /// A search led here: what it brought, and where this site keeps its results, is good to know
    /// next time.
    fn learn(&mut self, left: Option<&Left>) {
        let Some(left) = left else { return };
        let text = left.search.as_deref().filter(|t| !t.is_empty());
        self.answered = text.map(|t| (t.to_owned(), self.nodes.clone()));
        if let Some(text) = text {
            let words: Vec<&str> = text.split_whitespace().collect();
            if !self.emptied.iter().any(|t| t == text) && self.nodes.iter().any(|n| !n.toolbar && !n.edit && !n.click && nothing_for(&n.name, &words)) { self.emptied.push(text.to_owned()); }
        }
        let Some(text) = text.filter(|_| left.web) else { return };
        if let Some(at) = address(&self.nodes).map(str::to_owned) { self.memory.searched(&at, text); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(key: &str, role: &str, name: &str, value: &str) -> Node {
        let mut n = Node::new(key, role, name, value);
        n.edit = role == "textfield";
        n
    }
    fn bar(address: &str) -> Node { Node { toolbar: true, ..n("bar", "textfield", "Address", address) } }
    /// A front page, or another one with these names on elements of its own.
    fn page(own: &str, address: &str, names: &[&str]) -> Vec<Node> {
        [bar(address), n(&format!("{own}h"), "link", "Home", ""), n(&format!("{own}q"), "textfield", "Search", "usb cable")].into_iter()
            .chain(names.iter().enumerate().map(|(i, t)| n(&format!("{own}{i}"), "text", t, ""))).collect()
    }
    const OFFERS: [&str; 5] = ["Mugs", "Lamps", "Rugs", "Chairs", "Plants"];
    const RESULTS: [&str; 5] = ["Flat one, 2 m", "Braided one", "Short one", "Fast one", "Cheap one"];
    fn searched() -> Left { Left { web: true, search: Some("usb cable".into()), ..Left::now(&page("a", "shop.example", &OFFERS), "Shop".into()) } }

    #[test]
    fn a_page_that_only_says_it_failed_is_told_from_a_real_one() {
        let page = |texts: &[&str]| texts.iter().map(|t| { let mut n = Node::new(*t, "text", t, ""); n.toolbar = *t == "Address"; n }).collect::<Vec<_>>();
        assert_eq!(failed(&page(&["Address", "Something went wrong!", "Please try again later.", "Retry"])), Some(Some(3)));
        assert_eq!(failed(&page(&["Unable to connect", "Firefox can’t establish a connection.", "Try Again"])), Some(Some(2)));
        assert_eq!(failed(&page(&["502 Bad Gateway", "nginx"])), Some(None));
        // Nothing that may be sent twice, whatever its button says.
        assert_eq!(failed(&page(&["Something went wrong!", "Your payment could not be confirmed.", "Retry"])), Some(None));
        // A page with something on it, one that is about such words, and one that is still empty.
        let mut full: Vec<String> = (0..40).map(|i| format!("Pen {i}")).collect();
        full.extend(["Something went wrong!".to_string(), "Retry".to_string()]);
        assert_eq!(failed(&page(&full.iter().map(String::as_str).collect::<Vec<_>>())), None);
        assert_eq!(failed(&page(&["Your cart", "Blue Pen", "₹72", "Remove"])), None);
        assert_eq!(failed(&page(&["Address"])), None);
    }
    #[test]
    fn a_short_page_is_there_and_the_same_search_brings_no_more() {
        let left = |search: Option<&str>, again| Left { web: true, search: search.map(Into::into), shown: again, again, ..Left::now(&page("a", "shop.example", &OFFERS), "Shop".into()) };
        let short = |field: &str| [bar("shop.example/signin"), n("t", "heading", "Sign in", ""), n("e", "textfield", field, ""), n("b", "button", "Continue", "")];
        assert_eq!(left(None, false).page(&short("Email"), "Shop", None), Page::Here(STILL));
        assert_eq!(left(None, false).page(&short("Search all"), "Shop", None), Page::Here(2500), "a search box is on every page");
        assert_eq!(left(Some("usb cable"), false).page(&short("Email"), "Shop", None), Page::Here(2500), "no result of a search");
        // Asked the same once more, a page answers with the same, or not at all.
        let (same, anew) = (page("a", "shop.example", &OFFERS), page("b", "shop.example", &OFFERS));
        assert_eq!([left(Some("usb cable"), false).page(&anew, "Shop", None), left(Some("usb cable"), true).page(&anew, "Shop", None)], [Page::Here(2500), Page::Here(1000)]);
        assert_eq!([left(Some("usb cable"), false).page(&same, "Shop", None), left(Some("usb cable"), true).page(&same, "Shop", None)], [Page::Unclear; 2]);
        let wait = |again, loading| left(Some("usb cable"), again).idle(loading, Duration::from_secs(8)).as_millis();
        assert_eq!([wait(false, None), wait(false, Some(false)), wait(true, None), wait(true, Some(true))], [8000, 2000, 1500, 8000]);
        assert!(kept(&same, &anew) && !kept(&same, &page("a", "shop.example", &RESULTS)) && !kept(&[], &same));
    }
    #[test]
    fn results_are_told_from_what_else_changes() {
        let at = |now: &[Node]| searched().page(now, "Shop", None);
        let same = page("a", "shop.example", &OFFERS);
        assert_eq!(at(&same), Page::Unclear, "nothing yet");
        assert_eq!(at(&same[..4]), Page::Coming, "it only closed its suggestions");
        let late: Vec<Node> = same.iter().cloned().chain((0..6).map(|i| n(&format!("s{i}"), "button", &format!("usb c cable {i}"), ""))).collect();
        assert_eq!(at(&late), Page::Here(2500), "suggestions that came late, or all there is");
        assert_eq!(at(&[bar("shop.example/s?q=1")]), Page::Coming, "an empty page");
        assert_eq!(at(&page("b", "shop.example/s?q=1", &[])), Page::Here(2500), "only the head of the next page");
        assert_eq!(at(&page("b", "shop.example/s?q=1", &["Loading results"])), Page::Coming);
        assert_eq!(at(&page("b", "shop.example/s?q=1", &RESULTS)), Page::Here(350));
        assert_eq!(at(&page("a", "shop.example", &RESULTS)), Page::Here(1000), "put into the elements that were there");
        assert_eq!(searched().page(&page("b", "shop.example", &RESULTS), "Shop: usb cable", None), Page::Here(350), "a bar that shows only the site");
        assert_eq!(at(&page("b", "shop.example/s?q=1", &["Nothing found"])), Page::Here(2500));
        assert_eq!(at(&page("b", "shop.example", &OFFERS)), Page::Here(2500), "the same once more");
    }

    #[test]
    fn a_page_holds_still_when_nearly_all_of_it_does() {
        let row = |i: usize, name: String| n(&format!("k{i}"), "text", &name, "");
        let list = |changed: usize, more: usize| -> Vec<Node> { (0..60).map(|i| row(i, format!("{} {i:02}", if i < changed { "Other" } else { "Thing" }))).chain((0..more).map(|i| row(100 + i, format!("One more {i}")))).collect() };
        let was = list(0, 0);
        assert!(calm(&was, &was) && calm(&was, &list(6, 0)), "a timer, or pictures that take turns");
        assert!(!calm(&was, &list(7, 0)) && !calm(&was, &list(60, 0)), "another page");
        assert!(calm(&was, &list(0, 1)) && !calm(&was, &list(0, 2)), "still filling in, however little at a time");
        assert!(calm(&was, &was[4..]) && !calm(&was, &was[8..]), "a part of it goes away");
        // The same rows on new elements, and what the browser's own bars show.
        let again: Vec<Node> = was.iter().map(|r| Node { key: format!("new{}", r.key), ..r.clone() }).collect();
        assert!(calm(&was, &again) && calm(&[vec![bar("a.example")], was.clone()].concat(), &[vec![bar("b.example")], was.clone()].concat()));
        // An answer that is being written has more to read each time, in the same row.
        let written = |n: usize| [was.clone(), vec![row(99, "word ".repeat(n))]].concat();
        assert!(!calm(&written(20), &written(28)) && calm(&written(28), &written(28)));
        // A short list: its clock may go on, nothing else.
        let short = |clock: &str, more: bool| -> Vec<Node> { [row(0, clock.into()), row(1, "Pause".into())].into_iter().chain(more.then(|| row(2, "Resume".into()))).collect() };
        assert!(calm(&short("0:09", false), &short("0:10", false)) && !calm(&short("0:09", false), &short("0:10", true)));
    }

    #[test]
    fn the_last_look_comes_when_the_time_is_up() {
        let ms = Duration::from_millis;
        let mut w = Watch::new(&[]);
        assert_eq!(w.rest(350, ms(40)), ms(100));
        w.since -= ms(280);
        assert!(w.rest(350, ms(40)) <= ms(30) && !w.over(350));
        // The time is up and something else is waited for: no hurry any more.
        w.since -= ms(80);
        assert!(w.over(350) && w.rest(350, ms(40)) == ms(100));
    }

    #[test]
    fn pictures_that_take_turns_are_no_other_page() {
        let shop = |address: &str, from: usize, more: usize| -> Vec<Node> {
            std::iter::once(bar(address)).chain((0..60).map(|i| n(&format!("m{i}"), "link", &format!("Menu {i}"), ""))).chain((from..from + 5).map(|i| n(&format!("p{i}"), "image", &format!("Picture {i}"), "")))
                .chain((0..more).map(|i| n(&format!("s{i}"), "button", &format!("Size {i} of all that there are"), ""))).collect()
        };
        let left = Left { web: true, ..Left::now(&shop("shop.example", 0, 0), "Shop".into()) };
        let turned = shop("shop.example", 5, 0);
        assert_eq!(left.page(&turned, "Shop", Some(true)), Page::Coming, "the browser says that the next one is on its way");
        assert_eq!(left.page(&turned, "Shop", None), Page::Here(1000), "it may be all there is");
        assert_eq!(left.page(&turned, "Shop: pens", None), Page::Here(STILL), "another title");
        assert_eq!(left.page(&shop("shop.example/pens", 5, 0), "Shop", None), Page::Here(STILL), "another address");
        assert_eq!(left.page(&shop("shop.example", 0, 6), "Shop", None), Page::Here(STILL), "a panel that opened");
    }

    #[test]
    fn a_link_may_change_only_a_little() {
        let left = Left { web: true, ..Left::now(&page("a", "shop.example", &OFFERS), "Shop".into()) };
        assert_eq!(left.page(&page("a", "shop.example", &OFFERS), "Shop", None), Page::Unclear);
        // A page that says it failed has no more to come. The same one as before is no answer yet.
        let error = |own: &str| vec![bar("shop.example/cart"), n(&format!("{own}1"), "text", "Something went wrong!", ""), n(&format!("{own}2"), "text", "Retry", "")];
        assert_eq!(left.page(&error("a"), "Shop", None), Page::Here(600));
        let again = Left { web: true, ..Left::now(&error("a"), "Shop".into()) };
        assert_eq!((again.page(&error("a"), "Shop", None), again.page(&error("b"), "Shop", None)), (Page::Unclear, Page::Here(600)));
        let little = page("a", "shop.example", &["Mugs", "Lamps", "Rugs", "Chairs", "Saved"]);
        assert_eq!(left.page(&little, "Shop", None), Page::Here(1000));
        assert_eq!(left.page(&page("b", "shop.example/mugs", &RESULTS), "Shop", None), Page::Here(350));
        // A browser that is still loading has more to come, unless it was at it before the click.
        assert_eq!(left.page(&little, "Shop", Some(true)), Page::Coming);
        assert_eq!(Left { busy: true, ..left }.page(&little, "Shop", Some(true)), Page::Here(1000));
    }

    #[test]
    fn return_is_often_the_fields_own() {
        let before = [n("f", "textfield", "Note to myself", "milk"), n("m", "text", "Eggs", "")];
        let plain = |field| Left { web: true, sent: false, field, ..Left::now(&before, String::new()) };
        let field = Some(("f".to_string(), "milk".to_string()));
        assert_eq!(plain(field.clone()).page(&[n("f", "textfield", "Note to myself", ""), before[1].clone()], "", None), Page::Here(350));
        assert_eq!(plain(field).page(&before, "", None), Page::Unclear, "it may still load something, so not for long");
        // A game that draws itself has nothing to say, before or after.
        let game = Left { web: true, sent: false, ..Left::now(&[n("c", "image", "", "")], String::new()) };
        assert_eq!(game.page(&[n("c", "image", "", "")], "", None), Page::Here(350));
    }

    struct Browser;
    impl Desktop for Browser {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Firefox — Shop".into() }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    }

    #[test]
    fn what_sends_a_search_off() {
        let place = |mut n: Node, x: f64, y: f64, w: f64| { n.rect = Some([x, y, w, 30.]); n };
        let field = |value: &str| place(n("q", "textfield", "Search for food", value), 100., 40., 300.);
        let button = |key: &str, name: &str, x: f64| place(n(key, "button", name, ""), x, 40., 40.);
        // What the click on `on` after filling the field with "rice" sets out for.
        let press = |fill: Option<&Node>, on: Node| {
            let mut s = Session::new(Box::new(Browser), true);
            let before = [field(""), button("go", "", 410.), button("cookies", "Accept cookies", 900.)];
            if let Some(f) = fill { s.sets_out(&Op::Fill("rice".into()), Some(f), None, &before); }
            let now: Vec<Node> = [field("rice")].into_iter().chain(before[1..].iter().cloned()).chain([on.clone()]).collect();
            s.sets_out(&Op::Click, Some(&on), None, &now);
            (s.left.as_ref().map(|l| (l.search.clone().unwrap_or_default(), l.sent)), s.entry.is_some())
        };
        let q = field("");
        let sent = |text: &str, sure: bool| (Some((text.to_string(), sure)), false);
        assert_eq!(press(Some(&q), button("go", "", 410.)), sent("rice", true), "beside the field, whatever it is called");
        assert_eq!(press(Some(&q), button("x", "Search", 700.)), sent("rice", true));
        assert_eq!(press(Some(&q), button("sug", "Rice cooker", 100.)), sent("rice", false), "a suggestion, or only a choice");
        assert_eq!(press(Some(&q), button("cookies", "Accept cookies", 900.)), (None, true), "the search is still to be sent");
        assert_eq!(press(None, button("x", "Search", 700.)), sent("", true), "the field was filled before");
        // A site that searches while one types: its results are there before the button is pressed. Then
        // nothing at all may happen any more, and that is not waited for as long as for a page.
        let mut s = Session::new(Box::new(Browser), true);
        let before = [field(""), button("go", "", 410.)];
        s.sets_out(&Op::Fill("rice".into()), Some(&q), None, &before);
        let rows = |all: usize| [field("rice"), button("go", "", 410.)].into_iter().chain(["Rice, 1 kg", "₹90", "Add to cart"].iter().enumerate().take(all).map(|(i, t)| place(n(&format!("r{i}"), "text", t, ""), 100., 90. + 30. * i as f64, 200.))).collect::<Vec<_>>();
        for (all, shown) in [(3, true), (0, false)] {
            s.entry = Some(Entry::new("rice".into(), true, &before));
            s.sets_out(&Op::Click, Some(&before[1]), None, &rows(all));
            let left = s.left.take().unwrap();
            let (page, wait) = (|now: &[Node], loading| left.page(now, "Firefox — Shop", loading), |loading| left.idle(loading, Duration::from_secs(8)).as_millis());
            let left_field: Vec<Node> = rows(all).into_iter().map(|n| Node { focused: n.edit, ..n }).collect();
            assert_eq!(page(&left_field, None), page(&rows(all), None));
            assert_eq!((left.shown, page(&rows(all), None), wait(None)), (shown, Page::Unclear, if shown { 1500 } else { 8000 }));
            // Suggestions that closed, and a browser that says it is loading: there is more to come.
            assert_eq!((page(&rows(0), None), page(&rows(all), Some(true)), wait(Some(true))), (if shown { Page::Coming } else { Page::Unclear }, Page::Coming, 8000));
        }
        // Or it says while one types that it has none, where it spoke of another search before.
        let says = |key: &str, t: &str, click: bool| [field("rice"), button("go", "", 410.), Node { click, ..place(n(key, "text", t, ""), 100., 90., 200.) }];
        for (was, now, shown) in [(says("a", "12 results for pens", false), says("b", "0 results for rice", false), true), (says("a", "12 results for pens", false), says("a", "0 results for rice", false), true),
            (says("a", "Free delivery", false), says("a", "Free delivery today", false), false), (says("a", "pens", true), says("b", "Search for rice", true), false)] {
            s.entry = Some(Entry::new("rice".into(), true, &was));
            s.sets_out(&Op::Click, Some(&now[1]), None, &now);
            assert_eq!(s.left.take().unwrap().shown, shown, "{}", now[2].name);
        }
        // Any other form: its button counts when it says so, and only then.
        let city = place(n("c", "textfield", "City", ""), 100., 90., 300.);
        assert_eq!(press(Some(&city), button("x", "Find a table", 700.)), sent("", true));
        assert_eq!(press(Some(&city), button("go", "", 410.)), (None, true));
    }
}
