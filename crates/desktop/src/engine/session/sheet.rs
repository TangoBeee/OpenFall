//! Spreadsheets: writing into a cell by its name. The model reads the sheet and says what goes
//! where. Going there and typing is done here, and the sheet itself tells whether it was right.
use super::*;

/// A cell by its name, "B7" or "$B$7", as column and row from 1. Of "B2:C4" it is the first.
fn cell(s: &str) -> Option<(u32, u32)> {
    let s: String = s.trim().chars().filter(|c| *c != '$').collect();
    let s = s.split_once(':').map_or(s.as_str(), |(a, _)| a);
    let split = s.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = s.split_at(split);
    if letters.is_empty() || letters.len() > 3 || digits.len() > 7 || digits.starts_with('0') || !letters.bytes().all(|b| b.is_ascii_alphabetic()) { return None; }
    let col = letters.bytes().fold(0, |n, b| n * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1);
    Some((col, digits.parse().ok()?))
}
pub fn is_cell(s: &str) -> bool { cell(s).is_some() }
fn called((mut col, row): (u32, u32)) -> String {
    let mut out = vec![];
    while col > 0 {
        out.push(char::from(b'A' + ((col - 1) % 26) as u8));
        col = (col - 1) / 26;
    }
    out.iter().rev().collect::<String>() + &row.to_string()
}
/// What a formula says, whatever the sheet makes of its spaces and capitals.
fn plain(s: &str) -> String { s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect() }
/// The same content: a number may come back in another writing, as 8 for 8.0 or 1,200 for 1200.
fn same_content(want: &str, got: &str) -> bool {
    let number = |s: &str| s.trim().trim_start_matches(['$', '€', '£', '₹', '¥']).trim_end_matches('%').replace([',', ' '], "").parse::<f64>().ok();
    plain(want) == plain(got) || number(want).zip(number(got)).is_some_and(|(a, b)| (a - b).abs() < 1e-9 || want.trim().ends_with('%') && (a / 100. - b).abs() < 1e-9)
}
const BARS: [&str; 6] = ["formula", "input line", "fx", "ƒx", "ƒ", "eingabezeile"];

impl Session {
    /// Where the cursor of a spreadsheet stands, and what tells it. None when no sheet is in front.
    fn cursor(&self) -> Option<(usize, (u32, u32))> {
        let app = self.desk.app().to_lowercase();
        let is = |n: &Node| { let name = n.name.trim().to_lowercase(); BARS.iter().any(|b| name == *b || b.len() > 3 && name.contains(b)) };
        let sheet = ["excel", "google sheets", "libreoffice calc", "openoffice calc", "numbers", "spreadsheet", "gnumeric", "onlyoffice", ".xlsx", ".ods", ".csv"].iter().any(|k| app.contains(k)) || self.nodes.iter().any(is);
        if !sheet { return None; }
        // Its name box, or the words that say where it is. Not a cell that holds such a word.
        let all = || self.nodes.iter().enumerate().filter(|(_, n)| !n.toolbar && !matches!(n.role.as_str(), "cell" | "row"));
        all().find(|(_, n)| n.edit && !is(n) && cell(&n.value).is_some()).map(|(i, n)| (i, cell(&n.value).unwrap()))
            .or_else(|| all().find(|(_, n)| !n.edit && !is(n) && cell(if n.value.trim().is_empty() { &n.name } else { &n.value }).is_some())
                .map(|(i, n)| (i, cell(if n.value.trim().is_empty() { &n.name } else { &n.value }).unwrap())))
    }
    pub fn sheet(&self) -> bool { self.cursor().is_some() }
    /// The field that shows what the cell under the cursor holds.
    fn content(&self) -> Option<&Node> {
        let at = self.cursor()?.0;
        let bars = |by_name: bool| self.nodes.iter().enumerate().filter(move |(i, n)| *i != at && n.edit && !n.toolbar && (!by_name || BARS.iter().any(|b| n.name.trim().to_lowercase().contains(b)))).map(|(_, n)| n);
        let level = |n: &&Node| n.rect.zip(self.nodes[at].rect).is_some_and(|(a, b)| (a[1] + a[3] / 2. - b[1] - b[3] / 2.).abs() < 24. && a[2] > 150.);
        bars(true).next().or_else(|| bars(false).find(level))
    }
    fn reread(&mut self, gate: &dyn Gate) -> Result<()> {
        let nodes = self.read(gate)?;
        self.adopt(nodes);
        Ok(())
    }
    /// Until the cursor is at a cell that fits, or for so long.
    fn until_at(&mut self, most: u64, gate: &dyn Gate, fits: impl Fn((u32, u32)) -> bool) -> Result<(u32, u32)> {
        let begun = Instant::now();
        loop {
            self.reread(gate)?;
            let at = self.cursor().ok_or("The spreadsheet is not in front any more.")?.1;
            if fits(at) || begun.elapsed() > Duration::from_millis(most) { return Ok(at); }
            gate.sleep(Duration::from_millis(15))?;
        }
    }
    fn press_key(&mut self, key: &str, gate: &dyn Gate) -> Result<()> {
        gate.check()?;
        self.deliver(None, &Op::Key(key.into())).map_err(|e| format!("{UNKNOWN} ({e})"))
    }
    /// Put the cursor on this cell.
    fn go_to_cell(&mut self, to: (u32, u32), gate: &dyn Gate) -> Result<()> {
        self.reread(gate)?;
        let (mut i, mut at) = self.cursor().ok_or("No spreadsheet is in front.")?;
        // What stands half written in a cell or in the bar goes in first.
        if self.nodes.iter().enumerate().any(|(k, n)| k != i && n.focused && n.edit && !n.toolbar) {
            self.press_key("enter", gate)?;
            self.reread(gate)?;
            (i, at) = self.cursor().ok_or("No spreadsheet is in front.")?;
        }
        if at == to { return Ok(()); }
        if self.nodes[i].edit {
            self.deliver(Some(i), &Op::Fill(called(to)))?;
            self.press_key("enter", gate)?;
            at = self.until_at(1200, gate, |a| a == to)?;
        } else {
            for _ in 0..12 {
                let (dx, dy) = (to.0 as i64 - at.0 as i64, to.1 as i64 - at.1 as i64);
                if (dx, dy) == (0, 0) { break; }
                for (n, on, back) in [(dx, "right", "left"), (dy, "down", "up")] {
                    for _ in 0..n.unsigned_abs().min(80) { self.press_key(if n > 0 { on } else { back }, gate)?; }
                }
                let was = at;
                at = self.until_at(500, gate, |a| a == to)?;
                if at == was { break; }
            }
        }
        if at == to { Ok(()) } else { Err(format!("The cursor of the sheet is at {}, and could not be put on {}.", called(at), called(to))) }
    }

    /// Write into a cell. Tabs and line breaks in the text go on with the next column and row.
    pub(super) fn cell(&mut self, name: &str, text: &str, label: &str, gate: &dyn Gate) -> Result<Value> {
        let first = cell(name).ok_or_else(|| format!("{name:?} is no cell. Use its letter and number, such as cell D8 \"text\"."))?;
        if text.chars().count() > 5000 || text.contains('\0') { return Err("Text too long".into()); }
        self.reread(gate)?;
        let bar = self.content().cloned();
        if self.cursor().is_none() { return Err("No spreadsheet is in front that tells where its cursor is. Click the cell and type.".into()); }
        let before = self.nodes.clone();
        // The one that has to be asked about, if there is one. Its breaks go to other cells, not to a field.
        let worst = text.split(['\n', '\t']).find(|c| risk::reaches_out(c)).map_or_else(|| text.replace(['\n', '\t'], " "), str::to_string);
        let verdict = self.with_held(risk::assess(&Op::Type(worst), bar.as_ref(), &self.nodes, &self.desk.app(), self.ordered() && !(self.own() && self.said_that(text))));
        if self.mode != Mode::Run { return self.preview(&before, &verdict, gate); }
        if !self.demo { self.begin_acting()?; }
        self.allowed(verdict, None, text, format!("Write {} into the cell {}", visible(text), called(first)), label, gate)?;
        let rows: Vec<Vec<&str>> = text.trim_end_matches('\n').split('\n').map(|r| r.split('\t').collect()).collect();
        let (mut last, mut wrong) = ((first, ""), vec![]);
        for (y, row) in rows.iter().enumerate() {
            for (x, what) in row.iter().enumerate() {
                // One that is left empty in between stays as it is.
                if what.is_empty() && rows.len() + row.len() > 2 { continue; }
                let at = (first.0 + x as u32, first.1 + y as u32);
                self.go_to_cell(at, gate)?;
                if !self.put(at, what, false, gate)? { wrong.push(called(at)); }
                last = (at, what);
            }
        }
        self.last_act = Some(Instant::now());
        // What the last one holds now. A sheet may have finished the word its own way.
        let mut holds = None;
        if !last.1.is_empty() {
            self.go_to_cell(last.0, gate)?;
            holds = self.held_there(last.1, gate)?;
            if holds.as_ref().is_some_and(|h| !same_content(last.1, h)) {
                self.put(last.0, last.1, true, gate)?;
                self.go_to_cell(last.0, gate)?;
                holds = self.held_there(last.1, gate)?;
            }
        }
        self.fresh = self.read_at;
        let ok = wrong.is_empty() && holds.as_ref().is_none_or(|h| same_content(last.1, h));
        if ok && holds.is_some() { if let Some(plan) = &mut self.editor { plan.saw_cell(); } }
        let after = self.nodes.clone();
        let mut v = json!({"verified": ok, "changes": self.changes(&before, &after)});
        if !ok {
            v["note"] = json!(match holds {
                Some(h) if wrong.is_empty() => format!("{} holds {:?} now.", called(last.0), clip(&self.disclosure.mask(&h), 80)),
                _ => format!("The sheet did not take it at {}.", wrong.join(", ")),
            });
        }
        Ok(v)
    }
    /// What the bar shows of the cell under the cursor, once it is `want`, or after a moment.
    fn held_there(&mut self, want: &str, gate: &dyn Gate) -> Result<Option<String>> {
        let begun = Instant::now();
        loop {
            let now = self.content().map(|n| n.value.clone());
            if now.as_ref().is_none_or(|h| same_content(want, h)) || begun.elapsed() > Duration::from_millis(400) { return Ok(now); }
            gate.sleep(Duration::from_millis(20))?;
            self.reread(gate)?;
        }
    }
    /// Type over the cell under the cursor and confirm it. True once the cursor has gone on.
    /// `bare`: without the rest of a word that the sheet adds by itself.
    fn put(&mut self, at: (u32, u32), what: &str, bare: bool, gate: &dyn Gate) -> Result<bool> {
        if what.is_empty() { self.press_key("delete", gate)?; return Ok(true); }
        self.deliver(None, &Op::Type(what.into())).map_err(|e| format!("{UNKNOWN} ({e})"))?;
        if bare { self.press_key("forwarddelete", gate).or_else(|_| self.press_key("del", gate))?; }
        self.press_key("enter", gate)?;
        Ok(self.until_at(900, gate, |a| a != at)? != at)
    }
}

#[test]
fn cells_have_names() {
    for (s, c) in [("A1", (1, 1)), ("d8", (4, 8)), ("$B$7", (2, 7)), ("AA10", (27, 10)), ("B2:C4", (2, 2)), ("XFD1048576", (16384, 1048576))] { assert_eq!(cell(s), Some(c), "{s}"); }
    for s in ["", "A", "7", "A0", "ABCD1", "A1 total", "Sheet1", "ƒx", "12:30", "Q1 2027"] { assert!(cell(s).is_none(), "{s}"); }
    for c in [(1, 1), (26, 3), (27, 10), (52, 1), (703, 9), (16384, 5)] { assert_eq!(cell(&called(c)), Some(c)); }
    assert!(same_content("=sum(b2:b5)", "=SUM(B2:B5)") && same_content("1200", "1,200") && same_content("20%", "0.2") && same_content("8.0", "8") && !same_content("Pen", "Pencil") && !same_content("8", "80"));
}
