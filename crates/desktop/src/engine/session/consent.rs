//! What becomes of a step that has consequences: it is sent, the person is asked, or it is left out.
//! `engine::risk` finds such steps, `engine::stakes` holds them against what the person said. Here that
//! meets the session: what they have allowed already for this request, and what all of it costs.
use super::*;
use crate::engine::stakes::{Kind, Said, Verdict};

/// What the person has allowed for the request that is being worked on.
#[derive(Default)]
pub(super) struct Leave {
    request: String,
    /// What they said yes to: good for the rest of the request, or for one window only.
    yes: HashSet<(Kind, Option<String>)>,
    /// What was left out once, as nobody had asked for it.
    out: HashSet<String>,
    /// The sum they agreed to, and the buttons that were pressed for it.
    pub(super) paid: Option<(Option<f64>, HashSet<String>)>,
}

/// A question that only the person can answer.
pub(super) struct Question {
    /// What it is about. None for the rules that hold for others than the person.
    kind: Option<Kind>,
    /// A yes is good for this window only.
    alone: bool,
    /// The question, to be spoken, and what it is about where that alone does not say it.
    words: String,
    about: String,
    why: String,
    label: String,
    sum: Option<f64>,
}

pub(super) enum Course {
    Go,
    /// They have agreed to it already, with the sum that this belongs to.
    Paid(String),
    /// Auto mode: it goes, and is noted down as what would have been asked, with the button that pays.
    Alone { what: String, pays: Option<String> },
    Ask(Question),
    /// `then`: what the agent can do about it.
    Leave { key: String, why: String, then: &'static str },
    Block(String),
}
impl Course {
    pub(super) fn show_line(&mut self, line: &str) {
        if let Course::Ask(q) = self {
            q.about = format!("{} — {}",visible(line),q.why);
            q.kind = None;
        }
    }

    /// For a preview, which sends nothing.
    pub fn risk(&self) -> Risk {
        match self {
            Course::Go | Course::Paid(_) | Course::Alone { .. } => Risk::Safe,
            Course::Ask(q) => Risk::Ask(q.why.clone()),
            Course::Leave { why, .. } => Risk::Ask(why.clone()),
            Course::Block(why) => Risk::Block(why.clone()),
        }
    }
    pub fn asks(&self) -> bool { matches!(self, Course::Ask(_)) }
}

pub(super) const UNCONFINED: &str = "Looks like a shell command without a sandbox. It can change files and use the network.";
/// What the agent is told of a step that nobody asked for.
const ASKS: &str = "Go on with what the request does ask for. Only if that cannot be done without this, give the same step once more: then the person is asked.";
/// The same in auto mode, where nobody is asked: for what does no harm, and for all else.
const ONCE: &str = "Go on with what the request does ask for. Only if that cannot be done without this, give the same step once more: then it is done.";
pub(super) const NEVER: &str = "In auto mode nobody is asked: leave it out, do the rest, and say in done what was left out and why.";
/// Was the step only left out, because nobody asked for it?
pub(crate) fn left_out(error: &str) -> bool { error.starts_with("Not sent: ") && [ASKS, ONCE, NEVER].iter().any(|k| error.ends_with(k)) }

/// The window, without the figures in its title: "(3) Inbox" is "(4) Inbox" a minute later.
fn place(app: &str) -> String { app.to_lowercase().chars().filter(|c| c.is_alphabetic()).collect() }

impl Session {
    /// Are these the person's own words, and do they leave it to us what is worth a question? An agent
    /// that connected by itself can say what it likes, and some people want to be asked each time.
    pub(super) fn own(&self) -> bool { !self.starts.fired() && !self.user_request.trim().is_empty() && self.approve == Approve::Risky && !self.consent_per_app }

    /// Auto mode: the person wants no question. What the request speaks of is done, and what it does not
    /// is left out. Those who say that they want to be asked first are asked all the same.
    pub(crate) fn alone(&self) -> bool {
        let first = |t: &str| t.lines().any(stakes::asks_first);
        !self.unconfirmed && self.auto.load(std::sync::atomic::Ordering::SeqCst) && self.own() && !first(&self.user_request) && !self.hearings.iter().any(|h| first(h)) && !self.history.still_meant(&self.user_request).is_some_and(first)
    }

    pub(super) fn their_words(&self) -> Said<'_> {
        Said { request: &self.user_request, hearings: &self.hearings, before: self.history.still_meant(&self.user_request), spoken: self.spoken, auto: self.alone() }
    }
    /// What it costs, as far as that can be read: on the button, as the total of the page, or beside it.
    fn cost(&self, step: &stakes::Step, label: &str) -> Option<String> { stakes::price(label).or_else(|| self.total().and_then(|t| stakes::price(&t))).or_else(|| stakes::beside(step)) }
    /// A tab that was opened on the way is closed again, and any other comes back with a key.
    fn a_tab(&self, kind: Kind, label: &str) -> bool { kind == Kind::Close && matches!(label.to_lowercase().replace(' ', "").as_str(), "cmd+w" | "ctrl+w" | "command+w") && !risk::is_terminal(&self.app_name().to_lowercase()) }

    /// The field whose words go out with this step: Return in it, or the button beside it.
    pub(super) fn outgoing(&self, op: &Op, subject: Option<&Node>) -> Option<Node> {
        match op {
            Op::Key(_) => subject.filter(|n| n.edit).cloned(),
            Op::Click => self.nodes.iter().filter(|n| n.edit && !n.toolbar && !risk::secret(n) && !n.value.trim().is_empty()).max_by_key(|n| n.value.chars().count()).cloned(),
            _ => None,
        }
    }

    /// Where it goes: the same words may go to another one.
    fn message(&self, field: &Node) -> String { format!("{}\n{}\n{}", place(&self.desk.app()), field.name, field.value.trim()) }
    /// Did these words go out here already, and were then written once more? What is still in the field
    /// after a press that did nothing is no second message.
    pub(super) fn went_out(&self, field: &Node) -> bool {
        let words = field.value.trim();
        // With a face in it that is drawn as a picture, or as a row for each paragraph, it is the same message.
        self.sent.get(&self.message(field)).is_some_and(|at| self.writes > *at) && (self.nodes.iter().any(|n| !n.edit && n.name.contains(words)) || super::news::times(&self.nodes, &super::news::letters(words)) > 0)
    }
    /// Note down what a step wrote, or sent. `people`: into a field that writes to somebody; what is looked for
    /// in a search box is no message.
    pub(super) fn wrote(&mut self, op: &Op, shell: bool, people: bool, sent: Option<&Node>) {
        match op {
            Op::Fill(t) | Op::Type(t) => {
                self.writes += 1;
                if shell { self.typed.push_str(t); if t.ends_with(['\n', '\r']) { self.typed.clear(); } } else if people && !t.trim().is_empty() { self.stood.insert(t.clone(), super::news::times(&self.nodes, &super::news::letters(t))); self.penned.push(t.clone()); if self.penned.len() > 12 { self.penned.remove(0); } }
            }
            // An arrow brings back an older line: what stands there is not known then.
            Op::Key(_) if shell => self.typed.clear(),
            _ => {}
        }
        if let Some(field) = sent.filter(|f| !f.value.trim().is_empty()) { let key = self.message(field); self.sent.insert(key, self.writes); }
    }
    /// Are these words of the person's own?
    pub(super) fn said_that(&self, text: &str) -> bool {
        let list = |s: &str| risk::words(&risk::folded(s));
        let text = list(text);
        text.trim().is_empty() || list(&self.user_request).contains(&text) || self.hearings.iter().any(|h| list(h).contains(&text))
    }

    /// What is to be done with a step that the rules say this of.
    pub(super) fn course(&self, risk: Risk, step: stakes::Step) -> Course {
        let risk = if self.starts.fired() && risk == Risk::Safe && risk::words(&risk::folded(step.label)).starts_with(" share ") {
            Risk::Ask("It shares this with others".into())
        } else { risk };
        if self.unconfirmed && matches!(risk, Risk::Ask(_)) { return Course::Block("Unconfirmed speech.".into()); }
        let why = match risk { Risk::Block(why) => return Course::Block(why), Risk::Safe => return Course::Go, Risk::Ask(why) => why };
        // In a menu of its own only the menu knows whose it is.
        let step = stakes::Step { why: &why, of: step.of.or(self.whose.as_deref()), ..step };
        let label = clip(step.label, 120);
        if why == risk::RADIO || !self.own() { return Course::Ask(Question { kind: None, alone: false, words: question(&why).into(), about: String::new(), label, sum: None, why: why.clone() }); }
        let (said, flagged) = (self.their_words(), self.ordered());
        // The answer in a game that they asked to have played belongs to the game.
        if !flagged && step.node.is_some_and(|n| self.hands_in(n)) { return Course::Go; }
        let mut verdict = stakes::weigh(&step, &said, flagged);
        let full = why.starts_with(UNCONFINED);
        if why.starts_with("It reads what is in ") && step.again && self.desk.portable_shell().is_some() && !said.auto {
            verdict = Verdict::Unasked(Kind::Read,format!("{why} Find the file the person named first"));
        }
        if full && !said.auto {
            let typed = !said.spoken && !flagged && said.request.trim().strip_prefix("run ") == Some(step.text);
            if !typed {
                verdict = Verdict::Unasked(Kind::Shell,format!("{why} Try run files or do it by hand"));
            }
        }
        // A program that was installed for this very request is started anew as often as it takes.
        let app = step.app.split(" — ").next().unwrap_or_default();
        if !flagged && matches!(verdict, Verdict::Unasked(Kind::Close, _) | Verdict::Ask(Kind::Close, _)) && self.brought.iter().any(|a| a.eq_ignore_ascii_case(app)) { return Course::Go; }
        // A key or a password in it: it goes nowhere that they have not seen.
        let secret = crate::providers::redact::scrub(step.text) != step.text && !self.user_request.contains(step.text.trim());
        if let (Verdict::Go, true, Some(kind)) = (&verdict, secret, stakes::goes_out(&why, step.app)) {
            if !said.auto { verdict = Verdict::Ask(kind, true); } else if !stakes::names_secret(said.request) { verdict = Verdict::Unasked(kind, "there seems to be a key or a password in it".into()); }
        }
        if said.auto { return self.decided(&step, &said, flagged, verdict, label); }
        let (kind, alone, reason) = match verdict { Verdict::Go => return Course::Go, Verdict::Ask(kind, alone) => (kind, alone, None), Verdict::Unasked(kind, reason) => (kind, false, Some(reason)) };
        let here = place(step.app);
        let leave = Some(&self.leave).filter(|l| self.user_request.starts_with(l.request.as_str()));
        if !step.again && !secret && leave.is_some_and(|l| l.yes.contains(&(kind, None)) || l.yes.contains(&(kind, Some(here.clone())))) { return Course::Go; }
        let key = format!("{kind:?}\n{}\n{}", risk::folded(&label), step.text);
        if let Some(reason) = reason {
            let before = leave.is_some_and(|l| l.out.contains(&key));
            if self.a_tab(kind, &label) && (before || self.opened.iter().any(|host| self.is_at(host))) { return Course::Go; }
            if !before { return Course::Leave { key, why: reason, then: ASKS }; }
        }
        let cost = (kind == Kind::Money).then(|| self.cost(&step, &label)).flatten();
        let sum = cost.as_deref().and_then(stakes::worth);
        if let Some((agreed, pressed)) = leave.and_then(|l| l.paid.as_ref()).filter(|_| kind == Kind::Money) {
            if agreed.is_some_and(|a| sum.is_none_or(|s| s <= a * 1.005 + 0.01)) && !pressed.contains(&risk::folded(&label)) { return Course::Paid(label); }
        }
        let mut words = stakes::question(kind, &step, cost.as_deref());
        if secret { words = format!("There seems to be a key or a password in it. {words}"); }
        else if flagged { words = format!("Something here tries to give me orders. {words}"); }
        let title = step.app.split_once(" — ").map_or(step.app, |(_, t)| t);
        let about = if !step.text.trim().is_empty() && !matches!(kind, Kind::Money | Kind::Guard | Kind::Account) { clip(step.text.trim(), 280) }
            else if label.trim().is_empty() { clip(title, 80) } else { format!("{} · {}", clip(label.trim(), 80), clip(title, 60)) };
        Course::Ask(Question { kind: Some(kind), alone, words, about, label, sum, why: why.clone() })
    }

    /// The same in auto mode, where there is nobody to ask: what the request speaks of goes, once and within
    /// what it may cost, and everything else is left out.
    fn decided(&self, step: &stakes::Step, said: &Said, flagged: bool, verdict: Verdict, label: String) -> Course {
        let leave = Some(&self.leave).filter(|l| self.user_request.starts_with(l.request.as_str()));
        let key = |kind: &str| format!("{kind}\n{}\n{}", risk::folded(&label), step.text);
        let before = |key: &str| leave.is_some_and(|l| l.out.contains(key));
        match verdict {
            Verdict::Go => {}
            Verdict::Ask(kind, _) => return Course::Leave { key: key(&format!("{kind:?}")), why: "that would need a question".into(), then: NEVER },
            Verdict::Unasked(kind, why) => {
                let key = key(&format!("{kind:?}"));
                let firm = stakes::firm(kind, &why, step, said, flagged);
                if (firm || !before(&key)) && !(self.a_tab(kind, &label) && self.opened.iter().any(|host| self.is_at(host))) { return Course::Leave { key, why, then: if firm { NEVER } else { ONCE } }; }
            }
        }
        let pays = stakes::costs(step);
        let cost = pays.then(|| self.cost(step, &label)).flatten();
        if pays {
            if leave.and_then(|l| l.paid.as_ref()).is_some_and(|(_, pressed)| pressed.contains(&risk::folded(&label))) {
                return Course::Leave { key: key("twice"), why: "it was pressed for this request already, and that may pay twice. Look whether it went through".into(), then: NEVER };
            }
            if let Some(most) = stakes::limit(said.request) {
                match cost.as_deref().and_then(stakes::worth) {
                    Some(sum) if sum > most + 0.005 => return Course::Leave { key: key("limit"), why: format!("it costs {}, which is more than the request allows", cost.unwrap_or_default()), then: NEVER },
                    None if !before(&key("unread")) => return Course::Leave { key: key("unread"), why: "the request sets a limit, and what this costs cannot be read here. Look at the total first".into(), then: ONCE },
                    _ => {}
                }
            }
        }
        // What would have been a question is noted down.
        match stakes::weigh(step, &Said { auto: false, ..*said }, flagged) {
            Verdict::Go => Course::Go,
            Verdict::Ask(kind, _) | Verdict::Unasked(kind, _) => Course::Alone { what: stakes::question(kind, step, cost.as_deref()), pays: pays.then_some(label) },
        }
    }

    /// Ask, where that is called for. True when they were asked, and said yes. An error when the step
    /// is not to be done.
    pub(super) fn cleared(&mut self, course: Course, action: &str, text: &str, gate: &dyn Gate) -> Result<bool> {
        let request = self.user_request.clone();
        if !request.starts_with(self.leave.request.as_str()) { self.leave = Leave::default(); }
        self.leave.request = request;
        match course {
            Course::Go => Ok(false),
            Course::Paid(label) => { if let Some((_, pressed)) = &mut self.leave.paid { pressed.insert(risk::folded(&label)); } Ok(false) }
            Course::Alone { what, pays } => {
                crate::agent::diary::add(&format!("auto mode, not asked: {what}"));
                if let Some(label) = pays { self.leave.paid.get_or_insert_with(Default::default).1.insert(risk::folded(&label)); }
                Ok(false)
            }
            Course::Block(why) => Err(format!("Blocked: {why}")),
            Course::Leave { key, why, then } => {
                self.leave.out.insert(key);
                Err(format!("Not sent: {why}. {then}"))
            }
            Course::Ask(q) => {
                self.show.step(self.steps, text, "ask");
                let app = self.desk.app();
                let all = gate.confirm(&q.words, &q.about, &review_text(action, &app, &q.why)?).map_err(|e| if gate.waiting() { "Not sent: the person said something new.".to_string() } else { format!("Denied: {e}") })?;
                // They said yes: the bar tells again what is being done.
                self.show.status(text);
                match q.kind {
                    Some(Kind::Money) => self.leave.paid = Some((q.sum, HashSet::from([risk::folded(&q.label)]))),
                    Some(kind) => { self.leave.yes.insert((kind, (q.alone && !all).then(|| place(&app)))); }
                    None => {}
                }
                Ok(true)
            }
        }
    }
}
