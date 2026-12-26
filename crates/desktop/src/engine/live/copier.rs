//! Copying a text that is shown a piece at a time, as typing tests do.
#[derive(Default)]
pub struct Copier {
    history: String,
    previous: Option<String>,
    cursor: usize,
    partial: bool,
    offered: String,
}
/// Allow one insertion, deletion or substitution in a longer word.
fn same(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let a = a.to_lowercase();
    let b = b.to_lowercase();
    if a == b {
        return true;
    }
    let (m, n) = (a.chars().count(), b.chars().count());
    if m < 4 || m.abs_diff(n) > 1 {
        return false;
    }
    let mut left = a.chars().peekable();
    let mut right = b.chars().peekable();
    while left.peek().is_some() && left.peek() == right.peek() {
        left.next();
        right.next();
    }
    if m >= n {
        left.next();
    }
    if n >= m {
        right.next();
    }
    left.eq(right)
}
impl Copier {
    pub fn new() -> Self {
        Self::default()
    }
    /// Use the longest visible suffix to survive a scroll or a reading error.
    pub fn next(&mut self, shown: &str) -> String {
        let stable = self.previous.as_deref() == Some(shown);
        self.previous = Some(shown.to_owned());
        let words: Vec<_> = shown.split_whitespace().collect();
        let history: Vec<_> = self.history.split_whitespace().collect();
        let mut best = 0;
        let mut end = 0;
        for i in 1..=words.len() {
            let len = history
                .iter()
                .rev()
                .zip(words[..i].iter().rev())
                .enumerate()
                .take_while(|(k, (a, b))| {
                    if *k == 0 && self.partial {
                        b.starts_with(**a)
                    } else {
                        same(a, b)
                    }
                })
                .count();
            if len > best
                || len == best
                    && len > 0
                    && (i < self.cursor, i.abs_diff(self.cursor))
                        < (end < self.cursor, end.abs_diff(self.cursor))
            {
                best = len;
                end = i
            }
        }
        let complete = stable
            || shown.ends_with(char::is_whitespace)
            || shown
                .trim_end_matches(['"', '\'', '”', '’', ')', ']'])
                .ends_with(['.', '!', '?', '…', '。', '！', '？']);
        let limit = words.len().saturating_sub(usize::from(!complete));
        let resume = self.partial && end > 0;
        let start = end - usize::from(resume);
        self.cursor = start;
        let mut out = String::new();
        if start < limit {
            if resume {
                let prefix = history.last().map_or(0, |w| w.len());
                out.push_str(&words[start][prefix..]);
            } else if !history.is_empty() && !self.history.ends_with(char::is_whitespace) {
                out.push(' ')
            }
            for (i, word) in words[start..limit].iter().enumerate() {
                if i > 0 {
                    out.push(' ')
                }
                if !resume || i > 0 {
                    out.push_str(word)
                }
            }
        }
        self.offered = out.clone();
        out
    }
    /// Record only confirmed keystrokes, including a possible partial word.
    pub fn typed(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.history.push_str(text);
        let rest = self.offered.strip_prefix(text).unwrap_or("");
        self.partial =
            !text.ends_with(char::is_whitespace) && rest.starts_with(|c: char| !c.is_whitespace());
        self.cursor = self
            .cursor
            .saturating_add(text.split_whitespace().count())
            .saturating_sub(usize::from(self.partial));
        self.offered = rest.to_owned();
    }
    pub fn count(&self) -> usize {
        self.history.split_whitespace().count() - usize::from(self.partial)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scrolling() {
        let mut c = Copier::new();
        for (s, want) in [
            ("One two\nthree four\nfive six", "One two three four five"),
            ("three four\nfive six\nseven eight", " six seven"),
            ("five six\nseVen eight\nnine ten.", " eight nine ten."),
            ("five six\nseven eight\nnine ten.", ""),
            ("New page", " New"),
            ("New page", " page"),
            ("New page", ""),
        ] {
            let t = c.next(s);
            assert_eq!(t, want);
            c.typed(&t)
        }
        assert_eq!(c.count(), 12)
    }
    #[test]
    fn repeats() {
        let mut c = Copier::new();
        let s = "the of the of the ";
        assert_eq!(c.next(s), "the of the of the");
        c.typed("the of the");
        assert_eq!(c.next(s), " of the");
        c.typed(" of the");
        assert_eq!(c.next(s), "");
    }
    #[test]
    fn unicode() {
        let mut c = Copier::new();
        assert_eq!(c.next("Café, déjà 東京！"), "Café, déjà 東京！");
        c.typed("Caf");
        assert_eq!(c.count(), 0);
        assert_eq!(c.next("Café, déjà 東京！"), "é, déjà 東京！");
        c.typed("é, déjà");
        assert_eq!(c.next("Café, déja 東京！"), " 東京！");
        assert!(same("hello", "helo"));
        assert!(!same("of", "on"));
    }
}
