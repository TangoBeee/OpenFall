//! Opening things: apps, websites in the right browser, home folders. Also
//! the read-only helpers `find` and `wait N`.
use super::{load::{calm, naming, searches, Watch, DONE, STILL}, *};
use crate::{net::navigation, platform};

fn plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 80 && !name.chars().any(|c| c.is_control() || "/\\\"'`$;&|<>".contains(c))
}

fn bare(host: &str) -> &str { host.strip_prefix("www.").unwrap_or(host) }

impl Session {
    pub(crate) fn app_name(&self) -> String {
        self.app().split(" — ").next().unwrap_or_default().to_owned()
    }

    /// `open "X"`: a link, a well-known folder, a page of the settings, an app, or a file of theirs.
    pub(super) fn open_any(&mut self, app: &str, text: &str, gate: &dyn Gate) -> Result<Value> {
        self.release_all()?;
        if self.pending_files.is_some() || platform::files::path(app).is_some() && !app.ends_with(".app") && !app.eq_ignore_ascii_case("/Applications") {
            if let Some(v) = self.open_file(app, "", text, gate)? { return Ok(v); }
        }
        let own = self.their_browser(app);
        let name = own.as_deref().unwrap_or(app).trim();
        // "/Applications/OBS.app" is OBS.
        let name = name.strip_suffix(".app").and_then(|n| n.rsplit('/').next()).filter(|n| self.desk.resolve(n).is_ok()).unwrap_or(name);
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            return self.goto(name, None, text, gate);
        }
        // Where the programs are: not the folder of that name in the person's own.
        if cfg!(target_os = "macos") && matches!(lower.trim_end_matches('/'), "/applications" | "applications" | "applications folder" | "the applications folder") && !self.consent_per_app && !self.demo && self.mode == Mode::Run {
            self.show.status(text);
            self.let_go();
            let before = self.title_of(Some("Finder"));
            self.desk.show("/Applications")?;
            return self.wait_front(Some("Finder"), before, None, gate);
        }
        if let Some(folder) = platform::home_folder(name) {
            let explicit = lower.contains("folder") || name.starts_with('~');
            if explicit || folder != "Music" || self.desk.resolve(name).is_err() {
                return self.open_folder(folder, text, gate);
            }
        }
        if let Some(there) = self.open_setting(name, text, gate)? { return Ok(there); }
        // "budget.xlsx" and "~/Documents/plan.pdf" can be nothing else.
        let file = platform::files::path(name).is_some() || platform::files::want(name).is_some_and(|w| w.certain());
        if file && self.desk.resolve(name).is_err() {
            if let Some(there) = self.open_file(name, "", text, gate)? { return Ok(there); }
            // "Docs.rs" is a site as well.
            if !name.rsplit_once('.').is_some_and(|(_, end)| platform::files::SITES.contains(&end)) { return Err(format!("No file or folder called {name:?} was found.")); }
        }
        let site = !name.contains(char::is_whitespace) && name.contains(['.', '/']);
        // "Amazon", where no app of that name is installed, is the site.
        if (site && navigation::normalize_url(name).is_ok() || navigation::known(&lower).is_some()) && self.desk.resolve(name).is_err() {
            return self.goto(&navigation::known(&lower).unwrap_or(name.into()), None, text, gate);
        }
        if !plain(name) {
            return Err("Give a plain app name".into());
        }
        // "My calendar" is the app as well.
        let own = ["my ", "the "].iter().find(|w| lower.starts_with(**w)).map(|w| name[w.len()..].trim()).filter(|n| self.desk.has_app(n));
        let found = match self.desk.resolve(own.unwrap_or(name)) {
            Err(miss) if platform::no_app(&miss) && !file => return self.open_file(name, &miss, text, gate)?.ok_or(miss),
            found => found?,
        };
        let name = found.as_str();
        let ask = self.approve == Approve::All || (self.consent_per_app && !self.demo && !self.attached);
        if self.mode != Mode::Run {
            self.show.status(text);
            if self.mode == Mode::DryRun {
                return self.preview(&[], &if ask { Risk::Ask(String::new()) } else { Risk::Safe }, gate);
            }
            self.attached = false;
            self.image = None;
            self.shot = None;
            let deadline = Instant::now() + Duration::from_secs(60);
            while Instant::now() < deadline {
                gate.check()?;
                if self.desk.attach(None).is_ok() && self.app_name().eq_ignore_ascii_case(name) {
                    self.on_attached(gate)?;
                    let mut v = self.observe(None, gate)?;
                    v["verified"] = json!(true);
                    return Ok(v);
                }
                gate.sleep(Duration::from_millis(250))?;
            }
            return Err("Requested app did not become active".into());
        }
        if ask {
            gate.ask("Open this app?", &visible(name))?;
            gate.check()?;
        }
        self.show.status(&format!("Opening {name}"));
        self.let_go();
        self.opened_tool = Some(name.to_string());
        if self.background && !platform::is_browser(name) { self.leave_background(); }
        self.desk.open(name)?;
        self.taken_over(Some(name), gate)?;
        self.first_look(None, gate)?;
        self.own_window(gate)?;
        let mut v = self.view();
        v["verified"] = json!(true);
        self.last_act = Some(Instant::now());
        Ok(v)
    }

    /// The app that is open under this name, or under the one it has here: "Google Chrome" for "chrome".
    pub fn open_app(&self, name: &str) -> Option<String> {
        self.desk.running(name).or_else(|| self.desk.resolve(name).ok().and_then(|name| self.desk.running(&name)))
    }
    /// The same, but only by its own name or one that everybody uses for it: "the player" is no "QuickTime Player".
    pub fn open_exactly(&self, name: &str) -> Option<(String, String)> {
        // Keep the title that picked this instance. An installed alias needs its resolved name.
        if let Some(app) = self.desk.running(name) {
            // On a phone a name picks no window: there the app is called by its own.
            let target = if cfg!(target_os = "android") { app.clone() } else { name.into() };
            return Some((app, target));
        }
        let app = self.has_app(name).then(|| self.open_app(name))??;
        Some((app.clone(), app))
    }
    /// Is the site of this name in front?
    pub fn is_at_site(&self, name: &str) -> bool { navigation::known(name).is_some_and(|host| self.on_site(&host)) }
    /// Is something in the window in front called just that, or a window of its own there?
    pub fn names_a_part(&self, name: &str) -> bool {
        self.nodes.iter().any(|n| !n.toolbar && n.name.trim().eq_ignore_ascii_case(name))
    }
    /// `quit "Notes"`: the app is asked to end, as its own menu does it, wherever its windows are. About
    /// unsaved work it asks itself, and that is for the person to answer.
    pub(super) fn quit(&mut self, name: &str, text: &str, gate: &dyn Gate) -> Result<Value> {
        self.release_all()?;
        let app = self.desk.running(name.trim()).ok_or_else(|| format!("{:?} is not open.", visible(name.trim())))?;
        let front = self.attached && self.app_name() == app;
        let key = if cfg!(target_os = "macos") { "cmd+q" } else { "ctrl+q" };
        // By its name, as the one in front, or with others: "close all my apps".
        let named = risk::words(&risk::folded(&format!("{app} {name}")));
        let told = !self.ordered() && risk::heard(&self.user_request, &self.hearings, |said| {
            let norm = crate::agent::words::normalize(said);
            if let Some(en) = &norm {
                return en.strip_prefix("close ").is_some_and(|target| target.eq_ignore_ascii_case(&app) && risk::asked_to_close(key, &app, en));
            }
            let said_so = risk::words(&risk::folded(said));
            let has = |w: &str| said_so.contains(&format!(" {w} "));
            risk::asked_to_close(key, &app, said) && (front || ["all", "every", "everything", "apps", "both", "them", "these", "those"].iter().any(|w| has(w)) || named.split_whitespace().any(|w| w.len() > 1 && has(w)))
        });
        let verdict = if told { Risk::Safe } else { risk::assess(&Op::Key(key.into()), None, &[], &app, false) };
        self.show.status(text);
        let course = self.course(verdict, crate::engine::stakes::Step { why: "", label: key, of: None, node: None, screen: &[], app: &app, text: "", again: false });
        if self.mode != Mode::Run { return self.preview(&[], &course.risk(), gate); }
        self.cleared(course, &format!("Quit {}", visible(&app)), text, gate)?;
        gate.check()?;
        let gone = self.desk.quit(&app, name.trim(), &|| gate.check().is_err())?;
        gate.check()?;
        self.last_act = Some(Instant::now());
        if gone {
            if front { self.attached = false; }
            return Ok(json!({"verified": true, "closed": app}));
        }
        // What it asks has to be seen.
        let mut v = if self.desk.running(&app).is_some() {
            match self.open_any(&app, text, gate) {
                Ok(v) => v,
                Err(e) if crate::agent::over(&e) => return Err(e),
                Err(_) => json!({}),
            }
        } else {
            json!({})
        };
        let app = clip(&app, 60);
        v["verified"] = json!(false);
        v["note"] = json!(format!("{app} is still open. It may be asking what to do with unsaved work, and that is for the person to decide."));
        v["tell"] = json!(format!("{app} wants to know something first: have a look 👀"));
        Ok(v)
    }

    /// The name of the browser they use, when that is what `name` stands for: "the browser".
    fn their_browser(&self, name: &str) -> Option<String> { platform::the_browser(name).then(|| self.desk.default_browser()).flatten() }

    /// Take the window that has just come. Slow-starting apps (editors, IDEs) may take many
    /// seconds to show their first window; wait up to `startup_wait` instead of giving up early.
    fn taken_over(&mut self, app: Option<&str>, gate: &dyn Gate) -> Result<()> {
        let begun = Instant::now();
        let limit = if app.is_some() { self.startup_wait } else { Duration::from_secs(2) };
        let mut last_tick = 0u64;
        loop {
            match self.on_attached(gate) {
                Err(e) if !crate::agent::over(&e) && begun.elapsed() < limit => {
                    let secs = begun.elapsed().as_secs();
                    if secs >= 2 && secs >= last_tick + 2 {
                        last_tick = secs;
                        if let Some(name) = app { self.show.status(&format!("Waiting for {name} to open ({secs}s)")); }
                    }
                    gate.sleep(Duration::from_millis(40))?;
                    let _ = self.desk.attach(app);
                }
                Err(e) if !crate::agent::over(&e) && app.is_some() => {
                    let name = app.unwrap_or("The app");
                    return Err(format!("{name} has not shown a window yet."));
                }
                done => return done,
            }
        }
    }

    /// The first reading. While an app starts or comes over from another desktop, its window may
    /// not be ready right away: wait up to `startup_wait` when it was just opened.
    fn arrive(&mut self, gate: &dyn Gate) -> Result<Vec<Node>> {
        let begun = Instant::now();
        let limit = if self.opened_tool.is_some() { self.startup_wait } else { Duration::from_secs(2) };
        let mut last_tick = 0u64;
        loop {
            match self.read(gate) {
                Err(_) if begun.elapsed() < limit => {
                    let secs = begun.elapsed().as_secs();
                    if secs >= 2 && secs >= last_tick + 2 {
                        last_tick = secs;
                        if let Some(name) = self.opened_tool.clone() { self.show.status(&format!("Waiting for {name} to open ({secs}s)")); }
                    }
                    gate.sleep(Duration::from_millis(40))?;
                    let _ = self.desk.rebind();
                    let _ = self.sync_instance();
                }
                read => {
                    // It is the window that was asked for, not a new one that came up.
                    self.rebound.set(false);
                    return read;
                }
            }
        }
    }

    /// Opening acts on nothing that is in front, so a window that changed or closed there since
    /// is no reason to stop.
    pub(super) fn let_go(&mut self) {
        if self.sync_instance().is_err() { self.attached = false; }
    }

    /// Read what was just opened. A browser shows its own bars before the page, and often a word
    /// or two of the page before the rest: wait up to 4 s for it, and longer while the browser
    /// says that it is loading, so the next look sees the site. After an address was opened, that
    /// is a page that holds still and is not the one from before, `old`.
    fn first_look(&mut self, old: Option<&[Node]>, gate: &dyn Gate) -> Result<()> {
        let mut nodes = self.arrive(gate)?;
        let begun = Instant::now();
        let mut watch: Option<Watch> = None;
        let mut ready = 0;
        // The head of a page of results is there first, and holds still.
        let sought = self.sought.take();
        // Its browser said that it is loading. Once it says no more, all of it is there.
        let mut began = false;
        while platform::is_browser(&self.app_name()) {
            let loading = self.truncation.loading;
            began |= loading == Some(true);
            let still = if began && loading == Some(false) { DONE } else { STILL };
            let page: Vec<&Node> = nodes.iter().filter(|n| !n.toolbar).collect();
            let named = page.iter().filter(|n| !n.name.trim().is_empty()).count();
            // Some pages are that short.
            let all = !page.is_empty() && loading != Some(true) && (named > 0 && loading == Some(false) || begun.elapsed() > Duration::from_millis(1000));
            let same = old.is_some_and(|old| old.iter().any(|n| !n.toolbar) && calm(old, &nodes)) && begun.elapsed() < Duration::from_secs(2);
            if begun.elapsed() > if loading == Some(true) { self.load_for } else { self.load_for / 2 } { break; }
            let mut rest = Duration::from_millis(if old.is_some() { 60 } else { 150 });
            if (named > 3 || all) && !same {
                if old.is_none() && sought.is_none() { break; }
                let watch = watch.get_or_insert_with(|| Watch::new(&nodes));
                watch.look(&nodes, calm);
                if watch.over(still) && sought.as_ref().is_none_or(|text| naming(&nodes, text) > 2 || begun.elapsed() > Duration::from_millis(3000)) { break; }
                // Complete, says the browser, and what is needed of it is there, twice in a row.
                let complete = named > 20 && loading == Some(false);
                let enough = match (self.next, &self.at_results) {
                    // They are there to be seen, whatever else still comes.
                    (Next::Results, Some(r)) => self.about(&nodes, &r.text) && naming(&nodes, &r.text) > 3,
                    (Next::Look | Next::Results, _) => false,
                    (Next::Search, _) => complete && page.iter().any(|n| searches(n)),
                    (Next::Nothing, _) => complete,
                };
                ready = if enough { ready + 1 } else { 0 };
                if ready > 1 { break; }
                rest = watch.rest(still, Duration::from_millis(40));
            } else {
                watch = None;
            }
            // A notification can bring the first page sooner. Keep the two checks of a complete page apart.
            if watch.is_none() { self.wait_change(rest, gate)?; } else { gate.sleep(rest)?; }
            nodes = self.arrive(gate)?;
        }
        self.adopt(nodes);
        Ok(())
    }

    /// Open an https link in the named browser, else the attached browser, else the default one.
    /// Would this address carry words from the screen to another site? That is ordinary work: looking up what stands
    /// here, comparing it in another shop. So it counts only where the page gives orders to an AI or names that
    /// site itself in its text, and for what was filled into a form.
    pub(super) fn url_carries_screen_text(&self, address: &str, link: Option<&Node>, flagged: bool) -> bool {
        let Ok(url) = url::Url::parse(address) else { return false };
        if !matches!(url.scheme(), "http" | "https") || self.user_request.contains(address) { return false; }
        let host = url.host_str().unwrap_or_default();
        let same_host = |h: &str| {
            let (a, b) = (h.strip_prefix("www.").unwrap_or(h), host.strip_prefix("www.").unwrap_or(host));
            !b.is_empty() && (a.eq_ignore_ascii_case(b) || a.ends_with(&format!(".{b}")))
        };
        if self.on_site(host) || self.desk.document_url().and_then(|u| url::Url::parse(&u).ok()).and_then(|u| u.host_str().map(same_host)).unwrap_or(false) {
            return false;
        }
        let bare = host.strip_prefix("www.").unwrap_or(host).to_lowercase();
        let named = !self.user_request.to_lowercase().contains(&bare) && self.nodes.iter().any(|n| !n.toolbar && !n.edit && !n.click && n.name.to_lowercase().contains(&bare));
        let words = |s: &str| risk::words(&risk::folded(s));
        let own = words(&self.user_request);
        let label = link.map(|n| words(&n.name));
        let decode = |part: &str| crate::net::results::uncoded(part).map(|s| words(&s));
        let path = decode(url.path());
        let extra: Vec<_> = url.query().into_iter().chain(url.fragment()).filter_map(decode).collect();
        self.nodes.iter().filter(|n| !n.toolbar).flat_map(|n| {
            [(n.edit, (n.edit && !super::load::searches(n)).then_some(n.value.as_str())), (false, matches!(n.role.as_str(), "text" | "heading").then_some(n.name.as_str()))]
        }).filter_map(|(edit, t)| t.map(|t| (edit, words(t)))).any(|(edit, text)| {
            if text.trim().len() < 8 || !edit && text.split_whitespace().count() < 2
                || text.split_whitespace().all(|w| own.contains(&format!(" {w} "))) {
                return false;
            }
            let in_extra = extra.iter().any(|p| p.contains(&text));
            let in_path = path.as_ref().is_some_and(|p| p.contains(&text));
            if !in_extra && !in_path { return false; }
            match link {
                None => edit || flagged || named,
                Some(_) if label.as_ref().is_some_and(|l| l.contains(&text)) && !in_extra => false,
                Some(_) => edit || flagged,
            }
        })
    }

    pub(super) fn review_screen_address(&self, url: &str, gate: &dyn Gate) -> Result<()> {
        if self.alone() || self.unconfirmed {
            return Err("Blocked: this address carries words from the screen.".into());
        }
        gate.ask("Open an address carrying words from the screen?", &review_detail(visible(url))?)?;
        gate.check()
    }

    fn goto(&mut self, raw: &str, app: Option<&str>, text: &str, gate: &dyn Gate) -> Result<Value> {
        if self.private_task && !self.placed() && self.place_failed { return Err("The private window closed.".into()); }
        let mut site = navigation::normalize_url(raw)?;
        crate::keep_out::rules().url(&site.url)?;
        let said = navigation::mentioned(&self.user_request, &site.host);
        // A model writes "amazon.com" for "amazon": use the shop of the person's own country.
        let near = navigation::nearest(&site.host);
        let front = site.url.splitn(4, '/').nth(3).is_none_or(|p| p.is_empty() || p.starts_with("s?"));
        if near != site.host && front && !navigation::spelled_out(&self.user_request, &site.host) {
            site.url = site.url.replacen(&site.host, &near, 1);
            site.host = near;
            crate::keep_out::rules().url(&site.url)?;
        }
        if self.demo {
            return Err("Practice mode cannot open websites".into());
        }
        self.show.state("loading");
        let browser = match app {
            _ if self.placed() => None,
            Some(a) if !plain(a) => return Err("Give a plain browser name".into()),
            Some(a) => Some(self.desk.resolve(self.their_browser(a).as_deref().unwrap_or(a))?),
            None => {
                let front = Some(self.app_name()).filter(|n| self.attached && platform::is_browser(n));
                // For a person's own request the browser in front counts only when they named it or
                // are on that site already. An outside agent (no request) keeps the one it is in.
                let own = front.as_deref().filter(|_| !self.user_request.is_empty() && !self.on_site(&site.host))
                    .and_then(|n| self.default_instead_of(n));
                match own { Some(b) => Some(self.desk.resolve(&b)?), None => front }
            }
        };
        // Same stance as a typed "open site": approval only when the person asked for it,
        // or when an outside agent drives, and never for a site the person named.
        let risk = risk::assess(&Op::Type(site.url.clone()), None, &[], "", false);
        if let Risk::Block(why) = &risk {
            return Err(format!("Blocked: {why}"));
        }
        let named = said || navigation::mentioned(&self.user_request, &site.host);
        let link = self.nodes.iter().find(|n| n.role == "link" && n.value.trim() == site.url);
        let carries = self.url_carries_screen_text(&site.url, link, self.ordered());
        let ask = carries || matches!(risk, Risk::Ask(_)) || ((self.approve == Approve::All || self.consent_per_app) && !named);
        if self.mode != Mode::Run {
            self.show.status(text);
            if self.mode == Mode::Guide {
                self.observe(None, gate)?;
            }
            return self.preview(&self.nodes.clone(), &if ask { Risk::Ask("Navigation".into()) } else { Risk::Safe }, gate);
        }
        if carries {
            self.review_screen_address(&site.url, gate)?;
        } else if ask && self.own() {
            let course = self.course(risk, stakes::Step { label: &site.url, ..Default::default() });
            self.cleared(course, &format!("Open {}", visible(&site.url)), text, gate)?;
        } else if ask {
            self.show.status("Waiting for your approval");
            let detail = review_detail(format!("{}\n\nCheck the domain before allowing.", visible(&site.url)))?;
            gate.ask("Open this website?", &detail)?;
        }
        gate.check()?;
        self.show.status(&format!("Opening {}", site.host));
        self.opened_tool = Some(bare(&site.host).to_owned());
        let began = Instant::now();
        self.let_go();
        if self.placed() {
            self.at_results = self.results.take();
            if let Some(r) = &self.at_results { self.next = if r.all { Next::Results } else { Next::Look }; }
            let url = self.at_results.as_ref().map_or(site.url, |r| r.url.clone());
            self.place_failed = true;
            let opened = self.goto_place(&url, gate)?;
            self.place_failed = false;
            return Ok(opened);
        }
        let window = browser.clone().or_else(|| self.desk.default_browser().and_then(|b| self.desk.resolve(&b).ok()));
        if let Some(b) = window.as_deref().filter(|_| !self.background) { crate::keep_out::rules().app(b)?; }
        if !self.background && self.mode == Mode::Run && self.results.is_none() && crate::ui::tasks::opens_behind(&self.user_request) && self.desk.open_behind(&site.url, browser.as_deref())? {
            self.opened.insert(bare(&site.host).to_owned());
            self.last_act = Some(Instant::now());
            let b = window.as_deref().unwrap_or("the browser");
            return Ok(json!({"verified": true, "note": format!("Opened in {b}, which was not brought to the front. It cannot be seen from here and need not be: if that was all, end with done.")}));
        }
        // Know the browser by name even when it is the default one: the person may be in
        // another app by the time its window comes.
        #[cfg(feature = "realtime")]
        if self.division.public && app.is_none() && !named && !self.browser_named && !self.background && !self.private_task && !self.placed()
            && browser.as_deref().map_or_else(|| crate::browser::web::default_browser().is_some(), |b| crate::browser::web::executable(b).is_some()) {
            self.enable_background(&self.user_request.clone());
        }
        if let Some(b) = window.as_deref().filter(|_| !self.background) {
            if let Some(v) = self.stay(b, &site, gate)? { return Ok(v); }
            // A tab that was only read in is led on to the next site: no row of left-over tabs.
            if self.results.is_none() && app.is_none() && self.reads_on_here(b) {
                let before = self.desk.app();
                if self.in_tab(&site.url, gate)? {
                    self.opened.insert(bare(&site.host).to_owned());
                    self.sought = crate::net::results::sought(&site.url);
                    let v = self.wait_front(Some(b), before, None, gate)?;
                    self.note_our_tab();
                    return Ok(v);
                }
            }
        }
        let before = self.title_before(window.as_deref());
        self.at_results = self.results.take();
        // The results take longer than a page that only needs its search field.
        if let Some(r) = &self.at_results { self.next = if r.all { Next::Results } else { Next::Look }; }
        let url = self.at_results.as_ref().map_or(site.url, |r| r.url.clone());
        #[cfg(feature = "realtime")]
        if self.background {
            crate::browser::background::check_background_url(&url, &self.user_request, crate::keep_out::rules()).into_result()?;
            if let crate::browser::background::CrossSiteDecision::AskUser { from_origin, to_origin } = self.cross_site.check_outbound(&url, &url) {
                gate.ask(
                    &format!("Share information from {from_origin} with {to_origin}?"),
                    &format!("{from_origin} -> {to_origin}"),
                )?;
                self.cross_site.approve(&from_origin, &to_origin);
            }
        }
        self.sought = crate::net::results::sought(&url);
        let tabs = if self.begun.is_some() { self.tabs_before() } else { None };
        self.desk.open_url(&url, browser.as_deref())?;
        #[cfg(feature = "realtime")]
        if self.background {
            self.sources.record(&url);
            self.emit_preview(&format!("Opening {}", bare(&site.host)));
        }
        crate::agent::trace(began, "address sent");
        self.opened.insert(bare(&site.host).to_owned());
        // The next one is opened beside it at once: nothing is to be done on this page.
        if self.passing {
            gate.sleep(Duration::from_millis(200))?;
            self.last_act = Some(Instant::now());
            return Ok(json!({"verified": true, "note": "Opened in a tab of its own."}));
        }
        let v = self.wait_front(window.as_deref(), before, Some(&url), gate)?;
        if let Some(tabs) = tabs { self.remember_early(tabs); }
        self.note_our_tab();
        Ok(v)
    }

    /// Take back what was begun too early ("open chess" … "dot com"): an app that was started only for
    /// it, and a tab that was opened only for it. What was there before stays. Whether anything went.
    pub fn unopen(&mut self, step: &crate::agent::early::Certain, since: std::time::SystemTime) -> bool {
        use crate::agent::early::Certain;
        if !self.attached || self.mode != Mode::Run { return false; }
        let title = self.title_now();
        let gone = match step {
            Certain::App(_) => !platform::is_browser(&self.app_name()) && self.desk.leave(since),
            Certain::Site { host, .. } => {
                self.opened.contains(bare(host)) && self.close_early(host) && self.opened.remove(bare(host))
            }
            Certain::Keys(_) => false,
        };
        // What stands in front now was the person's before.
        if gone { self.our_tabs.remove(title.trim()); self.attached = false; }
        gone
    }

    /// Did this task open the site in front, which has this address?
    pub fn ours(&self, url: &str) -> bool {
        self.opened.iter().any(|site| crate::net::results::of(url, site)) && self.opened.iter().any(|site| self.on_site(site))
    }
    /// Go to the results of a search in the tab in front, which is on that site. False when it is
    /// not, or when its bar does not take the address.
    pub fn to_results(&mut self, to: Results, gate: &dyn Gate) -> Result<bool> {
        gate.settle()?;
        if self.placed() {
            let url = to.url.clone();
            self.results = Some(to);
            self.goto(&url, None, "Open results", gate)?;
            return Ok(true);
        }
        let url = to.url.as_str();
        let host = navigation::normalize_url(url)?.host;
        if !self.attached || !self.on_site(&host) && !self.ours(url) { return Ok(false); }
        self.show.status(&format!("Opening {}", bare(&host)));
        self.show.state("loading");
        let (browser, before) = (self.app_name(), self.desk.app());
        if !self.in_tab(url, gate)? { return Ok(false); }
        self.next = if to.all { Next::Results } else { Next::Look };
        self.at_results = Some(to);
        self.wait_front(Some(&browser), before, None, gate)?;
        Ok(true)
    }

    /// The browser is on this site already: go on in that tab instead of opening another one.
    /// None when the address has to be opened after all.
    fn stay(&mut self, browser: &str, site: &navigation::Url, gate: &dyn Gate) -> Result<Option<Value>> {
        let here = self.attached && self.app_name().eq_ignore_ascii_case(browser);
        if !here {
            // It may be behind the app the person is in, or on another desktop.
            self.attached = false;
            if self.desk.attach(Some(browser)).is_err() { return Ok(None); }
            self.on_attached(gate)?;
        }
        // They are in another app, and the last window of the browser is a private one. Nobody asked for that
        // one: the page is opened as usual, and the browser takes a window that is not private.
        if !here && !self.placed() && super::place::private_controls(&self.desk.read()?) {
            self.let_go();
            self.attached = false;
            return Ok(None);
        }
        let nodes = self.peek(gate)?;
        self.adopt(nodes);
        if self.private_place() {
            self.at_results = self.results.take();
            let url = self.at_results.as_ref().map_or_else(|| site.url.clone(), |r| r.url.clone());
            return self.goto_place(&url,gate).map(Some);
        }
        // Not in front: another tab may have it.
        if !self.on_site(&site.host) && !self.to_tab_of(&site.host, gate)? { return Ok(None); }
        let path = site.url.splitn(4, '/').nth(3).unwrap_or_default();
        // Several that are to be open are open beside each other.
        if !path.is_empty() && self.keep_tabs { return Ok(None); }
        if !path.is_empty() {
            // Another page of it. Only a tab opened in this task is ours to move on; one the
            // person had open may hold something half written.
            if !self.opened.contains(bare(&site.host)) || !self.may_lead_on() { return Ok(None); }
            let before = self.desk.app();
            if !self.in_tab(&site.url, gate)? { return Ok(None); }
            self.sought = crate::net::results::sought(&site.url);
            return self.wait_front(Some(browser), before, None, gate).map(Some);
        }
        if !here {
            self.desk.open(browser)?;
            self.on_attached(gate)?;
            let nodes = self.arrive(gate)?;
            self.adopt(nodes);
        }
        let mut v = self.view();
        v["verified"] = json!(true);
        v["note"] = json!(format!("Already on {}, so nothing was opened. Go on with what is on the page.", site.host));
        self.last_act = Some(Instant::now());
        Ok(Some(v))
    }

    /// Put an address in the browser's own address bar and go there. False when the bar did not
    /// take it exactly: a completed or shortened address would lead somewhere else.
    fn goto_place(&mut self, url: &str, gate: &dyn Gate) -> Result<Value> {
        let target = navigation::normalize_url(url)?;
        let host = target.host;
        self.at_place(gate)?;
        crate::keep_out::rules().app(&self.app_name())?;
        if !self.fixed_tab() && (self.passing || self.keep_tabs || self.holds_writing()) { self.beside_place(gate)?; }
        let old = self.nodes.clone();
        if !self.in_tab(url, gate)? {
            self.check_instance()?;
            self.deliver(None, &Op::Key(if cfg!(target_os="macos") { "cmd+l" } else { "ctrl+l" }.into()))?;
            gate.sleep(Duration::from_millis(70))?;
            let nodes = self.peek(gate)?;
            self.check_tab(&nodes)?;
            self.adopt(nodes);
            if !self.in_tab(url, gate)? { return Err("I couldn't use the address field in that window.".into()); }
        }
        self.sought = crate::net::results::sought(url);
        let seen = self.check_instance().and_then(|_| self.first_look(Some(&old), gate)).and_then(|_| self.check_instance());
        if let Err(e) = seen {
            if self.desk.instance()? == self.instance || self.original_tabs.is_none() { return Err(e); }
            self.recover_tab(&host, gate)?;
            return self.goto_place(url, gate);
        }
        self.check_tab(&self.nodes)?;
        let doc = self.desk.document_url().and_then(|u| navigation::normalize_url(&u).ok());
        let changed = !calm(&old, &self.nodes);
        let matches = |d: navigation::Url| bare(&d.host) == bare(&host);
        if !doc.map_or_else(|| self.nodes.iter().any(|n| n.toolbar && n.edit && (!n.focused || changed) &&
            navigation::normalize_url(&n.value).is_ok_and(matches)), matches) {
            return Err("I couldn't verify the page in the requested window.".into());
        }
        self.opened.insert(bare(&host).to_owned());
        let mut v = self.view();
        v["verified"] = json!(true);
        Ok(v)
    }

    fn in_tab(&mut self, url: &str, gate: &dyn Gate) -> Result<bool> {
        crate::keep_out::rules().url(url)?;
        let address = |n: &Node| n.toolbar && n.edit && n.value.contains('.') && !n.value.trim().contains(' ');
        let field = if self.placed() {
            self.nodes.iter().position(|n| n.toolbar && n.edit && n.focused)
                .or_else(|| self.nodes.iter().position(|n| n.toolbar && n.edit && n.name.to_lowercase().contains("address")))
                .or_else(|| self.nodes.iter().position(address))
                .or_else(|| { let mut fields = self.nodes.iter().enumerate().filter(|(_,n)| n.toolbar && n.edit); let (i,_) = fields.next()?; fields.next().is_none().then_some(i) })
        } else { self.nodes.iter().position(address) };
        let Some(mut i) = field else { return Ok(false) };
        let key = self.nodes[i].key.clone();
        if self.placed() { self.check_instance()?; self.check_tab(&self.nodes)?; }
        if self.deliver(Some(i), &Op::Focus).is_err() { return Ok(false); }
        if self.placed() {
            let nodes = self.peek(gate)?;
            self.check_tab(&nodes)?;
            let Some(now) = nodes.iter().position(|n| n.focused && n.key == key && n.toolbar && n.edit) else { return Ok(false) };
            i = now;
            self.check_instance()?;
        }
        if self.deliver(Some(i), &Op::Fill(url.into())).is_err() { return Ok(false); }
        gate.sleep(Duration::from_millis(60))?;
        let nodes = self.peek(gate)?;
        self.adopt(nodes);
        if self.placed() { self.check_instance()?; self.check_tab(&self.nodes)?; }
        let plain = |s: &str| navigation::normalize_url(s.trim()).map(|u| u.url.trim_end_matches('/').to_owned()).unwrap_or_default();
        if !self.nodes.iter().any(|n| n.key == key && n.focused && n.toolbar && n.edit && !plain(url).is_empty() && plain(&n.value) == plain(url)) {
            // Put the page's own address back.
            for _ in 0..2 {
                if self.placed() { self.check_instance()?; }
                let _ = self.deliver(None, &Op::Key("escape".into()));
            }
            return Ok(false);
        }
        self.deliver(None, &Op::Key("return".into()))?;
        self.last_act = Some(Instant::now());
        Ok(true)
    }

    fn open_folder(&mut self, folder: &str, text: &str, gate: &dyn Gate) -> Result<Value> {
        if self.demo {
            return Err("Practice mode cannot open folders".into());
        }
        if !platform::folder_path(folder).is_some_and(|p| p.is_dir()) {
            return Err(format!("The {folder} folder was not found"));
        }
        let ask = self.approve == Approve::All || (self.consent_per_app && !self.attached);
        if self.mode != Mode::Run {
            self.show.status(text);
            return self.preview(&[], &if ask { Risk::Ask(String::new()) } else { Risk::Safe }, gate);
        }
        if ask {
            gate.ask("Open this folder?", &visible(folder))?;
        }
        gate.check()?;
        self.show.status("Opening folder");
        self.let_go();
        let before = self.title_before(None);
        self.desk.open_folder(folder)?;
        self.wait_front(None, before, None, gate)
    }

    /// The front window's title now, so a change after launching can be noticed.
    pub(super) fn title_before(&mut self, app: Option<&str>) -> String {
        if self.attached {
            return self.desk.app();
        }
        self.desk.attach(app).ok().map(|_| self.desk.app()).unwrap_or_default()
    }

    /// Wait up to 12 s (a browser starting cold is slow) for a window, and up to 2 s of
    /// that for its title to change, attach, and read. Ends as soon as the window is there.
    /// A browser can drop the address while it starts and show no window: `url` is sent once
    /// more after 6 s without one. A cold start takes up to about 4, and asking again during
    /// it opens the site twice.
    pub(super) fn wait_front(&mut self, app: Option<&str>, before: String, url: Option<&str>, gate: &dyn Gate) -> Result<Value> {
        let secs = Duration::from_secs;
        let (began, mut seen, mut again) = (Instant::now(), false, false);
        while began.elapsed() < secs(12) {
            gate.check()?;
            if !seen && !again && began.elapsed() > secs(6) {
                again = true;
                if let Some(u) = url {
                    let _ = self.desk.open_url(u, app);
                }
            }
            if self.desk.attach(app).is_ok() {
                seen = true;
                // The same page opened again keeps its title: two seconds settles that.
                if self.desk.app() != before || began.elapsed() > secs(2) {
                    break;
                }
            }
            gate.sleep(Duration::from_millis(60))?;
        }
        if !seen {
            return Err("The window did not come to the front".into());
        }
        crate::agent::trace(began, "window there");
        let old = std::mem::take(&mut self.nodes);
        self.taken_over(app, gate)?;
        self.first_look(app.map(|_| old.as_slice()), gate)?;
        crate::agent::trace(began, "page there");
        let mut v = self.view();
        v["verified"] = json!(true);
        self.last_act = Some(Instant::now());
        Ok(v)
    }

    /// Goto, find and a plain delay.
    pub(super) fn run_web(&mut self, step: &Step, text: &str, gate: &dyn Gate) -> Result<Value> {
        match step {
            Step::Goto { url, app } => self.goto(url, app.as_deref(), text, gate),
            Step::Pause { secs } => {
                self.show.status(text);
                self.show.state("loading");
                if self.mode != Mode::DryRun {
                    gate.sleep(Duration::from_secs_f64(secs.clamp(0., 10.)))?;
                }
                Ok(json!({"verified":true,"waited":secs}))
            }
            Step::Find { text: needle } => {
                self.show.status(text);
                let nodes = self.read(gate)?;
                self.adopt(nodes);
                // A name that was told in part has dots where it was cut.
                let whole = needle.trim().trim_end_matches("...");
                let (mut needle, mut hits) = (whole, self.desk.find(whole)?);
                // Nobody writes it just so: the word that says most is looked for at once, not in another turn.
                if hits.is_empty() {
                    if let Some(w) = whole.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).filter(|w| w.len() < whole.len() && w.chars().count() > 3).max_by_key(|w| w.chars().count()) {
                        hits = self.desk.find(w)?;
                        if !hits.is_empty() { needle = w; }
                    }
                }
                // Read again, so that what is in view has a live id. The first one is brought there
                // when none is: the name of a tab says the same and is not it.
                let nodes = self.read(gate)?;
                self.adopt(nodes);
                let bars = crate::platform::is_browser(&self.app_name());
                if !hits.is_empty() { self.bring(&|n| n.has(needle) && !(bars && n.toolbar), gate)?; }
                // What is written there is what they want to know: the words around it, not only its beginning.
                let mut left = 5;
                let rows: Vec<String> = hits.iter().take(20).map(|h| {
                    let long = !h.click && !h.edit && h.name.chars().count() > 110 && left > 0;
                    if long { left -= 1; }
                    let says = |most: usize| if long { passage(&self.disclosure.mask(&h.name), needle, 420) } else { clip(&self.disclosure.mask(&h.name), most) };
                    match self.nodes.iter().position(|n| n.key == h.key) {
                        Some(i) if long => format!("#{} {} {:?}", self.node_ids[i], h.role, says(0)),
                        Some(i) => self.row(i),
                        None => format!("(off screen) {} {:?}", h.role, says(80)),
                    }
                }).collect();
                let mut v = json!({"verified":true,"matches":rows,"count":hits.len()});
                if hits.is_empty() {
                    v["note"] = json!("No match on this screen. Scroll or look, or try other words.");
                } else if needle != whole { v["note"] = json!(format!("Not in these words; this is where {needle:?} stands.")); }
                Ok(v)
            }
            _ => Err("Not a web step".into()),
        }
    }
}

/// So much of a longer text as stands around these words.
fn passage(text: &str, needle: &str, most: usize) -> String {
    let all: Vec<char> = text.chars().collect();
    if all.len() <= most { return text.into(); }
    let low: String = text.to_lowercase();
    let at = low.find(&needle.to_lowercase()).map_or(0, |i| low[..i].chars().count()).min(all.len());
    let from = at.saturating_sub(most / 3).min(all.len() - most);
    // Whole words at both ends.
    let from = if from == 0 { 0 } else { (from..at).find(|&i| all[i - 1].is_whitespace()).unwrap_or(from) };
    let to = (from + most).min(all.len());
    let to = if to == all.len() { to } else { (at.max(from + 1)..to).rev().find(|&i| all[i].is_whitespace()).unwrap_or(to) };
    format!("{}{}{}", if from > 0 { "…" } else { "" }, all[from..to].iter().collect::<String>(), if to < all.len() { "…" } else { "" })
}
#[test]
fn the_words_around_what_was_found() {
    let text = format!("{} Karl von Drais invented the first one in 1817. {}", "Some words before it. ".repeat(30), "Many more after it. ".repeat(30));
    let got = passage(&text, "drais", 420);
    assert!(got.contains("Karl von Drais invented the first one in 1817.") && got.starts_with('…') && got.ends_with('…') && got.chars().count() <= 422, "{got}");
    assert_eq!(passage("short", "x", 420), "short");
    assert!(passage(&"ä".repeat(900), "zz", 420).chars().count() <= 422);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Allow;
    impl Gate for Allow {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }
    #[test]
    fn opening_behind_leaves_the_attached_browser_alone() {
        struct Browser;
        impl Desktop for Browser {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Firefox — Board".into() }
            fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn open_url(&mut self, _: &str, _: Option<&str>) -> Result<()> { panic!("Foreground launch") }
            fn open_behind(&mut self, url: &str, _: Option<&str>) -> Result<bool> {
                assert_eq!(url, "https://board.example/");
                Ok(true)
            }
        }
        let mut s = Session::new(Box::new(Browser), false);
        s.user_request = "Open board.example in the background".into();
        s.attached = true;
        let out = s.goto("https://board.example/", None, "", &Allow).unwrap();
        assert_eq!(out["verified"], true);
        assert_eq!(s.desk.app(), "Firefox — Board");
    }

    #[test]
    fn the_first_page_can_wake_a_read() {
        struct Page(usize);
        impl Desktop for Page {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Arc — Board".into() }
            fn read(&mut self) -> Result<Vec<Node>> {
                Ok((0..self.0 * 2).map(|i| Node::new(&i.to_string(), "text", "Row", "")).collect())
            }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn until_change(&mut self, _: Duration, gate: &dyn Gate) -> Result<()> { self.0 += 1; gate.check() }
        }
        struct Awake;
        impl Gate for Awake {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { unreachable!() }
            fn sleep(&self, _: Duration) -> Result<()> { panic!("missed the page") }
        }
        let mut s = Session::new(Box::new(Page(0)), true);
        s.first_look(None, &Awake).unwrap();
        assert_eq!(s.nodes.len(), 4);
    }

    /// A browser that has only its bar at first, then one word of the page, then all of it.
    struct Slow { begun: Instant, tells: bool, short: bool }
    impl Desktop for Slow {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Firefox — News".into() }
        fn read(&mut self) -> Result<Vec<Node>> {
            let ms = self.begun.elapsed().as_millis();
            let words = match ms { 0..150 => 0, 150..700 => 1, _ if self.short => 1, _ => 8 };
            Ok((0..words).map(|i| Node::new(&format!("w{i}"), "text", &format!("Word {i}"), "")).chain([Node { toolbar: true, ..Node::new("bar", "textfield", "Address", "") }]).collect())
        }
        fn truncation(&self) -> Truncation { Truncation { loading: self.tells.then(|| self.begun.elapsed().as_millis() < 700), ..Default::default() } }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    }
    #[test]
    fn a_half_loaded_page_is_not_the_first_look() {
        // How many rows the first look has, and whether it took longer than a second.
        let look = |tells, short| {
            let begun = Instant::now();
            let mut s = Session::new(Box::new(Slow { begun, tells, short }), true);
            s.first_look(None, &Allow).unwrap();
            (s.nodes.len(), begun.elapsed() > Duration::from_millis(1000))
        };
        assert_eq!(look(true, false), (9, false));
        assert_eq!(look(false, false), (9, false));
        assert_eq!(look(true, true), (2, false), "the browser says that this is all");
        assert_eq!(look(false, true), (2, true), "it may be all");
    }
    /// A tab with an address opened in it: the title changes first, then the page of before goes,
    /// and the new one comes bit by bit.
    struct Tab { begun: Option<Instant>, title: String }
    impl Desktop for Tab {
        fn attach(&mut self, _: Option<&str>) -> Result<()> {
            self.title = if self.begun.is_some_and(|t| t.elapsed().as_millis() > 100) { "Shop" } else { "News" }.into();
            Ok(())
        }
        fn app(&self) -> String { format!("Firefox — {}", self.title) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn open_url(&mut self, _: &str, _: Option<&str>) -> Result<()> { self.begun = Some(Instant::now()); Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> {
            let (page, rows) = match self.begun.map_or(0, |t| t.elapsed().as_millis()) { 0..300 => ("News", 30), 300..450 => ("Shop", 0), 450..600 => ("Shop", 8), _ => ("Shop", 30) };
            Ok((0..rows).map(|i| Node::new(format!("{page}{i}"), "text", &format!("{page} {i}"), "")).chain([Node { toolbar: true, ..Node::new("bar", "textfield", "Address", "") }]).collect())
        }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    }
    #[test]
    fn a_site_is_seen_as_soon_as_it_is_there() {
        let mut s = Session::new(Box::new(Tab { begun: None, title: "News".into() }), true);
        s.observe(None, &Allow).unwrap();
        let before = s.desk.app();
        let begun = Instant::now();
        s.desk.open_url("https://shop.example/", None).unwrap();
        s.wait_front(Some("Firefox"), before, Some("https://shop.example/"), &Allow).unwrap();
        let took = begun.elapsed().as_millis();
        assert!(s.nodes.len() == 31 && s.nodes[0].name == "Shop 0", "{:?}", s.nodes.first());
        assert!((900..1300).contains(&took), "{took} ms: not before it holds still, and not long after");
    }
    /// A page that is complete after 200 ms, says the browser, and goes on changing all the same.
    struct Restless(Instant);
    impl Desktop for Restless {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Firefox — Videos".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn truncation(&self) -> Truncation { Truncation { loading: Some(self.0.elapsed().as_millis() < 200), ..Default::default() } }
        fn read(&mut self) -> Result<Vec<Node>> {
            let ms = self.0.elapsed().as_millis();
            let field = Node { edit: true, ..Node::new("s", "combobox", "Search", "") };
            Ok((0..30).map(|i| Node::new(format!("v{i}"), "text", &format!("Video {i} of {}", ms / 50), "")).chain([field]).collect())
        }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    }
    #[test]
    fn a_search_field_is_used_as_soon_as_the_page_is_complete() {
        let look = |next| {
            let mut s = Session::new(Box::new(Restless(Instant::now())), true);
            s.next = next;
            let begun = Instant::now();
            s.first_look(Some(&[]), &Allow).unwrap();
            begun.elapsed().as_millis()
        };
        let (search, nothing, model) = std::thread::scope(|t| {
            let [a, b, c] = [Next::Search, Next::Nothing, Next::Look].map(|n| t.spawn(move || look(n)));
            (a.join().unwrap(), b.join().unwrap(), c.join().unwrap())
        });
        assert!((200..700).contains(&search) && (200..700).contains(&nothing) && (700..1500).contains(&model), "{search} {nothing} {model}");
    }
    /// Results that come after the head of their page, which is complete and holds still before.
    struct Head(Instant);
    impl Desktop for Head {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Firefox — weather in delhi - Search".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn truncation(&self) -> Truncation { Truncation { loading: Some(false), ..Default::default() } }
        fn read(&mut self) -> Result<Vec<Node>> {
            let found = if self.0.elapsed().as_millis() < 1100 { 0 } else { 8 };
            let field = Node { edit: true, ..Node::new("s", "combobox", "Search", "weather in delhi") };
            Ok((0..12).map(|i| Node::new(format!("h{i}"), "button", &format!("Tool {i}"), "")).chain([field]).chain((0..found).map(|i| Node::new(format!("r{i}"), "link", &format!("Delhi weather {i}"), ""))).collect())
        }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    }
    #[test]
    fn results_are_there_once_they_are_listed() {
        let look = |sought: Option<&str>, old: Option<&[Node]>| {
            let begun = Instant::now();
            let mut s = Session::new(Box::new(Head(begun)), true);
            s.sought = sought.map(str::to_string);
            s.first_look(old, &Allow).unwrap();
            (s.nodes.len(), begun.elapsed().as_millis())
        };
        let (listed, plain, never, first) = std::thread::scope(|t| {
            let [a, b, c] = [Some("weather in delhi"), None, Some("xyzzy")].map(|w| t.spawn(move || look(w, Some(&[]))));
            // With no window open before.
            let d = t.spawn(move || look(Some("weather in delhi"), None));
            (a.join().unwrap(), b.join().unwrap(), c.join().unwrap(), d.join().unwrap())
        });
        assert!(listed.0 == 21 && listed.1 < 1900, "{listed:?}");
        assert!(first.0 == 21 && first.1 < 2000, "{first:?}");
        assert!(plain.0 == 13 && plain.1 < 900, "{plain:?}");
        assert!((2900..4200).contains(&never.1), "not for ever: {never:?}");
    }
    /// An app that slides over from another desktop: its window is another one with each look at
    /// first, and there is nothing to read in it. Before that, the app in front has quit.
    #[derive(Default)]
    struct Sliding { opened: Option<Instant>, looks: std::cell::Cell<u32>, gone: bool }
    impl Desktop for Sliding {
        fn instance(&self) -> Result<Option<crate::platform::Identity>> {
            let window = match self.opened {
                None if self.gone => return Err("No attached window".into()),
                Some(t) if t.elapsed() < Duration::from_millis(150) => { self.looks.set(self.looks.get() + 1); self.looks.get().to_string() }
                _ => "calm".into(),
            };
            Ok(Some(crate::platform::Identity::new(7, 7, "/Applications/Notes.app".into(), window)))
        }
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn rebind(&mut self) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { self.opened = Some(Instant::now()); Ok(()) }
        fn app(&self) -> String { "Notes".into() }
        fn read(&mut self) -> Result<Vec<Node>> {
            if self.opened.is_some_and(|t| t.elapsed() < Duration::from_millis(100)) { return Err("The app has no open window".into()); }
            Ok(vec![Node::new("a", "button", "New note", "")])
        }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    }
    #[test]
    fn an_app_that_is_still_on_its_way_is_looked_at_again() {
        for gone in [false, true] {
            let mut s = Session::new(Box::new(Sliding::default()), false);
            s.attach(None, &Allow).unwrap();
            s.desk = Box::new(Sliding { gone, ..Default::default() });
            let begun = Instant::now();
            let v = s.run(&Step::Open { app: "Notes".into() }, &Allow).unwrap();
            assert!(v["verified"] == true && s.nodes.len() == 1 && begun.elapsed() < Duration::from_millis(2500), "{gone}: {v}");
            assert!(!v["app"].as_str().unwrap().starts_with("Now in"), "it is the app that was asked for: {v}");
        }
    }
    #[test]
    fn plain_names() {
        assert!(plain("Google Chrome") && plain("Brave Browser"));
        assert!(!plain("a;b") && !plain("../x") && !plain(""));
    }
}
