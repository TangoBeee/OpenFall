//! A model can get stuck and write the same few words until its limit is reached, which takes minutes. What it had
//! said before that is good; the rest is not worth waiting for.
#[derive(Default)]
pub struct Stuck { tail: Vec<char> }

/// So many letters of nothing else, and so many times the same.
const LONG: usize = 160;
const TIMES: usize = 20;
/// Within one line it may be a text that is wanted like that.
const ONE_LINE: usize = 2000;

/// Signs that nobody sees: no text has so many of them in a row.
const UNSEEN: usize = 8;
pub fn unseen(c: char) -> bool { matches!(c, '\u{200b}' | '\u{2060}'..='\u{2064}' | '\u{feff}') }

impl Stuck {
    /// Whether the reply goes round in circles with this piece of it.
    pub fn is(&mut self, chunk: &str) -> bool {
        if chunk.is_empty() { self.tail.clear(); }
        self.tail.extend(chunk.chars());
        if self.tail.len() > 2 * ONE_LINE { self.tail.drain(..self.tail.len() - ONE_LINE); }
        let t = &self.tail;
        if t.iter().rev().filter(|c| !c.is_whitespace()).take_while(|c| unseen(**c)).count() >= UNSEEN { return true; }
        (2..=80).any(|p| {
            let need = LONG.max(p * TIMES);
            let Some(from) = t.len().checked_sub(need) else { return false };
            let part = &t[t.len() - p..];
            // Rows of blanks, lines and numbers are tables and drawings.
            if part.iter().filter(|c| c.is_alphabetic()).count() < 2 { return false; }
            let need = if part.contains(&'\n') { need } else { ONE_LINE };
            t.len() >= need && (from.min(t.len() - need) + p..t.len()).all(|i| t[i] == t[i - p])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn after(text: &str) -> Option<usize> {
        let mut s = Stuck::default();
        text.chars().collect::<Vec<_>>().chunks(5).position(|c| s.is(&c.iter().collect::<String>())).map(|n| n * 5)
    }
    #[test]
    fn a_reply_that_goes_round_in_circles_is_noticed() {
        let at = after(&format!("click 615 244\nwait 0.3\n{}", " front\n".repeat(3000))).unwrap();
        assert!(at < 250, "{at}");
        assert!(after(&format!("done \"ok\"\n{}", "I will look again.\nThen I click.\n".repeat(90))).is_some());
        assert!(after(&"front ".repeat(1500)).is_some());
        let at = after(&format!("keep\n{}", "\u{200b}".repeat(2559))).unwrap();
        assert!(at < 20, "{at}");
        // Bits as they come, however they are cut.
        let mut s = Stuck::default();
        assert_eq!((0..60).filter(|_| s.is(" front\n")).count(), 60 - 22);
    }
    #[test]
    fn what_is_wanted_like_that_is_not() {
        for t in ["press \"down\"\n".repeat(12), "type \"ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha ha\"\n".into(), "-".repeat(900), "0,0,0,0\n".repeat(200), " ".repeat(500), "\u{200b}a\u{200b}\u{feff}b ".repeat(20), (0..200).map(|n| format!("click {n} 40\n")).collect()] {
            assert_eq!(after(&t), None, "{t:.20}");
        }
    }
}
