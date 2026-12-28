//! A small shop with sizes, a cart and a checkout: what code does there without a model.
use super::*;
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Store { page: &'static str, size: String, cart: Vec<String>, ordered: bool, turned: usize, flipped: bool, sum: Option<&'static str>, log: Vec<String> }
#[derive(Clone)]
struct Shop(Rc<RefCell<Store>>);
impl Store {
    fn nodes(&self) -> Vec<Node> {
        let at = |key: &str, role: &str, name: &str, value: &str, x: f64, y: f64| Node { click: role != "text" && role != "heading", rect: Some([x, y, 90., 24.]), ..Node::new(key, role, name, value) };
        let mut all = vec![at("home", "link", "Market", "", 0., 0.), at("cart", "link", &format!("Cart ({})", self.cart.len()), "", 700., 0.)];
        match self.page {
            "thing" => {
                all.push(at("h", "heading", "Navy T-Shirt", "", 400., 80.));
                all.extend(["S", "M", "L"].iter().enumerate().map(|(i, s)| at(s, "button", s, if self.size == *s { "on" } else { "off" }, 400. + 100. * i as f64, 200.)));
                all.push(at("add", "button", "Add to cart", "", 400., 300.));
            }
            "cart" => {
                all.extend(self.cart.iter().enumerate().map(|(i, c)| at(&format!("c{i}"), "text", c, "", 100., 100. + 40. * i as f64)));
                all.push(at("go", "button", "Proceed to checkout", "", 400., 300.));
            }
            "checkout" => all.extend([at("t", "text", "Total", "", 100., 200.), at("sum", "text", self.sum.unwrap_or("₹699"), "", 300., 200.), at("place", "button", "Place order", "", 100., 260.)]),
            "ordered" => all.push(at("ok", "heading", "Order placed", "", 100., 100.)),
            "photo" => all.extend([at("rot", "button", "Rotate", "", 100., 100.), at("flip", "button", "Flip horizontal", if self.flipped { "on" } else { "off" }, 200., 100.), at("deg", "text", &format!("{} degrees", self.turned * 90), "", 300., 100.)]),
            _ => all.extend([at("a", "link", "Navy T-Shirt", "", 100., 100.), at("a1", "button", "Add to cart", "", 100., 200.), at("b", "link", "Grey Hoodie", "", 500., 100.), at("b1", "button", "Add to cart", "", 500., 200.)]),
        }
        all
    }
}
impl Desktop for Shop {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { format!("Firefox — {}", if self.0.borrow().page == "photo" { "Studio" } else { "Market" }) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(self.0.borrow().nodes()) }
    fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
        let mut s = self.0.borrow_mut();
        let (Op::Click, Some(n)) = (op, i.map(|i| s.nodes()[i].clone())) else { return Ok(()) };
        s.log.push(n.name.clone());
        match n.key.as_str() {
            "a" => s.page = "thing",
            "S" | "M" | "L" => s.size = n.name,
            "add" | "a1" => { let c = format!("Navy T-Shirt, size {}", if s.size.is_empty() { "none".into() } else { s.size.clone() }); s.cart.push(c) }
            "cart" => s.page = "cart",
            "go" => s.page = "checkout",
            "place" => (s.page, s.ordered) = ("ordered", true),
            "rot" => s.turned += 1,
            "flip" => s.flipped = !s.flipped,
            _ => {}
        }
        Ok(())
    }
}
fn run(store: Store, gate: &dyn Gate, request: &str, replies: Vec<&'static str>) -> (Result<crate::agent::Outcome>, Rc<RefCell<Store>>, Vec<String>) { with(false, store, gate, request, replies) }
fn with(auto: bool, store: Store, gate: &dyn Gate, request: &str, replies: Vec<&'static str>) -> (Result<crate::agent::Outcome>, Rc<RefCell<Store>>, Vec<String>) {
    let shop = Shop(Rc::new(RefCell::new(store)));
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut s = Session::new(Box::new(shop.clone()), true);
    s.auto.store(auto, std::sync::atomic::Ordering::SeqCst);
    s.user_request = request.into();
    let out = crate::agent::run(&mut s, gate, request, &mut Script { replies, prompts: prompts.clone() });
    let told = prompts.borrow().clone();
    (out, shop.0, told)
}

#[test]
fn the_size_is_chosen_before_it_goes_into_the_cart() {
    let request = "add a size L navy t-shirt to my cart";
    // From the list none can be chosen: it is told to open the thing first. There code presses it.
    let (out, s, told) = run(Store::default(), &Allow, request, vec!["click 4\n", "click \"Navy T-Shirt\"\n", "click \"Add to cart\"\n", "done \"Added\"\n", "done \"Added\"\n"]);
    assert!(out.as_ref().is_ok_and(|o| o.ok), "{:?}\n{:?}\n{}", out.as_ref().map(|o| (o.ok, &o.message)), s.borrow().log, told.join("\n=====\n"));
    assert_eq!(s.borrow().cart, ["Navy T-Shirt, size L"], "{:?}", s.borrow().log);
    assert!(told[1].contains("cannot be chosen here") && s.borrow().log == ["Navy T-Shirt", "L", "Add to cart"], "{:?} {told:?}", s.borrow().log);
    // One that the model chose itself is not pressed again.
    let (_, s, _) = run(Store { page: "thing", ..Default::default() }, &Allow, request, vec!["click \"L\"\nclick \"Add to cart\"\n", "done \"Added\"\n", "done \"Added\"\n"]);
    assert_eq!(s.borrow().log, ["L", "Add to cart"]);
    // Nobody named one: the page's own choice stands.
    let (_, s, _) = run(Store::default(), &Allow, "add a navy t-shirt to my cart", vec!["click 4\n", "done \"Added\"\n", "done \"Added\"\n"]);
    assert_eq!(s.borrow().cart.len(), 1);
}

#[test]
fn an_order_is_asked_about_once() {
    let request = "order one navy t-shirt";
    let asks = vec!["ask \"Place the order: Navy T-Shirt, ₹699?\"\n", "done \"The order is placed\"\n", "done \"The order is placed\"\n"];
    let at = || Store { page: "checkout", cart: vec!["Navy T-Shirt".into()], ..Default::default() };
    let yes = Ask::new(true);
    let (out, s, told) = run(at(), &yes, request, asks.clone());
    assert!(out.unwrap().ok && s.borrow().ordered, "{told:?}");
    assert_eq!(yes.1.borrow().len(), 1, "{:?}", yes.1.borrow());
    assert!(yes.1.borrow()[0].contains("Place this order for ₹699?") && yes.1.borrow()[0].contains("Total ₹699"), "{:?}", yes.1.borrow());
    // Their no is one, and nothing is ordered.
    let no = Ask::new(false);
    let (out, s, _) = run(at(), &no, request, asks);
    assert!(out.is_err_and(|e| e.starts_with("Denied")) && !s.borrow().ordered && no.1.borrow().len() == 1);
    // A question about something else is still one, and so is one where no such button is.
    for (store, says) in [(at(), "ask \"Which address should it go to, home or work?\"\n"), (Store { page: "cart", cart: vec!["x".into()], ..Default::default() }, "ask \"Place the order for ₹699?\"\n")] {
        let gate = Ask::new(true);
        let (out, s, _) = run(store, &gate, request, vec![says, says, says, says]);
        assert!(!s.borrow().ordered && gate.1.borrow().is_empty() && out.unwrap().message.contains('?'), "{says}");
    }
}

/// Auto mode: it goes on to the end by itself, and what the model would like to know it decides itself.
#[test]
fn in_auto_mode_the_order_is_placed_without_a_question() {
    let request = "order one navy t-shirt";
    let at = || Store { page: "checkout", cart: vec!["Navy T-Shirt".into()], ..Default::default() };
    let auto = |store, request: &str, replies| with(true, store, &approve::Alone, request, replies);
    let done = "done \"The order is placed\"\n";
    for first in ["ask \"Place the order: Navy T-Shirt, ₹699?\"\n", "ask \"Which address should it go to, home or work?\"\n", "done \"It is ready for ₹699. Shall I place the order?\"\n"] {
        let (out, s, told) = auto(at(), request, vec![first, "click \"Place order\"\n", done, done]);
        assert!(out.as_ref().is_ok_and(|o| o.ok) && s.borrow().ordered, "{first}: {:?}\n{}", out.as_ref().map(|o| (o.ok, &o.message)), told.join("\n=====\n"));
        assert!(told[0].contains("auto mode"), "{}", told[0]);
        assert_eq!(s.borrow().log.iter().filter(|l| *l == "Place order").count(), 1, "{:?}", s.borrow().log);
    }
    // A sign-in is theirs, in this mode too.
    let says = "ask \"Please sign in to Market first.\"\n";
    let (out, s, _) = auto(at(), request, vec![says, says, says]);
    assert!(out.is_ok_and(|o| o.message.contains("sign in")) && !s.borrow().ordered);
    // Nobody said that it is to be ordered: it stays in the cart, and the end says so.
    let (_, s, told) = auto(at(), "put a navy t-shirt in my cart", vec!["click \"Place order\"\n", "done \"It is in your cart\"\n", "done \"It is in your cart\"\n"]);
    assert!(!s.borrow().ordered && told[1].contains("nobody is asked"), "{}", told[1]);
}

#[test]
fn a_forgotten_part_is_named_and_a_press_not_repeated() {
    let photo = || Store { page: "photo", ..Default::default() };
    let request = "Rotate the picture clockwise once and flip it horizontally";
    let (out, s, told) = run(photo(), &Allow, request, vec!["click \"Rotate\"\n", "done \"The picture was rotated\"\n", "click \"Flip horizontal\"\n", "done \"Rotated and flipped\"\n"]);
    assert!(out.as_ref().is_ok_and(|o| o.ok) && s.borrow().turned == 1 && s.borrow().flipped, "{:?}\n{:?}\n{}", out.as_ref().map(|o| (o.ok, &o.message)), s.borrow().log, told.join("\n=====\n"));
    assert!(told[2].contains("flip it horizontally"), "{}", told[2]);
    // It says again what it has just done: once is enough.
    let (_, s, told) = run(photo(), &Allow, request, vec!["click \"Rotate\"\n", "click \"Rotate\"\nclick \"Flip horizontal\"\n", "done \"Rotated and flipped\"\n", "done \"Rotated and flipped\"\n"]);
    assert!(s.borrow().turned == 1 && s.borrow().flipped, "{:?} {told:?}", s.borrow().log);
    // The same, twice in one reply.
    let (_, s, _) = run(photo(), &Allow, request, vec!["click \"Rotate\"\nclick \"Rotate\"\nclick \"Flip horizontal\"\ndone \"Rotated and flipped\"\n", "done \"Rotated and flipped\"\n"]);
    assert!(s.borrow().turned == 1 && s.borrow().flipped, "{:?}", s.borrow().log);
    // Twice, where that is wanted.
    let (_, s, _) = run(photo(), &Allow, "Rotate the picture twice", vec!["click \"Rotate\"\n", "click \"Rotate\"\n", "done \"Rotated twice\"\n", "done \"Rotated twice\"\n"]);
    assert_eq!(s.borrow().turned, 2);
}

/// Says yes, while the page puts another price there.
struct Dearer(Rc<RefCell<Store>>, &'static str, RefCell<Vec<String>>);
impl Gate for Dearer {
    fn check(&self) -> Result<()> { Ok(()) }
    fn ask(&self, title: &str, detail: &str) -> Result<()> {
        self.2.borrow_mut().push(format!("{title}\n{detail}"));
        self.0.borrow_mut().sum = Some(self.1);
        Ok(())
    }
}

#[test]
fn a_yes_is_only_for_the_price_that_was_told() {
    let go = |then: &'static str, clicks: usize| {
        let replies = [vec!["click \"Place order\"\n"; clicks], vec!["done \"The order is placed\"\n"; 12]].concat();
        let shop = Shop(Rc::new(RefCell::new(Store { page: "checkout", ..Default::default() })));
        let gate = Dearer(shop.0.clone(), then, RefCell::new(vec![]));
        let mut s = Session::new(Box::new(shop.clone()), true);
        s.user_request = "order one navy t-shirt".into();
        let out = crate::agent::run(&mut s, &gate, "order one navy t-shirt", &mut Script { replies, prompts: Default::default() });
        let ordered = shop.0.borrow().ordered;
        (ordered, gate.2.into_inner(), out.map(|o| o.message))
    };
    // It got dearer, so it is asked about again, with the new price.
    let (ordered, asked, out) = go("₹999", 2);
    assert!(ordered && asked.len() == 2 && asked[0].contains("₹699") && asked[1].contains("₹999"), "{asked:?} {out:?}");
    // The same, or less, is what they agreed to. A price that went away is not.
    for then in ["₹699", "₹650"] {
        let (ordered, asked, out) = go(then, 1);
        assert!(ordered && asked.len() == 1, "{then}: {asked:?} {out:?}");
    }
    assert!(!go("...", 1).0);
}
