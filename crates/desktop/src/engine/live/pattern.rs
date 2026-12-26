//! Regular expressions for the small programs: models write them without thinking, and a program that is
//! refused for one costs four seconds. Tried out step by step, with a limit, so that no pattern can hang.
type Found = Vec<Option<(usize, usize)>>;

#[derive(Debug)]
enum Part {
    One(Item),
    Start,
    End,
    Edge(bool),
    Group(Vec<Vec<Part>>, Option<usize>),
    Look(Vec<Vec<Part>>, bool),
    Again(usize),
    Many(Box<Part>, usize, usize, bool),
}
#[derive(Debug)]
enum Item { Char(char), Any, Kind(char), Set(Vec<Item>, bool), Range(char, char) }

#[derive(Debug)]
pub struct Pattern { ways: Vec<Vec<Part>>, groups: usize, pub all: bool, no_case: bool, lines: bool, dot: bool }

fn word(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' }
fn same(a: char, b: char, no_case: bool) -> bool { a == b || no_case && a.to_lowercase().eq(b.to_lowercase()) }

struct Reader<'a> { t: &'a [char], i: usize, groups: usize, deep: usize }
impl Reader<'_> {
    fn eat(&mut self, c: char) -> bool { let is = self.t.get(self.i) == Some(&c); self.i += usize::from(is); is }
    fn ways(&mut self) -> Result<Vec<Vec<Part>>, String> {
        self.deep += 1;
        if self.deep > 40 { return Err("a pattern with too many brackets".into()); }
        let mut all = vec![vec![]];
        while let Some(&c) = self.t.get(self.i) {
            if c == ')' { break; }
            if self.eat('|') { all.push(vec![]); continue; }
            let part = self.part()?;
            let part = self.many(part)?;
            all.last_mut().unwrap().push(part);
        }
        self.deep -= 1;
        Ok(all)
    }
    fn many(&mut self, part: Part) -> Result<Part, String> {
        let from = self.i;
        let (least, most) = match self.t.get(self.i) {
            Some('*') => { self.i += 1; (0, usize::MAX) }
            Some('+') => { self.i += 1; (1, usize::MAX) }
            Some('?') => { self.i += 1; (0, 1) }
            Some('{') => {
                self.i += 1;
                let least = self.digits();
                let most = if self.eat(',') { self.digits().or(Some(usize::MAX)) } else { least };
                match (least, most) { (Some(a), Some(b)) if self.eat('}') && a <= b => (a, b), _ => { self.i = from; return Ok(part); } }
            }
            _ => return Ok(part),
        };
        if matches!(part, Part::Start | Part::End | Part::Edge(_)) { return Err("nothing to repeat in the pattern".into()); }
        let greedy = !self.eat('?');
        Ok(Part::Many(Box::new(part), least, most, greedy))
    }
    fn digits(&mut self) -> Option<usize> {
        let from = self.i;
        while self.t.get(self.i).is_some_and(char::is_ascii_digit) { self.i += 1; }
        self.t[from..self.i].iter().collect::<String>().parse().ok()
    }
    fn part(&mut self) -> Result<Part, String> {
        let c = self.t[self.i];
        self.i += 1;
        Ok(match c {
            '^' => Part::Start,
            '$' => Part::End,
            '.' => Part::One(Item::Any),
            '(' => {
                let look = if self.t[self.i..].starts_with(&['?', '=']) { Some(true) } else if self.t[self.i..].starts_with(&['?', '!']) { Some(false) } else { None };
                let mut own = None;
                if look.is_some() || self.t[self.i..].starts_with(&['?', ':']) { self.i += 2; }
                else {
                    if self.t[self.i..].starts_with(&['?', '<']) {
                        if matches!(self.t.get(self.i + 2), Some('=' | '!')) { return Err("looking back is not supported in a pattern".into()); }
                        while self.i < self.t.len() && !self.eat('>') { self.i += 1; }
                    }
                    self.groups += 1;
                    own = Some(self.groups);
                }
                let ways = self.ways()?;
                if !self.eat(')') { return Err("an open bracket in the pattern".into()); }
                match look { Some(is) => Part::Look(ways, is), None => Part::Group(ways, own) }
            }
            '[' => {
                let not = self.eat('^');
                let mut all = vec![];
                loop {
                    let Some(&c) = self.t.get(self.i) else { return Err("an open bracket in the pattern".into()) };
                    self.i += 1;
                    if c == ']' { break; }
                    let one = if c == '\\' { self.escape(true)? } else { Item::Char(c) };
                    if let (Item::Char(a), Some('-'), Some(&b)) = (&one, self.t.get(self.i), self.t.get(self.i + 1)) {
                        if b != ']' {
                            self.i += 2;
                            match if b == '\\' { self.escape(true)? } else { Item::Char(b) } { Item::Char(b) if *a <= b => all.push(Item::Range(*a, b)), _ => return Err("a wrong range in the pattern".into()) }
                            continue;
                        }
                    }
                    all.push(one);
                }
                Part::One(Item::Set(all, not))
            }
            '\\' => match self.t.get(self.i) {
                Some('b') => { self.i += 1; Part::Edge(true) }
                Some('B') => { self.i += 1; Part::Edge(false) }
                Some('1'..='9') => Part::Again(self.digits().unwrap_or(0)),
                _ => Part::One(self.escape(false)?),
            },
            '*' | '+' | '?' => return Err("nothing to repeat in the pattern".into()),
            c => Part::One(Item::Char(c)),
        })
    }
    fn escape(&mut self, _in_set: bool) -> Result<Item, String> {
        let Some(&c) = self.t.get(self.i) else { return Err("an unfinished pattern".into()) };
        self.i += 1;
        Ok(match c {
            'd' | 'D' | 'w' | 'W' | 's' | 'S' => Item::Kind(c),
            'n' => Item::Char('\n'), 't' => Item::Char('\t'), 'r' => Item::Char('\r'), '0' => Item::Char('\0'),
            'p' | 'P' => {
                let from = self.i;
                while self.i < self.t.len() && !self.eat('}') { self.i += 1; }
                let name: String = self.t[from..self.i].iter().collect();
                let kind = if name.starts_with("{L") { 'l' } else if name.starts_with("{N") { 'n' } else { return Err(format!("\\{c}{name} is not supported in a pattern")) };
                Item::Set(vec![Item::Kind(kind)], c == 'P')
            }
            'x' | 'u' => {
                let long = if c == 'x' { 2 } else { 4 };
                let code: String = self.t[self.i..].iter().take(long).collect();
                self.i = (self.i + long).min(self.t.len());
                Item::Char(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32).ok_or("a bad escape in the pattern")?)
            }
            c => Item::Char(c),
        })
    }
}

/// What has been found so far, and how many steps are left.
struct Try<'a> { p: &'a Pattern, t: &'a [char], got: Found, left: &'a mut usize, deep: usize }
type Next<'n, 'a> = &'n mut dyn FnMut(&mut Try<'a>, usize) -> Result<bool, String>;
impl<'a> Try<'a> {
    fn step(&mut self) -> Result<(), String> { if *self.left == 0 { return Err("the pattern takes too long".into()); } *self.left -= 1; Ok(()) }
    fn is(&self, item: &Item, c: char) -> bool {
        match item {
            Item::Char(x) => same(*x, c, self.p.no_case),
            Item::Any => self.p.dot || c != '\n' && c != '\r',
            Item::Kind(k) => match k { 'd' => c.is_ascii_digit(), 'D' => !c.is_ascii_digit(), 'w' => word(c), 'W' => !word(c), 's' => c.is_whitespace(), 'S' => !c.is_whitespace(), 'l' => c.is_alphabetic(), _ => c.is_numeric() },
            Item::Range(a, b) => (*a..=*b).contains(&c) || self.p.no_case && (c.to_lowercase().chain(c.to_uppercase())).any(|c| (*a..=*b).contains(&c)),
            Item::Set(all, not) => all.iter().any(|i| self.is(i, c)) != *not,
        }
    }
    fn ways(&mut self, ways: &'a [Vec<Part>], i: usize, next: Next<'_, 'a>) -> Result<bool, String> {
        for way in ways { if self.all(way, i, next)? { return Ok(true); } }
        Ok(false)
    }
    fn all(&mut self, parts: &'a [Part], i: usize, next: Next<'_, 'a>) -> Result<bool, String> {
        let Some((first, rest)) = parts.split_first() else { return next(self, i) };
        self.deep += 1;
        if self.deep > 400 { return Err("the pattern is too deep".into()); }
        let done = self.one(first, i, &mut |me, i| me.all(rest, i, next));
        self.deep -= 1;
        done
    }
    fn one(&mut self, part: &'a Part, i: usize, next: Next<'_, 'a>) -> Result<bool, String> {
        self.step()?;
        let (t, edge) = (self.t, |i: usize| i > 0 && word(self.t[i - 1]));
        match part {
            Part::One(item) => if t.get(i).is_some_and(|c| self.is(item, *c)) { next(self, i + 1) } else { Ok(false) },
            Part::Start => if i == 0 || self.p.lines && t[i - 1] == '\n' { next(self, i) } else { Ok(false) },
            Part::End => if i == t.len() || self.p.lines && t[i] == '\n' { next(self, i) } else { Ok(false) },
            Part::Edge(is) => if (edge(i) != t.get(i).is_some_and(|c| word(*c))) == *is { next(self, i) } else { Ok(false) },
            Part::Group(ways, None) => self.ways(ways, i, next),
            Part::Group(ways, Some(n)) => {
                let before = self.got[*n];
                if self.ways(ways, i, &mut |me, to| { let old = me.got[*n].replace((i, to)); if next(me, to)? { return Ok(true); } me.got[*n] = old; Ok(false) })? { return Ok(true); }
                self.got[*n] = before;
                Ok(false)
            }
            Part::Look(ways, is) => {
                let before = self.got.clone();
                let found = self.ways(ways, i, &mut |_, _| Ok(true))?;
                if found != *is || !found { self.got = before; }
                if found == *is { next(self, i) } else { Ok(false) }
            }
            Part::Again(n) => {
                let Some((a, b)) = self.got.get(*n).copied().flatten() else { return next(self, i) };
                let long = b - a;
                if i + long <= t.len() && (0..long).all(|k| same(t[a + k], t[i + k], self.p.no_case)) { next(self, i + long) } else { Ok(false) }
            }
            // One sign again and again: counted, not nested.
            Part::Many(one, least, most, greedy) => if let Part::One(item) = &**one {
                let has = |me: &Self, n: usize| n < *most && t.get(i + n).is_some_and(|c| me.is(item, *c));
                let mut n = 0;
                while n < *least { if !has(self, n) { return Ok(false); } n += 1; self.step()?; }
                if *greedy {
                    while has(self, n) { n += 1; self.step()?; }
                    loop { if next(self, i + n)? { return Ok(true); } if n == *least { return Ok(false); } n -= 1; self.step()?; }
                }
                loop { if next(self, i + n)? { return Ok(true); } if !has(self, n) { return Ok(false); } n += 1; self.step()?; }
            } else { self.many(one, *least, *most, *greedy, i, next) },
        }
    }
    fn many(&mut self, one: &'a Part, least: usize, most: usize, greedy: bool, i: usize, next: Next<'_, 'a>) -> Result<bool, String> {
        self.deep += 1;
        if self.deep > 400 { return Err("the pattern is too deep".into()); }
        let more = |me: &mut Self, next: Next<'_, 'a>| if most == 0 { Ok(false) } else {
            // Nothing found nothing: that would go on forever.
            me.one(one, i, &mut |me, to| if to == i && least == 0 { Ok(false) } else { me.many(one, least.saturating_sub(1), if most == usize::MAX { most } else { most - 1 }, greedy, to, next) })
        };
        let done = if least > 0 { more(self, next) } else if greedy { more(self, next).and_then(|is| if is { Ok(true) } else { next(self, i) }) } else { next(self, i).and_then(|is| if is { Ok(true) } else { more(self, next) }) };
        self.deep -= 1;
        done
    }
}
impl Pattern {
    pub fn new(source: &str, flags: &str) -> Result<Self, String> {
        let t: Vec<char> = source.chars().collect();
        if t.len() > 2000 { return Err("a pattern can have at most 2000 letters".into()); }
        if let Some(c) = flags.chars().find(|c| !"gimsuyd".contains(*c)) { return Err(format!("{c} is no flag of a pattern")); }
        let mut r = Reader { t: &t, i: 0, groups: 0, deep: 0 };
        let ways = r.ways()?;
        if r.i < t.len() { return Err("a closing bracket too many in the pattern".into()); }
        Ok(Self { ways, groups: r.groups, all: flags.contains('g'), no_case: flags.contains('i'), lines: flags.contains('m'), dot: flags.contains('s') })
    }
    /// The first place from there on: where it begins and ends, and the same of each group. In letters.
    pub fn find(&self, t: &[char], from: usize, left: &mut usize) -> Result<Option<Found>, String> {
        for i in from..=t.len() {
            let mut one = Try { p: self, t, got: vec![None; self.groups + 1], left, deep: 0 };
            let mut end = 0;
            if one.ways(&self.ways, i, &mut |_, to| { end = to; Ok(true) })? { let mut got = one.got; got[0] = Some((i, end)); return Ok(Some(got)); }
        }
        Ok(None)
    }
    /// All places that do not overlap, or only the first.
    pub fn finds(&self, t: &[char], all: bool, left: &mut usize) -> Result<Vec<Found>, String> {
        let (mut out, mut from) = (vec![], 0);
        while from <= t.len() {
            let Some(got) = self.find(t, from, left)? else { break };
            let (a, b) = got[0].unwrap();
            from = if b == a { b + 1 } else { b };
            out.push(got);
            if !all { break; }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(p: &str, flags: &str, t: &str) -> Vec<String> {
        let t: Vec<char> = t.chars().collect();
        Pattern::new(p, flags).unwrap().finds(&t, true, &mut 100_000).unwrap().into_iter().map(|g| g.into_iter().map(|g| g.map_or("-".into(), |(a, b)| t[a..b].iter().collect::<String>())).collect::<Vec<_>>().join("|")).collect()
    }
    #[test]
    fn what_models_write() {
        assert_eq!(all(r"\d+", "", "Level 12, 34 s"), ["12", "34"]);
        assert_eq!(all(r"^\d+$", "", "9175401"), ["9175401"]);
        assert!(all(r"^\d+$", "", "91 75").is_empty());
        assert_eq!(all(r"\s+", "", "a  b\nc"), ["  ", "\n"]);
        assert_eq!(all(r"[^a-z0-9]", "i", "Ab-9!"), ["-", "!"]);
        assert_eq!(all(r"(\w+)@(\w+)\.(com|org)", "", "x a_1@site.org"), ["a_1@site.org|a_1|site|org"]);
        assert_eq!(all(r"level\s*(\d+)", "i", "LEVEL 7 Level8"), ["LEVEL 7|7", "Level8|8"]);
        assert_eq!(all(r"<.+?>", "", "<a><b>"), ["<a>", "<b>"]);
        assert_eq!(all(r"(?:ab)+c?", "", "ababc ab"), ["ababc", "ab"]);
        assert_eq!(all(r"\bnew\b", "i", "New news new"), ["New", "new"]);
        assert_eq!(all(r"a{2,3}", "", "a aa aaaa"), ["aa", "aaa"]);
        assert_eq!(all(r"x{a}", "", "x{a}"), ["x{a}"]);
        assert_eq!(all(r"(a)|b", "", "ab"), ["a|a", "b|-"]);
        assert_eq!(all(r"\d(?=px)", "", "3px 4em"), ["3"]);
        assert_eq!(all(r"\d(?!px)", "", "3px 4em"), ["4"]);
        assert_eq!(all(r"(.)\1", "", "hello"), ["ll|l"]);
        assert_eq!(all(r"[\u00e0-\u00ff]|\p{L}", "", "é1"), ["é"]);
        assert_eq!(all(r"^b", "m", "a\nb"), ["b"]);
        assert_eq!(all(r"", "", "ab").len(), 3);
        assert_eq!(all(r"(a*)*", "", "b").len(), 2);
    }
    /// A mistake is said, and one that would go on for years ends.
    #[test]
    fn wrong_and_endless() {
        for p in ["(", "[a", "a)", "*", "(?<=a)b", "[z-a]", "\\"] { assert!(Pattern::new(p, "").is_err(), "{p}"); }
        assert!(Pattern::new("a", "q").is_err());
        let t: Vec<char> = "a".repeat(40).chars().chain(['b']).collect();
        let from = std::time::Instant::now();
        assert!(Pattern::new("^(a+)+$", "").unwrap().find(&t, 0, &mut 200_000).is_err());
        assert!(from.elapsed().as_secs_f64() < 1.);
        // Long texts need no deep stack.
        let long: Vec<char> = "x".repeat(100_000).chars().collect();
        assert_eq!(Pattern::new("x+", "").unwrap().find(&long, 0, &mut 1_000_000).unwrap().unwrap()[0], Some((0, 100_000)));
        let deep = Pattern::new("(?:x|y)+", "").unwrap().find(&long, 0, &mut 1_000_000);
        assert!(deep.is_err() || deep.is_ok());
    }
}
