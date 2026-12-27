use super::*;

#[derive(Default)]
pub struct Evidence {
    pub count: Option<isize>,
    pub window: Option<usize>,
    pub edited: Option<bool>,
    pub file: Option<(std::path::PathBuf, std::time::SystemTime)>,
}
impl Evidence {
    fn change(&self, now: &Self) -> Option<&'static str> {
        if self.count.zip(now.count).is_some_and(|(a,b)| a != b) { return Some("The pasteboard change count advanced."); }
        if self.window.is_some() && self.window == now.window && self.edited == Some(true) && now.edited == Some(false) {
            return Some("The window's unsaved mark cleared.");
        }
        if let (Some((a,t)), Some((b,u))) = (&self.file, &now.file) {
            if a == b && t < u { return Some("The document's modification time advanced."); }
        }
        None
    }
}

impl Session {
    pub(super) fn evidence(&self, op: &Op) -> Option<(bool, Evidence)> {
        use crate::platform::keys::{parse, Key};
        let Op::Key(k) = op else { return None };
        let c = parse(k).ok()?;
        if c.mods.alt || c.mods.shift || c.mods.cmd == c.mods.ctrl { return None; }
        let copy = match c.key { Key::Char('c') => true, Key::Char('s') => false, _ => return None };
        Some((copy, self.desk.evidence(copy)))
    }
    pub(super) fn check_key(&self, was: Option<(bool, Evidence)>, v: &mut Value) {
        let Some((copy, was)) = was else { return };
        let proof = was.change(&self.desk.evidence(copy));
        if proof.is_none() && v["verified"] == true { return; }
        v["verified"] = json!(proof.is_some());
        v["note"] = json!(proof.unwrap_or("Sent, but I could not verify the effect."));
        if proof.is_none() { v["quiet"] = json!(true); v["uncertain"] = json!(true); }
    }
}

#[test]
fn only_the_same_documents_newer_time_counts() {
    let file = |name: &str, seconds| Evidence { file: Some((name.into(), std::time::UNIX_EPOCH + Duration::from_secs(seconds))), ..Default::default() };
    let before = file("one", 1);
    assert!(before.change(&file("two", 2)).is_none());
    assert!(before.change(&file("one", 1)).is_none());
    assert!(before.change(&file("one", 2)).is_some());
}
