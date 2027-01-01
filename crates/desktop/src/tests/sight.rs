use super::*;

/// A shop page whose Add buttons are painted but not listed, like many real sites.
#[derive(Default)]
struct ShopState {
    cart: Vec<usize>,
    clicks: Vec<(f64, f64, bool)>,
    /// Rows moved down since the last look.
    shift: f64,
    /// What the buttons say, "ADD" unless set.
    label: Option<&'static str>,
}
struct Shop(Rc<RefCell<ShopState>>);
const DISHES: [&str; 3] = ["Rasam (350 ml)", "Potato fry", "Egg curry"];
impl Shop {
    fn y(&self, i: usize) -> f64 { 100. + i as f64 * 90. + self.0.borrow().shift }
}
impl Desktop for Shop {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Shop — Menu".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn sees(&mut self) -> bool { true }
    fn read(&mut self) -> Result<Vec<Node>> {
        Ok((0..3).map(|i| {
            let mut n = Node::new(format!("t{i}"), "text", DISHES[i], "");
            n.rect = Some([20., self.y(i), 160., 20.]);
            n
        }).collect())
    }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        let st = self.0.borrow();
        let mut px = vec![255u8; 200 * 100];
        for i in &st.cart { for p in &mut px[i * 400..i * 400 + 400] { *p = 0; } }
        let jpeg = if full { crate::capture::shot::Rgb { w: 800, h: 400, px: vec![255; 800 * 400 * 3] }.shot([0.; 4], true)?.jpeg } else { vec![] };
        Ok(Shot { jpeg, size: (800, 400), rect: [0., 0., 800., 400.],
            thumb: crate::capture::shot::Thumb { w: 200, h: 100, px }, ..Default::default() })
    }
    fn words(&mut self, _: &Shot) -> Vec<(String, [f64; 4])> {
        (0..3).flat_map(|i| {
            let st = self.0.borrow();
            let own = if st.cart.contains(&i) { "1 in cart" } else { st.label.unwrap_or("ADD") };
            [(DISHES[i].to_string(), [20., self.y(i), 160., 20.]), (own.to_string(), [600., self.y(i) + 2., 40., 16.])]
        }).collect()
    }
    fn click_at(&mut self, x: f64, y: f64, borrow: bool) -> Result<()> {
        let hit = (0..3).find(|&i| (y - self.y(i) - 10.).abs() < 12. && x >= 600.);
        let mut st = self.0.borrow_mut();
        st.clicks.push((x, y, borrow));
        st.cart.extend(hit);
        Ok(())
    }
}
fn shop() -> (Session, Rc<RefCell<ShopState>>) {
    let st = Rc::new(RefCell::new(ShopState::default()));
    let mut s = Session::new(Box::new(Shop(st.clone())), true);
    s.observe(None, &Allow).unwrap();
    (s, st)
}
pub(super) fn painted_page() -> Session { shop().0 }
fn id_of(s: &Session, dish: &str) -> usize {
    let row = s.rows().into_iter().find(|r| r.contains("seen") && r.contains(dish)).unwrap();
    row[1..].split(' ').next().unwrap().parse().unwrap()
}

#[test]
fn unlisted_buttons_are_rows_named_by_what_they_sit_next_to() {
    let (s, _) = shop();
    let rows = s.rows();
    assert_eq!(rows.len(), 6, "{rows:?}");
    assert!(rows[4].ends_with("seen \"ADD\" beside \"Potato fry\""), "{rows:?}");
}

#[test]
fn clicking_a_seen_row_clicks_that_one_even_after_the_page_moved() {
    let (mut s, st) = shop();
    let id = id_of(&s, "Egg curry");
    st.borrow_mut().shift = 40.;
    let v = s.run(&Step::Click { id, expect: Some("in cart".into()) }, &Allow).unwrap();
    assert_eq!(v["verified"], true, "{v}");
    assert_eq!(st.borrow().cart, [2]);
    assert_eq!(st.borrow().clicks.len(), 1, "one real click, no blind repeats");
}

#[test]
fn nothing_is_clicked_when_the_words_are_gone() {
    let (mut s, st) = shop();
    let id = id_of(&s, "Potato fry");
    st.borrow_mut().label = Some("Sold out");
    let e = s.run(&Step::Click { id, expect: None }, &Allow).unwrap_err();
    assert!(e.contains("Nothing was clicked"), "{e}");
    assert!(st.borrow().clicks.is_empty());
}

#[test]
fn a_seen_label_goes_through_the_same_risk_rules() {
    let (mut s, st) = shop();
    st.borrow_mut().label = Some("Place order");
    s.observe(None, &Allow).unwrap();
    let id = id_of(&s, "Potato fry");
    let gate = Ask::new(false);
    let e = s.run(&Step::Click { id, expect: None }, &gate).unwrap_err();
    assert!(e.starts_with("Denied"), "{e}");
    assert_eq!(gate.1.borrow().len(), 1);
    assert!(st.borrow().clicks.is_empty());
}

#[test]
fn labels_find_seen_rows_only_when_one_fits() {
    let (s, _) = shop();
    let any: fn(&Node) -> bool = |n| n.click || n.edit;
    assert!(s.find("ADD", any).unwrap_err().contains("3 places"));
    assert_eq!(s.find("ADD Potato fry", any).unwrap(), id_of(&s, "Potato fry"));
    assert!(s.find("ADD Potato fry", |n| n.edit).is_err(), "never as a text field");
}

#[test]
fn a_wrong_guess_in_wait_ends_when_the_screen_is_quiet() {
    let (mut s, _) = shop();
    let t = Instant::now();
    let v = s.run(&Step::Wait { text: "Checkout".into(), absent: false, secs: 3. }, &Allow).unwrap();
    assert_eq!(v["verified"], false);
    assert!(t.elapsed() < Duration::from_millis(2200), "{:?}", t.elapsed());
    // Words that only the picture shows count as found.
    let v = s.run(&Step::Wait { text: "add".into(), absent: false, secs: 3. }, &Allow).unwrap();
    assert_eq!(v["verified"], true, "{v}");
}

/// Real recognizer on a rendered page: OF_PAGE=/path/page.bmp cargo test --release -p openfall sight_speed -- --ignored --nocapture
#[test]
#[ignore]
fn sight_speed() {
    let img = crate::capture::shot::Rgb::from_bmp(&std::fs::read(std::env::var("OF_PAGE").unwrap()).unwrap()).unwrap();
    crate::capture::ocr::warm();
    for round in 0..4 {
        let t = Instant::now();
        let shot = img.clone().shot([0., 0., 1200., 800.], true).unwrap();
        let a = t.elapsed();
        let words = crate::capture::ocr::read_text(&shot);
        let b = t.elapsed();
        let seen = crate::engine::session::sight::unlisted(&words, &[], [0., 0., 1200., 800.]);
        if round == 0 { for w in &words { eprintln!("{:?} {:?}", w.0, w.1.map(f64::round)); } }
        eprintln!("picture {a:?}, +text {b:?}, +layout {:?}", t.elapsed());
        eprintln!("{:?}", seen.iter().filter(|s| s.text == "ADD").map(|s| s.near.clone()).collect::<Vec<_>>());
    }
}

/// Can a real model pick the right painted button and finish? Uses the saved key and a few
/// cents: OF_MODELS="openai:gpt-6-luna,realtime:" cargo test --release -p openfall models_pick -- --ignored --nocapture
#[test]
#[ignore]
fn models_pick_the_right_button() {
    let models = std::env::var("OF_MODELS").unwrap_or_default();
    std::thread::scope(|scope| for m in models.split(',').filter(|m| !m.is_empty()) {
        scope.spawn(move || {
            let (provider, model) = m.split_once(':').unwrap_or((m, ""));
            for (ask, want) in [("add one egg curry to the cart", vec![2]), ("add the potato dish and the soup", vec![0, 1]), ("add anything to the cart", vec![])] {
                for _ in 0..3 {
                    let st = Rc::new(RefCell::new(ShopState::default()));
                    let mut s = Session::new(Box::new(Shop(st.clone())), true);
                    let mut client = match crate::providers::connect(provider, model, crate::agent::SYSTEM, &Allow) {
                        Ok(c) => c,
                        Err(e) => { eprintln!("{m}: cannot connect: {e}"); return }
                    };
                    let t = Instant::now();
                    let out = crate::agent::run(&mut s, &Allow, ask, client.as_mut());
                    let mut cart = st.borrow().cart.clone();
                    cart.sort();
                    let right = if want.is_empty() { cart.len() == 1 } else { cart == want };
                    eprintln!("{} {m} | {ask} | {:.1} s | {}", if right && out.as_ref().is_ok_and(|o| o.ok) { "PASS" } else { "FAIL" }, t.elapsed().as_secs_f64(),
                        out.map(|o| o.message).unwrap_or_else(|e| e));
                }
            }
        });
    });
}
