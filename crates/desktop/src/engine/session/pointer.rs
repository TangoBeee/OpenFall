use super::*;
use crate::capture::{news::{apart, news, Spot}, shot::Rgb};
use std::sync::Arc;

/// What showed after a press.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Came {
    #[default]
    Nothing,
    /// Only what was pressed looks different: it was chosen, or just lit up.
    Itself,
    More,
}
/// Is it all as it was, but for the focus, which went away from something and to nothing else? A click beside a
/// button does that. It is not what anybody clicks for.
fn lost_focus(was: &[Node], now: &[Node]) -> bool {
    let on = |v: &[Node]| v.iter().filter(|n| n.focused).map(|n| n.key.clone()).collect::<Vec<_>>();
    let (a, b) = (on(was), on(now));
    let bare = |v: &[Node]| v.iter().cloned().map(|mut n| { n.focused = false; n }).collect::<Vec<_>>();
    b.len() < a.len() && b.iter().all(|k| a.contains(k)) && same(&bare(was), &bare(now))
}

/// How it all looked right before a press, and what stirred there without one, if that is known. `ours`: it is
/// pressed with Openfall's own mouse. `quick`: what is pressed is drawn by the app, which answers at once.
struct Before { shot: Shot, nodes: Vec<Node>, astir: Option<Vec<Spot>>, ours: bool, quick: bool }

pub(super) fn around([l,t,w,h]: [f64;4], target: Option<[f64;4]>) -> Option<(Point,f64)> {
    let [x,y,a,b] = target?;
    let at = ((x+a/2.-l)/w,(y+b/2.-t)/h);
    if !(0.0..=1.).contains(&at.0) || !(0.0..=1.).contains(&at.1) { return None; }
    Some((at,(a.max(b)/2. + 96.)/w))
}

/// Looks at the window again and again after a press, until it is clear what came of it.
pub(super) struct Eye { canvas: bool, area: Option<[f64;4]>, was: Option<Arc<Rgb>>, astir: Option<Vec<Spot>>, own: Option<[f64; 4]>, had: Option<[f64; 4]>, last: Option<Arc<Rgb>> }
impl Eye {
    /// `own`: what is pressed, on the screen. What had the focus before looks different without it: that says
    /// nothing about the press, so the place of that is left out.
    pub(super) fn new(shot: &Shot, nodes: &[Node], own: Option<[f64; 4]>, astir: Option<Vec<Spot>>) -> Eye {
        let ([left, top, w, h], was) = (shot.rect, shot.whole.clone());
        let (sx, sy) = was.as_ref().map_or((1., 1.), |p| (p.w as f64 / w, p.h as f64 / h));
        // With its edge, which often changes too.
        let part = |[x, y, w, h]: [f64; 4], edge: f64| [(x - left - edge) * sx, (y - top - edge) * sy, (x - left + w + edge) * sx, (y - top + h + edge) * sy];
        let pressed = |r: &[f64; 4]| own.is_some_and(|[x, y, w, h]| (r[0]..=r[0] + r[2]).contains(&(x + w / 2.)) && (r[1]..=r[1] + r[3]).contains(&(y + h / 2.)));
        let had = nodes.iter().filter(|n| n.focused).filter_map(|n| n.rect).find(|r| r[2] < 420. && r[3] < 130. && !pressed(r));
        Eye { canvas: nodes.iter().any(|n| matches!(n.role.as_str(), "canvas" | "image" | "graphic") && n.rect.is_some()), area: around(shot.rect,own).and_then(|_| own.map(|r| part(r,96.))), was, astir, own: own.map(|r| part(r, 5.)), had: had.map(|r| part(r, 8.)), last: None }
    }
    /// Does something look different now beside what was pressed, and does that itself? None where the two
    /// pictures cannot be compared. `end`: this is the last look.
    pub(super) fn look(&mut self, now: &Shot, end: bool) -> Option<(bool, bool)> {
        let (was, now) = self.was.as_ref().zip(now.whole.as_ref())?;
        let (own, had) = (self.own, self.had);
        let all = apart(news(was, now)?, self.astir.as_deref().unwrap_or_default());
        // A cursor that comes where one clicked is what a click on a field does.
        let row = |s: &Spot| own.is_some_and(|o| s.at[1] as f64 <= o[3] && s.at[3] as f64 >= o[1]);
        let (near, far): (Vec<Spot>, Vec<Spot>) = all.into_iter().filter(|s| (!s.caret() || row(s)) && !had.is_some_and(|h| s.within(h)))
            .partition(|s| !s.caret() && own.is_some_and(|o| s.within(o)));
        // Something moves here by itself, or it is not known whether it does: then only what holds still counts.
        let moves = self.astir.as_ref().map(|a| !a.is_empty());
        // A tiny mark elsewhere (a tick or a cut on a canvas) counts only if it stays put.
        let local = |s: &Spot| self.area.is_none_or(|[l,t,r,b]| s.at[0] as f64 <= r && s.at[1] as f64 <= b && s.at[2] as f64 >= l && s.at[3] as f64 >= t);
        let nearby = far.iter().any(local);
        let small = self.canvas || far.iter().map(|s| s.pixels).sum::<usize>() <= was.w * was.h * 3 / 1000;
        let other = nearby && (moves == Some(false) || end && moves.is_none()) ||
            (nearby || small && !far.is_empty()) && self.last.replace(now.clone()).and_then(|l| news(&l, now))
                .is_some_and(|stirs| apart(far, &stirs).iter().any(|s| local(s) || small));
        Some((other, !near.is_empty()))
    }
    /// Something moved there before the press already, or something else had the focus: then a rough look at the
    /// whole would take that for an effect.
    fn exact(&self) -> bool { self.was.is_some() && (self.had.is_some() || self.astir.as_ref().is_some_and(|a| !a.is_empty())) }
}
/// What stirred between these two pictures, by itself.
pub(super) fn stirs(a: &Shot, b: &Shot) -> Option<Vec<Spot>> { news(a.whole.as_ref()?, b.whole.as_ref()?) }

impl Session {
    /// A screenshot taken for the model, to send with its next turn.
    pub fn take_image(&mut self) -> Option<Shot> {
        self.image.take()
    }
    /// Too few controls to work with: the app likely draws its own interface.
    pub fn thin(&self) -> bool {
        // Labels read from the pixels are something to work with: no need to send a picture.
        let seen = self.sight.as_ref().map_or(0, |s| s.seen.len());
        seen < 3 && (self.truncation.empty_web || self.nodes.iter().filter(|n| n.click || n.edit).count() + seen < 3)
    }

    /// The app has nothing of its own to press or to write in, whatever its picture says: it draws
    /// all of itself, as games do.
    pub fn bare(&self) -> bool {
        self.truncation.empty_web || !self.nodes.iter().any(|n| (n.click || n.edit) && !n.toolbar)
    }

    pub(super) fn look(&mut self, gate: &dyn Gate) -> Result<Value> {
        gate.check()?;
        self.show.status("Looking at the window");
        let shot = match self.desk.capture(true) {
            Ok(shot) => shot,
            // No screenshot is not a failed task: the elements are still there.
            Err(e) => return Ok(json!({"verified": true, "screenshot": "unavailable",
                "note": format!("No screenshot ({e}). Work from the elements listed; do not ask to look again.")})),
        };
        if shot.jpeg.is_empty() || shot.size.0 == 0 {
            return Err("The screenshot came back empty.".into());
        }
        self.ocr.clear();
        self.window = Some(shot.rect);
        let size = shot.size;
        self.shot = Some(shot.clone());
        self.image = Some(shot);
        self.looked = Some(Instant::now());
        // Keep ids current for anything the tree does show.
        if let Ok(nodes) = self.read(gate) {
            self.adopt(nodes);
            if self.nodes.iter().any(|n| (n.click || n.edit) && n.name.trim().is_empty()) {
                self.label_controls(&crate::capture::ocr::read_text(self.shot.as_ref().unwrap()));
            }
        }
        Ok(json!({"verified": true, "screenshot": format!("{}x{} pixels, attached. click_at takes x y in these pixels.", size.0, size.1)}))
    }

    /// Wait until the window holds still, 2 s at most. In a game that is not enough: the other
    /// side moves after a pause of its own. So with `reply`, wait for the picture to change once
    /// more and settle. Where nothing ever comes after our own move, stop waiting for it.
    /// A film or a game that goes on by itself never holds still: that is found out once, and from
    /// then on two looks tell it.
    pub(crate) fn hold_still(&mut self, reply: bool, gate: &dyn Gate) -> Result<()> {
        let begun = Instant::now();
        let Ok(mut last) = self.desk.capture(false) else { return Ok(()) };
        let patience = Duration::from_millis(if !reply { 0 } else if self.no_reply >= 2 { 700 } else { 2000 });
        let (app, mut still, mut moving, mut answered) = (self.app_name(), 0, 0, false);
        while begun.elapsed() < Duration::from_secs(if reply { 6 } else { 2 }) {
            gate.sleep(Duration::from_millis(if still + moving == 0 { 80 } else { 100 }))?;
            let Ok(now) = self.desk.capture(false) else { break };
            let share = last.thumb.diff(&now.thumb, None);
            last = now;
            if share <= 0.002 {
                (still, moving) = (still + 1, 0);
                self.restless.remove(&app);
            } else {
                // Moving again after it stood still: that was not our own move any more.
                answered |= still >= 2;
                (still, moving) = (0, moving + 1);
                // What slides into its place is there within half a second. Sooner than that where the
                // picture has changed before without a hand on it.
                if moving >= if self.restless.contains(&app) { 2 } else if self.drifts && !reply { 3 } else { 5 } {
                    self.restless.insert(app);
                    return Ok(());
                }
            }
            if still >= if answered { 2 } else { 1 } && (answered || begun.elapsed() >= patience) { break; }
        }
        if reply { self.no_reply = if answered { 0 } else { self.no_reply + 1 }; }
        Ok(())
    }

    /// A large part of the window is a picture: a photo, a map, the rows of a film editor. What a button does
    /// there, the list of all elements often does not tell.
    pub(super) fn pictorial(&mut self) -> bool {
        let all = self.desk.bounds().map_or(700_000., |b| b[2] * b[3]);
        self.nodes.iter().any(|n| matches!(n.role.as_str(), "image" | "canvas" | "graphic") && n.rect.is_some_and(|r| r[2] * r[3] * 12. > all))
    }

    /// Openfall works with a mouse of its own. Some apps ignore it, and then the person's
    /// pointer is borrowed for a moment; but only where nothing says this app does react to
    /// ours. Otherwise a click whose effect cannot be seen would be made twice.
    pub(super) fn may_borrow(&self) -> bool {
        self.desk.own_mouse() == Some(false) && !self.reacts.contains(&self.app_name())
    }
    pub(super) fn reacted(&mut self) {
        if self.desk.own_mouse().is_some() { self.reacts.insert(self.app_name()); }
    }
    /// The person allowed one press, and it may have gone out without a sign of it: it is never
    /// repeated by itself. True the first time in this app. Should they allow it again, it goes out
    /// with their pointer at once, which every app takes (see `surely`).
    pub(super) fn unanswered(&mut self) -> bool { self.silent.insert(self.app_name()) }
    pub(super) fn surely(&self, approved: bool) -> bool { approved && self.silent.contains(&self.app_name()) }

    pub(super) fn gesture_verdict(&self, kind: Gesture, source: &Node, dest: Option<&Node>, verdict: Risk) -> Risk {
        if matches!(verdict, Risk::Block(_)) {
            return verdict;
        }
        if let Some(n) = dest {
            let drop = risk::assess(&Op::Click, Some(n), &self.nodes, &self.desk.app(), self.ordered() && !self.own());
            if !matches!(drop, Risk::Safe) {
                return drop;
            }
        }
        match verdict {
            // Another way the request was written down that asks for something else is no permission.
            Risk::Safe => std::iter::once(&self.user_request).chain(self.hearings.iter().filter(|h| risk::commands(h)))
                .map(|said| risk::gesture_risk(kind, &self.desk.app(), &source.name, dest.map_or("", |d| d.name.as_str()), said))
                .find(|r| *r != Risk::Safe).unwrap_or(Risk::Safe),
            other => other,
        }
    }

    // Recheck both screenshot patches before acting on them.
    pub(super) fn point_action(&mut self, (x, y): (u32, u32), kind: Option<Gesture>, to: Option<(u32, u32)>,
                    label: &str, text: &str, gate: &dyn Gate) -> Result<Value> {
        let shot = self.shot.clone().ok_or("Use look first: click_at aims at the last screenshot.")?;
        if let (Some(Gesture::Drag), Some(to)) = (kind, to) { if let Some(done) = self.line_drawn(&shot, (x, y), to, text, gate) { return done; } }
        let (mut gx, mut gy) = shot
            .to_screen(x as f64, y as f64)
            .ok_or_else(|| format!("{x},{y} is outside the last screenshot ({}x{} pixels).", shot.size.0, shot.size.1))?;
        let end = to.map(|(a, b)| shot.to_screen(a as f64, b as f64)
            .ok_or("Drop point outside the screenshot")).transpose()?;
        let window = self.window.unwrap_or(shot.rect);
        let fraction = |(a,b): Point| ((a-window[0])/window[2], (b-window[1])/window[3]);
        let drop_at = end.map(fraction);
        let mut at = if window == shot.rect { shot.fraction(x as f64, y as f64) } else { fraction((gx, gy)) };
        let app_before = self.desk.app();
        let before = self.read(gate).unwrap_or_default();
        self.adopt(before.clone());
        // The model points a little beside what it names: a hand goes to the thing itself.
        if let Some(p) = kind.is_none().then(|| self.beside_it((gx, gy), label)).flatten() {
            ((gx, gy), at) = (p, fraction(p));
        }
        // How far what was aimed at has moved since the screenshot: a list may have got one more row.
        let moved_by = |s: &mut Self| -> Result<(Shot, Point)> {
            let now = s.desk.capture(false)?;
            if now.rect.iter().zip(window.iter()).any(|(a, b)| (a - b).abs() > 2.) {
                return Err("The window moved or resized since the last screenshot. Use look again.".into());
            }
            let same = shot.thumb.diff(&now.thumb, Some((at, 0.02))) <= 0.1 || shot.thumb.same_spot(&now.thumb, at);
            if let Some(p) = (!same).then(|| shot.thumb.follow(&now.thumb, at)).flatten() {
                return Ok((now, ((p.0 - at.0) * window[2], (p.1 - at.1) * window[3])));
            }
            if !same && shot.thumb.diff(&now.thumb, Some((at, 0.03))) > 0.2 {
                return Err("The screen changed where you want to click since the last screenshot. Use look again.".into());
            }
            Ok((now, (0., 0.)))
        };
        let unchanged = |s: &mut Self| -> Result<Shot> {
            let now = s.desk.capture(false)?;
            if now.rect.iter().zip(window.iter()).any(|(a, b)| (a - b).abs() > 2.) {
                return Err("The window moved or resized since the last screenshot. Use look again.".into());
            }
            // What came beside it is no reason to stop, as long as the spot itself is what was seen there.
            let other = |p: Point| shot.thumb.diff(&now.thumb, Some((p, 0.03))) > 0.2 && !shot.thumb.same_spot(&now.thumb, p);
            if other(at) || drop_at.is_some_and(other) {
                return Err("The screen changed where you want to click since the last screenshot. Use look again.".into());
            }
            Ok(now)
        };
        let (mut base, by) = if kind.is_some() { (unchanged(self)?, (0., 0.)) } else { moved_by(self)? };
        self.drifts = shot.thumb.diff(&base.thumb, None) > 0.002;
        // What changed since the last look without a hand on it does so by itself.
        let mut astir = if shot.taken.is_some_and(|t| self.last_act.is_none_or(|act| act < t)) { stirs(&shot, &base) } else { None };
        (gx, gy) = (gx + by.0, gy + by.1);
        let checked = Instant::now();
        let stall = if let Some(k) = kind {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (k.op(true), x, y, to, &app_before, &base.thumb.px).hash(&mut h);
            let key = h.finish();
            if self.stalls.contains(&key) {
                return Err("Skipped: this gesture had no visible effect on this screen. Try another way.".into());
            }
            Some(key)
        } else {
            None
        };
        let dest = end.and_then(|(a, b)| self.desk.hit(a, b));
        let source = self.desk.hit(gx, gy);
        let mut subject = source.clone().unwrap_or_else(|| Node::new("", "button", "", ""));
        let hit = subject.clone();
        subject.name = format!("{} {}", subject.name, clip(label, 120)).trim().to_owned();
        subject.rect = Some([gx - 14., gy - 14., 28., 28.]);
        // What the app says is there, and what the agent says it is: the riskier one counts.
        let there = Node { rect: hit.rect.or(subject.rect), ..hit.clone() };
        let mut verdict = risk::assess(&Op::Click, Some(&there), &self.nodes, &self.desk.app(), self.ordered() && !self.own());
        if matches!(verdict, Risk::Safe) { verdict = risk::told_risk(label); }
        verdict = self.with_held(verdict);
        if let Some(k) = kind {
            verdict = self.gesture_verdict(k, &subject, dest.as_ref(), verdict);
        }
        let deed = matches!(verdict, Risk::Ask(_));
        let field = if deed { self.outgoing(&Op::Click, None) } else { None };
        if let Some(f) = field.clone().filter(|f| self.mode == Mode::Run && risk::writes_to_people(Some(f), &self.desk.app())) { self.keeps_to(&f)?; }
        let course = {
            let app = self.desk.app();
            let words = field.as_ref().map(|f| f.value.clone()).unwrap_or_default();
            self.course(verdict.clone(), stakes::Step { why: "", label: if hit.name.trim().is_empty() { label } else { risk::label(&hit) }, of: None, node: Some(&there), screen: &self.nodes, app: &app, text: &words, again: field.as_ref().is_some_and(|f| self.went_out(f)) })
        };
        self.show.aim(subject.rect.unwrap(), text);
        if self.mode == Mode::Guide && !matches!(verdict, Risk::Block(_)) {
            let deadline = Instant::now() + Duration::from_secs(60);
            let was = Before { shot: base, nodes: before, astir, ours: false, quick: false };
            while Instant::now() < deadline {
                if self.came_of(&was, None, None, gate)? != Came::Nothing {
                    let mut view = self.observe(None, gate)?;
                    view["verified"] = json!(true);
                    view["note"] = json!("Screen changed during guidance. Check the result.");
                    return Ok(view);
                }
            }
            return Err("No visible change during guidance".into());
        }
        if self.mode != Mode::Run { return self.preview(&before, &course.risk(), gate); }
        let action = if !course.asks() { String::new() } else {
                let end = match to {
                    Some(_) => format!(" to {}", dest.as_ref().map(review_target).transpose()?.unwrap_or_else(|| "another place".into())),
                    None => String::new(),
                };
                let named = if hit.name.trim().is_empty() { String::new() } else { format!(" (the app calls it {})", review_target(&hit)?) };
                format!("{} {}{named}{end}, where the pointer is", kind.map(Gesture::name).unwrap_or("Click"), visible(label))
        };
        let asked = self.cleared(course, &action, text, gate)?;
        if asked {
                let during = |_| "The window changed during approval. Nothing was sent.".to_string();
                if kind.is_some() { base = unchanged(self).map_err(during)?; } else {
                    let (now, to) = moved_by(self).map_err(during)?;
                    if to != by { return Err(during(String::new())); }
                    base = now;
                }
                if hit.role == "link" && !self.desk.hit(gx, gy).is_some_and(|n|
                    n.role == hit.role && n.name == hit.name && n.value == hit.value) {
                    return Err("The link changed during approval. Nothing was sent.".into());
                }
        } else { self.show.pause(); }
        gate.check()?;
        self.check_instance()?;
        // The pointer took its time to get there. Once more, right before the press: nobody clicks
        // where something was a moment ago.
        if kind.is_none() && checked.elapsed() > Duration::from_millis(30) {
            let (now, to) = moved_by(self)?;
            if to != by {
                // The person said yes to it where they saw it.
                if asked { return Err("The window changed during approval. Nothing was sent.".into()); }
                (gx, gy) = (gx + to.0 - by.0, gy + to.1 - by.1);
                let there = self.desk.hit(gx, gy);
                if there.as_ref().map(|n| (&n.role, &n.name, &n.value)) != source.as_ref().map(|n| (&n.role, &n.name, &n.value)) {
                    return Err("What you want to click moved, and it is not certain where to. Nothing was clicked. Use look again.".into());
                }
                subject.rect = Some([gx - 14., gy - 14., 28., 28.]);
                self.show.aim(subject.rect.unwrap(), text);
                self.show.pause();
            } else if let Some(new) = stirs(&base, &now) { astir.get_or_insert_default().extend(new); }
            base = now;
        }
        self.left = None;
        if kind.is_none() {
            self.sets_out(&Op::Click, Some(&subject), None, &before);
            self.show.press(subject.rect.unwrap());
        }
        let (mut went, mut again) = (false, false);
        // The app drew that itself, and it is known to take our clicks: then its answer is there at once.
        let quick = matches!(hit.role.as_str(), "image" | "canvas" | "graphic") && self.desk.own_mouse().is_some() && !self.may_borrow();
        let mut was = Before { shot: base, nodes: before, astir, ours: true, quick };
        // What was aimed at, when it is no large area: that it looks different is not all one wants to see.
        let own = hit.rect.filter(|r| r[2] < 420. && r[3] < 130.).unwrap_or([gx - 26., gy - 26., 52., 52.]);
        let mut came = if let Some(k) = kind {
            was.shot = unchanged(self)?;
            let identity = |n: Option<Node>| n.map(|n| (n.key, n.role, n.name, n.value));
            if identity(source) != identity(self.desk.hit(gx, gy))
                || identity(dest) != identity(end.and_then(|(a, b)| self.desk.hit(a, b))) {
                return Err("Gesture target changed. Use look again.".into());
            }
            let sure = self.surely(deed) || end.is_some() && !self.desk.own_drag();
            was.ours = !sure;
            self.desk.lend(sure);
            let done = self.desk.gesture(k, (gx, gy), end, gate);
            self.desk.lend(false);
            done.map_err(|e| format!("{UNKNOWN} ({e})"))?;
            self.last_act = Some(Instant::now());
            let way = drop_at.map(|to| (at, to));
            let mut came = self.came_of(&was, way, None, gate)?;
            if came == Came::Nothing && k == Gesture::Hover && self.desk.knock((gx, gy))? {
                self.desk.gesture(k, (gx, gy), None, gate).map_err(|e| format!("{UNKNOWN} ({e})"))?;
                self.last_act = Some(Instant::now());
                came = self.came_of(&was, None, None, gate)?;
            }
            if came == Came::Nothing && deed {
                again = self.may_borrow() && self.unanswered();
                came
            } else if came == Came::Nothing && self.may_borrow() {
                self.check_user(gate)?;
                self.check_instance()?;
                was.ours = false;
                self.desk.lend(true);
                let done = self.desk.gesture(k, (gx, gy), end, gate);
                self.desk.lend(false);
                done.map_err(|e| format!("{UNKNOWN} ({e})"))?;
                self.last_act = Some(Instant::now());
                self.came_of(&was, way, None, gate)?
            } else {
                if came != Came::Nothing { self.reacted(); }
                came
            }
        } else {
            let sure = self.surely(deed);
            was.ours = !sure;
            match self.desk.click_at(gx, gy, sure) {
                Ok(()) => {
                    went = true;
                    self.last_act = Some(Instant::now());
                    let came = self.came_of(&was, None, Some(own), gate)?;
                    if came == Came::More && !sure { self.reacted(); }
                    came
                }
                Err(e) if e == NO_BACKGROUND => Came::Nothing,
                Err(e) => return Err(format!("{UNKNOWN} ({e})")),
            }
        };
        let sends = deed && !super::verify::chooses(&hit);
        self.deeds += usize::from(sends);
        self.wrote(&Op::Click, false, false, field.as_ref());
        let mut note = None;
        let other = self.desk.own_mouse().is_none() || self.may_borrow();
        // Where it is not known that this app takes our clicks, a button that lights up under the
        // pointer is no sign that it was pressed.
        if came == Came::Itself && kind.is_none() && other { came = Came::Nothing; }
        if came == Came::Nothing && kind.is_none() && deed && went {
            if other { self.unanswered(); }
            note = Some("Clicked once, as approved.");
        } else if came == Came::Nothing && kind.is_none() && other {
            // Some apps ignore background clicks: use the pointer, then put it back.
            self.check_user(gate)?;
            self.check_instance()?;
            was.ours = false;
            match self.desk.click_at(gx, gy, true) {
                Ok(()) => {
                    self.last_act = Some(Instant::now());
                    came = self.came_of(&was, None, Some(own), gate)?;
                    note = Some("Used the pointer for a moment and put it back.");
                }
                Err(e) => note = Some(if e.contains("covered") { "Another window covers that point." } else { "The app ignored a background click." }),
            }
        }
        let moved = came != Came::Nothing;
        self.came = came;
        self.dragged = drop_at.filter(|_| moved).and_then(|to| Some(super::measure::Drag { was: was.shot.whole.clone()?, from: at, to }));
        let after = self.read(gate).unwrap_or_default();
        if sends && super::verify::only_leads(&was.nodes, &after, Some(&hit).filter(|h| !h.key.is_empty()), &app_before) { self.deeds -= 1; }
        if kind.is_none() { self.off = super::news::Off::of(&was.nodes, &after); }
        let changes = self.changes(&was.nodes, &after);
        self.adopt(after);
        self.fresh = self.read_at;
        if let Some(key) = stall.filter(|_| !moved && !again) {
            self.stalls.insert(key);
        }
        let mut v = json!({"verified": moved, "changes": changes});
        let tail = match came {
            Came::More => "The screen changed; use look to see it before clicking by position again.",
            Came::Itself => "Only what was clicked looks different now: it was chosen, or just lit up.",
            Came::Nothing => "No visible change. Do not repeat blindly; look again or try another way.",
        };
        v["note"] = json!(match note {
            Some(n) => format!("{n} {tail}"),
            None => tail.to_string(),
        });
        if self.app() != app_before {
            v["app"] = json!(self.disclosure.mask(&self.app()));
        }
        Ok(v)
    }

    /// The control that this step presses: the one it names, or, for a click by position, the button that lies
    /// there. "click_at" on a button that is in the list is a press of that button.
    pub fn presses(&self, step: &Step) -> Option<usize> {
        let (x, y) = match step {
            Step::Click { id, .. } => return Some(*id),
            Step::ClickAt { x, y, .. } => self.shot.as_ref()?.to_screen(f64::from(*x), f64::from(*y))?,
            _ => return None,
        };
        let there = |n: &&(usize, &Node)| n.1.click && !n.1.edit && !n.1.name.trim().is_empty() && matches!(n.1.role.as_str(), "button" | "link" | "menuitem" | "checkbox" | "radio" | "switch" | "tab")
            && n.1.rect.is_some_and(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3] && r[2] < 420. && r[3] < 130.);
        let area = |n: &Node| n.rect.map_or(f64::MAX, |r| r[2] * r[3]);
        self.nodes.iter().enumerate().collect::<Vec<_>>().iter().filter(there).min_by(|a, b| area(a.1).total_cmp(&area(b.1))).map(|(i, _)| self.node_ids[*i])
    }

    /// The middle of the one thing that has this name, when the point is just beside it and on no
    /// other control: whoever says "Play" means the button, not the gap under it.
    fn beside_it(&self, (x, y): Point, label: &str) -> Option<Point> {
        let want = label.trim().to_lowercase();
        let on = |r: &[f64; 4]| x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3];
        let window = self.window.map_or(f64::MAX, |w| w[2] * w[3]);
        let controls = || self.nodes.iter().filter(|n| n.click || n.edit).filter_map(|n| Some((n.name.as_str(), n.rect?)));
        // What an app that draws itself calls a button may be all of its window.
        if want.chars().count() < 2 || controls().any(|(_, r)| on(&r) && r[2] * r[3] < window / 4.) { return None; }
        let mut named = controls().chain(self.sight.iter().flat_map(|s| s.seen.iter().map(|(_, s)| (s.text.as_str(), s.rect)))).filter(|(name, _)| name.trim().to_lowercase() == want);
        let ((_, r), None) = (named.next()?, named.next()) else { return None };
        let away = (r[0] - x).max(x - r[0] - r[2]).max(0.).hypot((r[1] - y).max(y - r[1] - r[3]).max(0.));
        (away > 0. && away <= 24.).then_some((r[0] + r[2] / 2., r[1] + r[3] / 2.))
    }

    /// What came of a press on `own`, or of a drag along `way`. The picture tells that at once, and
    /// however small it is; only where it shows nothing the list of all elements is asked too.
    fn came_of(&mut self, was: &Before, way: Option<(Point, Point)>, own: Option<[f64; 4]>, gate: &dyn Gate) -> Result<Came> {
        let (mut eye, mut alone) = (Eye::new(&was.shot, &was.nodes, own, was.astir.clone()), None::<Instant>);
        let area = around(was.shot.rect, own);
        let mut previous = None;
        // A tool or a colour that is chosen shows at once, or not at all.
        let looks: &[u64] = if self.draws() && way.is_none() { &[20, 30, 40, 50, 60] } else if was.quick && way.is_none() { &[20, 30, 40, 60, 80, 100] } else { &[20, 30, 40, 60, 80, 100, 120, 120, 120] };
        for (i, d) in looks.iter().enumerate() {
            gate.sleep(Duration::from_millis(*d))?;
            let now = self.desk.capture(false).ok();
            if let Some(now) = &now {
                if way.is_some_and(|(a, b)| was.shot.thumb.drawn(&now.thumb, a, b)) { return Ok(Came::More); }
                if !((eye.exact() || area.is_some()) && eye.was.is_some() && now.whole.is_some()) {
                    if was.shot.thumb.diff(&now.thumb, area) > 0.002 { return Ok(Came::More); }
                    // With just thumbnails, a distant update must settle before it can prevent a second press.
                    if area.is_some() && was.shot.thumb.diff(&now.thumb, None) > 0.002 {
                        if previous.as_ref() == Some(&now.thumb.px) { return Ok(Came::More); }
                        previous = Some(now.thumb.px.clone());
                    } else { previous = None; }
                }
                if let Some((other, itself)) = eye.look(now, i + 1 == looks.len()) {
                    if other { return Ok(Came::More); }
                    if itself { alone.get_or_insert_with(Instant::now); } else { alone = None; }
                }
            }
            if now.is_none() || i % 3 == 2 {
                if let Ok(nodes) = self.desk.read() {
                    if !was.nodes.is_empty() && !same(&was.nodes, &nodes) {
                        if !lost_focus(&was.nodes, &nodes) { return Ok(Came::More); }
                        // Nothing came of it, but the app did take the click: it is not to be made again.
                        if was.ours { self.reacted(); }
                    }
                }
            }
            if alone.is_some_and(|t| t.elapsed() >= Duration::from_millis(130)) { return Ok(Came::Itself); }
        }
        Ok(if alone.is_some() { Came::Itself } else { Came::Nothing })
    }

    pub(super) fn zoom(&mut self, step: &Step, gate: &dyn Gate) -> Result<Value> {
        self.ocr.clear();
        let nodes = self.read(gate)?;
        self.adopt(nodes);
        let area = match *step {
            Step::Zoom(id) => {
                let [x,y,w,h] = self.nodes[self.index(id)?].rect.ok_or("No bounds")?;
                [x-24., y-24., w+48., h+48.]
            }
            Step::ZoomAt([x,y,w,h]) => {
                let s = self.shot.as_ref().ok_or("Use look first")?;
                if x >= s.size.0 || y >= s.size.1 || w == 0 || h == 0 || w > s.size.0-x || h > s.size.1-y {
                    return Err("Invalid crop".into());
                }
                let dx = s.rect[2]/s.size.0 as f64;
                let dy = s.rect[3]/s.size.1 as f64;
                [s.rect[0]+x as f64*dx, s.rect[1]+y as f64*dy, w as f64*dx, h as f64*dy]
            }
            _ => unreachable!(),
        };
        let (img, window) = self.desk.capture_rgb()?;
        gate.check()?;
        if matches!(step, Step::ZoomAt(_)) && self.window != Some(window) { return Err("Window changed. Look again.".into()); }
        let [x,y,w,h] = window;
        if !window.iter().chain(&area).all(|n| n.is_finite()) || w <= 0. || h <= 0. ||
            img.w.checked_mul(img.h).and_then(|n| n.checked_mul(3)) != Some(img.px.len()) {
            return Err("Invalid capture".into());
        }
        let dx = img.w as f64/w;
        let dy = img.h as f64/h;
        let left = ((area[0]-x)*dx).floor() as usize;
        let top = ((area[1]-y)*dy).floor() as usize;
        let right = (((area[0]+area[2]-x)*dx).ceil() as usize).min(img.w);
        let bottom = (((area[1]+area[3]-y)*dy).ceil() as usize).min(img.h);
        if left >= right || top >= bottom || (right-left)*(bottom-top) > 8_000_000 { return Err("Invalid crop size".into()); }
        let mut crop = crate::capture::shot::Rgb { w:right-left, h:bottom-top, px:vec![] };
        for j in top..bottom {
            crop.px.extend_from_slice(&img.px[(j*img.w+left)*3..(j*img.w+right)*3]);
        }
        let rect = [x+left as f64/dx,y+top as f64/dy,crop.w as f64/dx,crop.h as f64/dy];
        let mut shot = crop.shot(rect,true)?;
        (shot.thumb, shot.whole) = (img.thumb(), None);
        self.window = Some(window);
        self.looked = None;
        if self.nodes.iter().any(|n| (n.click || n.edit) && n.name.trim().is_empty()) {
            self.label_controls(&crate::capture::ocr::read_text(&shot));
        }
        self.image = Some(shot.clone());
        self.shot = Some(shot);
        Ok(json!({"verified":true,"note":"Coordinates now refer to the attached crop."}))
    }
}

impl Session {
    pub(crate) fn pointer_position(&self) -> Option<Point> {
        self.desk.pointer_position().filter(|&p| self.desk.exposed(p))
    }
    pub(crate) fn pointer_hint(&self, (x,y): Point) -> Option<String> {
        let mut hints = vec![];
        if let Some((_, id)) = self.nodes.iter().zip(&self.node_ids).filter_map(|(n,id)| {
            let [a,b,w,h] = n.rect?;
            (x >= a && x < a+w && y >= b && y < b+h).then_some((w*h, id))
        }).min_by(|a,b| a.0.total_cmp(&b.0)) { hints.push(format!("element #{id}")); }
        if let Some(shot) = &self.image {
            let [a,b,w,h] = shot.rect;
            if x >= a && x < a+w && y >= b && y < b+h {
                hints.push(format!("pixel {} {} in the picture", ((x-a)*shot.size.0 as f64/w) as u32, ((y-b)*shot.size.1 as f64/h) as u32));
            }
        }
        (!hints.is_empty()).then(|| hints.join(", "))
    }
}

#[test]
fn distant_motion_is_not_a_click() {
    use crate::capture::shot::Thumb;
    let picture = |x: usize| {
        let mut rgb = Rgb { w:800,h:80,px:vec![0;800*80*3] };
        let mut thumb = Thumb { w:400,h:40,px:vec![0;400*40] };
        for y in 10..25 {
            thumb.px[y*400+x..y*400+x+20].fill(255);
            rgb.px[(y*1600+x*2)*3..(y*1600+x*2+40)*3].fill(255);
        }
        Shot { rect:[-400.,20.,400.,40.],whole:Some(Arc::new(rgb)),thumb,..Default::default() }
    };
    let (was,far,near) = (picture(300),picture(340),picture(80));
    let target = Some([-380.,25.,20.,25.]);
    let mut eye = Eye::new(&was,&[],target,Some(vec![]));
    let area = around(was.rect,target);
    assert!(was.thumb.diff(&far.thumb,None) > 0.002);
    assert_eq!(was.thumb.diff(&far.thumb,area),0.);
    assert_eq!(eye.look(&far,true),Some((false,false)));
    assert!(was.thumb.diff(&near.thumb,area) > 0.002);
    assert_eq!(eye.look(&near,true),Some((true,false)));
}
