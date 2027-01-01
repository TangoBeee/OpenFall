//! What a request wants from the things that are in the cart already.
//!
//! "Take the pen out of my cart" starts with opening the cart, and that needs no model: in every
//! shop it is the link that is called "Cart", "Basket" or "Bag". Where exactly one thing in the
//! whole cart is what the person named, code presses the button that takes it out as well: it says
//! which thing ("Delete Blue Pen"), or it only says "Remove" and stands with that thing for
//! certain. The rest is the model's, and it starts with the cart in front of it.
use super::{guard, lookup::VAGUE, Ahead, Outcome};
use crate::{engine::session::{clip, stem, Gate, Mode, Node, Result, Session, Step}, net::navigation, platform::is_browser};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
enum Wish {
    /// To see it, and nothing else.
    See,
    /// This out of it, and nothing else.
    Out(String),
    /// What has to be worked out from what is in it. True when seeing it is a part of that.
    More(bool),
}

const CART: &[&str] = &["cart", "kart", "basket", "bag", "trolley"];
/// Said around a cart without changing what is meant.
const ASIDE: &[&str] = &["now", "please", "page", "again", "for", "me", "us", "on", "in", "at", "thanks", "quickly", "s"];
/// About putting something in, about something that is in front now, or about not doing it.
const APART: &[&str] = &["add", "added", "adding", "put", "buy", "order", "ordered", "bought", "into", "this", "these", "here", "compare", "wishlist", "instead", "later", "don", "not", "never", "without"];

fn words(s: &str) -> impl Iterator<Item = &str> { s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) }
fn number(w: &str) -> bool { w.chars().any(|c| c.is_ascii_digit()) || matches!(w, "two" | "three" | "four" | "five" | "six" | "seven" | "eight" | "nine" | "ten" | "half" | "few" | "couple" | "dozen" | "pair") }

fn wish(request: &str) -> Option<Wish> {
    let clauses = guard::clauses(request);
    let (first, alone) = (clauses.first()?, clauses.len() == 1);
    // "My Amazon cart" is "my cart", there.
    let w: Vec<&str> = words(first).filter(|w| CART.contains(w) || navigation::known(w).is_none()).collect();
    let does = *w.first()?;
    let takes = matches!(does, "take" | "remove" | "delete" | "drop" | "get" | "throw" | "pull" | "discard" | "cancel" | "toss");
    // "Out of my car" is a cart that was misheard.
    let named = |w: &&str| CART.contains(w) || takes && matches!(*w, "car" | "card" | "cards" | "court");
    let at = w.iter().rposition(named)?;
    let of = w[..at].iter().rposition(|w| !matches!(*w, "shopping" | "online" | "whole" | "entire"))?;
    if !matches!(w[of], "my" | "the" | "our") || w.iter().any(|w| APART.contains(w)) { return None; }
    let over = alone && w[at + 1..].iter().all(|w| ASIDE.contains(w));
    let between = &w[1..of.max(1)];
    if takes {
        if between == ["me", "to"] { return Some(if over { Wish::See } else { Wish::More(true) }); }
        let out = match between { [.., "from" | "in" | "off" | "inside"] => 1, [.., "out", "of"] => 2, _ => return None };
        let mut what = &between[..between.len() - out];
        while let [w, rest @ ..] = what { if matches!(*w, "out" | "rid" | "of" | "the" | "a" | "an" | "any" | "my" | "that" | "those") { what = rest } else { break } }
        if let [rest @ .., "out"] = what { what = rest; }
        let plain = over && (1..=6).contains(&what.len()) && !what.iter().any(|w| number(w) || VAGUE.contains(w) || matches!(*w, "of" | "some" | "except" | "but" | "cheapest" | "biggest"));
        return Some(if plain { Wish::Out(what.join(" ")) } else { Wish::More(false) });
    }
    match does {
        "open" | "show" | "view" | "see" | "display" | "go" | "bring" | "pull" => {
            let only = between.iter().all(|w| matches!(*w, "me" | "us" | "to" | "up" | "back" | "what" | "s" | "is" | "are" | "all" | "everything" | "the" | "items" | "things" | "stuff" | "of" | "in" | "inside" | "contents"));
            Some(if only && over { Wish::See } else { Wish::More(only) })
        }
        "empty" | "clear" | "clean" | "wipe" | "what" | "whats" | "which" | "how" | "is" | "are" | "do" | "does" | "tell" | "count" | "sum" | "total" | "change" | "set" | "increase" | "decrease" | "reduce"
            | "update" | "lower" | "raise" | "check" | "list" | "read" | "edit" | "review" | "checkout" | "proceed" | "keep" | "make" | "look" | "find" => Some(Wish::More(false)),
        _ => None,
    }
}

/// What the request wants, unless it was heard in two ways: then the model settles which.
fn agreed(session: &Session) -> Option<Wish> {
    let found = wish(&session.user_request)?;
    let same = session.hearings.iter().all(|h| wish(h).is_none_or(|other| other == found));
    Some(if same { found } else { Wish::More(false) })
}

/// The shop whose cart is meant, when the request names one and it is not in front.
pub fn elsewhere(session: &Session) -> Option<String> {
    agreed(session)?;
    match navigation::named(&session.user_request).as_slice() { [site] if !session.is_at(site) => Some(site.clone()), _ => None }
}

/// Is this the name of the cart, or of the way to it, and of nothing else: "2 items in cart", "Your
/// basket is empty"?
fn names_cart(name: &str) -> bool {
    const ROUND: &[&str] = &["my", "your", "the", "shopping", "view", "go", "to", "open", "show", "see", "in", "with", "item", "items", "product", "products", "contains", "total", "subtotal", "amount", "count",
        "is", "empty", "icon", "button", "mini", "drawer", "header", "toggle", "expand", "rs"];
    let name = name.to_lowercase();
    let w: Vec<&str> = words(&name).collect();
    let digits = |w: &str| w.chars().all(|c| c.is_ascii_digit());
    // "2 in cart" stands beside a thing that is in it.
    let count = w.first().is_none_or(|w| !digits(w)) || w.iter().any(|w| matches!(*w, "item" | "items" | "product" | "products"));
    count && w.len() <= 9 && w.iter().any(|w| CART.contains(w)) && w.iter().all(|w| CART.contains(w) || ROUND.contains(w) || digits(w))
}
/// Does this open the cart? Told by its whole name, in the words that shops use for it.
fn leads(n: &Node) -> bool { !n.toolbar && n.click && !n.edit && n.enabled && matches!(n.role.as_str(), "link" | "button") && names_cart(&n.name) }
fn sums(name: &str) -> bool { words(&name.to_lowercase()).any(|w| matches!(w, "subtotal" | "total")) }

/// Is the page in front the cart already?
fn open(session: &Session) -> bool {
    let title = session.app().to_lowercase();
    // ".../checkout/cart", "/viewcart", "/shopping-bag.html". A bag or a basket may be for sale, too.
    let name = |part: &str| {
        let p = part.split('.').next().unwrap_or_default().to_lowercase().replace(['-', '_'], "");
        let p = p.strip_prefix("view").or(p.strip_prefix("shopping")).unwrap_or(&p);
        p == "cart" || CART.contains(&p) && words(&title).any(|w| w == p)
    };
    let path = session.address().unwrap_or_default().split(['?', '#']).next().unwrap_or_default();
    let parts: Vec<&str> = path.split("://").last().unwrap_or_default().split('/').skip(1).filter(|p| !p.is_empty()).collect();
    // ".../cart/added" is about one thing that has just gone in, by whatever title.
    if let Some(i) = parts.iter().rposition(|p| name(p)) {
        return parts[i + 1..].iter().all(|p| p.contains('=') || matches!(p.split('.').next().unwrap_or_default(), "view" | "index" | "show" | "home" | "main" | "overview" | "summary" | "details" | "items" | "list"));
    }
    ["shopping cart", "your cart", "my cart", "shopping bag", "your bag", "my bag", "shopping basket", "your basket", "my basket"].iter().any(|t| title.contains(t))
}

/// Does this take out what is called so? With `sure` every word has to be in its name as it is.
fn takes_out(n: &Node, what: &str, sure: bool) -> bool {
    let name = n.name.to_lowercase();
    if n.toolbar || !n.click || !["delete", "remove", "entfernen", "löschen", "supprimer", "retirer", "eliminar", "quitar", "remover", "excluir", "rimuovi", "elimina", "verwijder", "usuń", "удалить", "削除", "删除", "移除", "삭제", "हटा", "حذف"].iter().any(|w| name.contains(w)) { return false; }
    let has: Vec<&str> = words(&name).collect();
    words(&what.to_lowercase()).all(|w| has.iter().any(|h| stem(h) == stem(w) || !sure && w.len() > 3 && h.starts_with(stem(w))))
}

/// What the name of such a button says it takes out.
fn thing(name: &str) -> &str {
    let name = name.trim();
    let bare = ["Delete ", "Remove ", "delete ", "remove "].iter().find_map(|w| name.strip_prefix(w)).unwrap_or(name);
    [" from cart", " from your cart", " from basket", " from bag"].iter().find_map(|w| bare.strip_suffix(w)).unwrap_or(bare).trim()
}

/// Open the cart when the request is about what is in it, before any model is there, and do what
/// is certain. The outcome when that was all. Otherwise the model goes on with `ahead` set, or
/// from the start when the cart was not found.
pub fn run(session: &mut Session, gate: &dyn Gate) -> Result<Option<Outcome>> {
    let started = Instant::now();
    if session.mode != Mode::Run { return Ok(None); }
    let Some(wish) = agreed(session) else { return Ok(None) };
    if !session.arrived && session.observe(None, gate).is_err() { gate.check()?; return Ok(None); }
    if !is_browser(&session.app_name()) || navigation::named(&session.user_request).iter().any(|site| !session.is_at(site)) { return Ok(None); }
    let mut steps = 0;
    if !open(session) {
        let Some(id) = session.bring_from_top(&leads, gate)? else { super::trace(started, "no way to the cart here"); return Ok(None) };
        // Without their numbers: those are new wherever a page is drawn anew.
        let rows = |s: &Session| s.rows().iter().filter_map(|r| r.split_once(' ').map(|(_, r)| r.to_string())).collect::<Vec<_>>();
        let place = |s: &Session| s.address().map_or_else(|| s.app(), |a| a.split('#').next().unwrap_or_default().to_string());
        let (link, before, was) = (session.label(id), rows(session), place(session));
        match session.run(&Step::Click { id, expect: None }, gate) {
            Err(e) if super::over(&e) => return Err(e),
            Err(_) => { gate.check()?; return Ok(None); }
            Ok(_) => super::trace(started, "the way to the cart pressed"),
        }
        if session.catch_up(true, gate)?.missing { return Ok(None); }
        steps = 1;
        // Many shops show it at the side of the same page. Some want the person to sign in first, on a
        // page that has the way to the cart as well: another page has to be the cart itself.
        // A link that only counts now what is in there is no cart either.
        let speaks = |row: &str| row.split_once(' ').is_some_and(|(role, name)| sums(name) || names_cart(name) && !matches!(role, "link" | "button"));
        let failed = session.retry_page(gate)?;
        let there = !failed && (open(session) || if place(session) == was { rows(session).iter().any(|r| !before.contains(r) && speaks(r)) } else { rows(session).iter().any(|r| r.strip_prefix("heading ").is_some_and(names_cart)) });
        super::trace(started, if there { "cart opened without a model" } else { "something else than the cart opened" });
        if !there {
            session.ahead = Some(Ahead { done: format!("pressed {link}"), shows: "what came", step: "Open the cart".into(), steps, useful: 0, typed: false });
            return Ok(None);
        }
    } else if session.retry_page(gate)? { return Ok(None); }
    let seen = matches!(wish, Wish::See | Wish::More(true));
    let shows = if matches!(wish, Wish::Out(_)) { "what it shows, and all of that thing goes, however many" } else { "what it shows" };
    let mut ahead = Ahead { done: "opened the cart".into(), shows, step: "Open the cart".into(), steps, useful: usize::from(seen), typed: false };
    match wish {
        Wish::See => return finish(session, "Your cart is open.", steps, started),
        Wish::Out(what) => if let Some((pressed, others)) = take_out(session, &what, gate)? {
            let gone = gone(session, &what, &pressed, &others, gate)?;
            super::trace(started, if gone { "taken out without a model" } else { "pressed, and it is still there" });
            let (Pressed::Named(name) | Pressed::Beside(name)) = &pressed;
            if gone { return finish(session, &format!("Took “{}” out of your cart.", clip(thing(name), 80)), steps + 1, started); }
            ahead.done += &match &pressed { Pressed::Named(name) => format!(" and pressed “{}”", clip(name, 80)), Pressed::Beside(name) => format!(" and pressed the button that takes out “{}”", clip(name, 80)) };
            ahead.steps += 1;
        },
        Wish::More(_) => {}
    }
    session.ahead = Some(ahead).filter(|a| a.steps > 0);
    Ok(None)
}

/// Does another list begin here? What follows is not in the cart.
fn aside(n: &Node) -> bool {
    let name = n.name.trim().to_lowercase();
    !n.toolbar && ["saved for later", "saved items", "your items", "buy it again", "wishlist", "wish list", "my wishlist", "your wishlist", "favourites", "favorites", "recently viewed"].iter().any(|t| name.starts_with(t))
}

/// What there is of this in the cart itself: it ends where another list begins.
fn listed(session: &mut Session, want: &dyn Fn(&Node) -> bool) -> Result<Option<Vec<Node>>> {
    let over = std::cell::Cell::new(false);
    session.every(&|n| { over.set(over.get() || aside(n)); !over.get() && want(n) })
}

/// The button that was pressed: it says what it takes out, or it stands with the thing of that name.
enum Pressed { Named(String), Beside(String) }

/// Press the one button in the whole cart that takes this out, and say which ones there are for other
/// things. None when it is not certain which.
fn take_out(session: &mut Session, what: &str, gate: &dyn Gate) -> Result<Option<(Pressed, Vec<String>)>> {
    let Some(all) = listed(session, &|n| takes_out(n, "", false))? else { return Ok(None) };
    let mut hits = all.iter().filter(|n| takes_out(n, what, false));
    let (pressed, key) = match hits.next() {
        Some(only) => {
            // One thing may have two such buttons, a word and a bin.
            let same = |n: &Node| thing(&n.name).eq_ignore_ascii_case(thing(&only.name));
            if !takes_out(only, what, true) || !hits.all(same) || !Session::meant(thing(&only.name), what, all.iter().all(same)) { return Ok(None); }
            // This very button: the same thing may be on another list as well.
            (Pressed::Named(only.name.clone()), only.key.clone())
        }
        None => match session.own_remove(what, &aside)? { Some((name, key)) => (Pressed::Beside(name), key), None => return Ok(None) },
    };
    let Some(id) = session.bring(&|n| n.key == key, gate)? else { return Ok(None) };
    let others = all.into_iter().filter(|n| n.key != key && !matches!(&pressed, Pressed::Named(name) if thing(name).eq_ignore_ascii_case(thing(&n.name)))).map(|n| n.key).collect();
    match session.run(&Step::Click { id, expect: None }, gate) {
        Ok(_) => Ok(Some((pressed, others))),
        Err(e) if super::over(&e) => Err(e),
        Err(_) => { gate.check()?; Ok(None) }
    }
}

/// Did it go? The shop takes a moment for that, and may build the whole list again meanwhile: it
/// has to be gone twice in a row. And the cart has to be there without it, with `others` if it had
/// any: a question in front may hide the whole page, and nothing is gone then.
fn gone(session: &mut Session, what: &str, pressed: &Pressed, others: &[String], gate: &dyn Gate) -> Result<bool> {
    let (begun, mut times) = (Instant::now(), 0);
    let left = |n: &Node| match pressed { Pressed::Named(_) => takes_out(n, what, true), Pressed::Beside(name) => !n.toolbar && n.name.trim() == name };
    let cart = |n: &Node| !n.toolbar && (names_cart(&n.name) || sums(&n.name)) || others.contains(&n.key);
    session.catch_up(session.on_the_way(), gate)?;
    while begun.elapsed() < Duration::from_millis(2500) && !gate.waiting() {
        let all = listed(session, &|n| left(n) || cart(n) || takes_out(n, "", false)).unwrap_or(None);
        times = if all.is_some_and(|all| !all.iter().any(left) && all.iter().any(cart) && (others.is_empty() || all.iter().any(|n| takes_out(n, "", false)))) { times + 1 } else { 0 };
        if times == 2 { return Ok(true); }
        gate.sleep(Duration::from_millis(60))?;
    }
    Ok(false)
}

fn finish(session: &mut Session, text: &str, steps: usize, started: Instant) -> Result<Option<Outcome>> {
    let message = super::summary(text, steps, 0, super::since(session, started));
    session.finish(&message);
    Ok(Some(Outcome { message, ok: true }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_wanted_from_the_cart() {
        let out = |s: &str| Some(Wish::Out(s.into()));
        for (said, wanted) in [
            ("take the pen out of my cart", out("pen")), ("Please remove the steel water bottle from my Amazon cart", out("steel water bottle")), ("take out the blue pen from the cart", out("blue pen")), ("get rid of the mug in my basket", out("mug")),
            ("delete the notebook from my shopping cart now", out("notebook")), ("take the pen out of my car", out("pen")), ("remove the pen from my card", out("pen")), ("can you take the pen out of my bag please", out("pen")),
            ("open my cart", Some(Wish::See)), ("show me my cart", Some(Wish::See)), ("Go to my cart.", Some(Wish::See)), ("take me to my cart", Some(Wish::See)), ("show me what's in my cart", Some(Wish::See)), ("open my flipkart cart", Some(Wish::See)),
            // Seeing it is a part of these.
            ("open my cart and check out", Some(Wish::More(true))), ("show me my cart and tell me the total", Some(Wish::More(true))),
            // More than one thing, or one that has to be made out first.
            ("take it out of my cart", Some(Wish::More(false))), ("remove the last item from my cart", Some(Wish::More(false))), ("take two pens out of my cart", Some(Wish::More(false))), ("remove everything from my cart", Some(Wish::More(false))), ("take some of the pens out of my cart", Some(Wish::More(false))), ("remove some pens from my cart", Some(Wish::More(false))), ("take one of the pens out of my cart", Some(Wish::More(false))),
            ("remove the pen from my cart and search for a red one", Some(Wish::More(false))), ("remove the cheapest pen from my cart", Some(Wish::More(false))), ("empty my cart", Some(Wish::More(false))), ("what's in my cart?", Some(Wish::More(false))), ("how much is my cart", Some(Wish::More(false))),
            ("is there a pen in my cart", Some(Wish::More(false))), ("change the quantity of the pen in my cart to 3", Some(Wish::More(false))), ("show me the total of my cart", Some(Wish::More(false))), ("open the first item in my cart", Some(Wish::More(false))),
        ] {
            assert_eq!(wish(said), wanted, "{said}");
        }
        for said in ["add a pen to my cart", "add the cheapest one to the cart", "put it in my basket", "buy what is in my cart", "is this in my cart", "compare this pen with the one in my cart", "don't take the pen out of my cart", "take the pen", "how do I add things to my cart",
            "take a photo of the bag", "remove the visa card", "open a cart", "take the salt and pepper set out of my cart", "search for a laptop bag", "remove my card", "open the door of the car", "show my car", "move it from my wishlist to my cart", "message mum", ""] {
            assert_eq!(wish(said), None, "{said}");
        }
    }

    fn control(role: &str, name: &str) -> Node { let mut n = Node::new(name, role, name, ""); n.click = true; n }

    #[test]
    fn the_way_to_the_cart_is_told_by_its_whole_name() {
        for name in ["Cart", "0 items in cart", "2 items in cart", "Cart, 1 item", "Cart (2)", "Your shopping cart contains 2 items", "Cart contains 0 items Total Amount $0.00", "Basket", "View bag (2)", "My Cart ₹120", "GO TO CART", "Shopping Bag"] {
            assert!(leads(&control("link", name)), "{name}");
        }
        for name in ["Add to cart", "Remove from cart", "2 in cart", "Added to cart", "Laptop bag", "Bags", "Move to cart", "Save cart for later", "Pen, in cart", "Checkout", "Cartoons", ""] {
            assert!(!leads(&control("link", name)), "{name}");
        }
        // The tab of the browser that has the cart is not the way there.
        assert!(!leads(&Node { toolbar: true, ..control("link", "Shopping Cart") }) && !leads(&control("tab", "Shopping Cart")) && !leads(&Node { enabled: false, ..control("button", "Cart") }));
    }

    #[test]
    fn only_a_button_that_names_it_takes_it_out() {
        let takes = |name: &str, what: &str| takes_out(&control("button", name), what, true);
        assert!(takes("Delete Linc Pentonic Ball Pen, Blue", "blue pen") && takes("Remove Steel Water Bottles from cart", "steel water bottle"));
        for (name, what) in [("Delete Pencil Box", "pen"), ("Delete Red Pen", "blue pen"), ("Remove", "pen"), ("Save Blue Pen for later", "pen"), ("Delete Penguin Notebook", "pen")] { assert!(!takes(name, what), "{name}"); }
        assert_eq!((thing("Delete Blue Pen"), thing("Remove Mug from cart"), thing("Mug entfernen")), ("Blue Pen", "Mug", "Mug entfernen"));
    }
}
pub(crate) fn recognizes(request: &str) -> bool { wish(request).is_some() }
