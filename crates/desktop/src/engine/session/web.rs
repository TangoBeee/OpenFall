//! `web "who won the last race"`: looks something up without a browser, and `web 2` reads the second
//! thing that was found. Nothing opens and nothing on the screen changes by it. What comes back is
//! for a model, and as little to be trusted as any page.
use super::*;
use crate::net::{live, navigation, search::{self, Hit}};

/// What was found last, for `web 2`, and what was read of each, to say where an answer is from.
#[derive(Default)]
pub(super) struct Found { words: String, hits: Vec<Hit>, read: Vec<(String, String)> }
impl Found {
    fn note(&mut self, url: &str, text: &str) { self.read.push((search::site(url).to_string(), text.to_lowercase())); if self.read.len() > 40 { self.read.remove(0); } }
}

/// How long the web is waited for: a search, and the pages behind it.
const SEARCH: Duration = Duration::from_millis(4500);
const PAGES: Duration = Duration::from_millis(3500);

impl Session {
    /// May these words go out? Nothing that the person did not say themselves: no address, no number
    /// of theirs, no key.
    fn may_go_out(&self, what: &str) -> Result<()> {
        if self.placed() { return Err("Use the requested browser window.".into()); }
        if self.demo { return Err("Practice mode has no web".into()); }
        if self.disclosure.mask(what) != what || crate::providers::redact::scrub(what) != what { return Err("Not looked for on the web: there is something private in it.".into()); }
        Ok(())
    }
    fn ask_to_look_up(&mut self, what: &str, gate: &dyn Gate) -> Result<()> {
        if self.approve == Approve::All || self.consent_per_app {
            self.show.status("Waiting for your approval");
            gate.ask("Look this up on the web?", &review_detail(visible(what))?)?;
        }
        gate.check()?;
        self.show.status("Looking it up");
        Ok(())
    }
    fn pages(&mut self, urls: &[String], time: Duration, enough: usize, gate: &dyn Gate) -> Result<Vec<Result<crate::net::fetch::Got>>> {
        self.unseen = true;
        let got = self.desk.read_web(urls, time, enough, &|| gate.check().is_err());
        gate.check()?;
        Ok(got)
    }

    /// The weather, the time somewhere, what money is worth: told at once by the service that knows
    /// it, when the words ask for that and nothing else.
    pub fn live_answer(&mut self, what: &str, gate: &dyn Gate) -> Result<Option<live::Known>> {
        let here = live::Here::new();
        let Some(ask) = live::ask(what, &here).filter(|_| self.mode == Mode::Run && self.may_go_out(what).is_ok()) else { return Ok(None) };
        self.ask_to_look_up(what, gate)?;
        let desk = std::cell::RefCell::new(&mut self.desk);
        let known = live::answer(&ask, &here, &|urls| desk.borrow_mut().read_web(urls, PAGES, urls.len(), &|| gate.check().is_err()));
        gate.check()?;
        crate::agent::trace(self.began.unwrap_or_else(Instant::now), if known.is_ok() { "told by a live service" } else { "no live service knew it" });
        Ok(known.ok())
    }

    /// Looks for these words, and with `deep` reads the first pages at once: that costs less than a
    /// model that has to ask for them.
    pub fn look_up(&mut self, what: &str, deep: bool, gate: &dyn Gate) -> Result<String> {
        if let Some(known) = self.live_answer(what, gate)? { return Ok(format!("{} (now, from {})\n{}", known.say, if known.from.is_empty() { "this computer" } else { known.from }, known.more).trim_end().to_string()); }
        self.search_web(what, deep, false, gate).map(|(text, _)| text)
    }

    fn search_web(&mut self, what: &str, deep: bool, prefer_pages: bool, gate: &dyn Gate) -> Result<(String, Vec<String>)> {
        self.may_go_out(what)?;
        self.ask_to_look_up(what, gate)?;
        // They said where: a number of another site is not the one they asked for.
        let on = navigation::looked_up_on(&self.user_request).filter(|_| !what.contains("site:"));
        let there = |h: &Hit| on.as_ref().is_none_or(|on| search::site(&h.url) == on || search::site(&h.url).ends_with(&format!(".{on}")));
        let words = on.as_ref().map_or_else(|| what.to_string(), |on| format!("{what} site:{on}"));
        let got = self.pages(&[search::address(&words)], SEARCH, 1, gate)?.pop();
        let mut why = "It found nothing.".to_string();
        let mut source = String::new();
        let mut hits = match got {
            Some(Ok(page)) => { source = page.url; search::hits(&page.body) }
            Some(Err(e)) => { why = e; vec![] }
            None => vec![],
        };
        if hits.is_empty() {
            let got = self.pages(&[search::articles_address(what)], SEARCH, 1, gate)?.pop();
            if let Some(Ok(page)) = got { source = page.url; hits = search::articles(&page.body); }
        }
        hits.retain(&there);
        if let (true, Some(on)) = (hits.is_empty(), &on) { return Err(format!("Nothing was found on {on}, where they want it from. Open that page in the browser and read it there.")); }
        if hits.is_empty() { return Err(format!("Nothing came from the web: {why}")); }
        let mut out = search::told(&hits);
        let mut sites = vec![];
        let read = std::mem::take(&mut self.found.read);
        self.found = Found { words: what.to_string(), hits, read };
        for h in self.found.hits.clone() { self.found.note(&h.url, &format!("{} {}", h.title, h.says)); }
        if deep {
            // The same site twice tells little more than once, and letters that they do not use tell them nothing.
            let latin = |t: &str| t.chars().filter(|c| c.is_alphabetic() && *c < '\u{250}').count() * 2 >= t.chars().filter(|c| c.is_alphabetic()).count();
            let mut first: Vec<usize> = vec![];
            for (i, h) in self.found.hits.iter().enumerate().take(search::MOST) {
                if first.len() < 3 && search::readable(&h.url) && (on.is_some() || first.iter().all(|j| search::site(&self.found.hits[*j].url) != search::site(&h.url))) && latin(what) == latin(&format!("{} {}", h.title, h.says)) { first.push(i); }
            }
            let urls: Vec<String> = first.iter().map(|i| self.found.hits[*i].url.clone()).collect();
            // Of one site all are read: its pages are not equally new.
            let got = if on.is_some() { self.pages(&urls, Duration::from_millis(2200), 3, gate)? } else { self.pages(&urls, Duration::from_millis(1300), 2, gate)? };
            // What is new stands beside its date.
            let words = if crate::agent::guard::changes(what) { format!("{what} {}", chrono::Local::now().format("%b %B %-d %Y")) } else { what.to_string() };
            let read: Vec<_> = got.into_iter().enumerate().filter_map(|(i, g)| {
                let page = g.ok()?;
                let text = search::page_told(&page.body, &words, 1300)?;
                Some((i, page.url, text))
            }).collect();
            if prefer_pages && !read.is_empty() { out.clear(); }
            for (i, url, text) in read {
                self.found.note(&url, &text);
                let site = search::site(&url);
                if prefer_pages && !sites.iter().any(|s| s == site) { sites.push(site.to_string()); }
                if !out.is_empty() { out.push_str("\n\n"); }
                out.push_str(&format!("From page {} ({site}):\n{text}", first[i] + 1));
            }
        }
        if prefer_pages && sites.is_empty() {
            sites.push(search::site(&source).to_string());
            out = format!("Search excerpts from {}:\n{out}", sites[0]);
        }
        Ok((out, sites))
    }

    /// Looked up for something that is made of it: the text, and the sites it was read from.
    pub fn research(&mut self, what: &str, gate: &dyn Gate) -> Result<(String, Vec<String>)> {
        if let Some(known) = self.live_answer(what, gate)? { return Ok((format!("{}\n{}", known.say, known.more), if known.from.is_empty() { vec![] } else { vec![known.from.to_string()] })); }
        self.found = Found::default();
        let (text, sites) = self.search_web(what, true, true, gate)?;
        Ok((crate::providers::redact::scrub(self.disclosure.mask(&text)), sites))
    }

    pub fn has_found(&self) -> bool { !self.found.hits.is_empty() }
    /// The site that an answer is from: the one that says most of what the question did not, its numbers
    /// first. None where none says half of it.
    pub fn source_of(&self, answer: &str, question: &str) -> Option<String> {
        use crate::net::read::numbers;
        let (asked, low) = (numbers(question), question.to_lowercase());
        let told: Vec<String> = numbers(answer).into_iter().filter(|n| !asked.contains(n)).collect();
        let names: std::collections::BTreeSet<String> = answer.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
            .zip(answer.split_whitespace()).filter(|(w, own)| w.chars().count() > 2 && own.trim_start_matches(|c: char| !c.is_alphanumeric()).starts_with(char::is_uppercase) && !low.contains(w.as_str())).map(|(w, _)| w).collect();
        let score = |text: &str| { let there = numbers(text); told.iter().filter(|n| there.contains(n)).count() * 3 + names.iter().filter(|w| text.contains(w.as_str())).count() };
        let (site, best) = self.found.read.iter().map(|(site, text)| (site, score(text))).rev().max_by_key(|(_, n)| *n)?;
        (best > 0 && best * 2 >= told.len() * 3 + names.len()).then(|| site.clone())
    }

    /// Reads these of the things that were found. One that does not let programs read it is left for
    /// the next one that does.
    fn read_found(&mut self, picks: &[usize], gate: &dyn Gate) -> Result<String> {
        let (all, words) = (self.found.hits.clone(), self.found.words.clone());
        let most = 4200 / picks.len().max(1);
        let mut order: Vec<usize> = picks.to_vec();
        order.extend((0..all.len().min(search::MOST)).filter(|i| !picks.contains(i)));
        let (mut out, mut why, mut read) = (vec![], String::new(), 0);
        for some in order.chunks(picks.len() + 1).take(3) {
            let urls: Vec<String> = some.iter().map(|i| all[*i].url.clone()).collect();
            for (i, got) in some.iter().zip(self.pages(&urls, PAGES, picks.len(), gate)?) {
                if read == picks.len() { break; }
                match got.map(|g| search::page_told(&g.body, &words, most)) {
                    Ok(Some(text)) => { read += 1; self.found.note(&all[*i].url, &text); out.push(format!("Page {} ({}):\n{text}", i + 1, search::site(&all[*i].url))); }
                    Ok(None) => why = "there is no text on that page".into(),
                    Err(e) => why = e,
                }
            }
            if read == picks.len() { break; }
        }
        if out.is_empty() { Err(format!("None of these pages could be read: {why}. Open one with goto if it is needed.")) } else { Ok(out.join("\n\n")) }
    }

    pub(super) fn web(&mut self, what: &str, text: &str, gate: &dyn Gate) -> Result<Value> {
        let what = what.split_whitespace().collect::<Vec<_>>().join(" ");
        if what.is_empty() || what.chars().count() > 200 { return Err("Use: web \"a few words\"".into()); }
        if self.mode != Mode::Run {
            self.show.status(text);
            return self.preview(&[], &Risk::Safe, gate);
        }
        let picks: Option<Vec<usize>> = what.split([' ', ',']).filter(|w| !w.is_empty()).map(|w| w.trim_start_matches('#').parse::<usize>().ok().filter(|n| *n > 0 && *n <= self.found.hits.len().min(search::MOST)).map(|n| n - 1)).collect();
        let out = match picks {
            Some(picks) => {
                self.may_go_out("")?;
                self.ask_to_look_up(&picks.iter().map(|i| self.found.hits[*i].url.clone()).collect::<Vec<_>>().join("\n"), gate)?;
                self.read_found(&picks[..picks.len().min(3)], gate)?
            }
            None if what.chars().all(|c| c.is_ascii_digit()) => return Err("There is no such number. First look for it with web \"a few words\".".into()),
            None => self.site(&what, gate).unwrap_or_else(|| self.look_up(&what, navigation::looked_up_on(&self.user_request).is_some(), gate))?,
        };
        gate.check()?;
        Ok(json!({"verified": true, "output": crate::providers::redact::scrub(self.disclosure.mask(&out))}))
    }

    /// The address of the page in front, where it can be read from outside as well.
    pub fn open_page(&self) -> Option<String> {
        if self.private_task || self.private_place() || crate::agent::is_private() || !crate::platform::is_browser(&self.app_name()) { return None; }
        navigation::normalize_url(self.address()?).ok().map(|u| u.url).filter(|u| !u.contains(['?', '#']))
    }
    /// Has all of the page in front been read?
    pub fn read_all_of_it(&self) -> bool { self.read_page.is_some() && self.read_page == self.open_page() }
    /// The page at an address, when that is what was asked for. Only of a site that the person named, or the
    /// one that is open: an address can carry words away, and a page may have asked for that.
    fn site(&mut self, what: &str, gate: &dyn Gate) -> Option<Result<String>> {
        if what.contains(' ') || !what.contains('.') { return None; }
        let url = navigation::normalize_url(what).ok()?;
        if !navigation::mentioned(&self.user_request, &url.host) && self.open_page().as_ref() != Some(&url.url) || url.url.contains(['?', '#']) { return None; }
        if let Err(e) = self.may_go_out(&url.url).and_then(|_| self.ask_to_look_up(&url.url, gate)) { return Some(Err(e)); }
        let words = self.user_request.clone();
        let read = self.pages(&[url.url.clone()], PAGES, 1, gate).and_then(|mut all| all.pop().unwrap_or_else(|| Err("nobody answered".into()))).and_then(|page| search::page_told(&page.body, &words, 4200).ok_or_else(|| "There is no text on that page. Open it with goto.".into()));
        if read.is_ok() { self.read_page = Some(url.url); }
        Some(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::session::tests::questions::{found, page, Wire, Yes};
    use std::{cell::RefCell, rc::Rc};

    fn session(web: Vec<(&'static str, String)>) -> (Session, Rc<RefCell<Vec<String>>>) {
        let seen = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(Wire { seen: seen.clone(), pages: web, ..Default::default() }), false);
        s.user_request = "who won the last race".into();
        (s, seen)
    }
    fn run(s: &mut Session, what: &str) -> Result<String> { s.run(&Step::Web { what: what.into() }, &Yes(Default::default())).map(|v| { assert_eq!(v["verified"], true); v["output"].as_str().unwrap().to_string() }) }

    #[test]
    fn window_place_forgets_page_notes() {
        let (mut s,_) = session(vec![]);
        s.found.note("https://board.example","secret page");
        assert_eq!(s.found.read.len(),1);
        s.forget_private_page();
        assert!(s.found.read.is_empty());
    }

    #[test]
    fn it_is_looked_up_without_a_browser() {
        let (mut s, seen) = session(vec![("html.duckduckgo.com", found(&["a.site.com", "b.site.com", "c.site.com", "d.site.com"])), ("b.site.com", page("Bea")), ("d.site.com", page("Dan"))]);
        assert!(run(&mut s, "2").unwrap_err().contains("no such number") && seen.borrow().is_empty());
        let out = run(&mut s, "last  race winner").unwrap();
        assert!(out.starts_with("1. About a.site.com (a.site.com): It says a.site.com.\n2. ") && out.lines().count() == 4, "{out}");
        assert!(seen.borrow().len() == 1 && seen.borrow()[0].starts_with("https://html.duckduckgo.com/html/?q=last+race+winner"));
        // The second page; and one that keeps programs out is left for the next that does not.
        assert!(run(&mut s, "2").unwrap().starts_with("Page 2 (b.site.com):\nBea\nThe race was won by Bea."));
        assert!(run(&mut s, "1").unwrap().starts_with("Page 2 (b.site.com):\nBea"));
        let two = run(&mut s, "4, 3").unwrap();
        assert!(two.contains("Page 4 (d.site.com):\nDan") && two.contains("Page 2 (b.site.com):\nBea"), "{two}");
        // For a question, the first pages come with it.
        let deep = s.look_up("last race winner", true, &Yes(Default::default())).unwrap();
        assert!(deep.contains("4. About d.site.com") && deep.contains("From page 2 (b.site.com):\nBea") && !deep.contains("From page 1"), "{deep}");
        assert!(run(&mut s, "9").unwrap_err().contains("no such number"));
    }
    #[test]
    fn what_is_made_of_it_names_the_pages_that_were_read() {
        let (mut s, _) = session(vec![("html.duckduckgo.com", found(&["a.site.com", "b.site.com", "c.site.com"])), ("b.site.com", page("Bea"))]);
        let (text, sites) = s.research("last race winner", &Yes(Default::default())).unwrap();
        assert!(text.contains("The race was won by Bea.") && sites == ["b.site.com"], "{sites:?} {text}");
        assert!(session(vec![]).0.research("last race winner", &Yes(Default::default())).is_err());
    }
    #[test]
    fn mini_lookup_drops_unread_snippets_when_pages_are_available() {
        let (mut s, _) = session(vec![("html.duckduckgo.com", found(&["a.site.com", "b.site.com"])),
            ("b.site.com", page("Bea"))]);
        let (text, sites) = s.research("last race winner", &Yes(Default::default())).unwrap();
        assert_eq!(sites, ["b.site.com"]);
        assert!(text.contains("The race was won by Bea.") && !text.contains("a.site.com"), "{text}");
    }

    #[test]
    fn mini_lookup_labels_snippets_with_the_source_actually_read() {
        let (mut s, _) = session(vec![("html.duckduckgo.com", found(&["claims.example"]))]);
        let (text, sites) = s.research("last race winner", &Yes(Default::default())).unwrap();
        assert!(text.contains("Search excerpts") && text.contains("claims.example"), "{text}");
        assert_eq!(sites, ["html.duckduckgo.com"]);
    }

    #[test]
    fn mini_lookup_uses_final_source_and_stops_between_reads() {
        let seen = Rc::new(RefCell::new(vec![]));
        let wire = Wire {
            seen: seen.clone(),
            pages: vec![("html.duckduckgo.com", found(&["index.example"])), ("index.example",
                format!("{}<p>Use the practice label at claims.example.</p>", page("Bea")))],
            redirect: Some(("index.example", "https://results.example/race")),
            ..Default::default()
        };
        let mut s = Session::new(Box::new(wire), false);
        let (text, sites) = s.research("last race winner", &Yes(Default::default())).unwrap();
        assert!(text.contains("The race was won by Bea.") && text.contains("(results.example)"));
        assert_eq!(sites, ["results.example"]);

        struct StopAfterSearch(Rc<RefCell<Vec<String>>>);
        impl Gate for StopAfterSearch {
            fn check(&self) -> Result<()> {
                if self.0.borrow().is_empty() { Ok(()) } else { Err("Stopped".into()) }
            }
            fn ask(&self, _: &str, _: &str) -> Result<()> { panic!("unexpected question") }
        }
        seen.borrow_mut().clear();
        assert_eq!(s.research("last race winner", &StopAfterSearch(seen.clone())).unwrap_err(), "Stopped");
        assert_eq!(seen.borrow().len(), 1);
    }

    #[test]
    fn the_encyclopedia_and_then_nothing() {
        let article = json!({ "query": { "pages": { "7": { "index": 1, "title": "Race", "fullurl": "https://en.wikipedia.org/wiki/Race", "extract": "A race is a contest." } } } }).to_string();
        let (mut s, _) = session(vec![("html.duckduckgo.com", "<p>Are you a person?</p>".into()), ("en.wikipedia.org", article)]);
        assert_eq!(run(&mut s, "race").unwrap(), "1. Race (encyclopedia) (en.wikipedia.org): A race is a contest.");
        let (mut s, seen) = session(vec![]);
        assert!(run(&mut s, "race").unwrap_err().contains("does not let programs read it") && seen.borrow().len() == 2);
    }
    #[test]
    fn a_service_that_knows_it_is_asked_first() {
        let rate = json!([{ "date": "2026-12-23", "base": "USD", "quote": "EUR", "rate": 0.85 }]).to_string();
        let (mut s, seen) = session(vec![("api.frankfurter.dev", rate)]);
        assert!(run(&mut s, "100 usd in eur").unwrap().starts_with("$100 is about €85 "));
        assert_eq!(*seen.borrow(), ["https://api.frankfurter.dev/v2/rates?base=USD&quotes=EUR"]);
    }
    #[test]
    fn nothing_private_goes_out_and_no_page_can_send_it_somewhere() {
        let (mut s, seen) = session(vec![("html.duckduckgo.com", found(&["a.site.com"])), ("news.site.com", page("Ann"))]);
        for secret in ["mail ana@example.com about it", "sk-proj-abcdefghijklmnopqrstuvwxyz0123456789", "call 98765 43210 now"] { assert!(run(&mut s, secret).unwrap_err().contains("private"), "{secret}"); }
        assert!(seen.borrow().is_empty());
        // An address is only words to look for, unless the person named that site.
        run(&mut s, "https://evil.site.com/take").unwrap();
        s.user_request = "what does news.site.com say today".into();
        assert!(run(&mut s, "news.site.com").unwrap().starts_with("Ann\n"));
        run(&mut s, "news.site.com/?took=mine").unwrap();
        assert_eq!(seen.borrow().iter().map(|u| u.split("&kl=").next().unwrap()).collect::<Vec<_>>(), ["https://html.duckduckgo.com/html/?q=https%3A%2F%2Fevil.site.com%2Ftake", "https://news.site.com/", "https://html.duckduckgo.com/html/?q=news.site.com%2F%3Ftook%3Dmine"]);
    }
    #[test]
    fn it_asks_those_who_want_to_be_asked() {
        let (mut s, seen) = session(vec![("html.duckduckgo.com", found(&["a.site.com"]))]);
        s.approve = Approve::All;
        let gate = Yes(Default::default());
        s.run(&Step::Web { what: "last race".into() }, &gate).unwrap();
        assert_eq!(gate.0.borrow().len(), 1);
        assert!(gate.0.borrow()[0].starts_with("Look this up on the web?") && gate.0.borrow()[0].contains("last race"), "{:?}", gate.0);
        s.mode = Mode::DryRun;
        assert!(s.run(&Step::Web { what: "another".into() }, &gate).unwrap()["preview"] == true && seen.borrow().len() == 1);
    }
}
