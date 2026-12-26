//! What happens between two replies of a model: waiting for slow pages, endings that are none,
//! questions that come too early. On a made-up shop whose pages take their time.
use super::*;
use super::shortcuts::at_once;
use crate::agent::Outcome;

/// The old page stays for `slow` ms, then comes an empty one, then the head of the site, and
/// the results last.
#[derive(Default)]
struct Shop {
    slow: u64,
    /// Suggestions come under the field this many ms after the text.
    late: u64,
    /// The button beside the search field does nothing; only Return searches.
    dead: bool,
    /// The search goes through, but no page ever comes.
    lost: bool,
    /// The browser tells whether it is loading.
    tells: bool,
    /// The suggestions stay until the next page is there.
    stays: bool,
    text: String,
    typed: Option<Instant>,
    left: Option<Instant>,
    cart: usize,
    /// The number on the cart changes this many ms after the click; the button goes at once.
    counts: u64,
    /// The results say what they are and what they cost, so that they can be compared.
    priced: bool,
    bought: Option<Instant>,
    page: Vec<Node>,
    log: Vec<String>,
}
struct Site(Rc<RefCell<Shop>>);
impl Shop {
    fn build(&self) -> Vec<Node> {
        let node = |key: &str, role: &str, name: &str, x: f64, y: f64| {
            let mut n = Node::new(key, role, name, "");
            (n.click, n.edit) = (matches!(role, "button" | "link"), role == "textfield");
            n.rect = Some([x, y, if n.edit { 300. } else { 60. }, 30.]);
            n
        };
        let since = self.left.filter(|_| !self.lost).map_or(0, |t| t.elapsed().as_millis() as u64);
        let there = self.left.is_some() && !self.lost && since >= self.slow;
        let mut bar = node("bar", "textfield", "Address", 0., 0.);
        (bar.toolbar, bar.value) = (true, if there { "shop.example/s?q=1".into() } else { "shop.example".into() });
        let mut all = vec![bar];
        if there && since < self.slow + 150 { return all; }
        // Every page has the same head, on elements of its own.
        let of = |k: &str| format!("{k}{}", u8::from(there));
        let mut field = node(&of("q"), "textfield", "Search the shop", 100., 40.);
        (field.value, field.focused) = (self.text.clone(), self.typed.is_some());
        all.extend([node(&of("home"), "link", "Home", 0., 40.), field, node(&of("go"), "button", "Go", 410., 40.), node(&of("food"), "link", "Kitchen", 500., 40.)]);
        let counted = self.bought.is_some_and(|t| t.elapsed().as_millis() as u64 >= self.counts);
        all.push(node(&of("cart"), "link", &format!("Cart, {} items", self.cart + usize::from(counted)), 600., 40.));
        if !there {
            all.extend((0..5).map(|i| node(&format!("promo{i}"), "text", &format!("Offer of the week {i}"), 0., 200. + 40. * i as f64)));
            if (self.stays || self.left.is_none()) && self.typed.is_some_and(|t| t.elapsed() >= Duration::from_millis(self.late)) {
                all.extend(["fast", "2 m", "short"].iter().enumerate().map(|(i, more)| node(&format!("sug{i}"), "button", &format!("{} {more}", self.text), 100., 80. + 30. * i as f64)));
            }
        } else if since >= self.slow + 400 {
            all.extend((0..4).flat_map(|i| {
                let y = 200. + 100. * i as f64;
                [node(&format!("r{i}"), "text", &if self.priced { format!("USB cable, {} m", 4 - i) } else { format!("Result {i}") }, 0., y), node(&format!("p{i}"), "text", &if self.priced { format!("${}9", 4 - i) } else { format!("{}9 a piece", i + 1) }, 300., y), node(&format!("add{i}"), "button", &if self.priced { "Add to cart".into() } else { format!("Add {i}") }, 600., y)]
            }).filter(|n| self.bought.is_none() || n.key != "add0"));
        }
        all
    }
}
impl Desktop for Site {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Shop".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut s = self.0.borrow_mut();
        s.page = s.build();
        Ok(s.page.clone())
    }
    fn truncation(&self) -> Truncation {
        let s = self.0.borrow();
        Truncation { loading: s.tells.then(|| !s.lost && s.left.is_some_and(|t| t.elapsed().as_millis() < s.slow as u128 + 400)), ..Default::default() }
    }
    fn perform(&mut self, at: Option<usize>, op: &Op) -> Result<()> {
        let mut s = self.0.borrow_mut();
        let on = at.map(|i| s.page[i].name.clone()).unwrap_or_default();
        match op {
            Op::Fill(t) => { s.text = t.clone(); s.typed = Some(Instant::now()); }
            Op::Key(k) => { s.log.push(k.clone()); if k == "enter" && !s.text.is_empty() { s.left = Some(Instant::now()); } }
            Op::Click if on.starts_with("Add ") => {
                if s.counts == 0 { s.cart += 1 } else { s.bought = Some(Instant::now()) }
                s.log.push("add".into());
            }
            Op::Click => {
                if !(s.dead && on == "Go") { s.left = Some(Instant::now()); }
                s.typed = None;
                s.log.push(on);
            }
            _ => {}
        }
        Ok(())
    }
}

/// Runs a request with these replies: what came of it, what the model was told, how long it took.
fn play(desk: impl Desktop + 'static, request: &str, replies: Vec<&'static str>, set: impl Fn(&mut Session)) -> (Result<Outcome>, Vec<String>, Duration) {
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies, prompts: prompts.clone() };
    let mut s = Session::new(Box::new(desk), true);
    set(&mut s);
    let begun = Instant::now();
    let out = crate::agent::run(&mut s, &Allow, request, &mut model);
    let told = prompts.borrow().clone();
    (out, told, begun.elapsed())
}
fn shop(shop: Shop) -> (Site, Rc<RefCell<Shop>>) {
    let state = Rc::new(RefCell::new(shop));
    (Site(state.clone()), state)
}
#[path = "endings.rs"]
mod endings;
#[path = "speed.rs"]
mod speed;
const FILL: &str = "fill \"Search the shop\" \"usb cable\"\n";

#[test]
fn a_search_is_waited_for_however_it_was_sent_off() {
    // Its button, Return, and a suggestion.
    at_once(&["click \"Go\"", "key enter", "wait 1\nclick \"usb cable fast\""], |send| {
        let (desk, _) = shop(Shop { slow: 1200, late: 60, ..Default::default() });
        let reply: &'static str = Box::leak(format!("{FILL}{send}").into_boxed_str());
        let (out, told, took) = play(desk, "look for a usb cable", vec![reply, "done \"The first is 19\""], |_| {});
        assert!(told[1].contains("Result 3") && !told[1].contains("Offer of the week"), "{send}: {}", told[1]);
        assert!(out.unwrap().message.starts_with("The first is 19"), "{send}");
        // Not a fixed pause: on as soon as the results are there.
        assert!(took < Duration::from_secs(6), "{send} {took:?}");
    });
}

/// The number on the cart comes a moment after the click. It is looked for, not asked for.
#[test]
fn the_cart_says_itself_that_something_is_in_it() {
    let (search, press, said) = ("fill \"Search the shop\" \"usb cable\"\nkey enter", "click \"Add 0\"", "done \"The first cable is in\"");
    let both = "click \"Add 0\"\ndone \"The first cable is in\"";
    let add = "find a usb cable and add the first one to my cart";
    at_once(&[
        (add, 400, both, 2, "The first cable is in"), (add, 9000, both, 3, "The first cable is in"),
        // That is all there was to do: nobody has to say so.
        (add, 400, press, 2, "Added the first one to your cart 🛒"), (add, 9000, press, 3, "The first cable is in"),
        // Something is left to do, or to say.
        ("find a usb cable and add the first one to my cart, then tell me the total", 400, press, 3, "The first cable is in"),
    ], |(request, counts, second, turns, ends)| {
        let (desk, _) = shop(Shop { slow: 100, counts: *counts, ..Default::default() });
        let (out, told, _) = play(desk, request, vec![search, second, said], |_| {});
        assert!(out.as_ref().is_ok_and(|o| o.message.starts_with(ends)), "{request}, {counts}: {}", out.unwrap().message);
        assert_eq!(told.len(), *turns, "{request}, {counts}: {told:?}");
    });
}

#[test]
fn what_it_would_do_next_is_no_end() {
    let (desk, _) = shop(Shop { slow: 100, ..Default::default() });
    let (out, told, _) = play(desk, "what is the cheapest usb cable here", vec!["fill \"Search the shop\" \"usb cable\"\nkey enter", "done \"They start at 19. I need to inspect more listings to find the cheapest one.\"", "done \"The cheapest is 19\""], |_| {});
    assert!(out.unwrap().message.starts_with("The cheapest is 19") && told[2].contains("that is no answer yet"), "{told:?}");
}

/// "The cheapest one" is no answer to which one that was.
#[test]
fn the_end_says_which_one_it_took() {
    let (desk, _) = shop(Shop { slow: 100, counts: 300, priced: true, ..Default::default() });
    let (out, told, _) = play(desk, "find a usb cable and add the cheapest one to my cart", vec!["fill \"Search the shop\" \"usb cable\"\nkey enter", "click 31", "done \"It is in\""], |_| {});
    assert!(out.as_ref().is_ok_and(|o| o.message.starts_with("Added the cheapest one to your cart: “USB cable, 1 m”, $19 (4 compared) 🛒 ·")), "{} {told:?}", out.unwrap().message);
}

/// A shop that adds things only on their own page, where it draws the button as plain words.
#[derive(Clone, Default)]
struct Aisle {
    /// The page in front: that of this thing, and since when.
    on: Option<(&'static str, Option<Instant>)>,
    /// The thing that opens is another one than its link said.
    wrong: bool,
    /// A second such button stands beside other things.
    two: bool,
    /// It wants a size first, and says so.
    size: bool,
    /// Its page is drawn anew for this long after it came, each time with nothing on it for a moment.
    draws: u64,
    cart: usize,
    log: Vec<String>,
    page: Vec<Node>,
}
const PENS: [(&str, &str); 4] = [("Cello Blue Ball Pen, Pack of 10", "₹90"), ("Doms Glassy | Comfortable Grip For Smooth Ball Pen (Blue)", "₹72"), ("Linc Blue Ball Pen, 0.7 mm", "₹85"), ("Metal Stand for Blue Ball Pen", "₹30")];
impl Aisle {
    fn build(&self) -> Vec<Node> {
        let mut all: Vec<Node> = vec![];
        let mut put = |key: String, role: &str, name: &str, x: f64, y: f64, w: f64| {
            let mut n = Node::new(&key, role, name, "");
            (n.click, n.edit, n.rect) = (matches!(role, "button" | "link"), role == "textfield", Some([x, y, w, 20.]));
            n.toolbar = key == "bar";
            all.push(n);
        };
        let page = self.on.map_or("list", |(name, _)| name);
        put("bar".into(), "textfield", "Address", 0., 0., 300.);
        put(format!("cart {page}"), "link", &format!("Cart {}", self.cart), 700., 40., 60.);
        let Some((name, since)) = self.on else {
            for (i, (name, price)) in PENS.iter().enumerate() {
                let y = 120. + 90. * i as f64;
                put(format!("l{i}"), "link", name, 100., y, 420.);
                put(format!("p{i}"), "text", price, 100., y + 24., 50.);
            }
            return all;
        };
        let at = since.map_or(u64::MAX, |t| t.elapsed().as_millis() as u64);
        // Drawn anew every 90 ms: other elements for the same things, and none at all in between.
        let turn = if at < self.draws { at / 45 } else { 1000 };
        if turn % 2 == 1 { return all; }
        put(format!("h{turn}"), "heading", name, 400., 120., 420.);
        for (i, t) in ["₹72", "In stock", "Sold by the shop", "7 days to return it", "Customer support"].iter().enumerate() { put(format!("t{i} {turn}"), "text", t, 400., 150. + 30. * i as f64, 200.); }
        put(format!("add {turn}"), "text", "Add to cart", 400., 400., 90.);
        if self.size && self.log.iter().any(|l| l == "Add to cart") {
            put("size".into(), "text", if self.sized() { "Size: Medium" } else { "Please choose a size first" }, 400., 370., 200.);
            put("m".into(), "button", "Medium", 400., 340., 60.);
        }
        if self.two { put(format!("more {turn}"), "text", "Add to cart", 100., 520., 90.); }
        all
    }
    fn press(&mut self, on: String) {
        if let Some(i) = PENS.iter().position(|p| p.0 == on) { self.on = Some((PENS[if self.wrong { (i + 1) % 4 } else { i }].0, Some(Instant::now()))); }
        if on == "Add to cart" && (!self.size || self.sized()) { self.cart += 1; }
        self.log.push(on);
    }
    fn sized(&self) -> bool { self.log.iter().any(|l| l == "Medium") }
}
struct Shelf(Rc<RefCell<Aisle>>);
impl Desktop for Shelf {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { format!("Firefox — {}", self.0.borrow().on.map_or("Pens".into(), |(name, _)| format!("{name} - Buy online"))) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut s = self.0.borrow_mut();
        s.page = s.build();
        Ok(s.page.clone())
    }
    fn perform(&mut self, at: Option<usize>, op: &Op) -> Result<()> {
        let mut s = self.0.borrow_mut();
        let Some(on) = at.map(|i| s.page[i].name.clone()).filter(|_| matches!(op, Op::Click)) else { return Ok(()) };
        s.press(on);
        Ok(())
    }
    fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> {
        let mut s = self.0.borrow_mut();
        let on = s.build().into_iter().find(|n| n.rect.is_some_and(|r| (r[0]..r[0] + r[2]).contains(&x) && (r[1]..r[1] + r[3]).contains(&y)));
        if let Some(n) = on { s.press(n.name); }
        Ok(())
    }
}

/// The page of the thing that was picked has one button for it: nobody has to say that it comes next.
#[test]
fn the_one_button_on_the_page_of_what_it_picked_is_pressed_at_once() {
    let (open, add, end) = ("click \"Doms Glassy | Comfortable Grip For Smooth Ball Pen (Blue)\"", "click \"Add to cart\"", "done \"It is in your cart\"");
    let (request, ends) = ("add the cheapest blue pen to my cart", "Added the cheapest blue pen to your cart: “Doms Glassy | Comfortable Grip For Smooth Ball Pen (Blue)”, ₹72 (3 compared) 🛒 ·");
    at_once(&[
        (Aisle::default(), vec![open, end, end], 1, ends), (Aisle { draws: 700, ..Default::default() }, vec![open, end, end], 1, ends),
        // Two of them, or the page of something else: the model reads it first.
        (Aisle { two: true, ..Default::default() }, vec![open, add, end, end], 2, ""), (Aisle { wrong: true, ..Default::default() }, vec![open, add, end, end], 2, ""),
        // The shop wants to know more: the model is told what was pressed, and it goes on from there.
        (Aisle { size: true, ..Default::default() }, vec![open, "click \"Medium\"\nclick \"Add to cart\"", end, end], 2, ends),
    ], |(aisle, replies, turns, ends)| {
        let state = Rc::new(RefCell::new(aisle.clone()));
        let (out, told, _) = play(Shelf(state.clone()), request, replies.clone(), |_| {});
        let (out, log) = (out.unwrap(), state.borrow().log.clone());
        assert!(told[0].contains("lowest price is #") && told[0].contains("Doms Glassy") && told[0].contains("₹72"), "{}", told[0]);
        assert!(log[0].starts_with("Doms Glassy"), "{log:?}");
        assert!(out.message.starts_with(ends) && if ends.is_empty() { told.len() >= *turns } else { told.len() == *turns }, "{} {log:?} {}", out.message, told.join("\n=====\n"));
        if !ends.is_empty() && !aisle.size { assert_eq!(log[1..], ["Add to cart"]); }
        if aisle.two || aisle.wrong { assert!(told[1].contains("text \"Add to cart\"") && !told[1].contains("so it was pressed at once"), "{}", told[1]); }
        // What lies in the cart is another thing than the one that was picked: its name is not told.
        if aisle.wrong { assert!(!out.message.contains("Doms Glassy"), "{}", out.message); }
        if aisle.size { assert!(told[1].contains("so it was pressed at once") && told[1].contains("Please choose a size first") && told[1].contains("✓ Click “Doms Glassy") && told[1].matches("Elements now").count() == 1 && log[1..] == ["Add to cart", "Medium", "Add to cart"], "{log:?} {}", told[1]); }
    });
}

/// A name that says in plain words what it is needs no model at all: it is opened, and its button
/// pressed. What comes unexpected is for the model, which is told what was done.
#[test]
fn nobody_is_asked_what_is_plain_to_see() {
    let (request, end) = ("add the most expensive blue pen to my cart", "done \"It is in your cart\"");
    let added = "Added the most expensive blue pen to your cart: “Cello Blue Ball Pen, Pack of 10”, ₹90 (3 compared) 🛒 · 2 steps verified";
    at_once(&[Aisle::default(), Aisle { draws: 700, ..Default::default() }, Aisle { two: true, ..Default::default() }, Aisle { wrong: true, ..Default::default() }, Aisle { size: true, ..Default::default() }], |aisle| {
        let state = Rc::new(RefCell::new(aisle.clone()));
        let (out, told, _) = play(Shelf(state.clone()), request, if aisle.size { vec!["click \"Medium\"\nclick \"Add to cart\"", end, end] } else { vec!["click \"Cart 0\"", end, end, end] }, |_| {});
        let (out, log) = (out.unwrap().message, state.borrow().log.clone());
        assert!(log[0].starts_with("Cello Blue Ball Pen"), "{log:?}");
        if !aisle.two && !aisle.wrong && !aisle.size { return assert!(told.is_empty() && log[1..] == ["Add to cart"] && out.starts_with(added), "{out} {log:?} {told:?}"); }
        assert!(told[0].starts_with(&format!("Request: {request}")) && told[0].contains("It was plain which one that is, so this was done at once.") && told[0].matches("Elements now").count() == 1 && told[0].contains("text \"Add to cart\""), "{}", told[0]);
        assert_eq!(told[0].contains("so it was pressed at once"), aisle.size, "{}", told[0]);
        if aisle.size { assert!(told.len() == 1 && log[1..] == ["Add to cart", "Medium", "Add to cart"] && out.starts_with("Added the most expensive blue pen"), "{out} {log:?}"); } else { assert_eq!(log[1], "Cart 0", "{log:?}"); }
    });
}

/// Words that were clicked just as their page was drawn anew: nothing was sent, so nothing is said
/// about what they do.
#[test]
fn words_are_called_dead_only_when_a_click_did_nothing() {
    use crate::agent::guard::idle;
    let v = |verified: bool, note: &str| serde_json::json!({"verified": verified, "note": note});
    assert!(idle(&v(false, "No visible change in this window. Do not repeat blindly.")) && idle(&v(false, "No visible change and \"Cart\" did not appear.")));
    assert!(!idle(&v(false, "Something changed, but \"Cart is empty\" did not appear.")) && !idle(&v(true, "")) && !idle(&serde_json::json!({"preview": true})));
}

#[test]
fn the_model_starts_from_what_a_shortcut_sent_off() {
    let (desk, state) = shop(Shop { slow: 600, text: "usb cable".into(), typed: Some(Instant::now()), ..Default::default() });
    let (_, told, _) = play(desk, "tell me the first price", vec!["done \"19\""], |s| {
        s.observe(None, &Allow).unwrap();
        let lines = crate::agent::sure(s, &Allow, "press enter").unwrap();
        crate::agent::act(s, &Allow, &lines, &mut Default::default()).unwrap();
    });
    assert!(state.borrow().log == ["enter"] && told[0].contains("Result 0"), "{}", told[0]);
}

#[test]
fn a_page_that_never_comes_is_not_waited_for_forever() {
    let quick = |s: &mut Session| s.load_for = Duration::from_millis(900);
    let (desk, _) = shop(Shop { lost: true, ..Default::default() });
    let (_, told, took) = play(desk, "what does the kitchen page say", vec!["click \"Kitchen\"", "done \"It does not open\"", "done \"It does not open\""], quick);
    assert!(took < Duration::from_secs(5) && told[1].contains("nothing new came"), "{took:?} {}", told[1]);
}

#[test]
fn what_the_browser_says_about_loading_counts() {
    at_once(&[true, false], |lost| {
        let (desk, _) = shop(Shop { slow: if *lost { 0 } else { 1500 }, lost: *lost, tells: true, ..Default::default() });
        let (_, told, took) = play(desk, "what does the kitchen page say", vec!["click \"Kitchen\"", "done \"It shows results\"", "done \"It shows results\""],
            |s| if !lost { s.load_for = Duration::from_millis(1200); });
        // It is not loading anything: a link that does nothing is given up long before a slow site is.
        if *lost { assert!(took < Duration::from_secs(5) && told[1].contains("nothing new came"), "{took:?} {}", told[1]); }
        // It is still loading: the page gets more time than one that says nothing would.
        else { assert!(told[1].contains("Result 3"), "{}", told[1]); }
    });
}

const LATE: &str = "done \"The search was entered, but the shop is still showing the homepage\"";
#[test]
fn still_the_old_page_is_no_ending() {
    let late = LATE;
    // The page needs longer than this session waits for it: the ending is not taken, and then it is there.
    let (desk, _) = shop(Shop { slow: 1500, ..Default::default() });
    let reply: &'static str = Box::leak(format!("{FILL}click \"Go\"").into_boxed_str());
    let first = "done \"The first is 19\"";
    let (out, told, _) = play(desk, "look for a usb cable", vec![reply, late, first, first], |s| s.load_for = Duration::from_millis(900));
    assert!(told[1].contains("nothing new came") && !told[1].contains("Result 3"), "{}", told[1]);
    assert!(told[2].contains("not an end") && told[2].contains("Result 3"), "{}", told[2]);
    assert!(out.unwrap().message.starts_with("The first is 19"));
}
#[test]
fn still_the_old_page_is_no_answer() {
    let (late, first) = (LATE, "done \"The first is 19\"");
    let reply: &'static str = Box::leak(format!("{FILL}click \"Go\"").into_boxed_str());
    // A question is not answered by it either, unless it was about the page as it is.
    let (desk, _) = shop(Shop { slow: 1500, ..Default::default() });
    let (_, told, _) = play(desk, "what does a usb cable cost", vec![reply, late, first, first], |s| s.load_for = Duration::from_millis(900));
    assert!(told[2].contains("not an end") && told[2].contains("Result 3"), "{}", told[2]);
    let (desk, _) = shop(Shop::default());
    let (out, _, _) = play(desk, "is this still the old page", vec!["done \"Yes, still the old page of the shop, still on the homepage\""], |_| {});
    assert!(out.unwrap().message.starts_with("Yes"));
}
#[test]
fn a_page_that_never_comes_is_an_ending() {
    let late = LATE;
    let reply: &'static str = Box::leak(format!("{FILL}click \"Go\"").into_boxed_str());
    // It really never comes: said again without anything having worked, that is the end.
    let (desk, _) = shop(Shop { lost: true, ..Default::default() });
    let (out, told, took) = play(desk, "look for a usb cable", vec![reply, late, late, late], |s| s.load_for = Duration::from_millis(500));
    assert!(out.unwrap().message.contains("still showing the homepage") && took < Duration::from_secs(6), "{took:?}");
    assert_eq!(told.iter().filter(|p| p.contains("not an end")).count(), 1);
}

#[test]
fn return_after_the_search_button_is_pressed_only_when_it_is_needed() {
    // The button at least closes the suggestions, so it did something.
    let reply: &'static str = Box::leak(format!("{FILL}click \"Go\"\nkey enter").into_boxed_str());
    for (dead, log) in [(false, vec!["Go"]), (true, vec!["Go", "enter"])] {
        let (desk, state) = shop(Shop { slow: 300, dead, ..Default::default() });
        let (_, told, _) = play(desk, "look for a usb cable", vec![reply, "done \"The first is 19\""], |s| s.load_for = Duration::from_millis(1200));
        assert_eq!(state.borrow().log, log);
        assert_eq!(told[1].contains("already sent the search off"), !dead, "{}", told[1]);
        assert!(told[1].contains("Result 3"), "either way the results are next: {}", told[1]);
    }
}

#[test]
fn a_plan_for_the_next_page_waits_for_that_page() {
    // The search field is on the page before, too: writing there would be lost.
    let (desk, state) = shop(Shop { slow: 700, ..Default::default() });
    let (_, told, _) = play(desk, "look for a mug among the kitchen things", vec!["click \"Kitchen\"\nwait \"Search the shop\"\nfill \"Search the shop\" \"mug\"", "done \"Filled in mug\"", "done \"Filled in mug\""], |_| {});
    // Words in the field are no search yet: that is asked about once.
    assert!(told[2].contains("did not start the search"), "{told:?}");
    assert!(state.borrow().left.is_some() && state.borrow().text == "mug");
    assert!(told[1].contains("✓ Fill") && told[1].contains("Result 0") && !told[1].contains("Offer of the week"), "{}", told[1]);
}

/// A chat whose field sends on Return and empties itself. Nothing loads.
struct Chat(String, usize);
impl Desktop for Chat {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Team".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut field = Node::new("f", "textarea", "Note to myself", &self.0);
        (field.edit, field.focused) = (true, true);
        Ok(std::iter::once(field).chain((0..self.1 + 6).map(|i| Node::new(format!("m{i}"), "text", &format!("Line {i}"), ""))).collect())
    }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
        match op { Op::Fill(t) => self.0 = t.clone(), Op::Key(_) => { self.0.clear(); self.1 += 1; } _ => {} }
        Ok(())
    }
}

#[test]
fn return_that_a_field_takes_for_itself_costs_no_waiting() {
    let (_, told, took) = play(Chat(String::new(), 0), "write milk to myself", vec!["fill 1 \"milk\"\nkey enter", "done \"Written\""], |_| {});
    assert!(told[1].contains("Line 6"), "{}", told[1]);
    assert!(took < Duration::from_millis(2500), "{took:?}");
}

/// People to write to, found by their search field.
#[derive(Default)]
struct People { found: bool, names: Vec<&'static str>, asked: Rc<RefCell<Vec<String>>> }
impl Desktop for People {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Chat — Team".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut field = Node::new("q", "searchfield", "Search people", "");
        field.edit = true;
        let mut all = vec![field, Node::new("w", "text", "Welcome back", "")];
        if self.found { all.extend(self.names.iter().map(|n| { let mut n = Node::new(*n, "button", n, ""); n.click = true; n })); }
        Ok(all)
    }
    fn perform(&mut self, _: Option<usize>, op: &Op) -> Result<()> {
        self.asked.borrow_mut().push(format!("{op:?}"));
        self.found |= matches!(op, Op::Key(_));
        Ok(())
    }
}

#[test]
fn it_looks_before_it_asks() {
    let which = "ask \"I can’t tell which Sam to message. Please identify the intended Sam.\"";
    let real = "ask \"Do you mean Sam Lee or Sam Roy?\"";
    let people = || People { names: vec!["Sam Lee", "Sam Roy"], ..Default::default() };
    // As the first thing it does: sent back once to look, and then the question names both.
    let (out, told, _) = play(people(), "send hi to Sam", vec![which, "key enter", real], |_| {});
    assert!(told[1].contains("nothing has been tried") && told[2].contains("Sam Roy"), "{}", told[1]);
    assert_eq!(out.unwrap().message, "Do you mean Sam Lee or Sam Roy?");
    // Asked again without trying anything: it knows better.
    let (out, told, _) = play(people(), "send hi to Sam", vec![which, which], |_| {});
    assert!(out.unwrap().message.contains("identify") && told.len() == 2);
    // Whom to write to is never settled for the person, and two on screen need no second look.
    let (out, _, _) = play(People { found: true, ..people() }, "send hi to Sam", vec![real], |_| {});
    assert!(out.unwrap().message.contains("Sam Roy"));
}

#[test]
fn what_only_the_person_can_do_is_asked_at_once() {
    // Nothing here asks for a login or a code: that is only a guess of what may come, until something was tried.
    for (question, turns) in [("ask \"Please sign in, then tell me to go on.\"", 2), ("ask \"What is the one-time code?\"", 2), ("ask \"Should I place the order for 280?\"", 1), ("ask \"Should I send it to all 40 people?\"", 1)] {
        let (out, told, _) = play(People::default(), "get my order done and tell the team", vec![question; turns], |_| {});
        assert!(out.unwrap().ok && told.len() == turns, "{question}");
    }
}

#[test]
fn a_cart_that_was_heard_as_a_car_is_a_cart() {
    let search: &'static str = Box::leak(format!("{FILL}click \"Go\"").into_boxed_str());
    let found = "done \"Found a usb cable for 19\"";
    let hear = |s: &mut Session, said: &str, also: &[&str]| {
        s.user_request = said.into();
        s.hearings = also.iter().map(|h| h.to_string()).collect();
    };
    at_once(&[("find a usb cable and add it to my car", vec![]), ("find a usb cable and add it to my card", vec![]), ("find a usb cable and added to my guard", vec!["find a usb cable and add it to my cart"])], |(said, also)| {
        let (desk, state) = shop(Shop { slow: 200, ..Default::default() });
        let (out, told, _) = play(desk, said, vec![search, found, "click \"Add 0\"", "done \"Added it\""], |s| hear(s, said, also));
        assert!(told[2].contains("nothing has been put in the cart"), "{said}: {}", told[2]);
        assert!(out.unwrap().ok && state.borrow().cart == 1, "{said}: {:?}", state.borrow().log);
    });
    // A card that is one.
    let said = "find the launch card and add a comment to the card";
    let (desk, _) = shop(Shop { slow: 200, ..Default::default() });
    let (_, told, _) = play(desk, said, vec![search, "done \"Commented on the launch card\""], |s| hear(s, said, &[]));
    assert_eq!(told.len(), 2);
}

#[test]
fn a_note_of_ours_does_not_keep_a_finished_task_going() {
    // "Do only the rest" are our words, not a request to do all the rest of something.
    let (request, own) = ("write milk in the note\n(Already done: opened Notes. Do only the rest.)", "write milk in the note");
    let (out, told, _) = play(Notes::default(), request, vec!["fill 1 \"milk\"\ndone \"Wrote milk\""], |s| s.user_request = own.into());
    assert!(out.unwrap().message.starts_with("Wrote milk") && told.len() == 1);
    assert!(told[0].contains("Already done"), "the model still knows");
}

/// Finding something other than expected and leaving it is not what was asked for.
#[test]
fn leaving_it_as_it_is_is_no_result() {
    use crate::agent::guard::untouched;
    let (left, first) = ("Your list has oat milk, not soy milk. I left it unchanged.", "done \"Your list has oat milk, not soy milk. I left it unchanged.\"");
    let (out, told, _) = play(Notes::default(), "take the milk off the list", vec![first, "fill 1 \"\"\ndone \"Removed the milk\""], |_| {});
    assert!(out.unwrap().message.starts_with("Removed the milk") && told.len() == 2 && told[1].contains("by your own words"), "{told:?}");
    assert!(untouched(left, "take the milk off the list"));
    for (text, request) in [("Removed the milk; the rest is unchanged.", "take the milk off the list"), ("Dark mode is on already, so I left it as it is.", "turn on dark mode"),
        ("The price is unchanged.", "what does the pen cost now?"), ("The date is unchanged.", "rename the file but keep the date")] {
        assert!(!untouched(text, request), "{text}");
    }
}

#[test]
fn what_the_person_said_to_leave_is_not_left_undone() {
    use crate::agent::guard::{undone, unheld};
    let kept = |text: &str, request: &str| !undone(&unheld(text, request));
    for (text, request) in [
        ("\"testing one two\" is in the message box, not sent.", "write testing one two in my own chat but do not send it"),
        ("Written in the box and I haven't sent it.", "write hi to Ana, don’t send it yet"),
        ("Drafted the reply without sending it.", "draft a reply to the last mail"),
        ("The cable is in the cart; the order was not placed.", "put a cable in the cart and stop before you place the order"),
        ("Wrote milk (not saved).", "write milk in the note without saving"),
        // What it quotes is no word of its own.
        ("Sent \"I have not eaten yet\" to Ana.", "tell Ana I have not eaten yet"),
        // Nobody asked for that: it is no part of the request, and is not done unasked.
        ("The picture is rotated once and flipped. The changes are visible in Studio; I haven’t exported it. 😊", "rotate the picture once and flip it"),
        ("Fixed the bug in sum.js. I haven't committed or pushed it.", "fix the bug in sum.js"), ("The poem is written. I have not shared it.", "write a poem about the sea"),
    ] { assert!(kept(text, request), "{text}"); }
    for (text, request) in [
        ("Drafted the message, not sent.", "send hi to Ana"),
        ("Drafted the message, not sent.", "write hi to Ana"),
        // Forbidden for one, wanted for the other.
        ("The message was not sent.", "send hi to Ana but don't send it to Bob"),
        ("Drafted the reply. It was not sent.", "draft a reply and send it"),
        ("Written, not sent. The second one still needs to be written.", "write to Ana and to Bob but do not send them"),
        ("The 5\" screen was not added.", "add the 5\" screen to my cart"),
        ("The file was not saved.", "write hi and save the file, but do not close it"),
        ("Rotated. I haven’t exported it.", "rotate the picture and export it"), ("I haven't exported it yet.", "turn this page into a pdf"), ("The due date is set, but not saved.", "set the due date to Monday"),
        ("It is fixed. I haven't pushed it.", "fix it and push"), ("I haven't flipped it, nor exported it.", "rotate it and flip it"),
    ] { assert!(!kept(text, request), "{text}"); }
    // In a task: it ends there, without another turn.
    let request = "write milk in the note but do not save it";
    let (out, told, _) = play(Notes::default(), request, vec!["fill 1 \"milk\"\ndone \"Wrote milk, not saved\""], |s| s.user_request = request.into());
    assert!(out.unwrap().message.starts_with("Wrote milk") && told.len() == 1);
}

/// A site whose link leads to another page: what is on screen this many ms after the press. Each look takes as long as one at a full shop page does. Some browsers tell for how
/// long they are loading.
struct Pages { at: fn(u64) -> Vec<Node>, loads: Option<u64>, pressed: Rc<std::cell::Cell<Option<Instant>>> }
impl Desktop for Pages {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Firefox — Shop".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        std::thread::sleep(Duration::from_millis(45));
        Ok((self.at)(self.pressed.get().map_or(0, |t| t.elapsed().as_millis() as u64)))
    }
    fn truncation(&self) -> Truncation {
        Truncation { loading: self.loads.map(|until| self.pressed.get().is_some_and(|t| t.elapsed().as_millis() < until as u128)), ..Default::default() }
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { self.pressed.set(Some(Instant::now())); Ok(()) }
}
/// The same 40 links on every page, on elements of its own, and what else is on it.
fn site(own: &str, address: &str, rows: impl IntoIterator<Item = String>) -> Vec<Node> {
    let mut bar = Node::new("bar", "textfield", "Address", address);
    (bar.toolbar, bar.edit) = (true, true);
    std::iter::once(bar).chain((0..40).map(|i| { let mut n = Node::new(format!("{own}{i}"), "link", &format!("Menu {i}"), ""); n.click = true; n }))
        .chain(rows.into_iter().enumerate().map(|(i, t)| Node::new(format!("{own}r{i}"), "text", &t, ""))).collect()
}
fn offers() -> impl Iterator<Item = String> { (0..30).map(|i| format!("Offer {i}")) }
/// This many results, three rows each.
fn results(n: u64) -> impl Iterator<Item = String> { (0..n * 3).map(|i| format!("Result {} {}", i / 3, ["name", "price", "rating"][i as usize % 3])) }
/// A sale that ends in so many tenths of a second, and pictures that take turns.
fn moving(t: u64) -> impl Iterator<Item = String> { [format!("Ends in {:05}", 90_000 - t / 100)].into_iter().chain((0..4).map(move |i| format!("Picture {}", t / 250 * 4 + i))) }

/// The next page comes after a second and differs in five rows, and a moment later in two more. On
/// the one before, the pictures changed once.
fn alike(t: u64, turned: u64) -> Vec<Node> {
    let row = move |i: usize| if t >= 1000 && i < 5 { format!("Pen {i}") } else if t >= 1150 && i < 7 { format!("Late {}", i - 5) } else { format!("Offer {i}") };
    site("a", if t < 1000 { "shop.example" } else { "shop.example/pens" }, (0..30).map(row).chain(moving(if t < turned { 0 } else { 250 })))
}

#[test]
fn a_page_is_used_as_soon_as_it_is_there() {
    // When the page is there, what the model has to be shown of it, and for how long the browser says
    // that it is loading. Then what is on screen so many ms after the press.
    type Case = (&'static str, u64, &'static str, Option<u64>, fn(u64) -> Vec<Node>);
    let cases: [Case; 12] = [
        ("steady", 800, "Result 9 rating", None, |t| if t < 800 { site("a", "shop.example", offers()) } else { site("b", "shop.example/pens", results(10)) }),
        ("a timer and moving pictures", 800, "Result 9 rating", None, |t| if t < 800 { site("a", "shop.example", offers().chain(moving(t))) } else { site("b", "shop.example/pens", results(10).chain(moving(t))) }),
        ("fills in one by one", 1760, "Result 9 rating", None, |t| if t < 800 { site("a", "shop.example", offers()) } else { site("b", "shop.example/pens", results((2 + (t - 800) / 120).min(10))) }),
        ("fills in late, beside a timer", 1050, "Result 9 rating", None, |t| if t < 800 { site("a", "shop.example", offers().chain(moving(t))) } else { site("b", "shop.example/pens", moving(t).chain(results(if t < 1050 { 3 } else { 10 }))) }),
        ("an address before its results", 1300, "Result 9 rating", None, |t| if t < 300 { site("a", "shop.example", offers()) } else { site("a", "shop.example/pens", if t < 1300 { [vec!["Loading".to_string()], moving(t).collect()].concat() } else { results(10).chain(moving(t)).collect() }) }),
        ("a panel that opens on the page", 300, "Size 5", None, |t| site("a", "shop.example", offers().chain((0..if t < 300 { 0 } else { 6 }).map(|i| format!("Size {i}"))))),
        ("a slow site behind moving pictures", 2500, "Result 9 rating", Some(3500), |t| if t < 2500 { site("a", "shop.example", offers().chain(moving(t))) } else { site("b", "shop.example/pens", results(10).chain(moving(t))) }),
        // Where it may be the page from before, or never comes to rest, it takes longer.
        ("a picture that changes before the page comes", 1100, "Result 9 rating", None, |t| if t < 1100 { site("a", "shop.example", offers().chain(moving(if t < 250 { 0 } else { 250 }))) } else { site("b", "shop.example/pens", results(10)) }),
        ("a page much like the one before", 1150, "Late 1", None, |t| alike(t, 300)),
        ("the same, soon after a picture changed", 1150, "Late 1", None, |t| alike(t, 800)),
        ("almost the same page", 800, "Total 80", None, |t| site("a", "shop.example/cart", (0..10).map(|i| format!("Item {i}")).chain([format!("Total {}", if t < 800 { 90 } else { 80 })]))),
        ("never still", 800, "Result 9 rating", None, |t| if t < 800 { site("a", "shop.example", offers()) } else { site("b", "shop.example/pens", results(10).chain((0..20).map(|i| format!("Trade {}", t * 20 + i)))) }),
    ];
    let within = |name: &str| match name { "almost the same page" => 1500, "never still" => 2200, _ => 800 };
    let took: Vec<_> = cases.map(|(name, there, shows, loads, at)| std::thread::spawn(move || {
        let pressed = Rc::new(std::cell::Cell::new(None));
        let done = "done \"Pens\"";
        let (_, told, _) = play(Pages { at, loads, pressed: pressed.clone() }, "what is on the pens page", vec!["click \"Menu 3\"", done, done, done], |_| {});
        (name, (pressed.get().unwrap().elapsed().as_millis() as u64).saturating_sub(there), told[1].contains(shows))
    })).into_iter().map(|t| t.join().unwrap()).collect();
    for (name, late, shown) in &took { eprintln!("{late:5} ms after it is there {} {name}", if *shown { "all there" } else { "NOT THERE" }); }
    for (name, late, shown) in took { assert!(shown && late < within(name), "{name}: {late} ms after it is there, shown: {shown}"); }
}

#[test]
fn results_are_known_by_their_title_when_the_bar_shows_the_words() {
    struct Bar(&'static str, &'static str);
    impl Desktop for Bar {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { format!("Firefox — {}", self.0) }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> {
            let mut bar = Node::new("bar", "textfield", "Address", self.1);
            (bar.toolbar, bar.edit) = (true, true);
            Ok(vec![bar, Node::new("t", "text", "Some page", "")])
        }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    }
    let google = |title, bar| { let mut s = Session::new(Box::new(Bar(title, bar)), true); s.observe(None, &Allow).unwrap(); s.on_site("google.com") };
    assert!(google("height of k2 - Google Search", "height of k2") && google("Height of K2 - Google Search", "www.google.com/search?q=height"));
    for (title, bar) in [("height of k2 - Google Search", "other.example/x"), ("other.example - Google Search", "other.example"), ("Shop", "height of k2"), (" - Google Search", "")] { assert!(!google(title, bar), "{title}, {bar}"); }
}

/// A launcher whose button starts another program, which then comes to the front.
struct Launcher { at: &'static str, up: Option<(&'static str, bool)>, opened: Rc<RefCell<Vec<String>>> }
impl Desktop for Launcher {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { self.at.into() }
    fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
    fn open(&mut self, name: &str) -> Result<()> {
        self.opened.borrow_mut().push(name.into());
        self.at = "Easel";
        self.up = None;
        Ok(())
    }
    fn came_up(&self, _: std::time::SystemTime) -> Option<(String, bool)> { self.up.map(|(n, new)| (n.into(), new)) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut b = Node::new(self.at, "button", if self.at == "Easel" { "New picture" } else { "Start Easel" }, "");
        b.click = true;
        Ok(std::iter::once(b).chain((0..6).map(|i| Node::new(format!("{}{i}", self.at), "text", &format!("{} line {i}", self.at), ""))).collect())
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
}

#[test]
fn a_program_that_a_step_started_is_gone_on_in() {
    let start = |new| {
        let opened = Rc::new(RefCell::new(vec![]));
        let desk = Launcher { at: "Launcher", up: Some(("Easel 2.1", new)), opened: opened.clone() };
        let (_, told, _) = play(desk, "start Easel from the launcher", vec!["click \"Start Easel\"", "wait 1", "done \"Easel is open\"", "done \"Easel is open\""], |_| {});
        let n = opened.borrow().clone();
        (told, n)
    };
    let (told, opened) = start(true);
    assert!(told[1].contains("Easel 2.1 came to the front, so go on there") && told[1].contains("New picture") && !told[1].contains("Launcher line"), "{}", told[1]);
    assert_eq!(opened, ["Easel 2.1"]);
    // One that was open before may be the person's own doing: told once, and no more.
    let (told, opened) = start(false);
    assert!(told[1].contains("To work in it: open \"Easel 2.1\"") && told[1..].iter().filter(|t| t.contains("came to the front")).count() == 1, "{}", told[1]);
    assert!(opened.is_empty());
}

/// Its first reply ends in the middle of a line, as when the provider breaks off.
struct Breaks { replies: Vec<(&'static str, bool)>, prompts: Rc<RefCell<Vec<String>>> }
impl crate::providers::Model for Breaks {
    fn label(&self) -> String { "breaks".into() }
    fn fresh(&mut self) -> Result<bool> { Ok(true) }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.prompts.borrow_mut().push(user.into());
        let (reply, broken) = self.replies.remove(0);
        on_text(reply);
        if !broken { return Ok(reply.into()); }
        crate::providers::failure::record(Some(crate::providers::failure::Failure { network: true, retry_after: Some(0), ..Default::default() }));
        Err("The AI provider stopped in the middle of its answer. Try again.".into())
    }
}

#[test]
fn a_reply_that_breaks_off_is_gone_on_from() {
    let request = "look for a usb cable";
    let run = |replies: Vec<(&'static str, bool)>| {
        let (desk, state) = shop(Shop::default());
        let prompts = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(desk), true);
        let out = crate::agent::run(&mut s, &Allow, request, &mut Breaks { replies, prompts: prompts.clone() });
        let (told, log) = (prompts.borrow().clone(), state.borrow().log.clone());
        (out, told, log)
    };
    // After its first line: that one stands, and the half one is not run.
    let (out, told, log) = run(vec![("fill \"Search the shop\" \"usb cable\"\nclick \"Go", true), ("key enter\n", false), ("done \"The first is 19\"\n", false)]);
    assert!(out.unwrap().message.starts_with("The first is 19") && log == ["enter"], "{log:?}");
    assert!(told[1].contains("broke off on the way") && told[1].contains(request) && told[1].contains("✓") && told[1].contains("Search the shop"), "{}", told[1]);
    // Before any line: it is asked again, with nothing said about it.
    let (out, told, _) = run(vec![("fill \"Sea", true), ("fill \"Search the shop\" \"usb cable\"\nkey enter\n", false), ("done \"The first is 19\"\n", false)]);
    assert!(out.is_ok() && told[0] == told[1], "{told:?}");
    // It does not go on like that for ever.
    let (out, told, _) = run((0..8).map(|_| ("fill \"Search the shop\" \"usb cable\"\n", true)).collect());
    assert!(out.is_err() && told.len() == 4, "{}", told.len());
}
