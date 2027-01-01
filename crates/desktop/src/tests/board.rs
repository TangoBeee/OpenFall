//! A game by turns that exists only here: a board of eight by eight, pieces that slide to their
//! place, and another side that answers after a moment. It is over after three moves.
use super::*;
use crate::{agent::play::{self, End}, capture::shot::Rgb, platform::Mouse, providers::{failure, Model}};
use std::sync::{Arc, Mutex};

const PLACE: [f64; 4] = [0., 0., 480., 400.];
const SQ: usize = 40;
#[derive(Default)]
struct Game {
    /// Where the pieces of both sides are, by square, and the chosen one.
    white: Vec<usize>,
    black: Vec<usize>,
    chosen: Option<usize>,
    /// The piece that is on its way: from, to, since.
    slides: Option<(usize, usize, Instant)>,
    /// The other side moves then.
    answer: Option<Instant>,
    /// It thinks for so long.
    thinks: Duration,
    made: usize,
    clicks: usize,
    /// A page as they are: beside the board somebody talks, a clock runs, and the moves are listed; and
    /// what a click brings is drawn a moment later.
    chatty: Option<Instant>,
    /// Of the own move: from, to, when it shows.
    late: Option<(usize, usize, Instant)>,
    /// When which words beside the board change, and how often they did.
    says: Vec<Instant>,
    since: Option<Instant>,
    /// Nothing can be told of this board by its lines: all of one colour.
    plain: bool,
    /// Flakes fall beside the board, or over all of it when nothing can be told of it.
    snow: bool,
    /// The square to which no piece goes.
    barred: Option<usize>,
    /// So many times another window has come to the front, all by itself, half a second into the game.
    covered: usize,
    /// So many times the person takes the mouse, half a second into the game, and for how long they keep it.
    taken: usize,
    theirs: Option<Instant>,
}
impl Game {
    fn new(thinks: u64) -> Self { Self { white: (48..56).collect(), black: (8..16).collect(), thinks: Duration::from_millis(thinks), ..Default::default() } }
    fn over(&self) -> bool { self.made >= 3 && self.answer.is_none() }
    fn press(&mut self, (x, y): Point) {
        self.clicks += 1;
        let (x, y) = (x as usize / SQ, y as usize / SQ);
        if x > 7 || y > 7 || self.answer.is_some() || self.over() { return; }
        let at = y * 8 + x;
        if self.white.contains(&at) { self.chosen = Some(at); return; }
        if self.chatty.is_some() && self.chosen.is_some() { self.late = self.chosen.map(|from| (from, at, Instant::now() + Duration::from_millis(300))); }
        else if let Some(from) = self.chosen.take() { self.moves(from, at); }
    }
    fn moves(&mut self, from: usize, at: usize) {
        let now = Instant::now();
        // It says something about every move, also about one that is not allowed.
        self.says.extend([now + Duration::from_millis(350), now + self.thinks + Duration::from_millis(500), now + self.thinks + Duration::from_millis(900)]);
        if self.barred == Some(at) { return; }
        for w in &mut self.white { if *w == from { *w = at; } }
        self.slides = Some((from, at, now));
        self.made += 1;
        self.answer = Some(now + self.thinks);
    }
    fn picture(&mut self) -> Rgb {
        if let Some((from, at, _)) = self.late.take_if(|l| Instant::now() >= l.2) { self.chosen = None; self.moves(from, at); }
        if self.answer.is_some_and(|t| Instant::now() >= t) {
            self.answer = None;
            let from = self.black[self.made - 1];
            self.black[self.made - 1] = from + 16;
            self.slides = Some((from, from + 16, Instant::now()));
        }
        let (w, h) = (480, 400);
        let mut img = Rgb { w, h, px: vec![40; w * h * 3] };
        let mut fill = |x: f64, y: f64, s: f64, c: [u8; 3]| for j in y as usize..((y + s) as usize).min(h) { for i in x as usize..((x + s) as usize).min(w) { img.px[(j * w + i) * 3..][..3].copy_from_slice(&c); } };
        for i in 0..64 { fill((i % 8 * SQ) as f64, (i / 8 * SQ) as f64, SQ as f64, if self.chosen == Some(i) { [245, 245, 120] } else if self.plain { [110, 150, 80] } else if (i % 8 + i / 8) % 2 == 0 { [230, 230, 200] } else { [110, 150, 80] }); }
        let sq = |i: usize| ((i % 8 * SQ) as f64 + 8., (i / 8 * SQ) as f64 + 8.);
        for (side, c) in [(&self.white, [250, 250, 250]), (&self.black, [20, 20, 20])] { for &p in side {
            let (mut x, mut y) = sq(p);
            if let Some((from, to, since)) = self.slides { let t = since.elapsed().as_secs_f64() / 0.25; if to == p && t < 1. { let a = sq(from); (x, y) = (a.0 + (x - a.0) * t, a.1 + (y - a.1) * t); } }
            fill(x, y, 24., c);
        } }
        if let Some(begun) = self.chatty {
            let said = self.says.iter().filter(|t| Instant::now() >= **t).count();
            for k in 0..8 { fill(335. + 17. * k as f64, 20., 14., if (said * 5 + k * 3) % 7 < 3 { [250, 250, 250] } else { [90, 90, 90] }); fill(335. + 17. * k as f64, 40., 14., if (said * 3 + k) % 5 < 2 { [250, 250, 250] } else { [90, 90, 90] }); }
            for k in 0..self.made * 2 - usize::from(self.made > 0 && self.answer.is_some()) { fill(335. + 60. * (k % 2) as f64, 120. + 20. * (k / 2) as f64, 15., [200, 200, 200]); }
            fill(340., 340., 12. + 8. * (begun.elapsed().as_secs() % 5) as f64, [255, 255, 255]);
        }
        if self.snow {
            let t = self.since.get_or_insert_with(Instant::now).elapsed().as_secs_f64();
            for k in 0..40 { let k = k as f64; let (x, y) = ((k * 97.) % 470., (k * 53. + t * (60. + k)) % 380.); if self.plain || x > 322. || y > 322. { fill(x, y, 9., [255, 255, 255]); } }
        }
        // The whole window looks different when it is over.
        if self.over() && self.slides.is_none_or(|s| s.2.elapsed().as_secs_f64() > 0.3) { fill(60., 60., 200., [30, 60, 200]); }
        img
    }
}
#[derive(Clone)]
struct Table(Arc<Mutex<Game>>);
impl Hands for Table {
    fn place(&self) -> [f64; 4] { PLACE }
    fn frame(&mut self, _: usize) -> Result<Rgb> { Ok(self.0.lock().unwrap().picture()) }
    fn key(&mut self, _: &str, _: bool) -> Result<()> { Ok(()) }
    fn mouse(&mut self, what: Mouse, _: bool, at: Point) -> Result<()> { if what == Mouse::Down { self.0.lock().unwrap().press(at); } Ok(()) }
    fn turn(&mut self, _: i32, _: i32) -> Result<()> { Ok(()) }
    fn wheel(&mut self, _: i32) -> Result<()> { Ok(()) }
    fn lend(&mut self, _: bool) -> Result<bool> { Ok(false) }
    fn free(&mut self) -> Result<()> {
        let mut g = self.0.lock().unwrap();
        if g.taken > 0 && g.since.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(500) { (g.taken, g.since, g.theirs) = (g.taken - 1, None, Some(Instant::now() + Duration::from_millis(1200))); }
        if g.theirs.is_some_and(|t| Instant::now() < t) { return Err("You took over the mouse, so I let go.".into()); }
        if g.covered == 0 || g.since.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(500) { return Ok(()); }
        (g.covered, g.since) = (g.covered - 1, None);
        Err("The window is not in front any more".into())
    }
}
impl Desktop for Table {
    fn can_play(&self) -> bool { true }
    fn hands(&mut self) -> Result<Box<dyn Hands>> { Ok(Box::new(self.clone())) }
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Board".into() }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![Node::new("a", "text", "Red Player: ", ""), Node::new("b", "popup", "", "Computer"), Node::new("c", "popup", "Level", "")]) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
}
/// Replies one after the other, each after so many milliseconds. An empty one never comes.
struct Slow { replies: Vec<(u64, &'static str)>, prompts: Vec<String>, deep: Vec<bool>, ponder: bool }
impl Slow { fn new(replies: &[(u64, &'static str)]) -> Self { Self { replies: replies.to_vec(), prompts: vec![], deep: vec![], ponder: false } } }
impl Model for Slow {
    fn label(&self) -> String { "slow".into() }
    fn sees(&self) -> bool { true }
    fn see(&mut self, _: &crate::capture::shot::Shot) -> bool { true }
    fn ponder(&mut self, on: bool) { self.ponder = on; }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.prompts.push(user.into());
        self.deep.push(self.ponder);
        if self.replies.is_empty() { return Err("there is no reply left".into()); }
        let (ms, reply) = self.replies.remove(0);
        std::thread::sleep(Duration::from_millis(ms));
        if reply.is_empty() {
            failure::record(Some(failure::Failure { network: true, retry_after: Some(0), ..Default::default() }));
            return Err("the connection was lost".into());
        }
        on_text(reply);
        Ok(reply.into())
    }
}
fn play_it(request: &str, thinks: u64, replies: &[(u64, &'static str)]) -> (Result<End>, Slow, Arc<Mutex<Game>>) { play_on(Game::new(thinks), request, replies) }
fn play_on(game: Game, request: &str, replies: &[(u64, &'static str)]) -> (Result<End>, Slow, Arc<Mutex<Game>>) {
    let g = Arc::new(Mutex::new(game));
    let mut s = Session::new(Box::new(Table(g.clone())), true);
    s.user_request = request.into();
    s.observe(None, &Allow).unwrap();
    let mut model = Slow::new(replies);
    let end = play::play(&mut s, &Allow, &mut request.to_string(), &mut model, Instant::now());
    (end, model, g)
}

/// It is played to its end: neither the first move nor "the game is underway" is one, and nobody else
/// chooses the moves. The next picture comes when the other side has moved.
#[test]
fn a_game_by_turns_is_played_to_its_end() {
    // Long enough after the own piece has come to rest, also on a computer that is busy.
    let (end, m, g) = play_it("play a game with the bot", 1000, &[
        (0, "click 60 260\nclick 60 180\nwait turn\n"),
        (0, "done \"I made my move and the game is underway\"\n"),
        (0, "ask \"Which move would you like me to play?\"\n"),
        (0, "click 100 260\nclick 100 180\nwait turn\n"),
        (0, "click 140 260\nclick 140 180\nwait turn\n"),
        (0, "done \"I won the game\"\n"),
        (0, "seen: White won\ndone \"I won the game\"\n"),
    ]);
    assert!(matches!(&end, Ok(End::Done(t)) if t.contains("won")), "{}", m.prompts.join("\n---\n"));
    let g = g.lock().unwrap();
    assert_eq!((g.made, g.clicks), (3, 6));
    let p = &m.prompts;
    assert!(p[0].contains("Set on the page (untrusted): Red Player: Computer\n") && p[1].contains("The other side has moved: it is your turn."), "{}", p[..2].join("\n---\n"));
    assert!(p[2].contains("Not the end") && p[3].contains("yours to settle") && p[4].contains("your turn") && p[5].contains("your turn"), "{}", p[2..].join("\n---\n"));
    assert!(p[6].contains("First write seen:"), "{}", p[6]);
    assert!(m.deep.iter().all(|d| *d));
}

/// A window that comes up by itself takes nothing out of hand. When it happens again and again it is looked at.
#[test]
fn a_window_that_comes_up_by_itself_is_no_end() {
    // It comes up while the first reply is on its way: that one is asked for again.
    let replies: &[(u64, &'static str)] = &[(900, "click 60 260\nclick 60 180\nwait turn\n"), (0, "click 60 260\nclick 60 180\nwait turn\n"), (0, "click 100 260\nclick 100 180\nwait turn\n"), (0, "click 140 260\nclick 140 180\nwait turn\n"), (0, "seen: White won\ndone \"I won the game\"\n"), (0, "seen: White won\ndone \"I won the game\"\n")];
    let (end, m, g) = play_on(Game { covered: 1, ..Game::new(300) }, "play a game with the bot", replies);
    assert!(matches!(&end, Ok(End::Done(t)) if t.contains("won")), "{}", m.prompts.join("\n---\n"));
    { let g = g.lock().unwrap(); assert_eq!((g.made, g.covered), (3, 0), "{}", m.prompts.join("\n---\n")); }
    let (end, m, g) = play_on(Game { covered: 9, ..Game::new(300) }, "play a game with the bot", &[(900, "wait turn\n"); 9]);
    assert!(matches!(&end, Ok(End::Leave(why)) if why.contains("not in front")), "{}", m.prompts.join("\n---\n"));
    assert_eq!(g.lock().unwrap().covered, 6);
}

/// Beside the board somebody talks, a clock runs and the moves are listed, and the own move is drawn late.
/// None of that is a move: one reply is one move, and none of them is thrown away.
#[test]
fn what_happens_beside_a_board_is_no_move() {
    let (end, m, g) = play_on(Game { chatty: Some(Instant::now()), ..Game::new(1300) }, "play chess with the bot", &[
        (700, "click 60 260\nclick 60 180\nwait turn\n"),
        (1200, "click 100 260\nclick 100 180\nwait turn\n"),
        // It need not even say so.
        (1200, "click 140 260\nclick 140 180\n"),
        (0, "seen: White won\ndone \"I won the game\"\n"),
        (0, "seen: White won\ndone \"I won the game\"\n"),
    ]);
    let p = &m.prompts;
    assert!(matches!(&end, Ok(End::Done(t)) if t.contains("won")), "{}", p.join("\n---\n"));
    let g = g.lock().unwrap();
    assert_eq!((g.made, g.clicks), (3, 6), "{}", p.join("\n---\n"));
    assert!(p[0].contains("  20  60 100 140 180 220 260 300\n   20    ."), "{}", p[0]);
    assert!(p[1..4].iter().all(|p| p.contains("The other side has moved: it is your turn.")) && !p.iter().any(|p| p.contains("The picture changed while")), "{}", p.join("\n---\n"));
}

/// The same where the board cannot be told from the picture: it may take a look more, but it goes on.
#[test]
fn an_unknown_board_with_talk_beside_it_goes_on() {
    let begun = Instant::now();
    let (_, m, g) = play_on(Game { chatty: Some(begun), plain: true, ..Game::new(1300) }, "play chess with the bot", &[
        (300, "click 60 260\nclick 60 180\nwait turn\n"),
        (600, "wait turn\n"),
        (600, "click 100 260\nclick 100 180\nwait turn\n"),
        (600, "wait turn\n"),
        (600, "click 140 260\nclick 140 180\nwait turn\n"),
        (600, "wait turn\n"),
        (0, "leave \"enough\"\n"),
    ]);
    assert!(g.lock().unwrap().made >= 2 && begun.elapsed().as_secs_f64() < 25., "{:?} {}", begun.elapsed(), m.prompts.join("\n---\n"));
}

/// Snow falls all over the page, and nothing ever comes to rest: a game on a board does not mind, and
/// where no board is to be seen it goes on by the picture, after a while.
#[test]
fn snow_all_over_the_page_holds_nothing_up() {
    let begun = Instant::now();
    let (_, m, g) = play_on(Game { snow: true, ..Game::new(900) }, "play checkers", &[
        (0, "click 60 260\nclick 60 180\nwait turn\n"),
        (800, "click 100 260\nclick 100 180\nwait turn\n"),
        (0, "leave \"enough\"\n"),
    ]);
    let p = &m.prompts;
    assert!(p[0].starts_with("A GAME, MOVE BY MOVE") && p[1..].iter().all(|p| p.contains("The other side has moved") && p.len() < 600), "{}", p.join("\n---\n"));
    assert!(g.lock().unwrap().made == 2 && begun.elapsed().as_secs_f64() < 9., "{:?}", begun.elapsed());
    let begun = Instant::now();
    let (_, m, g) = play_on(Game { snow: true, plain: true, ..Game::new(900) }, "play checkers", &[(0, "click 60 260\nclick 60 180\nwait turn\n"), (0, "leave \"enough\"\n")]);
    assert!(m.prompts.len() == 2 && g.lock().unwrap().made == 1 && begun.elapsed().as_secs_f64() < 9., "{:?} {}", begun.elapsed(), m.prompts.join("\n---\n"));
}

/// A move that is not allowed: the piece stays, whatever is said beside the board about it.
#[test]
fn a_move_that_did_not_happen_is_told_beside_all_the_talk() {
    let begun = Instant::now();
    let (_, m, g) = play_on(Game { chatty: Some(Instant::now()), barred: Some(4 * 8 + 1), ..Game::new(900) }, "play chess with the bot", &[
        (0, "click 60 260\nclick 60 180\nwait turn\n"),
        (300, "click 100 260\nclick 100 180\nwait turn\n"),
        (0, "leave \"enough\"\n"),
    ]);
    let p = &m.prompts;
    assert!(p[1].contains("Your move did not happen") && p[2].contains("The other side has moved"), "{}", p.join("\n---\n"));
    assert!(g.lock().unwrap().made == 1 && begun.elapsed().as_secs_f64() < 9., "{:?}", begun.elapsed());
}

/// A picture taken before the other side moved is an old one: what was said about it is left out. Here the
/// board cannot be told from the picture, so all of the window counts.
#[test]
fn a_reply_to_an_old_picture_is_left_out() {
    let (end, m, g) = play_on(Game { plain: true, ..Game::new(700) }, "play a game with the bot", &[
        (0, "click 60 260\nclick 60 180\n"),
        (1100, "click 100 260\nclick 100 180\n"),
        (0, "click 180 260\nclick 180 180\nwait turn\n"),
        (0, "leave \"enough\"\n"),
    ]);
    assert!(matches!(end, Ok(End::Leave(_))));
    assert!(m.prompts[2].contains("The picture changed while you were thinking"), "{}", m.prompts[2]);
    assert!(g.lock().unwrap().white.contains(&36) && !g.lock().unwrap().white.contains(&34));
}

/// It asked to wait for the other side, which had moved while it was thinking about that.
#[test]
fn nobody_waits_for_a_move_that_was_made() {
    let begun = Instant::now();
    let (_, m, _) = play_on(Game { plain: true, ..Game::new(700) }, "play a game with the bot", &[(0, "click 60 260\nclick 60 180\n"), (900, "wait turn\n"), (0, "leave \"enough\"\n")]);
    assert!(m.prompts[2].contains("The other side has moved") && begun.elapsed().as_secs_f64() < 5., "{} {:?}", m.prompts[2], begun.elapsed());
    // On a board it was waited for, and told: asked to wait once more, that is only for a moment.
    let begun = Instant::now();
    let (_, m, _) = play_it("play a game with the bot", 700, &[(0, "click 60 260\nclick 60 180\n"), (0, "wait turn\n"), (0, "leave \"enough\"\n")]);
    assert!(m.prompts[1].contains("The other side has moved") && m.prompts[2].contains("so it is your turn") && begun.elapsed().as_secs_f64() < 4.5, "{} {:?}", m.prompts[1..].join("\n---\n"), begun.elapsed());
}

/// A board is looked at with a program, and not again and again instead of a move.
#[test]
fn programs_that_only_read_are_no_moves() {
    let look: (u64, &'static str) = (0, "reflex \"look\"\ntell(\"a\");\nend\n");
    let more: (u64, &'static str) = (0, "reflex \"look more\"\ntell(\"b\");\nend\n");
    let (end, m, _) = play_it("play this until it is over", 100, &[look, more, look, more, look, (0, "leave \"enough\"\n"), (0, "leave \"enough\"\n")]);
    assert!(matches!(end, Ok(End::Leave(_))), "{}", m.prompts.join("\n---\n"));
    assert!(m.prompts[5].contains("Your next reply is a move") && !m.prompts[4].contains("Your next reply is a move"), "{}", m.prompts[1..].join("\n---\n"));
}

/// A click that does nothing is told at once, and one reply that never comes does not end the game.
#[test]
fn a_dead_click_and_a_lost_reply() {
    let (end, m, g) = play_it("play one move", 100, &[(0, "click 420 380\n"), (0, ""), (0, "click 60 260\nclick 60 180\nwait turn\n"), (0, "done \"I moved a piece\"\n"), (0, "done \"I moved a piece\"\n")]);
    assert!(matches!(end, Ok(End::Done(_))), "{}", m.prompts.join("\n---\n"));
    assert!(m.prompts[1].contains("Nothing on the screen has changed"), "{}", m.prompts[1]);
    assert!(m.prompts[2].contains("Your last reply did not come"), "{}", m.prompts[2]);
    assert!(g.lock().unwrap().made == 1 && m.deep.iter().all(|d| !d));
}
/// "Keep playing": nothing but a win is the end, and hands that were on the mouse for a moment are none either.
#[test]
fn it_keeps_playing_until_it_has_won() {
    let replies: &[(u64, &'static str)] = &[
        (0, "click 60 260\nclick 60 180\nwait turn\n"),
        (0, "done \"Guessed it correctly!\"\n"),
        (0, "click 100 260\nclick 100 180\nwait turn\n"),
        (0, "click 140 260\nclick 140 180\nwait turn\n"),
        (0, "done \"The game is over and the bot won it\"\n"),
        (0, "seen: You are the winner\ndone \"I won the game\"\n"),
        (0, "seen: You are the winner\ndone \"I won the game\"\n"),
    ];
    let (end, m, g) = play_on(Game::new(300), "keep playing", replies);
    let p = &m.prompts;
    assert!(matches!(&end, Ok(End::Done(t)) if t == "I won the game"), "{:?} {}", end.is_ok(), p.join("\n---\n"));
    assert_eq!(g.lock().unwrap().made, 3);
    assert!(p[0].contains("keep playing until you win") && p[2].contains("Not the end: they want you to keep playing") && p[5].contains("Not the end: they want you to keep playing"), "{}", p.join("\n---\n"));
}
#[test]
fn it_goes_on_when_they_let_go_of_the_mouse() {
    let replies: &[(u64, &'static str)] = &[(900, "wait turn\n"), (0, "click 60 260\nclick 60 180\nwait turn\n"), (0, "leave \"enough\"\n"), (0, "leave \"enough\"\n"), (0, "leave \"enough\"\n"), (0, "leave \"enough\"\n")];
    // They want it to be won: whoever leaves for nothing is kept in twice, and then may go.
    let (end, m, g) = play_on(Game { taken: 1, ..Game::new(300) }, "keep playing", replies);
    assert!(matches!(&end, Ok(End::Leave(_))) && g.lock().unwrap().made == 1, "{:?} {}", end.err(), m.prompts.join("\n---\n"));
    assert!(m.prompts.iter().any(|p| p.contains("The person used the mouse or the keys for a moment")), "{}", m.prompts.join("\n---\n"));
    assert_eq!(m.prompts.iter().filter(|p| p.contains("You are still in live control")).count(), 2);
    // Any other game is theirs again then.
    let (end, _, g) = play_on(Game { taken: 1, ..Game::new(300) }, "play a game with the bot", replies);
    assert!(!matches!(end, Ok(End::Leave(_))) && g.lock().unwrap().made == 0);
}

/// A page with games on it, one of them further down: a click on its name opens one.
struct Hall { table: Table, at: Option<usize>, down: bool, opened: Arc<Mutex<Vec<usize>>> }
const GAMES: [&str; 3] = ["Chimp Test", "Number Memory", "Typing Race"];
impl Desktop for Hall {
    fn can_play(&self) -> bool { true }
    fn hands(&mut self) -> Result<Box<dyn Hands>> { Ok(Box::new(self.table.clone())) }
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Google Chrome".into() }
    fn capture(&mut self, _: bool) -> Result<Shot> { Ok(Shot { jpeg: vec![1], size: (480, 400), rect: PLACE, thumb: crate::capture::shot::Thumb { w: 4, h: 3, px: vec![1; 12] }, ..Default::default() }) }
    fn sees(&mut self) -> bool { true }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut all: Vec<Node> = GAMES.iter().enumerate().filter(|(i, _)| *i < 2 || self.down).map(|(i, g)| { let mut n = Node::new(&format!("g{i}"), "link", g, ""); (n.click, n.rect) = (true, Some([340., 60. + 30. * i as f64, 120., 20.])); n }).collect();
        if let Some(i) = self.at { let mut n = Node::new(&format!("now{i}"), "heading", &format!("You are in {}", GAMES[i]), ""); n.rect = Some([340., 200., 120., 20.]); all.push(n); }
        Ok(all)
    }
    fn truncation(&self) -> Truncation { Truncation { below: usize::from(!self.down), ..Default::default() } }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        if matches!(op, Op::Click) { self.at = i; self.opened.lock().unwrap().push(i.unwrap()); } else { self.down = true; }
        Ok(())
    }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
}
/// All of them: each one once, the way to the next in the same reply, and not done before the last one, which
/// is further down.
#[test]
fn all_the_games_of_a_page_are_played_once_each() {
    let opened = Arc::new(Mutex::new(vec![]));
    let mut s = Session::new(Box::new(Hall { table: Table(Arc::new(Mutex::new(Game { plain: true, ..Game::new(100) }))), at: None, down: false, opened: opened.clone() }), true);
    s.approve = Approve::Risky;
    let mut m = Slow::new(&[
        (0, "click \"Chimp Test\"\nplay\n"),
        (0, "leave \"level 9\"\nclick \"Number Memory\"\nplay\n"),
        (0, "leave \"8 digits\"\nclick \"Chimp Test\"\nplay\n"),
        // That one was played already.
        (0, "done \"I played all of them\"\n"),
        (0, "scroll down\n"),
        (0, "click \"Typing Race\"\nplay\n"),
        (0, "leave \"90 words\"\n"),
        (0, "done \"Played all three: level 9, 8 digits, 90 words\"\n"),
        (0, "done \"Played all three: level 9, 8 digits, 90 words\"\n"),
    ]);
    let out = crate::agent::run(&mut s, &Allow, "play all the games on this website", &mut m);
    let p = m.prompts.join("\n=====\n");
    assert!(out.as_ref().is_ok_and(|o| o.ok && o.message.contains("all three")), "{:?}\n{p}", out.map(|o| o.message));
    assert_eq!(*opened.lock().unwrap(), [0, 1, 0, 2], "{p}");
    assert!(m.prompts[1].contains("Several games are asked for") && m.prompts[2].contains("Played so far: Chimp Test — level 9."), "{p}");
    assert!(m.prompts[3].contains("\"Chimp Test\" was played already") && m.prompts[4].contains("further down"), "{p}");
    assert_eq!(s.games.iter().map(|g| (g.0.as_str(), g.1.as_str())).collect::<Vec<_>>(), [("Chimp Test", "level 9"), ("Number Memory", "8 digits"), ("Typing Race", "90 words")]);
}
/// A drawing that was planned on the picture of live control lands in the same place of the screenshot.
#[test]
fn a_drawing_of_a_game_lands_where_it_was_meant() {
    let mut s = Session::new(Box::new(Hall { table: Table(Arc::new(Mutex::new(Game::new(100)))), at: None, down: false, opened: Default::default() }), true);
    s.user_request = "keep playing".into();
    s.observe(None, &Allow).unwrap();
    s.run(&Step::Look, &Allow).unwrap();
    // The other picture is twice as large, of the same window; and one of only its lower half.
    assert_eq!(s.moved_over("sketch 100 200 300 400 \"rect 0 0 9 9 red\"", (PLACE, 960, 800)), "sketch 50 100 150 200 \"rect 0 0 9 9 red\"");
    assert_eq!(s.moved_over("sketch 100 20 300 40 \"back blue\"", ([0., 200., 480., 200.], 480, 200)), "sketch 100 220 300 40 \"back blue\"");
    assert_eq!(s.moved_over("click \"Next\"", (PLACE, 960, 800)), "click \"Next\"");
}

/// A game on a page: the tab is gone once its key was pressed.
struct Site { table: Table, closed: Arc<Mutex<usize>> }
impl Desktop for Site {
    fn can_play(&self) -> bool { true }
    fn hands(&mut self) -> Result<Box<dyn Hands>> { Ok(Box::new(self.table.clone())) }
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { format!("Google Chrome — {}", if *self.closed.lock().unwrap() > 0 { "News" } else { "Board" }) }
    fn capture(&mut self, _: bool) -> Result<Shot> { Ok(Shot { jpeg: vec![1], size: (480, 400), rect: PLACE, thumb: crate::capture::shot::Thumb { w: 4, h: 3, px: vec![1; 12] }, ..Default::default() }) }
    fn sees(&mut self) -> bool { true }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![Node::new("t", "heading", if *self.closed.lock().unwrap() > 0 { "Today" } else { "White to move" }, "")]) }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> { if matches!(op, Op::Key(k) if k.ends_with("+w")) { *self.closed.lock().unwrap() += 1; } Ok(()) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
}
/// Says something after a while, once.
struct Later(Instant, std::cell::Cell<Option<&'static str>>);
impl Gate for Later {
    fn check(&self) -> Result<()> { Ok(()) }
    fn waiting(&self) -> bool { self.0.elapsed() > Duration::from_millis(1500) && self.1.get().is_some() }
    fn added(&self) -> Vec<String> { if self.waiting() { self.1.take().into_iter().map(String::from).collect() } else { vec![] } }
    fn ask(&self, what: &str, _: &str) -> Result<()> { Err(format!("asked: {what}")) }
}
/// "Close the game" is done by code, at once and without a question, even with an agent that would rather play
/// on. With more in the sentence the agent gets it, as the person's own words and not as something on the page.
#[test]
fn close_the_game_closes_it() {
    let tell = |words: &'static str, replies: &[(u64, &'static str)]| {
        let closed = Arc::new(Mutex::new(0));
        let mut s = Session::new(Box::new(Site { table: Table(Arc::new(Mutex::new(Game::new(300)))), closed: closed.clone() }), true);
        s.approve = Approve::Risky;
        let mut m = Slow::new(replies);
        let out = crate::agent::run(&mut s, &Later(Instant::now(), std::cell::Cell::new(Some(words))), "keep playing the game in front", &mut m);
        let n = *closed.lock().unwrap();
        (out.map(|o| o.message), n, m.prompts)
    };
    let (out, closed, p) = tell("Can you close this now?", &[(0, "play\n"), (0, "wait 9\n"), (0, "play\n"), (0, "wait 9\n")]);
    assert!(out.as_ref().is_ok_and(|o| o.starts_with("Closed the game")) && closed == 1, "{out:?} {closed} {}", p.join("\n---\n"));
    let (out, closed, p) = tell("I'm done playing, close it and tell me the score", &[(0, "play\n"), (0, "wait 9\n"), (0, "key cmd+w\ndone \"Closed it, it was 0 to 0\"\n"), (0, "done \"Closed it, it was 0 to 0\"\n")]);
    assert!(out.as_ref().is_ok_and(|o| o.starts_with("Closed it")) && closed == 1, "{out:?} {closed} {}", p.join("\n---\n"));
    assert!(p.iter().any(|p| p.starts_with("The person now says: I'm done playing")), "{}", p.join("\n---\n"));
}

/// Reversi, drawn as such pages draw it: all of it one picture, discs that turn over in a moment, and a computer
/// that takes the most it can get.
#[derive(Clone, Default)]
struct Discs { b: Vec<u8>, before: Vec<u8>, turned: Option<Instant>, answer: Option<Instant>, over: Option<Instant>, made: usize, refused: usize }
fn takes(b: &[u8], at: usize, me: u8) -> Vec<usize> {
    if b[at] != 0 { return vec![]; }
    let mut all = vec![];
    for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
        let (mut x, mut y, mut line) = ((at % 8) as i32 + dx, (at / 8) as i32 + dy, vec![]);
        while (0..8).contains(&x) && (0..8).contains(&y) {
            let k = (y * 8 + x) as usize;
            if b[k] == 0 { break; }
            if b[k] == me { all.extend(line); break; }
            line.push(k);
            (x, y) = (x + dx, y + dy);
        }
    }
    all
}
impl Discs {
    fn new() -> Self { let mut b = vec![0; 64]; (b[27], b[36], b[28], b[35]) = (2, 2, 1, 1); Self { before: b.clone(), b, ..Default::default() } }
    fn can(&self, me: u8) -> bool { (0..64).any(|k| !takes(&self.b, k, me).is_empty()) }
    fn put(&mut self, at: usize, me: u8) -> bool {
        let t = takes(&self.b, at, me);
        if t.is_empty() { return false; }
        self.before = self.b.clone();
        for k in t.into_iter().chain([at]) { self.b[k] = me; }
        self.turned = Some(Instant::now());
        true
    }
    fn press(&mut self, (x, y): Point) {
        let (x, y) = ((x - 100.) / 42., (y - 30.) / 42.);
        if !(0. ..8.).contains(&x) || !(0. ..8.).contains(&y) || self.answer.is_some() || self.over.is_some() { return; }
        if self.put(y as usize * 8 + x as usize, 1) { self.made += 1; self.next(2); } else { self.refused += 1; }
    }
    fn next(&mut self, who: u8) {
        if !self.can(1) && !self.can(2) { self.over = Some(Instant::now()); } else if who == 2 && self.can(2) || !self.can(1) { self.answer = Some(Instant::now() + Duration::from_millis(900)); }
    }
    fn picture(&mut self) -> Rgb {
        if self.answer.take_if(|t| Instant::now() >= *t).is_some() {
            let best = (0..64).max_by_key(|&k| takes(&self.b, k, 2).len()).unwrap();
            self.put(best, 2);
            self.next(1);
        }
        let (w, h) = (640, 400);
        let mut img = Rgb { w, h, px: vec![255; w * h * 3] };
        let mut dot = |x: usize, y: usize, c: [u8; 3]| img.px[(y * w + x) * 3..][..3].copy_from_slice(&c);
        for y in 0..337 { for x in 0..337 { dot(100 + x, 30 + y, if x % 42 == 0 || y % 42 == 0 { [10, 40, 10] } else { [40, 130, 60] }); } }
        let t = self.turned.map_or(1., |t| t.elapsed().as_secs_f64() / 0.3).min(1.);
        for k in 0..64 {
            let was = t < 0.5 && self.before[k] != 0 && self.before[k] != self.b[k];
            let who = if was { self.before[k] } else { self.b[k] };
            let wide = if self.before[k] != self.b[k] && self.before[k] != 0 { (1. - 2. * t).abs() } else { 1. };
            if who == 0 { continue; }
            for y in -16i32..=16 { for x in -16i32..=16 { if (x as f64 / wide.max(0.1)).powi(2) + (y * y) as f64 <= 250. { dot((121 + k % 8 * 42).wrapping_add_signed(x as isize), (51 + k / 8 * 42).wrapping_add_signed(y as isize), if who == 1 { [20, 20, 22] } else { [246, 246, 244] }); } } }
        }
        img
    }
}
#[derive(Clone)]
struct Reversi(Arc<Mutex<Discs>>);
impl Hands for Reversi {
    fn place(&self) -> [f64; 4] { [0., 0., 640., 400.] }
    fn frame(&mut self, _: usize) -> Result<Rgb> { Ok(self.0.lock().unwrap().picture()) }
    fn key(&mut self, _: &str, _: bool) -> Result<()> { Ok(()) }
    fn mouse(&mut self, what: Mouse, _: bool, at: Point) -> Result<()> { if what == Mouse::Down { self.0.lock().unwrap().press(at); } Ok(()) }
    fn turn(&mut self, _: i32, _: i32) -> Result<()> { Ok(()) }
    fn wheel(&mut self, _: i32) -> Result<()> { Ok(()) }
    fn lend(&mut self, _: bool) -> Result<bool> { Ok(false) }
    fn free(&mut self) -> Result<()> { Ok(()) }
}
impl Desktop for Reversi {
    fn can_play(&self) -> bool { true }
    fn hands(&mut self) -> Result<Box<dyn Hands>> { Ok(Box::new(self.clone())) }
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Board".into() }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![Node::new("a", "text", "Reversi: Human is black, Computer is white. Black begins.", "")]) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
}
/// Ends a moment after the game does, or when it takes too long.
struct Until(Arc<Mutex<Discs>>, Instant, usize);
impl Gate for Until {
    fn check(&self) -> Result<()> { if self.0.lock().unwrap().made >= self.2 || self.0.lock().unwrap().over.is_some_and(|t| t.elapsed().as_secs_f64() > 1.) { Err("over".into()) } else if self.1.elapsed().as_secs() > 100 { Err("too long".into()) } else { Ok(()) } }
    fn ask(&self, what: &str, _: &str) -> Result<()> { Err(format!("asked: {what}")) }
}
fn reversi(model: &mut dyn Model, most: usize) -> (Discs, f64) {
    let g = Arc::new(Mutex::new(Discs::new()));
    let mut s = Session::new(Box::new(Reversi(g.clone())), true);
    let request = "play this reversi game against the computer until it is over";
    s.user_request = request.into();
    s.observe(None, &Allow).unwrap();
    let begun = Instant::now();
    let _ = play::play(&mut s, &Until(g.clone(), begun, most), &mut request.to_string(), model, begun);
    let d = g.lock().unwrap().clone();
    (d, begun.elapsed().as_secs_f64())
}
/// The model writes the rules once, and from then on code makes every move: at once, and none that is refused.
#[test]
fn a_program_that_knows_the_rules_plays_by_itself() {
    let rules = r#"reflex "rules"
function took(b, r, c, me) { if (b[r][c] != ".") return []; const you = me == "B" ? "W" : "B"; let all = []; for (const [dr, dc] of [[-1,-1],[-1,0],[-1,1],[0,-1],[0,1],[1,-1],[1,0],[1,1]]) { let y = r + dr, x = c + dc, line = []; while (y >= 0 && y < 8 && x >= 0 && x < 8 && b[y][x] == you) { line.push([y, x]); y += dr; x += dc; } if (line.length && y >= 0 && y < 8 && x >= 0 && x < 8 && b[y][x] == me) all = all.concat(line); } return all; }
function moves(b) { const all = []; for (let r = 0; r < 8; r++) for (let c = 0; c < 8; c++) { const n = took(b, r, c, "B").length; if (n) all.push([n + ((r == 0 || r == 7) && (c == 0 || c == 7) ? 50 : 0), [[c, r]]]); } return all.sort((p, q) => q[0] - p[0]).map(p => p[1]); }
end"#;
    let mut model = Slow::new(&[(100, rules)]);
    let (d, secs) = reversi(&mut model, 9);
    assert!(model.prompts[0].contains("8 rows") || model.prompts[0].contains("   W   B"), "{}", model.prompts[0]);
    assert!(d.refused == 0 && d.made == 9 && model.prompts.len() == 1, "made {} refused {} over {} in {secs:.0} s\n{}", d.made, d.refused, d.over.is_some(), model.prompts.last().unwrap());
    println!("{} moves in {secs:.0} s", d.made);
}
/// How long a whole game takes with a real model: BENCH, BENCH_MODEL.
#[test]
#[ignore = "talks to a real model"]
fn reversi_with_a_model() {
    let mut model = crate::providers::connect(&std::env::var("BENCH").unwrap_or("openai".into()), &std::env::var("BENCH_MODEL").unwrap_or_default(), crate::agent::SYSTEM, &Allow).unwrap();
    let (d, secs) = reversi(model.as_mut(), 99);
    let count = |w| d.b.iter().filter(|b| **b == w).count();
    println!("BENCH reversi: {} in {secs:.0} s, {} moves, {} refused, {} to {}", if d.over.is_some() { "over" } else { "NOT OVER" }, d.made, d.refused, count(1), count(2));
}
