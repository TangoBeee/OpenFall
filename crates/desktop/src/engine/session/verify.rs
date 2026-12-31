use super::{load::{bare, calm, failed, working, Watch, STILL}, *};

impl Session {
    pub(crate) fn wait_change(&mut self, d: Duration, gate: &dyn Gate) -> Result<()> {
        self.desk.until_change(d, gate)
    }

    /// Re-read until the expected effect shows, or the view changes and holds
    /// still for one more read. Event-driven backoff, no fixed sleep.
    pub(super) fn settle(
        &mut self,
        before: &[Node],
        op: &Op,
        target: Option<&Node>,
        expect: Option<&str>,
        drag: bool,
        gate: &dyn Gate,
    ) -> Result<(Vec<Node>, bool, Option<String>)> {
        // See `sets_out`: this step loads something, and here a page in a browser.
        let nav = self.left.is_some();
        let web = self.left.as_ref().is_some_and(|l| l.web);
        // A picture that never stands still, in an app that lists next to nothing: no wait can tell more.
        let unseen = self.drawn.is_none() && before.iter().filter(|n| n.click || n.edit).count() < 3 && self.restless.contains(&self.app_name());
        // A click that changes nothing gives up sooner; real changes still get the full cap, and
        // a site the time it takes to answer.
        let drawing = matches!(op, Op::Click) && self.draws();
        let pointing = std::mem::take(&mut self.pointing);
        let next = self.next_control.and_then(|id| self.index(id).ok()).and_then(|i| before.get(i))
            .filter(|n| matches!(op, Op::Click) && target.is_some_and(|t| t.key != n.key) && n.click);
        let caps = |s: &Self| match &s.left {
            Some(l) if l.web && l.sent => (l.patience(s.truncation.loading, s.load_for).as_millis() as u64, l.idle(s.truncation.loading, s.load_for).as_millis() as u64),
            Some(_) => (5000, 2500),
            None if expect.is_some() => (2500, 2500),
            // Moving the cursor or copying shows nothing: that is not waited for.
            None if matches!(op, Op::Key(k) if crate::platform::keys::quiet(k)) || unseen => (600, 200),
            // A tool or colour that is chosen shows at once, or not at all.
            None if drawing => (500, 180),
            // What comes up under the pointer does so at once.
            None if pointing => (900, 450),
            None => (1200, 500),
        };
        let mut cap = caps(self).0;
        // In an app that draws itself the picture is all that can tell of an effect.
        let (mut drawn, mut slid) = (self.drawn.take(), None::<crate::capture::shot::Thumb>);
        let mut settled = false;
        let mut asis = self.asis.take();
        let aim = target.filter(|_| !drag && matches!(op, Op::Click)).and_then(|n| n.rect);
        let mut area = None;
        // Where much of the window is a picture, that tells what a button did, and the focus tells nothing.
        let (mut eye, mut seen, mut lit) = (self.eye.take(), None::<u64>, false);
        let by_eye = eye.is_some();
        // It stood still right before the step. Of the one that was last looked at nobody knows that.
        let still = drawn.is_some();
        let begun = Instant::now();
        let elapsed = || begun.elapsed().as_millis() as u64;
        // Nodes that were already changing before the step (carousels, tickers, spinners).
        let base = take_baseline();
        let mut flicker: HashMap<String, u8> = HashMap::new();
        // A drag can move just the source, leaving row order and text intact.
        let unchanged = |a: &[Node], b: &[Node], skip: &HashSet<String>, flick: &HashMap<String, u8>| {
            // On a web page the browser's own bars and tab titles ("Memory usage - 208 MB")
            // change on their own; only the page decides whether a step settled. A menu of the
            // browser comes and goes with the step that opened or closed it.
            let page = a.iter().any(|n| !n.toolbar);
            let keep = |n: &&Node| !skip.contains(&n.key) && flick.get(&n.key).is_none_or(|c| *c < 2) && !(page && n.toolbar && n.layer.is_none());
            // A followed link takes the focus at once; the page it opens is its effect.
            // Clicking plain text takes the focus from a field: no effect of its own either.
            let link = matches!(op, Op::Click) && (nav || by_eye || target.is_some_and(|n| !n.click && !n.edit));
            let mut right = b.iter().filter(keep);
            for n in a.iter().filter(keep) {
                let Some(m) = right.next() else { return false };
                if n.key != m.key || !n.same_contents(m) || !link && n.focused != m.focused
                    || drag && target.is_some_and(|t| t.key == n.key) && n.rect != m.rect { return false; }
            }
            right.next().is_none()
        };
        let none = HashMap::new();
        // Scrolling moves things without changing them, and a stretch of page can be bare. What only
        // comes in addition is a page that is still loading: that proves nothing.
        let hidden = (self.truncation.above, self.truncation.below);
        let turned = matches!(op, Op::Scroll(_));
        let page = before.iter().any(|n| !n.toolbar);
        let places: HashMap<&str, &Node> = before.iter().filter(|n| turned && !base.contains(&n.key) && !(page && n.toolbar)).map(|n| (n.key.as_str(), n)).collect();
        let effect = |s: &Self, now: &[Node]| {
            if !turned { return !unchanged(before, now, &base, &none); }
            let mut found = 0;
            for n in now {
                let Some(was) = places.get(n.key.as_str()) else { continue };
                if n.rect != was.rect || !n.same_view(was) { return true; }
                found += 1;
            }
            found < places.len() || s.truncation.above != hidden.0 || found == 0 && s.truncation.below != hidden.1
        };
        let delays = [10u64, 20, 30, 50, 80, 120, 160, 220, 300, 300];
        let mut last: Option<Vec<Node>> = None;
        let mut came = false;
        // The page that comes, watched from the first look at it on.
        let mut watch: Option<Watch> = None;
        let mut took = Duration::ZERO;
        let typing = match op {
            Op::Type(t) if !nav && expect.is_none() && !t.is_empty() && !t.contains(['\n', '\r']) =>
                target.or_else(|| before.iter().find(|n| n.focused)).filter(|n| n.edit && !n.toolbar
                    && n.role != "combobox" && !load::searches(n) && !values::searches(n)).map(|n| (n, t)),
            _ => None,
        };
        let toggle = target.filter(|n| !nav && expect.is_none() && matches!(op, Op::Click)
            && matches!(n.role.as_str(), "switch" | "checkbox" | "radio" | "button")
            && matches!(n.value.as_str(), "on" | "off" | "true" | "false" | "1" | "0"));
        let focus = target.is_some_and(|n| !n.focused && n.edit && !n.key.is_empty()
            && (matches!(op, Op::Focus) || matches!(op, Op::Click) && expect.is_none()));
        let mut immediate = focus || toggle.is_some() || typing.is_some() || matches!(op, Op::Fill(_)) && target.is_some();
        let mut round = 0;
        while round == 0 || elapsed() < cap {
            // Once something has changed, only one more look is needed.
            let d = Duration::from_millis(if came || still && slid.is_some() || seen.is_some() { 30 } else if slid.is_some() { 120 } else { delays.get(round).copied().unwrap_or(300) });
            let first = std::mem::take(&mut immediate);
            let need = |s: &Self| s.left.as_ref().map_or(STILL, |l| l.still(s.truncation.loading));
            if first {
                gate.check()?;
            } else {
                round += 1;
                let delay = match &watch { Some(w) => w.rest(need(self), took), None if web => d.min(Duration::from_millis(100)), None => d };
                let moved = last.as_ref().is_some_and(|l| effect(self, l));
                let limit = if web || moved || slid.is_some() || seen.is_some() { cap }
                    else if !nav && expect.is_none() && next.is_some() && elapsed() < 300 { 300 }
                    else { caps(self).1 };
                let step = delay.min(Duration::from_millis(limit.saturating_sub(elapsed()).max(1)));
                // Keep the two reads that confirm stability apart; only the wait for a change wakes early.
                if expect.is_none() && (watch.is_some() || moved) { gate.sleep(step)?; } else { self.wait_change(step, gate)?; }
            }
            let looked = Instant::now();
            // A sheet or new window of the same app is the step's effect: follow it.
            let sync = self.sync_instance();
            #[cfg(target_os = "android")]
            if sync.is_err() && self.follow_phone(gate)? {
                return Ok((self.read(gate)?, false, Some("The foreground app changed. Check this screen before continuing.".into())));
            }
            let now = match sync.and_then(|_| self.read(gate)) {
                Ok(n) => n,
                Err(_) if self.wants_private_window() && matches!(op, Op::Key(k) if matches!(k.as_str(),"cmd+w" | "ctrl+w"))
                    && self.desk.instance().ok().flatten().is_none() => return self.after_last_tab(gate).map(|nodes| (nodes,true,Some("Closed the last tab and opened the private window.".into()))),
                Err(_) if elapsed() < cap && (web || round < delays.len() + 20) => continue,
                Err(e) => return Err(format!("{UNKNOWN} ({e})")),
            };
            took = looked.elapsed();
            // Nothing has come yet: does the browser show that something will?
            if let Some(left) = self.left.take_if(|l| l.web && l.sent && watch.is_none()) {
                self.see_loading(&left);
                self.left = Some(left);
            }
            let idle_cap;
            (cap, idle_cap) = caps(self);
            let met = match (op, target) {
                // Search boxes often turn into a new combobox as they get text: the field is
                // gone and a focused editable one now holds exactly the text.
                (Op::Fill(t), Some(n)) => {
                    // Of nothing but an emoji a browser may say nothing at all. That something else than before
                    // is there, and nothing readable, is as much as can be known.
                    let holds = |x: &Node| reads_back(t, &x.value) || wordless(t) && !t.trim().is_empty() && wordless(&x.value) && effect(self, &now);
                    now.iter().any(|x| x.key == n.key && holds(x))
                        || (!now.iter().any(|x| x.key == n.key) && now.iter().any(|x| x.edit && x.focused && holds(x)))
                }
                (Op::Click, Some(n)) if toggle.is_some() => now.iter().any(|x| x.key == n.key && x.role == n.role && x.name == n.name
                    && matches!((n.value.as_str(), x.value.as_str()), ("on","off") | ("off","on") | ("true","false") | ("false","true") | ("0","1") | ("1","0"))),
                (Op::Focus, Some(n)) => now.iter().any(|x| x.key == n.key && x.focused),
                // Clicking a text field puts the cursor there; that is its effect even when
                // it already had it.
                (Op::Click, Some(n)) if n.edit && expect.is_none() => now.iter().any(|x| x.key == n.key && x.focused),
                _ => match expect {
                    Some(e) => now.iter().any(|x| x.has(e)),
                    None => false,
                },
            };
            // A complete insertion in this very field needs no second look.
            if met || typing.is_some_and(|(n, t)| now.iter().any(|x| x.focused && x.edit && x.key == n.key && x.role == n.role
                && x.name == n.name && inserted(&n.value, t, &x.value))) {
                return Ok((now, true, None));
            }
            if first { continue; }
            if let Some(l) = &last {
                for (a, b) in l.iter().zip(&now) {
                    if a.key == b.key && !a.same_view(b) {
                        *flicker.entry(a.key.clone()).or_default() += 1;
                    }
                }
            }
            let changed = effect(self, &now);
            came = changed && last.as_ref().is_none_or(|l| !effect(self, l));
            if web && changed { watch.get_or_insert_with(|| Watch::new(&now)).look(&now, calm); }
            let stable = match &watch {
                Some(w) => w.over(need(self)),
                None => last.as_ref().is_some_and(|l| unchanged(l, &now, &base, &flicker)),
            };
            // A field to fill in and the button for it are a page, however short: one to sign in on. Of what else
            // is that short, it is known only after it has held still for a second.
            let form = || self.truncation.loading == Some(false) && { let page = |f: fn(&Node) -> bool| now.iter().any(|n| !n.toolbar && !n.name.trim().is_empty() && f(n) && !before.iter().any(|b| b.key == n.key)); page(|n| n.edit && !load::searches(n)) && page(|n| n.role == "button") };
            let short = || self.truncation.loading != Some(true) && watch.as_ref().is_some_and(|w| w.over(1000)) && now.iter().any(|n| !n.toolbar && !n.name.trim().is_empty());
            let loaded = !nav || has_content(&now) || !web && named(&now) >= named(before) || failed(&now).is_some() || form() || short();
            if changed && stable && loaded && expect.is_none() && !matches!(op, Op::Fill(_) | Op::Focus) {
                // `catch_up` goes on from there.
                if let Some(left) = &mut self.left { left.watch = watch; }
                return Ok((now, true, None));
            }
            // An app of its own shows at once that it does something. Where even the picture is the same
            // as before, nothing will come.
            let mut other = false;
            if let Some((was, p)) = asis.take_if(|_| !changed && expect.is_none() && !nav && elapsed() >= 350).and_then(|was| Some((was, self.desk.capture(false).ok()?))) {
                area = super::pointer::around(p.rect, aim);
                let p = p.thumb;
                if was.like(&p) {
                    last = Some(now);
                    break;
                }
                // A photo that was turned: the picture alone tells of that.
                if matches!(op, Op::Click) && drawn.is_none() && click_change(&was, &p, area) { (drawn, slid, other) = (Some(was), Some(p), true); }
            }
            if let Some(eye) = eye.as_mut().filter(|_| !changed && expect.is_none() && !nav) {
                if let Some((other, itself)) = self.desk.capture(false).ok().and_then(|now| eye.look(&now, false)) {
                    if other { seen.get_or_insert_with(elapsed); }
                    lit |= itself;
                }
                lit |= target.is_some_and(|t| !t.focused && now.iter().any(|n| n.focused && n.key == t.key));
                // If the list has something to say of it too, that follows within a moment.
                // In a drawing app it never has.
                if seen.is_some_and(|t| drawing || elapsed() >= t + 200) { return Ok((now, true, Some("The picture changed; look to see it.".into()))); }
                if seen.is_none() && lit && elapsed() >= 350 { return Ok((now, true, Some("It was pressed, and nothing else in the window looks different, in the picture neither: it may have had nothing to do.".into()))); }
            }
            // There and quiet: what still slides into its place would swallow the next key.
            if let Some(was) = drawn.as_ref().filter(|_| !changed && !other && expect.is_none()) {
                let p = self.desk.capture(false).ok().map(|p| { area = super::pointer::around(p.rect, aim); p.thumb }).filter(|p| click_change(was, p, area));
                let distant = area.is_some() && p.as_ref().is_some_and(|p| was.diff(p, area) <= 0.002);
                let rests = p.as_ref().zip(slid.as_ref()).is_some_and(|(p, l)| if !distant && (still || area.is_some()) { l.diff(p, area) <= 0.002 } else { l.like(p) });
                slid = p;
                if rests || !distant && still && slid.is_some() && elapsed() >= 600 {
                    settled = true;
                    last = Some(now);
                    break;
                }
                // One that goes on moving by itself proves nothing.
                if (!still || distant) && elapsed() >= 600 { (drawn, slid) = (None, None); }
            }
            // One that has something to say after all.
            if changed { (drawn, slid) = (None, None); }
            let ready = !nav && expect.is_none() && elapsed() >= 300 &&
                next.is_some_and(|n| now.iter().any(|m| m.key == n.key && m.same_view(n) && m.rect == n.rect));
            last = Some(now);
            // Give up early when nothing has happened at all.
            if !changed && slid.is_none() && seen.is_none() && (elapsed() >= idle_cap || ready) {
                break;
            }
            // The keys were all sent before this: a value that stands still and is wrong stays wrong.
            if elapsed() >= cap || matches!(op, Op::Fill(_)) && stable && elapsed() >= if self.hurried { 150 } else { 600 } {
                break;
            }
        }
        let now = last.unwrap_or_else(|| before.to_vec());
        if settled || seen.is_some() { return Ok((now, true, Some("The picture changed; look to see it.".into()))); }
        let changed = effect(self, &now);
        let had = !changed && self.left.as_ref().is_some_and(|l| l.had_all(self.truncation.loading));
        let note = match (op, expect) {
            (Op::Fill(_), _) => "The field did not read back the requested text. Check it before continuing.".to_string(),
            (_, Some(e)) if changed => format!("Something changed, but {e:?} did not appear."),
            (_, Some(e)) => format!("No visible change and {e:?} did not appear. Do not repeat blindly; observe or try another way."),
            _ if changed => "Changed, still settling.".to_string(),
            _ if had => "Nothing more came: the results of this search are on the page already.".to_string(),
            _ if nav && matches!(op, Op::Key(_) | Op::Type(_)) => "No visible change after pressing Return. If this was a search field, click its Search button instead; otherwise observe or try another way.".to_string(),
            _ => "No visible change in this window. Do not repeat blindly; the effect may be elsewhere (another window, a sound, a menu) or the step did nothing.".to_string(),
        };
        // A change without an explicit expectation still counts as evidence of an effect.
        let verified = (changed || had) && expect.is_none() && !matches!(op, Op::Fill(_) | Op::Focus);
        Ok((now, verified, Some(note)))
    }

    pub(super) fn changes(&mut self, before: &[Node], after: &[Node]) -> Value {
        let old: HashMap<&str, &Node> = before.iter().map(|n| (n.key.as_str(), n)).collect();
        let new: HashSet<&str> = after.iter().map(|n| n.key.as_str()).collect();
        let mut added = vec![];
        let mut changed = vec![];
        let page = self.page_only(after);
        // "Add" may be the same button as before and yet belong to another item now.
        let (was, now) = (super::follow::owners(before), super::follow::owners(after));
        let was: HashMap<&str, &Option<String>> = before.iter().map(|n| n.key.as_str()).zip(&was).collect();
        let spelled = super::spelled(after);
        // A board is told as a whole: what stands where now.
        let (squares, board) = self.board_row(after).unzip();
        let on_it = |i: &usize| squares.as_ref().is_some_and(|s| s.contains(i));
        if let Some(row) = board.as_ref().filter(|_| after.iter().enumerate().any(|(i, n)| on_it(&i) && old.get(n.key.as_str()).is_none_or(|o| !o.same_view(n)))) { changed.push(row.clone()); }
        let once = self.board_row(before).map(|b| b.0).unwrap_or_default();
        for (i, (n, near)) in after.iter().zip(&now).enumerate().filter(|(i, (n, _))| !Self::hidden(page, n) && !on_it(i)) {
            let id = self.id_of(&n.key);
            match old.get(n.key.as_str()) {
                None => added.extend(self.told_as(id, n, near, spelled.get(&i))),
                Some(o) if !o.same_view(n) || near.is_some() && was.get(n.key.as_str()) != Some(&near) => changed.extend(self.told_as(id, n, near, spelled.get(&i))),
                _ => {}
            }
        }
        let removed: Vec<String> = before
            .iter()
            .enumerate()
            .filter(|(i, n)| !new.contains(n.key.as_str()) && !Self::hidden(page, n) && !once.contains(i))
            .map(|(_, n)| {
                let id = self.id_of(&n.key);
                format!("#{id} {} {:?}", n.role, clip(&self.disclosure.mask(&n.name), 60))
            })
            .collect();
        let total = added.len() + changed.len() + removed.len();
        if total > 80 {
            // Large change (new page or window): send the whole view instead of a diff.
            let rows: Vec<String> = board.iter().cloned().chain(after.iter().zip(&now).enumerate().filter(|(i, (n, _))| !Self::hidden(page, n) && !on_it(i)).filter_map(|(i, (n, near))| { let id = self.id_of(&n.key); self.told_as(id, n, near, spelled.get(&i)) })).collect();
            return json!({"replaced": true, "untrusted_elements": rows});
        }
        let cap = |v: Vec<String>| -> Value {
            let extra = v.len().saturating_sub(40);
            let mut out: Vec<Value> = v.into_iter().take(40).map(Value::from).collect();
            if extra > 0 {
                out.push(json!(format!("…{extra} more")));
            }
            Value::Array(out)
        };
        json!({"added": cap(added), "changed": cap(changed), "removed": cap(removed)})
    }

    /// Look on after a step for what comes a moment later. True once what has changed since then
    /// is what is looked for.
    pub fn comes(&mut self, within: Duration, gate: &dyn Gate, proof: impl Fn(&Value) -> bool) -> Result<bool> {
        let (begun, before) = (Instant::now(), self.nodes.clone());
        while begun.elapsed() < within && !gate.waiting() {
            self.wait_change(Duration::from_millis(60).min(within.saturating_sub(begun.elapsed())), gate)?;
            let Ok(now) = self.sync_instance().and_then(|_| self.read(gate)) else { gate.check()?; break };
            let changes = self.changes(&before, &now);
            if proof(&json!({"changes": changes})) {
                self.adopt(now);
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn wait(&mut self, text: &str, absent: bool, secs: f64, gate: &dyn Gate) -> Result<Value> {
        if text.trim().is_empty() || text.chars().count() > 200 {
            return Err("Invalid wait text".into());
        }
        // Waited for once more after the screen had settled without it: it comes late, so that is no wrong guess.
        let again = !absent && self.never_came.as_deref() == Some(text);
        let secs = if again { secs.max(8.) } else { secs };
        self.never_came = None;
        let deadline = Instant::now() + Duration::from_secs_f64(secs.clamp(0., 15.));
        let mut delay = Duration::from_millis(30);
        let before = self.nodes.clone();
        let begun = Instant::now();
        // It has been quiet since the last look, when all is still as it was then.
        let (mut last, mut moved, mut looked) = (before.clone(), self.read_at.filter(|_| !before.is_empty()).unwrap_or(begun), begun);
        // A bar that only shows how far something is, and stands still, is no work in progress.
        let bars = |nodes: &[Node]| nodes.iter().filter(|n| !n.value.trim().is_empty()).map(|n| (n.key.clone(), n.value.clone())).collect::<HashMap<_, _>>();
        let mut first: Option<HashMap<String, String>> = None;
        loop {
            let nodes = self.read(gate)?;
            let mut found = nodes.iter().any(|n| n.has(text));
            // A clock or pictures that take turns say nothing about what is waited for.
            if !calm(&last, &nodes) {
                last.clone_from(&nodes);
                moved = Instant::now();
            }
            let first = first.get_or_insert_with(|| bars(&nodes));
            // A short wait for words that a settled screen does not show was a wrong guess:
            // say so now. Longer waits were asked for on purpose and run their full time.
            let busy = self.truncation.loading == Some(true) || nodes.iter().any(|n| working(n)
                && (n.role == "busyindicator" || first.get(&n.key).is_none_or(|was| *was != n.value)));
            // It takes longer to be sure where next to nothing is listed, or a browser does not say whether it is loading.
            let (need, least) = if bare(&nodes) { (1200, 1200) } else if self.truncation.loading.is_none() && crate::platform::is_browser(&self.app_name()) { (1000, 400) } else { (700, 400) };
            let settled = !absent && !busy && secs <= 3. && !again && moved.elapsed() >= Duration::from_millis(need) && begun.elapsed() >= Duration::from_millis(least);
            // Words may be on screen without being in the list. Nobody gives up without a look.
            if !found && (settled || looked.elapsed() >= Duration::from_millis(500)) {
                self.adopt(nodes.clone());
                self.glance(gate)?;
                looked = Instant::now();
                let t = text.trim().to_lowercase();
                found = self.sight.as_ref().is_some_and(|s| s.seen.iter().any(|(_, s)| s.text.to_lowercase().contains(&t)));
            }
            if found != absent || settled || Instant::now() >= deadline {
                let changes = self.changes(&before, &nodes);
                self.adopt(nodes);
                let mut v = json!({"verified": found != absent, "found": found, "changes": changes});
                if settled && !found { self.never_came = Some(text.to_string()); v["note"] = json!("The screen has settled without it. Work from the current elements."); }
                return Ok(v);
            }
            self.wait_change(delay.min(deadline.saturating_duration_since(Instant::now())), gate)?;
            delay = (delay * 2).min(Duration::from_millis(250));
        }
    }

    /// Until something else is there than now, and no longer than that.
    pub fn until_moved(&mut self, most: Duration, gate: &dyn Gate) -> Result<()> {
        let (begun, before) = (Instant::now(), self.nodes.clone());
        while begun.elapsed() < most && !gate.waiting() {
            self.wait_change(Duration::from_millis(120).min(most.saturating_sub(begun.elapsed())), gate)?;
            if self.sync_instance().and_then(|_| self.read(gate)).is_ok_and(|now| !calm(&before, &now)) { break; }
            gate.check()?;
        }
        Ok(())
    }

    /// Instead of a pause that was only a guess: until the window holds still, and no longer than that.
    pub fn until_quiet(&mut self, most: Duration, gate: &dyn Gate) -> Result<bool> {
        let begun = Instant::now();
        let (mut last, mut seen) = (self.nodes.clone(), None::<crate::capture::shot::Thumb>);
        while begun.elapsed() < most && !gate.waiting() {
            gate.sleep(Duration::from_millis(90).min(most.saturating_sub(begun.elapsed())))?;
            let Ok(now) = self.sync_instance().and_then(|_| self.read(gate)) else { gate.check()?; continue };
            // Where next to nothing is listed only the picture can tell. Without one it takes all of the time.
            let rests = !bare(&now) || {
                let p = if self.desk.sees() { self.desk.capture(false).ok().map(|p| p.thumb) } else { None };
                let same = p.as_ref().zip(seen.as_ref()).is_some_and(|(p, l)| l.diff(p, None) <= 0.002);
                seen = p;
                same
            };
            let quiet = rests && calm(&last, &now) && self.truncation.loading != Some(true) && !now.iter().any(working);
            last = now;
            if quiet { break; }
        }
        let before = self.in_sight();
        let focus = self.cursor_in();
        self.adopt(last);
        Ok(!self.mostly(&before) || focus != self.cursor_in() || self.dialogs() > 0)
    }

    /// The person wins: if they got in the way after our last step (see `user_idle`), stop
    /// and hand control back instead of fighting them.
    pub(super) fn check_user(&mut self, gate: &dyn Gate) -> Result<()> {
        gate.check()?;
        if !self.yield_to_user || self.mode != Mode::Run || self.last_act.is_none() {
            return Ok(());
        }
        let used = |s: &Self| match (s.desk.user_idle(), s.last_act) {
            (Some(idle), Some(last)) => idle + Duration::from_millis(150) < last.elapsed(),
            _ => false,
        };
        if !used(self) {
            return Ok(());
        }
        // Give way: wait until the person has been still for a moment, then
        // continue from a fresh read (the caller re-reads before acting).
        self.show.status("Paused — you're using this window");
        // A conversation that is watched can wait for them.
        let end = Instant::now() + if self.watches() { Duration::from_secs(3 * 3600) } else { self.give_way_for };
        loop {
            gate.sleep(Duration::from_millis(100))?;
            match self.desk.user_idle() {
                Some(idle) if idle >= Duration::from_millis(1200) => break,
                None => break,
                _ if Instant::now() >= end => {
                    return Err("Paused: you kept using the same window, so Openfall stopped. Ask again to continue.".into())
                }
                _ => {}
            }
        }
        self.show.status("Continuing");
        self.last_act = Some(Instant::now());
        Ok(())
    }

    /// The browser is on another desktop and its page cannot be read from here: Firefox gives
    /// none, Chrome only one that was loaded in view. Wait until it can be, mostly because the
    /// person is back there. Never pulls them over, and ends early when they stop the task or
    /// say something new.
    pub(super) fn until_back(&mut self, gate: &dyn Gate) -> Result<Vec<Node>> {
        let (begun, mut looked, mut told) = (Instant::now(), Instant::now(), false);
        // Opened by a step just now: then it is wanted in view, and it is nobody's choice that it is not.
        let mut brought = self.opened_at.take().filter(|t| self.mode == Mode::Run && t.elapsed() < Duration::from_secs(6)).map(|_| false);
        while self.desk.elsewhere() {
            if gate.waiting() { return self.peek(gate); }
            if looked.elapsed() > Duration::from_millis(700) {
                let nodes = self.peek(gate)?;
                if nodes.iter().any(|n| !n.toolbar) { return Ok(nodes); }
                looked = Instant::now();
            }
            // Opening a site slides the browser's desktop in, which takes most of a second.
            if !told && begun.elapsed() > Duration::from_millis(1200) {
                told = true;
                self.show.status(&format!("Waiting — {} is on another desktop", self.app_name()));
                self.show.state("loading");
            }
            if brought == Some(false) && begun.elapsed() > Duration::from_millis(2500) {
                brought = Some(true);
                self.desk.open(&self.app_name())?;
            }
            if brought.is_some() && begun.elapsed() >= self.away_for.min(Duration::from_secs(8)) {
                return Err(format!("{} is open, but on another desktop, and its page cannot be read there. Do what can be done without it, or say so.", self.app_name()));
            }
            if begun.elapsed() >= self.away_for {
                return Err(format!("Paused: {} stayed on another desktop, so Openfall stopped. Ask again to continue.", self.app_name()));
            }
            gate.sleep(Duration::from_millis(100))?;
        }
        if told { self.show.status("Continuing"); }
        // The page comes back a moment after its window does.
        let mut nodes = self.peek(gate)?;
        for _ in 0..20 {
            if nodes.iter().any(|n| !n.toolbar) { break; }
            gate.sleep(Duration::from_millis(100))?;
            nodes = self.peek(gate)?;
        }
        Ok(nodes)
    }
}
/// A control that only chooses something, whatever that is called.
pub(super) fn chooses(n: &Node) -> bool { matches!(n.role.as_str(), "radio" | "checkbox" | "tab" | "popup" | "combobox" | "disclosure") }
/// The way back out of a question.
pub(super) const BACK: &[&str] = &["cancel", "no", "not now", "go back", "never mind", "keep editing", "abbrechen", "annuler", "cancelar", "annulla", "annuleren", "avbryt", "annuller", "peruuta", "anuluj", "zrušit", "iptal", "отмена", "キャンセル", "取消", "취소", "रद्द करें"];
/// Is this sign a picture, or a part of one?
fn picture(c: char) -> bool {
    matches!(c, '\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}' | '\u{2b00}'..='\u{2bff}' | '\u{2300}'..='\u{23ff}' | '\u{2190}'..='\u{21ff}' | '\u{25a0}'..='\u{25ff}' | '\u{2934}' | '\u{2935}' | '\u{3030}' | '\u{303d}' | '\u{3297}' | '\u{3299}'
        | '©' | '®' | '‼' | '⁉' | '™' | 'ℹ' | '\u{fe0e}' | '\u{fe0f}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{20e3}' | '\u{e0020}'..='\u{e007f}' | '\u{fffc}' | '\u{fffd}' | '\u{feff}')
}
/// A text without its pictures, whether they stand there as signs, as faces like ":)" or by name like
/// ":wave:", and without its gaps.
pub(super) fn unpictured(text: &str) -> String {
    const FACES: &[&str] = &[":)", ":-)", ":(", ":-(", ":D", ":-D", ";)", ";-)", ":P", ":-P", ":p", ":o", ":O", "<3", "</3", ":'(", ":/", ":|", "XD", "xD", "^^", ":*"];
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace().filter(|w| !FACES.contains(w)) {
        let mut rest = word;
        while let Some(at) = rest.find(':') {
            let named = rest[at + 1..].find(':').map(|n| &rest[at + 1..at + 1 + n]).filter(|n| (n.chars().any(char::is_alphabetic) || matches!(*n, "+1" | "-1")) && n.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '+')));
            match named {
                Some(n) => { out.push_str(&rest[..at]); rest = &rest[at + n.len() + 2..]; }
                None => { out.push_str(&rest[..=at]); rest = &rest[at + 1..]; }
            }
        }
        out.push_str(rest);
    }
    out.retain(|c| !picture(c));
    out
}
fn wordless(text: &str) -> bool { unpictured(text).is_empty() }
/// Does a field that says this of itself hold what was to be written? Editors give the ends of lines back
/// in their own way. Chat boxes make pictures of emojis, and then say nothing of them, or their name.
fn reads_back(want: &str, got: &str) -> bool {
    if got == want || got.trim_end() == want.trim_end() || want.contains('\n') && got.split_whitespace().eq(want.split_whitespace()) { return true; }
    // The day or month of a date: "2" stands there as "02".
    if let (1..=2, 1..=2, Ok(a), Ok(b)) = (want.len(), got.len(), want.parse::<u8>(), got.parse::<u8>()) { return a == b; }
    let bare: String = want.split_whitespace().collect();
    let words = unpictured(want);
    words != bare && !words.is_empty() && words == unpictured(got)
}
#[test]
fn a_field_that_makes_pictures_of_emojis_holds_them() {
    for (want, got) in [("Running late 🙂", "Running late "), ("Running late 🙂", "Running late \u{fffc}"), ("On my way 👍🏽 see you", "On my way :+1::skin-tone-4: see you"), ("Thanks! 🙏\nSam", "Thanks! \nSam"), ("Great :)", "Great \u{1f642}"), ("Great :)", "Great"),
        ("done :tada:", "done 🎉"), ("👨‍👩‍👧 family", "family"), ("a\nb", "a\n\nb"), ("I ❤️ it", "I it"), ("✅ Sent", "Sent"), ("same", "same ")] { assert!(reads_back(want, got), "{want:?} / {got:?}"); }
    for (want, got) in [("Running late 🙂", "Running"), ("Running late 🙂", ""), ("👍", ""), ("Running late", "Runninglate"), ("at 10:30:45", "at 1045"), ("Hello 🙂", "Edit message"), ("ab", "a b"), ("see you :)", "old text see you"), ("ok", "")] { assert!(!reads_back(want, got), "{want:?} / {got:?}"); }
    assert!(wordless("👍") && wordless(":)") && wordless(" \u{fffc} ") && !wordless("ok 👍") && !wordless("10:30"));
}
/// Did this press only lead to where it is done: to a question with "Cancel", or to a form with what is
/// to be chosen first? Then nothing was sent off yet. "Submit review" opens such a box on one site, and
/// the button in it has the same name.
pub(super) fn only_leads(before: &[Node], after: &[Node], pressed: Option<&Node>, app: &str) -> bool {
    let backs = |n: &Node| BACK.contains(&n.name.trim().to_lowercase().as_str());
    let page = |v: &[Node]| -> Vec<(String, String)> { v.iter().filter(|n| !n.toolbar && !(n.role == "text" && n.name.trim().is_empty())).map(|n| (n.role.clone(), n.name.clone())).collect() };
    let (was, now) = (page(before), page(after));
    let new: Vec<&Node> = after.iter().filter(|n| !n.toolbar && n.enabled && !was.iter().any(|w| w.0 == n.role && w.1 == n.name)).collect();
    let decides = |n: &&Node| if n.click { !backs(n) && matches!(risk::assess(&Op::Click, Some(n), &[], app, false), Risk::Ask(_)) } else { !n.edit && n.name.trim_end().ends_with(['?', '？']) };
    if new.iter().any(|n| n.click && backs(n)) && new.iter().any(decides) { return true; }
    let called = |v: &[Node], label: &str| v.iter().filter(|n| n.click && !n.toolbar && n.name == label).count();
    if let Some(p) = pressed.filter(|p| !p.name.trim().is_empty() && after.iter().any(|a| a.key == p.key && a.name == p.name)) {
        if called(after, &p.name) > called(before, &p.name) && new.iter().any(|n| n.layer.is_some() || n.edit || matches!(n.role.as_str(), "radio" | "checkbox")) { return true; }
    }
    // What was written went out: a field for the next one is no form.
    if before.iter().any(|n| n.edit && !n.toolbar && !n.value.trim().is_empty() && after.iter().find(|a| a.key == n.key).is_none_or(|a| a.value.trim().is_empty())) { return false; }
    let mut rest = now;
    let gone = was.iter().filter(|w| match rest.iter().position(|n| n == *w) { Some(i) => { rest.swap_remove(i); false } None => true }).count();
    gone <= 2 && new.iter().any(|n| n.edit || matches!(n.role.as_str(), "radio" | "checkbox" | "switch"))
}

fn inserted(old: &str, text: &str, now: &str) -> bool {
    if old.len() + text.len() != now.len() { return false; }
    if now.strip_prefix(old) == Some(text) { return true; }
    // Any insertion starts within the common prefix and leaves a common suffix.
    // They can overlap, so search once from the earliest possible start.
    let prefix = old.bytes().zip(now.bytes()).take_while(|(a,b)| a == b).count();
    let suffix = old.chars().rev().zip(now.chars().rev()).take_while(|(a,b)| a == b).map(|(c,_)| c.len_utf8()).sum::<usize>();
    let start = old.len() - suffix;
    start <= prefix && now[start..].find(text).is_some_and(|i| start + i <= prefix)
}

pub(super) fn same(a: &[Node], b: &[Node]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.key == y.key && x.same_view(y))
}

/// Steps that start loading something: Return in a field, typing a line ending
/// in Return, or following a link.
pub(super) fn navigation_like(op: &Op, target: Option<&Node>) -> bool {
    match op {
        Op::Key(k) => matches!(k.to_lowercase().as_str(), "return" | "enter"),
        Op::Type(t) => t.ends_with('\n'),
        Op::Click => target.is_some_and(|n| n.role == "link"),
        _ => false,
    }
}
/// A loaded page shows some named content, not only chrome.
pub(super) fn has_content(nodes: &[Node]) -> bool { named(nodes) >= 5 }
fn named(nodes: &[Node]) -> usize { nodes.iter().filter(|n| !n.name.trim().is_empty() || !n.value.trim().is_empty()).count() }
thread_local! {
    static BASELINE: std::cell::RefCell<HashSet<String>> = Default::default();
}
/// Record which nodes differ between two reads taken before acting; the next
/// settle ignores them when deciding whether the view changed and held still.
pub(super) fn note_baseline(a: &[Node], b: &[Node]) {
    let old: HashMap<&str, &Node> = a.iter().map(|n| (n.key.as_str(), n)).collect();
    let keys: HashSet<String> = b.iter().filter(|n| old.get(n.key.as_str()).is_none_or(|o| !o.same_view(n))).map(|n| n.key.clone()).collect();
    // A large difference is a different view (new page or app), not background motion.
    let keys = if keys.len() * 4 > b.len().max(1) { HashSet::new() } else { keys };
    BASELINE.with(|s| *s.borrow_mut() = keys);
}
fn take_baseline() -> HashSet<String> {
    BASELINE.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(key: &str, role: &str, name: &str) -> Node { Node::new(key, role, name, "") }

    struct Awake;
    impl Gate for Awake {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { unreachable!() }
        fn sleep(&self, _: Duration) -> Result<()> { panic!("missed the notification") }
    }

    #[test]
    fn wake_and_check_the_window() {
        use std::sync::{Arc, atomic::{AtomicUsize, Ordering::Relaxed}};
        struct Window(Arc<AtomicUsize>, Arc<AtomicUsize>);
        impl Desktop for Window {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Board".into() }
            fn read(&mut self) -> Result<Vec<Node>> {
                let ready = self.0.fetch_add(1, Relaxed) >= 1;
                Ok(vec![Node { edit: true, focused: ready, ..n("a", "textfield", if ready { "Ready for writing" } else { "Busy" }) }])
            }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn until_change(&mut self, _: Duration, gate: &dyn Gate) -> Result<()> { self.1.fetch_add(1, Relaxed); gate.check() }
        }
        let reads = Arc::new(AtomicUsize::new(0));
        let wakes = Arc::new(AtomicUsize::new(0));
        let mut s = Session::new(Box::new(Window(reads.clone(), wakes.clone())), true);
        let before = vec![Node { edit: true, ..n("a", "textfield", "Busy") }];
        s.adopt(before.clone());
        s.until_typable(None, &Awake).unwrap();
        assert_eq!((reads.swap(0, Relaxed), wakes.swap(0, Relaxed)), (2, 1));
        s.until_moved(Duration::from_secs(1), &Awake).unwrap();
        assert_eq!((reads.swap(0, Relaxed), wakes.swap(0, Relaxed)), (2, 2));
        assert!(s.comes(Duration::from_secs(1), &Awake, |v| v.to_string().contains("Ready for writing")).unwrap());
        assert_eq!((reads.swap(0, Relaxed), wakes.swap(0, Relaxed)), (2, 2));
    }

    #[test]
    fn syncing_checks_identity_once_and_read_checks_again() {
        use std::sync::{Arc, atomic::{AtomicUsize, Ordering::Relaxed}};
        struct Window(Arc<AtomicUsize>);
        impl Desktop for Window {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Board".into() }
            fn read(&mut self) -> Result<Vec<Node>> { panic!("changed process") }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn instance(&self) -> Result<Option<crate::platform::Identity>> {
                Ok(Some(crate::platform::Identity::new(1, self.0.fetch_add(1, Relaxed) as u64, "Board".into(), "1".into())))
            }
        }
        let calls = Arc::new(AtomicUsize::new(0));
        let mut s = Session::new(Box::new(Window(calls.clone())), true);
        s.attached = true;
        s.instance = Some(crate::platform::Identity::new(1, 0, "Board".into(), "1".into()));
        s.sync_instance().unwrap();
        assert_eq!(calls.load(Relaxed), 1);
        assert!(s.read(&Awake).is_err());
        assert!(s.sync_instance().is_err());
    }

    #[test]
    fn focus_is_separate_from_content() {
        let a = n("a", "button", "Sort");
        let mut b = a.clone();
        b.focused = true;
        assert!(a.same_contents(&b) && !a.same_view(&b));
        b.enabled = false;
        assert!(!a.same_contents(&b));
        assert!(!same(&[a], &[]));
    }

    #[test]
    fn a_form_that_opens_is_no_deed() {
        let b = |key: &str, name: &str| Node { click: true, ..n(key, "button", name) };
        let radio = |name: &str| Node { click: true, ..n(name, "radio", name) };
        let field = |name: &str, value: &str| Node { edit: true, value: value.into(), ..n(name, "textarea", name) };
        let page = |more: Vec<Node>| -> Vec<Node> { let mut v = vec![n("h", "heading", "Fix the login"), b("files", "Files changed"), n("t", "text", "+12 lines")]; v.extend(more); v };
        let submit = b("s", "Submit review");
        let leads = |before: Vec<Node>, after: Vec<Node>, pressed: &Node| only_leads(&before, &after, Some(pressed), "Firefox");
        // The box with the choices, and then the real thing.
        let open = || page(vec![submit.clone(), radio("Comment"), radio("Approve"), b("s2", "Submit review")]);
        assert!(leads(page(vec![submit.clone()]), open(), &submit));
        assert!(!leads(open(), page(vec![n("ok", "text", "You approved these changes")]), &b("s2", "Submit review")));
        assert!(!leads(open(), page(vec![submit.clone()]), &b("s2", "Submit review")));
        // "Are you sure?", also where nothing else is left on the screen.
        let sure = vec![n("q", "text", "Delete this file?"), b("c", "Cancel"), b("d2", "Delete")];
        assert!(leads(page(vec![b("d", "Delete")]), sure, &b("d", "Delete")));
        // Merging asks for its message first.
        assert!(leads(page(vec![b("m", "Merge pull request")]), page(vec![field("Commit message", "Merge #12"), b("m2", "Confirm merge")]), &b("m", "Merge pull request")));
        // A message that went out, with a field for the answer under it; one that is followed by others to follow.
        assert!(!leads(page(vec![field("Write a comment", "LGTM"), b("p", "Comment")]), page(vec![field("Write a comment", ""), b("p", "Comment"), n("new", "text", "LGTM"), field("Reply", "")]), &b("p", "Comment")));
        assert!(!leads(page(vec![b("f", "Follow")]), page(vec![b("f", "Following"), b("f1", "Follow"), b("f2", "Follow")]), &b("f", "Follow")));
        assert!(!leads(page(vec![b("o", "Place order")]), vec![n("ok", "heading", "Order placed"), b("c", "Cancel order")], &b("o", "Place order")));
        assert!(!leads(page(vec![b("r", "Request ride")]), page(vec![n("ok", "text", "Finding your driver"), b("c", "Cancel")]), &b("r", "Request ride")));
    }
    #[test]
    fn navigation_steps_are_recognised() {
        let link = n("l", "link", "Next");
        assert!(navigation_like(&Op::Key("Return".into()), None));
        assert!(navigation_like(&Op::Type("site.com\n".into()), None));
        assert!(navigation_like(&Op::Click, Some(&link)));
        assert!(!navigation_like(&Op::Click, Some(&n("b", "button", "Save"))));
        assert!(!navigation_like(&Op::Scroll(1), None));
        assert!(!navigation_like(&Op::Fill("x\n".into()), None));
    }

    #[test]
    fn a_page_needs_content_to_count_as_loaded() {
        let chrome: Vec<Node> = vec![n("a", "button", "Back"), n("b", "textfield", "")];
        assert!(!has_content(&chrome));
        let page: Vec<Node> = (0..6).map(|i| n(&format!("t{i}"), "text", &format!("row {i}"))).collect();
        assert!(has_content(&page));
    }

    #[test]
    fn baseline_flags_nodes_that_were_already_changing() {
        let mut a: Vec<Node> = (0..6).map(|i| n(&format!("s{i}"), "text", "x")).collect();
        let mut b = a.clone();
        a.push(n("ticker", "text", "10"));
        b.push(n("ticker", "text", "11"));
        a.push(n("static", "text", "x"));
        b.push(n("static", "text", "x"));
        note_baseline(&a, &b);
        let got = take_baseline();
        assert!(got.contains("ticker") && !got.contains("static"));
        assert!(take_baseline().is_empty());
        // A whole new view is not motion.
        note_baseline(&[n("a", "text", "1")], &[n("b", "text", "2")]);
        assert!(take_baseline().is_empty());
    }

    #[test]
    fn a_notification_wakes_a_read_but_does_not_prove_a_press() {
        struct Window(usize);
        impl Desktop for Window {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Board".into() }
            fn read(&mut self) -> Result<Vec<Node>> {
                Ok(vec![n("a", "button", if self.0 >= 2 { "Ready" } else { "Start" })])
            }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn until_change(&mut self, _: Duration, gate: &dyn Gate) -> Result<()> { self.0 += 1; gate.check() }
        }
        let mut s = Session::new(Box::new(Window(0)), true);
        let before = s.desk.read().unwrap();
        let (after, verified, _) = s.settle(&before, &Op::Click, None, Some("Ready"), false, &Awake).unwrap();
        assert!(verified && after[0].name == "Ready");
    }

    #[test]
    fn escape_waits_for_the_menu_to_leave() {
        struct Menu(usize);
        impl Desktop for Menu {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Board".into() }
            fn read(&mut self) -> Result<Vec<Node>> {
                Ok(match self.0 {
                    0 | 1 => vec![Node { layer: Some("menu"), ..n("a", "menuitem", "Sort") }],
                    2 => vec![],
                    _ => vec![n("b", "button", "List")],
                })
            }
            fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
                assert!(matches!(op, Op::Key(k) if k == "escape"));
                Ok(())
            }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn until_change(&mut self, _: Duration, gate: &dyn Gate) -> Result<()> {
                self.0 += 1;
                assert!(self.0 <= 3);
                gate.check()
            }
        }
        let mut s = Session::new(Box::new(Menu(0)), true);
        s.menu_open = true;
        s.close_menu(&Awake).unwrap();
        assert_eq!(s.desk.read().unwrap()[0].name, "List");
    }

    #[test]
    fn a_field_that_just_got_focus_needs_no_timer() {
        struct Field(bool);
        impl Desktop for Field {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Board".into() }
            fn read(&mut self) -> Result<Vec<Node>> {
                Ok(vec![Node { focused: self.0, edit: true, ..n("a", "textfield", "Title") }])
            }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn until_change(&mut self, _: Duration, gate: &dyn Gate) -> Result<()> {
                assert!(!self.0, "already focused");
                self.0 = true;
                gate.check()
            }
        }
        for focused in [true, false] {
            let mut s = Session::new(Box::new(Field(focused)), true);
            let before = Field(false).read().unwrap();
            let (now, met, _) = s.settle(&before, &Op::Click, before.first(), None, false, &Awake).unwrap();
            assert!(met && now[0].focused);
        }
    }

    #[test]
    fn settle_keeps_the_stability_check_apart_from_notifications() {
        use std::sync::{Arc, atomic::{AtomicUsize, Ordering::Relaxed}};
        struct HalfList(Arc<AtomicUsize>, Arc<AtomicUsize>);
        impl Desktop for HalfList {
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn app(&self) -> String { "Board".into() }
            fn read(&mut self) -> Result<Vec<Node>> {
                Ok(match self.0.load(Relaxed) {
                    0 => vec![n("a", "button", "Open")],
                    _ => vec![n("a", "button", "Open"), n("b", "text", "Item 1")],
                })
            }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn until_change(&mut self, _: Duration, gate: &dyn Gate) -> Result<()> {
                self.0.fetch_add(1, Relaxed);
                self.1.fetch_add(1, Relaxed);
                gate.check()
            }
        }
        struct CountSleep(AtomicUsize);
        impl Gate for CountSleep {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { unreachable!() }
            fn sleep(&self, _: Duration) -> Result<()> { self.0.fetch_add(1, Relaxed); Ok(()) }
        }
        let step = Arc::new(AtomicUsize::new(0));
        let wakes = Arc::new(AtomicUsize::new(0));
        let gate = CountSleep(AtomicUsize::new(0));
        let mut s = Session::new(Box::new(HalfList(step, wakes.clone())), true);
        let before = vec![n("a", "button", "Open")];
        let (after, verified, _) = s.settle(&before, &Op::Click, None, None, false, &gate).unwrap();
        assert!(verified && after.len() == 2);
        assert_eq!(wakes.load(Relaxed), 1, "only the first wait wakes on notification");
        assert_eq!(gate.0.load(Relaxed), 1, "the stability check must sleep rather than wake on a notification");
    }

    #[test]
    fn a_complete_insertion_takes_one_look() {
        assert!(inserted("ab", "aba", "abaab"));
        assert!(inserted("abX", "aba", "ababaX"));
        assert!(inserted("aβ", "🍎", "a🍎β"));
        assert!(!inserted("abc", "X", "aXdc"));
        assert!(!inserted("abc", "a", "abc"));
        struct Count(std::sync::atomic::AtomicUsize);
        impl Gate for Count {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { Err("unexpected".into()) }
            fn sleep(&self, _: Duration) -> Result<()> { self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed); Ok(()) }
        }
        let mut g = Count(Default::default());
        let mut s = Session::new(Box::<crate::platform::Notes>::default(), true);
        s.observe(None, &g).unwrap();
        for t in ["Pear", " tree"] {
            *g.0.get_mut() = 0;
            let v = s.run(&Step::Type { id: None, text: t.into() }, &g).unwrap();
            assert_eq!(v["verified"], true);
            assert_eq!(*g.0.get_mut(), 0);
        }
    }

    #[test]
    fn return_that_did_nothing_suggests_the_search_button() {
        let mut s = Session::new(Box::<crate::platform::Notes>::default(), true);
        struct Allow;
        impl Gate for Allow {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
        }
        s.observe(None, &Allow).unwrap();
        let v = s.run(&Step::Key { keys: "enter".into() }, &Allow).unwrap();
        assert!(v["note"].as_str().unwrap().contains("Search button"), "{v}");
    }
}

fn click_change(was: &crate::capture::shot::Thumb, p: &crate::capture::shot::Thumb, area: Option<((f64,f64),f64)>) -> bool {
    was.diff(p, area) > 0.002 || area.is_some() && was.diff(p, None) > 0.002
}

#[test]
fn distant_click_candidate() {
    use crate::capture::shot::Thumb;
    let was = Thumb { w: 400, h: 40, px: vec![0;16000] };
    let mut now = was.clone();
    for row in now.px.chunks_mut(400) { row[300..350].fill(255); }
    assert!(click_change(&was,&now,Some(((0.05,0.5),0.1))));
}
