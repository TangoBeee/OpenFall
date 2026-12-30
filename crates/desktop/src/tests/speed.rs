//! How much of a task is Openfall's own waiting: a made-up window in which every look takes as long
//! as on a real one, and steps whose effect comes at once, late or never. What counts is the time
//! from the model's reply to its next turn.
use super::*;

/// Squares on the picture of the window: left, top, side, in a picture of 200 by 100.
type Squares = Vec<(usize, usize, usize)>;
/// What it lists and how it looks, by how often something was pressed, the ms since the last time,
/// and, for the picture, the ms since it was opened.
#[derive(Clone)]
struct Window {
    app: &'static str,
    lists: fn(usize, u64) -> Vec<Node>,
    looks: fn(usize, u64, u64) -> Squares,
    /// The browser says that it is loading for so many ms after a press. None: it says nothing.
    loads: Option<u64>,
}
struct Real { window: Window, opened: Instant, pressed: Option<Instant>, times: usize, log: Rc<RefCell<Vec<Press>>> }
/// The ms since the press before, and what it was.
type Press = (u64, String);
impl Real {
    fn press(&mut self, what: String) { let ms = self.since(); self.times += 1; self.pressed = Some(Instant::now()); self.log.borrow_mut().push((ms, what)); }
    fn since(&self) -> u64 { self.pressed.map_or(0, |t| t.elapsed().as_millis() as u64) }
    fn list(&self) -> Vec<Node> { (self.window.lists)(self.times, self.since()) }
}
fn takes(ms: u64) { std::thread::sleep(Duration::from_millis(ms)); }
impl Desktop for Real {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { self.window.app.into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> { takes(45); Ok(self.list()) }
    fn truncation(&self) -> Truncation { Truncation { loading: self.window.loads.map(|until| self.pressed.is_some() && self.since() < until), ..Default::default() } }
    fn perform(&mut self, at: Option<usize>, op: &Op) -> Result<()> { let on = at.map(|i| self.list()[i].name.clone()).unwrap_or_default(); self.press(format!("{op:?} {on}")); Ok(()) }
    fn sees(&mut self) -> bool { true }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        takes(if full { 40 } else { 20 });
        let mut px = vec![200u8; 200 * 100];
        for (x, y, side) in (self.window.looks)(self.times, self.since(), self.opened.elapsed().as_millis() as u64) {
            for row in y..(y + side).min(100) { px[row * 200 + x.min(199)..row * 200 + (x + side).min(200)].fill(20); }
        }
        Ok(Shot { jpeg: if full { vec![1] } else { vec![] }, size: if full { (1000, 500) } else { (0, 0) }, rect: [0., 0., 1000., 500.], thumb: crate::capture::shot::Thumb { w: 200, h: 100, px }, ..Default::default() })
    }
    /// A square at 60, 40 says something.
    fn words(&mut self, shot: &Shot) -> Vec<(String, [f64; 4])> { takes(100); if shot.thumb.px[40 * 200 + 60] < 100 { vec![("Saved".into(), [300., 200., 60., 20.])] } else { vec![] } }
    fn own_mouse(&self) -> Option<bool> { Some(true) }
    fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> { self.press(format!("at {x:.0} {y:.0}")); Ok(()) }
    fn bounds(&mut self) -> Option<[f64; 4]> { Some([0., 0., 1000., 500.]) }
    fn view(&self) -> Option<[f64; 4]> { crate::platform::is_browser(self.window.app.split(" — ").next().unwrap()).then_some([0., 60., 1000., 440.]) }
}

/// A scripted model that sees, takes no time itself and notes when its turns begin and end.
struct Clock { replies: Vec<&'static str>, turns: Rc<RefCell<Vec<(Instant, String, Instant)>>> }
impl crate::providers::Model for Clock {
    fn label(&self) -> String { "clock".into() }
    fn sees(&self) -> bool { true }
    fn see(&mut self, _: &Shot) -> bool { true }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        let began = Instant::now();
        let reply = if self.replies.len() > 1 { self.replies.remove(0) } else { self.replies[0] };
        self.turns.borrow_mut().push((began, user.to_owned(), began));
        on_text(reply);
        Ok(reply.into())
    }
}
/// The ms from the first reply to the next turn, what the model was told then, and what was pressed.
fn after(window: &Window, reply: &'static str) -> (u64, String, Vec<Press>) {
    let (turns, log) = (Rc::new(RefCell::new(vec![])), Rc::new(RefCell::new(vec![])));
    let mut s = Session::new(Box::new(Real { window: window.clone(), opened: Instant::now(), pressed: None, times: 0, log: log.clone() }), true);
    let mut model = Clock { replies: vec![reply, "done \"That is all there is to see\""], turns: turns.clone() };
    let _ = crate::agent::run(&mut s, &Allow, "have a look at this for me", &mut model);
    let (turns, log) = (turns.borrow(), log.borrow().clone());
    let next = turns.get(1).unwrap_or_else(|| panic!("no second turn after {reply:?}: {}", turns[0].1));
    ((next.0 - turns[0].2).as_millis() as u64, next.1.clone(), log)
}

fn row(key: &str, role: &str, name: &str, y: f64) -> Node {
    let mut n = Node::new(key, role, name, "");
    (n.click, n.edit, n.rect) = (matches!(role, "button" | "link"), matches!(role, "textfield" | "searchfield"), Some([100., y, 200., 24.]));
    n
}
/// An app window with a field, some buttons and some text.
fn form(extra: impl IntoIterator<Item = String>) -> Vec<Node> {
    let mut all = vec![row("f", "textfield", "Title", 20.), row("a", "button", "Bold", 60.), row("b", "button", "Italic", 100.), row("c", "button", "Underline", 140.), row("d", "button", "Strike", 180.)];
    all[0].focused = true;
    all.extend((0..12).map(|i| row(&format!("t{i}"), "text", &format!("Line {i} of the note"), 220. + 10. * i as f64)));
    all.extend(extra.into_iter().enumerate().map(|(i, t)| row(&format!("x{i}"), "text", &t, 360. + 10. * i as f64)));
    all
}
/// A shop page with its search field; `own` tells the elements of one page from those of another.
fn front(own: &str, address: &str, typed: bool, rows: impl IntoIterator<Item = String>) -> Vec<Node> {
    let mut all = site(own, address, rows);
    let mut field = row(&format!("{own}q"), "searchfield", "Search the shop", 70.);
    if typed { field.value = "pen".into(); field.focused = true; }
    all[0].rect = Some([200., 20., 400., 24.]);
    all.insert(1, field);
    all
}
const STILL_ONE: fn(usize, u64, u64) -> Squares = |_, _, _| vec![(10, 10, 20)];

/// The steps, by name, how long each may take in ms, and what the model has to be told in the end. The
/// first press of a search is the filling of its field.
type Case = (&'static str, Window, &'static str, u64, &'static str);
fn everyday() -> Vec<Case> {
    let app = |lists| Window { app: "Notes — Untitled", lists, looks: |n, ms, _| if n > 0 && ms >= 30 { vec![(10, 10, 20), (60, 10, 4 + n % 3)] } else { vec![(10, 10, 20)] }, loads: None };
    let web = |lists, loads| Window { app: "Firefox — Shop", lists, looks: STILL_ONE, loads };
    let drawn = |looks| Window { app: "Chess", lists: |_, _| vec![row("w", "image", "", 0.)], looks, loads: None };
    let plays: fn(usize, u64, u64) -> Squares = |n, ms, _| if n > 0 && ms >= 30 { vec![(60, 10, 20)] } else { vec![(10, 10, 20)] };
    const SEARCH: &str = "fill \"Search the shop\" \"pen\"\nkey enter";
    const NOTHING: &str = "No visible change";
    vec![
        ("a click, its effect at once", app(|n, ms| form((n > 0 && ms >= 20).then(|| "Bold is on".to_string()))), "click \"Bold\"", 600, "Bold is on"),
        ("a click, its effect after 400 ms", app(|n, ms| form((n > 0 && ms >= 400).then(|| "Bold is on".to_string()))), "click \"Bold\"", 1100, "Bold is on"),
        ("a click that changes nothing", Window { looks: STILL_ONE, ..app(|_, _| form([])) }, "click \"Bold\"", 1000, NOTHING),
        ("four clicks in one reply", app(|n, ms| form((0..if ms >= 20 { n } else { n.saturating_sub(1) }).map(|i| format!("Change {i}")))), "click \"Bold\"\nclick \"Italic\"\nclick \"Underline\"\nclick \"Strike\"", 1300, "Change 3"),
        ("a key that shows nothing", Window { looks: STILL_ONE, ..app(|_, _| form([])) }, "key left", 800, ""),
        ("a key in an app that draws itself", drawn(plays), "key right", 700, "The picture changed"),
        ("a guessed pause between two keys there", drawn(plays), "key right\nwait 2\nkey right", 1700, "The picture changed"),
        ("a click by position, still picture", drawn(plays), "look\nclick_at 700 300 \"Play\"", 1100, "Screenshot attached"),
        ("a click by position over a film", drawn(|n, _, all| vec![(20 + all as usize / 40 % 60, 10, 30), (150, 80, 5 + 5 * n)]), "look\nclick_at 700 60 \"Play\"", 1700, "Screenshot attached"),
        ("words that never come, beside a clock", app(|_, _| form([format!("Clock {}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() / 400)])), "wait \"Saved\" 3", 1700, "settled without it"),
        ("words that never come, beside a bar that stands still", app(|_, _| { let mut all = form([]); all.push(Node::new("p", "progressbar", "Profile", "80%")); all }), "wait \"Saved\" 3", 1700, "settled without it"),
        ("words that never come, beside a bar that moves", app(|_, _| { let mut all = form([]); let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis(); all.push(Node::new("p", "progressbar", "Upload", &format!("{}%", ms / 50 % 100))); all }), "wait \"Saved\" 3", 4200, "not verified"),
        ("a guessed pause between two clicks", app(|n, ms| form((n > 0 && ms >= 20).then(|| format!("Change {n}")))), "click \"Bold\"\nwait 2\nclick \"Italic\"", 1050, "Change 2"),
        ("Return, nothing comes, says the browser", web(|n, _| front("a", "shop.example", n > 0, offers()), Some(0)), SEARCH, 2700, NOTHING),
        ("Return, nothing comes, no word of it", web(|n, _| front("a", "shop.example", n > 0, offers()), None), SEARCH, 2700, NOTHING),
        ("Return, it only closes the suggestions, says the browser", web(|n, ms| front("a", "shop.example", n > 0, offers().chain((0..if n == 1 && ms > 30 { 4 } else { 0 }).map(|i| format!("pen {i}")))), Some(0)), SEARCH, 4200, "nothing new came"),
        ("Return, a browser that only turns a sign for 1.5 s", Window { app: "Chrome — Shop", looks: |n, ms, _| if n > 1 && ms < 1500 { vec![(10, 80, 10), (100 + ms as usize / 60 % 4, 2, 4)] } else { vec![(10, 80, 10)] }, ..web(|n, ms| if n > 1 && ms > 1400 { front("b", "shop.example/s?q=pen", true, results(10)) } else { front("a", "shop.example", n > 0, offers()) }, None) }, SEARCH, 3000, "Result 9 rating"),
        ("Return, the page after 600 ms", web(|n, ms| if n < 2 || ms < 600 { front("a", "shop.example", n > 0, offers()) } else { front("b", "shop.example/s?q=pen", true, results(10)) }, Some(700)), SEARCH, 1900, "Result 9 rating"),
        ("Return, results fetched by the page after 900 ms", web(|n, ms| if n < 2 || ms < 900 { front("a", "shop.example", n > 0, offers()) } else { front("a", "shop.example", true, results(10)) }, Some(0)), SEARCH, 2600, "Result 9 rating"),
        ("Return, a short answer after 500 ms", web(|n, ms| if n < 2 || ms < 500 { front("a", "shop.example", n > 0, offers()) } else { front("a", "shop.example/s?q=pen", true, ["Did you mean pan?".to_string()]) }, Some(0)), SEARCH, 3100, "Did you mean pan?"),
        ("a link, the page after 500 ms", web(|n, ms| if n < 1 || ms < 500 { front("a", "shop.example", false, offers()) } else { front("b", "shop.example/pens", false, results(10)) }, Some(650)), "click \"Menu 3\"", 1600, "Result 9 rating"),
    ]
}

/// Every wait ends as soon as what it is for is there, or as soon as it is plain that nothing comes;
/// and what comes is told.
#[test]
fn nothing_is_waited_for_longer_than_needed() {
    at_once(&everyday(), |(name, window, reply, most, shows)| {
        let (ms, told, log) = after(window, reply);
        assert!(told.contains(shows), "{name}: {told}");
        assert!(ms < *most, "{name}: {ms} ms, {log:?}");
    });
}

/// cargo test -p openfall everyday_steps -- --ignored --nocapture
#[test]
#[ignore = "a measurement"]
fn everyday_steps() {
    let times: Vec<_> = everyday().into_iter().map(|(name, window, reply, ..)| std::thread::spawn(move || {
        let mut all: Vec<(u64, String, Vec<Press>)> = (0..3).map(|_| after(&window, reply)).collect();
        all.sort_by_key(|t| t.0);
        (name, all.remove(1))
    })).collect();
    let mut sum = 0;
    for t in times {
        let (name, (ms, told, log)) = t.join().unwrap();
        sum += ms;
        println!("SPEED {ms:5} ms  {name}  ({} pressed{})", log.len(), told.lines().filter(|l| l.starts_with(['✓', '✗'])).map(|l| format!("; {}", clip(l, 90))).collect::<String>());
    }
    println!("SPEED {sum:5} ms  all of them");
}

/// Where an app draws itself, a list that stays the same does not say that it is quiet: the next step
/// waits until the picture stands still, and nobody gives up on words without a look at it.
#[test]
fn an_app_that_draws_itself_gets_the_time_it_needs() {
    // A piece slides for 500 ms after each key.
    let game = Window { app: "Chess", lists: |_, _| vec![row("w", "image", "", 0.)], looks: |n, ms, _| vec![(10 + if n > 0 { ms.min(500) as usize / 10 } else { 0 }, 10 + 20 * (n % 2), 20)], loads: None };
    for reply in ["key right\nkey right", "key right\nwait 2\nkey right"] {
        let (_, told, log) = after(&game, reply);
        assert!(log.len() == 2 && (500..1400).contains(&log[1].0), "{reply}: {log:?} {told}");
        assert!(told.contains("The picture changed"), "{told}");
    }
    // A guessed pause: all of it as long as the picture moves, less where it stands still.
    let pause = |looks| {
        let mut s = Session::new(Box::new(Real { window: Window { looks, ..game.clone() }, opened: Instant::now(), pressed: None, times: 0, log: Default::default() }), true);
        let begun = Instant::now();
        s.until_quiet(Duration::from_millis(500), &Allow).unwrap();
        begun.elapsed().as_millis()
    };
    let (moves, rests) = (pause(|_, _, all| vec![(10 + all as usize / 20 % 60, 10, 20)]), pause(STILL_ONE));
    assert!(moves >= 500 && rests < 500, "{moves} {rests}");
    // The words come late, and only in the picture; and in an app that lists the rest, after a while in which nothing moved.
    let late = Window { looks: |_, _, all| if all > 1100 { vec![(60, 40, 12)] } else { vec![(10, 10, 20)] }, ..game };
    let (_, told, _) = after(&late, "wait \"Saved\" 3");
    assert!(told.contains("✓"), "{told}");
    let soon = Window { app: "Notes", lists: |_, _| form([]), looks: |_, _, all| if all > 300 { vec![(60, 40, 12)] } else { vec![(10, 10, 20)] }, loads: None };
    let mut s = Session::new(Box::new(Real { window: soon, opened: Instant::now(), pressed: None, times: 0, log: Default::default() }), true);
    s.observe(None, &Allow).unwrap();
    takes(700);
    let v = s.run(&Step::Wait { text: "Saved".into(), absent: false, secs: 3. }, &Allow).unwrap();
    assert_eq!(v["found"], true, "{v}");
}

/// Reading the words in the picture takes longer than all else between two turns: only once for the
/// same picture. One letter that changed is another picture.
#[test]
fn the_same_picture_is_read_once() {
    struct Screen { digit: Rc<std::cell::Cell<usize>>, read: Rc<std::cell::Cell<usize>> }
    impl Desktop for Screen {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Counter".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![row("a", "button", "Start", 20.)]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn sees(&mut self) -> bool { true }
        fn capture(&mut self, _: bool) -> Result<Shot> {
            let mut px = vec![200u8; 200 * 100];
            px[5000 + self.digit.get()] = 180;
            Ok(Shot { jpeg: vec![1], size: (1000, 500), rect: [0., 0., 1000., 500.], thumb: crate::capture::shot::Thumb { w: 200, h: 100, px }, ..Default::default() })
        }
        fn words(&mut self, _: &Shot) -> Vec<(String, [f64; 4])> { self.read.set(self.read.get() + 1); vec![(format!("Take {}", self.digit.get()), [300., 200., 60., 20.])] }
    }
    let (digit, read) = (Rc::new(std::cell::Cell::new(1)), Rc::new(std::cell::Cell::new(0)));
    let mut s = Session::new(Box::new(Screen { digit: digit.clone(), read: read.clone() }), true);
    s.observe(None, &Allow).unwrap();
    for (now, times) in [(1, 1), (1, 1), (2, 2), (2, 2)] {
        digit.set(now);
        s.last_act = Some(Instant::now());
        s.glance(&Allow).unwrap();
        assert!(read.get() == times && s.seen_rows()[0].contains(&format!("Take {now}")), "{now}: {} {:?}", read.get(), s.seen_rows());
    }
}

/// A block that opens the real search field: what is written goes there as soon as that field has the
/// cursor. And a control far down the page is brought into view before it is used, however slowly the
/// page glides there.
#[test]
fn what_is_waited_for_within_a_step_ends_it() {
    struct Late { clicked: Option<Instant>, shown: Option<Instant>, typed: Rc<RefCell<Vec<(u64, String)>>> }
    impl Desktop for Late {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Firefox — Food".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn bounds(&mut self) -> Option<[f64; 4]> { Some([0., 0., 1000., 500.]) }
        fn read(&mut self) -> Result<Vec<Node>> {
            takes(20);
            let mut all = vec![row("b", "text", "Search for restaurants and food", 60.), row("s", "button", "Send feedback", 60.)];
            all[1].rect = self.place(1).unwrap();
            if self.clicked.is_some_and(|t| t.elapsed().as_millis() > 60) { let mut f = row("q", "searchfield", "Search", 20.); f.focused = true; f.value = self.typed.borrow().last().map(|t| t.1.clone()).unwrap_or_default(); all.push(f); }
            Ok(all)
        }
        fn place(&mut self, i: usize) -> Option<Option<[f64; 4]>> {
            // It glides up for 200 ms, after a moment.
            let y = self.shown.map_or(900., |t| 900. - 600. * (t.elapsed().as_millis().saturating_sub(50) as f64 / 200.).min(1.));
            Some(Some([100., if i == 1 { y } else { 60. }, 200., 24.]))
        }
        fn reveal(&mut self, _: usize) -> Result<bool> { self.shown = Some(Instant::now()); Ok(true) }
        fn perform(&mut self, at: Option<usize>, op: &Op) -> Result<()> {
            let ms = self.clicked.or(self.shown).unwrap().elapsed().as_millis() as u64;
            let what = if let Op::Type(t) = op { t.clone() } else { format!("{:?}", at.and_then(|i| self.place(i)).flatten().map(|r| r[1])) };
            self.typed.borrow_mut().push((ms, what));
            Ok(())
        }
        fn click_at(&mut self, _: f64, _: f64, _: bool) -> Result<()> { self.clicked = Some(Instant::now()); Ok(()) }
        fn own_mouse(&self) -> Option<bool> { Some(true) }
    }
    let typed = Rc::new(RefCell::new(vec![]));
    let mut s = Session::new(Box::new(Late { clicked: None, shown: None, typed: typed.clone() }), true);
    s.observe(None, &Allow).unwrap();
    s.run(&Step::Fill { id: 1, text: "dosa".into() }, &Allow).unwrap();
    assert!(typed.borrow()[0].1 == "dosa" && (60..260).contains(&typed.borrow()[0].0), "{:?}", typed.borrow());
    let typed = Rc::new(RefCell::new(vec![]));
    let mut s = Session::new(Box::new(Late { clicked: None, shown: None, typed: typed.clone() }), true);
    s.observe(None, &Allow).unwrap();
    s.run(&Step::Click { id: 2, expect: None }, &Allow).unwrap();
    assert!(typed.borrow()[0].1 == "Some(300.0)" && (250..550).contains(&typed.borrow()[0].0), "pressed once it stands still: {:?}", typed.borrow());
}

#[test]
fn review_slow_loading() {
    let window = Window { app: "Notes", lists: |_, ms| {
        let mut nodes = form([]);
        if ms < 1600 { nodes.push(Node::new("p", "busyindicator", "Loading", "busy")); }
        else { nodes.push(Node::new("result", "text", "Finished", "")); }
        nodes
    }, looks: STILL_ONE, loads: None };
    let mut s = Session::new(Box::new(Real { window, opened: Instant::now(), pressed: Some(Instant::now()), times: 1, log: Default::default() }), true);
    s.observe(None, &Allow).unwrap();
    let v = s.run(&Step::Wait { text: "Finished".into(), absent: false, secs: 3. }, &Allow).unwrap();
    assert_eq!(v["verified"], true, "{v}");
}
