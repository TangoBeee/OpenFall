//! A turn may have multiple generation attempts. Only complete actions commit.
use crate::{
    engine::lines::{parse, Line, Splitter},
    engine::session::Result,
};

#[derive(Default)]
pub struct Guard {
    splitter: Splitter,
    committed: Vec<Line>,
    cursor: usize,
}

impl Guard {
    pub fn push(&mut self, chunk: &str) -> Vec<String> {
        if chunk.is_empty() {
            self.cursor = 0;
            self.splitter = Splitter::default();
        }
        self.splitter.push(chunk)
    }

    pub fn accept(&mut self, line: &str) -> Result<bool> {
        match parse(line) {
            None | Some(Ok(Line::Say(_))) => Ok(true),
            Some(Ok(act @ Line::Act { .. })) => {
                let old = self.committed.get(self.cursor);
                if old.is_some_and(|previous| previous != &act) {
                    return Err("Stopped: restarted plan changed an earlier step.".into());
                }
                self.cursor += 1;
                if old.is_some() {
                    return Ok(false);
                }
                self.committed.push(act);
                Ok(true)
            }
            // Remarks between commands count for nothing, in a plan that is told again too.
            Some(Err(e)) if crate::agent::guard::is_prose(line, &e) => Ok(true),
            _ => self.complete().map(|_| true),
        }
    }

    pub fn tail(&mut self) -> Option<String> {
        self.splitter.finish()
    }

    pub fn complete(&self) -> Result<()> {
        if self.cursor != self.committed.len() {
            return Err("Stopped: restarted plan omitted earlier steps.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retries_preserve_positions() {
        let mut g = Guard::default();
        for _ in 0..2 {
            assert!(g.accept("key tab").unwrap());
        }
        g.push("unfinished");
        g.push("");
        assert_eq!(g.push("key tab\n"), ["key tab"]);
        assert!(g.accept("Now the rest of it, as planned before.").unwrap());
        assert!(!g.accept("key tab").unwrap());
        assert!(g.complete().is_err());
        assert!(g.accept("done").is_err());
        assert!(g.accept("key enter").is_err());
        assert!(!g.accept("key tab").unwrap());
        assert!(g.accept("key enter").unwrap());
        g.complete().unwrap();
    }
}

/// Reassemble providers that supply byte offsets. A gap never reaches the parser.
#[derive(Default)]
pub struct Deltas {
    pub text: String,
    pending: std::collections::BTreeMap<usize, String>,
}
impl Deltas {
    pub fn append(&mut self, offset: Option<u64>, chunk: &str) -> Result<&str> {
        let start = self.text.len();
        let offset = offset.unwrap_or(start as u64) as usize;
        if let Some(old) = self.pending.get(&offset) {
            if !chunk.starts_with(old) && !old.starts_with(chunk) {
                return Err("Conflicting stream deltas".into());
            }
            if old.len() >= chunk.len() {
                return Ok("");
            }
        }
        self.pending.insert(offset, chunk.into());
        while self.pending.first_key_value().is_some_and(|(&i, _)| i <= self.text.len()) {
            let (i, part) = self.pending.pop_first().unwrap();
            let overlap = (self.text.len() - i).min(part.len());
            if self.text.as_bytes()[i..i + overlap] != part.as_bytes()[..overlap] {
                return Err("Conflicting stream deltas".into());
            }
            self.text.push_str(&part[overlap..]);
        }
        Ok(&self.text[start..])
    }

    pub fn finish(self) -> Result<String> {
        if !self.pending.is_empty() {
            return Err("Incomplete stream".into());
        }
        Ok(self.text)
    }
}

#[test]
fn offset_retransmission() {
    let mut d = Deltas::default();
    assert_eq!(d.append(Some(4), "tab\n").unwrap(), "");
    assert_eq!(d.append(Some(0), "key ").unwrap(), "key tab\n");
    assert_eq!(d.append(Some(0), "key tab\n").unwrap(), "");
    assert!(d.append(Some(4), "esc").is_err());
    assert_eq!(d.append(Some(6), "b\nkey enter").unwrap(), "key enter");
}
