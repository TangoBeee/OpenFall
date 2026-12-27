//! Keep only the effect of a verified step. Resolve controls again on the new screen.
use super::*;
use std::{hash::{Hash, Hasher}, time::SystemTime};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Kind { Scroll, Volume, Zoom, Text, Tab, List, Slider, Brightness, Seek, File, Window }
use Kind::*;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct Change {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<Placement>,
    at: SystemTime,
    app: u64,
    pub kind: Kind,
    target: Option<u64>,
    pub delta: f64,
    pub states: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Placement {
    pub number: u32,
    pub before: [f64; 4],
    pub after: [f64; 4],
}

fn tag(value: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

fn control(n: &Node) -> u64 { tag((&n.role, &n.name, &n.key)) }

impl Change {
    pub fn fresh(self) -> bool { self.at.elapsed().is_ok_and(|d| d.as_secs() < 300) }
    pub fn file(self, key: u64) -> bool { self.kind == File && self.target == Some(key) }
    pub fn note(self) -> String {
        let state = self.states.map(|(a,b)| format!(" ({a} to {b})")).unwrap_or_else(|| " (prior value unknown)".into());
        if let Some(p) = self.window { return format!("Last act (context only): window {:?} to {:?}\n", p.before, p.after); }
        format!("Last act (context only): {:?} {:+}{state}\n", self.kind, self.delta)
    }
}

// Positive and negative commands must come from the same menu.
struct Controls {
    kind: Kind,
    names: &'static [&'static str],
    menus: &'static [(&'static str, &'static str)],
}
const CONTROLS: &[Controls] = &[
    Controls { kind: Zoom, names: &["zoom"], menus: &[("zoom in","zoom out")] },
    Controls { kind: Text, names: &["text size","font size"], menus: &[("make text bigger","make text smaller"),("increase text size","decrease text size"),("bigger","smaller")] },
    Controls { kind: Brightness, names: &["brightness"], menus: &[("increase brightness","decrease brightness")] },
    Controls { kind: Seek, names: &["playback position","seek"], menus: &[("skip forward","skip backward"),("fast forward","rewind")] },
];

fn pairs() -> impl Iterator<Item=(Kind, &'static str, &'static str)> {
    CONTROLS.iter().flat_map(|row| row.menus.iter().map(move |&(a,b)| (row.kind,a,b)))
}

fn menu(name: &str) -> Option<(Kind, u64, f64)> {
    let lower = name.to_lowercase();
    let (path, leaf) = lower.rsplit_once(" > ").unwrap_or(("", &lower));
    pairs().find_map(|(k, a, b)| (leaf == a || leaf == b).then(|| (k, tag((path, a)), if leaf == a { 1. } else { -1. })))
}

fn numeric(n: &Node) -> Option<f64> {
    if !matches!(n.role.as_str(), "slider" | "stepper") || !n.enabled || n.name.is_empty() { return None; }
    let v = n.value.trim().trim_end_matches('%').parse::<f64>().ok()?;
    (v.is_finite() && v.abs() <= 1e6).then_some(v)
}

impl Session {
    fn scope(&self, kind: Kind) -> Option<u64> {
        if !self.attached || self.app_name().is_empty() { return None; }
        let app = if matches!(kind, Tab | File | Volume) { self.app_name() } else { self.app() };
        Some(tag((self.menu_pid(), app)))
    }
    pub(crate) fn change(&self, kind: Kind, target: Option<u64>, delta: f64, states: Option<(f64,f64)>) -> Option<Change> {
        Some(Change { window: None, at: SystemTime::now(), app: self.scope(kind)?, kind, target, delta, states })
    }
    pub(crate) fn last_change(&self) -> Option<Change> {
        self.history.current.or(self.history.change).filter(|c| c.fresh() && self.scope(c.kind) == Some(c.app) && self.plain_to_see())
    }
    fn places(&self, kind: Kind) -> Vec<(usize, &Node)> {
        if kind == Tab { return self.window_tabs(); }
        self.node_ids.iter().copied().zip(&self.nodes).filter(|(_,n)| n.role == "option" && n.layer.is_none()).collect()
    }
    fn position(&self, kind: Kind) -> Option<(u64, usize)> {
        if kind == List && self.nodes.iter().filter(|n| matches!(n.role.as_str(), "list" | "listbox")).count() > 1 { return None; }
        let all = self.places(kind);
        let mut selected = all.iter().enumerate().filter(|(_,(_,n))| n.value.eq_ignore_ascii_case("selected"));
        let i = selected.next()?.0;
        if selected.next().is_some() || all.iter().any(|(_,n)| n.name.is_empty()) { return None; }
        Some((tag(all.iter().map(|(_,n)| control(n)).collect::<Vec<_>>()), i))
    }
    pub(crate) fn before_change(&self, step: &Step) -> Option<Change> {
        let (kind, target, delta) = match step {
            Step::Scroll { id, down, pages } => {
                let target = match id { Some(i) => Some(control(&self.nodes[self.index(*i).ok()?])), None => None };
                (Scroll, target, (if *down { 1. } else { -1. }) * f64::from(*pages).max(0.5))
            }
            Step::Menu { id: None, name } => { let (k,t,d) = menu(name)?; (k, Some(t), d) }
            Step::Fill { id, .. } => {
                let n = &self.nodes[self.index(*id).ok()?];
                let value = numeric(n)?;
                let name = n.name.to_lowercase();
                let kind = CONTROLS.iter().find(|r| r.names.contains(&name.as_str())).map_or(Slider, |r| r.kind);
                return self.change(kind, Some(control(n)), 0., Some((value,value)));
            }
            Step::Click { id, .. } => {
                let kind = match self.nodes[self.index(*id).ok()?].role.as_str() { "tab" => Tab, "option" => List, _ => return None };
                let (key, i) = self.position(kind)?;
                let j = self.places(kind).iter().position(|(k,_)| k == id)?;
                return self.change(kind, Some(key), j as f64 - i as f64, Some((i as f64,j as f64)));
            }
            Step::Key { keys } if matches!(keys.as_str(), "cmd+alt+right" | "cmd+alt+left" | "ctrl+pagedown" | "ctrl+pageup") => {
                let (key, i) = self.position(Tab)?;
                return self.change(Tab, Some(key), 0., Some((i as f64,i as f64)));
            }
            _ => return None,
        };
        self.change(kind, target, delta, None)
    }
    pub(crate) fn after_change(&self, mut c: Change) -> Option<Change> {
        if self.scope(c.kind)? != c.app { return None; }
        if let Some((before,expected)) = c.states {
            let after = if matches!(c.kind, Tab | List) {
                let (key, i) = self.position(c.kind)?;
                if Some(key) != c.target || c.delta != 0. && expected != i as f64 { return None; }
                i as f64
            } else { self.number_target(c, None)?.1 };
            c.states = Some((before,after));
            c.delta = after - before;
        }
        if c.states.is_none() && c.kind != Scroll {
            if let Some(prev) = self.history.current.filter(|p| p.kind == c.kind && p.target == c.target && p.app == c.app && p.delta.signum() == c.delta.signum()) {
                c.delta += prev.delta;
            }
        }
        (c.delta != 0.).then_some(c)
    }
    pub(crate) fn number_target(&self, c: Change, name: Option<&str>) -> Option<(usize, f64)> {
        let mut hits = self.node_ids.iter().copied().zip(&self.nodes).filter_map(|(id,n)| {
            let v = numeric(n)?;
            name.map_or_else(|| Some(control(n)) == c.target, |s| n.name.to_lowercase() == s).then_some((id,v))
        });
        let hit = hits.next()?;
        hits.next().is_none().then_some(hit)
    }
    pub(crate) fn scroll_target(&self, c: Change, name: Option<&str>) -> Option<Option<usize>> {
        if c.target.is_none() && name.is_none() { return Some(None); }
        let mut hits = self.node_ids.iter().copied().zip(&self.nodes).filter(|(_,n)| {
            name.map_or_else(|| Some(control(n)) == c.target, |s| matches!(n.role.as_str(), "list" | "scrollarea" | "table") && n.name.to_lowercase() == s)
        });
        let id = hits.next()?.0;
        hits.next().is_none().then_some(Some(id))
    }
    pub(crate) fn place_target(&self, c: Change, to: f64, name: Option<&str>) -> Option<usize> {
        let (key,i) = self.position(c.kind)?;
        if Some(key) != c.target || c.states?.1 != i as f64 { return None; }
        let all = self.places(c.kind);
        let j = if let Some(name) = name {
            let mut hits = all.iter().enumerate().filter(|(_,(_,n))| n.name.to_lowercase() == name);
            let j = hits.next()?.0;
            if hits.next().is_some() { return None; }
            j
        } else if to >= 0. { to as usize } else { return None };
        if i == j { return None; }
        let id = all.get(j)?.0;
        if !self.nodes[self.index(id).ok()?].enabled { return None; }
        self.harmless_click(id).then_some(id)
    }
    pub(crate) fn same_menu(&mut self, c: Change, delta: f64, gate: &dyn Gate) -> Option<String> {
        for (kind, a, b) in pairs() {
            if kind != c.kind { continue; }
            if let Some(path) = self.command_called(if delta > 0. { a } else { b }, gate) {
                if Some(menu(&path)?.1) == c.target { return Some(path); }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::sure;
    struct Allow;
    impl Gate for Allow {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Err("declined".into()) }
    }
    struct Panel(Vec<Node>);
    impl Desktop for Panel {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Lantern".into() }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(self.0.clone()) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
        fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
        fn commands(&mut self, _: bool) -> Option<Vec<Command>> {
            Some(pairs().flat_map(|(_,a,b)| [a,b]).map(|leaf| Command { path: vec!["View".into(),leaf.into()], enabled:true, ..Default::default() }).collect())
        }
    }
    fn panel(nodes: Vec<Node>) -> Session {
        let mut s = Session::new(Box::new(Panel(nodes)), false);
        s.observe(None,&Allow).unwrap();
        s
    }
    fn next(s: &mut Session, words: &str) -> Option<Step> {
        sure(s,&Allow,words).ok()?.first()?.step(&|_,_| unreachable!()).ok()
    }

    #[test]
    fn followup_numbers() {
        for (kind,name) in [(Brightness,"Brightness"),(Slider,"Copper"),(Seek,"Playback position"),(Text,"Text size"),(Zoom,"Zoom")] {
            let nodes = |v| vec![Node::new("a","slider",name,v), Node::new("b","slider","Tin","15")];
            let s = panel(nodes("20"));
            let c = s.before_change(&Step::Fill { id:s.node_ids[0], text:"50".into() }).unwrap();
            let mut s = panel(nodes("50"));
            let change = s.after_change(c).unwrap();
            assert_eq!(change.kind,kind);
            let json = serde_json::to_string(&change).unwrap();
            assert!(!json.contains("Copper") && !json.contains("Lantern"));
            s.history.change = serde_json::from_str(&json).unwrap();
            for (words, index, value) in [("a little more",0,"60"),("too much",0,"35"),("undo that",0,"20"),("same for Tin",1,"50")] {
                let id = s.node_ids[index];
                assert_eq!(next(&mut s,words),Some(Step::Fill { id, text:value.into() }),"{words}");
            }
            let mut stale = panel(nodes("51"));
            stale.history.change = Some(change);
            assert!(next(&mut stale,"undo that").is_none());
            s.history.change.as_mut().unwrap().at = SystemTime::now() - Duration::from_secs(301);
            assert!(next(&mut s,"more").is_none());
        }
    }

    #[test]
    fn followup_menu_pairs() {
        for (kind,up,down) in pairs() {
            let mut s = panel(vec![Node::new("a","text","Paper","")]);
            let step = |name| Step::Menu { id:None, name:format!("View > {name}") };
            let c = s.before_change(&step(up)).unwrap();
            assert_eq!(c.kind,kind);
            s.history.change = s.after_change(c);
            assert_eq!(next(&mut s,"again"),Some(step(up)));
            assert_eq!(next(&mut s,"the other way"),Some(step(down)));
            assert!(next(&mut s,"undo that").is_none());
        }
    }

    #[test]
    fn followup_list() {
        let items = |i| ["Elm","Pine","Oak"].into_iter().enumerate().map(|(j,name)| Node { click:true, ..Node::new(name,"option",name,if i==j { "selected" } else { "" }) }).collect();
        let s = panel(items(0));
        let click = |id| Step::Click { id, expect:None };
        let c = s.before_change(&click(s.node_ids[1])).unwrap();
        let mut s = panel(items(1));
        s.history.change = s.after_change(c);
        assert_eq!(next(&mut s,"the next one"),Some(click(s.node_ids[2])));
        assert_eq!(next(&mut s,"undo that"),Some(click(s.node_ids[0])));
        assert_eq!(next(&mut s,"same for Oak"),Some(click(s.node_ids[2])));
    }
}
