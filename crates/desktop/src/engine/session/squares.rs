//! A board whose squares are controls of their own, named by what stands on them and by their place:
//! "white pawn, e2", "e4". That is how a board is told to people who cannot see it, and it is all that a
//! game needs: what stands where is read instead of looked at, what moved is known for sure, and a square
//! is pressed by its name, wherever it is drawn.
use super::*;
use std::collections::BTreeSet;

/// One square: its place, what stands there (nothing on an empty one), what else is to be known of it
/// ("on" when it is chosen, "disabled"), and which control it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Square { pub at: String, pub on: String, state: &'static str, index: usize }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board { pub squares: Vec<Square> }

/// What is somewhere else than before. Without a `from` it is new on the board, without a `to` it is gone.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved { pub on: String, pub from: Option<String>, pub to: Option<String> }

/// What came of a move of one's own.
#[derive(Debug, PartialEq)]
pub enum Made { Moved(Vec<Moved>), Not(String) }

/// What came of waiting for the other side.
#[derive(Debug, PartialEq)]
pub enum Theirs { Moved(Vec<Moved>), Over(String), Opened, Said, Nothing }

fn words(text: &str) -> impl Iterator<Item = &str> { text.split(|c: char| !c.is_alphanumeric() && !('\u{900}'..='\u{97f}').contains(&c)).filter(|w| !w.is_empty()) }

/// A place is a letter and a number: "e4", "B12".
fn is_place(word: &str) -> bool {
    let mut c = word.chars();
    c.next().is_some_and(|c| c.is_ascii_alphabetic()) && (1..=2).contains(&c.as_str().len()) && !c.as_str().starts_with('0') && c.as_str().bytes().all(|b| b.is_ascii_digit())
}

/// The one place that a name holds, and what else it says: "white pawn, e2", "E4", "b1: black knight", "a3, empty".
fn placed(name: &str) -> Option<(String, String)> {
    let mut at = words(name).filter(|w| is_place(w));
    let place = at.next().filter(|_| at.next().is_none())?;
    let rest: Vec<&str> = words(name).filter(|w| *w != place && !["on", "at", "the", "square", "field", "empty", "blank", "vacant"].contains(&w.to_lowercase().as_str())).collect();
    Some((place.to_lowercase(), rest.join(" ")))
}

/// Places in words of the model's or a person's: "e2 e4", "e2-e4", "e2e4", "from e2 to e4".
pub fn places(said: &str) -> Vec<String> {
    let mut out = vec![];
    for w in words(said) {
        let w = w.to_lowercase();
        // "e7e8q" also says what the pawn becomes.
        let bytes = w.as_bytes();
        let mut i = 0;
        let mut found = vec![];
        while i < bytes.len() && bytes[i].is_ascii_lowercase() {
            let end = (i + 1..bytes.len()).take(2).take_while(|k| bytes[*k].is_ascii_digit()).last();
            let Some(end) = end else { break };
            found.push(w[i..=end].to_string());
            i = end + 1;
        }
        if !found.is_empty() && found.iter().all(|p| is_place(p)) && (i == bytes.len() || i + 1 == bytes.len() && found.len() > 1) { out.extend(found); }
    }
    out
}

impl Board {
    /// The board among these controls, when there is one: as good as all squares of a rectangle, each once.
    pub fn of(nodes: &[Node]) -> Option<Board> {
        let mut kinds: HashMap<&str, Vec<Square>> = HashMap::new();
        for (index, n) in nodes.iter().enumerate().filter(|(_, n)| n.click && !n.edit && !n.toolbar && (2..=80).contains(&n.name.len())) {
            let state = if !n.enabled { "disabled" } else if n.value == "on" { "on" } else { "" };
            if let Some((at, on)) = placed(&n.name) { kinds.entry(n.role.as_str()).or_default().push(Square { at, on, state, index }); }
        }
        // The squares of one board are controls of one kind. A list of the moves may name the same places, smaller.
        let mut squares = kinds.into_values().max_by_key(Vec::len).filter(|s| s.len() >= 9)?;
        // The cells of a sheet have such names too, and what they hold is no piece.
        if squares.iter().map(|s| &nodes[s.index]).any(|n| !["", "on", "off"].contains(&n.value.as_str()) && n.value != n.name) { return None; }
        let size = |s: &Square| nodes[s.index].rect.map_or(0., |r| r[2] * r[3]);
        let mut best: HashMap<String, (f64, usize)> = HashMap::new();
        for s in &squares { let e = best.entry(s.at.clone()).or_insert((-1., 0)); if size(s) > e.0 { *e = (size(s), s.index); } }
        squares.retain(|s| best[&s.at].1 == s.index);
        let letters: BTreeSet<u8> = squares.iter().map(|s| s.at.as_bytes()[0]).collect();
        let numbers: BTreeSet<usize> = squares.iter().filter_map(|s| s.at[1..].parse().ok()).collect();
        let (c, r) = (letters.len(), numbers.len());
        // Some boards have no column called "i", because it looks like a "j".
        let span = (letters.last()? - b'a') as usize + 1;
        let wide = letters.contains(&b'a') && (span == c || span == c + 1 && !letters.contains(&b'i'));
        let high = numbers.contains(&1) && numbers.last() == Some(&r);
        // Of some only the dark squares are told: nothing ever stands on the others.
        let whole = squares.len() >= 9 && squares.len() * 100 >= c * r * 45;
        (wide && high && whole && (3..=19).contains(&c) && (3..=19).contains(&r)).then_some(Board { squares })
    }

    fn on(&self, at: &str) -> Option<&Square> { self.squares.iter().find(|s| s.at == at) }
    /// What stands at this place, "" for nothing. None when there is no such square.
    pub fn there(&self, at: &str) -> Option<&str> { self.on(at).map(|s| s.on.as_str()) }

    /// What stands where, in one line.
    pub fn text(&self) -> String {
        let mut kinds: Vec<(&str, Vec<&str>)> = vec![];
        for s in &self.squares {
            match kinds.iter_mut().find(|k| k.0 == s.on) { Some(k) => k.1.push(&s.at), None => kinds.push((&s.on, vec![&s.at])) }
        }
        let free = kinds.iter().position(|k| k.0.is_empty()).map(|i| kinds.remove(i).1).unwrap_or_default();
        let mut out: Vec<String> = kinds.iter().map(|(on, at)| format!("{on} {}", at.join(" "))).collect();
        if free.len() == self.squares.len() && free.len() > 25 { out.push("all squares are empty".into()); }
        else if !free.is_empty() { out.push(if free.len() <= 12 || self.squares.len() <= 25 { format!("empty {}", free.join(" ")) } else { "the others are empty".into() }); }
        // Seats that are taken, and those that were chosen. While somebody thinks, a whole board may be out of reach.
        for state in ["on", "disabled"] {
            let such: Vec<&str> = self.squares.iter().filter(|s| s.state == state).map(|s| s.at.as_str()).collect();
            if (1..self.squares.len()).contains(&such.len()) { out.push(format!("({state}) {}", such.join(" "))); }
        }
        out.join("; ")
    }

    /// Whether a move over these places was made: what stood on the first is gone, or something else is on the
    /// last. What moves elsewhere is the other side's.
    fn went(&self, old: &Board, path: &[&str]) -> bool { [path.first(), path.last()].into_iter().flatten().any(|at| self.there(at) != old.there(at)) }
    /// What has moved since it was like that.
    pub fn since(&self, old: &Board) -> Vec<Moved> {
        let mut gone: Vec<&Square> = old.squares.iter().filter(|s| !s.on.is_empty() && self.there(&s.at) != Some(&s.on)).collect();
        let mut out = vec![];
        for s in self.squares.iter().filter(|s| !s.on.is_empty() && old.there(&s.at) != Some(&s.on)) {
            let from = gone.iter().position(|g| g.on == s.on).map(|i| gone.remove(i).at.clone());
            out.push(Moved { on: s.on.clone(), from, to: Some(s.at.clone()) });
        }
        out.extend(gone.into_iter().map(|g| Moved { on: g.on.clone(), from: Some(g.at.clone()), to: None }));
        out
    }

    /// The two words that tell the sides apart, by their beginnings: every piece is called by one of them,
    /// and none by both. "whit" and "blac" of "white pawn", "black rook", and so on in any language.
    pub fn sides(&self) -> Option<[String; 2]> {
        let mut names: Vec<Vec<String>> = vec![];
        for s in self.squares.iter().filter(|s| !s.on.is_empty()) { let n = stems(&s.on); if !names.contains(&n) { names.push(n); } }
        let first = names.first()?.clone();
        first.into_iter().find_map(|a| {
            let mut rest = names.iter().filter(|n| !n.contains(&a));
            let others = rest.clone();
            let b = rest.next()?.iter().find(|b| others.clone().all(|n| n.contains(b)) && names.iter().all(|n| !(n.contains(&a) && n.contains(b))))?;
            Some([a, b.clone()])
        })
    }
}

fn stems(name: &str) -> Vec<String> { words(name).map(|w| w.to_lowercase().chars().take(4).collect()).collect() }
/// Whether a piece is one of that side (see `Board::sides`).
pub fn is_of(piece: &str, side: &str) -> bool { stems(piece).iter().any(|w| w == side) }

/// What moved, in words: "white pawn e4 → d5 (takes black pawn)".
pub fn told(moves: &[Moved]) -> String {
    let taken = |at: &str| moves.iter().find(|m| m.to.is_none() && m.from.as_deref() == Some(at));
    let mut out = vec![];
    for m in moves {
        match (&m.from, &m.to) {
            (from, Some(to)) => {
                let takes = taken(to).map(|t| format!(" (takes {})", t.on)).unwrap_or_default();
                out.push(match from { Some(from) => format!("{} {from} → {to}{takes}", m.on), None => format!("{} on {to} now{takes}", m.on) });
            }
            (Some(from), None) if moves.iter().any(|o| o.to.as_deref() == Some(from)) => {}
            (Some(from), None) => out.push(format!("{} gone from {from}", m.on)),
            _ => {}
        }
    }
    out.join(", ")
}

impl Session {
    // "Empty" after two coordinates describes the square. Alone it can mean empty the bin.
    pub(super) fn vacant_square(&self, n: &Node) -> bool {
        fn square(n: &Node) -> Option<(usize, usize)> {
            if n.role != "button" || !n.click || n.toolbar || n.layer.is_some() { return None; }
            let label = n.name.to_ascii_lowercase();
            let (r, c) = label.strip_prefix("row ")?.split_once(" column ")?;
            Some((r.parse().ok()?, c.split_once(':')?.0.parse().ok()?))
        }
        let Some((row, col)) = square(n) else { return false };
        n.name.to_ascii_lowercase().ends_with(": empty") && n.name.matches(':').count() == 1
            && n.value.is_empty() && crate::agent::guard::plays(&self.user_request)
            && self.nodes.iter().filter_map(square).any(|(r,c)| r == row && c != col)
            && self.nodes.iter().filter_map(square).any(|(r,c)| r != row && c == col)
    }

    /// The board in front, when every square of it is a control with a name.
    pub fn board(&self) -> Option<Board> { Board::of(&self.nodes) }

    /// The same, all of it: a reading that ran out of time has only some of its squares, and one that failed none.
    pub fn board_whole(&mut self, old: &Board, gate: &dyn Gate) -> Result<Option<Board>> {
        let begun = Instant::now();
        loop {
            let now = self.board();
            if now.as_ref().is_some_and(|b| b.squares.len() >= old.squares.len()) || begun.elapsed() > Duration::from_millis(1200) || now.is_none() && self.dialogs() > 0 { return Ok(now); }
            gate.sleep(Duration::from_millis(80))?;
            match self.sync_instance().and_then(|_| self.read(gate)) { Ok(now) => self.adopt(now), Err(_) => gate.check()? }
        }
    }
    /// How much of the window belongs to a box on top of it.
    pub fn dialogs(&self) -> usize { self.nodes.iter().filter(|n| n.layer == Some("dialog")).count() }

    /// The squares among these controls, and the one row that tells all of them.
    pub(super) fn board_row(&self, nodes: &[Node]) -> Option<(HashSet<usize>, String)> {
        let board = Board::of(nodes)?;
        let game = crate::agent::guard::live(&self.user_request) || crate::agent::guard::by_turns(&self.desk.app());
        let play = if game { "; the game itself: play" } else { "" };
        let row = format!("#board of {} squares, each a control with a name (to press one: click {:?}{play}): {}", board.squares.len(), board.squares[0].at, self.disclosure.mask(&board.text()));
        Some((board.squares.iter().map(|s| s.index).collect(), row))
    }

    /// The square that a label means: "e4", "white pawn, e2", "the knight on g1". An error where something else
    /// stands there by now. None when it means no square.
    pub(super) fn square(&self, label: &str) -> Option<Result<usize>> {
        let (at, on) = placed(label)?;
        let board = self.board()?;
        let s = board.on(&at)?;
        let there: Vec<String> = words(&s.on).map(str::to_lowercase).collect();
        let known = |w: &str| board.squares.iter().any(|s| words(&s.on).any(|k| k.to_lowercase() == w));
        let said: Vec<String> = words(&on).map(str::to_lowercase).collect();
        if said.iter().all(|w| there.contains(w)) { return Some(Ok(self.node_ids[s.index])); }
        said.iter().all(|w| known(w)).then(|| Err(if s.on.is_empty() { format!("{at} is empty: no {on} stands there now.") } else { format!("On {at} stands a {}, no {on}.", s.on) }))
    }

    /// The places of two controls that are squares of one board, in an app of its own. A page knows better what a
    /// drag does on its board.
    pub(super) fn over_a_board(&self, from: usize, to: usize) -> Option<Vec<String>> {
        if crate::platform::is_browser(&self.app_name()) { return None; }
        let at = |id: usize| self.index(id).ok().and_then(|i| self.on_board(&self.nodes[i])).map(|b| b.1.at);
        Some(vec![at(from)?, at(to)?])
    }

    /// The board and the square that a control is, when what a press there does shows on the board alone: with two
    /// sides on it, or in a move from one square to another. A seat is a control like any other.
    pub(super) fn in_play(&self, n: &Node) -> Option<(Board, Square)> { self.on_board(n).filter(|(b, _)| self.moving || b.sides().is_some() && [self.user_request.as_str(), &self.desk.app()].iter().any(|t| crate::agent::guard::live(t) || crate::agent::guard::by_turns(t))) }
    pub(super) fn on_board(&self, n: &Node) -> Option<(Board, Square)> {
        placed(&n.name)?;
        let board = self.board()?;
        let s = board.squares.iter().find(|s| self.nodes[s.index].key == n.key)?.clone();
        Some((board, s))
    }

    /// After a press on a square: until something has moved. Nothing tells that a piece was only taken up, so
    /// that is not waited for. The window as it is then, whether something moved, a word on it, and whether
    /// it was taken up.
    pub(super) fn pressed(&mut self, board: &Board, s: &Square, gate: &dyn Gate) -> Result<(Vec<Node>, bool, String, bool)> {
        let from = self.picked.take();
        let picks = from.is_none() && !s.on.is_empty();
        let begun = Instant::now();
        let most = Duration::from_millis(if picks { 20 } else { 1300 });
        loop {
            gate.sleep(Duration::from_millis(if picks { 20 } else { 40 }))?;
            let now = match self.sync_instance().and_then(|_| self.read(gate)) {
                Ok(now) => now,
                Err(_) if begun.elapsed() < Duration::from_millis(1300) => { gate.check()?; continue }
                Err(e) => return Err(format!("{UNKNOWN} ({e})")),
            };
            // Only a part of it could be read in time.
            if begun.elapsed() < Duration::from_millis(1300) && Board::of(&now).is_some_and(|b| b.squares.len() < board.squares.len()) { continue; }
            let Some(b) = Board::of(&now) else { return Ok((now, true, "The board is not to be seen any more.".into(), false)) };
            let moved = b.since(board);
            // The other side may move in the same moment. That is told, but it is not what was waited for.
            if !moved.is_empty() && from.as_ref().is_none_or(|from| b.went(board, &[from, &s.at])) { return Ok((now, true, told(&moved), false)); }
            if begun.elapsed() < most { continue; }
            if picks { self.picked = Some(s.at.clone()); return Ok((now, false, format!("taken up from {}. Press the square where it goes.", s.at), true)); }
            let others = if moved.is_empty() { String::new() } else { format!(" The other side has moved: {}.", told(&moved)) };
            return Ok((now, false, format!("Nothing moved from there: that is not allowed, or it was not your turn.{others}"), false));
        }
    }

    /// Make a move over these places: from one square to another, or only onto one.
    pub fn make_move(&mut self, path: &[String], gate: &dyn Gate) -> Result<Made> {
        if !self.just_read() { let now = self.read(gate)?; self.adopt(now); }
        let before = self.board().ok_or("The board is not in front any more")?;
        for at in path { if before.there(at).is_none() { return Ok(Made::Not(format!("there is no square {at}"))); } }
        let (Some(from), Some(to)) = (path.first(), path.last()) else { return Ok(Made::Not("no square was named".into())) };
        // What was taken up before is put down first, or this press would be its goal.
        if let Some(at) = self.picked.take() { self.press_again(&at, gate)?; }
        if path.len() > 1 && before.there(from) == Some("") { return Ok(Made::Not(format!("{from} is empty"))); }
        let mut taken = false;
        for at in path {
            let id = self.board().and_then(|b| b.on(at).map(|s| self.node_ids[s.index])).ok_or("The board is not in front any more")?;
            self.moving = path.len() > 1;
            let v = self.run(&Step::Click { id, expect: None }, gate);
            self.moving = false;
            let v = v?;
            taken = v["quiet"] == true || v["verified"] == true;
            if !taken { break; }
        }
        // Where one press is the whole move, what it does may come a moment after it.
        let begun = Instant::now();
        loop {
            let Some(now) = self.board_whole(&before, gate)? else { return Ok(Made::Moved(vec![])) };
            let moved = now.since(&before);
            if !moved.is_empty() && (path.len() == 1 || now.went(&before, &[from, to])) { self.picked = None; return Ok(Made::Moved(moved)); }
            if !taken || begun.elapsed() > Duration::from_millis(700) { break; }
            gate.sleep(Duration::from_millis(40))?;
            let now = self.read(gate)?;
            self.adopt(now);
        }
        self.picked = None;
        // An app that takes a piece up says nothing of it, and would take the next press for its goal.
        if path.len() == 1 && before.sides().is_some() { self.press_again(to, gate)?; }
        Ok(Made::Not(if path.len() > 1 { format!("nothing moved from {from} to {to}") } else { format!("nothing changed on {to}") }))
    }

    /// Press a square once more, which puts down what the first press took up.
    fn press_again(&mut self, at: &str, gate: &dyn Gate) -> Result<()> {
        gate.check()?;
        self.check_instance()?;
        let Some(index) = self.board().and_then(|b| b.on(at).map(|s| s.index)) else { return Ok(()) };
        self.deliver(Some(index), &Op::Click).map_err(|e| format!("{UNKNOWN} ({e})"))?;
        gate.sleep(Duration::from_millis(60))?;
        if let Ok(now) = self.sync_instance().and_then(|_| self.read(gate)) { self.adopt(now); }
        Ok(())
    }

    /// Until the other side has moved, the game is over, or something else has to be seen to. `since` is the board
    /// after one's own move, `own` the word for the own side (see `Board::sides`), when it is known, and
    /// `known` what looked like an end before.
    pub fn theirs(&mut self, since: &Board, own: Option<&str>, known: &[String], most: Duration, gate: &dyn Gate) -> Result<Theirs> {
        let begun = Instant::now();
        let (was, mut last, mut failing) = (self.dialogs(), None::<Board>, None::<Instant>);
        loop {
            if gate.waiting() { return Ok(Theirs::Said); }
            let Ok(now) = self.sync_instance().and_then(|_| self.read(gate)) else {
                gate.check()?;
                if failing.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(2) { return Ok(Theirs::Opened); }
                gate.sleep(Duration::from_millis(80))?;
                continue;
            };
            self.adopt(now);
            let board = self.board();
            // Only a part of it could be read in time.
            if board.as_ref().is_some_and(|b| b.squares.len() < since.squares.len()) && failing.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(2) { gate.sleep(Duration::from_millis(80))?; continue; }
            failing = None;
            // It may be over with this move.
            let moved: Vec<Moved> = board.as_ref().map(|b| b.since(since)).unwrap_or_default();
            let came = moved.iter().any(|m| m.to.is_some() && own.is_none_or(|own| !is_of(&m.on, own)));
            // A piece that takes several at once stops on the way: it has moved when it stands still.
            if came && last == board { return Ok(Theirs::Moved(moved)); }
            if !came { if let Some(text) = self.endings().into_iter().find(|t| !known.contains(t)) { return Ok(Theirs::Over(text)); } }
            if board.is_none() || self.dialogs() > was { return Ok(Theirs::Opened); }
            if begun.elapsed() >= most && !came { return Ok(Theirs::Nothing); }
            last = board;
            gate.sleep(Duration::from_millis(if came { 40 } else { 80 }))?;
        }
    }

    /// The words in front that say how a game ended: in the title of the window, or in it.
    pub fn endings(&self) -> Vec<String> {
        let title = self.desk.app();
        let title = title.split_once(" — ").map_or("", |t| t.1);
        let texts = self.nodes.iter().filter(|n| !n.toolbar && !n.click && !n.edit).map(|n| n.name.trim());
        std::iter::once(title).chain(texts).filter(|t| t.len() < 200 && crate::agent::guard::shows_the_end(t)).map(|t| clip(&self.disclosure.mask(t), 160)).collect()
    }

    /// Where a square is seen. Some apps tell the places of their board upside down: what lies at such a place says
    /// so, and then the pointer goes to where the square really is. (It is pressed by its name all the same.)
    pub(super) fn upright(&mut self, n: &Node, r: [f64; 4]) -> [f64; 4] {
        if self.desk.view().is_some() || placed(&n.name).is_none() || crate::platform::is_browser(&self.app_name()) { return r; }
        let Some(win) = self.desk.bounds() else { return r };
        if self.turned.as_ref().is_none_or(|t| t.0 != win) {
            let turned = self.board().and_then(|b| self.turned_over(&b, win));
            self.turned = Some((win, turned));
        }
        match self.turned { Some((_, Some(sum))) => [r[0], sum - r[1] - r[3], r[2], r[3]], _ => r }
    }
    /// Twice the height of the line around which the board has to be turned over. None when it is told as it is seen.
    fn turned_over(&mut self, board: &Board, win: [f64; 4]) -> Option<f64> {
        let all = &board.squares;
        let some: Vec<(String, [f64; 4])> = [0, all.len() / 5, all.len() - 1].into_iter().filter_map(|i| self.nodes[all[i].index].rect.map(|r| (all[i].at.clone(), r))).collect();
        let desk = &mut self.desk;
        let mut fits = |place: &dyn Fn([f64; 4]) -> f64| some.iter().all(|(at, r)| desk.hit(r[0] + r[2] / 2., place(*r)).and_then(|n| placed(&n.name)).is_some_and(|p| p.0 == *at));
        if some.len() < 3 || fits(&|r| r[1] + r[3] / 2.) { return None; }
        // The middle of all that is under the title bar, or of the window.
        [28., 0., 52.].into_iter().map(|bar| 2. * win[1] + win[3] + bar).find(|sum| fits(&|r| sum - r[1] - r[3] / 2.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes(names: &[(&str, &str)]) -> Vec<Node> {
        names.iter().enumerate().map(|(i, (role, name))| Node { click: true, rect: Some([(i % 8) as f64 * 50., (i / 8) as f64 * 50., 50., 50.]), ..Node::new(&format!("k{i}"), role, name, "") }).collect()
    }
    fn chess() -> Vec<(&'static str, String)> {
        let back = ["rook", "knight", "bishop", "queen", "king", "bishop", "knight", "rook"];
        (0..64).map(|i| { let (c, r) = (i % 8, i / 8); let at = format!("{}{}", (b'a' + c as u8) as char, r + 1);
            ("button", match r { 0 => format!("white {}, {at}", back[c]), 1 => format!("white pawn, {at}"), 6 => format!("black pawn, {at}"), 7 => format!("black {}, {at}", back[c]), _ => at }) }).collect()
    }
    fn of(names: Vec<(&'static str, String)>) -> Option<Board> { Board::of(&nodes(&names.iter().map(|(r, n)| (*r, n.as_str())).collect::<Vec<_>>())) }

    #[test]
    fn a_board_is_known_by_the_names_of_its_squares() {
        let b = of(chess()).unwrap();
        assert_eq!(b.squares.len(), 64);
        assert!(b.text().starts_with("white rook a1 h1; white knight b1 g1; white bishop c1 f1; white queen d1; white king e1; white pawn a2 b2 c2 d2 e2 f2 g2 h2; black pawn a7") && b.text().ends_with("black king e8; the others are empty"), "{}", b.text());
        assert_eq!(b.sides(), Some(["whit".into(), "blac".into()]));
        assert!(is_of("white pawn", "whit") && !is_of("black pawn", "whit"));
        // Three by three, all free, and one where the words come in another order.
        let small = |f: fn(&str) -> String| of(["a1", "b1", "c1", "a2", "b2", "c2", "a3", "b3", "c3"].iter().map(|at| ("button", f(at))).collect());
        assert_eq!(small(|at| format!("{at}, empty")).unwrap().text(), "empty a1 b1 c1 a2 b2 c2 a3 b3 c3");
        assert_eq!(small(|at| if at == "b2" { "B2: X".into() } else { at.to_uppercase() }).unwrap().text(), "X b2; empty a1 b1 c1 a2 c2 a3 b3 c3");
        // Only the dark squares, as checkers need them.
        assert!(of(chess().into_iter().enumerate().filter(|(i, _)| (i % 8 + i / 8) % 2 == 0).map(|(_, n)| n).collect()).is_some());
        // The list of the moves beside it names some places too.
        let mut with = chess();
        with.extend([("link", "e4".to_string()), ("link", "e5".into()), ("link", "d4".into())]);
        assert_eq!(of(with).unwrap().squares.len(), 64);
        // None of these is one.
        for no in [vec!["A4 paper", "B5 paper", "C1 key", "a1", "b2", "c3", "d4", "e5", "f6"], vec!["Add", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9"], vec!["a1", "b1", "c1", "a2", "b2", "c2"], vec!["Windows 11", "Mac M4", "x1", "x2", "x3", "y1", "y2", "y3", "z1", "z2", "z3"]] {
            assert!(Board::of(&nodes(&no.iter().map(|n| ("button", *n)).collect::<Vec<_>>())).is_none(), "{no:?}");
        }
    }

    #[test]
    fn what_moved_is_told_in_words() {
        let old = of(chess()).unwrap();
        let put = |b: &Board, changes: &[(&str, &str)]| { let mut b = b.clone(); for (at, on) in changes { b.squares.iter_mut().find(|s| s.at == *at).unwrap().on = on.to_string(); } b };
        let e4 = put(&old, &[("e2", ""), ("e4", "white pawn")]);
        assert_eq!(told(&e4.since(&old)), "white pawn e2 → e4");
        let d5 = put(&e4, &[("d7", ""), ("d5", "black pawn")]);
        assert_eq!(told(&d5.since(&old)), "white pawn e2 → e4, black pawn d7 → d5");
        let takes = put(&d5, &[("e4", ""), ("d5", "white pawn")]);
        assert_eq!(told(&takes.since(&d5)), "white pawn e4 → d5 (takes black pawn)");
        let castled = put(&old, &[("e1", ""), ("h1", ""), ("f1", "white rook"), ("g1", "white king")]);
        assert!(told(&castled.since(&old)).starts_with("white rook h1 → f1 (takes white bishop), white king e1 → g1"));
        let queen = put(&old, &[("a7", ""), ("a8", "white queen"), ("a2", "")]);
        assert_eq!(told(&queen.since(&old)), "white queen on a8 now (takes black rook), white pawn gone from a2, black pawn gone from a7");
        assert!(old.since(&old).is_empty());
    }

    #[test]
    fn sides_have_other_names_elsewhere() {
        let board = |names: &[&str]| Board { squares: names.iter().enumerate().map(|(i, on)| Square { at: format!("a{}", i + 1), on: on.to_string(), state: "", index: i }).collect() };
        assert_eq!(board(&["weißer Bauer", "weiße Dame", "", "schwarzer Bauer", "schwarze Dame", "schwarzes Pferd"]).sides(), Some(["weiß".into(), "schw".into()]));
        assert_eq!(board(&["pion blanc", "dame blanche", "roi blanc", "pion noir", "roi noir"]).sides(), Some(["blan".into(), "noir".into()]));
        assert_eq!(board(&["X", "", "O"]).sides(), Some(["x".into(), "o".into()]));
        assert_eq!(board(&["X", "", ""]).sides(), None);
    }

    #[test]
    fn places_are_read_however_they_are_written() {
        for (said, want) in [("e2 e4", "e2 e4"), ("e2-e4", "e2 e4"), ("e2e4", "e2 e4"), ("\"e2\" to \"e4\"", "e2 e4"), ("from E2 to E4", "e2 e4"), ("e7e8q", "e7 e8"), ("b2", "b2"), ("c3 e5 g7", "c3 e5 g7"), ("c10 d11", "c10 d11"), ("Nf3", ""), ("O-O", ""), ("knight f3", "f3"), ("nothing", "")] {
            assert_eq!(places(said).join(" "), want, "{said}");
        }
    }
}
