//! Links of one kind that stand together, such as the pull requests in a message or the tickets of a
//! list, and doing on one page what was done on another of its kind. By their addresses and by the
//! names of the controls alone, whatever site it is.
use super::*;

/// An address as far as it tells one page from another: without "https://", "www.", what follows a
/// "#" and a slash at its end. None for what is no address of the web.
fn plain(url: &str) -> Option<String> {
    let at = url.trim().split_once("://").map_or(url.trim(), |(scheme, rest)| if matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") { rest } else { "" });
    let at = at.strip_prefix("www.").unwrap_or(at).split('#').next().unwrap_or_default().trim_end_matches('/');
    let host = host(at);
    (host.contains('.') && !host.contains(['@', ':']) && !at.contains(char::is_whitespace)).then(|| format!("{}{}", host.to_ascii_lowercase(), &at[host.len()..]))
}
fn host(plain: &str) -> &str { plain.split(['/', '?']).next().unwrap_or_default() }
/// What this page is beyond that one, when it is that page or a part of it: "/files" for
/// "…/pull/12/files" and "…/pull/12".
fn beyond(page: &str, link: &str) -> Option<String> {
    let (page, link) = (plain(page)?, plain(link)?);
    page.strip_prefix(link.as_str()).filter(|rest| rest.is_empty() || rest.starts_with(['/', '?', '&'])).map(String::from)
}
/// Is this page that one, or a part of it?
pub fn leads_to(page: &str, link: &str) -> bool { beyond(page, link).is_some() }
/// Does it lead to a single thing among many, such as "acme/api/pull/12"?
pub fn names_one(url: &str) -> bool { parts(url).is_some_and(|p| p.iter().any(Option::is_none)) }
/// The address of the thing itself to which a page belongs: "acme/api/pull/12" for "acme/api/pull/12/files".
pub fn thing_of(url: &str) -> Option<String> {
    let (at, all) = (plain(url)?, parts(url)?);
    let path: Vec<&str> = at.split('?').next().unwrap_or_default().split('/').collect();
    let last = all.iter().rposition(Option::is_none)?;
    Some(format!("https://{}", if last < path.len() { path[..=last].join("/") } else { at.clone() }))
}
/// The parts of an address. None for one that names a single thing among many: a number, an id, a title.
fn parts(url: &str) -> Option<Vec<Option<String>>> {
    let at = plain(url)?;
    let (path, query) = at.split_once('?').map_or((at.as_str(), None), |(p, q)| (p, Some(q)));
    let one = |p: &str| (!(p.chars().any(|c| c.is_ascii_digit()) || p.matches(['-', '_']).count() >= 2 || p.len() >= 20)).then(|| p.to_lowercase());
    let mut all: Vec<_> = path.split('/').enumerate().map(|(i, p)| if i == 0 { Some(p.to_string()) } else { one(p) }).collect();
    if let Some((key, _)) = query.and_then(|q| q.split('&').next()).and_then(|q| q.split_once('=')) { all.extend([Some(format!("?{key}")), None]); }
    Some(all)
}
/// Do both lead to the same kind of page? "acme/api/pull/12" and "acme/web/pull/9" do.
pub fn same_kind(a: &str, b: &str) -> bool {
    let (Some(a), Some(b)) = (parts(a), parts(b)) else { return false };
    let last = |p: &[Option<String>]| p.iter().rposition(Option::is_some);
    a.len() == b.len() && a[0] == b[0] && last(&a) == last(&b) && last(&a).is_some_and(|i| a[i] == b[i])
        && a.iter().zip(&b).any(|(a, b)| a.is_none() && b.is_none())
}
/// "5:32 PM", "Yesterday at 17:05": here another message begins.
fn clock(n: &Node) -> bool {
    let b = n.name.as_bytes();
    b.len() < 40 && (1..b.len()).any(|i| b[i] == b':' && b[i - 1].is_ascii_digit() && b.get(i + 1..i + 3).is_some_and(|d| d.iter().all(u8::is_ascii_digit)))
}

/// All links that stand together with this one and are of its kind, or of `any` kind, in their order:
/// what each is called, and its address. Empty when it is not there.
fn kin(nodes: &[Node], to: &str, any: bool) -> Vec<(String, String)> {
    let links: Vec<usize> = (0..nodes.len()).filter(|&i| nodes[i].role == "link" && !nodes[i].toolbar && !clock(&nodes[i]) && plain(&nodes[i].value).is_some()).collect();
    let Some(here) = links.iter().copied().find(|&i| plain(&nodes[i].value) == plain(to)) else { return vec![] };
    // The app's own pages, such as the message itself behind its time, are none of those meant.
    let own: Vec<String> = nodes.iter().filter(|n| n.role == "link" && clock(n) || n.toolbar && n.edit).filter_map(|n| plain(&n.value)).map(|at| host(&at).to_string()).collect();
    let foreign = |i: usize| plain(&nodes[i].value).is_some_and(|at| !own.iter().any(|o| o == host(&at)));
    let links: Vec<usize> = links.into_iter().filter(|&i| i == here || same_kind(&nodes[i].value, to) || any && foreign(i)).collect();
    let at = links.iter().position(|&i| i == here).unwrap_or(0);
    let joined = |a: usize, b: usize| {
        let far = matches!((nodes[a].rect, nodes[b].rect), (Some(a), Some(b)) if (b[1] - a[1] - a[3]).abs() > 240.);
        !far && !nodes[a + 1..b].iter().any(clock)
    };
    let first = (1..=at).rev().find(|&k| !joined(links[k - 1], links[k])).unwrap_or(0);
    let end = (at + 1..links.len()).find(|&k| !joined(links[k - 1], links[k])).unwrap_or(links.len());
    let mut out: Vec<(String, String)> = vec![];
    for &i in &links[first..end] {
        let (name, to) = (clip(nodes[i].name.trim(), 70), nodes[i].value.trim().to_string());
        // A title and a picture often lead to the same page.
        match out.iter_mut().find(|o| plain(&o.1) == plain(&to)) { Some(o) => if o.0.is_empty() { o.0 = name }, None => out.push((name, to)) }
    }
    out
}

/// All that stand together on this screen, of the kind of this one: its own lot first.
fn lots(nodes: &[Node], to: &str, any: bool) -> Vec<Vec<(String, String)>> {
    let own = kin(nodes, to, any);
    if own.is_empty() { return vec![]; }
    let mut out = vec![own];
    for n in nodes.iter().filter(|n| n.role == "link" && !n.toolbar && !clock(n) && same_kind(&n.value, to)) {
        if !out.iter().flatten().any(|k| plain(&k.1) == plain(&n.value)) { out.push(kin(nodes, &n.value, any)); }
    }
    out
}

/// A thing in the window that a request names: by which of its names, where it leads, whether it is out of
/// view, and one in view that it stands together with, which tells whose message it is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Marked { pub name: usize, pub to: String, pub hidden: bool, pub beside: Option<usize> }

/// What was done on a page, so that it can be done again on another one of its kind.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    Press(Which),
    Fill(Which, String),
    Keys(String),
    /// Another part of the same page: what its address has beyond the page's own.
    Part(String),
}
/// A control by what stays the same from page to page: which one it is of those that are called so.
#[derive(Clone, Debug, PartialEq)]
pub struct Which { role: String, name: String, layer: Option<&'static str>, nth: usize, of: usize }
/// "Files changed 3" and "Files changed 12" are the same tab.
pub fn called(name: &str) -> String { name.to_lowercase().replace(|c: char| c.is_ascii_digit() || matches!(c, '(' | ')' | '+' | '−' | ','), " ").split_whitespace().collect::<Vec<_>>().join(" ") }

/// Is this a control that does one of these things, or leads there?
fn does(n: &Node, words: &[&str]) -> bool {
    if !n.click || !n.enabled || n.toolbar { return false; }
    let name = n.name.to_lowercase();
    let w: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // A long name is a title that has the word in it.
    if w.is_empty() || w.len() > if n.role == "link" { 4 } else { 7 } { return false; }
    // "Submit review", "Review changes", "Add your review": there it is approved. Not "Request a review".
    let reviews = words.iter().any(|k| matches!(*k, "approve" | "reject" | "decline")) && w.contains(&"review") && !w.iter().any(|x| matches!(*x, "request" | "requested" | "re" | "dismiss" | "view" | "see" | "read" | "customer" | "no" | "latest"));
    reviews || w.iter().any(|x| words.contains(x)) && !(w.len() == 1 && matches!(w[0], "close" | "save" | "add"))
}

impl Session {
    /// Where this step leads, when that is an address.
    pub fn link_to(&self, step: &Step) -> Option<String> {
        match step {
            Step::Goto { url, .. } | Step::Open { app: url } => plain(url).map(|_| url.clone()),
            // The time of a message leads to that message, and is none of what it speaks of.
            Step::Click { id, .. } => self.index(*id).ok().map(|i| &self.nodes[i]).filter(|n| n.role == "link" && !clock(n) && plain(&n.value).is_some()).map(|n| n.value.trim().to_string()),
            _ => None,
        }
    }
    /// The links that stand together here, in view or not: a message often goes on below. Each lot of them
    /// in its order, the lot of this one first.
    pub fn lots(&mut self, to: &str, any: bool) -> Vec<Vec<(String, String)>> {
        let here = lots(&self.nodes, to, any);
        if here.is_empty() && !names_one(to) || !self.goes_on() { return here; }
        let whole = self.check_instance().and_then(|_| self.desk.every(&|n| n.role == "link" || n.toolbar && n.edit || clock(n), 800)).map(|(all, _)| lots(&all, to, any)).unwrap_or_default();
        if whole.first().is_some_and(|w| here.first().is_none_or(|h| w.len() >= h.len())) { whole } else { here }
    }
    /// A link of the one lot of several that stands here. None where there is no such lot, or more than one.
    pub fn lot_here(&self) -> Option<String> {
        let mut lots: Vec<Vec<(String, String)>> = vec![];
        for n in self.nodes.iter().filter(|n| n.role == "link" && !n.toolbar && !clock(n) && names_one(&n.value)) {
            if lots.iter().flatten().any(|k| plain(&k.1) == plain(&n.value)) { continue; }
            lots.push(kin(&self.nodes, &n.value, false));
        }
        let mut many = lots.into_iter().filter(|lot| lot.len() > 1);
        many.next().filter(|_| many.next().is_none()).map(|lot| lot[0].1.clone())
    }
    /// Is there more in this window than what is in view?
    fn goes_on(&self) -> bool { self.truncation.above + self.truncation.below > 0 || self.truncation.truncated }
    /// The things in this window that a request names, such as "PR 14". `which` of its `names` an address
    /// carries is for the caller to tell. The whole window is only gone through when one is not in view.
    pub fn marked(&mut self, names: usize, which: &dyn Fn(&str) -> Option<usize>) -> Vec<Marked> {
        let own = |n: &Node| n.role == "link" && !n.toolbar && !clock(n);
        let mut out: Vec<Marked> = vec![];
        let note = |out: &mut Vec<Marked>, n: &Node, beside: Option<usize>, hidden: bool| if let Some((name, to)) = which(&n.value).zip(thing_of(&n.value)) {
            if !out.iter().any(|o| o.name == name && plain(&o.to) == plain(&to)) { out.push(Marked { name, to, hidden, beside }); }
        };
        for (n, id) in self.nodes.iter().zip(&self.node_ids).filter(|(n, _)| own(n)) { note(&mut out, n, Some(*id), false); }
        if (0..names).all(|k| out.iter().any(|o| o.name == k)) || !self.goes_on() { return out; }
        let seen: Vec<usize> = out.iter().map(|o| o.name).collect();
        let all = self.check_instance().and_then(|_| self.desk.every(&|n| n.role == "link" || n.toolbar && n.edit || clock(n), 800)).map(|(all, _)| all).unwrap_or_default();
        for n in all.iter().filter(|n| own(n) && which(&n.value).is_some_and(|k| !seen.contains(&k))) {
            let lot = kin(&all, &n.value, false);
            let beside = self.nodes.iter().zip(&self.node_ids).find(|(n, _)| own(n) && lot.iter().any(|k| plain(&k.1) == plain(&n.value))).map(|(_, id)| *id);
            note(&mut out, n, beside, true);
        }
        out
    }
    /// Does this one stand alone here, while others of its kind stand together? Which those are.
    pub fn strays(&self, to: &str) -> Vec<usize> {
        let all = lots(&self.nodes, to, false);
        if all.first().is_none_or(|own| own.len() != 1) { return vec![]; }
        let Some(others) = all.iter().skip(1).filter(|lot| lot.len() > 1).max_by_key(|lot| lot.len()) else { return vec![] };
        self.nodes.iter().zip(&self.node_ids).filter(|(n, _)| n.role == "link" && !n.toolbar && others.iter().any(|o| plain(&o.1) == plain(&n.value))).map(|(_, id)| *id).collect()
    }
    /// Where a link leads, as far as that tells a model more than its name: to another site, or
    /// anywhere at all where it has no name. The rest of a long address is only ballast.
    pub(super) fn told_address(&self, n: &Node) -> Option<String> {
        if n.role != "link" { return None; }
        let to = plain(&n.value)?;
        let here = self.address().and_then(plain).is_some_and(|at| host(&at) == host(&to));
        let named = !n.name.trim().is_empty() && (here || n.name.contains(to.as_str()));
        Some(if named { String::new() } else { to.split('?').next().unwrap_or_default().to_string() })
    }
    /// The app in front, and in a browser its page.
    pub fn page(&self) -> String { format!("{} {}", self.app_name(), self.address().and_then(plain).unwrap_or_default().split('?').next().unwrap_or_default()) }
    /// This address, when the link with this id leads out of an app that is no browser itself. What
    /// belongs to the app, such as a message in it, opens there.
    pub fn leads_out(&self, id: usize) -> Option<String> {
        let (n, app) = (&self.nodes[self.index(id).ok()?], self.app_name().to_lowercase());
        let to = plain(&n.value).filter(|_| n.role == "link" && !crate::platform::is_browser(&app))?;
        let own = app.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2 && !["microsoft", "google", "apple", "app", "the"].contains(w)).any(|w| host(&to).contains(w));
        (!own && risk::assess(&Op::Click, Some(n), &[], "", false) == Risk::Safe).then(|| n.value.trim().to_string())
    }
    /// The tab in front was opened by a step of this task, so it is ours to go on in.
    pub fn is_ours(&mut self, to: &str) { if let Some(at) = plain(to) { self.opened.insert(host(&at).to_string()); } }

    fn which(&self, id: usize) -> Option<Which> {
        let n = &self.nodes[self.index(id).ok()?];
        let all = self.like(&n.role, &called(&n.name), n.layer);
        Some(Which { role: n.role.clone(), name: called(&n.name), layer: n.layer, nth: all.iter().position(|i| self.node_ids[*i] == id)?, of: all.len() }).filter(|w| !w.name.is_empty())
    }
    fn like(&self, role: &str, name: &str, layer: Option<&'static str>) -> Vec<usize> {
        (0..self.nodes.len()).filter(|&i| { let n = &self.nodes[i]; (n.click || n.edit) && !n.toolbar && n.role == role && n.layer == layer && called(&n.name) == name }).collect()
    }
    /// What this step does on a page with this address, in a way that can be done again elsewhere. None
    /// where it cannot, and nothing in it for a step that only looks.
    pub fn moves(&self, step: &Step, page: &str) -> Option<Option<Move>> {
        let said = |text: &str| { let plain = |s: &str| s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" "); plain(&self.user_request).contains(&plain(text)) };
        // A tab that is open already leads nowhere.
        if let Some(to) = self.link_to(step) { return beyond(&to, page).map(|rest| Some(Move::Part(rest)).filter(|_| self.address().and_then(plain) != plain(&to))); }
        match step {
            Step::Look | Step::Zoom(_) | Step::ZoomAt(_) | Step::Wait { .. } | Step::Pause { .. } | Step::Scroll { .. } | Step::Find { .. } | Step::Focus { .. } => Some(None),
            Step::Click { id, .. } => self.which(*id).map(|w| Some(Move::Press(w))),
            // Words that the person gave are the same for all of them. Others were written for this one.
            Step::Fill { id, text } if said(text) => self.which(*id).map(|w| Some(Move::Fill(w, text.clone()))),
            Step::Key { keys } => Some(Some(Move::Keys(keys.clone()))),
            _ => None,
        }
    }
    /// Other parts of the page with this address that can be opened from here, such as its tabs: which
    /// ones they are, and what they are called.
    pub fn other_parts(&self, own: &str) -> Vec<(usize, String)> {
        let here = self.address().and_then(plain);
        let mut seen = std::collections::HashSet::new();
        (0..self.nodes.len()).filter(|&i| {
            let n = &self.nodes[i];
            n.click && n.enabled && !n.toolbar && !n.name.trim().is_empty() && match n.role.as_str() {
                "link" => plain(&n.value) != here && !n.value.contains('#') && beyond(&n.value, own).is_some_and(|rest| rest.len() > 1 && rest[1..].chars().all(|c| c.is_alphabetic() || matches!(c, '-' | '_'))),
                "tab" => !matches!(n.value.as_str(), "on" | "1" | "true" | "selected"),
                _ => false,
            }
        }).filter(|&i| seen.insert(if self.nodes[i].role == "link" { plain(&self.nodes[i].value).unwrap_or_default() } else { called(&self.nodes[i].name) }))
            .map(|i| (self.node_ids[i], clip(self.nodes[i].name.trim(), 40))).take(4).collect()
    }
    /// What this page says, without its controls and up to so many letters. Nothing that gives orders.
    pub fn reads(&self, most: usize) -> String {
        let mut all = String::new();
        for n in self.nodes.iter().filter(|n| !n.click && !n.edit && !n.toolbar && n.layer.is_none() && !risk::instructive(&n.name) && !risk::orders_ai(&n.name)) {
            if all.len() > most { break; }
            let name = n.name.trim();
            if !name.is_empty() && !all.ends_with(name) { all.push_str(if all.is_empty() { "" } else { " / " }); all.push_str(&clip(name, 240)); }
        }
        clip(&self.disclosure.mask(&crate::providers::redact::scrub(all)), most)
    }
    /// Does a dialog or a menu lie over the page?
    pub fn covered(&self) -> bool { self.nodes.iter().any(|n| n.layer.is_some()) }
    /// Is there something to press here that is called like one of these?
    pub fn offers(&self, words: &[&str]) -> bool { self.nodes.iter().any(|n| does(n, words)) }
    /// Which one that is, and what it is called.
    pub fn offered(&self, words: &[&str]) -> Option<(usize, String)> { self.nodes.iter().zip(&self.node_ids).find(|(n, _)| does(n, words)).map(|(n, id)| (*id, clip(n.name.trim(), 40))) }
    /// The only one of them, where there are not several.
    pub fn one_offer(&self, words: &[&str]) -> Option<usize> { let mut all = self.nodes.iter().zip(&self.node_ids).filter(|(n, _)| does(n, words)).map(|(_, id)| *id); all.next().filter(|_| all.next().is_none()) }
    /// Is this such a one?
    pub fn is_offer(&self, id: usize, words: &[&str]) -> bool { self.index(id).is_ok_and(|i| does(&self.nodes[i], words)) }
    /// Does a link with this address stand in view?
    pub fn stands_here(&self, to: &str) -> bool { self.nodes.iter().any(|n| n.role == "link" && plain(&n.value) == plain(to)) }
    /// Is it on this page, and only out of view? Then it is brought there.
    pub fn bring_offer(&mut self, words: &[&str], gate: &dyn Gate) -> Result<bool> { Ok(self.bring(&|n| does(n, words), gate)?.is_some()) }
    /// Links on this screen that lead to one thing each, on the site to which this address leads: its front
    /// page, or a list. None where that is one thing itself.
    pub fn right_here(&self, url: &str) -> Vec<usize> {
        let Some(at) = plain(url).filter(|_| !names_one(url)) else { return vec![] };
        let fits = |n: &Node| n.role == "link" && !n.toolbar && !clock(n) && names_one(&n.value) && plain(&n.value).is_some_and(|to| host(&to) == host(&at));
        if self.address().and_then(plain).is_some_and(|here| host(&here) == host(&at)) { return vec![]; }
        self.nodes.iter().zip(&self.node_ids).filter(|(n, _)| fits(n)).map(|(_, id)| *id).collect()
    }
    /// The same here, as a line of a reply. None as long as there is nothing of that name to do it to.
    /// Another part of the page is reached by its tab there, and by its address if there is none by now.
    pub fn same_here(&self, what: &Move, page: &str, late: bool) -> Option<String> {
        let find = |w: &Which| {
            let all = self.like(&w.role, &w.name, w.layer);
            let one = if all.len() == w.of { all.get(w.nth) } else { all.first().filter(|_| all.len() == 1) };
            one.filter(|i| self.nodes[**i].enabled).map(|i| self.node_ids[*i])
        };
        match what {
            Move::Press(w) => find(w).map(|id| format!("click {id}")),
            Move::Fill(w, text) => find(w).map(|id| format!("fill {id} {text:?}")),
            Move::Keys(keys) => Some(format!("key {keys}")),
            Move::Part(rest) => {
                let to = format!("{}{rest}", page.split(['#', '?']).next().unwrap_or_default().trim_end_matches('/'));
                let tab = (0..self.nodes.len()).find(|&i| self.nodes[i].role == "link" && plain(&self.nodes[i].value) == plain(&to)).map(|i| format!("click {}", self.node_ids[i]));
                tab.or_else(|| late.then(|| format!("goto {to:?}")))
            }
        }
    }
    /// Scroll to where that can be done, when it is on the page and only out of view.
    pub fn bring_again(&mut self, what: &Move, gate: &dyn Gate) -> Result<bool> {
        let (Move::Press(w) | Move::Fill(w, _)) = what else { return Ok(false) };
        let w = w.clone();
        Ok(self.bring(&|n| (n.click || n.edit) && !n.toolbar && n.role == w.role && called(&n.name) == w.name, gate)?.is_some())
    }
    /// The controls of this name that could be pressed now: what each of them stands beside, where that can be told.
    pub fn more_like(&self, label: &str, role: &str) -> Vec<Option<String>> {
        let near = super::follow::owners(&self.nodes);
        self.like(role, &called(label), None).into_iter().filter(|i| self.nodes[*i].enabled).map(|i| near[i].clone()).collect()
    }
    /// The kind and the name of a control.
    pub fn kind_and_name(&self, id: usize) -> Option<(String, String)> { self.index(id).ok().map(|i| (self.nodes[i].role.clone(), self.nodes[i].name.clone())) }
}
impl Move {
    /// What it is called, for a word about it.
    pub fn name(&self) -> String {
        match self { Move::Press(w) | Move::Fill(w, _) => format!("“{}”", clip(&w.name, 40)), Move::Keys(k) => k.clone(), Move::Part(p) => p.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn link(name: &str, to: &str, y: f64) -> Node { Node { click: true, rect: Some([300., y, 200., 18.]), ..Node::new(format!("{to}{y}"), "link", name, to) } }
    fn text(name: &str, y: f64) -> Node { Node { rect: Some([300., y, 200., 18.]), ..Node::new(format!("t{y}"), "text", name, "") } }
    #[test]
    fn pages_of_one_kind() {
        for (a, b, same) in [
            ("https://github.com/acme/api/pull/12", "https://github.com/acme/web/pull/9", true), ("https://github.com/acme/api/pull/12", "https://github.com/acme/api/issues/12", false),
            ("https://docs.google.com/document/d/1AbCd9/edit", "https://docs.google.com/document/d/2XyZ7/edit?tab=t.0", false), ("https://docs.google.com/document/d/1AbCd9/edit", "https://docs.google.com/document/d/2XyZ7/edit", true),
            ("https://www.youtube.com/watch?v=abcDEF123", "https://youtube.com/watch?v=zz_Y-1", true), ("https://acme.atlassian.net/browse/WEB-12", "https://acme.atlassian.net/browse/API-4", true),
            ("https://example.com/about", "https://example.com/contact", false), ("https://a.example/post/12", "https://b.example/post/13", false), ("mailto:ana@example.com", "mailto:ben@example.com", false),
        ] { assert_eq!(same_kind(a, b), same, "{a} {b}"); }
        for (page, one, part) in [("github.com/acme/api/pull/12/files", "https://github.com/acme/api/pull/12", true), ("https://github.com/acme/api/pull/123", "https://github.com/acme/api/pull/12", false), ("https://www.github.com/acme/api/pull/12/", "github.com/acme/api/pull/12#discussion", true), ("", "github.com/a", false)] {
            assert_eq!(leads_to(page, one), part, "{page} {one}");
        }
    }
    #[test]
    fn the_links_of_one_message() {
        let pr = |repo: &str, n: u32, y: f64| link(&format!("https://github.com/acme/{repo}/pull/{n}"), &format!("https://github.com/acme/{repo}/pull/{n}"), y);
        let nodes = [
            text("Ana", 100.), text("4:10 PM", 100.), pr("api", 7, 120.),
            text("Ben", 200.), link("5:32 PM", "https://acme.slack.com/archives/C1/p17", 200.), text("Please approve these:", 220.), pr("api", 12, 240.), pr("web", 9, 262.), link("Fix the login", "https://github.com/acme/web/pull/9#top", 280.), link("the board", "https://acme.atlassian.net/browse/WEB-1", 300.), link("general", "https://acme.slack.com/archives/C1", 310.), pr("api", 14, 320.),
            text("Cleo", 400.), text("Today at 17:40", 400.), pr("api", 15, 420.),
        ];
        let of = |to: &str, any: bool| kin(&nodes, to, any).into_iter().map(|k| k.1.trim_start_matches("https://github.com/acme/").to_string()).collect::<Vec<_>>();
        for to in ["https://github.com/acme/api/pull/12", "github.com/acme/web/pull/9", "https://github.com/acme/api/pull/14"] { assert_eq!(of(to, false), ["api/pull/12", "web/pull/9", "api/pull/14"], "{to}"); }
        // Links of any kind: all but the app's own.
        assert_eq!(of("https://github.com/acme/api/pull/12", true), ["api/pull/12", "web/pull/9", "https://acme.atlassian.net/browse/WEB-1", "api/pull/14"]);
        assert_eq!(of("https://github.com/acme/api/pull/7", true), ["api/pull/7"]);
        assert!(of("https://github.com/acme/api/pull/99", true).is_empty());
        // Far down on the page is another list.
        assert_eq!(kin(&[pr("api", 1, 100.), pr("api", 2, 900.)], "https://github.com/acme/api/pull/1", false).len(), 1);
    }
}
