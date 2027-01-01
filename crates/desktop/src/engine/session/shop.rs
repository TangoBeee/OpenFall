//! What a shop needs before a button is pressed there: the size before a thing goes into the cart,
//! where it cannot be chosen any more, and the sum before an order.
use super::*;

/// The size of clothes, shoes or a pizza, as the request names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Size {
    pub said: String,
    /// Everything a page may call it.
    ways: Vec<String>,
    /// It was called a size. "A large bag" may only describe the bag.
    sure: bool,
}
const SIZES: [&[&str]; 9] = [
    &["xxs", "2xs", "xx small"], &["xs", "x small", "extra small"], &["s", "small"], &["m", "medium"], &["l", "large"], &["xl", "x large", "extra large"],
    &["xxl", "2xl", "xx large", "double xl"], &["xxxl", "3xl", "triple xl"], &["xxxxl", "4xl"],
];
fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '.').map(|w| w.trim_matches('.').to_lowercase()).filter(|w| !w.is_empty()).collect()
}
fn numbered(w: &str) -> bool { w.parse::<f64>().is_ok_and(|n| (1. ..=60.).contains(&n) && (n * 2.).fract() == 0.) }

impl Size {
    pub fn of(request: &str) -> Option<Size> {
        let w = tokens(request);
        let at = |i: usize| -> Option<(String, Vec<String>, usize)> {
            let two = w.get(i..i + 2).map(|p| p.join(" "));
            let known = |s: &str| SIZES.iter().find(|a| a.contains(&s)).map(|a| a.iter().map(|x| x.to_string()).collect::<Vec<_>>());
            two.and_then(|t| known(&t).map(|a| (t, a, 2))).or_else(|| known(w.get(i)?).map(|a| (w[i].clone(), a, 1))).or_else(|| w.get(i).filter(|n| numbered(n)).map(|n| (n.clone(), vec![n.clone()], 1)))
        };
        let region = |s: &String| matches!(s.as_str(), "uk" | "us" | "eu");
        for (i, _) in w.iter().enumerate().filter(|(_, x)| *x == "size" || *x == "sizes") {
            let behind = i + 1 + usize::from(w.get(i + 1).is_some_and(region));
            if let Some((said, ways, _)) = at(behind) { return Some(Size { said, ways, sure: true }); }
            // "The medium size".
            for back in [2, 1] { if let Some((said, ways, n)) = i.checked_sub(back).and_then(at) { if n == back { return Some(Size { said, ways, sure: true }); } } }
        }
        // Letters that are nothing else, or a single capital: "in M".
        let raw: Vec<&str> = request.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect();
        let alone = raw.windows(2).find(|p| p[0].eq_ignore_ascii_case("in") && matches!(p[1], "S" | "M" | "L")).map(|p| p[1].to_lowercase());
        if let Some(i) = w.iter().position(|x| x.ends_with(['s', 'l']) && x.len() > 1 && SIZES.iter().any(|a| a.contains(&x.as_str())) && !matches!(x.as_str(), "small")).or_else(|| alone.and_then(|a| w.iter().rposition(|x| *x == a))) {
            return at(i).map(|(said, ways, _)| Size { said, ways, sure: true });
        }
        let i = w.iter().position(|x| matches!(x.as_str(), "small" | "medium" | "large"))?;
        let from = if i > 0 && matches!(w[i - 1].as_str(), "extra" | "x") { i - 1 } else { i };
        at(from).map(|(said, ways, _)| Size { said, ways, sure: false })
    }
    /// Is this label that size, and nothing else?
    pub fn is(&self, label: &str) -> bool {
        let w: Vec<String> = tokens(label).into_iter().filter(|w| !matches!(w.as_str(), "size" | "select" | "choose" | "uk" | "us" | "eu" | "selected")).collect();
        let few = |rest: &[String]| rest.first().is_none_or(|r| matches!(r.as_str(), "only" | "few" | "last" | "low"));
        (1..=2).any(|n| w.len() >= n && self.ways.contains(&w[..n].join(" ")) && few(&w[n..]))
    }
    /// Does this text about a thing say that it is of that size: "Red Hoodie, size L"?
    fn told(&self, text: &str) -> bool {
        let w = tokens(text);
        w.iter().enumerate().any(|(i, x)| x == "size" && (1..=2).any(|n| w.get(i + 1..i + 1 + n).is_some_and(|p| self.ways.contains(&p.join(" ")))))
    }
}

/// Where the size stands for the thing whose button is about to be pressed.
#[derive(Debug, PartialEq)]
pub enum Choice {
    /// It is chosen, or the thing comes in no other.
    Made,
    /// This says it: press it first.
    Press(usize),
    /// A list of sizes.
    Set(usize),
    /// It is there and cannot be had.
    Gone,
    /// Nothing here chooses a size.
    None,
}

impl Session {
    /// Is this a button that puts a thing in the cart?
    pub fn puts_in(&self, id: usize) -> bool { self.index(id).is_ok_and(|i| { let n = &self.nodes[i]; !n.toolbar && !n.edit && super::rank::adds(&n.name) }) }

    pub fn size_choice(&self, size: &Size, button: usize) -> Choice {
        let Some(b) = self.index(button).ok().and_then(|i| self.nodes[i].rect) else { return Choice::None };
        // In the same column as the button, and not a filter at the side of a list of things.
        let near = |n: &Node| n.rect.filter(|r| r[0] < b[0] + b[2] + 200. && r[0] + r[2] > b[0] - 200.).map(|r| if r[1] <= b[1] { b[1] - r[1] } else { (r[1] - b[1]) * 3. }).filter(|d| *d < 600.);
        let usable = |n: &Node| !n.toolbar && !n.edit && !matches!(n.role.as_str(), "checkbox" | "heading") && !(n.role == "link" && n.value.starts_with("http"));
        let other = |n: &Node| usable(n) && SIZES.iter().any(|a| Size { said: String::new(), ways: a.iter().map(|x| x.to_string()).collect(), sure: true }.is(&n.name));
        // Plain words are a choice only in a row of them.
        let row = |n: &Node| n.click || self.nodes.iter().filter(|o| o.key != n.key && other(o) && o.rect.zip(n.rect).is_some_and(|(o, r)| (o[1] - r[1]).abs() < 12.)).count() > 1;
        let mut hits: Vec<(f64, usize)> = self.nodes.iter().enumerate().filter(|(_, n)| usable(n) && size.is(&n.name) && row(n)).filter_map(|(i, n)| Some((near(n)?, i))).collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, i)) = hits.iter().find(|h| self.nodes[h.1].enabled).or(hits.first()) {
            let n = &self.nodes[*i];
            return if matches!(n.value.as_str(), "on" | "selected") { Choice::Made } else if n.enabled { Choice::Press(self.node_ids[*i]) } else { Choice::Gone };
        }
        let list = self.nodes.iter().enumerate().filter(|(_, n)| !n.toolbar && n.enabled && matches!(super::values::kind(n, &size.said), Some(super::values::Kind::List))
            && (tokens(&n.name).iter().any(|w| w == "size") || tokens(&n.value).iter().any(|w| w == "size") || size.is(&n.value))).filter_map(|(i, n)| Some((near(n)?, i))).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, i)) = list { return if size.is(&self.nodes[i].value) { Choice::Made } else { Choice::Set(self.node_ids[i]) }; }
        // The thing itself says its size.
        if self.owner(button).is_some_and(|o| size.told(&o)) || self.nodes.iter().any(|n| !n.toolbar && !n.edit && size.told(&n.name) && near(n).is_some_and(|d| d < 260.)) { return Choice::Made; }
        if size.sure { Choice::None } else { Choice::Made }
    }

    /// The one button that orders or pays, where pressing it surely asks the person first.
    pub fn order_button(&self) -> Option<usize> {
        let orders: Vec<usize> = (0..self.nodes.len()).filter(|&i| { let n = &self.nodes[i]; n.click && n.enabled && !n.toolbar && risk::orders(n) }).collect();
        let i = *orders.first()?;
        let n = &self.nodes[i];
        // The same one often stands above and below.
        if orders.iter().any(|&o| self.nodes[o].name != n.name) || risk::asked_for(n, &self.desk.app(), &self.nodes, &self.user_request, &self.hearings) { return None; }
        let (app, risk) = (self.desk.app(), risk::assess(&Op::Click, Some(n), &self.nodes, &self.desk.app(), self.ordered()));
        self.course(risk, stakes::Step { label: risk::label(n), node: Some(n), screen: &self.nodes, app: &app, ..Default::default() }).asks().then(|| self.node_ids[i])
    }

    /// What all of it costs, as the page has it: "Total ₹699". For the person who is asked.
    pub(super) fn total(&self) -> Option<String> { total_of(&self.nodes) }
}

pub(super) fn total_of(nodes: &[Node]) -> Option<String> {
    const SUMS: [&str; 27] = ["grand total", "order total", "total payable", "amount payable", "amount to pay", "total to pay", "total due", "amount due", "total amount", "to pay", "you pay", "total", "gesamtsumme", "gesamtbetrag", "summe", "total à payer", "montant total",
        "total a pagar", "importe total", "totale", "totaal", "合計", "总计", "總計", "합계", "कुल", "итого"];
    let page = || nodes.iter().filter(|n| !n.toolbar && !n.click && !n.edit && n.name.chars().count() < 80);
    SUMS.iter().find_map(|sum| page().rev().find_map(|n| {
        let name = n.name.trim();
        let rest = name.to_lowercase();
        let rest = rest.strip_prefix(sum)?;
        if rest.starts_with(|c: char| c.is_alphabetic() && c.is_ascii()) || ["saving", "discount", "item"].iter().any(|w| rest.contains(w)) { return None; }
        if risk::priced(name) { return Some(name.to_string()); }
        let r = n.rect?;
        let beside = page().filter(|p| risk::priced(&p.name) && p.rect.is_some_and(|q| q[0] >= r[0] + r[2] - 4. && (q[1] + q[3] / 2. - r[1] - r[3] / 2.).abs() < 14.));
        beside.min_by(|a, b| a.rect.unwrap()[0].total_cmp(&b.rect.unwrap()[0])).map(|p| format!("{} {}", name.trim_end_matches(':'), p.name.trim()))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_heard() {
        for (r, said, sure) in [
            ("Add two size L Red Classic Hoodies to the cart", "l", true), ("order a t-shirt in M", "m", true), ("buy running shoes size UK 9", "9", true), ("add the blue jeans, 32 size, to my cart", "32", true),
            ("add an XL hoodie to my cart", "xl", true), ("order a large pepperoni pizza", "large", false), ("buy the extra large tee", "extra large", false), ("get me the shoes in size 8.5", "8.5", true), ("add a medium size shirt", "medium", true),
        ] {
            let s = Size::of(r).unwrap_or_else(|| panic!("{r}"));
            assert_eq!((s.said.as_str(), s.sure), (said, sure), "{r}");
        }
        for r in ["add a cable under 500 to my cart", "sort the list by size", "what is the size of this file", "add 2 kg rice", "let's order it", "find the size chart"] { assert_eq!(Size::of(r), None, "{r}"); }
        let l = Size::of("size L").unwrap();
        for s in ["L", "Size L", "Large", "l", "Select size L", "L - only 2 left"] { assert!(l.is(s), "{s}"); }
        for s in ["XL", "Large print books", "L'Oréal", "Size", "Ladies"] { assert!(!l.is(s), "{s}"); }
    }

    struct Page(Vec<Node>);
    impl Desktop for Page {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Firefox — Shop".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(self.0.clone()) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    }
    fn at(role: &str, name: &str, value: &str, x: f64, y: f64) -> Node { Node { click: !matches!(role, "text" | "heading"), rect: Some([x, y, 60., 24.]), ..Node::new(format!("{name}{x}{y}"), role, name, value) } }
    fn page(nodes: Vec<Node>) -> Session {
        struct Yes;
        impl Gate for Yes { fn check(&self) -> Result<()> { Ok(()) } fn ask(&self, _: &str, _: &str) -> Result<()> { Ok(()) } }
        let mut s = Session::new(Box::new(Page(nodes)), true);
        s.observe(None, &Yes).unwrap();
        s
    }
    fn id(s: &Session, name: &str) -> usize { s.node_ids[s.nodes.iter().position(|n| n.name == name).unwrap()] }

    #[test]
    fn a_size_is_chosen_before_the_cart() {
        let l = Size::of("size L").unwrap();
        let sizes = |on: &str| ["S", "M", "L", "XL"].iter().enumerate().map(|(i, n)| at("button", n, if *n == on { "on" } else { "off" }, 500. + 70. * i as f64, 300.)).collect::<Vec<_>>();
        let with = |mut more: Vec<Node>| { more.push(at("button", "Add to cart", "", 520., 420.)); page(more) };
        let s = with(sizes("M"));
        assert_eq!(s.size_choice(&l, id(&s, "Add to cart")), Choice::Press(id(&s, "L")));
        let s = with(sizes("L"));
        assert_eq!(s.size_choice(&l, id(&s, "Add to cart")), Choice::Made);
        // One that is sold out.
        let mut out = sizes("M"); out[2].enabled = false;
        let s = with(out);
        assert_eq!(s.size_choice(&l, id(&s, "Add to cart")), Choice::Gone);
        // A list.
        let s = with(vec![at("popup", "Size", "Choose", 520., 360.)]);
        assert_eq!(s.size_choice(&l, id(&s, "Add to cart")), Choice::Set(id(&s, "Size")));
        // A page with many things: the sizes at its side only filter them.
        let s = with(["S", "M", "L"].iter().enumerate().map(|(i, n)| at("checkbox", n, "off", 400., 200. + 30. * i as f64)).collect());
        assert_eq!(s.size_choice(&l, id(&s, "Add to cart")), Choice::None);
        // What a size of a pizza is called may as well be only a word.
        assert_eq!(s.size_choice(&Size::of("a large pizza").unwrap(), id(&s, "Add to cart")), Choice::Made);
        let s = with(vec![at("text", "Red Hoodie, size L", "", 520., 380.)]);
        assert_eq!(s.size_choice(&l, id(&s, "Add to cart")), Choice::Made);
    }

    #[test]
    fn the_sum_and_the_button_of_an_order() {
        let mut s = page(vec![at("text", "Subtotal", "", 0., 100.), at("text", "₹650", "", 200., 100.), at("text", "Total savings ₹40", "", 0., 130.), at("text", "Order total:", "", 0., 160.), at("text", "₹699", "", 200., 162.), at("button", "Place order", "", 0., 220.), at("link", "Help", "", 0., 300.)]);
        s.user_request = "order one t-shirt".into();
        assert_eq!(s.total().as_deref(), Some("Order total ₹699"));
        assert_eq!(s.order_button(), Some(id(&s, "Place order")));
        // Two that do different things: the model has to say which.
        let s = page(vec![at("button", "Place order", "", 0., 220.), at("button", "Pay ₹699", "", 0., 260.)]);
        assert_eq!((s.order_button(), s.total()), (None, None));
        assert_eq!(page(vec![at("button", "Continue", "", 0., 220.)]).order_button(), None);
    }
}
