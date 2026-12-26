//! What is in the cart already, through the whole route of a command: opened by code, and one
//! thing taken out by code where there is no doubt which. On a made-up shop, with a stand-in for
//! the model that only writes down what it was asked.
use super::{shortcuts::{at_once, StandIn}, *};
use crate::cli::run::route;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Shop {
    /// The app in front, and whether its page is the cart.
    app: &'static str,
    cart: bool,
    things: Vec<&'static str>,
    /// The buttons in the cart only say "Delete", and not what.
    mute: bool,
    /// The page is scrolled down: its head is out of view.
    down: bool,
    /// It has no cart at all.
    none: bool,
    /// Before the real way to the cart it has one far beside the page, for screen readers only.
    hidden: bool,
    /// The app does not scroll to a control by itself.
    stiff: bool,
    /// It wants the person to sign in before it shows the cart, and whether that is in front.
    guest: bool,
    door: bool,
    /// The cart opens at the side of the page.
    side: bool,
    /// The page that tells about what has just gone in, which calls itself the cart.
    added: bool,
    /// Each thing has a bin beside the word, and both say the same.
    twice: bool,
    /// It asks once more before anything goes.
    asks: bool,
    asking: bool,
    /// While it asks, the question hides all the rest of the page.
    modal: bool,
    /// This one was put aside for later: it is listed below the cart, with a button like the others.
    saved: Option<&'static str>,
    /// More things are further down in the cart than anyone looks.
    deep: bool,
    /// The system tells which box on the page each thing is in.
    boxed: bool,
    /// Its buttons are drawn as plain words.
    drawn: bool,
    /// The cart answers with an error page this many times.
    broken: usize,
    log: Vec<String>,
}
impl Shop {
    fn all(&self) -> Vec<Node> {
        let mut out: Vec<Node> = vec![];
        let mut put = |role: &str, name: &str, value: &str| {
            let mut n = Node::new(format!("{}{}{role}{name}", self.cart, if self.door { "door" } else { "" }), role, name, value);
            (n.click, n.edit, n.toolbar) = (matches!(role, "button" | "link"), role == "textfield", name == "Address");
            n.rect = Some([20., 40. * out.len() as f64 + 60., 200., 24.]);
            out.push(n);
        };
        if self.app != "Firefox" { put("text", "Some file", ""); return out; }
        put("textfield", "Address", if self.door && !self.side { "shop.example/signin" } else if self.added { "shop.example/cart/smart-wagon?newItems=1" } else if self.cart && !self.side { "shop.example/gp/cart/view.html/ref=nav_cart" } else { "shop.example/s?k=pen" });
        if self.asking && self.modal { put("text", "Take it out?", ""); put("button", "Yes", ""); return out; }
        // The way to the cart stands at the top of this page as well.
        if self.door { put("link", &format!("{} items in cart", self.things.len()), ""); for t in ["Sign in to see your cart", "Mobile number or email", "Continue", "New here?", "Help"] { put("text", t, ""); } return out; }
        if self.cart && self.broken > 0 {
            for t in ["Something went wrong!", "Please try again later.", "Retry"] { put("text", t, ""); }
            // The same page drawn once more is made of new elements.
            for n in out.iter_mut().skip(1) { n.key += &self.broken.to_string(); }
            return out;
        }
        if self.hidden { put("link", "Shopping cart", ""); }
        if !self.none { put("link", &format!("{} items in cart", self.things.len()), ""); }
        if self.asking { put("text", "Take it out?", ""); put("button", "Yes", ""); }
        if self.cart {
            for t in &self.things {
                put("link", t, "");
                if self.mute { put("text", "₹72", ""); }
                put(if self.drawn { "text" } else { "button" }, &if self.mute { "Remove".into() } else { format!("Delete {t}") }, "");
                if self.twice { put("link", &format!("Delete {t}"), ""); }
                put("button", &format!("Save {t} for later"), "");
            }
            put("text", &format!("Subtotal ({} items)", self.things.len()), "");
            if let Some(t) = self.saved { put("heading", "Saved for later (1 item)", ""); put("link", t, ""); put("button", &format!("Delete {t}"), ""); }
        } else {
            for i in 0..8 { put("link", &format!("Blue Pen number {i}"), ""); put("button", "Add to cart", ""); }
        }
        // A button that only says "Remove" is known by where it stands.
        for i in 2..out.len() { if out[i].name == "Remove" { out[i].key = format!("remove {}", out[i - 2].name); } }
        out
    }
    fn press(&mut self, n: &Node, how: &str) {
        self.log.push(format!("{how} {}", if n.name == "Remove" { &n.key } else { &n.name }));
        if n.name.ends_with("in cart") { (self.cart, self.door, self.down, self.added) = (!self.guest, self.guest, false, false); }
        if n.name == "Retry" { self.broken -= 1; }
        if let Some(what) = n.name.strip_prefix("Delete ").or(n.key.strip_prefix("remove ")) {
            if self.asks { self.asking = true; } else { self.things.retain(|t| *t != what); }
        }
    }
}
struct Front(Rc<RefCell<Shop>>);
impl Desktop for Front {
    fn default_browser(&self) -> Option<String> { Some("Firefox".into()) }
    fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
    fn attach(&mut self, app: Option<&str>) -> Result<()> {
        if app.is_some_and(|a| a != self.0.borrow().app) { return Err("Not open".into()); }
        Ok(())
    }
    fn app(&self) -> String { let s = self.0.borrow(); format!("{} — {}", s.app, if s.added { "Shopping Cart" } else if s.cart { "Shop" } else { "pen : Shop" }) }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn open_url(&mut self, url: &str, _: Option<&str>) -> Result<()> {
        let mut s = self.0.borrow_mut();
        s.log.push(format!("site {}", url.trim_start_matches("https://").trim_end_matches('/')));
        s.app = "Firefox";
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        let s = self.0.borrow();
        Ok(s.all().into_iter().filter(|n| n.name != "Shopping cart" && (!s.down || !n.name.ends_with("in cart"))).collect())
    }
    fn truncation(&self) -> Truncation { Truncation { above: usize::from(self.0.borrow().down), ..Default::default() } }
    fn every(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> {
        let s = self.0.borrow();
        let mut hits = s.all();
        hits.retain(|n| want(n));
        hits.truncate(most);
        Ok((hits, !s.deep))
    }
    fn bring(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        let mut s = self.0.borrow_mut();
        let Some(hit) = s.all().into_iter().filter(|n| want(n)).nth(nth) else { return Ok(None) };
        s.down &= s.stiff || hit.name == "Shopping cart";
        Ok(Some(!s.stiff))
    }
    fn boxes(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> {
        let s = self.0.borrow();
        if !s.boxed { return Ok(None); }
        let mut card = 0;
        Ok(Some(s.all().into_iter().map(|n| {
            // Each thing begins a new box, and the sum stands in none of them.
            if s.things.contains(&n.name.as_str()) || n.name.starts_with("Subtotal") { card += 1; }
            (n, if card == 0 || card > s.things.len() { vec![1] } else { vec![1, 1 + card] })
        }).collect()))
    }
    fn click_at(&mut self, _: f64, y: f64, _: bool) -> Result<()> {
        let n = self.read()?.into_iter().find(|n| n.rect.is_some_and(|r| (r[1]..r[1] + r[3]).contains(&y))).ok_or("Nothing there")?;
        self.0.borrow_mut().press(&n, "click");
        Ok(())
    }
    fn perform(&mut self, at: Option<usize>, op: &Op) -> Result<()> {
        if matches!(op, Op::Scroll(..0)) { self.0.borrow_mut().down = false; return Ok(()); }
        let n = at.map(|i| self.read().unwrap().swap_remove(i)).unwrap_or_default();
        self.0.borrow_mut().press(&n, if matches!(op, Op::Click) { "click" } else { "other" });
        Ok(())
    }
}
/// Nothing here is worth a question.
struct NeverAsked;
impl Gate for NeverAsked {
    fn check(&self) -> Result<()> { Ok(()) }
    fn ask(&self, title: &str, detail: &str) -> Result<()> { panic!("asked: {title} {detail}") }
}

/// What was done, how it ended, and what the model was asked.
fn say(shop: Shop, text: &str) -> (String, String, Option<String>) {
    let state = Rc::new(RefCell::new(shop));
    let mut session = Session::new(Box::new(Front(state.clone())), false);
    let asked = Arc::new(Mutex::new(vec![]));
    let model = StandIn(asked.clone());
    let warm = std::thread::spawn(move || Ok(Box::new(model) as Box<dyn crate::providers::Model + Send>));
    let _ = session.attach(None, &NeverAsked);
    let out = route(&mut session, &NeverAsked, text, Some(warm), "stand-in", &[], None, false).unwrap();
    let asked = asked.lock().unwrap().first().map(|p: &String| p.split("\n\nNow: ").next().unwrap().split_once("Request: ").unwrap().1.to_string());
    let did = state.borrow().log.join(", ");
    (did, out.message, asked)
}
fn full() -> Shop { Shop { app: "Firefox", things: vec!["Linc Blue Pen", "Steel Water Bottle"], down: true, ..Default::default() } }
fn bare(drawn: bool) -> Shop { Shop { mute: true, boxed: true, drawn, ..full() } }

#[test]
fn what_is_in_the_cart_needs_no_model_where_it_is_certain() {
    let cart = "click 2 items in cart";
    let there = || Shop { cart: true, down: false, ..full() };
    at_once(&[
        // One thing out: the way there may be scrolled out of view, or the cart may be open already.
        (full(), "take the blue pen out of my cart", format!("{cart}, click Delete Linc Blue Pen"), "Took “Linc Blue Pen” out of your cart."),
        (full(), "remove the pen from my cart", format!("{cart}, click Delete Linc Blue Pen"), "Took “Linc Blue Pen” out of your cart."),
        (there(), "take the water bottle out of my cart", "click Delete Steel Water Bottle".into(), "Took “Steel Water Bottle” out of your cart."),
        (Shop { saved: Some("Red Mug"), ..full() }, "take the pen out of my cart", format!("{cart}, click Delete Linc Blue Pen"), "Took “Linc Blue Pen” out of your cart."),
        // A button and a word for the same thing, which is on the list for later as well.
        (Shop { twice: true, saved: Some("Linc Blue Pen"), ..full() }, "take the pen out of my cart", format!("{cart}, click Delete Linc Blue Pen"), "Took “Linc Blue Pen” out of your cart."),
        // Right after something was added.
        (Shop { added: true, down: false, ..full() }, "take the pen out of my cart", format!("{cart}, click Delete Linc Blue Pen"), "Took “Linc Blue Pen” out of your cart."),
        // The first way to the cart is one nobody sees, or the app leaves the scrolling to others.
        (Shop { hidden: true, ..full() }, "take the pen out of my cart", format!("{cart}, click Delete Linc Blue Pen"), "Took “Linc Blue Pen” out of your cart."),
        (Shop { stiff: true, hidden: true, ..full() }, "take the pen out of my cart", format!("{cart}, click Delete Linc Blue Pen"), "Took “Linc Blue Pen” out of your cart."),
        // The last thing in it, whatever else its name says, and a case that was called one.
        (Shop { things: vec!["Oxford Notebook A5"], ..full() }, "take the notebook out of my cart", "click 1 items in cart, click Delete Oxford Notebook A5".into(), "Took “Oxford Notebook A5” out of your cart."),
        (Shop { things: vec!["Oxford Notebook A5"], ..bare(true) }, "take the notebook out of my cart", "click 1 items in cart, click remove Oxford Notebook A5".into(), "Took “Oxford Notebook A5” out of your cart."),
        (Shop { things: vec!["Galaxy M35 5G", "Phone Case Clear"], ..full() }, "take the phone case out of my cart", format!("{cart}, click Delete Phone Case Clear"), "Took “Phone Case Clear” out of your cart."),
        // Buttons that only say "Remove", real ones or plain words: the one in the same box is meant.
        (bare(false), "take the pen out of my cart", format!("{cart}, click remove Linc Blue Pen"), "Took “Linc Blue Pen” out of your cart."),
        (bare(true), "take the water bottle out of my cart", format!("{cart}, click remove Steel Water Bottle"), "Took “Steel Water Bottle” out of your cart."),
        // The page did not come the first time, and says so.
        (Shop { broken: 1, ..full() }, "show me my cart", format!("{cart}, click Retry"), "Your cart is open."), (Shop { broken: 1, ..full() }, "take the pen out of my cart", format!("{cart}, click Retry, click Delete Linc Blue Pen"), "Took “Linc Blue Pen” out of your cart."),
        (Shop { broken: 1, ..there() }, "open my cart", "click Retry".into(), "Your cart is open."),
        // Only to be seen.
        (full(), "show me my cart", cart.into(), "Your cart is open."), (Shop { side: true, ..full() }, "show me my cart", cart.into(), "Your cart is open."), (there(), "open my cart", String::new(), "Your cart is open."),
    ], |(shop, text, did, message)| {
        let (done, said, asked) = say(shop.clone(), text);
        assert_eq!((&done, asked), (did, None), "{text}");
        assert!(said.starts_with(message), "{text}: {said}");
    });
}

#[test]
fn what_is_in_doubt_in_the_cart_is_left_to_the_model() {
    let cart = "click 2 items in cart";
    let opened = "(Already done: opened the cart. The elements are what it shows. Go on from here.)";
    let out = "(Already done: opened the cart. The elements are what it shows, and all of that thing goes, however many. Go on from here.)";
    at_once(&[
        // Two that fit, none that fits, buttons that do not say which, and a cart nobody saw all of.
        (Shop { things: vec!["Linc Blue Pen", "Red Pen"], ..full() }, "take the pen out of my cart", cart, out),
        (full(), "take the mug out of my cart", cart, out), (Shop { mute: true, ..full() }, "take the pen out of my cart", cart, out),
        (Shop { deep: true, ..full() }, "take the pen out of my cart", cart, out), (Shop { things: vec!["Linc Blue Pen", "Red Pen"], ..bare(true) }, "take the pen out of my cart", cart, out),
        // A case is no phone, and some of them are not all of them.
        (Shop { things: vec!["Galaxy M35 5G", "Phone Case Clear"], ..full() }, "take the phone out of my cart", cart, out), (Shop { things: vec!["Galaxy M35 5G", "Phone Case Clear"], ..bare(false) }, "take the phone out of my cart", cart, out),
        (full(), "take some of the pens out of my cart", cart, opened),
        // It does not come the second time either: a cart that nobody saw is not called open.
        (Shop { broken: 2, ..full() }, "show me my cart", "click 2 items in cart, click Retry", "(Already done: pressed “2 items in cart”. The elements are what came. Go on from here.)"),
        // It is not in the cart, but on the list below it.
        (Shop { saved: Some("Red Mug"), ..full() }, "take the mug out of my cart", cart, out),
        // Something has to be worked out, or said.
        (full(), "what's in my cart?", cart, opened), (full(), "remove the last item from my cart", cart, opened), (full(), "open my cart and check out", cart, opened),
        // The shop asks once more: that is for the model to read.
        (Shop { asks: true, ..full() }, "take the pen out of my cart", "click 2 items in cart, click Delete Linc Blue Pen", "(Already done: opened the cart and pressed “Delete Linc Blue Pen”. "),
        // Also where nothing else can be seen meanwhile.
        (Shop { asks: true, modal: true, ..full() }, "take the pen out of my cart", "click 2 items in cart, click Delete Linc Blue Pen", "(Already done: opened the cart and pressed “Delete Linc Blue Pen”. "),
        (Shop { asks: true, modal: true, ..bare(true) }, "take the pen out of my cart", "click 2 items in cart, click remove Linc Blue Pen", "(Already done: opened the cart and pressed the button that takes out “Linc Blue Pen”. "),
        // It is not the cart that came, on a page of its own or beside this one.
        (Shop { guest: true, ..full() }, "show me my cart", cart, "(Already done: pressed “2 items in cart”. The elements are what came. Go on from here.)"),
        (Shop { guest: true, side: true, ..full() }, "show me my cart", cart, "(Already done: pressed “2 items in cart”. The elements are what came. Go on from here.)"),
        // No cart here, or nothing that the cart itself is about.
        (Shop { none: true, ..full() }, "take the pen out of my cart", "", ""), (Shop { app: "Notes", ..full() }, "take the pen out of my cart", "", ""), (full(), "add the first one to my cart", "", ""),
        (Shop { cart: true, down: false, ..full() }, "what's in my cart?", "", ""),
    ], |(shop, text, did, note)| {
        let (done, _, asked) = say(shop.clone(), text);
        let asked = asked.unwrap_or_else(|| panic!("{text}: no model was asked"));
        assert_eq!(&done, did, "{text}");
        assert!(asked.starts_with(text) && if note.is_empty() { !asked.contains("Already done") } else { asked.contains(note) }, "{text}: {asked}");
    });
}

/// "My Amazon cart" said in another app, or on another site, is the one at Amazon.
#[test]
fn a_shop_that_is_named_is_opened_first() {
    let amazon = format!("site {}", crate::net::navigation::nearest("amazon.com"));
    at_once(&[Shop { app: "Notes", ..full() }, full()], |shop| {
        let (did, ..) = say(shop.clone(), "take the blue pen out of my amazon cart");
        assert!(did.starts_with(&amazon), "{did}");
    });
}
