//! Tabs: one that is there already is used again, one that was only read is led on, and none piles up.
use super::*;

/// "(3) Feed | LinkedIn - Mozilla Firefox": the parts of a title, without what is counted.
fn parts(title: &str) -> Vec<String> {
    let t = title.trim();
    let t = t.strip_prefix('(').and_then(|r| r.split_once(')')).filter(|(n, _)| n.trim_end_matches('+').chars().all(|c| c.is_ascii_digit())).map_or(t, |(_, rest)| rest);
    [" | ", " - ", " — ", " – ", " · "].iter().fold(vec![t.to_string()], |all, by| all.iter().flat_map(|p| p.split(by).map(String::from).collect::<Vec<_>>()).collect()).iter()
        .map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect()
}
/// Does the title of a tab name this site as its own: "Feed | LinkedIn" for linkedin.com? Not "How to use LinkedIn".
fn of_site(title: &str, host: &str) -> bool {
    let host = host.trim_start_matches("www.").to_lowercase();
    let Some(name) = host.split('.').next().filter(|n| n.len() > 2) else { return false };
    parts(title).iter().any(|p| *p == host || p.replace(' ', "") == *name)
}

impl Session {
    /// What the page in front calls itself.
    fn title(&self) -> String { self.desk.app().split_once(" — ").map(|(_, t)| t.to_string()).unwrap_or_default() }
    fn is_our_title(&self, title: &str) -> bool { !title.trim().is_empty() && self.our_tabs.contains(title.trim()) }
    /// The page in front stands in a tab that this task opened.
    pub(super) fn note_our_tab(&mut self) {
        let t = self.title().trim().to_string();
        if !t.is_empty() && crate::platform::is_browser(&self.app_name()) { self.our_tabs.insert(t); }
    }
    /// What a step led to from such a tab is in one too, unless the step may have gone to another tab.
    pub(super) fn follow_our_tab(&mut self, step: &Step, before: &str) {
        let leaves = matches!(step, Step::Key { .. } | Step::ClickAt { .. } | Step::Gesture { .. } | Step::GestureAt { .. } | Step::Goto { .. } | Step::Open { .. } | Step::Run { .. } | Step::Menu { .. });
        // Closed: what stands in front now is another one, and may be the person's.
        if matches!(step, Step::Key { keys } if matches!(keys.to_lowercase().replace(' ', "").as_str(), "cmd+w" | "ctrl+w" | "command+w")) { self.our_tabs.remove(before.trim()); }
        if !leaves && self.is_our_title(before) { self.note_our_tab(); }
    }
    pub(super) fn title_now(&self) -> String { self.title() }
    /// Is this one of the tabs that this task opened? With more than one of them, the model is told which there are.
    pub(super) fn our_tab(&self, n: &Node) -> bool { self.our_tabs.len() > 1 && n.toolbar && n.role == "tab" && self.is_our_title(&n.name) }

    /// Has something been written on this page, that leaving it would lose?
    fn holds_writing(&self) -> bool {
        self.nodes.iter().any(|n| n.edit && !n.toolbar && matches!(n.role.as_str(), "textfield" | "textarea") && !n.value.trim().is_empty() && !n.name.to_lowercase().contains("search"))
    }
    /// Do they want one more, or some to look at beside each other?
    fn wants_more_tabs(&self) -> bool {
        let r = format!(" {} ", self.user_request.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " "));
        self.keep_tabs || self.passing || [" new tab ", " another tab ", " second tab ", " separate tab ", " separate tabs ", " new tabs ", " new window ", " compare ", " comparison ", " side by side ", " versus ", " vs ", " difference between ", " in tabs ", " keep them open ", " leave them open ", " keep it open "].iter().any(|k| r.contains(k))
    }
    /// May the page in front be led to another address in its own tab?
    pub(super) fn may_lead_on(&self) -> bool { !self.wants_more_tabs() && !self.holds_writing() }
    /// The tab in front was opened by this task only to read there: the next site can take its place.
    pub(super) fn reads_on_here(&self, browser: &str) -> bool {
        self.attached && self.app_name().eq_ignore_ascii_case(browser) && self.is_our_title(&self.title()) && self.may_lead_on()
    }
    /// Bring the one tab to the front that has this site already. False when there is none, or more than one.
    pub(super) fn to_tab_of(&mut self, host: &str, gate: &dyn Gate) -> Result<bool> {
        if self.wants_more_tabs() { return Ok(false); }
        let there: Vec<usize> = (0..self.nodes.len()).filter(|&i| { let n = &self.nodes[i]; n.toolbar && n.role == "tab" && of_site(&n.name, host) }).collect();
        let [i] = there[..] else { return Ok(false) };
        let was = self.title();
        let back = self.nodes.iter().position(|n| n.toolbar && n.role == "tab" && n.name.trim() == was.trim());
        if self.desk.perform(Some(i), &Op::Click).is_err() { return Ok(false); }
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(900) {
            gate.sleep(Duration::from_millis(80))?;
            let nodes = self.peek(gate)?;
            self.adopt(nodes);
            if self.on_site(host) { return Ok(true); }
        }
        // It only called itself so. Back to where it was.
        if let Some(i) = back.filter(|_| self.title() != was) { let _ = self.desk.perform(Some(i), &Op::Click); let nodes = self.peek(gate)?; self.adopt(nodes); }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tab_says_whose_it_is() {
        for (t, h) in [("(3) Feed | LinkedIn", "linkedin.com"), ("Ana Li | LinkedIn", "www.linkedin.com"), ("LinkedIn", "linkedin.com"), ("Inbox (2) - ana@x.example - Gmail", "gmail.com"), ("Google Drive", "googledrive.com")] { assert!(of_site(t, h), "{t}"); }
        for (t, h) in [("How to use LinkedIn", "linkedin.com"), ("LinkedIn tips - Medium", "linkedin.com"), ("X", "x.com"), ("Jobs", "linkedin.com")] { assert!(!of_site(t, h), "{t}"); }
    }
}
