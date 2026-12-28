//! Keeps a plan aimed at the right controls while the screen moves.
//!
//! A model plans several steps against one list of controls. Often the first step redraws the
//! page, and the app hands out new controls for the very same things. Stopping there costs a
//! turn for every click. So each control the model was told about is remembered by what it is:
//! its kind, its name and, when several share a name, what it sits next to. A later step finds
//! it again by that. It must be the only match; anything else goes back to the model.
use super::*;
use super::sight::{neighbour, singles, titles};

/// What a control was when the model was told about it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Told {
    role: String,
    name: String,
    near: Option<String>,
    row_value: Option<String>,
}

/// Repeated controls that get told apart, for each name.
const MOST: usize = 60;

/// For each control that shares its kind and name with others: what it sits next to.
pub(super) fn owners(nodes: &[Node]) -> Vec<Option<String>> {
    let mut out = vec![None; nodes.len()];
    let mut groups: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.click && !n.edit && !n.toolbar && n.rect.is_some_and(|r| r[2] > 1. && r[3] > 1.) {
            groups.entry((&n.role, n.name.trim())).or_default().push(i);
        }
    }
    groups.retain(|_, g| (2..=MOST).contains(&g.len()));
    if groups.is_empty() { return out; }
    let labels: Vec<(String, [f64; 4])> = nodes.iter()
        .filter(|n| !n.toolbar && !n.edit && !n.name.trim().is_empty())
        .filter_map(|n| n.rect.map(|r| (n.name.trim().to_owned(), r))).collect();
    let singles = singles(&labels);
    for g in groups.values() {
        let rects: Vec<_> = g.iter().filter_map(|&i| nodes[i].rect).collect();
        // Controls of one kind are nearly always of one height, so this is worked out once.
        let mut known: Option<(f64, Vec<_>)> = None;
        for (&i, r) in g.iter().zip(&rects) {
            if known.as_ref().is_none_or(|k| k.0 != r[3]) { known = Some((r[3], titles(r[3], &rects, &singles))); }
            out[i] = neighbour(*r, &rects, &known.as_ref().unwrap().1, nodes).map(|n| n.says);
        }
    }
    out
}

impl Node {
    pub(super) fn check_item(&self, now: &Node) -> Result<()> {
        if self.list_item() && (!now.list_item() || !self.same_contents(now)) {
            return Err("That list item changed. Look again before pressing it.".into());
        }
        Ok(())
    }

    pub(super) fn list_item(&self) -> bool {
        !self.edit && matches!(self.role.as_str(), "row" | "cell" | "treeitem" | "listitem")
    }
}

impl Session {
    /// Remember what every id on the list stands for. Called when the list goes to the model.
    pub fn note_told(&mut self) {
        let near = owners(&self.nodes);
        // While the person has another conversation in front, what was seen of the watched one still counts.
        if !self.strayed() { self.shown.clone_from(&self.nodes); }
        for ((id, n), near) in self.node_ids.iter().zip(&self.nodes).zip(near) {
            self.told.insert(*id, Told { role: n.role.clone(), name: n.name.clone(), near, row_value: n.list_item().then(|| n.value.clone()) });
        }
    }

    /// A local switch shortcut has no model turn to remember its unique name.
    pub(super) fn remember_switch(&mut self, id: usize, n: &Node) {
        if !self.told.contains_key(&id) && self.nodes.iter().filter(|x| x.role == n.role && x.name == n.name).count() == 1 {
            self.told.insert(id, Told { role: n.role.clone(), name: n.name.clone(), near: None, row_value: None });
        }
    }

    /// The control the model meant by `id`, on the screen as it is now. None when it is gone
    /// or cannot be told from another one.
    pub fn follow(&self, id: usize) -> Option<usize> {
        let at = self.index(id).ok();
        let Some(told) = self.told.get(&id) else { return (at.is_some() || self.seen(id).is_some()).then_some(id) };
        // Virtual lists reuse handles as they scroll. A row's value can be its only title.
        let row = matches!(told.role.as_str(), "row" | "cell" | "treeitem" | "listitem");
        let like = |n: &Node| n.role == told.role && n.name == told.name
            && told.row_value.as_ref().is_none_or(|v| n.list_item() && *v == n.value);
        let same: Vec<usize> = (0..self.nodes.len()).filter(|&i| like(&self.nodes[i])).collect();
        let still = at.is_some_and(|i| like(&self.nodes[i]));
        if told.near.is_none() {
            if still { return Some(id); }
            // Nothing to know it by but its place: only the app's own word for it counts.
            return match same.as_slice() {
                [i] if self.nodes[*i].click && matches!(told.role.as_str(), "button" | "link" | "tab") => self.click_by_old_label(id),
                [i] if !told.name.trim().is_empty() => Some(self.node_ids[*i]),
                // Its name changed with its state: "Play" became "Pause".
                // A text that reads otherwise is another one: the rows of a long list are used again and again.
                _ if row => None,
                _ => at.filter(|&i| self.nodes[i].role == told.role && (self.nodes[i].click || self.nodes[i].edit)).map(|_| id),
            };
        }
        // One of several alike. "Archive" beside one letter must never become "Archive" beside another.
        let near = owners(&self.nodes);
        let sure = |s: &Option<String>| s.as_ref().is_some_and(|s| s.starts_with("beside "));
        let mine: Vec<usize> = same.iter().copied().filter(|&i| near[i] == told.near).collect();
        match mine.as_slice() {
            [i] => Some(self.node_ids[*i]),
            [] if still && !(sure(&told.near) && at.is_some_and(|i| sure(&near[i]))) => Some(id),
            // The last one left has nothing to be told apart from any more; its place decides.
            _ if still && mine.contains(&at.unwrap()) => Some(id),
            _ => None,
        }
    }
    // An old number can stand for a unique label, never for a new consequential action.
    pub fn click_by_old_label(&self, id: usize) -> Option<usize> {
        let t = self.told.get(&id)?;
        if t.name.trim().is_empty() || !matches!(t.role.as_str(), "button" | "link" | "tab") { return None; }
        let mut same = self.nodes.iter().enumerate().filter(|(_, n)| n.role == t.role && n.name == t.name);
        let (i, n) = same.next()?;
        if same.next().is_some() || !n.enabled || n.toolbar || n.layer.is_some() { return None; }
        let label = risk::folded(&n.name);
        // A row action must stay with its owner. Only navigation may lose that context.
        if t.near.is_some() && t.role == "button" && !matches!(label.split_whitespace().next()?, "view" | "details" | "show" | "open" | "more" | "next" | "back") { return None; }
        if crate::engine::acts::act(&label, false).is_some() || risk::orders(n)
            || !self.harmless_click(self.node_ids[i]) { return None; }
        Some(self.node_ids[i])
    }

    /// The button that the model was told about, by its name, when there was one of that name alone.
    pub fn button_told(&self, id: usize) -> Option<String> { self.told.get(&id).filter(|t| t.near.is_none() && !t.name.trim().is_empty()).map(|t| t.name.clone()) }
    pub fn owner_of_click(&self, old: usize, id: usize) -> Option<(String, String, String)> {
        let t = self.told.get(&old)?;
        let title: String = serde_json::from_str(t.near.as_ref()?.strip_prefix("beside ")?).ok()?;
        (self.name(id) == t.name && self.shown.iter().any(|n| n.name == title)).then(|| (self.app(), t.name.clone(), title))
    }

    pub fn rows_gone(&mut self, rows: &[(String, String, String)], gate: &dyn Gate) -> Result<bool> {
        if self.on_the_way() { return Ok(false); }
        let gone = |s: &Self| s.truncation.loading != Some(true) && !s.nodes.iter().any(|n| n.layer == Some("dialog"))
            && (rows.len() == 1 || s.leads_on().is_none()) && rows.iter().all(|(app, name, title)| *app == s.app()
                && s.nodes.iter().any(|n| n.click && n.name == *name) && !s.nodes.iter().any(|n| n.name == *title));
        if !self.just_read() || !gone(self) {
            let Ok(now) = self.sync_instance().and_then(|_| self.read(gate)) else { gate.check()?; return Ok(false) };
            self.adopt(now);
        }
        Ok(gone(self))
    }
    /// Can the one button of this name be pressed now?
    pub fn has_button(&self, name: &str) -> bool { self.nodes.iter().filter(|n| n.click && !n.toolbar && n.name == name).count() == 1 }
    /// Is this still the control the model was told about, name and all?
    pub fn unchanged(&self, id: usize) -> bool {
        if self.key_of(id).is_some() { return true; }
        self.follow(id).and_then(|now| self.index(now).ok()).zip(self.told.get(&id))
            .is_some_and(|(i, t)| self.nodes[i].role == t.role && self.nodes[i].name == t.name)
    }
    /// What the control stands beside, or did when the model was told about it: the last one left has no other to be told from.
    pub fn told_beside(&self, id: usize) -> Option<String> { self.owner(id).or_else(|| self.told.get(&id).and_then(|t| t.near.clone())) }
    /// What a control sits next to, when others share its name.
    pub(super) fn owner(&self, id: usize) -> Option<String> {
        let i = self.index(id).ok()?;
        let n = &self.nodes[i];
        self.nodes.iter().enumerate().any(|(k, o)| k != i && o.role == n.role && o.name == n.name)
            .then(|| owners(&self.nodes).swap_remove(i)).flatten()
    }
    /// Does a second press undo the first (a switch), or do it once more (one more in the cart)?
    pub fn counts(&self, id: usize) -> bool {
        self.index(id).is_ok_and(|i| {
            let n = &self.nodes[i];
            let name = n.name.trim().to_lowercase();
            matches!(n.role.as_str(), "switch" | "checkbox") || name == "add" || name.starts_with("add to ")
        })
    }
    /// What it is called, and the mark by which it is known again.
    pub fn name(&self, id: usize) -> String { self.index(id).map(|i| self.nodes[i].name.clone()).unwrap_or_default() }
    pub fn key(&self, id: usize) -> String { self.index(id).map(|i| self.nodes[i].key.clone()).unwrap_or_default() }
    pub fn value(&self, id: usize) -> String { self.index(id).map(|i| self.nodes[i].value.clone()).unwrap_or_default() }
    /// The field that has the cursor.
    pub fn cursor_in(&self) -> Option<usize> { self.nodes.iter().position(|n| n.edit && n.focused).map(|i| self.node_ids[i]) }
    /// Is this a field to write in?
    pub fn is_field(&self, id: usize) -> bool {
        self.index(id).is_ok_and(|i| self.nodes[i].edit || super::targets::boxy(&self.nodes[i]))
    }
}

impl Step {
    /// The same step with every id passed through `f`. False when one of them has no answer.
    pub fn retarget(&mut self, f: &dyn Fn(usize) -> Option<usize>) -> bool {
        let mut ids: Vec<&mut usize> = vec![];
        match self {
            Step::Click { id, .. } | Step::Fill { id, .. } | Step::Focus { id } | Step::Point { id, .. } | Step::Zoom(id) => ids.push(id),
            Step::Gesture { id, to, .. } => { ids.push(id); ids.extend(to.as_mut()); }
            Step::Type { id, .. } | Step::Scroll { id, .. } | Step::Hold { id, .. } | Step::Menu { id, .. } => ids.extend(id.as_mut()),
            Step::Draw { a, b, .. } => for p in [a, b] { if let Some(Anchor::Id(id)) = p { ids.push(id); } },
            _ => {}
        }
        ids.into_iter().all(|id| match f(*id) { Some(n) => { *id = n; true } None => false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(key: &str, role: &str, name: &str, x: f64, y: f64) -> Node {
        let mut n = Node::new(key, role, name, "");
        n.click = role == "button";
        n.rect = Some([x, y, 90., 20.]);
        n
    }
    fn mail(gen: usize, names: &[&str]) -> Vec<Node> {
        names.iter().enumerate().flat_map(|(i, n)| {
            let y = 100. + 40. * i as f64;
            [at(&format!("t{gen}-{i}"), "text", n, 10., y), at(&format!("b{gen}-{i}"), "button", "Archive", 300., y)]
        }).chain([at(&format!("n{gen}"), "button", "Next page", 10., 900.)]).collect()
    }
    fn session(nodes: Vec<Node>) -> Session {
        let mut s = Session::new(Box::new(crate::platform::Notes::default()), true);
        s.adopt(nodes);
        s.note_told();
        s
    }

    #[test]
    fn controls_with_one_name_say_what_they_belong_to() {
        assert_eq!(owners(&mail(0, &["Deals of the week", "Mum: dinner"]))[1].as_deref(), Some("beside \"Deals of the week\""));
        assert!(owners(&mail(0, &["Deals of the week"])).iter().all(Option::is_none), "one of a kind needs no help");
        let s = session(mail(0, &["Deals of the week", "Mum: dinner"]));
        assert_eq!(s.control_rows()[1], "#2 button \"Archive\" beside \"Deals of the week\"");
    }

    #[test]
    fn a_full_page_is_worked_out_at_once() {
        let names: Vec<String> = (0..60).map(|i| format!("Dish number {i} of the long menu")).collect();
        let mut page = mail(0, &names.iter().map(String::as_str).collect::<Vec<_>>());
        for i in 0..260 { page.push(at(&format!("x{i}"), "text", &format!("Words {i} about food"), 500., 60. + 9. * i as f64)); }
        let begun = Instant::now();
        assert!(owners(&page)[1].as_deref().is_some_and(|o| o.contains("Dish number 0")), "{:?}", owners(&page)[1]);
        let took = begun.elapsed() / 2;
        println!("owners of a full page: {took:?}");
        assert!(took < Duration::from_millis(if cfg!(debug_assertions) { 200 } else { 20 }), "{took:?}");
    }

    #[test]
    fn a_plan_survives_a_redrawn_page() {
        let mut s = session(mail(0, &["Deals", "Mum: dinner", "Digest"]));
        let (mum, digest, next) = (s.node_ids[3], s.node_ids[5], s.node_ids[6]);
        // The first letter is gone and the app handed out new controls for all the others.
        s.adopt(mail(1, &["Mum: dinner", "Digest"]));
        assert_eq!(s.follow(digest), Some(s.node_ids[3]));
        assert_eq!(s.follow(mum), Some(s.node_ids[1]));
        assert_eq!(s.follow(next), Some(s.node_ids[4]));
        // Its letter is gone: nothing else may stand in for it.
        s.adopt(mail(2, &["Mum: dinner", "Recipes"]));
        assert_eq!(s.follow(digest), None);
    }

    #[test]
    fn batch_replay_old_number() {
        for name in ["Details", "Pay", "Send", "Delete", "Submit", "Archive"] {
            let mut unique = session(vec![at("old", "button", name, 20., 30.)]);
            let old_id = unique.node_ids[0];
            unique.adopt(vec![at("new", "button", name, 50., 50.)]);
            assert_eq!(unique.follow(old_id).is_some(), matches!(name, "Details" | "Archive"), "{name}");
            let mut old = mail(0, &["First", "Second"]);
            for i in [1,3] { old[i].name = name.into(); }
            let mut s = session(old);
            let id = s.node_ids[1];
            let button = at("new", "button", name, 50., 50.);
            s.adopt(vec![button.clone()]);
            assert_eq!(s.click_by_old_label(id).is_some(), name == "Details", "{name}");
            s.adopt(vec![button, at("other", "button", name, 50., 90.)]);
            assert_eq!(s.click_by_old_label(id), None);
            s.adopt(vec![at("tab", "tab", name, 50., 50.)]);
            assert_eq!(s.click_by_old_label(id), None);
        }
    }

    #[test]
    fn a_reused_control_is_not_taken_for_the_old_one() {
        let mut s = session(mail(0, &["Deals", "Mum: dinner", "Digest"]));
        let deals = s.node_ids[1];
        // Same handles, but the list moved up: the first button now belongs to another letter.
        s.adopt(mail(0, &["Mum: dinner", "Digest", "Recipes"]));
        assert_eq!(s.follow(deals), None);
    }

    #[test]
    fn recycled_rows_follow_the_item_instead_of_the_slot() {
        let item = |key, title, value| Node { click: true, ..Node::new(key, "row", title, value) };
        let mut s = session(vec![item("slot", "Draft", "Pear")]);
        let id = s.node_ids[0];
        s.adopt(vec![item("slot", "Draft", "Plum")]);
        assert_eq!(s.follow(id), None);
        s.adopt(vec![item("slot", "Other", "Pear")]);
        assert_eq!(s.follow(id), None);
        s.adopt(vec![item("slot", "Draft", "Plum"), item("new", "Draft", "Pear")]);
        assert_eq!(s.follow(id), Some(s.node_ids[1]));
    }

    #[test]
    fn a_name_that_shows_a_state_may_change() {
        let mut s = session(vec![at("p", "button", "Play", 0., 0.)]);
        let id = s.node_ids[0];
        s.adopt(vec![at("p", "button", "Pause", 0., 0.)]);
        assert_eq!((s.follow(id), s.unchanged(id)), (Some(id), false));
        s.adopt(vec![at("q", "button", "Pause", 0., 0.)]);
        assert_eq!(s.follow(id), None);
    }
}
