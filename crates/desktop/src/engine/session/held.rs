use super::*;

impl Drop for Session {
    fn drop(&mut self) {
        self.private.hidden.store(false, std::sync::atomic::Ordering::SeqCst);
        let _ = self.release_all();
    }
}

impl Session {
    pub(super) fn with_held(&self, risk: Risk) -> Risk {
        // What the person asked for needs no question because a key is down: see `consent`.
        if self.own() { return risk; }
        if self.held.is_empty() {
            return match risk {
                Risk::Safe if self.approve == Approve::All => Risk::Ask("Approval is on for every step".into()),
                _ => risk,
            };
        }
        match risk {
            Risk::Block(_) => risk,
            Risk::Ask(reason) => Risk::Ask(format!("{reason}. Held inputs: {:?}", self.held)),
            Risk::Safe => Risk::Ask(format!("Held inputs: {:?}", self.held)),
        }
    }

    pub(super) fn release(&mut self, key: Option<&str>) -> Result<()> {
        // Release even after losing the window, or a physical modifier stays down.
        match key {
            Some(k) => self.desk.held_key(k, false),
            None => self.desk.held_mouse(None),
        }?;
        Ok(())
    }

    pub fn release_all(&mut self) -> Result<()> {
        for i in (0..self.held.len()).rev() {
            let key = self.held[i].clone();
            if self.release(key.as_deref()).is_ok() { self.held.remove(i); }
        }
        if self.held.is_empty() { Ok(()) } else { Err("Could not release held input. Release it manually.".into()) }
    }

    pub(super) fn hold(&mut self, down: bool, key: Option<String>, id: Option<usize>, text: &str, gate: &dyn Gate) -> Result<Value> {
        let key = key.map(|k| match k.as_str() {
            "meta" if cfg!(target_os = "macos") => "cmd".into(),
            "cmd" if !cfg!(target_os = "macos") => "ctrl".into(),
            _ => k,
        });
        if let Some(k) = &key {
            if id.is_some() || !matches!(k.as_str(), "shift" | "ctrl" | "alt" | "cmd" | "meta") {
                return Err("Hold one modifier or a mouse target".into());
            }
        }
        let held = self.held.iter().position(|k| k == &key);
        if !down && self.mode == Mode::Run {
            let i = held.ok_or("Input is not held")?;
            self.release(key.as_deref())?;
            self.held.remove(i);
            return Ok(json!({"verified":true}));
        }
        if held.is_some() { return Err("Already held".into()); }
        let before = self.nodes.clone();
        let node = id.map(|i| self.index(i).map(|j| &before[j])).transpose()?;
        let op = key.clone().map(Op::Key).unwrap_or(Op::Click);
        let subject = node.or_else(|| before.iter().find(|n| n.focused));
        let verdict = self.with_held(risk::assess(&op, subject, &before, &self.app(), self.ordered() && !self.own()));
        let mut at = None;
        if let Some(n) = node {
            let rect @ [x,y,w,h] = n.rect.ok_or("Missing target bounds")?;
            if !rect.iter().all(|v| v.is_finite()) || w <= 0. || h <= 0. { return Err("Invalid bounds".into()); }
            at = Some((x+w/2., y+h/2.));
            self.show.aim(rect, text);
        } else if down && key.is_none() { return Err("Missing mouse id".into()); }
        if let Risk::Block(why) = verdict { return Err(format!("Blocked: {why}")); }
        // It stays down until it is let go, which for others than the person is a question by itself.
        let verdict = match verdict { Risk::Safe if !self.own() => Risk::Ask("Input remains down until released".into()), v => v };
        let course = { let app = self.app(); self.course(verdict, stakes::Step { label: node.map(risk::label).or(key.as_deref()).unwrap_or(""), node, screen: &before, app: &app, ..Default::default() }) };
        if self.mode != Mode::Run { return self.preview(&before, &course.risk(), gate); }
        let target = node.map(review_target).transpose()?.unwrap_or_default();
        if self.cleared(course, &format!("{} {target}", visible(text)), text, gate)? && self.read(gate)? != before { return Err("Window changed during approval".into()); }
        self.check_instance()?;
        self.input_target(id.map(|id| self.index(id)).transpose()?)?;
        match &key {
            Some(k) => self.desk.held_key(k, true)?,
            None => self.desk.held_mouse(at)?,
        }
        self.held.push(key);
        Ok(json!({"verified":true}))
    }

}
