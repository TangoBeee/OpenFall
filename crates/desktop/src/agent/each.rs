//! "Approve all the pull requests in that message": what is done on one page is to be done on some
//! more of its kind, and a small model forgets some of them. Which there are is noted here when the
//! first is opened, and what became of each. What was done on the first is then done on the others
//! without a model, and none is left out without a word about it.
use super::{guard, which};
use crate::engine::session::{called, clip, leads_to, names_one, same_kind, thing_of, Gate, Marked, Move, Result, Session, Step};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Each {
    /// The request, and what it wants of every one of them.
    request: String,
    wants: Wants,
    /// The numbers by which it names them, and what of that is in the window that was looked through last.
    ids: Vec<String>,
    marked: Option<(String, Vec<Marked>)>,
    looks: usize,
    /// It opened another one than the one that is meant, which was held back once, and the one to be opened
    /// instead. `instead`: the step under way is code's in place of the model's.
    pointed: bool,
    point: Option<String>,
    instead: bool,
    /// How many different things are to be done to each, and whether each is to be read before.
    todo: usize,
    reading: bool,
    /// Do the words of the request alone tell which of those that stand together are meant? How many stand
    /// there, and those that are not meant, with whether opening one of them was held back.
    chosen: Option<bool>,
    of: usize,
    others: Vec<(String, bool)>,
    /// They were noted just now for the step that leads there.
    fresh: Option<String>,
    /// The step under way is this one of those that were done on the first.
    begun: Option<usize>,
    /// It said yes to the one in front, and which one was in front when it was asked.
    agreed: bool,
    asked: Option<usize>,
    /// What the first part of the page says, where another part of it was opened at once.
    saw: Option<String>,
    /// That they are open is what is wanted: each gets a tab of its own.
    pub tabs: bool,
    /// Links of any kind are meant, not only those of the kind of the first.
    any: bool,
    all: Vec<One>,
    /// The page on which they stand, and all the lots of them that it has.
    from: String,
    lots: Vec<Vec<(String, String)>>,
    /// The one that is in front, and the one that the step under way leads to.
    at: Option<usize>,
    going: Option<usize>,
    /// The first one, what was done there, and whether that is all of it.
    first: Option<usize>,
    way: Vec<(Move, bool)>,
    /// So much of it, up to the last thing that was sent or approved there.
    upto: usize,
    mark: Option<Option<Move>>,
    /// The step under way cannot be done again elsewhere, and one such step was.
    odd: bool,
    unfit: bool,
    whole: bool,
    /// How much of it was done on the one in front, as long as nothing else was.
    done: Option<usize>,
    /// How often it did not fit another one.
    missed: usize,
    /// How much had been sent, ordered or approved before.
    deeds: usize,
    /// The same button, pressed for one thing after the other: its kind, its name, and what it stood beside.
    pressed: Vec<(String, String, Vec<String>)>,
    pressing: Option<(String, String, String)>,
    /// How many such buttons stood beside the same words when the first of them was pressed.
    twins: Vec<(String, String, usize)>,
    /// What does not fit on the one in front.
    snag: Option<String>,
    /// How many were left when the end was refused, and what was told last.
    refused: Option<usize>,
    told: String,
    /// What the button for it may be called, and how often it was kept from leaving one undone.
    words: Vec<&'static str>,
    held: usize,
    /// The step under way presses just that button, and nothing lies over the page yet.
    names: bool,
    /// The button for it is looked for where it is not in sight.
    seeks: bool,
    /// The pages on which that was done, and the parts of this one that were opened for it. Whether the
    /// step under way does so, and the last one did.
    looked: Vec<String>,
    seek: Option<Vec<String>>,
    seeking: bool,
    sought: bool,
    /// Where it was looked for in vain.
    nowhere: Option<String>,
    /// It was found out of sight just now.
    found: bool,
    /// The pages that have no button for it in any part, and whether the others are being looked at.
    vain: Vec<String>,
    tour: bool,
    /// The step under way only looks or waits.
    idle: bool,
    /// To go to the front page of a site instead of a link that is there was held back once. So was one
    /// that stands alone, where several are meant, and one that stands elsewhere when all were through.
    led: bool,
    strayed: bool,
    beyond: bool,
    /// How often it was about to go somewhere else without a word on whether the one in front passes.
    away: u8,
}
/// What one press does, and nobody has to be asked about.
const AT_ONCE: &[&str] = &["star", "like", "follow", "unfollow", "subscribe", "unsubscribe", "archive", "download", "save", "join", "upvote", "vote", "resolve", "mark", "accept", "approve", "close", "reopen"];
/// `held`: to leave it undone, or to open it once more, was held back; that is said once. `unfit`: what
/// was done on the first does not go there.
/// `hidden`: it was out of view in the list. `said`: the model knows that code did it there, and `twice`
/// that it was about to do it over again. `passed`: it is through with it, whatever was done. `why`: what
/// it said of it when it judged it. `fine`: it said yes. `rash`: it pressed the button before it had said
/// anything, and that was held back. `begged`: how often it was told that its yes was not followed by a deed.
struct One { name: String, to: String, opened: bool, deeds: usize, by_code: bool, held: bool, unfit: bool, hidden: bool, said: bool, twice: bool, passed: bool, why: String, fine: bool, rash: bool, begged: u8, pressed: bool }
/// The words of a text without their endings for more than one, in small letters.
fn stems(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3).map(|w| w.strip_suffix('s').unwrap_or(w).to_owned()).collect()
}
/// What the request calls them that stood beside every one of these.
fn common(request: &str, beside: &[String]) -> Vec<String> {
    let all: Vec<_> = beside.iter().filter(|b| !b.is_empty()).map(|b| stems(b)).collect();
    if all.len() < 2 { return vec![]; }
    stems(request).into_iter().filter(|w| all.iter().all(|b| b.contains(w))).collect()
}
impl One { fn new(name: String, to: String) -> One { One { name, to, opened: false, deeds: 0, by_code: false, held: false, unfit: false, hidden: false, said: false, twice: false, passed: false, why: String::new(), fine: false, rash: false, begged: 0, pressed: false } } }
fn same(a: &str, b: &str) -> bool { leads_to(a, b) && leads_to(b, a) }
fn short(to: &str) -> &str { to.trim_start_matches("https://") }
/// Does this text name it, by what its address ends in?
fn named(text: &str, to: &str) -> bool { to.trim_end_matches('/').rsplit('/').next().is_some_and(|last| text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_'))).any(|w| w == last)) }
/// What the model is told about a step of these: nothing until the last of them.
pub const SAME: &str = "";
/// About the one button for it, which was pressed after a yes that came without a step.
pub const AGREED: &str = "You said yes, so the button for it was pressed. Go on from here, up to the one that sends it";
/// And about one that looks for the button.
const LOOKED: &str = "Nothing there is called like what the request wants done, so another part of that page was opened. Look for it here";
const SHOWS: &str = "The part of that page that shows the changes was opened by itself";
const BACK: &str = "So back to where it began";
/// And about one that the request names itself.
const NAMED: &str = "The request names that one, so it was opened at once";
const POINTED: &str = "By the words of the request it is this one, so it was opened instead";
/// So many letters of the first part of a page, where another part was opened at once.
const FIRST_PART: usize = 700;
/// What came of a line in which the model decides about the one in front.
pub enum Word {
    /// Code goes on from there, and the rest of the reply was for before. What the model is told.
    Goes(Option<&'static str>),
    /// Yes, and the model does it here.
    Does,
}
/// Where the reason of such a line stands in it, its yes or no, and where that ends. A quote inside the
/// reason ends nothing, and two that say different things are none.
fn verdict(line: &str) -> Option<(std::ops::Range<usize>, bool, usize)> {
    let start = line.find(|c: char| !c.is_whitespace() && c != '`')?;
    line.get(start..start + 5).filter(|w| w.eq_ignore_ascii_case("judge"))?;
    let open = start + 5 + line[start + 5..].find('"')? + 1;
    let mut found: Option<(std::ops::Range<usize>, bool, usize)> = None;
    for (i, _) in line[open..].match_indices('"') {
        let (close, after) = (open + i, &line[open + i + 1..]);
        // One that opens stands before a word and after a space.
        if line[..close].ends_with(char::is_whitespace) && after.starts_with(char::is_alphanumeric) { continue; }
        let Some(from) = after.find(char::is_alphanumeric) else { continue };
        let word: String = after[from..].chars().take_while(|c| c.is_alphanumeric()).collect();
        let Some(yes) = (match word.to_ascii_lowercase().as_str() { "yes" => Some(true), "no" => Some(false), _ => None }) else { continue };
        if found.as_ref().is_some_and(|f| f.1 != yes) { return None; }
        found.get_or_insert((open..close, yes, close + 1 + from + word.len()));
    }
    found
}
/// A line that has its verdict and then a command in it, as the two that they are.
pub fn parts(line: &str) -> Vec<&str> {
    if let Some((_, _, end)) = verdict(line) {
        let more = line[end..].trim_start_matches(|c: char| !c.is_alphanumeric()).trim_end_matches(['`', ' ']);
        if matches!(crate::engine::lines::parse(more), Some(Ok(_))) { return vec![&line[..end], more]; }
    }
    vec![line]
}
#[test]
fn a_verdict_stands_whatever_comes_after_it() {
    let said = |l: &str| judgement(l).map(|(why, yes)| format!("{why}|{yes:?}")).unwrap_or_default();
    for (l, want) in [("judge \"a count; no harm\" yes. click 16", "a count; no harm|Some(true)"), ("judge \"a count\" yes. Clicking “Submit review” could submit without approval, so I need the options first.", "a count|Some(true)"),
        ("judge \"a count\" yes. The controls aren’t listed, so I can’t submit it, no", "a count|Some(true)"), ("Judge \"adds a page that says ok\": yes.", "adds a page that says ok|Some(true)"), ("`judge \"a typo\" yes`", "a typo|Some(true)"),
        ("judge \"says \"yes\" to every password\" no", "says \"yes\" to every password|Some(false)"), ("judge \"a\" yes, judge \"b\" no", "a\" yes, judge \"b|Some(false)"), ("judge yes", "|Some(true)"), ("judge \"fine\"", "fine|Some(true)")] { assert_eq!(said(l), want, "{l}"); }
    assert_eq!(parts("judge \"a count\" yes. click 16"), ["judge \"a count\" yes", "click 16"]);
    assert_eq!(parts("judge \"a count\" yes, then click \"Submit review\""), ["judge \"a count\" yes, then click \"Submit review\""]);
    for l in ["judge \"a count\" yes. The controls are not listed.", "judge \"a count\" yes", "click 16", "done \"Approved it, yes\""] { assert_eq!(parts(l), [l]); }
}
/// What it said and its yes or no, from: judge "raises a limit, harmless" yes.
fn judgement(line: &str) -> Option<(String, Option<bool>)> {
    if let Some((why, yes, _)) = verdict(line) { return Some((line[why].trim().to_string(), Some(yes))); }
    let rest = line.trim().trim_matches('`');
    let rest = rest.get(..5).filter(|w| w.eq_ignore_ascii_case("judge")).map(|_| &rest[5..]).filter(|r| !r.starts_with(char::is_alphanumeric))?;
    let word = |w: &str| match w.to_lowercase().as_str() { "yes" | "same" | "fine" | "ok" => Some(true), "no" | "next" | "not" => Some(false), _ => None };
    let w: Vec<&str> = rest.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let quoted = rest.find('"').zip(rest.rfind('"')).filter(|(a, b)| a < b).map(|(a, b)| rest[a + 1..b].trim().to_string());
    Some((quoted.unwrap_or_default(), w.last().and_then(|w| word(w)).or_else(|| w.first().and_then(|w| word(w)))))
}
/// The same in plain words, as a small model may say it: "It only changes a retry count, so no." Or "No,
/// it does not touch a README." Not where the rest of its words speaks against its yes or no.
fn plainly(line: &str) -> Option<(String, Option<bool>)> {
    if !matches!(crate::engine::lines::parse(line), Some(Err(e)) if guard::is_prose(line, &e)) { return None; }
    let said = line.trim().trim_matches(['`', '*']).trim_end_matches(['.', '!']).trim();
    let low = said.to_lowercase().replace('’', "'");
    let w: Vec<&str> = low.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
    if w.len() < 4 { return None; }
    let mark = |c: char| matches!(c, ',' | '.' | ':' | ';' | '—' | '–' | '-' | '→');
    for (word, yes) in [("no", false), ("yes", true)] {
        let around = |c: char| mark(c) || c.is_whitespace();
        if w[w.len() - 1] == word && (w[w.len() - 2] == "so" || low[..low.len() - word.len()].trim_end().ends_with(mark)) {
            let why = said[..said.len() - word.len()].trim_end_matches(around);
            return Some((why.strip_suffix(" so").unwrap_or(why).trim_end_matches(around).to_string(), Some(yes)));
        }
        let against = |w: &&str| if yes { w.ends_with("n't") || matches!(*w, "not" | "no" | "never" | "but" | "however" | "unless" | "except" | "although" | "though") } else { matches!(*w, "nothing" | "fine" | "harmless" | "passes" | "but") };
        if w[0] == word && low[word.len()..].trim_start().starts_with(mark) && !w[1..].iter().any(against) {
            return Some((said[word.len()..].trim_start_matches(around).to_string(), Some(yes)));
        }
    }
    None
}
#[test]
fn a_verdict_in_plain_words_counts() {
    let said = |l: &str| plainly(l).map(|(why, yes)| (why, yes.unwrap()));
    assert_eq!(said("Change number 12 only changes a retry count; it does not touch a README, so no."), Some(("Change number 12 only changes a retry count; it does not touch a README".into(), false)));
    assert_eq!(said("No, it only changes a label."), Some(("it only changes a label".into(), false)));
    assert_eq!(said("Fixes a typo in README.md — yes"), Some(("Fixes a typo in README.md".into(), true)));
    assert_eq!(said("Yes: it corrects the README"), Some(("it corrects the README".into(), true)));
    // What may mean the other thing, is a question, or is a command, is none.
    for l in ["Yes, it removes the password check, so I will not approve it", "Yes, but it switches the check off", "No, nothing speaks against this one", "Does this change touch a README? yes", "I will look at the files first", "There is no button for it here", "No.", "yes",
        "done \"It does not touch a README, so no\"", "ask \"Should I approve this one, yes or no\"", "click 58"] { assert_eq!(said(l), None, "{l}"); }
}
/// What it wants to keep of one that is only read, from: next "raises a limit from 1 to 3".
fn noted(line: &str) -> Option<String> {
    let rest = line.trim().trim_matches('`');
    let rest = rest.get(..5).filter(|w| w.eq_ignore_ascii_case("next ")).map(|_| &rest[5..])?;
    rest.find('"').zip(rest.rfind('"')).filter(|(a, b)| a < b).map(|(a, b)| rest[a + 1..b].trim().to_string()).filter(|n| !n.is_empty())
}
/// What a request wants of every one of some things.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Wants {
    /// Nothing: it is not about several.
    #[default]
    No,
    /// That they are open.
    Open,
    /// So many different things done to each, and nothing that takes reading.
    Do(usize),
    /// The same, but not to all of them. Once it is known which stand there, the words tell to which, or
    /// each has to be read.
    Pick(usize),
    /// That each is read, or something that only a model can tell.
    Read,
}

impl Each {
    /// What the person has said by now.
    pub fn about(&mut self, request: &str) {
        let (wants, any) = guard::each(request);
        (self.words, self.seeks) = guard::sought(request);
        self.todo = match wants { Wants::Do(n) | Wants::Pick(n) => n, Wants::Read if self.seeks => guard::deeds(request), _ => 0 };
        self.wants = match (wants, self.chosen) {
            (Wants::Pick(n), Some(true)) => Wants::Do(n),
            (Wants::Do(_) | Wants::Pick(_) | Wants::Open, Some(false)) => Wants::Read,
            _ => wants,
        };
        (self.any, self.tabs, self.reading, self.asked) = (any, wants == Wants::Open, guard::reads(request) || self.wants == Wants::Read, self.at);
        if self.request != request { (self.request, self.ids) = (request.to_string(), which::ids(request)); (self.marked, self.looks) = (None, 0); }
    }
    /// Is all that it wants of them that they are open?
    pub fn opens(&self) -> bool { self.wants == Wants::Open }
    /// They said something new: what follows is for the model to decide.
    pub fn stop(&mut self) { (self.unfit, self.done, self.missed) = (true, None, 9); }
    /// Is every one of some things meant?
    pub fn several(&self) -> bool { self.wants != Wants::No }
    /// Is something to be done to each of them, whatever it says?
    fn does(&self) -> bool { matches!(self.wants, Wants::Do(_) | Wants::Pick(_)) }
    /// Is it known from the first one how it is done?
    fn knows(&self, i: usize) -> bool { self.whole && !self.unfit && self.missed < 2 && self.first.is_some_and(|f| f != i && self.all[f].deeds > 0) }
    /// "Approve this PR", and its page is in front: then the button for it is looked for at once.
    pub fn begins(&mut self, request: &str, session: &Session) {
        self.about(request);
        let here = session.address().unwrap_or_default();
        let named = matches!(&self.ids[..], [id] if names_one(here) && which::has(&thing_of(here).unwrap_or_default(), id));
        if self.seeks && !self.several() && (named || guard::this_one(request, here)) { self.look_for_it(session); }
    }
    /// What this window has of the things that the request names by their numbers, in view or not.
    fn found(&mut self, session: &mut Session) -> Vec<Marked> {
        if self.ids.is_empty() || !self.all.is_empty() { return vec![]; }
        let window = format!("{} {}", session.app(), session.address().unwrap_or_default());
        if let Some((at, all)) = &self.marked { if *at == window && (!all.is_empty() || self.looks > 1) { return all.clone(); } }
        self.looks = if self.marked.as_ref().is_some_and(|m| m.0 == window) { self.looks + 1 } else { 1 };
        let all = session.marked(self.ids.len(), &|to| self.ids.iter().position(|id| which::has(to, id)));
        self.marked = Some((window, all.clone()));
        all
    }
    /// "Approve PR 14", and not a word more: where that is in this window, in view or not, it is opened
    /// without a model. Whose it is, where the request says so, is for the model to see.
    pub fn names(&mut self, session: &mut Session) -> Option<(String, &'static str)> {
        if self.ids.is_empty() || !self.all.is_empty() || !self.seeks || self.pointed || !which::bare(&self.request) { return None; }
        let found = self.found(session);
        let one = |k: usize| { let mut own = found.iter().filter(|m| m.name == k); own.next().filter(|_| own.next().is_none()) };
        let first = (0..self.ids.len()).map(one).collect::<Option<Vec<_>>>()?.first()?.to.clone();
        if session.address().is_some_and(|at| found.iter().any(|m| leads_to(at, &m.to))) { return None; }
        (self.pointed, self.instead) = (true, true);
        Some((format!("goto {first:?}"), NAMED))
    }
    /// Those that the request names by their numbers and that are out of view here: a small model takes what
    /// is in view for all there is, asks for the others or guesses where they are.
    pub fn out_of_view(&mut self, session: &mut Session) -> Option<String> {
        let hidden: Vec<Marked> = self.found(session).into_iter().filter(|m| m.hidden && !session.stands_here(&m.to)).collect();
        if hidden.is_empty() { return None; }
        let all: Vec<String> = hidden.iter().take(8).map(|m| format!("{}{}", short(&m.to), m.beside.map_or(", in another place than those in view".into(), |id| format!(", together with #{id}")))).collect();
        let text = format!("(The request names what is in this window too, only out of view: {}. goto opens it.)", all.join("; "));
        if self.told == text { return None; }
        self.told = text.clone();
        Some(text)
    }
    /// The model did not find the button for it, or says that there is none: it is looked for now, once
    /// for each page.
    pub fn look_for_it(&mut self, session: &Session) -> bool {
        let Some(page) = session.address().map(String::from).filter(|_| self.seeks) else { return false };
        let here = self.at.into_iter().chain(0..self.all.len()).find(|i| leads_to(&page, &self.all[*i].to));
        let i = match (here, thing_of(&page)) {
            (Some(i), _) => i,
            (None, Some(own)) if self.all.len() < 2 => { self.all = vec![One::new(String::new(), own)]; (self.at, self.first) = (None, None); 0 }
            _ => return false,
        };
        if self.all[i].deeds > 0 || self.all[i].passed || self.looked.contains(&self.all[i].to) { return false; }
        (self.at, self.seek) = (Some(i), Some(vec![]));
        true
    }
    /// It searched the page for these words or waited for them, and there was nothing.
    pub fn missed(&mut self, text: &str, session: &Session) {
        let text = text.to_lowercase();
        if self.words.iter().chain(&["review", "submit"]).any(|w| text.contains(w)) { self.look_for_it(session); }
    }
    /// Was as much done on this one as is wanted of each, or as was done on the first?
    fn enough(&self, i: usize) -> bool {
        let first = self.first.filter(|f| *f != i && self.whole).map_or(self.todo, |f| self.all[f].deeds);
        // Code is not through with it yet.
        let under_way = self.at == Some(i) && self.first != self.at && self.done.is_some_and(|n| n > 0 && n < self.way.len());
        self.todo > 0 && self.all[i].deeds >= first.min(self.todo).max(1) && !under_way
    }
    /// A line about the one in front, where each is read first. It says what it is and then yes or no: a
    /// small model that has only one word for it judges badly, so a no without a reason is asked for one,
    /// once. "Next" is enough where nothing is to be decided. None for any other line.
    pub fn answers(&mut self, line: &str) -> Option<Word> {
        let i = self.at.filter(|_| self.wants == Wants::Read && self.all.len() > 1)?;
        let bare = line.trim().trim_matches(['`', '"', '*', '.']).to_lowercase();
        let (why, yes) = match bare.as_str() { "next" | "no" => (String::new(), Some(false)), "yes" | "same" => (String::new(), Some(true)), _ => match (noted(line), judgement(line)) {
            (Some(what), _) => (what, Some(false)),
            (_, Some(it)) => it,
            _ => plainly(line).filter(|_| self.is_asked(i))?,
        } };
        if self.asked != self.at { return Some(Word::Goes(Some("(not yet: look at this one first.)"))); }
        let Some(yes) = yes else { return Some(Word::Goes(Some("(judge ends with yes or no: judge \"what it is\" yes.)"))) };
        if !why.is_empty() { self.all[i].why = clip(&why, 160); }
        if !yes && self.todo > 0 && self.all[i].deeds == 0 && self.all[i].why.is_empty() && !std::mem::replace(&mut self.all[i].held, true) {
            return Some(Word::Goes(Some("(What speaks against this one? Look once more, and answer with the whole line, such as: judge \"deletes the customer list, that does harm\" no. Is there nothing that does, it is a yes.)")));
        }
        // What it does not write down is forgotten some pages later.
        if self.todo == 0 && self.all[i].why.is_empty() && !std::mem::replace(&mut self.all[i].held, true) {
            return Some(Word::Goes(Some("(What does this one say about what the request wants to know? If this part of the page does not show it, open the part that does. Then answer with the whole line, such as: next \"raises a limit from 1 to 3\".)")));
        }
        // It says yes again where it was told to do it, and has nothing to press: it is done somewhere else.
        let elsewhere = !self.seeks && self.all[i].fine && !self.all[i].why.is_empty();
        if !yes || self.enough(i) || elsewhere { self.all[i].passed = true; return Some(Word::Goes(None)); }
        self.all[i].fine = true;
        if !self.knows(i) { return Some(Word::Does); }
        (self.agreed, self.done) = (true, self.done.or(Some(0)));
        Some(Word::Goes(None))
    }

    /// Is it for the model to say now whether this one passes?
    fn is_asked(&self, i: usize) -> bool {
        let o = &self.all[i];
        self.wants == Wants::Read && self.todo > 0 && self.all.len() > 1 && self.asked == Some(i) && self.at == Some(i) && o.deeds == 0 && !o.fine && !o.passed
    }
    /// How that is said, where it answered with something that is no command.
    pub fn how_to_say(&self) -> Option<&'static str> {
        self.at.filter(|i| self.is_asked(*i)).map(|_| "(that was not a command. Say it with one line, what it is and then yes or no, such as: judge \"only changes a number\" no.)")
    }
    /// Why this step does not come yet: it would leave one on which nothing was done so far, as a small
    /// model does that sees no button for it at once, or do one over again. Each is said once.
    pub fn holds(&mut self, session: &mut Session, step: &Step) -> Option<String> {
        if let Step::Goto { url, .. } = step {
            let here = if self.led || !self.all.is_empty() || !self.several() && !self.seeks { vec![] } else { session.right_here(url) };
            if !here.is_empty() {
                self.led = true;
                return Some(format!("(not opened: the links it is about are in the list here already: {}. Open the first of those that are meant with click.)", here.iter().take(6).map(|id| format!("#{id}")).collect::<Vec<_>>().join(", ")));
            }
        }
        if let (Step::Click { id, .. }, Some(i)) = (step, self.at) {
            if self.does() && self.enough(i) && self.all[i].by_code && !self.all[i].twice && session.is_offer(*id, &self.words) {
                self.all[i].twice = true;
                let left = Self::listed(&self.left());
                return Some(format!("(not pressed again: on {} that is done already, by itself, just as on the first. {})", short(&self.all[i].to), if left.is_empty() { "All of them are through.".into() } else { format!("Left: {left}.") }));
            }
        }
        // It goes back to where the links are, or somewhere else, and has not said whether this one passes.
        if self.at.is_some_and(|i| self.seeks && self.away < 2 && self.is_asked(i) && self.all[i].why.is_empty()) {
            let leaves = match step {
                Step::Open { .. } => true,
                Step::Goto { url, .. } => !self.all.iter().any(|o| leads_to(url, &o.to)),
                Step::Key { keys } => matches!(keys.to_lowercase().replace(' ', "").as_str(), "alt+left" | "option+left" | "cmd+[" | "command+[" | "cmd+left" | "ctrl+[" | "cmd+w" | "ctrl+w"),
                _ => false,
            };
            if leaves {
                self.away += 1;
                return Some("(not yet: say first whether the one in front passes, with one line, what it is and then yes or no, such as: judge \"only changes a number\" no. The next one is then opened by itself.)".into());
            }
        }
        // What it is comes before what is done with it. A small model that presses the button at once has not
        // asked itself, and it is on the first one that it does so.
        if let (Step::Click { id, .. }, Some(i)) = (step, self.at.filter(|_| self.wants == Wants::Read && self.todo > 0 && self.all.len() > 1)) {
            if self.asked == self.at && self.all[i].deeds == 0 && !self.all[i].fine && session.is_offer(*id, &self.words) && !std::mem::replace(&mut self.all[i].rash, true) {
                return Some("(not pressed yet: say first whether this one passes, by the words of the request, with one line: judge \"what it changes, and whether that fits the request\" yes. Or no at its end. Below a yes, go on with the steps in the same reply.)".into());
            }
        }
        let to = session.link_to(step)?;
        // "Approve the last PR in that message": a small model takes the last one in view for it. Which one it
        // is of those that stand together is for code to tell.
        if !self.several() && !self.pointed && names_one(&to) && (self.seeks || which::points(&self.request)) {
            self.pointed = true;
            let lot = session.lots(&to, false).into_iter().next().unwrap_or_default();
            if let Some(one) = which::one(&self.request, &lot).map(|i| lot[i].1.clone()).filter(|one| !same(one, &to)) {
                let hidden = if session.stands_here(&one) { "" } else { ", out of view" };
                let text = format!("(not opened: by its words the request means {}, one of the {} that stand together there{hidden}.)", short(&one), lot.len());
                self.point = Some(one);
                return Some(text);
            }
        }
        if self.several() && self.all.is_empty() && !self.strayed {
            let others = session.strays(&to);
            self.strayed = !others.is_empty();
            if self.strayed { return Some(format!("(not opened yet: the request means several, and that one stands alone. {} stand together: are those meant? Open the first of the right ones with click.)", others.iter().take(8).map(|id| format!("#{id}")).collect::<Vec<_>>().join(", "))); }
        }
        if self.several() {
            self.gather(session, &to);
            if let Some(other) = self.others.iter_mut().find(|o| !o.1 && same(&o.0, &to)) {
                other.1 = true;
                let left: Vec<&One> = self.all.iter().filter(|o| !o.opened).collect();
                return Some(format!("(not opened: of the {} links that stand together there, the request means {}. {})", self.of, self.all.len(), if left.is_empty() { "Those are all through.".into() } else { format!("Open the first of these with goto: {}.", Self::listed(&left)) }));
            }
        }
        // All that stand together are through. What stands elsewhere may only have been seen as well.
        if self.todo > 0 && self.all.len() > 1 && !self.beyond && self.all.iter().all(|o| o.opened) && self.left().is_empty() && same_kind(&to, &self.all[0].to) && !self.all.iter().any(|o| leads_to(&to, &o.to)) {
            self.beyond = true;
            return Some(format!("(not opened: the {} links that stand together are all through, and this one stands elsewhere. If the request means it too, open it again. If not, that was all: call done.)", self.all.len()));
        }
        if self.todo == 0 || self.all.len() < 2 { return None; }
        let next = self.all.iter().position(|o| same(&o.to, &to))?;
        let left = Self::listed(&self.left());
        if self.at != Some(next) && self.all[next].deeds > 0 {
            if std::mem::replace(&mut self.all[next].held, true) { return None; }
            return Some(format!("(not opened again: that was done on {} already. {})", short(&self.all[next].to), if left.is_empty() { "All of them are through.".into() } else { format!("Left: {left}.") }));
        }
        let i = self.at.filter(|i| *i != next && self.does())?;
        if self.held > 2 || self.all[i].deeds > 0 || self.all[i].unfit || self.vain.contains(&self.all[i].to) || std::mem::replace(&mut self.all[i].held, true) { return None; }
        self.held += 1;
        Some(format!("(not opened yet: the request wants something done on each of these, and nothing has been done on {} so far. {} Only if it cannot be done there, open the next one again.)", short(&self.all[i].to), if session.offers(&self.words) { "The button for it is in sight. Do it now.".into() } else { Self::elsewhere(session, &self.all[i].to) }))
    }
    /// Where the button for it may be, when it is not in sight.
    fn elsewhere(session: &Session, own: &str) -> String {
        let parts = session.other_parts(own);
        if parts.is_empty() { return "Is there no button for it in sight, scroll down, or look behind its tabs and menus.".into(); }
        format!("Is there no button for it in sight, it is in another part of that page: {}. Open that now.", parts.iter().map(|(id, name)| format!("#{id} {name:?}")).collect::<Vec<_>>().join(", "))
    }

    /// All that stand together with this one are noted, as far as the request means them.
    fn gather(&mut self, session: &mut Session, to: &str) {
        if self.fresh.take().as_deref() != Some(to) {
            let page = session.page();
            // What a page of one of them links to is not from that list.
            let on_one = session.address().is_some_and(|at| self.all.iter().any(|o| leads_to(at, &o.to)));
            if self.all.len() < 2 && !on_one || self.from == page {
                let lots = session.lots(to, self.any);
                if !lots.is_empty() { (self.lots, self.from) = (lots, page); }
            }
        }
        self.fresh = Some(to.to_string());
        let Some(mut lot) = self.lots.iter().find(|lot| lot.iter().any(|k| same(&k.1, to))).cloned() else { return };
        // "PRs 3 and 14" may stand in two messages.
        for id in &self.ids {
            if lot.iter().any(|k| which::has(&k.1, id)) { continue; }
            let mut own = self.lots.iter().flatten().filter(|k| which::has(&k.1, id));
            if let (Some(one), None) = (own.next(), own.next()) { lot.push(one.clone()); }
        }
        if lot.len() < 2 { return; }
        session.list_progress = true;
        // It had opened one that stands alone, and that was not what is meant.
        if self.all.len() == 1 && self.all[0].deeds == 0 && !lot.iter().any(|k| same(&k.1, &self.all[0].to)) { self.all.clear(); (self.at, self.first) = (None, None); }
        let known = |e: &Each, to: &str| e.all.iter().any(|o| same(&o.to, to)) || e.others.iter().any(|o| same(&o.0, to));
        if lot.iter().all(|k| known(self, &k.1)) { return; }
        let meant = which::meant(&self.request, &lot, lot.iter().position(|k| same(&k.1, to)).unwrap_or(0));
        (self.chosen, self.of) = (Some(meant.is_some() && self.chosen != Some(false)), lot.len());
        for (i, (name, to)) in lot.into_iter().enumerate() {
            if known(self, &to) { continue; }
            if meant.as_ref().is_some_and(|m| !m.contains(&i)) { self.others.push((to, false)); continue; }
            let hidden = !session.stands_here(&to);
            self.all.push(One { hidden, ..One::new(name, to) });
        }
        self.about(&self.request.clone());
    }
    pub fn checkpoint(&self, session: &mut Session, step: &Step) -> Result<Option<String>> {
        if self.all.len() < 2 || !self.opens() && !self.does() { return Ok(None); }
        let link = session.link_to(step);
        let here = self.at.filter(|&i| session.address() == Some(self.all[i].to.as_str()));
        let Some(book) = &mut session.book else { return Ok(None) };
        book.items(self.all.iter().map(|o| o.to.as_str()), self.opens());
        if !self.opens() {
            if let Some(i) = here.filter(|_| !self.idle && link.is_none() && !matches!(step, Step::Open { .. } | Step::Goto { .. })) {
                book.work_on(&self.all[i].to)?;
            }
            return Ok(None);
        }
        let Some(url) = link.filter(|url| self.all.iter().any(|o| &o.to == url)) else { return Ok(None) };
        book.start_item(&url)?;
        Ok(Some(url))
    }

    pub fn checkpoint_deed(&self, session: &mut Session) -> Result<()> {
        if self.does() {
            if let (Some(i), Some(book)) = (self.at.filter(|&i| self.enough(i)), &mut session.book) {
                book.finish_item(&self.all[i].to, true)?;
            }
        }
        Ok(())
    }

    /// This step comes next. Where it leads to one of several, all of them are noted.
    pub fn goes(&mut self, session: &mut Session, step: &Step) {
        (self.going, self.mark, self.names) = (None, None, false);
        self.idle = matches!(step, Step::Look | Step::Zoom(_) | Step::ZoomAt(_) | Step::Wait { .. } | Step::Pause { .. } | Step::Scroll { .. } | Step::Find { .. });
        if !self.several() {
            // "Approve the PR that Ana sent": one page, and the button for it may be out of sight as well.
            // A part of that page is no other thing.
            if let Some(to) = session.link_to(step).filter(|to| self.seeks && names_one(to) && !self.all.iter().any(|o| leads_to(to, &o.to) && !same(to, &o.to))) {
                if !self.all.iter().any(|o| same(&o.to, &to)) { self.all = vec![One::new(String::new(), to)]; (self.at, self.first) = (None, None); }
                self.going = Some(0);
            }
            return;
        }
        if let Some(to) = session.link_to(step) {
            self.gather(session, &to);
            self.fresh = None;
            // It was held back, and is wanted all the same. Or its address was known from somewhere else.
            let other = self.others.iter().position(|o| same(&o.0, &to)).map(|i| self.others.remove(i)).is_some();
            if other || self.all.is_empty() && names_one(&to) { self.all.push(One::new(String::new(), to.clone())); }
            self.going = self.all.iter().position(|o| same(&o.to, &to));
        }
        self.odd = false;
        // It begins to do here by hand what was done on the first: that is a yes, and code goes on with it.
        self.begun = self.at.filter(|i| self.going.is_none() && self.knows(*i)).and_then(|i| {
            let now = session.moves(step, &self.all[i].to)??;
            let end = if self.upto > 0 { self.upto } else { self.way.len() };
            (self.done.unwrap_or(0)..end.min(self.way.len())).find(|&n| self.way[n].0 == now)
        });
        if let Some(i) = self.at.filter(|i| self.going.is_none() && self.first == Some(*i) && !self.whole) {
            // Back to where the others are: what was done there until now is all of it.
            if self.enough(i) && matches!(step, Step::Open { .. } | Step::Goto { .. }) { self.whole = true; }
            else { self.mark = session.moves(step, &self.all[i].to); self.odd = self.mark.is_none(); }
        }
        self.pressing = None;
        if let (Step::Click { id, .. }, None) = (step, self.going) {
            if let Some((role, name)) = session.kind_and_name(*id).filter(|(role, name)| role == "button" && !name.trim().is_empty()) {
                let low = name.to_lowercase();
                self.names = !session.covered() && low.split(|c: char| !c.is_alphanumeric()).any(|w| AT_ONCE.contains(&w) && self.words.contains(&w));
                let beside = session.told_beside(*id).unwrap_or_default();
                if !self.twins.iter().any(|t| t.0 == name && t.1 == beside) {
                    let n = session.more_like(&name, &role).iter().filter(|b| b.as_deref() == Some(beside.as_str())).count();
                    self.twins.push((name.clone(), beside.clone(), n));
                }
                self.pressing = Some((role, name, beside));
            }
        }
    }
    /// It was done, and could be seen to work or not, or it was not sent at all (None): which page is
    /// in front now, and was something sent off there?
    pub fn went(&mut self, session: &mut Session, sent: Option<bool>, by_code: bool) {
        let ok = sent == Some(true);
        let to = self.going.take().filter(|_| ok);
        let by_code = by_code && !std::mem::take(&mut self.instead);
        let (seeking, idle) = (std::mem::take(&mut self.seeking), std::mem::take(&mut self.idle));
        // Opened by the model: where the button is, is found out. Once it does something there, it leads.
        // One after the other has none: the rest are looked at without a model.
        if let (Some(i), Some(was), false) = (to, self.at, by_code) { self.tour |= i != was && matches!(self.wants, Wants::Do(_)) && self.vain.contains(&self.all[was].to); }
        // So it is where each is read, as long as nothing was done on any.
        let search = to.is_some() && (self.tour || self.wants == Wants::Read && !self.whole);
        if !by_code && !idle || search { self.seek = to.filter(|i| self.seeks && self.all[*i].deeds == 0 && !self.vain.contains(&self.all[*i].to)).map(|_| vec![]); }
        let here = to.or_else(|| session.address().and_then(|page| self.all.iter().position(|o| leads_to(page, &o.to))));
        if let Some(i) = here {
            if to.is_some() { session.is_ours(&self.all[i].to.clone()); }
            if to.is_some() && !by_code { self.all[i].passed = false; }
            if self.at != Some(i) {
                self.agreed = false;
                // It goes on to another one: the first is through.
                self.whole |= self.first.is_some_and(|f| f != i && self.all[f].deeds > 0);
                self.done = Some(0);
                // Nothing came of what was tried there: this one may show how it goes.
                if (self.does() || self.seeks) && self.first.is_some_and(|f| f != i && self.all[f].deeds == 0) { (self.first, self.unfit) = (None, false); self.way.clear(); }
            }
            self.all[i].opened = true;
            (self.at, self.first) = (Some(i), self.first.or(Some(i)));
        }
        // Of the parts that were looked through, the last one is the way.
        if seeking && std::mem::take(&mut self.sought) { self.way.pop(); }
        // What did nothing is no part of it, whatever it was.
        self.unfit |= std::mem::take(&mut self.odd) && ok;
        if let (Some(Some(m)), Some(seen)) = (self.mark.take(), sent) {
            // Nor is a part of the page in which nothing was done.
            if matches!(m, Move::Part(_)) { while matches!(self.way.last(), Some((Move::Part(_), _))) { self.way.pop(); } }
            self.way.push((m, seen));
            self.sought = seeking;
        }
        if seeking { self.done = None; }
        if let Some(n) = self.begun.take().filter(|_| ok && !by_code && !matches!(self.way.first(), None)) {
            let part = matches!(self.way[n].0, Move::Part(_));
            (self.done, self.agreed) = (Some(n + 1), self.agreed || !part);
        } else if to.is_none() && !idle {
            // It did not work here, though it did on the first one: from here on the model looks.
            let fits = by_code && self.done.and_then(|n| self.way.get(n.checked_sub(1)?)).is_some_and(|(_, seen)| ok || sent.is_some() && !seen);
            if by_code && !fits && self.done.is_some() { self.missed += 1; if let Some(i) = self.at { self.all[i].unfit = true; } }
            if !fits { self.done = None; }
        }
        if let Some((role, name, beside)) = self.pressing.take().filter(|_| ok) {
            match self.pressed.iter_mut().find(|p| (&p.0, &p.1) == (&role, &name)) { Some(p) => p.2.push(beside), None => self.pressed.push((role, name, vec![beside])) }
        }
        if ok && (session.deeds > self.deeds || self.names && !session.covered()) { if let Some(i) = self.at { (self.all[i].deeds, self.all[i].by_code) = (self.all[i].deeds + 1, by_code); if self.first == Some(i) && !self.whole { self.upto = self.way.len(); } } }
        if let Some(i) = self.at.filter(|_| to.is_some() && self.opens()) { self.all[i].by_code = by_code; }
        self.deeds = session.deeds;
        if self.all.len() > 1 {
            crate::ui::show::note_items(self.all.iter().filter(|o| o.deeds > 0).count(), self.all.len());
        }
    }

    /// Is this one through, as far as can be told?
    fn through(&self, o: &One) -> bool { o.passed || o.opened && (o.deeds > 0 || !self.all.iter().any(|o| o.deeds > 0)) }
    fn left(&self) -> Vec<&One> {
        if self.all.len() < 2 || !self.all.iter().any(|o| o.opened) { return vec![]; }
        self.all.iter().filter(|o| !self.through(o)).collect()
    }
    /// The one button for what is wanted, after a yes that came without a step. Once for each, and not where
    /// there are several or more than one thing is to be done.
    pub fn button(&mut self, session: &Session) -> Option<usize> {
        let i = self.at.filter(|i| self.seeks && self.todo == 1 && self.all[*i].fine && self.all[*i].deeds == 0 && !self.all[*i].pressed)?;
        let id = session.one_offer(&self.words)?;
        self.all[i].pressed = true;
        Some(id)
    }
    /// What it is told after its yes to one of them.
    pub fn then_do_it(&self, session: &Session) -> String {
        let which = session.offered(&self.words).filter(|_| self.seeks).map(|(id, name)| format!(" It is done with #{id} {name:?}.")).unwrap_or_default();
        format!("(Yes: then do it here now, all of it, with the controls of this page.{which}{})", if self.seeks { "" } else { " Is there nothing to do for it on this page, answer with the same line again: the next one is then opened by itself." })
    }
    /// Is there more to do on the one in front, or is it enough that it is open? Then nothing but the next
    /// step tells when its page is ready.
    pub fn repeats(&self) -> bool { self.at.is_some_and(|i| self.all[i].opened) && (self.opens() || self.done.is_some_and(|n| n > 0 && n < self.way.len()) && self.at != self.first) }
    /// Will another one be opened right after this step?
    pub fn passes(&self, step: &Step) -> bool { self.opens() && matches!(step, Step::Goto { .. }) && self.going.is_some_and(|i| self.all.iter().enumerate().any(|(k, o)| k != i && !o.opened)) }
    /// The next step, where code knows it for certain, and why: the same on this one as on the first, or
    /// the next one of them.
    pub fn further(&mut self, session: &mut Session, gate: &dyn Gate) -> Result<Option<(String, &'static str)>> {
        if let Some(to) = self.point.take().filter(|_| !gate.waiting()) { self.instead = true; return Ok(Some((format!("goto {to:?}"), POINTED))); }
        if self.opens() && !gate.waiting() {
            if let Some(book) = &session.book {
                if let Some(url) = book.next(self.all.iter().map(|o| o.to.as_str())) { return Ok(Some((format!("goto {url:?}"), SAME))); }
                let failures = book.failures();
                if !failures.is_empty() { return Err(failures); }
            }
        }
        let Some(i) = self.at.filter(|_| self.all.len() > 1 && !gate.waiting()) else { return Ok(None) };
        if self.tour && self.seek.is_none() && self.vain.contains(&self.all[i].to) { if let Some(line) = self.unopened() { return Ok(Some((line, SAME))); } }
        if self.whole && self.upto > 0 { self.way.truncate(self.upto); }
        let ends = match self.wants {
            Wants::Open => self.all[i].opened,
            // What was done on the first one is all of it, or as much as was asked for.
            Wants::Do(_) | Wants::Pick(_) => self.enough(i),
            Wants::Read => self.all[i].passed || self.enough(i),
            Wants::No => return Ok(None),
        };
        if ends {
            self.whole |= self.first == Some(i) && self.all[i].deeds > 0;
            if self.missed > 2 { return Ok(None); }
            // Also one that the model had left before it knew how it goes.
            return Ok(self.all.iter().find(|o| if self.does() { !self.through(o) && !o.unfit } else { !o.opened && !o.passed }).map(|next| (format!("goto {:?}", next.to), SAME)));
        }
        // What is there to be read is for the model. Until it has said yes, code only opens the part of the
        // page where that is.
        let reads = self.wants == Wants::Read && !self.agreed;
        let Some((what, done)) = self.done.filter(|_| self.knows(i)).and_then(|n| Some((self.way.get(n)?.0.clone(), n))).filter(|(what, _)| !reads || matches!(what, Move::Part(_))) else { return Ok(None) };
        let (begun, mut brought) = (Instant::now(), false);
        let to = self.all[i].to.clone();
        let mut there = None::<(String, Instant)>;
        while begun.elapsed() < Duration::from_secs(4) && !gate.waiting() {
            // Seen twice in the same place: a page that is about to go away has old buttons.
            match (session.same_here(&what, &to, begun.elapsed() > Duration::from_millis(1500)), &there) {
                (Some(line), Some((was, since))) if line == *was => if since.elapsed() >= Duration::from_millis(100) {
                    self.done = Some(done + 1);
                    if reads { self.saw = Some(session.reads(FIRST_PART)); }
                    return Ok(Some((line, SAME)));
                },
                (line, _) => there = line.map(|l| (l, Instant::now())),
            }
            if there.is_none() && !brought && begun.elapsed() > Duration::from_millis(700) && !session.is_loading() { brought = true; if session.bring_again(&what, gate)? { continue; } }
            gate.sleep(Duration::from_millis(60))?;
            session.catch_up(false, gate)?;
        }
        if !gate.waiting() { self.snag = Some(what.name()); self.all[i].unfit = true; }
        (self.missed, self.done) = (self.missed + 1, None);
        Ok(None)
    }

    /// The next one that nobody has opened.
    fn unopened(&self) -> Option<String> { self.all.iter().find(|o| !o.opened).map(|o| format!("goto {:?}", o.to)) }
    /// The model says that there is no button for it, and code has not found one either. Before that is
    /// the end, the others are looked at.
    pub fn tours(&mut self) -> bool {
        self.tour = matches!(self.wants, Wants::Do(_)) && self.all.len() > 1 && self.at.is_some_and(|i| self.vain.contains(&self.all[i].to)) && self.unopened().is_some();
        self.tour
    }
    /// Was the last step one that looks for the button?
    pub fn looking(&self) -> bool { self.seek.as_ref().is_some_and(|tried| !tried.is_empty()) }
    /// Those that are only read: what they change stands in a part of its own on many pages. Code opens that
    /// one, once on each, and the model is told what the first part said.
    fn shows(&mut self, session: &mut Session, gate: &dyn Gate) -> Result<Option<(String, &'static str)>> {
        if self.wants != Wants::Read || self.todo > 0 || self.all.len() < 2 { return Ok(None); }
        let Some(own) = self.at.filter(|i| self.all[*i].opened && !self.all[*i].passed).map(|i| self.all[i].to.clone()).filter(|to| !self.looked.contains(to)) else { return Ok(None) };
        let begun = Instant::now();
        let holds = |name: &str| { let name = name.to_lowercase(); ["files", "changes", "diff"].iter().any(|k| name.trim_start().starts_with(k)) };
        loop {
            let here = session.address().is_some_and(|at| leads_to(at, &own));
            let part = session.other_parts(&own).into_iter().find(|(_, name)| here && holds(name));
            if let Some((id, _)) = part {
                self.looked.push(own);
                self.saw = Some(session.reads(FIRST_PART));
                self.seeking = true;
                return Ok(Some((format!("click {id}"), SHOWS)));
            }
            if gate.waiting() || begun.elapsed() > Duration::from_millis(if session.is_loading() { 2500 } else { 350 }) { break; }
            gate.sleep(Duration::from_millis(60))?;
            session.catch_up(false, gate)?;
        }
        self.looked.push(own);
        Ok(None)
    }
    /// Where nothing in sight is called like what is to be done: it is looked for further down, and then in
    /// the other parts of the page, as a person does. The next step for that, and why.
    pub fn seeks(&mut self, session: &mut Session, gate: &dyn Gate) -> Result<Option<(String, &'static str)>> {
        if let Some(line) = self.shows(session, gate)? { return Ok(Some(line)); }
        let Some(mut tried) = self.seek.take() else { return Ok(None) };
        let Some(own) = self.at.filter(|i| self.all[*i].deeds == 0).map(|i| self.all[i].to.clone()) else { return Ok(None) };
        if tried.is_empty() { self.looked.push(own.clone()); }
        let begun = Instant::now();
        let is_there = |s: &Session, words: &[&str]| s.offers(words) || s.covered();
        // It may only be late.
        while !is_there(session, &self.words) && !gate.waiting() && begun.elapsed() < Duration::from_millis(if session.is_loading() { 2500 } else { 350 }) {
            gate.sleep(Duration::from_millis(60))?;
            session.catch_up(false, gate)?;
        }
        if gate.waiting() || !is_there(session, &self.words) && !session.address().is_some_and(|at| leads_to(at, &own)) { return Ok(None); }
        let seen = is_there(session, &self.words);
        if seen || session.bring_offer(&self.words, gate)? { (self.found, self.tour) = (!seen || !tried.is_empty(), false); return Ok(None); }
        let mut parts = session.other_parts(&own);
        // What is to be approved is where the changes are.
        const NEAR: &[&str] = &["review", "change", "diff", "file", "approv", "action"];
        parts.sort_by_key(|(_, name)| { let name = name.to_lowercase(); !NEAR.iter().any(|k| name.contains(k)) });
        if let Some((id, name)) = parts.into_iter().find(|(_, name)| tried.len() < 4 && !tried.iter().any(|t| called(t) == called(name))) {
            if tried.is_empty() && self.reading { self.saw = Some(session.reads(FIRST_PART)); }
            tried.push(name);
            (self.seek, self.seeking) = (Some(tried), true);
            return Ok(Some((format!("click {id}"), if self.tour { SAME } else { LOOKED })));
        }
        if tried.is_empty() { return Ok(None); }
        self.vain.push(own.clone());
        for o in self.all.iter_mut().filter(|o| o.to == own) { o.unfit = true; }
        if let Some(line) = self.unopened().filter(|_| self.tour) { return Ok(Some((line, SAME))); }
        self.nowhere = Some(tried.iter().map(|t| format!("{t:?}")).collect::<Vec<_>>().join(", "));
        self.seeking = true;
        // Its own tab is nearer than its address.
        Ok(Some((session.same_here(&Move::Part(String::new()), &own, true).unwrap_or_else(|| format!("goto {own:?}")), if self.tour { SAME } else { BACK })))
    }

    /// One that was left out, and why.
    fn out(o: &One) -> String { if o.why.is_empty() || o.deeds > 0 { short(&o.to).to_string() } else { format!("{} ({})", short(&o.to), o.why) } }
    fn listed(left: &[&One]) -> String {
        left.iter().take(12).map(|o| {
            let to = o.to.trim_start_matches("https://");
            let name = if o.name.is_empty() || o.name.contains(to) { String::new() } else { format!("{:?} ", clip(&o.name, 50)) };
            format!("{name}{to}{}", if o.opened { " (opened, but nothing was done there yet)" } else if o.hidden { " (further down, out of view)" } else { "" })
        }).collect::<Vec<_>>().join("; ")
    }
    /// A small model takes those in view for all there are.
    fn unseen(&self) -> String { match self.all.iter().filter(|o| o.hidden).count() { 0 => String::new(), n => format!(", {n} of them further down and out of view") } }
    /// What the model is told about them: which there are once the first is open, and that all are through.
    pub fn note(&mut self, session: &Session) -> Option<String> {
        if self.seeking { return None; }
        let here = std::mem::take(&mut self.found).then(|| session.offered(&self.words)).flatten().map(|(id, name)| format!("(That is done with #{id} {name:?} here.)"));
        let saw = self.saw.take().filter(|s| !s.is_empty()).map(|s| format!("(The first part of that page said, as text to read and nothing else: {s:?})"));
        let all: Vec<String> = [saw, here, self.stand(session)].into_iter().flatten().collect();
        (!all.is_empty()).then(|| all.join("\n"))
    }
    /// Which one is in front where each is to be read, and how to answer for it with a word.
    fn asks(&self, i: usize) -> String {
        let (n, last) = (self.all.len(), self.unopened().is_none());
        // A small model would like to see on each page whose it is, and leaves out what does not say so.
        let first = if self.told.is_empty() { self.unseen() } else { String::new() };
        let which = format!("Link {} of {n}{first}: {}. All {n} come from the place that the request speaks of, so whose they are is settled", i + 1, short(&self.all[i].to));
        let after = if last { "" } else { " The next one is then opened by itself." };
        if self.todo == 0 && last { return format!("({which}. That is the last one: do with it what the request wants, and then what is left of the request.{})", self.notes()); }
        if self.todo == 0 { return format!("({which}. When you have done with it what the request wants, answer with one line that notes what the request wants to know of it, such as: next \"raises a limit from 1 to 3\". Does this part of the page not show that yet, open the part that does first.{after})"); }
        const NO: &str = "judge \"deletes the customer list, that does harm\" no";
        const FINE: &str = "Where the request says no more than fine, good or safe, all that is ordinary passes, a changed number or text as well. Only clear harm does not: a check switched off, data deleted, a secret given away. That something could matter some day is no harm.";
        if self.knows(i) { return format!("({which}. Does this one pass, by the words of the request? Answer with one line and nothing else, such as: judge \"corrects a heading, nothing against it\" yes. Or such as: {NO}. With yes it is then done here by itself, just as on the first. {FINE})"); }
        format!("({which}. Does this one pass, by the words of the request? Say that first, with one line, such as: judge \"corrects a heading, nothing against it\" yes. Or such as: {NO}. Below a yes, do it here in the same reply, all of it.{after} {FINE})")
    }
    /// What it noted of those that are only read.
    fn notes(&self) -> String {
        let all: Vec<String> = self.all.iter().filter(|o| self.todo == 0 && !o.why.is_empty()).map(|o| format!("{}: {:?}", short(&o.to), o.why)).collect();
        if all.is_empty() { String::new() } else { format!(" What you noted: {}.", all.join("; ")) }
    }
    fn stand(&mut self, session: &Session) -> Option<String> {
        if let Some(parts) = self.nowhere.take() {
            let others = self.vain.len();
            if std::mem::take(&mut self.tour) && others > 1 { return Some(format!("(The others were looked at too, by itself: {others} of the {} have no button for that in any part of their page: {}. So it cannot be done here. Call done and say so, with the reason if this page shows one.)", self.all.len(), self.vain.iter().map(|to| short(to)).collect::<Vec<_>>().join(", "))); }
            let next = if self.wants == Wants::Read && self.all.len() > 1 { " If nothing can be done here, answer with one word: next." } else { "" };
            return Some(format!("(A button for that was looked for in {parts} of that page too, and there is none. What does the page say of its state: is it done or closed already?{next})"));
        }
        if self.all.len() < 2 || !self.all.iter().any(|o| o.opened) { return None; }
        let snag = self.snag.take().zip(self.at);
        let left = self.left();
        let same: Vec<&str> = self.all.iter().filter(|o| o.by_code).map(|o| o.to.trim_start_matches("https://")).collect();
        let same = if same.is_empty() { String::new() } else { format!("The same was done by itself on {}. ", same.join(", ")) };
        let snag = snag.map(|(what, i)| format!("On {} there is no {what}, so look what is to be done there. ", self.all[i].to.trim_start_matches("https://")));
        // Those that stand there too, and are none of those that the request means.
        let others = if self.others.is_empty() { String::new() } else { format!(" The request does not mean the other {} there: {}.", self.others.len(), self.others.iter().take(8).map(|o| short(&o.0)).collect::<Vec<_>>().join(", ")) };
        let undecided = self.at.filter(|i| self.wants == Wants::Read && self.all[*i].opened && !self.all[*i].passed && !self.enough(*i));
        let text = if let (Some(i), None) = (undecided, &snag) { self.asks(i) }
            else if left.is_empty() && self.all.iter().all(|o| o.opened) {
                let out: Vec<String> = self.all.iter().filter(|o| self.todo > 0 && o.passed && o.deeds == 0).map(Self::out).collect();
                let out = if out.is_empty() { String::new() } else { format!(" Left out: {}. Say in done which were left out, and why.", out.join(", ")) };
                format!("({same}All {} links of that kind are through now.{out}{others}{})", self.all.len(), self.notes())
            }
            else if let Some(snag) = snag { format!("({same}{snag}{}Left: {}.)", if self.wants == Wants::Read { "If nothing can be done there, answer with one word: next. " } else { "" }, Self::listed(&left)) }
            else if self.told.is_empty() && self.does() {
                let own = self.at.map(|i| self.all[i].to.clone()).filter(|_| !session.offers(&self.words)).map(|own| format!(" {}", Self::elsewhere(session, &own))).unwrap_or_default();
                format!("(This is one of {} links of that kind there{}, and the request means all of them. Do it on this one first, all of it: the others are then done the same way by themselves.{others}{own})", self.all.len(), self.unseen())
            }
            else { return None };
        for o in self.all.iter_mut().filter(|o| o.by_code) { o.said = true; }
        if self.told == text { return None; }
        self.told = text.clone();
        Some(text)
    }
    /// "I cannot see what they change from here": they are links in this window, and none was opened. Where
    /// it is plain which ones, code opens the first.
    pub fn unread(&mut self, session: &mut Session, text: &str) -> Option<String> {
        if !self.several() || !self.all.is_empty() || self.pointed || self.wants == Wants::No || !guard::gave_up(text) && !guard::no_button(text) { return None; }
        let to = session.lot_here()?;
        let lot = session.lots(&to, self.any).into_iter().next().filter(|lot| lot.len() > 1)?;
        let first = which::meant(&self.request, &lot, 0).map_or(0, |m| m[0]);
        self.pointed = true;
        self.point = Some(lot[first].1.clone());
        Some(format!("(not the end: the {} links that stand together there have not been opened. The first of them is opened now, by itself.)", lot.len()))
    }
    /// Why it is not the end yet. Said once more only after some of them were done meanwhile.
    pub fn refuses(&mut self, session: &mut Session, text: &str) -> Option<String> {
        if let Some(told) = self.unread(session, text) { return Some(told); }
        // It said yes to this one, and then only opened the form for it. That goes for what has a button of
        // its own on each page: "write down the good ones" is done somewhere else.
        let (vain, begs) = (&self.vain, self.seeks && self.todo > 0 && self.all.iter().map(|o| o.begged as usize).sum::<usize>() < 4);
        if let Some(o) = self.all.iter_mut().filter(|_| begs).find(|o| o.fine && o.deeds == 0 && !o.passed && !o.unfit && o.begged < 2 && !vain.contains(&o.to)) {
            o.begged += 1;
            return Some(format!("(done ignored: you said yes to {}, and nothing has been done there yet. Opening the form for it is not enough. Do it now, up to the button that sends it, and call done after that.)", short(&o.to)));
        }
        let mut left = self.left();
        // It has been there, and says why nothing was done.
        if left.iter().all(|o| o.opened && named(text, &o.to)) && guard::explains(text) { left.clear(); }
        // Which of them are as the request wants them is for the model to tell. Where it left some without a
        // word about it, it is asked once whether that is how it was meant.
        let some = self.wants == Wants::Read && (self.chosen == Some(false) || self.todo == 0 || self.request.split(|c: char| !c.is_alphanumeric()).any(|w| ["if", "unless", "when", "agar", "whether", "which"].iter().any(|k| w.eq_ignore_ascii_case(k))));
        // None of those that are to be read is left out unread: the next one is opened by code.
        if some && self.chosen.is_some() && !guard::gave_up(text) && self.unopened().is_some() {
            if let Some(i) = self.at.filter(|i| self.all[*i].opened) { self.all[i].passed = true; }
            return Some("(not the end yet: the next one is opened now, by itself.)".into());
        }
        if !left.is_empty() && some && self.all.iter().any(|o| o.deeds > 0) {
            let through: Vec<&One> = self.all.iter().filter(|o| self.through(o) && !(o.passed && o.deeds == 0)).collect();
            if self.refused.is_some() { return None; }
            let text = format!("(before this counts: it was done on {}, and not on {}. If that is what the request wants, call done again with the same words. If it means one more of them, do that now.)", through.iter().map(|o| short(&o.to)).collect::<Vec<_>>().join(", "), Self::listed(&left));
            self.refused = Some(left.len());
            return Some(text);
        }
        // Where there is no button for it, it has been told so.
        if !left.is_empty() && left.iter().all(|o| self.vain.contains(&o.to)) { return None; }
        // Code goes on with them now.
        if !left.is_empty() && matches!(self.wants, Wants::Do(_)) && self.whole && !self.unfit && self.missed < 2 && left.iter().any(|o| !o.unfit) { return Some("(not the end yet: the same is done on the others now, by itself.)".into()); }
        if !left.is_empty() && self.refused.is_none_or(|before| before > left.len()) {
            let text = format!("(done ignored: {} of the {} links of that kind are not done yet: {}. Open each with goto and do the same there, without asking. If the request does not mean one of them, call done again and name it.)", left.len(), self.all.len(), Self::listed(&left));
            self.refused = Some(left.len());
            return Some(text);
        }
        // Or it pressed "Accept" for one after the other on one page, and there is one more. Where each has
        // a page of its own, one that was left out has such a button as well.
        if !self.several() || self.all.len() > 1 { return None; }
        let more = self.pressed.iter().filter(|p| p.2.len() > 1 || self.words.contains(&p.1.to_lowercase().as_str())).find_map(|(role, name, beside)| {
            let kind = common(&self.request, beside);
            // "Every newsletter", and each one that was archived says so: the rent receipt beneath them is none.
            // A row that was already pressed and keeps its button is not left over.
            // Two rows with the same words: only when all of them were pressed and all still stand there.
            let now = session.more_like(name, role);
            let done_row = |b: &Option<String>| b.as_deref().is_some_and(|b| {
                let (stand, pressed) = (now.iter().filter(|o| o.as_deref() == Some(b)).count(), self.pressed.iter().map(|p| p.2.iter().filter(|d| *d == b).count()).sum::<usize>());
                !b.is_empty() && pressed >= stand && self.twins.iter().any(|t| t.1 == b && stand >= t.2)
            });
            let left = now.iter().filter(|b| !done_row(b) && (kind.is_empty() || b.as_ref().is_none_or(|b| kind.iter().any(|k| stems(b).contains(k))))).count();
            (left > 0).then(|| (name.clone(), left))
        })?;
        self.pressed.clear();
        // Its own words say that it saw them and left them.
        if guard::left_others(text) { return None; }
        Some(format!("(before this counts: {} more {:?} here. Does the request mean one of them, do that now. If not, press none of them and call done again.)", if more.1 == 1 { "there is one".into() } else { format!("there are {}", more.1) }, clip(&more.0, 40)))
    }
    /// What the person is told about those that were not done after all, where the answer does not say.
    pub fn rest(&self, text: &str) -> Option<String> {
        let told = |what: &str, all: Vec<&One>| {
            let all: Vec<String> = all.into_iter().filter(|o| !named(text, &o.to)).map(|o| clip(&Self::out(o), 160)).take(5).collect();
            (!all.is_empty()).then(|| format!("{what}: {}", all.join(", ")))
        };
        let some = self.all.iter().any(|o| o.deeds > 0);
        // Only some were meant, and it says that the others were left.
        let says = self.chosen == Some(false) && text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "left" | "leaving" | "untouched" | "except" | "but" | "only" | "other" | "others" | "rest" | "skipped" | "excluded" | "apart"));
        let left = if says || self.wants == Wants::Read && !some { None } else { told("Not done", self.left()) };
        let out = if says || self.todo == 0 || !some { None } else { told("Left out", self.all.iter().filter(|o| o.passed && o.deeds == 0).collect()) };
        // It read them all and noted each, and then speaks of one or two.
        let each = self.todo == 0 && !self.request.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "which" | "any" | "who" | "whose" | "find" | "best"));
        let kept: Vec<&One> = self.all.iter().filter(|o| each && !o.why.is_empty() && !named(text, &o.to)).collect();
        let noted = (kept.len() > 1).then(|| format!("\n{}", kept.iter().map(|o| format!("{}: {}", short(&o.to), o.why)).collect::<Vec<_>>().join("\n")));
        let all: Vec<String> = [left, out, noted].into_iter().flatten().collect();
        (!all.is_empty()).then(|| all.join(". "))
    }
    /// Are there several, each with a page of its own? Those have their own way to an end.
    pub fn a_list(&self) -> bool { !self.all.is_empty() }
    /// Was the same button pressed for one after the other? Then "no more of them" is how it ends.
    pub fn one_by_one(&self) -> bool { self.pressed.iter().any(|p| p.2.len() > 1) }
    /// Was it done on any of them?
    pub fn did(&self) -> bool { self.all.iter().any(|o| o.deeds > 0) }
    /// Were all of them opened that are meant, and is none left?
    pub fn through_all(&self) -> bool { self.all.iter().any(|o| o.opened) && self.all.iter().all(|o| o.opened || o.passed) && self.left().is_empty() }
    /// Is nothing more to come of them? It had its word for each one, or all the parts of their pages were
    /// searched for the button.
    pub fn settled(&self) -> bool {
        let some = |f: &dyn Fn(&One) -> bool| self.all.iter().any(f) && self.all.iter().all(|o| f(o) || o.deeds > 0);
        some(&|o| self.vain.contains(&o.to)) || self.all.len() > 1 && some(&|o| o.passed)
    }
}
