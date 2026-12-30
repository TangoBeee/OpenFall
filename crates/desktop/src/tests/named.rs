//! A chess app that tells itself the way the one on the Mac does: sixty-four buttons, named by what stands
//! on them. The places it tells are upside down, nothing says that a piece was taken up, the second press
//! always is a move, and the title of the window comes late. Black answers from a list.
use super::*;
use super::shortcuts::at_once;
use crate::agent::play::{self, End};

const WIN: [f64; 4] = [270., 136., 971., 708.];
fn number(at: &str) -> usize { let b = at.as_bytes(); (b[1] - b'1') as usize * 8 + (b[0] - b'a') as usize }
fn place(i: usize) -> String { format!("{}{}", (b'a' + (i % 8) as u8) as char, i / 8 + 1) }
/// Where a square is seen: the first row at the bottom.
fn seen(i: usize) -> [f64; 4] { [400. + 60. * (i % 8) as f64, 640. - 60. * (i / 8) as f64, 60., 60.] }

struct Chess {
    on: [&'static str; 64],
    black: Vec<(&'static str, &'static str)>,
    thinks: u64,
    due: Option<Instant>,
    picked: Option<usize>,
    presses: Vec<String>,
    /// White has won after so many moves.
    mate: usize,
    made: usize,
    title: String,
    /// The next one, and when it shows.
    late: Option<(Instant, &'static str)>,
    /// After so many moves of white there is a question on top of the board, until it is answered.
    asks: Option<usize>,
    straight: bool,
}
impl Chess {
    fn new(black: &[(&'static str, &'static str)]) -> Self {
        let mut on = [""; 64];
        for (row, side) in [(0, ["white rook", "white knight", "white bishop", "white queen", "white king"]), (7, ["black rook", "black knight", "black bishop", "black queen", "black king"])] {
            for (c, k) in [0, 1, 2, 3, 4, 2, 1, 0].into_iter().enumerate() { on[row * 8 + c] = side[k]; }
        }
        for c in 0..8 { (on[8 + c], on[48 + c]) = ("white pawn", "black pawn"); }
        Self { on, black: black.to_vec(), thinks: 200, due: None, picked: None, presses: vec![], mate: usize::MAX, made: 0, title: "(White to Move)".into(), late: None, asks: None, straight: false }
    }
    fn goes(&self, from: usize, to: usize) -> bool {
        let ((c, r), (x, y)) = (((from % 8) as i32, (from / 8) as i32), ((to % 8) as i32, (to / 8) as i32));
        let (dx, dy) = (x - c, y - r);
        let free = || (1..dx.abs().max(dy.abs())).all(|k| self.on[((r + dy.signum() * k) * 8 + c + dx.signum() * k) as usize].is_empty());
        let kind = self.on[from].strip_prefix("white ").unwrap_or_default();
        !self.on[to].starts_with("white") && match kind {
            "pawn" => if dx == 0 { self.on[to].is_empty() && free() && (dy == 1 || dy == 2 && r == 1) } else { dx.abs() == 1 && dy == 1 && !self.on[to].is_empty() },
            "knight" => dx.abs() * dy.abs() == 2,
            "bishop" => dx.abs() == dy.abs() && free(),
            "rook" => (dx == 0 || dy == 0) && free(),
            "queen" => (dx == 0 || dy == 0 || dx.abs() == dy.abs()) && free(),
            _ => dx.abs() <= 1 && dy.abs() <= 1,
        }
    }
    fn puts(&mut self, from: usize, to: usize, title: &'static str) {
        self.on[to] = std::mem::take(&mut self.on[from]);
        self.late = Some((Instant::now() + Duration::from_millis(150), title));
    }
    fn press(&mut self, i: usize) {
        self.presses.push(place(i));
        match self.picked.take() {
            None if self.on[i].is_empty() => {}
            None => self.picked = Some(i),
            Some(from) if from == i => self.picked = Some(i),
            Some(from) => if self.due.is_none() && self.goes(from, i) {
                self.made += 1;
                let over = self.made >= self.mate;
                self.puts(from, i, if over { "(White wins!)" } else { "(Black to Move)" });
                if !over && !self.black.is_empty() { self.due = Some(Instant::now() + Duration::from_millis(self.thinks)); }
            },
        }
    }
    fn goes_on(&mut self) {
        if self.due.is_some_and(|t| Instant::now() >= t) {
            self.due = None;
            let (from, to) = self.black.remove(0);
            self.puts(number(from), number(to), "(White to Move)");
        }
        if let Some((_, title)) = self.late.take_if(|l| Instant::now() >= l.0) { self.title = title.into(); }
    }
    fn nodes(&self) -> Vec<Node> {
        let mut all = vec![Node { rect: Some([270., 136., 971., 708.]), ..Node::new("board", "group", "Chess board", "") }];
        all.extend((0..64).map(|i| {
            let r = seen(i);
            // Turned over around the middle of all that is under the title bar.
            let r = if self.straight { r } else { [r[0], 2. * WIN[1] + WIN[3] + 28. - r[1] - r[3], r[2], r[3]] };
            Node { click: true, rect: Some(r), ..Node::new(&format!("s{i}"), "button", &if self.on[i].is_empty() { place(i) } else { format!("{}, {}", self.on[i], place(i)) }, "") }
        }));
        if self.asks.is_some_and(|n| self.made >= n) && self.due.is_none() {
            for (i, (role, name)) in [("text", "Sign in to play with friends"), ("button", "Not Now")].into_iter().enumerate() {
                all.push(Node { click: role == "button", layer: Some("dialog"), rect: Some([600., 300. + 40. * i as f64, 200., 30.]), ..Node::new(name, role, name, "") });
            }
        }
        all
    }
}
struct App(Rc<RefCell<Chess>>);
impl Desktop for App {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { let mut g = self.0.borrow_mut(); g.goes_on(); format!("Chess — Ana - Computer {}", g.title) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> { let mut g = self.0.borrow_mut(); g.goes_on(); Ok(g.nodes()) }
    fn bounds(&mut self) -> Option<[f64; 4]> { Some(WIN) }
    fn hit(&mut self, x: f64, y: f64) -> Option<Node> {
        let i = (0..64).find(|i| { let r = seen(*i); x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3] })?;
        Some(self.0.borrow().nodes().remove(i + 1))
    }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        let mut g = self.0.borrow_mut();
        g.goes_on();
        match (i, op) {
            (Some(i @ 1..=64), Op::Click) => g.press(i - 1),
            (Some(66), Op::Click) => g.asks = None,
            _ => {}
        }
        Ok(())
    }
}
fn open(game: Chess) -> (Session, Rc<RefCell<Chess>>) {
    let g = Rc::new(RefCell::new(game));
    let mut s = Session::new(Box::new(App(g.clone())), true);
    s.observe(None, &Allow).unwrap();
    (s, g)
}
/// Plays with these replies, as soon as it is said that there is a game to play.
fn play_it(game: Chess, request: &str, gate: &dyn Gate, replies: Vec<&'static str>) -> (Result<End>, Vec<String>, Rc<RefCell<Chess>>, Duration) {
    let (mut s, g) = open(game);
    s.user_request = request.into();
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies, prompts: prompts.clone() };
    let begun = Instant::now();
    let end = play::play(&mut s, gate, &mut request.to_string(), &mut model, begun);
    let told = prompts.borrow().clone();
    (end, told, g, begun.elapsed())
}
const MATE: &[(&str, &str)] = &[("e7", "e5"), ("b8", "c6"), ("g8", "f6")];

#[test]
fn a_board_is_told_in_one_row() {
    let (s, _) = open(Chess::new(MATE));
    let rows = s.rows();
    // The name of the app says already that it is a game, and how it is played.
    assert!(rows.len() <= 2 && rows[0].starts_with("#board of 64 squares, each a control with a name (to press one: click \"a1\"; the game itself: play): white rook a1 h1; white knight b1 g1") && rows[0].contains("white pawn a2 b2 c2 d2 e2 f2 g2 h2; black pawn a7") && rows[0].ends_with("the others are empty"), "{rows:#?}");
    assert_eq!(s.listed(20)[0], rows[0]);
}

/// One reply is one move, and nobody has to look whether it was made or what the other side did.
#[test]
fn a_game_is_played_by_the_names_of_its_squares() {
    let (end, p, g, took) = play_it(Chess { mate: 4, ..Chess::new(MATE) }, "play chess against the computer and win", &Allow, vec![
        "think \"the middle first\"\nmove e2 e4\n", "move d1 h5", "click \"f1\"\nclick \"c4\"\n", "move h5-f7\ndone \"I won\"\n", "done \"Checkmate, I won\"\n",
    ]);
    let all = p.join("\n---\n");
    assert!(matches!(&end, Ok(End::Done(t)) if t.contains("I won")), "{all}");
    assert_eq!(g.borrow().presses.join(" "), "e2 e4 d1 h5 f1 c4 h5 f7");
    assert!(p[0].contains("A GAME, MOVE BY MOVE") && p[0].contains("The request: play chess against the computer") && p[0].contains("The board now: white rook a1 h1;"), "{all}");
    assert!(p[1].starts_with("You: white pawn e2 → e4.\nThey: black pawn e7 → e5. It is your turn.\nThe board now: "), "{all}");
    assert!(p[2].starts_with("You: white queen d1 → h5.\nThey: black knight b8 → c6. It is your turn."), "{all}");
    // The answer is waited for, and nothing else.
    assert!(took < Duration::from_millis(3 * 200 + 1500), "{took:?}");
}

/// It is over when the game says so, not when somebody has had enough. Nobody else chooses the moves.
#[test]
fn it_is_over_when_the_game_says_so() {
    let (end, p, g, _) = play_it(Chess { mate: 2, ..Chess::new(MATE) }, "play chess against the computer and win", &Allow, vec![
        "done \"The game is ready\"", "ask \"Which move would you like?\"", "move e2 e4\ndone \"I made my move\"", "Let me think about it.", "...", "play", "move d1 h5", "done \"I won\"",
    ]);
    let all = p.join("\n---\n");
    assert!(matches!(&end, Ok(End::Done(t)) if t == "I won"), "{all}");
    assert_eq!(g.borrow().presses.len(), 4, "{all}");
    assert!(p[1].starts_with("(Not the end") && p[2].contains("yours to settle") && p[3].starts_with("You: white pawn e2 → e4.\nThey: black pawn e7 → e5. It is your turn.\n(Not the end") && p[4].contains("Not a command here: \"Let me think about it.\""), "{all}");
    assert!(p[5..=6].iter().all(|p| p.starts_with("(No move came, and nobody else makes it for you.")), "{all}");
    assert!(p[7].contains("The game says: \"Ana - Computer (White wins!)\""), "{all}");
}

#[test]
fn a_move_that_is_not_allowed_is_told() {
    let (end, p, g, _) = play_it(Chess { mate: 1, ..Chess::new(MATE) }, "play chess against the computer", &Allow, vec![
        "move e2 e5", "move e4 e5", "move z9 e5", "move e2 e4", "done \"I won\"",
    ]);
    let all = p.join("\n---\n");
    assert!(matches!(&end, Ok(End::Done(_))), "{all}");
    assert!(p[1].starts_with("✗ move e2 e5: nothing moved from e2 to e5. Take another one.") && p[2].contains("✗ move e4 e5: e4 is empty") && p[3].contains("there is no square z9"), "{all}");
    assert_eq!(g.borrow().presses.join(" "), "e2 e5 e2 e4");
    // Six in a row, and somebody else has to look at it.
    let (end, ..) = play_it(Chess::new(MATE), "play chess", &Allow, vec!["move e2 e5"; 6]);
    assert!(matches!(&end, Ok(End::Leave(why)) if why.contains("six moves")));
}

/// A question on top of the board is for the usual commands, and then it goes on.
#[test]
fn a_question_on_the_board_is_seen_to() {
    let (mut s, g) = open(Chess { asks: Some(1), mate: 2, ..Chess::new(MATE) });
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["play\n", "move e2 e4\n", "click \"Not Now\"\nplay\n", "move d1 h5\n", "done \"I won\"\n"], prompts: prompts.clone() };
    let out = crate::agent::run(&mut s, &Allow, "play chess against the computer and win", &mut model);
    let p = prompts.borrow();
    let all = p.join("\n---\n");
    assert!(out.is_ok_and(|o| o.message.starts_with("I won") && o.ok), "{all}");
    assert!(p[2].contains("Live control is over: something opened on the board") && p[2].contains("Not Now"), "{all}");
    assert_eq!(g.borrow().presses.join(" "), "e2 e4 d1 h5", "{all}");
}

/// Not only while it is played: a square is a control with a name, and what a press did is known.
#[test]
fn squares_are_pressed_one_by_one_as_well() {
    let (mut s, g) = open(Chess::new(MATE));
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click \"white knight, e2\"\n", "click \"white pawn, e2\"\nclick \"e4\"\n", "done \"Moved the pawn\"\n"], prompts: prompts.clone() };
    let begun = Instant::now();
    let out = crate::agent::run(&mut s, &Allow, "move the pawn in front of my king two squares ahead", &mut model);
    let p = prompts.borrow();
    let all = p.join("\n---\n");
    assert!(out.is_ok_and(|o| o.ok), "{all}");
    assert!(p[1].contains("On e2 stands a white pawn, no white knight."), "{all}");
    assert_eq!(g.borrow().presses.join(" "), "e2 e4");
    assert!(p[2].contains("taken up from e2") && p[2].contains("white pawn e2 → e4"), "{all}");
    assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
}

/// The pointer goes to where the square is, not to where the app says.
#[test]
fn the_pointer_goes_to_the_square_itself() {
    for straight in [false, true] {
        let (mut s, _) = open(Chess { straight, ..Chess::new(MATE) });
        for at in ["a1", "e2", "h8", "d5"] {
            let n = s.nodes[number(at) + 1].clone();
            assert_eq!(s.goal(&n, false), Some((seen(number(at)), true)), "{at} {straight}");
        }
    }
}

/// The person can say something while the other side thinks.
#[test]
fn words_are_heard_while_the_other_side_thinks() {
    struct Says(Instant, std::cell::Cell<bool>);
    impl Gate for Says {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
        fn waiting(&self) -> bool { !self.1.get() && self.0.elapsed() > Duration::from_millis(400) }
        fn added(&self) -> Vec<String> { if self.waiting() { self.1.set(true); vec!["take their queen when you can".into()] } else { vec![] } }
    }
    let gate = Says(Instant::now(), Default::default());
    let (end, p, ..) = play_it(Chess { thinks: 1200, mate: 2, ..Chess::new(MATE) }, "play chess against the computer", &gate, vec!["move e2 e4", "wait turn", "move d1 h5", "done \"I won\""]);
    let all = p.join("\n---\n");
    assert!(matches!(end, Ok(End::Done(_))), "{all}");
    assert!(p[1].contains("The person now says: take their queen when you can") && !p[1].contains("They:"), "{all}");
    assert!(p[2].starts_with("They: black pawn e7 → e5. It is your turn."), "{all}");
}

/// Seats have such names as well. Which are taken is told, and one is a control like any other.
#[test]
fn seats_are_no_game() {
    struct Hall(Rc<RefCell<Vec<Node>>>);
    impl Desktop for Hall {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Tickets — Seats".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(self.0.borrow().clone()) }
        fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> { if let (Some(i), Op::Click) = (i, op) { self.0.borrow_mut()[i].value = "on".into(); } Ok(()) }
    }
    let seats = (0..40).map(|i| Node { click: true, enabled: i % 7 != 3, rect: Some([50. * (i % 8) as f64, 50. * (i / 8) as f64, 40., 40.]), ..Node::new(&format!("s{i}"), "checkbox", &place(i).to_uppercase(), "off") }).collect();
    let hall = Rc::new(RefCell::new(seats));
    let mut s = Session::new(Box::new(Hall(hall.clone())), true);
    s.observe(None, &Allow).unwrap();
    assert!(s.rows()[0].ends_with("all squares are empty; (disabled) d1 c2 b3 a4 h4 g5") && !s.rows()[0].contains("play"), "{:?}", s.rows());
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["click \"B2\"\n", "done \"B2 is chosen\"\n"], prompts: prompts.clone() };
    let out = crate::agent::run(&mut s, &Allow, "choose the seat B2", &mut model);
    let p = prompts.borrow().join("\n---\n");
    assert!(out.is_ok_and(|o| o.ok) && p.contains("(on) b2"), "{p}");
    assert_eq!(hall.borrow().iter().filter(|n| n.value == "on").count(), 1);
    // The cells of a sheet hold something else than pieces.
    let cells = |v: &str| (0..40).map(|i| Node { click: true, rect: Some([50. * (i % 8) as f64, 50. * (i / 8) as f64, 40., 40.]), ..Node::new(&format!("c{i}"), "cell", &place(i).to_uppercase(), if i == 9 { v } else { "" }) }).collect::<Vec<_>>();
    *hall.borrow_mut() = cells("1,200");
    s.observe(None, &Allow).unwrap();
    assert_eq!(s.rows().len(), 40);
}


/// Replies in turn; None is a request that failed on the way (the connection was lost).
struct Flaky { replies: Vec<Option<&'static str>>, prompts: Vec<String> }
impl crate::providers::Model for Flaky {
    fn label(&self) -> String { "flaky".into() }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.prompts.push(user.into());
        if self.replies.is_empty() { return Err("there is no reply left".into()); }
        match self.replies.remove(0) {
            Some(r) => { on_text(r); Ok(r.into()) }
            None => {
                crate::providers::failure::record(Some(crate::providers::failure::Failure { network: true, retry_after: Some(0), ..Default::default() }));
                Err("the connection was lost".into())
            }
        }
    }
}
/// Says these words at these times (ms from the start).
struct Speaks { from: Instant, words: RefCell<Vec<(u64, &'static str)>> }
impl Speaks { fn new(words: &[(u64, &'static str)]) -> Self { Self { from: Instant::now(), words: RefCell::new(words.to_vec()) } } }
impl Gate for Speaks {
    fn check(&self) -> Result<()> { Ok(()) }
    fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    fn waiting(&self) -> bool { self.words.borrow().first().is_some_and(|w| self.from.elapsed() > Duration::from_millis(w.0)) }
    fn added(&self) -> Vec<String> { let mut out = vec![]; while self.waiting() { out.push(self.words.borrow_mut().remove(0).1.to_string()); } out }
}

/// A request that fails on the way takes nothing with it: neither the rules nor what the person said.
#[test]
fn a_message_that_never_arrived_is_sent_again() {
    let (mut s, _) = open(Chess { mate: 2, ..Chess::new(MATE) });
    s.user_request = "play chess against the computer and win".into();
    let mut model = Flaky { replies: vec![None, Some("move e2 e4\n"), Some("move d1 h5\n"), Some("done \"I won\"\n")], prompts: vec![] };
    assert!(matches!(play::play(&mut s, &Allow, &mut "play chess against the computer and win".to_string(), &mut model, Instant::now()), Ok(End::Done(_))));
    assert_eq!(model.prompts[0], model.prompts[1]);
}

/// A friendly word about a move does not end the game early.
#[test]
fn a_word_about_a_move_is_no_shorter_game() {
    let all = |later: &str| crate::agent::guard::to_the_end(&format!("play chess against the computer and win\n{later}"));
    for later in ["wow that move was good", "why did you make this move", "nice, but the last one was better", "hurry up a bit", "take your time, think a while"] { assert!(all(later), "{later}"); }
    for later in ["just make one move", "play only two more moves", "stop after this move"] { assert!(!all(later), "{later}"); }
    assert!(!crate::agent::guard::to_the_end("play one move") && crate::agent::guard::to_the_end("play one move\nplay the whole game"));
}

/// The person may end it at any time.
#[test]
fn enough_is_enough() {
    at_once(&["ok that is enough", "stop playing", "stop the game", "stop playing chess now please", "i want to stop here", "leave it, let's do it later", "quit the game"], |words| {
        let (end, p, _, _) = play_it(Chess { thinks: 1500, ..Chess::new(MATE) }, "play chess against the computer and win", &Speaks::new(&[(400, *words)]), vec!["move e2 e4\n", "done \"Okay, I stopped\"\n"]);
        assert!(matches!(end, Ok(End::Done(_))) && p.len() == 2, "{words}: {} messages", p.len());
    });
    let (end, p, _, _) = play_it(Chess { thinks: 1500, ..Chess::new(MATE) }, "play chess against the computer and win", &Speaks::new(&[(400, "close the game")]), vec!["move e2 e4\n", "move d2 d4\n"]);
    assert!(matches!(end, Ok(End::Leave(_))) && p.len() == 1, "{} messages", p.len());
}

/// What takes the own piece back in the same moment is the other side's move.
#[test]
fn a_piece_that_is_taken_back_at_once() {
    let mut game = Chess { thinks: 0, mate: 2, ..Chess::new(&[("d8", "d5"), ("b8", "c6")]) };
    game.on[number("e4")] = std::mem::take(&mut game.on[number("e2")]);
    game.on[number("d5")] = std::mem::take(&mut game.on[number("d7")]);
    let (end, p, _, took) = play_it(game, "play chess against the computer and win", &Allow, vec!["move e4 d5\n", "move b1 c3\n", "done \"I won\"\n"]);
    assert!(matches!(end, Ok(End::Done(_))) && took < Duration::from_secs(5), "{took:?}");
    assert!(p[1].contains("They: black queen d8 → d5"), "{}", p[1]);
}

/// The same chess app, with something that can go wrong on the way.
#[derive(Default)]
struct Odds {
    /// Reads that fail: from so many ms after the last move of white, so many times.
    fails: Option<(u64, usize)>,
    /// Reads that are cut off after so many squares (the reader has 900 ms), so many times, from the n-th press on.
    cut: Option<(usize, usize, usize)>,
    /// What is pressed first is remembered, whatever it is, and the second press is a move from there.
    any: bool,
    first: Option<usize>,
    /// A pawn on the last row: the app asks what it becomes, on top of the board, and moves nothing until then.
    promotes: bool, asking: bool,
    white_at: Option<Instant>,
    was_cut: bool,
    /// Presses before white's move shows.
    presses: usize,
    log: Vec<String>,
}
struct Odd(Rc<RefCell<Chess>>, Rc<RefCell<Odds>>);
impl Desktop for Odd {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { let mut g = self.0.borrow_mut(); g.goes_on(); format!("Chess — Ana - Computer {}", g.title) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn bounds(&mut self) -> Option<[f64; 4]> { Some(WIN) }
    fn truncation(&self) -> Truncation { Truncation { truncated: self.1.borrow().was_cut, ..Default::default() } }
    fn read(&mut self) -> Result<Vec<Node>> {
        let (mut g, mut o) = (self.0.borrow_mut(), self.1.borrow_mut());
        g.goes_on();
        let since = o.white_at.map_or(0, |t| t.elapsed().as_millis() as u64);
        if let Some((from, n)) = o.fails { if n > 0 && o.white_at.is_some() && since >= from { o.fails = Some((from, n - 1)); o.log.push(format!("read failed at {since} ms")); return Err("Accessibility did not answer".into()); } }
        let mut all = g.nodes();
        o.was_cut = false;
        if let Some((squares, n, from)) = o.cut { if n > 0 && o.presses >= from { o.cut = Some((squares, n - 1, from)); all.truncate(1 + squares); o.was_cut = true; let line = format!("read cut off after {squares} squares, press {}", o.presses); o.log.push(line); } }
        if o.asking { for (i, name) in ["Queen", "Rook", "Bishop", "Knight"].into_iter().enumerate() { all.push(Node { click: true, layer: Some("dialog"), rect: Some([600., 300. + 40. * i as f64, 200., 30.]), ..Node::new(name, "button", name, "") }); } }
        Ok(all)
    }
    fn hit(&mut self, x: f64, y: f64) -> Option<Node> {
        let i = (0..64).find(|i| { let r = seen(*i); x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3] })?;
        Some(self.0.borrow().nodes().remove(i + 1))
    }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        let (mut g, mut o) = (self.0.borrow_mut(), self.1.borrow_mut());
        g.goes_on();
        let (Some(i @ 1..=64), Op::Click) = (i, op) else { return Ok(()) };
        if o.asking { return Ok(()); }
        o.presses += 1;
        let made = g.made;
        if o.any {
            match o.first.take() {
                None => { o.first = Some(i - 1); g.presses.push(place(i - 1)); }
                Some(from) => { g.picked = (!g.on[from].is_empty()).then_some(from); g.press(i - 1); g.picked = None; }
            }
        } else if o.promotes && g.picked.is_some_and(|from| g.on[from] == "white pawn" && i > 56 && g.goes(from, i - 1)) { g.presses.push(place(i - 1)); o.asking = true; }
        else { g.press(i - 1); }
        if g.made > made { o.white_at = Some(Instant::now()); }
        Ok(())
    }
}
fn odd(game: Chess, odds: Odds, request: &str, gate: &dyn Gate, replies: Vec<&'static str>) -> (Result<End>, Vec<String>, Rc<RefCell<Chess>>, Rc<RefCell<Odds>>, Duration) {
    let (g, o) = (Rc::new(RefCell::new(game)), Rc::new(RefCell::new(odds)));
    let mut s = Session::new(Box::new(Odd(g.clone(), o.clone())), true);
    s.observe(None, &Allow).unwrap();
    s.user_request = request.into();
    let mut model = Flaky { replies: replies.into_iter().map(Some).collect(), prompts: vec![] };
    let begun = Instant::now();
    let end = play::play(&mut s, gate, &mut request.to_string(), &mut model, begun);
    (end, model.prompts, g, o, begun.elapsed())
}

/// One reading that fails or is cut short is no end of the game.
#[test]
fn a_reading_that_fails_ends_nothing() {
    at_once(&[(Some((500, 1)), None), (Some((2500, 1)), None), (None, Some((40, 1, 1))), (None, Some((40, 1, 2))), (None, Some((24, 1, 2)))], |(fails, cut)| {
        let thinks = if fails.is_some() { 3500 } else { 0 };
        let (end, p, g, _, _) = odd(Chess { thinks, mate: 2, ..Chess::new(MATE) }, Odds { fails: *fails, cut: *cut, ..Default::default() }, "play chess against the computer and win", &Allow, vec!["move e2 e4\n", "move d1 h5\n", "done \"I won\"\n"]);
        assert!(matches!(end, Ok(End::Done(_))), "{fails:?} {cut:?}");
        assert_eq!((g.borrow().presses.join(" "), p.len()), ("e2 e4 d1 h5".into(), 3), "{fails:?} {cut:?}");
    });
}



/// A move of one place only leaves no half move behind, whatever the app remembers of it.
#[test]
fn half_a_move_is_put_down_again() {
    let cases: Vec<(bool, &'static str)> = [false, true].into_iter().flat_map(|any| ["move e4\n", "move e2\n", "click \"e2\"\n", "take e7\n", "1. e4\n"].map(|first| (any, first))).collect();
    at_once(&cases, |(any, first)| {
        let (_, p, g, _, _) = odd(Chess { mate: 2, ..Chess::new(MATE) }, Odds { any: *any, ..Default::default() }, "play chess against the computer and win", &Allow, vec![first, "move e2 e4\n", "move e2 e4\n", "leave \"enough\"\n"]);
        assert!(g.borrow().made == 1, "{any} {first}: {:?} {}", g.borrow().presses, p.len());
    });
}

/// The app asks what the pawn becomes: that is answered with the usual commands.
#[test]
fn a_question_on_the_board_is_seen() {
    let mut game = Chess::new(MATE);
    game.on[number("a7")] = "white pawn"; game.on[number("a8")] = ""; game.on[number("a2")] = "";
    let (end, ..) = odd(game, Odds { promotes: true, ..Default::default() }, "play chess against the computer and win", &Allow, vec!["move a7 a8\n"]);
    assert!(matches!(end, Ok(End::Leave(_))));
}

/// Nobody moves on the other side: it is given back after some waiting. Takes a minute and a half.
#[test]
#[ignore]
fn nobody_answers() {
    struct Quick(Instant);
    impl Gate for Quick {
        fn check(&self) -> Result<()> { if self.0.elapsed() > Duration::from_secs(100) { Err("Paused: test over".into()) } else { Ok(()) } }
        fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) }
    }
    let (mut s, g) = open(Chess::new(&[]));
    s.user_request = "play chess against the computer and win".into();
    struct Waits(Vec<String>);
    impl crate::providers::Model for Waits {
        fn label(&self) -> String { "waits".into() }
        fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> { self.0.push(user.into()); let r = if self.0.len() == 1 { "move e2 e4\n" } else { "wait turn\n" }; on_text(r); Ok(r.into()) }
    }
    let mut model = Waits(vec![]);
    let begun = Instant::now();
    let end = play::play(&mut s, &Quick(begun), &mut "play chess against the computer and win".to_string(), &mut model, begun);
    assert!(matches!(end, Ok(End::Leave(_))) && model.0.len() < 6 && g.borrow().made == 1, "{}", model.0.len());
}

/// The other side moved while the reply was written that began this.
#[test]
fn the_board_is_read_anew_when_it_begins() {
    let (mut s, g) = open(Chess::new(MATE));
    s.user_request = "play chess against the computer and win".into();
    { let mut g = g.borrow_mut(); g.puts(number("e7"), number("e5"), "(White to Move)"); }
    let mut model = Flaky { replies: vec![Some("leave \"enough\"\n")], prompts: vec![] };
    let _ = play::play(&mut s, &Allow, &mut "play chess against the computer and win".to_string(), &mut model, Instant::now());
    assert!(model.prompts[0].contains("black pawn e5"), "{}", model.prompts[0]);
}

/// Seats say whether they are free, and show it a moment later. That is no game.
#[test]
fn seats_with_two_states_are_no_game() {
    struct Hall(Rc<RefCell<(Vec<Node>, Vec<String>, Option<(Instant, usize)>)>>);
    impl Desktop for Hall {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Tickets — Seats".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { let mut h = self.0.borrow_mut(); if let Some((t, i)) = h.2 { if t.elapsed() > Duration::from_millis(300) { h.0[i].value = "on".into(); h.2 = None; } } Ok(h.0.clone()) }
        fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> { if let (Some(i), Op::Click) = (i, op) { let mut h = self.0.borrow_mut(); let n = h.0[i].name.clone(); h.1.push(n); h.2 = Some((Instant::now(), i)); } Ok(()) }
    }
    let seats = (0..40).map(|i| Node { click: true, rect: Some([50. * (i % 8) as f64, 50. * (i / 8) as f64, 40., 40.]), ..Node::new(&format!("s{i}"), "checkbox", &format!("{} {}", place(i).to_uppercase(), if i % 7 == 3 { "taken" } else { "available" }), "off") }).collect();
    let hall = Rc::new(RefCell::new((seats, vec![], None)));
    let mut s = Session::new(Box::new(Hall(hall.clone())), true);
    s.observe(None, &Allow).unwrap();
    let mut model = Flaky { replies: vec![Some("click \"B2\"\n"), Some("done \"B2 is chosen\"\n"), Some("done \"B2 is chosen\"\n")], prompts: vec![] };
    let out = crate::agent::run(&mut s, &Allow, "choose the seat B2", &mut model);
    assert!(out.is_ok_and(|o| o.ok) && hall.borrow().1.len() == 1, "{:?}", hall.borrow().1);
    assert!(model.prompts[1].contains("(on) b2"), "{}", model.prompts[1]);
}

/// The person plays the other side with their own hand: that is a move and no reason to stop, and a win of theirs ends it.
#[test]
fn the_person_plays_the_other_side() {
    let (end, p, g, _) = play_it(Chess { mate: 3, thinks: 1500, ..Chess::new(MATE) }, "play chess with me, you are white", &Allow, vec![
        "move e2 e4\nwait turn", "move d1 h5\nwait turn", "move f1 c4", "done \"It is over, White won\"",
    ]);
    let all = p.join("\n---\n");
    assert!(matches!(&end, Ok(End::Done(_))), "{:?}\n{all}", end.is_ok());
    assert!(p[0].contains("The person plays the other side") && p[1].contains("They: black pawn e7 → e5. It is your turn."), "{all}");
    assert_eq!(g.borrow().presses.join(" "), "e2 e4 d1 h5 f1 c4", "{all}");
}

#[test]
fn lets_play_against_the_computer_does_not_wait_for_the_person() {
    let (_, p, ..) = play_it(Chess { mate: 1, ..Chess::new(MATE) }, "let's play chess against the computer", &Allow, vec!["move e2 e4", "done \"I won\""]);
    assert!(!p[0].contains("The person plays the other side"));
}
