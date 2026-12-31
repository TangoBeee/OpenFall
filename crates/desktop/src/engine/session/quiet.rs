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
    pub(super) fn evidence(&self, op: &Op) -> Option<(char, Evidence)> {
        use crate::platform::keys::{parse, Key};
        let Op::Key(k) = op else { return None };
        let c = parse(k).ok()?;
        if c.mods.alt || c.mods.shift || c.mods.cmd == c.mods.ctrl { return None; }
        match c.key {
            Key::Char('a') if c.mods.cmd == cfg!(target_os = "macos") => Some(('a', Evidence::default())),
            Key::Char(k @ ('c' | 's')) => Some((k, self.desk.evidence(k == 'c'))),
            _ => None,
        }
    }
    pub(super) fn check_key(&mut self, was: Option<(char, Evidence)>, v: &mut Value) {
        let Some((key, was)) = was else { return };
        if key == 'a' {
            // What is selected changes no name and no value: the field itself has to say it, whatever else moved.
            let all = |field: &Option<FocusedText>| field.as_ref().is_some_and(all_selected);
            let field = self.desk.focused_text();
            let mut done = all(&field);
            // The oldest text fields of Windows know no such key: there the text itself is told. In a terminal
            // the key goes to the start of the line, and that is what was meant.
            if !done && !risk::is_terminal(&self.app_name().to_lowercase()) {
                if let Some(field) = field.as_ref().filter(|f| !f.secure && !f.text.trim_end().is_empty()) {
                    let _ = self.desk.set_text_range(field, 0..field.text.len());
                    done = self.desk.focused_text().is_some_and(|now| now.field == field.field && now.text == field.text && all_selected(&now));
                }
                done = done || !field.as_ref().is_some_and(|f| f.secure) && self.desk.select_everything();
            }
            if done {
                v["verified"] = json!(true);
                v["note"] = json!("All of its text is selected.");
                for no in ["quiet", "uncertain"] { v.as_object_mut().map(|v| v.remove(no)); }
            }
            return;
        }
        let proof = was.change(&self.desk.evidence(key == 'c'));
        if proof.is_none() && v["verified"] == true { return; }
        v["verified"] = json!(proof.is_some());
        v["note"] = json!(proof.unwrap_or("Sent, but I could not verify the effect."));
        if proof.is_none() { v["quiet"] = json!(true); v["uncertain"] = json!(true); }
    }
}

/// Some fields end with a line break that is never part of a selection.
fn all_selected(f: &FocusedText) -> bool {
    !f.secure && !f.text.trim_end().is_empty() && f.range.start == 0 && f.range.end >= f.text.trim_end().len()
}
#[test]
fn only_a_whole_text_is_all_selected() {
    let f = |text: &str, range, secure| FocusedText { field: 1, text: text.into(), range, secure, plain_edit: false };
    assert!(all_selected(&f("violet sky", 0..10, false)) && all_selected(&f("violet sky\r", 0..10, false)));
    assert!(!all_selected(&f("violet sky", 0..6, false)) && !all_selected(&f("violet sky", 10..10, false)) && !all_selected(&f("", 0..0, false)) && !all_selected(&f("x", 0..1, true)));
}

#[test]
fn only_the_same_documents_newer_time_counts() {
    let file = |name: &str, seconds| Evidence { file: Some((name.into(), std::time::UNIX_EPOCH + Duration::from_secs(seconds))), ..Default::default() };
    let before = file("one", 1);
    assert!(before.change(&file("two", 2)).is_none());
    assert!(before.change(&file("one", 1)).is_none());
    assert!(before.change(&file("one", 2)).is_some());
}
