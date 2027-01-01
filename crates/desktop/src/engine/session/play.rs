//! Handing the window over to live control (see `engine::live`), and what that may not touch.
use super::*;

impl Session {
    /// Eyes and hands of their own for the window in front. `asked`: the person's words are about
    /// playing or drawing. Then nothing has to be asked: plain keys and clicks in that one window,
    /// which end the moment they touch their own keyboard. Otherwise they are asked, once an app.
    pub fn hands(&mut self, asked: bool, gate: &dyn Gate) -> Result<Box<dyn Hands>> { self.hands_for(asked, true, gate) }
    /// Without `keys` only the mouse is used: where the cursor is does not matter then.
    pub(super) fn hands_for(&mut self, asked: bool, keys: bool, gate: &dyn Gate) -> Result<Box<dyn Hands>> {
        if self.unconfirmed { return Err("Blocked: unconfirmed speech.".into()); }
        gate.check()?;
        if self.mode != Mode::Run { return Err("Nothing is played in a preview.".into()); }
        if keys { self.focus_free(gate)?; }
        let app = self.desk.app();
        if risk::works_by_keys(&app) { return Err(format!("{} is no app to play in: plain keys write, send or run things there.", self.app_name())); }
        let why = if self.approve == Approve::All { Some("Approval is on for every step") }
            else if self.ordered() { Some("Text on this screen tries to give Openfall orders") }
            else if !asked && !self.own() { Some("You did not ask for playing or drawing in so many words") } else { None };
        // Nobody is asked in auto mode: their own words say that it is to be played or drawn here, or they do not.
        let why = match why { Some(why) if self.alone() => if asked { None } else { return Err(format!("Not sent: {why}. {}", super::consent::NEVER)) }, why => why };
        if let Some(why) = why.filter(|_| !self.played.contains(&self.app_name())) {
            self.show.step(self.steps, if keys { "Play here" } else { "Work here" }, "ask");
            let (what, how) = if keys { ("Let Openfall play here?", "Press plain keys and use its own mouse in this window, many times a second, until you stop it or touch your keyboard") }
                else { ("Let Openfall draw or type here?", "Draw with its own mouse, or type the words that are shown, in this window, until you stop it or touch your keyboard") };
            let words = if self.own() { format!("Something here tries to give me orders. {}", if keys { "Play here anyway?" } else { "Work here anyway?" }) } else { what.to_string() };
            gate.confirm(&words, &clip(&app, 100), &review_text(how, &app, why)?).map_err(|e| format!("Denied: {e}"))?;
        }
        self.played.insert(self.app_name());
        if !self.demo { self.begin_acting()?; }
        self.check_instance()?;
        self.input_target(None)?;
        let hands = self.desk.hands()?;
        // The picture and what was read from it are about to be out of date.
        self.ocr.clear();
        self.shot = None;
        Ok(hands)
    }

    /// Look at the controls again. With the cursor in a text field, keys would write there.
    pub fn focus_free(&mut self, gate: &dyn Gate) -> Result<()> {
        let nodes = self.read(gate)?;
        self.adopt(nodes);
        match self.nodes.iter().find(|n| n.focused && n.edit && !n.toolbar) {
            // Where a game asks for an answer, that is where it goes.
            Some(n) if self.answers().is_some_and(|a| a.key == n.key) => Ok(()),
            Some(n) => Err(format!("The cursor is in the text field {:?}: keys would write there. Click on the game first.", clip(&n.name, 60))),
            None => Ok(()),
        }
    }

    /// The one field in which a game or a test takes its answers: "What was the number?". Not where something
    /// is looked for, or where words would go to people, and nothing about the person themself.
    pub fn answers(&self) -> Option<&Node> {
        if !self.playing && !crate::agent::guard::live(&self.user_request) { return None; }
        let mut fields = self.nodes.iter().filter(|n| n.edit && !n.toolbar);
        let one = fields.next().filter(|_| fields.next().is_none())?;
        let about = format!(" {} ", one.name.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " "));
        let theirs = ["name", "email", "e mail", "mail", "phone", "address", "username", "user", "login", "password", "card", "code", "search", "message", "comment", "post", "reply", "url", "nickname"].iter().any(|k| about.contains(&format!(" {k} ")));
        (one.enabled && !theirs && !risk::secret(one) && !risk::lookup_field(one) && self.may_copy().is_ok()).then_some(one)
    }
    /// A calculator, or whatever else has a button for each digit and no field to write into.
    pub fn number_keys(&self) -> bool {
        !self.nodes.iter().any(|n| n.edit && !n.toolbar)
            && (b'0'..=b'9').all(|d| self.nodes.iter().any(|n| n.click && n.enabled && n.name.trim().as_bytes() == [d]))
    }
    /// May a program write here? Into the field for answers; and where there is no field at all, and nothing by
    /// which words would go to people, keys do no more than the keys of a game do: a field that comes up then is
    /// the game's own.
    pub fn may_write(&self) -> bool {
        self.answers().is_some() || (self.playing || crate::agent::guard::live(&self.user_request)) && self.in_browser() && !self.nodes.iter().any(|n| n.edit && !n.toolbar) && self.may_copy().is_ok()
    }
    /// Is this the button that begins the game?
    pub fn begins(&self, id: usize) -> bool { self.nodes.get(id).is_some_and(crate::agent::guard::starts) }
    /// Is there one?
    pub fn can_begin(&self) -> bool { self.nodes.iter().any(crate::agent::guard::starts) }
    /// Its one button to play: with several of them it is a list of games, and somebody has to choose.
    pub fn one_to_play(&self) -> bool { self.nodes.iter().filter(|n| crate::agent::guard::play_button(n)).count() == 1 }
    /// Is there a link with just this name? Then it leads away from here.
    pub fn leads_away(&self, name: &str) -> bool { let plain = |s: &str| s.trim().to_lowercase(); self.nodes.iter().any(|n| n.role == "link" && plain(&n.name) == plain(name)) }
    /// Somewhere on the page words can be written: keys that are only tried out would end up there.
    pub fn takes_words(&self) -> bool { self.nodes.iter().any(|n| n.edit && !n.toolbar) }
    /// A drawing in the middle of a game, written for the picture `from`. What came of it, in words.
    pub fn sketch_now(&mut self, line: &str, from: ([f64; 4], usize, usize), gate: &dyn Gate) -> Result<String> {
        self.run(&Step::Look, gate)?;
        let line = self.moved_over(line, from);
        let step = crate::engine::lines::parse(&line).ok_or("not a sketch")??.step(&|_, _| Err("a sketch has no such target".into()))?;
        self.sketched.fresh();
        let v = self.run(&step, gate)?;
        Ok(v["note"].as_str().unwrap_or("drawn").to_string())
    }
    /// Whether what they work with is in front of all others.
    pub fn is_front(&self) -> bool { self.desk.in_front() }
    /// Lines that were written for a picture of live control, for the screenshot there is now: the box of a
    /// sketch lies elsewhere in that one.
    pub fn moved_over(&self, line: &str, (place, w, h): ([f64; 4], usize, usize)) -> String {
        let Some(shot) = self.shot.as_ref().filter(|_| w > 0 && h > 0 && line.trim_start().starts_with("sketch ")) else { return line.into() };
        let mut parts = line.trim_start().splitn(6, char::is_whitespace);
        let (Some(verb), numbers) = (parts.next(), (0..4).filter_map(|_| parts.next()?.trim_end_matches(',').parse::<f64>().ok()).collect::<Vec<_>>()) else { return line.into() };
        let (&[x, y, bw, bh], Some(rest)) = (numbers.as_slice(), parts.next()) else { return line.into() };
        let (kx, ky) = (shot.size.0 as f64 / shot.rect[2], shot.size.1 as f64 / shot.rect[3]);
        let (px, py) = (place[2] / w as f64, place[3] / h as f64);
        format!("{verb} {:.0} {:.0} {:.0} {:.0} {rest}", (place[0] + x * px - shot.rect[0]) * kx, (place[1] + y * py - shot.rect[1]) * ky, bw * px * kx, bh * py * ky)
    }
    /// A button that hands in such an answer.
    pub(super) fn hands_in(&self, n: &Node) -> bool {
        n.click && !n.edit && n.role != "link" && matches!(n.name.trim().to_lowercase().as_str(), "submit" | "submit answer" | "check" | "check answer" | "answer" | "guess" | "enter" | "ok") && self.answers().is_some()
    }

    /// Controls that these hands leave alone, in global points: what is asked about first, what
    /// leads away from here, and fields.
    pub fn fences(&self) -> Vec<[f64; 4]> {
        let (app, flagged, browser) = (self.desk.app(), self.ordered(), crate::platform::is_browser(&self.app_name()));
        let page = self.desk.view().or(self.window).map_or(f64::MAX, |r| r[2] * r[3]);
        let answer = self.answers().map(|n| n.key.clone());
        self.nodes.iter().filter(|n| (n.click || n.edit) && answer.as_ref() != Some(&n.key) && !self.hands_in(n)).filter_map(|n| n.rect.map(|r| (n, r)))
            // What is as large as the page is the game itself.
            .filter(|(n, r)| r[2] * r[3] < page * 0.4 && (n.edit || browser && n.role == "link" || !matches!(risk::assess(&Op::Click, Some(n), &self.nodes, &app, flagged), Risk::Safe)))
            .map(|(_, r)| r).collect()
    }
    /// How much there is to read or to press on the page.
    pub fn written(&self) -> usize { self.nodes.iter().filter(|n| !n.toolbar && !n.name.trim().is_empty()).count() }
    pub fn in_browser(&self) -> bool { crate::platform::is_browser(&self.app_name()) }
}
