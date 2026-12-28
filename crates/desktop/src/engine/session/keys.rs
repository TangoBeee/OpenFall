use super::*;
use crate::engine::lines::{parse, Line, Target};

/// Hold only adjacent single characters, across provider pieces. A shortcut ends the row.
#[derive(Default)]
pub(crate) struct KeyRow {
    first: String,
    text: String,
    id: Option<usize>,
}

impl KeyRow {
    fn character(line: &str) -> Option<(Option<usize>, char)> {
        if !["key ", "press ", "type "].iter().any(|p| line.trim_start().starts_with(p)) { return None; }
        let Line::Act { verb, target, text: Some(text), expect: None, .. } = parse(line)?.ok()? else { return None };
        let id = match target { None => None, Some(Target::Id(i)) => Some(i), _ => return None };
        let mut chars = text.chars();
        let c = chars.next()?;
        if chars.next().is_some() || !c.is_alphanumeric() { return None; }
        match verb.as_str() {
            "key" if c.is_ascii_lowercase() || c.is_ascii_digit() => Some((None,c)),
            "type" => Some((id,c)),
            _ => None,
        }
    }

    pub(crate) fn push(&mut self, line: String, s: &Session) -> Vec<String> {
        if let Some((id,c)) = Self::character(&line) {
            if (self.text.is_empty() || self.id == id) && s.can_join(id, c, &line) {
                if self.text.is_empty() { self.first = line; self.id = id; }
                self.text.push(c);
                return if self.text.len() >= 128 { self.finish().into_iter().collect() } else { vec![] };
            }
        }
        let mut out = Vec::new();
        out.extend(self.finish());
        out.push(line);
        out
    }

    pub(crate) fn finish(&mut self) -> Option<String> {
        if self.text.is_empty() { return None; }
        let row = std::mem::take(self);
        Some(if row.text.chars().count() == 1 { row.first } else {
            let at = row.id.map(|i| format!(" {i}")).unwrap_or_default();
            format!("type{at} \"{}\"", row.text)
        })
    }
}

impl Session {
    fn can_join(&self, id: Option<usize>, c: char, line: &str) -> bool {
        if self.mode != Mode::Run || self.approve != Approve::Risky || self.consent_per_app || self.playing || self.ordered() { return false; }
        let mut focused = self.nodes.iter().filter(|n| n.focused);
        let field = focused.next();
        if focused.next().is_some() { return false; }
        let app = self.desk.app();
        if risk::is_terminal(&app.to_lowercase()) || risk::writes_to_people(field, &app) { return false; }
        if let Some(n) = field {
            if !n.enabled || !n.edit || n.toolbar || n.role != "textfield" || risk::secret(n) { return false; }
            if id.is_some_and(|id| self.index(id).ok().is_none_or(|i| self.nodes[i].key != n.key)) { return false; }
        } else if id.is_some() || !c.is_ascii_digit() || !number_pad(&self.nodes) { return false; }
        let op = if line.trim_start().starts_with("type ") { Op::Type(c.to_string()) } else { Op::Key(c.to_string()) };
        risk::assess(&op, field, &self.nodes, &app, false) == Risk::Safe
    }
}

fn number_pad(nodes: &[Node]) -> bool {
    if nodes.iter().any(|n| n.edit || n.layer.is_some()) { return false; }
    let keys = |label: &str| nodes.iter().filter(|n| n.enabled && n.click && n.role == "button" && n.name == label).count();
    keys("+") == 1 && keys("=") == 1 && (0..10).all(|digit| keys(&digit.to_string()) == 1)
        && nodes.iter().filter(|n| n.role == "text" && !n.click && (n.name.parse::<f64>().is_ok() || n.value.parse::<f64>().is_ok())).count() == 1
}

#[test]
fn keys_share_one_field_but_never_take_return_with_them() {
    let mut s = Session::new(Box::<crate::platform::Notes>::default(), true);
    let nodes = s.desk.read().unwrap();
    s.adopt(nodes);
    let mut row = KeyRow::default();
    let run = |row: &mut KeyRow, s: &Session| ["key 3", "key 3", "type \"2\"", "key return"].into_iter()
        .flat_map(|l| row.push(l.into(),s)).collect::<Vec<_>>();
    assert_eq!(run(&mut row,&s), ["type \"332\"", "key return"]);
    s.approve = Approve::All;
    assert_eq!(run(&mut row,&s).len(), 4);
    s.approve = Approve::Risky;
    s.nodes[0].focused = false;
    assert_eq!(run(&mut row,&s).len(), 4);
    let mut pad = "0123456789+=".chars().map(|c| Node { click: true, ..Node::new(c.to_string(),"button",&c.to_string(),"") }).collect::<Vec<_>>();
    pad.push(Node::new("result","text","0",""));
    s.adopt(pad);
    assert_eq!(run(&mut row,&s), ["type \"332\"", "key return"]);
}
